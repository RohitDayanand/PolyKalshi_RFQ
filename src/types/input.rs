//! Inputs to the three engine entry points: quote / cancel / accept.

use core::fmt;

use crate::types::{ClientId, InstrumentId, Nanos, Px, Qty, QuoteId, RfqId, Side};

/// An incoming request for quote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuoteInput {
    pub rfq_id: RfqId,
    pub client: ClientId,
    pub instrument: InstrumentId,
    pub qty: Qty,
    pub received_at: Nanos,
}

impl fmt::Display for QuoteInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "RFQ[{} {} {} {} @{}]",
            self.rfq_id, self.client, self.instrument, self.qty, self.received_at
        )
    }
}

/// What to cancel. Intentionally open-ended (`#[non_exhaustive]`): new cancel *intents*
/// (e.g. by-strategy, by-venue, risk-triggered) get added as variants without breaking
/// the `RfqEngine::cancel` signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CancelInput {
    Rfq(RfqId),
    Instrument(InstrumentId),
    Client(ClientId),
    /// Kill switch: pull everything.
    All,
}

impl fmt::Display for CancelInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CancelInput::Rfq(id) => write!(f, "Cancel[{id}]"),
            CancelInput::Instrument(id) => write!(f, "Cancel[{id}]"),
            CancelInput::Client(id) => write!(f, "Cancel[{id}]"),
            CancelInput::All => f.write_str("Cancel[ALL]"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderKind {
    /// Client hit our quote; we get a last-look window to confirm or reject.
    LastLook,
    /// Client hit our quote; no last look — still routed through `accept` for bookkeeping.
    Firm,
}

/// A client's attempt to trade against one of our quotes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrderInput {
    pub kind: OrderKind,
    pub rfq_id: RfqId,
    pub quote_id: QuoteId,
    pub instrument: InstrumentId,
    /// OUR side of the resulting trade.
    pub side: Side,
    pub px: Px,
    pub qty: Qty,
    pub received_at: Nanos,
}

impl fmt::Display for OrderInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Order[{:?} {} {} {} {} {}@{}]",
            self.kind, self.rfq_id, self.quote_id, self.instrument, self.side, self.qty, self.px
        )
    }
}
