---
status: accepted
date: 2026-12-29
decision-makers: Colin Wolff (owner)
---

# Day-1 4-crate workspace with IO-free core and `ts-rs`

## Context and Problem Statement

ListenLog starts as a CLI (`v0.1.0`), grows a TUI (`v0.3.0`), and later adds an `axum` HTTP/scrobbler server + TypeScript 7.1 web console (`v0.4.0+`). We must decide whether to start with a single crate or bake structural seams and TypeScript type generation (`ts-rs`) in from the first commit.

## Decision Drivers

* Compiler-enforced purity for domain logic, parsers, normalizers, and deduplication.
* Clean future seam for `listenlog-server` without refactoring a monolithic crate.
* Type-safe Rust ↔ TypeScript 7.1 DTOs from Day 1 via `ts-rs`.

## Considered Options

* 4-crate workspace from Day 1 (`listenlog-core`, `listenlog-store-sqlite`, `listenlog-io`, `listenlog-cli`) + Day-1 `ts-rs` feature
* 2-crate workspace (`listenlog-core` + `listenlog-cli`), deferring `store-sqlite`, `io`, and `ts-rs`
* Single monolithic crate (`src/lib.rs` + `src/main.rs`)

## Decision Outcome

Chosen option: "4-crate workspace from Day 1 + Day-1 `ts-rs` feature", because establishing unidirectional crate boundaries and TS-compatible DTOs before the first commit prevents IO/SQLite leakage into pure logic and avoids painful cross-crate refactors when `listenlog-server` lands.

### Consequences

* Good, because `listenlog-core` is guaranteed free of `rusqlite`, `tokio`, `reqwest`, `zip`, `clap`, and `indicatif`, and `ProgressSink` lives in `core` for both `store-sqlite` and `io`.
* Good, because `listenlog-core::dto` types stay `ts-rs`-clean from the very first struct.
* Bad, because initial workspace setup has slightly more `Cargo.toml` boilerplate than a 1–2 crate layout.

### Confirmation

`cargo tree -p listenlog-core` contains none of `rusqlite`, `tokio`, `reqwest`, `axum`, `zip`, `clap`, or `indicatif`; `cargo test -p listenlog-core --features ts export_bindings` succeeds cleanly.
