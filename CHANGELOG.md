# Changelog

All notable changes to **ListenLog** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- Initialized repository with `.gaugeblock/` and `storypole` (`LL` prefix).
- Authored canonical 9-document specification suite (`PROJECT.md`, `docs/SPEC-ARCHITECTURE.md`, `docs/SPEC-API.md`, `DESIGN.md`, `docs/ROADMAP.md`, `README.md`, `CONTRIBUTING.md`, `CHANGELOG.md`, `AGENTS.md`).
- Completed EGM review (`egm-design`, `egm-implementation-readiness`, `egm-zoom-out`) and refined specifications with canonical `source_event_hash` framing, interval-vs-point deduplication, timestamp-bounded API sync cursors, and Phase 3 single-writer SQLite concurrency guarantees.
