//! Proves the hot path performs zero heap allocations, using a counting global allocator.
//! The counter is thread-local so parallel tests / the harness can't pollute it.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use rfq_engine::testkit::{RecordingSink, SpreadEngine};
use rfq_engine::*;

struct Counting;

thread_local! {
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCS.with(|c| c.set(c.get() + 1));
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        ALLOCS.with(|c| c.set(c.get() + 1));
        unsafe { System.realloc(p, l, n) }
    }
}

#[global_allocator]
static A: Counting = Counting;

fn allocs() -> usize {
    ALLOCS.with(Cell::get)
}

#[test]
fn hot_loop_does_not_allocate() {
    const INST: InstrumentId = InstrumentId(3);
    let mut e = SpreadEngine::new(Px(2), 1_000_000, Nanos(50));
    e.set_mid(INST, Px(100));
    // Setup allocation is allowed.
    let mut c: Box<CoreLoop<_, HeapTimerQueue<1024>, 256, 256>> =
        Box::new(CoreLoop::new(e, HeapTimerQueue::new()));
    let mut sink: Box<RecordingSink<4096>> = Box::new(RecordingSink::new());

    // Self-check: the counter must actually see allocations, or this test proves nothing.
    let before = allocs();
    std::hint::black_box(vec![0u8; 16]);
    assert!(allocs() > before, "allocation counter is not wired up");

    let start = allocs();
    for i in 0..1_000u64 {
        let t = Nanos(i * 10);
        c.rfq_ring
            .push(RfqEvent::Request(QuoteInput {
                rfq_id: RfqId(i),
                client: ClientId(1),
                instrument: INST,
                qty: Qty(1),
                received_at: t,
            }))
            .unwrap();
        c.poll(t, &mut *sink).unwrap();

        // Hit every other quote via last look + fill.
        if i % 2 == 0
            && let Some(Action::SendQuote(q)) = sink.actions.last().copied()
        {
            let o = OrderInput {
                kind: OrderKind::LastLook,
                rfq_id: q.rfq_id,
                quote_id: q.quote_id,
                instrument: INST,
                side: Side::Buy,
                px: q.bid,
                qty: q.qty,
                received_at: t,
            };
            c.position_ring.push(PositionEvent::LastLook(o)).unwrap();
            c.position_ring
                .push(PositionEvent::Fill(FillUpdate {
                    rfq_id: q.rfq_id,
                    quote_id: q.quote_id,
                    instrument: INST,
                    side: Side::Buy,
                    px: q.bid,
                    qty: q.qty,
                    ts: t,
                }))
                .unwrap();
            c.poll(t, &mut *sink).unwrap();
        }
        if sink.actions.len() > 3_000 {
            sink.actions.clear();
        }
    }
    let used = allocs() - start;

    assert_eq!(used, 0, "hot loop allocated {used} times");
    assert_eq!(c.dispatcher.state().position(INST).unwrap().net, Qty(500));
}
