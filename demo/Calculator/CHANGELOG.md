# Changelog

All notable changes to the CALC-01 PRO Calculator project will be documented in this file.

## [Unreleased]

### Added
- `[0000000b]` Implement bounded expression history with recall support (`src/engine/history.rs`), thousands-separated number/expression formatting and styled LCD display tokens (`src/engine/format.rs`), and full integration into `CalculatorEngine` (`src/engine/mod.rs`) and UI display binding (`src/ui/mod.rs`) with unit tests (including `1,248 × 4 = 4,992`).
- `[0000000a]` Implement sign toggle (`±`), percentage (`%`), decimal point (`.`), clear entry (`C`), all clear (`AC`), and repeated `=` evaluation in `CalculatorEngine` (`src/engine/mod.rs`) with unit tests.
- `[00000009]` Implement exact base-10 decimal arithmetic (`+`, `-`, `×`, `÷`) with 28-digit internal precision, display rounding, division-by-zero and overflow error handling (`src/engine/decimal.rs`), and calculator engine operation/evaluation state transitions (`src/engine/mod.rs`) with unit tests.
- `[00000007]` Initialize Cargo project with module layout (`engine`, `ui`, `theme`), Slint build integration (`build.rs`, `ui/app.slint`, `ui/theme.slint`), library/binary entry points (`src/lib.rs`, `src/main.rs`), and initial unit test.
