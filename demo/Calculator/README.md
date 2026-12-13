# CALC-01 PRO

A cross-platform desktop calculator inspired by classic dot-matrix hardware calculators, built with **Rust** and the **Slint** GUI framework.

## Features

- **Exact Base-10 Decimal Arithmetic**: Uses a fixed-precision base-10 decimal engine (up to 28 significant digits internally, rounded to 15 significant digits for display) to avoid IEEE-754 floating-point artifacts such as `0.1 + 0.2 != 0.3`.
- **Operations & Functions**:
  - Basic arithmetic: addition (`+`), subtraction (`-`), multiplication (`×`), division (`÷`)
  - Chained operations and repeated `=` evaluation
  - Sign toggle (`±`), percentage (`%`), decimal point (`.`), clear entry (`C`), all clear (`AC`), and single-character `Backspace`
  - Clean division-by-zero (`Error`) and numeric overflow (`Overflow`) handling with instant recovery
- **Dot-Matrix LCD Display**:
  - Recessed dark-teal LCD screen with a custom embedded TrueType dot-matrix font (`Calc01DotMatrix.ttf`)
  - Thousands-separated number formatting and styled expressions (e.g., `1,248 × 4 = 4,992`) with muted operator glyphs
  - Dynamic font scaling and automatic two-line stacking for long expressions
- **Tactile Hardware UI**:
  - Fixed-aspect `384×604` logical px window framing a rounded `360×580` charcoal chassis with a 4×5 circular button grid
  - Distinct normal, hover, and pressed button states synchronized with both pointer and keyboard input
  - Cross-platform bundled application icons (`.png`, `.ico`, `.svg`)
- **Keyboard & Clipboard Support**: Full physical keyboard control plus cross-platform copy/paste via `arboard`.

## Prerequisites

- **Rust toolchain (Edition 2024)**: Rust `1.85` or newer with `cargo` (install via [rustup](https://rustup.rs/)).
- **Platform build dependencies** (required by Slint and `arboard`):
  - **Linux**: C/C++ toolchain, `pkg-config`, and standard X11/Wayland/font development libraries (e.g., on Debian/Ubuntu: `build-essential pkg-config libfontconfig1-dev libxkbcommon-dev libwayland-dev libx11-dev libxcb-shape0-dev libxcb-xfixes0-dev`).
  - **macOS**: Xcode Command Line Tools (`xcode-select --install`).
  - **Windows**: Visual Studio Build Tools with the *Desktop development with C++* workload (MSVC toolchain).

## Building

From the `Calculator` project directory:

```bash
# Debug build
cargo build

# Optimized release build
cargo build --release
```

### Bundled Assets & Platform Binaries

- `build.rs` compiles `ui/app.slint` with `EmbedResourcesKind::EmbedFiles`, embedding the custom dot-matrix font (`assets/fonts/Calc01DotMatrix.ttf`) and window icon (`assets/icons/calc01-pro.png`) directly into the compiled binary. No external asset directory is required at runtime.
- On **Linux**, the application sets the XDG application ID (`calc01-pro`) for Wayland `app_id` and X11 `WM_CLASS`, embeds the PNG window icon for X11 (`_NET_WM_ICON`), and publishes the embedded icon over the Wayland `xdg-toplevel-icon-v1` protocol (supported by KDE Plasma 6, GNOME 48+, etc.) so the app icon renders even when launched directly via `cargo run`. For launcher integration and Wayland compositors without `xdg-toplevel-icon-v1`, install the Freedesktop `.desktop` entry and hicolor icons with:
  ```bash
  ./scripts/install-linux-desktop.sh
  ```
  (Use `./scripts/install-linux-desktop.sh --uninstall` to remove them, or pass `--data-dir` / `--exec` to customize paths.)
- On **Windows**, release builds enable `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` so the calculator launches as a native GUI application without spawning a console window.
- Output binaries are located at:
  - Debug: `target/debug/calculator` (`target\debug\calculator.exe` on Windows)
  - Release: `target/release/calculator` (`target\release\calculator.exe` on Windows)

## Running

```bash
# Run in debug mode
cargo run

# Run in release mode (recommended for everyday use)
cargo run --release
```

You can also execute the compiled binary directly after building:

```bash
./target/release/calculator
```

## Testing

The test suite covers the decimal arithmetic engine, formatting and expression history, theme and bundled font/icon assets, keyboard/clipboard integration, and headless Slint UI rendering and pointer interaction tests.

```bash
# Run the full test suite
cargo test

# Run tests for a specific module
cargo test engine::
cargo test theme::
cargo test ui::

# Show test output for debugging
cargo test -- --nocapture
```

> **Note:** UI and pointer-interaction tests use Slint's built-in headless software renderer and an in-memory clipboard backend, so `cargo test` runs cleanly in CI and headless environments without requiring a display server.

## Keyboard Shortcuts

| Action | Keys |
| --- | --- |
| Digits | `0`–`9` |
| Decimal point | `.` |
| Add | `+` |
| Subtract | `-`, `−` |
| Multiply | `*`, `×`, `x`, `X` |
| Divide | `/`, `÷` |
| Percent | `%` |
| Evaluate (`=`) | `Enter`, `Return`, `=` |
| Delete last character | `Backspace` |
| Clear Entry (`C`) | `Delete` |
| All Clear (`AC`) | `Escape` |
| Copy display value | `Ctrl+C` (Linux/Windows), `Cmd+C` (macOS), `Ctrl+Insert` |
| Paste numeric value | `Ctrl+V` (Linux/Windows), `Cmd+V` (macOS), `Shift+Insert` |

Pasted values automatically normalize whitespace, thousands separators (`,`), Unicode minus signs (`−`), and scientific notation. Copying is disabled while the calculator is in an `Error` or `Overflow` state.

## Project Structure

```text
Calculator/
├── Cargo.toml                  # Package manifest (Rust 2024, slint, arboard)
├── build.rs                    # Slint UI compilation with embedded resources
├── CHANGELOG.md                # Project changelog
├── assets/
│   ├── fonts/
│   │   └── Calc01DotMatrix.ttf # Bundled dot-matrix TrueType font
│   ├── icons/
│   │   ├── calc01-pro.png      # Embedded runtime window icon
│   │   ├── calc01-pro.ico      # Windows icon asset
│   │   └── calc01-pro.svg      # Vector source icon
│   └── linux/
│       └── calc01-pro.desktop  # Freedesktop desktop entry (Icon/StartupWMClass=calc01-pro)
├── scripts/
│   └── install-linux-desktop.sh # User-space Linux .desktop and hicolor icon installer
├── ui/
│   ├── app.slint               # MainWindow, FocusScope, and top-level layout
│   ├── theme.slint             # CALC-01 PRO color palette and typography tokens
│   └── components/
│       ├── calc_button.slint   # Circular tactile button with hover/pressed states
│       ├── chassis_frame.slint # Layered beveled hardware chassis frame
│       ├── keypad.slint        # 4×5 circular button grid
│       └── lcd_display.slint   # Recessed dot-matrix LCD widget with overflow scaling
└── src/
    ├── main.rs                 # Desktop binary entry point
    ├── lib.rs                  # Library root exporting engine, theme, and ui
    ├── engine/                 # Exact decimal math, state machine, formatting, history
    ├── theme/                  # Palette, geometry, and asset constants
    └── ui/                     # Slint controller, LCD adapter, keypad, keyboard, clipboard, window
```
