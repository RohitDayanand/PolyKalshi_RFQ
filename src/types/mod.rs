//! Domain types: primitive newtypes, engine inputs, ring events, and engine outputs.
//! Everything is `Copy` and fixed-size so it can live in rings, heaps, and `FixedVec`s.

mod action;
mod event;
mod input;
mod primitives;

pub use action::{Action, DeclineReason, PullReason, Quote, RejectReason};
pub use event::{Event, FillUpdate, PositionEvent, RfqEvent};
pub use input::{CancelInput, OrderInput, OrderKind, QuoteInput};
pub use primitives::{ClientId, InstrumentId, Nanos, Px, Qty, QuoteId, RfqId, Side};
