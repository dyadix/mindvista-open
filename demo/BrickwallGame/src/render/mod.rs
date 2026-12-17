//! Macroquad 2D primitive rendering for the playfield, entities, HUD, and screen overlays.

pub mod hud;
pub mod overlays;
pub mod playfield;

pub use hud::{
    ActiveModulesHudData, BoostBadgeLayout, ComboHudLayout, HUD_COMBO_BOX_HEIGHT,
    HUD_COMBO_BOX_WIDTH, HUD_COMBO_CHAMFER_SIZE, HUD_INTEGRITY_ICON_GAP,
    HUD_INTEGRITY_ICON_HEIGHT, HUD_INTEGRITY_ICON_WIDTH, HUD_MARGIN_X, HUD_MODULE_LOW_TIME_SECONDS,
    HUD_MODULES_BAR_HEIGHT, HUD_PROGRESS_BAR_HEIGHT, HUD_PROGRESS_BAR_WIDTH, HUD_TOP_BAND_HEIGHT,
    HUD_TOP_ROW_HEIGHT, HudLayout, HudModuleEntry, IntegrityHudLayout, IntegritySlotLayout,
    ScoreHudData, SectorProgressHudLayout, collect_active_module_entries, compute_hud_layout,
    render_hud,
};
pub use overlays::{
    OVERLAY_CHAMFER_SIZE, OVERLAY_FOOTER_BAND_HEIGHT, OVERLAY_GAME_OVER_PANEL_HEIGHT,
    OVERLAY_GAME_OVER_PANEL_WIDTH, OVERLAY_HEADER_BAND_HEIGHT, OVERLAY_PANEL_MARGIN,
    OVERLAY_PAUSE_PANEL_HEIGHT, OVERLAY_PAUSE_PANEL_WIDTH, OVERLAY_PROGRESS_BAR_HEIGHT,
    OVERLAY_PROGRESS_BAR_WIDTH, OVERLAY_SECTOR_CLEAR_COMPACT_HEIGHT,
    OVERLAY_SECTOR_CLEAR_PANEL_HEIGHT, OVERLAY_SECTOR_CLEAR_PANEL_WIDTH,
    OVERLAY_TITLE_PANEL_HEIGHT, OVERLAY_TITLE_PANEL_WIDTH, OverlayKind, OverlayLayout, OverlayLine,
    OverlayLineRole, OverlayProgressBar, OverlayTone, SERVING_PROMPT_HEIGHT, SERVING_PROMPT_WIDTH,
    ServingPromptLayout, compute_overlay_layout, compute_serving_prompt_layout, render_overlay,
};
pub use playfield::{
    BrickDamagePips, DEFAULT_GRID_CELL_HEIGHT, DEFAULT_GRID_CELL_WIDTH,
    DEFAULT_GRID_MAJOR_INTERVAL, GridLine, LaserVisualLayout, PaddleTurretVisual,
    PaddleVisualLayout, PickupIconKind, PlayfieldGridConfig, PlayfieldGridLines,
    brick_crack_segments, brick_damage_pips, compute_laser_visual_layout,
    compute_paddle_visual_layout, compute_playfield_grid, compute_serve_aim_dots,
    pickup_icon_well, render_playfield_scene,
};

use macroquad::prelude::*;

use crate::game::{GameState, VirtualViewport};

const LETTERBOX_COLOR: Color = Color::new(0.02, 0.02, 0.03, 1.0);
const BG_COLOR: Color = Color::new(0.08, 0.09, 0.11, 1.0);

/// Builds a Macroquad `Camera2D` projecting the canonical 16:9 virtual canvas
/// (`0..virtual_width`, `0..virtual_height`, top-left origin) centered inside the window.
///
/// Uses full-window projection (`viewport: None`) so HiDPI scaling across Linux,
/// Windows, and macOS matches Macroquad's logical coordinate system identically.
pub fn create_virtual_camera(viewport: &VirtualViewport) -> Camera2D {
    if !viewport.is_valid() {
        return Camera2D::default();
    }

    Camera2D {
        target: vec2(viewport.virtual_width * 0.5, viewport.virtual_height * 0.5),
        zoom: vec2(
            2.0 * viewport.scale / viewport.window_width,
            2.0 * viewport.scale / viewport.window_height,
        ),
        offset: vec2(0.0, 0.0),
        rotation: 0.0,
        render_target: None,
        viewport: None,
    }
}

