//! Single-threaded, zero-heap-allocation RFQ core.

pub mod data_structures;

pub use data_structures::{CapacityError, FixedVec, MinHeap, Ring};
