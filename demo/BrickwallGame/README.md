# Brickwall Game

Cross-platform desktop brick-breaker arcade game written in **Rust** with **Macroquad** (`0.4`).

- **Supported platforms:** Desktop only — **Linux** (X11 & Wayland), **Windows** (MSVC & GNU), and **macOS** (Apple Silicon & Intel). Touch controls are disabled.
- **Self-contained binary:** Built-in industrial sector blueprints under `assets/sectors/` are embedded at compile time (`include_str!`), so the compiled executable runs from any working directory without external asset files.
- **Decoupled architecture:** Pure game logic (`audio`, `game`, `physics`, `levels`, `powerups`) is decoupled from Macroquad rendering (`render`, gated by the default `render` Cargo feature) so simulation and audio synthesis/mixing tests run headlessly without a GPU or display server.

---

## Prerequisites

- **Rust toolchain:** Rust `1.85+` (Edition `2024`), installed via [rustup](https://rustup.rs/).
- **Graphics driver:** OpenGL 2.2/3 (Linux/Windows) or Metal/OpenGL (macOS).

---

## Cross-Platform Build & Run Instructions

All commands below assume your working directory is this project root (where `Cargo.toml` resides).

### Linux (X11 & Wayland)

No C/C++ compiler or X11/OpenGL `-dev` header packages are needed at compile time — `miniquad` links only `libc`/`libm` and dynamically loads display and OpenGL/EGL libraries at runtime.

Runtime shared libraries required on minimal Linux installations:

- **X11 sessions** (`DISPLAY` set): `libX11`, `libXi`, `libxkbcommon`, and `libGL` (or `libEGL`)
  - Debian / Ubuntu: `sudo apt install libx11-6 libxi6 libxkbcommon0 libgl1`
  - Fedora: `sudo dnf install libX11 libXi libxkbcommon mesa-libGL`
  - Arch Linux: `sudo pacman -S libx11 libxi libxkbcommon mesa`
- **Pure Wayland sessions** (`WAYLAND_DISPLAY` set, `DISPLAY` unset): `libwayland-client`, `libwayland-egl`, `libEGL`, `libxkbcommon` (and optionally `libdecor-0` for client-side window decorations)
  - Debian / Ubuntu: `sudo apt install libwayland-client0 libwayland-egl1 libegl1 libxkbcommon0 libdecor-0-0`
  - Fedora: `sudo dnf install wayland-libs-client wayland-libs-egl mesa-libEGL libxkbcommon libdecor`
  - Arch Linux: `sudo pacman -S wayland mesa libxkbcommon libdecor`
- **Audio (optional runtime shared library):** `libpulse-simple.so.0` (PulseAudio / PipeWire-Pulse, preferred) or `libasound.so.2` (ALSA fallback), dynamically loaded at runtime — no `libasound2-dev` or `pkg-config` needed at compile time. If neither is available, audio degrades silently without error.

Build and run:

```bash
# Development build & run
cargo run

# Optimized release build & run
cargo build --release
./target/release/brickwall_game
```

> **Display backend selection:** On Linux, the executable automatically selects `X11WithWaylandFallback` when `DISPLAY` is set and `WaylandWithX11Fallback` on pure Wayland sessions where `DISPLAY` is unset. To force pure Wayland on a dual XWayland desktop, run `env -u DISPLAY ./target/release/brickwall_game`.

---

### Windows (MSVC & GNU)

Macroquad uses native Win32 windowing and OpenGL (`winapi`). Both official Rust Windows targets are supported:

1. **MSVC toolchain (recommended, `x86_64-pc-windows-msvc`):**
   - Install the [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the **Desktop development with C++** workload (or Windows SDK + MSVC linker).
   - Install Rust via `rustup-init.exe` (defaults to `x86_64-pc-windows-msvc`).
2. **GNU toolchain (`x86_64-pc-windows-gnu`):**
   - Install MSYS2 / MinGW-w64 and select the `x86_64-pc-windows-gnu` toolchain via `rustup`.

Build and run (PowerShell or Command Prompt):

```powershell
# Development build & run
cargo run

# Optimized release build & run
cargo build --release
.\target\release\brickwall_game.exe
```

#### Cross-compiling a Windows binary from Linux

If you have `mingw-w64` installed on Linux (e.g., `sudo apt install mingw-w64`):

```bash
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
# Output: target/x86_64-pc-windows-gnu/release/brickwall_game.exe
```

---

### macOS (Apple Silicon & Intel)

Macroquad uses Cocoa windowing and links Apple's `MetalKit` framework via `miniquad`.

1. Install Xcode Command Line Tools:
   ```bash
   xcode-select --install
   ```
2. Install Rust via `rustup` (uses `aarch64-apple-darwin` on Apple Silicon or `x86_64-apple-darwin` on Intel).

Build and run:

```bash
# Development build & run
cargo run

# Optimized release build & run
cargo build --release
./target/release/brickwall_game
```

To build for the other macOS architecture on macOS:

```bash
# Intel binary on Apple Silicon (or vice versa with aarch64-apple-darwin)
rustup target add x86_64-apple-darwin
cargo build --release --target x86_64-apple-darwin
```

---

## Testing & Verification

### Automated Unit & Integration Tests

```bash
# Pure game logic only (no Macroquad/display dependencies — ideal for headless CI)
cargo test --no-default-features

# Full test suite (pure game logic + HUD/overlay/playfield/camera rendering + binary config)
cargo test

# Lint check for both feature configurations
cargo clippy --all-targets -- -D warnings
cargo clippy --no-default-features --all-targets -- -D warnings
```

### Automated Desktop Smoke & Window Resize Verification

The binary supports opt-in environment variables for automated smoke testing on a live desktop display:

```bash
# Render 10 frames and exit cleanly
BRICKWALL_SMOKE_FRAMES=10 cargo run --release

# Cycle through ultrawide (pillarbox), 4:3 (letterbox), portrait, and 16:9 sizes
BRICKWALL_SMOKE_FRAMES=20 \
BRICKWALL_SMOKE_RESIZE=1600x720,800x600,600x800,1280x720 \
./target/release/brickwall_game
```

---

## Desktop Controls

| Action | Keys / Mouse |
| --- | --- |
| Move paddle | `Left` / `Right`, `A` / `D`, or horizontal mouse movement |
| Start / Serve ball / Fire `LASER [EXT]` | `Space`, `Enter`, or Left Mouse Button (hold to sustain laser fire) |
| Pause / Resume | `Esc` or `P` |
| Mute / Unmute all audio | `M` |
| Toggle background audio (BGM) | `B` |
| Restart run | `R` |
| Return to Title (from Pause / Game Over) | `Backspace` (or `Esc` on Game Over) |

---

## Arcade Audio & Mute Controls

- **Self-contained procedural audio:** All arcade sound effects (wall & paddle bounces, ball launch, material-distinct brick cracks and combo-pitched brick shatters, steel-grate deflection clangs, `LASER [EXT]` volleys, power-up pickup arpeggios, ball miss, Sector Clear fanfare, Game Over cadence) and an optional seamless 8-second looping industrial synth background track are synthesized procedurally into 44.1 kHz stereo PCM with zero external sound files.
- **In-game controls:** Press `M` at any time to mute/unmute all audio, or `B` to toggle background music independently while keeping arcade SFX active. The live audio state (`AUDIO // ON [M]  BGM: ON [B]`, `SFX ONLY`, or `MUTED`) is displayed in the top-right HUD band.
- **Cross-platform playback:** Uses runtime-loaded PulseAudio/PipeWire-Pulse (`libpulse-simple.so.0`) with ALSA (`libasound.so.2`) fallback on Linux, native `winmm.dll` (`waveOut`) on Windows, and native `AudioToolbox.framework` (`AudioQueue`) on macOS. Set `BRICKWALL_DISABLE_AUDIO=1` to force silent no-op audio during headless or automated runs.

---

## Window Resizing & HiDPI Behavior

- **Canonical 16:9 virtual canvas (`1280×720`):** The window opens resizable at `1280×720` with `high_dpi: true`. On every frame, `VirtualViewport::fit(screen_width(), screen_height())` computes a uniform scale factor and centered destination rectangle:
  - **Exact 16:9** (e.g., `1280×720`, `1920×1080`, `2560×1440`): fills the entire window with zero borders.
  - **Wider than 16:9** (e.g., `1920×720`, `2560×1080`, `3440×1440`): centers the playfield with dark **pillarbox** bars on the left and right.
  - **Taller/narrower than 16:9** (e.g., `1024×768`, `800×600`, `600×900`): centers the playfield with dark **letterbox** bars on the top and bottom.
- **HiDPI consistency:** `create_virtual_camera` uses full-window logical projection (`viewport: None`) so rendering, HUD/overlay text, and `mouse_position()` stay aligned across 1× and Retina/HiDPI displays on Linux, Windows, and macOS.
- **Resize-safe pointer tracking:** `DesktopPointerTracker` re-baselines cursor position whenever window dimensions change (resize, maximize, tiling snap, or restore from minimized), preventing spurious paddle teleports while immediately resuming accurate virtual-coordinate mapping on the next mouse move. Moving the cursor into pillarbox/letterbox margins clamps smoothly to the playfield walls.
- **Minimized window & drag-stall protection:** When the window is minimized (`0×0` / invalid viewport), simulation advancement is suspended and the fixed-timestep accumulator is reset so the player cannot lose lives while minimized. Long OS modal resize-drag stalls are also clamped by `FixedTimestep` (`DEFAULT_MAX_FRAME_DT = 0.25s`, max 8 fixed 60 Hz steps per frame).

---

## High-Score Persistence

High scores are stored atomically in a human-readable `high_score.dat` file inside the standard per-user application data directory for each OS:

- **Linux:** `$XDG_DATA_HOME/brickwall-game/high_score.dat` (or `~/.local/share/brickwall-game/high_score.dat`)
- **Windows:** `%LOCALAPPDATA%\BrickwallGame\high_score.dat` (falls back to `%APPDATA%` / `%USERPROFILE%\AppData\Local`)
- **macOS:** `~/Library/Application Support/BrickwallGame/high_score.dat`