/// Renders one frame of the game inside the aspect-ratio letterboxed 16:9 virtual viewport.
pub fn render_frame(state: &GameState, viewport: &VirtualViewport) {
    set_default_camera();
    clear_background(LETTERBOX_COLOR);

    if !viewport.is_valid() {
        return;
    }

    let camera = create_virtual_camera(viewport);
    set_camera(&camera);

    // Fill the active 16:9 virtual canvas background.
    draw_rectangle(0.0, 0.0, viewport.virtual_width, viewport.virtual_height, BG_COLOR);

    playfield::render_playfield_scene(state);
    hud::render_hud(state);
    overlays::render_overlay(state);

    // Restore default screen-space camera and mask letterbox/pillarbox margins.
    set_default_camera();
    for bar in viewport.letterbox_bars() {
        if bar.width > 0.0 && bar.height > 0.0 {
            draw_rectangle(bar.x, bar.y, bar.width, bar.height, LETTERBOX_COLOR);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
    use crate::physics::Vec2 as SimVec2;

    fn project_virtual_to_screen(camera: &Camera2D, viewport: &VirtualViewport, pos: SimVec2) -> SimVec2 {
        let ndc = camera.matrix().transform_point3(vec3(pos.x, pos.y, 0.0));
        SimVec2::new(
            (ndc.x * 0.5 + 0.5) * viewport.window_width,
            (0.5 - ndc.y * 0.5) * viewport.window_height,
        )
    }

    #[test]
    fn virtual_camera_projection_matches_viewport_across_resized_aspect_ratios() {
        // Test exact 16:9, HiDPI-like 2x 16:9, ultrawide pillarbox, 4:3 letterbox,
        // portrait letterbox, and compact resized windows.
        let sizes = [
            (1280.0_f32, 720.0_f32),
            (2560.0, 1440.0),
            (1920.0, 720.0),
            (3440.0, 1440.0),
            (1024.0, 768.0),
            (800.0, 600.0),
            (600.0, 900.0),
            (320.0, 180.0),
        ];

        for (win_w, win_h) in sizes {
            let vp = VirtualViewport::fit(win_w, win_h);
            assert!(vp.is_valid(), "viewport {win_w}x{win_h} should be valid");

            let camera = create_virtual_camera(&vp);
            assert!(
                camera.viewport.is_none(),
                "full-window projection keeps HiDPI coordinates consistent across OSes"
            );

            // Top-left (0, 0), center, and bottom-right (1280, 720) must project to
            // the exact destination rectangle without Y-flip or aspect distortion.
            let probes = [
                SimVec2::new(0.0, 0.0),
                SimVec2::new(VIRTUAL_WIDTH * 0.5, VIRTUAL_HEIGHT * 0.5),
                SimVec2::new(VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                SimVec2::new(245.5, 610.25),
            ];

            for probe in probes {
                let projected = project_virtual_to_screen(&camera, &vp, probe);
                let expected = vp.virtual_to_screen(probe);
                assert!(
                    (projected.x - expected.x).abs() < 1e-3
                        && (projected.y - expected.y).abs() < 1e-3,
                    "mismatch at {win_w}x{win_h} for virtual ({}, {}): projected=({}, {}), expected=({}, {})",
                    probe.x,
                    probe.y,
                    projected.x,
                    projected.y,
                    expected.x,
                    expected.y
                );
            }

            // Letterbox bars + active canvas destination must tile the entire window without gaps.
            let bars = vp.letterbox_bars();
            let active_area = vp.destination.width * vp.destination.height;
            let bar_area: f32 = bars.iter().map(|b| b.width * b.height).sum();
            assert!(
                ((active_area + bar_area) - (win_w * win_h)).abs() < 1.0,
                "active canvas + letterbox bars must cover full {win_w}x{win_h} window"
            );
        }
    }

    #[test]
    fn virtual_camera_handles_minimized_degenerate_viewport_without_nan() {
        let minimized = VirtualViewport::fit(0.0, 0.0);
        assert!(!minimized.is_valid());
        let camera = create_virtual_camera(&minimized);
        assert!(camera.zoom.x.is_finite() && camera.zoom.y.is_finite());
        assert!(camera.target.x.is_finite() && camera.target.y.is_finite());
    }
}
