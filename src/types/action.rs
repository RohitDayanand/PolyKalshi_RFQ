//! Outputs of the engine. Everything the outside world should *do* is an [`Action`].

use core::fmt;

use crate::types::{ClientId, InstrumentId, Nanos, Px, Qty, QuoteId, RfqId};

/// A two-way price we are offering in response to an RFQ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quote {
    pub quote_id: QuoteId,
    pub rfq_id: RfqId,
    pub client: ClientId,
    pub instrument: InstrumentId,
    pub bid: Px,
    pub ask: Px,
    pub qty: Qty,
    /// Client-facing validity. The timer stage uses this to schedule an internal pull.
    pub expires_at: Nanos,
}

impl fmt::Display for Quote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {} {} {} {}@{}/{} exp={}",
            self.quote_id,
            self.rfq_id,
            self.client,
            self.instrument,
            self.qty,
            self.bid,
            self.ask,
            self.expires_at
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclineReason {
    UnknownInstrument,
    RiskLimit,
    Halted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RejectReason {
    UnknownQuote,
    PriceMoved,
    RiskLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PullReason {
    Expired,
    ClientCancel,
    InstrumentCancel,
    KillSwitch,
}

/// Something the gateway must do. `Copy` so it can live in fixed buffers and heaps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    SendQuote(Quote),
    PullQuote {
        rfq_id: RfqId,
        quote_id: QuoteId,
        reason: PullReason,
    },
    Decline {
        rfq_id: RfqId,
        reason: DeclineReason,
    },
    ConfirmLastLook {
        rfq_id: RfqId,
        quote_id: QuoteId,
    },
    RejectLastLook {
        rfq_id: RfqId,
        quote_id: QuoteId,
        reason: RejectReason,
    },
}

impl Action {
    pub const fn rfq_id(&self) -> RfqId {
        match self {
            Action::SendQuote(q) => q.rfq_id,
            Action::PullQuote { rfq_id, .. }
            | Action::Decline { rfq_id, .. }
            | Action::ConfirmLastLook { rfq_id, .. }
            | Action::RejectLastLook { rfq_id, .. } => *rfq_id,
        }
    }
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Action::SendQuote(q) => write!(f, "SendQuote[{q}]"),
            Action::PullQuote {
                rfq_id,
                quote_id,
                reason,
            } => write!(f, "PullQuote[{rfq_id} {quote_id} {reason:?}]"),
            Action::Decline { rfq_id, reason } => write!(f, "Decline[{rfq_id} {reason:?}]"),
            Action::ConfirmLastLook { rfq_id, quote_id } => {
                write!(f, "ConfirmLastLook[{rfq_id} {quote_id}]")
            }
            Action::RejectLastLook {
                rfq_id,
                quote_id,
                reason,
            } => {
                write!(f, "RejectLastLook[{rfq_id} {quote_id} {reason:?}]")
            }
        }
    }
}
