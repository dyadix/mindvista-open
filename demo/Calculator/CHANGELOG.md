# Changelog

All notable changes to the CALC-01 PRO Calculator project will be documented in this file.

## [Unreleased]

### Added
- `[00000010]` Build recessed dot-matrix `LcdDisplay` Slint widget (`ui/components/lcd_display.slint`) with beveled recessed dark-teal glass housing, bundled dot-matrix typography, bright cyan numbers, muted teal operators, error styling, and dynamic single-line/two-line overflow scaling; extend LCD theme tokens (`ui/theme.slint`, `src/theme/mod.rs`), add Rust LCD presentation adapter and scaling model (`src/ui/lcd.rs`), integrate into `MainWindow` (`ui/app.slint`, `src/ui/mod.rs`), and add unit and headless Slint tests.
- `[0000000e]` Bundle custom CALC-01 PRO dot-matrix TrueType font (`assets/fonts/Calc01DotMatrix.ttf`) embedded via Slint resource bundling (`build.rs`), expand CALC-01 PRO palette and circular button state palettes (`normal`, `hover`, `pressed`) across `digit`, `function`, `operator`, and `accent` variants (`ui/theme.slint`, `src/theme/mod.rs`), add reusable circular `CalcButton` component with tactile state transitions (`ui/components/calc_button.slint`, `ui/app.slint`), and add theme/font unit tests.
- `[0000000b]` Implement bounded expression history with recall support (`src/engine/history.rs`), thousands-separated number/expression formatting and styled LCD display tokens (`src/engine/format.rs`), and full integration into `CalculatorEngine` (`src/engine/mod.rs`) and UI display binding (`src/ui/mod.rs`) with unit tests (including `1,248 × 4 = 4,992`).
- `[0000000a]` Implement sign toggle (`±`), percentage (`%`), decimal point (`.`), clear entry (`C`), all clear (`AC`), and repeated `=` evaluation in `CalculatorEngine` (`src/engine/mod.rs`) with unit tests.
- `[00000009]` Implement exact base-10 decimal arithmetic (`+`, `-`, `×`, `÷`) with 28-digit internal precision, display rounding, division-by-zero and overflow error handling (`src/engine/decimal.rs`), and calculator engine operation/evaluation state transitions (`src/engine/mod.rs`) with unit tests.
- `[00000007]` Initialize Cargo project with module layout (`engine`, `ui`, `theme`), Slint build integration (`build.rs`, `ui/app.slint`, `ui/theme.slint`), library/binary entry points (`src/lib.rs`, `src/main.rs`), and initial unit test.
