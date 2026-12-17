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
