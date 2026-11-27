//! Events read off the two ingress rings. The ring a message came from is encoded in the
//! type: an `RfqEvent` cannot be pushed onto the position ring and vice versa.

use core::fmt;

use crate::types::{CancelInput, OrderInput, QuoteInput};
use crate::types::{InstrumentId, Nanos, Px, Qty, QuoteId, RfqId, Side};

/// Client-facing flow: new requests and client withdrawals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RfqEvent {
    Request(QuoteInput),
    Cancel(CancelInput, Nanos),
}

/// State-critical flow: anything that changes (or may change) our position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PositionEvent {
    LastLook(OrderInput),
    Fill(FillUpdate),
    /// Venue acknowledged a quote is gone (expired/cancelled on their side).
    QuoteGone {
        quote_id: QuoteId,
        ts: Nanos,
    },
}

/// Executed trade. `side` is OUR side. Releases any matching last-look reservation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FillUpdate {
    pub rfq_id: RfqId,
    pub quote_id: QuoteId,
    pub instrument: InstrumentId,
    pub side: Side,
    pub px: Px,
    pub qty: Qty,
    pub ts: Nanos,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Rfq(RfqEvent),
    Position(PositionEvent),
}

impl Event {
    pub const fn ts(&self) -> Nanos {
        match *self {
            Event::Rfq(RfqEvent::Request(q)) => q.received_at,
            Event::Rfq(RfqEvent::Cancel(_, ts)) => ts,
            Event::Position(PositionEvent::LastLook(o)) => o.received_at,
            Event::Position(PositionEvent::Fill(f)) => f.ts,
            Event::Position(PositionEvent::QuoteGone { ts, .. }) => ts,
        }
    }
}

impl From<RfqEvent> for Event {
    fn from(e: RfqEvent) -> Self {
        Event::Rfq(e)
    }
}

impl From<PositionEvent> for Event {
    fn from(e: PositionEvent) -> Self {
        Event::Position(e)
    }
}

impl fmt::Display for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Event::Rfq(RfqEvent::Request(q)) => write!(f, "{q}"),
            Event::Rfq(RfqEvent::Cancel(c, _)) => write!(f, "{c}"),
            Event::Position(PositionEvent::LastLook(o)) => write!(f, "{o}"),
            Event::Position(PositionEvent::Fill(x)) => {
                write!(
                    f,
                    "Fill[{} {} {} {}@{}]",
                    x.quote_id, x.instrument, x.side, x.qty, x.px
                )
            }
            Event::Position(PositionEvent::QuoteGone { quote_id, .. }) => {
                write!(f, "QuoteGone[{quote_id}]")
            }
        }
    }
}
