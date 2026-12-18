use macroquad::miniquad::conf::{LinuxBackend, LinuxX11Gl, Platform};
use macroquad::prelude::*;

use brickwall_game::audio::AudioEngine;
use brickwall_game::game::{
    FixedTimestep, GameState, HighScoreStore, InputLatch, InputState, VIRTUAL_HEIGHT,
    VIRTUAL_WIDTH, VirtualViewport,
};
use brickwall_game::physics::Vec2 as SimVec2;
use brickwall_game::powerups::DEFAULT_DROP_RNG_SEED;
use brickwall_game::render;

const SMOKE_FRAMES_ENV: &str = "BRICKWALL_SMOKE_FRAMES";
/// Optional comma-separated `WxH` window sizes (e.g. `1600x720,800x600,1280x720`)
/// cycled via `request_new_screen_size` during `BRICKWALL_SMOKE_FRAMES` verification runs.
const SMOKE_RESIZE_ENV: &str = "BRICKWALL_SMOKE_RESIZE";
/// Minimum horizontal cursor movement (logical window pixels) before pointer control
/// overrides paddle position, ignoring sub-pixel noise while preserving slow drags.
const POINTER_MOVE_EPSILON: f32 = 0.25;
/// Minimum change in logical window dimensions (pixels) treated as a resize event.
const WINDOW_RESIZE_EPSILON: f32 = 0.5;

/// Tracks horizontal desktop mouse movement across frames so pointer positioning
/// never teleports the paddle on startup, vertical-only cursor motion, window resizes,
/// or restore from minimized state.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct DesktopPointerTracker {
    last_screen_x: Option<f32>,
    last_window_size: Option<(f32, f32)>,
}

impl DesktopPointerTracker {
    fn sample(&mut self, screen_pos: SimVec2, viewport: &VirtualViewport) -> Option<f32> {
        if !viewport.is_valid() {
            self.last_screen_x = None;
            self.last_window_size = None;
            return None;
        }
        if !screen_pos.x.is_finite() || !screen_pos.y.is_finite() {
            return None;
        }

        let current_size = (viewport.window_width, viewport.window_height);
        let resized = match self.last_window_size {
            None => true,
            Some((prev_w, prev_h)) => {
                (current_size.0 - prev_w).abs() >= WINDOW_RESIZE_EPSILON
                    || (current_size.1 - prev_h).abs() >= WINDOW_RESIZE_EPSILON
            }
        };

        if resized {
            self.last_window_size = Some(current_size);
            self.last_screen_x = Some(screen_pos.x);
            return None;
        }

        match self.last_screen_x {
            None => {
                self.last_screen_x = Some(screen_pos.x);
                None
            }
            Some(prev_x) => {
                if (screen_pos.x - prev_x).abs() >= POINTER_MOVE_EPSILON {
                    self.last_screen_x = Some(screen_pos.x);
                    viewport
                        .screen_to_virtual_clamped(screen_pos)
                        .map(|pos| pos.x)
                } else {
                    None
                }
            }
        }
    }
}

fn env_var_non_empty(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| !v.is_empty())
}

fn preferred_linux_backend(has_x11_display: bool, has_wayland_display: bool) -> LinuxBackend {
    // Prefer X11 when DISPLAY is available (most mature miniquad Linux backend),
    // and select Wayland first on pure Wayland sessions where DISPLAY is unset
    // (avoiding miniquad 0.4's panic on XOpenDisplay() when libX11 is installed).
    if has_x11_display {
        LinuxBackend::X11WithWaylandFallback
    } else if has_wayland_display {
        LinuxBackend::WaylandWithX11Fallback
    } else {
        LinuxBackend::X11WithWaylandFallback
    }
}

