//! The core strategy interface.

use core::fmt;

use crate::data_structures::{CapacityError, FixedVec};
use crate::state::EngineState;
use crate::timer::TimedAction;
use crate::types::Nanos;
use crate::types::{Action, PullReason};
use crate::types::{CancelInput, OrderInput, QuoteInput};

/// Upper bound on actions produced by handling one event. A kill-switch cancel that needs
/// to pull more than this must be split by the caller (or the bound raised).
pub const MAX_ACTIONS_PER_EVENT: usize = 64;

/// The "vector of actions": fixed capacity, owned by the caller, reused every event.
pub type Actions = FixedVec<Action, MAX_ACTIONS_PER_EVENT>;
/// The "vector of timeable actions".
pub type TimedActions = FixedVec<TimedAction, MAX_ACTIONS_PER_EVENT>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineError {
    ActionOverflow,
    TimerOverflow,
    LiveQuoteOverflow,
    UnknownInstrument(crate::types::InstrumentId),
}

impl From<CapacityError> for EngineError {
    /// `?` on an `out.push(..)` inside an engine maps to `ActionOverflow`.
    fn from(_: CapacityError) -> Self {
        EngineError::ActionOverflow
    }
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

impl core::error::Error for EngineError {}

pub type EngineResult = Result<(), EngineError>;

/// A quoting strategy.
///
/// Contract:
/// * Every method receives state that the [`Dispatcher`](crate::Dispatcher) has **already
///   updated** for the triggering event (e.g. a last-look order's qty is already reserved
///   as pending exposure when `accept` runs).
/// * State is `&` — engines decide, the dispatcher applies. Engine-private model state
///   (mids, vols, id counters) lives in `self`.
/// * Output goes into `out`, which arrives empty. Never allocate.
/// * The dispatcher is generic over `E: RfqEngine`, so calls are monomorphized and
///   inlinable — no `dyn` on the hot path.
pub trait RfqEngine {
    /// New RFQ → typically `SendQuote` or `Decline`.
    fn quote(
        &mut self,
        state: &EngineState,
        input: &QuoteInput,
        out: &mut Actions,
    ) -> Result<(), EngineError>;

    /// Cancel intent → typically one `PullQuote` per affected live quote.
    fn cancel(
        &mut self,
        state: &EngineState,
        input: &CancelInput,
        out: &mut Actions,
    ) -> Result<(), EngineError>;

    /// Client order against our quote (last look or firm) → `ConfirmLastLook` or
    /// `RejectLastLook`.
    fn accept(
        &mut self,
        state: &EngineState,
        input: &OrderInput,
        out: &mut Actions,
    ) -> Result<(), EngineError>;

    /// TIMER — interface still being designed. See `crate::timer` for the open questions.
    ///
    /// Current shape: called after every event with the actions that event produced.
    /// Returns the subset of follow-up work that must happen *later*, wrapped with a
    /// deadline ([`TimedAction`]). The dispatcher pushes these onto a min-heap
    /// [`TimerQueue`](crate::TimerQueue); the core loop pops them once due and the
    /// dispatcher re-validates each one before emitting it (lazy cancellation).
    ///
    /// Things we may want here eventually:
    /// * per-client / per-instrument TTL policy instead of the quote's own `expires_at`;
    /// * last-look hold time (delay the Confirm, re-check price at deadline);
    /// * "guarantee" semantics — e.g. a max-latency bound after which we escalate to
    ///   a kill switch rather than silently fire late;
    /// * periodic ticks (heartbeat checks) not tied to any action.
    ///
    /// Default: every `SendQuote` schedules a `PullQuote` at its `expires_at`.
    fn timer(
        &mut self,
        state: &EngineState,
        now: Nanos,
        actions: &[Action],
        out: &mut TimedActions,
    ) -> Result<(), EngineError> {
        let _ = (state, now);
        for a in actions {
            if let Action::SendQuote(q) = a {
                out.push(TimedAction {
                    deadline: q.expires_at,
                    action: Action::PullQuote {
                        rfq_id: q.rfq_id,
                        quote_id: q.quote_id,
                        reason: PullReason::Expired,
                    },
                })?;
            }
        }
        Ok(())
    }
}
