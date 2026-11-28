# Polymarket/Kalshi RFQ Engine

[![CI](https://github.com/RohitDayanand/PolyKalshi_RFQ/actions/workflows/ci.yml/badge.svg)](https://github.com/RohitDayanand/PolyKalshi_RFQ/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/rust-stable%20%7C%20edition%202024-orange)](https://www.rust-lang.org)

Maker-side quoting core for Polymarket and Kalshi, and the follow-on to [PolyKalshi_Client](https://github.com/RohitDayanand/PolyKalshi_Client), the WebSocket client for live order books on both venues. That library streams the market. This one decides the quote.

The crate is `rfq_engine`. The core is synchronous and fully deterministic.

`CoreLoop::poll` takes the rings and a `now: Nanos`. The same inputs produce the same actions. The hot path is one thread, integer ticks, and fixed-capacity buffers. After startup it does not allocate and it does not dispatch through `dyn`.

## Venue adapters — pending

This crate is the quoting core. A venue adapter is what turns it into a service, and that work is still ahead.

A live quoter needs a venue adapter on each side of the core: decode the session into `RfqEvent` and `PositionEvent`, and encode `Action` back onto the wire. Those adapters are the critical missing piece. Planned first:

- **Polymarket US** — FIX-based RFQ
- **Kalshi** — RFQ

The in-tree rings are the stand-in those adapters will feed. In production each ring becomes an SPSC queue with the core thread as the only consumer. `push` / `pop` keep the same shape. Until an adapter exists, `SpreadEngine` and `RecordingSink` are the reference strategy and the reference sink.

## Features

- **Fully deterministic.** Time is an argument. Equal deadlines fire in insertion order. Replaying a recorded ring with the same clock reproduces the action stream.
- **Synchronous hot path.** One thread polls. The loop orders position updates, then timers, then a single RFQ.
- **Position before price.** Each poll drains the position ring completely, fires due timers, then takes at most one RFQ. A quote is priced off current risk, including last-look exposure that has not filled yet.
- **Zero allocation after startup.** Rings, the timer heap, live quotes, and the action buffer are fixed-capacity and `Copy`. Large structures may be boxed once at startup. `tests/no_alloc.rs` fails the build if `poll` allocates.
- **Static dispatch.** `CoreLoop` and `Dispatcher` are generic over `RfqEngine` and `TimerQueue`. Strategy calls are monomorphized.
- **Risk the strategy cannot corrupt.** Only the dispatcher writes `EngineState`. The engine receives `&EngineState`. A last look is reserved before `accept` and released if the engine rejects.
- **Lazy quote expiry.** Sending a quote schedules a `PullQuote` at `expires_at`. When the timer comes due, a quote that is already gone is dropped. Schedule and pop stay O(log n), with no scan of the heap to cancel.

## Architecture

```text
rfq ring ──────┐                                   ┌── ActionSink (gateway)
               ├─► CoreLoop::poll ─► Dispatcher ───┤
position ring ─┘        │            │  1. update EngineState
                        │            │  2. route → RfqEngine::{quote,cancel,accept}
                        │            │  3. apply action side-effects to state
                        │            │  4. RfqEngine::timer → TimerQueue
                        └─ due timers ◄──────────────┘
```

| Event | State first | Engine |
| --- | --- | --- |
| `Rfq::Request` | `rfqs_seen++` | `quote` |
| `Rfq::Cancel` | — | `cancel` |
| `Position::LastLook` | reserve pending exposure | `accept` |
| `Position::Fill` | pending → net, cash | state only |
| `Position::QuoteGone` | untrack quote | state only |

Fixed bounds: 256 instruments, 1,024 live quotes, 64 actions per event. A full buffer returns an error. Capacities stay fixed.

Prices and quantities are integer newtypes (`Px`, `Qty`). The side on every order and fill is the dealer's side.

## Development

```bash
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
cargo fmt --all -- --check
```

[CI](.github/workflows/ci.yml) runs those three on every push to `main` and every pull request. The status badge above tracks that workflow. `lefthook.yml` runs format and Clippy before commit, and the test suite before push.

Requires Rust stable with edition 2024 (1.85 or newer).
