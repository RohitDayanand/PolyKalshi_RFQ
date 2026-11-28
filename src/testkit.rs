//! Reference / test implementations: a fixed-spread engine and a recording sink.

use crate::core_loop::ActionSink;
use crate::data_structures::FixedVec;
use crate::engine::{Actions, EngineError, RfqEngine};
use crate::state::{EngineState, MAX_INSTRUMENTS};
use crate::types::{Action, DeclineReason, PullReason, Quote, RejectReason};
use crate::types::{CancelInput, OrderInput, QuoteInput};
use crate::types::{InstrumentId, Nanos, Px, QuoteId, Side};

/// Quotes `mid ± half_spread`, enforces a symmetric absolute position limit that
/// includes pending last-look exposure, and confirms last looks only at our quoted price.
#[derive(Debug)]
pub struct SpreadEngine {
    pub half_spread: Px,
    pub max_abs_position: i64,
    pub ttl: Nanos,
    mids: [Option<Px>; MAX_INSTRUMENTS],
    next_quote_id: u64,
}

impl SpreadEngine {
    pub const fn new(half_spread: Px, max_abs_position: i64, ttl: Nanos) -> Self {
        Self {
            half_spread,
            max_abs_position,
            ttl,
            mids: [None; MAX_INSTRUMENTS],
            next_quote_id: 1,
        }
    }

    pub fn set_mid(&mut self, id: InstrumentId, mid: Px) {
        self.mids[id.index()] = Some(mid);
    }
}

impl RfqEngine for SpreadEngine {
    fn quote(
        &mut self,
        state: &EngineState,
        q: &QuoteInput,
        out: &mut Actions,
    ) -> Result<(), EngineError> {
        let Some(mid) = self.mids.get(q.instrument.index()).copied().flatten() else {
            out.push(Action::Decline {
                rfq_id: q.rfq_id,
                reason: DeclineReason::UnknownInstrument,
            })?;
            return Ok(());
        };
        let pos = state
            .position(q.instrument)
            .ok_or(EngineError::UnknownInstrument(q.instrument))?;
        // Either side might get hit, so both must fit.
        if pos.worst_long() + q.qty.0 > self.max_abs_position
            || pos.worst_short() - q.qty.0 < -self.max_abs_position
        {
            out.push(Action::Decline {
                rfq_id: q.rfq_id,
                reason: DeclineReason::RiskLimit,
            })?;
            return Ok(());
        }
        let quote_id = QuoteId(self.next_quote_id);
        self.next_quote_id += 1;
        out.push(Action::SendQuote(Quote {
            quote_id,
            rfq_id: q.rfq_id,
            client: q.client,
            instrument: q.instrument,
            bid: Px(mid.0 - self.half_spread.0),
            ask: Px(mid.0 + self.half_spread.0),
            qty: q.qty,
            expires_at: q.received_at.saturating_add(self.ttl),
        }))?;
        Ok(())
    }

    fn cancel(
        &mut self,
        state: &EngineState,
        c: &CancelInput,
        out: &mut Actions,
    ) -> Result<(), EngineError> {
        let matches = |q: &Quote| match *c {
            CancelInput::Rfq(id) => q.rfq_id == id,
            CancelInput::Client(id) => q.client == id,
            CancelInput::Instrument(id) => q.instrument == id,
            CancelInput::All => true,
        };
        let reason = match *c {
            CancelInput::Rfq(_) | CancelInput::Client(_) => PullReason::ClientCancel,
            CancelInput::Instrument(_) => PullReason::InstrumentCancel,
            CancelInput::All => PullReason::KillSwitch,
        };
        for q in state.live_quotes().iter().filter(|q| matches(q)) {
            out.push(Action::PullQuote {
                rfq_id: q.rfq_id,
                quote_id: q.quote_id,
                reason,
            })?;
        }
        Ok(())
    }

    fn accept(
        &mut self,
        state: &EngineState,
        o: &OrderInput,
        out: &mut Actions,
    ) -> Result<(), EngineError> {
        let reject = |reason| Action::RejectLastLook {
            rfq_id: o.rfq_id,
            quote_id: o.quote_id,
            reason,
        };

        let Some(q) = state.find_quote(o.quote_id) else {
            out.push(reject(RejectReason::UnknownQuote))?;
            return Ok(());
        };
        // We Sell when client lifts our ask; we Buy when client hits our bid.
        let our_px = match o.side {
            Side::Buy => q.bid,
            Side::Sell => q.ask,
        };
        if o.px != our_px || o.qty > q.qty {
            out.push(reject(RejectReason::PriceMoved))?;
            return Ok(());
        }
        // State already includes THIS order as pending (dispatcher reserved it).
        let pos = state
            .position(o.instrument)
            .ok_or(EngineError::UnknownInstrument(o.instrument))?;
        if pos.worst_long() > self.max_abs_position || pos.worst_short() < -self.max_abs_position {
            out.push(reject(RejectReason::RiskLimit))?;
            return Ok(());
        }
        out.push(Action::ConfirmLastLook {
            rfq_id: o.rfq_id,
            quote_id: o.quote_id,
        })?;
        Ok(())
    }
}

/// Records emitted actions into a fixed buffer (drops on overflow, counts drops).
#[derive(Debug, Default)]
pub struct RecordingSink<const N: usize> {
    pub actions: FixedVec<Action, N>,
    pub dropped: usize,
}

impl<const N: usize> RecordingSink<N> {
    pub const fn new() -> Self {
        Self {
            actions: FixedVec::new(),
            dropped: 0,
        }
    }
}

impl<const N: usize> ActionSink for RecordingSink<N> {
    fn emit(&mut self, a: &Action) {
        if self.actions.push(*a).is_err() {
            self.dropped += 1;
        }
    }
}
