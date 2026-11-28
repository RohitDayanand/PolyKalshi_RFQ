//! The single-threaded hot loop.

use core::fmt;

use crate::data_structures::Ring;
use crate::dispatch::Dispatcher;
use crate::engine::{EngineError, RfqEngine};
use crate::timer::TimerQueue;
use crate::types::Action;
use crate::types::Nanos;
use crate::types::{Event, PositionEvent, RfqEvent};

/// Where actions go (order gateway, test recorder, log).
pub trait ActionSink {
    fn emit(&mut self, action: &Action);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PollStats {
    pub position_events: u32,
    pub rfq_events: u32,
    pub timer_actions: u32,
    pub actions_emitted: u32,
}

/// Owns the two ingress rings and the dispatcher.
///
/// Priority per `poll`:
/// 1. **Drain the position ring completely.** Fills / last looks change risk; no new
///    quote may be priced off stale position.
/// 2. **Fire due timers** (quote expiries).
/// 3. **Process at most one RFQ-ring event**, then return so the next poll re-checks
///    the position ring. Bounds how stale position can be when quoting.
pub struct CoreLoop<E: RfqEngine, Q: TimerQueue, const R: usize, const P: usize> {
    pub rfq_ring: Ring<RfqEvent, R>,
    pub position_ring: Ring<PositionEvent, P>,
    pub dispatcher: Dispatcher<E, Q>,
}

impl<E: RfqEngine, Q: TimerQueue, const R: usize, const P: usize> CoreLoop<E, Q, R, P> {
    pub fn new(engine: E, timers: Q) -> Self {
        Self {
            rfq_ring: Ring::new(),
            position_ring: Ring::new(),
            dispatcher: Dispatcher::new(engine, timers),
        }
    }

    pub fn poll<S: ActionSink>(
        &mut self,
        now: Nanos,
        sink: &mut S,
    ) -> Result<PollStats, EngineError> {
        let mut st = PollStats::default();

        while let Some(ev) = self.position_ring.pop() {
            st.position_events += 1;
            st.actions_emitted += emit(self.dispatcher.on_event(&Event::Position(ev))?, sink);
        }

        loop {
            let n = emit(self.dispatcher.on_timer(now)?, sink);
            if n == 0 {
                break;
            }
            st.timer_actions += n;
            st.actions_emitted += n;
        }

        if let Some(ev) = self.rfq_ring.pop() {
            st.rfq_events += 1;
            st.actions_emitted += emit(self.dispatcher.on_event(&Event::Rfq(ev))?, sink);
        }

        Ok(st)
    }

    /// Spin until `keep_running` returns false. `clock` supplies monotonic time.
    pub fn run<S: ActionSink>(
        &mut self,
        sink: &mut S,
        mut clock: impl FnMut() -> Nanos,
        mut keep_running: impl FnMut(&PollStats) -> bool,
    ) -> Result<(), EngineError> {
        loop {
            let st = self.poll(clock(), sink)?;
            if !keep_running(&st) {
                return Ok(());
            }
            core::hint::spin_loop();
        }
    }
}

#[inline]
fn emit<S: ActionSink>(actions: &[Action], sink: &mut S) -> u32 {
    for a in actions {
        sink.emit(a);
    }
    actions.len() as u32
}

impl<E: RfqEngine + fmt::Debug, Q: TimerQueue + fmt::Debug, const R: usize, const P: usize>
    fmt::Debug for CoreLoop<E, Q, R, P>
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CoreLoop")
            .field("rfq_ring", &self.rfq_ring)
            .field("position_ring", &self.position_ring)
            .field("dispatcher", &self.dispatcher)
            .finish()
    }
}
