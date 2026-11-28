//! Event router: update state → route to engine → apply side-effects → schedule timers.

use core::fmt;

use crate::engine::{Actions, EngineError, RfqEngine, TimedActions};
use crate::state::EngineState;
use crate::timer::TimerQueue;
use crate::types::Action;
use crate::types::Nanos;
use crate::types::{Event, PositionEvent, RfqEvent};

pub struct Dispatcher<E: RfqEngine, Q: TimerQueue> {
    state: EngineState,
    engine: E,
    timers: Q,
    actions: Actions,
    timed: TimedActions,
}

impl<E: RfqEngine, Q: TimerQueue> Dispatcher<E, Q> {
    pub fn new(engine: E, timers: Q) -> Self {
        Self {
            state: EngineState::new(),
            engine,
            timers,
            actions: Actions::new(),
            timed: TimedActions::new(),
        }
    }

    pub fn state(&self) -> &EngineState {
        &self.state
    }

    pub fn engine(&self) -> &E {
        &self.engine
    }

    pub fn engine_mut(&mut self) -> &mut E {
        &mut self.engine
    }

    pub fn timers(&self) -> &Q {
        &self.timers
    }

    /// Handle one event. The returned slice is valid until the next call.
    ///
    /// Routing:
    /// | event                     | state update first          | engine call |
    /// |---------------------------|-----------------------------|-------------|
    /// | Rfq::Request              | rfqs_seen++                 | `quote`     |
    /// | Rfq::Cancel               | —                           | `cancel`    |
    /// | Position::LastLook        | reserve pending exposure    | `accept`    |
    /// | Position::Fill            | pending → net, cash         | — (state only) |
    /// | Position::QuoteGone       | untrack quote               | — (state only) |
    pub fn on_event(&mut self, ev: &Event) -> Result<&[Action], EngineError> {
        self.actions.clear();
        self.state.advance_clock(ev.ts());

        match ev {
            Event::Rfq(RfqEvent::Request(q)) => {
                self.state.rfqs_seen += 1;
                self.engine.quote(&self.state, q, &mut self.actions)?;
            }
            Event::Rfq(RfqEvent::Cancel(c, _)) => {
                self.engine.cancel(&self.state, c, &mut self.actions)?;
            }
            Event::Position(PositionEvent::LastLook(o)) => {
                self.state.reserve_last_look(o)?;
                self.engine.accept(&self.state, o, &mut self.actions)?;
                let confirmed = self.actions.iter().any(
                    |a| matches!(a, Action::ConfirmLastLook { quote_id, .. } if *quote_id == o.quote_id),
                );
                if !confirmed {
                    // Rejected (or engine said nothing): exposure won't materialise.
                    self.state.release_last_look(o)?;
                }
                // If confirmed, the reservation stays until the Fill arrives on the position ring.
            }
            Event::Position(PositionEvent::Fill(f)) => {
                // TODO: a fill could also trigger a hedge / requote via the engine.
                self.state.apply_fill(f)?;
            }
            Event::Position(PositionEvent::QuoteGone { quote_id, .. }) => {
                self.state.untrack_quote(*quote_id);
            }
        }

        self.apply_actions()?;
        Ok(&self.actions)
    }

    /// Release due timers. Stale ones (quote no longer live) are dropped silently.
    /// Call repeatedly until it returns an empty slice.
    pub fn on_timer(&mut self, now: Nanos) -> Result<&[Action], EngineError> {
        self.actions.clear();
        self.state.advance_clock(now);

        while !self.actions.is_full() {
            let Some(t) = self.timers.pop_due(now) else {
                break;
            };
            let still_valid = match t.action {
                Action::PullQuote { quote_id, .. } => self.state.find_quote(quote_id).is_some(),
                _ => true,
            };
            if still_valid {
                self.actions.push(t.action)?;
            }
        }

        self.apply_actions()?;
        Ok(&self.actions)
    }

    /// Reflect emitted actions into state, then ask the engine what to schedule.
    ///
    /// NOTE: not transactional — if this errors halfway, earlier actions' state effects
    /// are kept. Overflow errors here mean a capacity is mis-sized; treat as fatal.
    fn apply_actions(&mut self) -> Result<(), EngineError> {
        for a in self.actions.iter() {
            match *a {
                Action::SendQuote(q) => self.state.track_quote(q)?,
                Action::PullQuote { quote_id, .. } | Action::ConfirmLastLook { quote_id, .. } => {
                    // A confirmed quote is consumed; it can't be hit twice.
                    self.state.untrack_quote(quote_id);
                }
                Action::Decline { .. } | Action::RejectLastLook { .. } => {}
            }
        }

        if self.actions.is_empty() {
            return Ok(());
        }
        self.timed.clear();
        self.engine
            .timer(&self.state, self.state.now, &self.actions, &mut self.timed)?;
        for t in self.timed.iter() {
            self.timers
                .schedule(*t)
                .map_err(|_| EngineError::TimerOverflow)?;
        }
        Ok(())
    }
}

impl<E: RfqEngine + fmt::Debug, Q: TimerQueue + fmt::Debug> fmt::Debug for Dispatcher<E, Q> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Dispatcher")
            .field("engine", &self.engine)
            .field("timers", &self.timers)
            .field("state", &self.state)
            .finish()
    }
}
