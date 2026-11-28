//! End-to-end: thread RFQs through quote → last look → fill, cancels, and timers.

use rfq_engine::testkit::{RecordingSink, SpreadEngine};
use rfq_engine::*;

const INST: InstrumentId = InstrumentId(7);
const MID: Px = Px(10_000);
const TTL: Nanos = Nanos(1_000);

type Core = CoreLoop<SpreadEngine, HeapTimerQueue<256>, 64, 64>;

fn core() -> Box<Core> {
    // Boxed once at setup (structures are large); the loop itself never allocates.
    let mut e = SpreadEngine::new(Px(5), 100, TTL);
    e.set_mid(INST, MID);
    Box::new(CoreLoop::new(e, HeapTimerQueue::new()))
}

fn rfq(id: u64, qty: i64, t: u64) -> RfqEvent {
    RfqEvent::Request(QuoteInput {
        rfq_id: RfqId(id),
        client: ClientId(1),
        instrument: INST,
        qty: Qty(qty),
        received_at: Nanos(t),
    })
}

fn last_look(q: &Quote, side: Side, px: Px, t: u64) -> PositionEvent {
    PositionEvent::LastLook(OrderInput {
        kind: OrderKind::LastLook,
        rfq_id: q.rfq_id,
        quote_id: q.quote_id,
        instrument: q.instrument,
        side,
        px,
        qty: q.qty,
        received_at: Nanos(t),
    })
}

fn fill(q: &Quote, side: Side, px: Px, t: u64) -> PositionEvent {
    PositionEvent::Fill(FillUpdate {
        rfq_id: q.rfq_id,
        quote_id: q.quote_id,
        instrument: q.instrument,
        side,
        px,
        qty: q.qty,
        ts: Nanos(t),
    })
}

fn sent_quote(sink: &RecordingSink<64>) -> Quote {
    match sink.actions.last() {
        Some(Action::SendQuote(q)) => *q,
        other => panic!("expected SendQuote, got {other:?}"),
    }
}

#[test]
fn quote_last_look_confirm_fill() {
    let mut c = core();
    let mut sink = RecordingSink::<64>::new();

    c.rfq_ring.push(rfq(1, 10, 100)).unwrap();
    c.poll(Nanos(100), &mut sink).unwrap();
    let q = sent_quote(&sink);
    println!("{q}");
    assert_eq!(
        (q.bid, q.ask, q.expires_at),
        (Px(9_995), Px(10_005), Nanos(1_100))
    );
    assert_eq!(c.dispatcher.state().live_quotes().len(), 1);
    assert_eq!(c.dispatcher.timers().len(), 1, "expiry scheduled");

    // Client lifts our ask → we SELL at 10_005.
    c.position_ring
        .push(last_look(&q, Side::Sell, q.ask, 200))
        .unwrap();
    c.poll(Nanos(200), &mut sink).unwrap();
    assert_eq!(
        sink.actions.last(),
        Some(&Action::ConfirmLastLook {
            rfq_id: q.rfq_id,
            quote_id: q.quote_id
        })
    );
    let pos = *c.dispatcher.state().position(INST).unwrap();
    assert_eq!(
        (pos.net, pos.pending_sell),
        (Qty(0), Qty(10)),
        "reserved, not yet filled"
    );
    assert!(
        c.dispatcher.state().live_quotes().is_empty(),
        "confirmed quote consumed"
    );

    c.position_ring
        .push(fill(&q, Side::Sell, q.ask, 300))
        .unwrap();
    c.poll(Nanos(300), &mut sink).unwrap();
    let pos = *c.dispatcher.state().position(INST).unwrap();
    assert_eq!(
        (pos.net, pos.pending_sell, pos.cash),
        (Qty(-10), Qty(0), 100_050)
    );

    // Expiry timer fires later but the quote is gone → dropped, nothing emitted.
    let before = sink.actions.len();
    let st = c.poll(Nanos(5_000), &mut sink).unwrap();
    assert_eq!((st.timer_actions, sink.actions.len()), (0, before));
    assert!(c.dispatcher.timers().is_empty());

    println!("{:#?}", c.dispatcher.state());
}

