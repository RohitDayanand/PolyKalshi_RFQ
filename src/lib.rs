//! Single-threaded, zero-heap-allocation RFQ core.
//!
//! # Allocation policy
//! Nothing on the hot path touches the heap. Every "vector" in the interface is a
//! [`FixedVec`] with a compile-time capacity, owned by the caller and passed in as an
//! out-parameter. Large structures (state, rings, timer heap) may be boxed **once** at
//! startup; after that the core loop never allocates. `tests/no_alloc.rs` enforces this
//! with a counting global allocator.
//!
//! # Data flow
//! ```text
//!  rfq ring ──────┐                                   ┌── ActionSink (gateway)
//!                 ├─► CoreLoop::poll ─► Dispatcher ───┤
//!  position ring ─┘        │            │  1. update EngineState
//!                          │            │  2. route → RfqEngine::{quote,cancel,accept}
//!                          │            │  3. apply action side-effects to state
//!                          │            │  4. RfqEngine::timer → TimerQueue
//!                          └─ due timers ◄──────────────┘
//! ```

pub mod core_loop;
pub mod data_structures;
pub mod dispatch;
pub mod engine;
pub mod state;
pub mod testkit;
pub mod timer;
pub mod types;

pub use core_loop::{ActionSink, CoreLoop, PollStats};
pub use data_structures::{CapacityError, FixedVec, MinHeap, Ring};
pub use dispatch::Dispatcher;
pub use engine::{
    Actions, EngineError, EngineResult, MAX_ACTIONS_PER_EVENT, RfqEngine, TimedActions,
};
pub use state::{EngineState, LiveQuote, Position};
pub use timer::{HeapTimerQueue, TimedAction, TimerQueue};
pub use types::*;