fn window_conf() -> Conf {
    let linux_backend = preferred_linux_backend(
        env_var_non_empty("DISPLAY"),
        env_var_non_empty("WAYLAND_DISPLAY"),
    );

    Conf {
        window_title: "Brickwall Game".to_owned(),
        window_width: VIRTUAL_WIDTH as i32,
        window_height: VIRTUAL_HEIGHT as i32,
        window_resizable: true,
        high_dpi: true,
        platform: Platform {
            linux_backend,
            linux_x11_gl: LinuxX11Gl::GLXWithEGLFallback,
            linux_wm_class: "brickwall-game",
            ..Default::default()
        },
        ..Default::default()
    }
}

fn parse_smoke_frames(raw: Option<&str>) -> Option<u32> {
    raw.and_then(|v| v.trim().parse::<u32>().ok())
        .filter(|&frames| frames > 0)
}

fn parse_smoke_resize_targets(raw: Option<&str>) -> Vec<(f32, f32)> {
    let Some(spec) = raw else {
        return Vec::new();
    };
    spec.split(',')
        .filter_map(|entry| {
            let trimmed = entry.trim();
            let (raw_w, raw_h) = trimmed.split_once('x').or_else(|| trimmed.split_once('X'))?;
            let w = raw_w.trim().parse::<f32>().ok()?;
            let h = raw_h.trim().parse::<f32>().ok()?;
            if w.is_finite() && h.is_finite() && w >= 64.0 && h >= 64.0 {
                Some((w, h))
            } else {
                None
            }
        })
        .collect()
}

fn session_drop_rng_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.as_nanos() as u64) ^ d.as_secs().rotate_left(32))
        .unwrap_or(DEFAULT_DROP_RNG_SEED)
}

