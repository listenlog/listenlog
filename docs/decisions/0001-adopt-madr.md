---
status: accepted
date: 2026-12-29
decision-makers: Colin Wolff (owner)
---

# Record architectural decisions with MADR 4.0

## Context and Problem Statement

ListenLog spans multiple phases (offline CLI converter, remote API sync, TUI, and a self-hosted web/scrobbler hub). Without durable decision records, rejected alternatives and hard invariants (such as hash preimage rules or SQLite concurrency boundaries) are lost across sessions and agents.

## Decision Drivers

* Decisions and rejected options must survive conversational context resets.
* Consistency with sibling gaugeblock repositories (`rotameter`, `patchbay-ops`).
* Every decision should name a concrete verification gate (`Confirmation`).

## Considered Options

* MADR 4.0 records in `docs/decisions/` with an index
* Informal notes inside `SPEC-ARCHITECTURE.md` only
* No ADRs; rely on git commit messages

## Decision Outcome

Chosen option: "MADR 4.0 records in `docs/decisions/` with an index", because it preserves rationale, rejected alternatives, and verification gates alongside the canonical 9-document suite.

### Consequences

* Good, because settled architectural boundaries are never re-litigated from scratch.
* Bad, because significant pivots require writing a superseding ADR.

### Confirmation

`docs/decisions/README.md` indexes every `docs/decisions/NNNN-*.md` file, and every ADR contains YAML frontmatter (`status`, `date`, `decision-makers`) and a `Confirmation` section.
