# AGENTS.md — ListenLog Engineering Guardrails

Instructions and hard invariants for AI agents and contributors working in `listenlog`.

## 1. Hard Boundaries

- **Spec-first**: Never invent public CLI flags, SQLite columns, or API routes that are not specified in `docs/SPEC-ARCHITECTURE.md` or `docs/SPEC-API.md`. Update the spec first.
- **Core purity**: `listenlog-core` MUST remain strictly free of `rusqlite`, `tokio`, `reqwest`, `axum`, `zip`, `clap`, `indicatif`, and direct filesystem/network I/O.
- **Safety**: `#![forbid(unsafe_code)]` in all workspace crates. Zero `.unwrap()` or `.expect()` in non-test code.
- **Privacy**: Never read, log, or commit user listening exports (`*.zip`, `*.sqlite`, `.env`, `credentials.toml`) or API secrets (`LASTFM_API_KEY`, `LASTFM_API_SECRET`, `LASTFM_SESSION_KEY`, `LISTENBRAINZ_TOKEN`, `KOITO_TOKEN`, `LISTENLOG_API_TOKEN`, `LISTENLOG_SCROBBLE_TOKEN`).
- **Provenance immutability**: Never mutate or delete rows in `raw_events` during deduplication. Deduplication only materializes `listens` and `listen_sources`.
- **Hard 250-Line File Limit**: Keep production source files modular and under 250 lines; split cohesive submodules rather than growing monoliths.
- **Zero Inline Scope Creep**: Do not implement out-of-scope features inline; capture discovered work with `storypole defer` (or `storypole add`).

## 2. Crate Dependency Direction

Allowed edges only:
- `listenlog-core` → *(no workspace deps)*
- `lastfm-api` → *(no workspace deps; standalone publishable crate)*
- `listenbrainz-api` → *(no workspace deps; standalone publishable crate)*
- `listenlog-store-sqlite` → `listenlog-core`
- `listenlog-io` → `listenlog-core`, `lastfm-api`, `listenbrainz-api`
- `listenlog-server` → `listenlog-core`, `listenlog-store-sqlite`, `listenlog-io`
- `listenlog-cli` → `listenlog-core`, `listenlog-store-sqlite`, `listenlog-io`, `listenlog-server` *(optional `server` feature, default on)*

## 3. Verification Gates

Run before marking any `storypole` ticket complete:
1. `chalkline docs check -d .`
2. `cargo fmt --all -- --check`
3. `cargo clippy --workspace --all-targets -- -D warnings`
4. `cargo test --workspace`
5. When `listenlog-core::dto` changes: `cargo test -p listenlog-core --features ts export_bindings`
6. Once `web/` is scaffolded (Phase 3a): `cd web && bun run typecheck && bun run build`
