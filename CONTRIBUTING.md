# Contributing to ListenLog

## Toolchains

- **Rust**: `stable` (`rustc >= 1.85`, edition `2024`; tested with `rustc 1.100.0`)
- **Spec & Task Suite**: `chalkline`, `storypole` (`.gaugeblock/`)
- **Web Console** *(Phase 3)*: Node.js LTS (`>= 22`), `pnpm`, `Vite`, `TypeScript 7.1`

## Spec-Driven Workflow

1. All architectural changes begin in the canonical docs (`PROJECT.md`, `docs/SPEC-ARCHITECTURE.md`, `docs/SPEC-API.md`, `DESIGN.md`).
2. Audit documentation integrity before committing:
   ```bash
   chalkline docs check -d .
   ```
3. Track implementation tasks in `storypole` (`LL-*` tickets) under `.gaugeblock/storypole/`.
4. Keep `listenlog-core` pure: zero OS, filesystem, SQLite, or HTTP dependencies.
5. Regenerate TypeScript bindings whenever `listenlog-core::dto` changes:
   ```bash
   cargo test -p listenlog-core --features ts export_bindings
   ```

## Verification Before PR / Commit

```bash
chalkline docs check -d .
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Privacy Rule

**Never commit real personal listening history exports** (`*.zip`, `*.sqlite`, `watch-history.json`, or API keys). Unit and integration tests must use small, synthetic fixtures under `fixtures/`.
