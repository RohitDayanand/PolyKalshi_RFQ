//! Timed actions and the queue that holds them.
//!
//! OPEN DESIGN — this is a first cut. Current shape:
//!
//! * `RfqEngine::timer` turns the actions it just emitted into [`TimedAction`]s
//!   ("pull this quote at t=expires_at", later maybe "confirm last-look after hold time",
//!   "re-quote at t", "kill instrument if no heartbeat by t").
//! * A [`TimerQueue`] orders them by deadline. Today that's a fixed binary min-heap
//!   ([`HeapTimerQueue`]) polled from the core loop — no threads, no locks.
//! * Cancellation is **lazy**: we never search the heap to remove a timer. When a timer
//!   fires, the dispatcher checks whether it still applies (e.g. is the quote still live?)
//!   and drops it if stale. This keeps schedule/pop at O(log n) with no auxiliary index.
//!
//! Alternatives on the table:
//! * Hashed timer wheel — O(1) schedule, good if deadlines cluster at a few TTLs.
//! * Separate timer thread with a spin-locked heap pushing expirations onto a third ring.
//!   Only worth it if the core loop can't poll often enough; it re-introduces
//!   cross-thread ordering issues between "expired" and "accepted".

use core::cmp::Ordering;
use core::fmt;

use crate::data_structures::{CapacityError, MinHeap};
use crate::types::Action;
use crate::types::Nanos;

/// An action that should be released at (not before) `deadline`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimedAction {
    pub deadline: Nanos,
    pub action: Action,
}

impl fmt::Display for TimedAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "at {} -> {}", self.deadline, self.action)
    }
}

/// Anything that can hold timed actions and hand back the due ones.
pub trait TimerQueue {
    fn schedule(&mut self, t: TimedAction) -> Result<(), CapacityError>;
    /// Pop one action whose deadline is `<= now`, earliest first.
    fn pop_due(&mut self, now: Nanos) -> Option<TimedAction>;
    fn next_deadline(&self) -> Option<Nanos>;
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Heap entry: ordered by (deadline, insertion seq) so equal deadlines fire FIFO.
#[derive(Clone, Copy, Debug)]
struct Entry {
    deadline: Nanos,
    seq: u64,
    action: Action,
}

impl PartialEq for Entry {
    fn eq(&self, o: &Self) -> bool {
        (self.deadline, self.seq) == (o.deadline, o.seq)
    }
}
impl Eq for Entry {}
impl PartialOrd for Entry {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Entry {
    fn cmp(&self, o: &Self) -> Ordering {
        (self.deadline, self.seq).cmp(&(o.deadline, o.seq))
    }
}

pub struct HeapTimerQueue<const N: usize> {
    heap: MinHeap<Entry, N>,
    seq: u64,
}

impl<const N: usize> HeapTimerQueue<N> {
    pub const fn new() -> Self {
        Self {
            heap: MinHeap::new(),
            seq: 0,
        }
    }
}

impl<const N: usize> Default for HeapTimerQueue<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> TimerQueue for HeapTimerQueue<N> {
    fn schedule(&mut self, t: TimedAction) -> Result<(), CapacityError> {
        let e = Entry {
            deadline: t.deadline,
            seq: self.seq,
            action: t.action,
        };
        self.heap.push(e)?;
        self.seq += 1;
        Ok(())
    }

    fn pop_due(&mut self, now: Nanos) -> Option<TimedAction> {
        if self.heap.peek()?.deadline > now {
            return None;
        }
        self.heap.pop().map(|e| TimedAction {
            deadline: e.deadline,
            action: e.action,
        })
    }

    fn next_deadline(&self) -> Option<Nanos> {
        self.heap.peek().map(|e| e.deadline)
    }

    fn len(&self) -> usize {
        self.heap.len()
    }
}

impl<const N: usize> fmt::Debug for HeapTimerQueue<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HeapTimerQueue")
            .field("len", &self.heap.len())
            .field("capacity", &N)
            .field("next_deadline", &self.next_deadline())
            .finish()
    }
}
