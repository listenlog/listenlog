# Architecture Decision Records (`docs/decisions/`)

ListenLog records architecturally significant decisions using [MADR 4.0](https://adr.github.io/madr/).

| ADR | Title | Status | Date |
| --- | --- | --- | --- |
| [0001](./0001-adopt-madr.md) | Record architectural decisions with MADR 4.0 | accepted | 2026-12-29 |
| [0002](./0002-four-crate-workspace-and-core-purity.md) | Day-1 4-crate workspace with IO-free core and `ts-rs` | accepted | 2026-12-29 |
| [0003](./0003-rusqlite-wal-and-immutable-raw-ledger.md) | `rusqlite` WAL store with immutable `raw_events` ledger and BLAKE3 hashing | accepted | 2026-12-29 |
| [0004](./0004-single-deterministic-dedupe-and-interval-matching.md) | Single deterministic dedupe path with interval-vs-point clustering | accepted | 2026-12-29 |
| [0005](./0005-timestamp-bounded-api-sync.md) | Timestamp-bounded resumable cursors for remote API sync | accepted | 2026-12-29 |
| [0006](./0006-aurral-single-zip-export-and-null-duration-floor.md) | Aurral single-ZIP export with `COALESCE` duration floor | accepted | 2026-12-29 |
| [0007](./0007-decentralized-media-enrichment-and-local-cache.md) | Decentralized media enrichment and local `media/` cache | accepted | 2026-12-29 |
| [0008](./0008-server-architecture-and-security-model.md) | Server architecture, security model, and single-binary deployment (`listenlog-server`) | accepted | 2026-12-29 |
