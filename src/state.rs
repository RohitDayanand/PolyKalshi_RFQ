//! Position / portfolio / live-quote state. Mutated **only** by the dispatcher; engines
//! get `&EngineState` and therefore can't corrupt it.

use core::fmt;

use crate::data_structures::FixedVec;
use crate::engine::EngineError;
use crate::types::FillUpdate;
use crate::types::OrderInput;
use crate::types::Quote;
use crate::types::{InstrumentId, Nanos, Qty, QuoteId, Side};

pub const MAX_INSTRUMENTS: usize = 256;
pub const MAX_LIVE_QUOTES: usize = 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position {
    /// Signed filled position.
    pub net: Qty,
    /// Last-look orders we have seen but that are not yet filled/rejected.
    //TODO: Remove pending_buy and pending_sell, and make this net only
    pub pending_buy: Qty,
    pub pending_sell: Qty,
    /// Cash in tick·lots (negative after buying).
    pub cash: i64,
}

impl Position {
    /// Most-long we could become if every pending buy fills.
    pub const fn worst_long(&self) -> i64 {
        self.net.0 + self.pending_buy.0
    }

    /// Most-short we could become if every pending sell fills (as a negative number).
    pub const fn worst_short(&self) -> i64 {
        self.net.0 - self.pending_sell.0
    }

    fn pending_mut(&mut self, side: Side) -> &mut Qty {
        match side {
            Side::Buy => &mut self.pending_buy,
            Side::Sell => &mut self.pending_sell,
        }
    }
}

/// A quote we believe is live in the market.
pub type LiveQuote = Quote;

/// All risk-relevant state. Updated by the Dispatcher BEFORE the engine sees an event;
/// read-only (`&`) to engines.
pub struct EngineState {
    pub now: Nanos,
    positions: [Position; MAX_INSTRUMENTS],
    live: FixedVec<LiveQuote, MAX_LIVE_QUOTES>,
    pub rfqs_seen: u64,
    pub fills_seen: u64,
}

impl EngineState {
    pub const fn new() -> Self {
        Self {
            now: Nanos(0),
            positions: [Position {
                net: Qty(0),
                pending_buy: Qty(0),
                pending_sell: Qty(0),
                cash: 0,
            }; MAX_INSTRUMENTS],
            live: FixedVec::new(),
            rfqs_seen: 0,
            fills_seen: 0,
        }
    }

    // ---------------- reads (for engines) ----------------

    #[inline]
    pub fn position(&self, id: InstrumentId) -> Option<&Position> {
        self.positions.get(id.index())
    }

    #[inline]
    pub fn live_quotes(&self) -> &[LiveQuote] {
        &self.live
    }

    pub fn find_quote(&self, id: QuoteId) -> Option<&LiveQuote> {
        self.live.iter().find(|q| q.quote_id == id)
    }

    // ---------------- writes (dispatcher only) ----------------

    pub(crate) fn advance_clock(&mut self, ts: Nanos) {
        if ts > self.now {
            self.now = ts;
        }
    }

    fn position_mut(&mut self, id: InstrumentId) -> Result<&mut Position, EngineError> {
        self.positions
            .get_mut(id.index())
            .ok_or(EngineError::UnknownInstrument(id))
    }

    pub(crate) fn reserve_last_look(&mut self, o: &OrderInput) -> Result<(), EngineError> {
        let p = self.position_mut(o.instrument)?.pending_mut(o.side);
        p.0 += o.qty.0;
        Ok(())
    }

    pub(crate) fn release_last_look(&mut self, o: &OrderInput) -> Result<(), EngineError> {
        let p = self.position_mut(o.instrument)?.pending_mut(o.side);
        p.0 = (p.0 - o.qty.0).max(0);
        Ok(())
    }

    /// Fills convert pending exposure into net position. Firm fills (no prior
    /// reservation) simply clamp pending at zero.
    pub(crate) fn apply_fill(&mut self, f: &FillUpdate) -> Result<(), EngineError> {
        let pos = self.position_mut(f.instrument)?;
        let pending = pos.pending_mut(f.side);
        //Fills can happen for more than the available pending exposure
        //"Closure" of the order depends on the order type
        pending.0 = (pending.0 - f.qty.0).max(0);
        let signed = f.side.signed(f.qty).0;
        pos.net.0 += signed;
        pos.cash -= signed * f.px.0;
        self.fills_seen += 1;
        Ok(())
    }

    pub(crate) fn track_quote(&mut self, q: Quote) -> Result<(), EngineError> {
        self.live
            .push(q)
            .map_err(|_| EngineError::LiveQuoteOverflow)
    }

    pub(crate) fn untrack_quote(&mut self, id: QuoteId) -> Option<LiveQuote> {
        let i = self.live.iter().position(|q| q.quote_id == id)?;
        Some(self.live.swap_remove(i))
    }
}

impl Default for EngineState {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for EngineState {
    /// Prints only instruments with activity, to keep debug output readable.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        struct Active<'a>(&'a [Position; MAX_INSTRUMENTS]);
        impl fmt::Debug for Active<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                let mut m = f.debug_map();
                for (i, p) in self.0.iter().enumerate() {
                    if *p != Position::default() {
                        m.entry(&InstrumentId(i as u32), p);
                    }
                }
                m.finish()
            }
        }
        f.debug_struct("EngineState")
            .field("now", &self.now)
            .field("positions", &Active(&self.positions))
            .field("live_quotes", &self.live)
            .field("rfqs_seen", &self.rfqs_seen)
            .field("fills_seen", &self.fills_seen)
            .finish()
    }
}