#[test]
fn last_look_rejected_on_price_releases_reservation() {
    let mut c = core();
    let mut sink = RecordingSink::<64>::new();
    c.rfq_ring.push(rfq(1, 10, 0)).unwrap();
    c.poll(Nanos(0), &mut sink).unwrap();
    let q = sent_quote(&sink);

    c.position_ring
        .push(last_look(&q, Side::Sell, Px(q.ask.0 - 1), 10))
        .unwrap();
    c.poll(Nanos(10), &mut sink).unwrap();
    assert!(matches!(
        sink.actions.last(),
        Some(Action::RejectLastLook {
            reason: RejectReason::PriceMoved,
            ..
        })
    ));
    assert_eq!(
        *c.dispatcher.state().position(INST).unwrap(),
        Position::default()
    );
    assert_eq!(
        c.dispatcher.state().live_quotes().len(),
        1,
        "rejected quote still live"
    );
}

#[test]
fn cancel_by_instrument_pulls_only_that_instrument() {
    let mut e = SpreadEngine::new(Px(5), 1_000, TTL);
    e.set_mid(INST, MID);
    e.set_mid(InstrumentId(8), MID);
    let mut c: Box<Core> = Box::new(CoreLoop::new(e, HeapTimerQueue::new()));
    let mut sink = RecordingSink::<64>::new();

    c.rfq_ring.push(rfq(1, 1, 0)).unwrap();
    c.rfq_ring.push(rfq(2, 1, 0)).unwrap();
    let mut other = rfq(3, 1, 0);
    if let RfqEvent::Request(q) = &mut other {
        q.instrument = InstrumentId(8);
    }
    c.rfq_ring.push(other).unwrap();
    c.rfq_ring
        .push(RfqEvent::Cancel(CancelInput::Instrument(INST), Nanos(1)))
        .unwrap();
    for _ in 0..4 {
        c.poll(Nanos(1), &mut sink).unwrap();
    }

    let pulls: Vec<_> = sink
        .actions
        .iter()
        .filter(|a| matches!(a, Action::PullQuote { .. }))
        .collect();
    assert_eq!(pulls.len(), 2);
    assert!(pulls.iter().all(|a| matches!(
        a,
        Action::PullQuote {
            reason: PullReason::InstrumentCancel,
            ..
        }
    )));
    let live = c.dispatcher.state().live_quotes();
    assert_eq!((live.len(), live[0].instrument), (1, InstrumentId(8)));
}

#[test]
fn timer_expires_unhit_quote() {
    let mut c = core();
    let mut sink = RecordingSink::<64>::new();
    c.rfq_ring.push(rfq(1, 1, 0)).unwrap();
    c.poll(Nanos(0), &mut sink).unwrap();
    let q = sent_quote(&sink);

    assert_eq!(
        c.poll(Nanos(999), &mut sink).unwrap().timer_actions,
        0,
        "not yet due"
    );
    assert_eq!(c.poll(Nanos(1_000), &mut sink).unwrap().timer_actions, 1);
    assert_eq!(
        sink.actions.last(),
        Some(&Action::PullQuote {
            rfq_id: q.rfq_id,
            quote_id: q.quote_id,
            reason: PullReason::Expired
        })
    );
    assert!(c.dispatcher.state().live_quotes().is_empty());
}

#[test]
fn position_ring_is_applied_before_next_rfq() {
    // Limit 100. Fill 95 short sits in the position ring; RFQ for 10 sits in the rfq ring.
    // Because the position ring drains first, the RFQ sees -95 and must decline.
    let mut c = core();
    let mut sink = RecordingSink::<64>::new();
    let phantom = Quote {
        quote_id: QuoteId(999),
        rfq_id: RfqId(999),
        client: ClientId(1),
        instrument: INST,
        bid: MID,
        ask: MID,
        qty: Qty(95),
        expires_at: Nanos(0),
    };
    c.rfq_ring.push(rfq(1, 10, 0)).unwrap();
    c.position_ring
        .push(fill(&phantom, Side::Sell, MID, 0))
        .unwrap();
    c.poll(Nanos(0), &mut sink).unwrap();
    assert_eq!(
        sink.actions.as_slice(),
        &[Action::Decline {
            rfq_id: RfqId(1),
            reason: DeclineReason::RiskLimit
        }]
    );
}

#[test]
fn display_formats() {
    assert_eq!(format!("{}", Px(5)), "Px(5)");
    assert_eq!(format!("{}", CancelInput::All), "Cancel[ALL]");
}
