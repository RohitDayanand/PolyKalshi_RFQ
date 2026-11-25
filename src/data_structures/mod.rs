//! Fixed-capacity, stack-backed containers. No heap, no hidden growth.
//!
//! All containers require `T: Copy`, so no element ever needs `Drop`, which keeps the
//! `MaybeUninit` bookkeeping trivially sound.

use core::fmt;

mod fixed_vec;
mod min_heap;
mod ring;

pub use fixed_vec::FixedVec;
pub use min_heap::MinHeap;
pub use ring::Ring;

/// Returned when a fixed container is full. Callers must decide: drop, reject, or halt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapacityError;

impl fmt::Display for CapacityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("fixed capacity exceeded")
    }
}
