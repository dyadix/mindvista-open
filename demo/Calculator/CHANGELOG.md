# Changelog

All notable changes to the CALC-01 PRO Calculator project will be documented in this file.

## [Unreleased]

### Added
- `[00000009]` Implement exact base-10 decimal arithmetic (`+`, `-`, `×`, `÷`) with 28-digit internal precision, display rounding, division-by-zero and overflow error handling (`src/engine/decimal.rs`), and calculator engine operation/evaluation state transitions (`src/engine/mod.rs`) with unit tests.
- `[00000007]` Initialize Cargo project with module layout (`engine`, `ui`, `theme`), Slint build integration (`build.rs`, `ui/app.slint`, `ui/theme.slint`), library/binary entry points (`src/lib.rs`, `src/main.rs`), and initial unit test.