fn read_desktop_input(
    viewport: &VirtualViewport,
    pointer_tracker: &mut DesktopPointerTracker,
) -> InputState {
    let (mouse_x, mouse_y) = mouse_position();
    let pointer_x = pointer_tracker.sample(SimVec2::new(mouse_x, mouse_y), viewport);

    InputState {
        move_left: is_key_down(KeyCode::Left) || is_key_down(KeyCode::A),
        move_right: is_key_down(KeyCode::Right) || is_key_down(KeyCode::D),
        pointer_x,
        launch_or_fire: is_key_pressed(KeyCode::Space)
            || is_key_pressed(KeyCode::Enter)
            || is_mouse_button_pressed(MouseButton::Left),
        fire_held: is_key_down(KeyCode::Space)
            || is_key_down(KeyCode::Enter)
            || is_mouse_button_down(MouseButton::Left),
        pause_pressed: is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::P),
        restart_pressed: is_key_pressed(KeyCode::R),
        return_to_title_pressed: is_key_pressed(KeyCode::Backspace),
        mute_toggle_pressed: is_key_pressed(KeyCode::M),
        music_toggle_pressed: is_key_pressed(KeyCode::B),
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    // Desktop-only (Linux/Windows/macOS): disable touch-to-mouse emulation.
    simulate_mouse_with_touch(false);

    let smoke_frames = parse_smoke_frames(std::env::var(SMOKE_FRAMES_ENV).ok().as_deref());
    let smoke_resizes = if smoke_frames.is_some() {
        parse_smoke_resize_targets(std::env::var(SMOKE_RESIZE_ENV).ok().as_deref())
    } else {
        Vec::new()
    };
    let mut rendered_frames: u32 = 0;

    let high_score_store = HighScoreStore::default_desktop();
    let mut state = GameState::with_high_score(high_score_store.load_or_default());
    let session_seed = session_drop_rng_seed();
    state.seed_powerup_rng(session_seed);
    state
        .effects
        .seed_rng(session_seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let mut timestep = FixedTimestep::default();
    let mut input_latch = InputLatch::default();
    let mut pointer_tracker = DesktopPointerTracker::default();
    let render_assets = render::RenderAssets::load();
    let audio_engine = AudioEngine::start(state.audio_settings, state.phase);
    let mut last_audio_settings = state.audio_settings;
    let mut last_audio_phase = state.phase;

    loop {
        if let Some(limit) = smoke_frames
            && !smoke_resizes.is_empty()
        {
            let stride = (limit / (smoke_resizes.len() as u32 + 1)).max(1);
            if rendered_frames > 0 && rendered_frames.is_multiple_of(stride) {
                let idx = (rendered_frames / stride) as usize - 1;
                if let Some(&(target_w, target_h)) = smoke_resizes.get(idx) {
                    request_new_screen_size(target_w, target_h);
                }
            }
        }

        let viewport = VirtualViewport::fit(screen_width(), screen_height());
        if viewport.is_valid() {
            let raw_input = read_desktop_input(&viewport, &mut pointer_tracker);
            input_latch.push_frame_input(raw_input);

            let frame_dt = get_frame_time();
            timestep.advance(frame_dt, |fixed_dt| {
                let step_input = input_latch.take_step_input();
                state.update(fixed_dt, &step_input);
            });

            if state.audio_settings != last_audio_settings || state.phase != last_audio_phase {
                audio_engine.sync_settings(state.audio_settings, state.phase);
                last_audio_settings = state.audio_settings;
                last_audio_phase = state.phase;
            }
            if !state.audio.is_empty() {
                audio_engine.push_events(state.audio.drain());
            }

            if state.score.has_unsaved_high_score() {
                let _ = high_score_store.sync_score(&mut state.score);
            }
        } else {
            // Window is minimized or has degenerate dimensions: suspend simulation
            // and reset pointer/accumulator state to avoid ball loss or catch-up spikes.
            let _ = pointer_tracker.sample(SimVec2::ZERO, &viewport);
            timestep.reset();
        }

        render::render_frame_with_assets(&state, &viewport, &render_assets);
        next_frame().await;

        rendered_frames = rendered_frames.saturating_add(1);
        if let Some(limit) = smoke_frames
            && rendered_frames >= limit
        {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_conf_uses_cross_platform_desktop_defaults() {
        let conf = window_conf();
        assert_eq!(conf.window_title, "Brickwall Game");
        assert_eq!(conf.window_width, VIRTUAL_WIDTH as i32);
        assert_eq!(conf.window_height, VIRTUAL_HEIGHT as i32);
        assert!(conf.window_resizable);
        assert!(conf.high_dpi);
        assert!(!conf.fullscreen);
        assert_eq!(conf.platform.linux_x11_gl, LinuxX11Gl::GLXWithEGLFallback);
        assert_eq!(conf.platform.linux_wm_class, "brickwall-game");
    }

    #[test]
    fn linux_backend_selection_supports_x11_and_pure_wayland_sessions() {
        assert_eq!(
            preferred_linux_backend(true, false),
            LinuxBackend::X11WithWaylandFallback
        );
        assert_eq!(
            preferred_linux_backend(true, true),
            LinuxBackend::X11WithWaylandFallback
        );
        assert_eq!(
            preferred_linux_backend(false, true),
            LinuxBackend::WaylandWithX11Fallback
        );
        assert_eq!(
            preferred_linux_backend(false, false),
            LinuxBackend::X11WithWaylandFallback
        );
    }

    #[test]
    fn smoke_frames_parser_accepts_only_positive_integers() {
        assert_eq!(parse_smoke_frames(None), None);
        assert_eq!(parse_smoke_frames(Some("")), None);
        assert_eq!(parse_smoke_frames(Some("0")), None);
        assert_eq!(parse_smoke_frames(Some("-3")), None);
        assert_eq!(parse_smoke_frames(Some("abc")), None);
        assert_eq!(parse_smoke_frames(Some(" 5 ")), Some(5));
    }

    #[test]
    fn smoke_resize_parser_accepts_valid_dimensions_and_skips_invalid_entries() {
        assert!(parse_smoke_resize_targets(None).is_empty());
        assert!(parse_smoke_resize_targets(Some("")).is_empty());
        assert_eq!(
            parse_smoke_resize_targets(Some("1600x720, 800X600, bad, 0x500, 600x900")),
            vec![(1600.0, 720.0), (800.0, 600.0), (600.0, 900.0)]
        );
    }

    #[test]
    fn pointer_tracker_ignores_initial_position_vertical_motion_and_accumulates_slow_drags() {
        // Pillarboxed 1920x720 window: virtual canvas spans screen X in [320..1600] at scale 1.0.
        let vp = VirtualViewport::fit(1920.0, 720.0);
        let mut tracker = DesktopPointerTracker::default();

        // First sample establishes baseline without teleporting the paddle.
        assert_eq!(tracker.sample(SimVec2::new(600.0, 360.0), &vp), None);

        // Vertical-only movement does not emit horizontal pointer_x.
        assert_eq!(tracker.sample(SimVec2::new(600.0, 420.0), &vp), None);

        // Tiny sub-pixel horizontal moves accumulate until crossing POINTER_MOVE_EPSILON.
        assert_eq!(tracker.sample(SimVec2::new(600.15, 420.0), &vp), None);
        let slow_drag = tracker
            .sample(SimVec2::new(600.30, 420.0), &vp)
            .expect("accumulated sub-pixel move should emit virtual X");
        assert!((slow_drag - (600.30 - 320.0)).abs() < 1e-4);

        // Moving into left pillarbox clamps smoothly to virtual 0.0.
        let clamped_left = tracker
            .sample(SimVec2::new(50.0, 360.0), &vp)
            .expect("horizontal move into pillarbox should emit clamped X");
        assert!((clamped_left - 0.0).abs() < 1e-5);
    }

    #[test]
    fn pointer_tracker_rebaselines_on_window_resize_and_minimized_restore() {
        let mut tracker = DesktopPointerTracker::default();

        // Start in 1280x720 (exact 16:9).
        let vp_hd = VirtualViewport::fit(1280.0, 720.0);
        assert_eq!(tracker.sample(SimVec2::new(640.0, 360.0), &vp_hd), None);
        assert_eq!(
            tracker.sample(SimVec2::new(700.0, 360.0), &vp_hd),
            Some(700.0)
        );

        // Resize to letterboxed 800x600 (scale = 0.625, offset_x = 0): even though window-relative
        // cursor coordinate jumps during maximize/resize, the resize frame re-baselines without teleport.
        let vp_4_3 = VirtualViewport::fit(800.0, 600.0);
        assert_eq!(tracker.sample(SimVec2::new(200.0, 300.0), &vp_4_3), None);

        // Subsequent mouse movement maps cleanly using the resized 800x600 viewport scale.
        let mapped_4_3 = tracker
            .sample(SimVec2::new(400.0, 300.0), &vp_4_3)
            .expect("post-resize mouse movement should map to resized virtual X");
        assert!((mapped_4_3 - 640.0).abs() < 1e-4);

        // Minimize window (0x0 degenerate viewport): resets tracker safely.
        let vp_min = VirtualViewport::fit(0.0, 0.0);
        assert_eq!(tracker.sample(SimVec2::new(400.0, 300.0), &vp_min), None);

        // Restore to ultrawide 1920x720 (pillarbox offset_x = 320, scale = 1.0): first restored frame
        // re-baselines cleanly, then next movement maps accurately inside the pillarboxed canvas.
        let vp_wide = VirtualViewport::fit(1920.0, 720.0);
        assert_eq!(tracker.sample(SimVec2::new(960.0, 360.0), &vp_wide), None);
        let mapped_wide = tracker
            .sample(SimVec2::new(1020.0, 360.0), &vp_wide)
            .expect("post-restore mouse movement should map to pillarboxed virtual X");
        assert!((mapped_wide - 700.0).abs() < 1e-4);
    }
}
