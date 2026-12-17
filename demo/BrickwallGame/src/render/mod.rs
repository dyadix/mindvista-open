//! Macroquad 2D primitive rendering for the playfield, entities, and HUD.

pub mod hud;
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
pub use playfield::{
    BrickDamagePips, DEFAULT_GRID_CELL_HEIGHT, DEFAULT_GRID_CELL_WIDTH,
    DEFAULT_GRID_MAJOR_INTERVAL, GridLine, LaserVisualLayout, PaddleTurretVisual,
    PaddleVisualLayout, PickupIconKind, PlayfieldGridConfig, PlayfieldGridLines,
    brick_crack_segments, brick_damage_pips, compute_laser_visual_layout,
    compute_paddle_visual_layout, compute_playfield_grid, compute_serve_aim_dots,
    pickup_icon_well, render_playfield_scene,
};

use macroquad::prelude::*;

use crate::game::{GamePhase, GameState, ResumePhase, VirtualViewport, format_score};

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

    let area = state.playfield.area;
    playfield::render_playfield_scene(state);

    hud::render_hud(state);

    match state.phase {
        GamePhase::Title => draw_title_overlay(state),
        GamePhase::Serving => {
            let prompt = "PRESS SPACE OR CLICK TO LAUNCH";
            let dims = measure_text(prompt, None, 22, 1.0);
            let center = area.center();
            draw_text(
                prompt,
                center.x - dims.width * 0.5,
                center.y + 40.0,
                22.0,
                Color::new(0.98, 0.68, 0.25, 0.90),
            );
        }
        GamePhase::Playing => {}
        GamePhase::Paused => draw_paused_overlay(state),
        GamePhase::SectorClear => draw_sector_clear_overlay(state),
        GamePhase::GameOver => draw_game_over_overlay(state),
    }

    // Restore default screen-space camera and mask letterbox/pillarbox margins.
    set_default_camera();
    for bar in viewport.letterbox_bars() {
        if bar.width > 0.0 && bar.height > 0.0 {
            draw_rectangle(bar.x, bar.y, bar.width, bar.height, LETTERBOX_COLOR);
        }
    }
}

/// Renders a clean minimal Title/Start overlay centered over the playfield.
fn draw_title_overlay(state: &GameState) {
    let area = state.playfield.area;
    let center = area.center();
    let panel_w = 600.0;
    let panel_h = 156.0;
    let panel_x = center.x - panel_w * 0.5;
    let panel_y = center.y - panel_h * 0.5;

    let panel_bg = Color::new(0.08, 0.10, 0.12, 0.92);
    let accent = Color::new(0.98, 0.68, 0.25, 1.0);
    let primary = Color::new(0.95, 0.96, 0.98, 1.0);
    let muted = Color::new(0.65, 0.70, 0.76, 1.0);

    draw_rectangle(panel_x, panel_y, panel_w, panel_h, panel_bg);
    draw_rectangle_lines(panel_x, panel_y, panel_w, panel_h, 2.0, accent);

    let title = "BRICKWALL GAME";
    let title_dims = measure_text(title, None, 34, 1.0);
    draw_text(
        title,
        center.x - title_dims.width * 0.5,
        panel_y + 48.0,
        34.0,
        accent,
    );

    let start_prompt = "PRESS SPACE, ENTER, OR CLICK TO START";
    let start_dims = measure_text(start_prompt, None, 20, 1.0);
    draw_text(
        start_prompt,
        center.x - start_dims.width * 0.5,
        panel_y + 92.0,
        20.0,
        primary,
    );

    let controls = "MOVE: A/D, ARROWS, OR MOUSE   PAUSE: P / ESC";
    let controls_dims = measure_text(controls, None, 17, 1.0);
    draw_text(
        controls,
        center.x - controls_dims.width * 0.5,
        panel_y + 128.0,
        17.0,
        muted,
    );
}

/// Renders a clean minimal Pause overlay over the frozen playfield.
fn draw_paused_overlay(state: &GameState) {
    let area = state.playfield.area;
    draw_rectangle(
        area.x,
        area.y,
        area.width,
        area.height,
        Color::new(0.04, 0.05, 0.07, 0.55),
    );

    let center = area.center();
    let panel_w = 560.0;
    let panel_h = 156.0;
    let panel_x = center.x - panel_w * 0.5;
    let panel_y = center.y - panel_h * 0.5;

    let panel_bg = Color::new(0.08, 0.10, 0.12, 0.94);
    let accent = Color::new(0.98, 0.68, 0.25, 1.0);
    let primary = Color::new(0.95, 0.96, 0.98, 1.0);
    let muted = Color::new(0.65, 0.70, 0.76, 1.0);

    draw_rectangle(panel_x, panel_y, panel_w, panel_h, panel_bg);
    draw_rectangle_lines(panel_x, panel_y, panel_w, panel_h, 2.0, accent);

    let title = "PAUSED";
    let title_dims = measure_text(title, None, 34, 1.0);
    draw_text(
        title,
        center.x - title_dims.width * 0.5,
        panel_y + 48.0,
        34.0,
        accent,
    );

    let resume_label = match state.paused_from() {
        Some(ResumePhase::Serving) => "SERVING",
        Some(ResumePhase::Playing) | None => "PLAYING",
    };
    let subtitle = format!("{} // {}", state.sector.code, resume_label);
    let sub_dims = measure_text(&subtitle, None, 20, 1.0);
    draw_text(
        &subtitle,
        center.x - sub_dims.width * 0.5,
        panel_y + 88.0,
        20.0,
        primary,
    );

    let prompt = "P / ESC: RESUME   R: RESTART   BACKSPACE: TITLE";
    let prompt_dims = measure_text(prompt, None, 17, 1.0);
    draw_text(
        prompt,
        center.x - prompt_dims.width * 0.5,
        panel_y + 126.0,
        17.0,
        muted,
    );
}

/// Renders a clean minimal overlay when the active sector is cleared, showing the
/// completion banner, next sector destination, and manual/automatic advance cue.
fn draw_sector_clear_overlay(state: &GameState) {
    let area = state.playfield.area;
    let center = area.center();
    let panel_w = 560.0;
    let panel_h = 172.0;
    let panel_x = center.x - panel_w * 0.5;
    let panel_y = center.y - panel_h * 0.5;

    let panel_bg = Color::new(0.08, 0.10, 0.12, 0.92);
    let accent = Color::new(0.98, 0.68, 0.25, 1.0);
    let primary = Color::new(0.95, 0.96, 0.98, 1.0);
    let muted = Color::new(0.65, 0.70, 0.76, 1.0);

    draw_rectangle(panel_x, panel_y, panel_w, panel_h, panel_bg);
    draw_rectangle_lines(panel_x, panel_y, panel_w, panel_h, 2.0, accent);

    let cleared_code = state
        .sector_clear
        .as_ref()
        .map(|t| t.cleared_sector_code.as_str())
        .unwrap_or(state.sector.code.as_str());
    let title = format!("{cleared_code} CLEARED // 100%");
    let title_dims = measure_text(&title, None, 30, 1.0);
    draw_text(
        &title,
        center.x - title_dims.width * 0.5,
        panel_y + 48.0,
        30.0,
        accent,
    );

    let next_header = state
        .sector_clear
        .as_ref()
        .and_then(|t| t.next_display_header())
        .or_else(|| {
            state
                .next_sector_target()
                .map(|target| target.display_header())
        });
    let wrapped_cycle = state
        .sector_clear
        .as_ref()
        .is_some_and(|t| t.wrapped_campaign_cycle());

    let subtitle = match next_header {
        Some(next) if wrapped_cycle => format!(
            "CYCLE {} COMPLETE // NEXT: {}",
            state.campaign_cycle, next
        ),
        Some(next) => format!("NEXT: {next}"),
        None => "ALL SECTORS CLEARED".to_string(),
    };
    let sub_dims = measure_text(&subtitle, None, 20, 1.0);
    draw_text(
        &subtitle,
        center.x - sub_dims.width * 0.5,
        panel_y + 88.0,
        20.0,
        primary,
    );

    let prompt = if state
        .sector_clear
        .as_ref()
        .is_none_or(|t| t.has_next_sector())
    {
        "PRESS SPACE OR CLICK FOR NEXT SECTOR"
    } else {
        "CAMPAIGN COMPLETE // R: RESTART   BACKSPACE: TITLE"
    };
    let prompt_dims = measure_text(prompt, None, 18, 1.0);
    draw_text(
        prompt,
        center.x - prompt_dims.width * 0.5,
        panel_y + 126.0,
        18.0,
        muted,
    );

    if let Some(ratio) = state
        .sector_clear
        .as_ref()
        .and_then(|t| t.auto_advance_ratio())
    {
        let bar_w = 240.0;
        let bar_h = 6.0;
        let bar_x = center.x - bar_w * 0.5;
        let bar_y = panel_y + 144.0;
        draw_rectangle(bar_x, bar_y, bar_w, bar_h, Color::new(0.16, 0.19, 0.23, 1.0));
        draw_rectangle(bar_x, bar_y, bar_w * ratio, bar_h, accent);
    }
}

/// Renders a clean minimal overlay when System Integrity reaches zero and triggers Game Over.
fn draw_game_over_overlay(state: &GameState) {
    let area = state.playfield.area;
    let center = area.center();
    let panel_w = 580.0;
    let panel_h = 204.0;
    let panel_x = center.x - panel_w * 0.5;
    let panel_y = center.y - panel_h * 0.5;

    let panel_bg = Color::new(0.08, 0.09, 0.11, 0.93);
    let danger = Color::new(0.96, 0.34, 0.22, 1.0);
    let accent = Color::new(0.98, 0.68, 0.25, 1.0);
    let primary = Color::new(0.95, 0.96, 0.98, 1.0);
    let muted = Color::new(0.65, 0.70, 0.76, 1.0);

    draw_rectangle(panel_x, panel_y, panel_w, panel_h, panel_bg);
    draw_rectangle_lines(panel_x, panel_y, panel_w, panel_h, 2.0, danger);

    let title = "SYSTEM INTEGRITY DEPLETED";
    let title_dims = measure_text(title, None, 30, 1.0);
    draw_text(
        title,
        center.x - title_dims.width * 0.5,
        panel_y + 44.0,
        30.0,
        danger,
    );

    let subtitle = "GAME OVER";
    let sub_dims = measure_text(subtitle, None, 22, 1.0);
    draw_text(
        subtitle,
        center.x - sub_dims.width * 0.5,
        panel_y + 76.0,
        22.0,
        primary,
    );

    let score_line = format!(
        "SCORE // {}   HIGH SCORE // {}",
        format_score(state.score.score),
        format_score(state.score.high_score)
    );
    let score_dims = measure_text(&score_line, None, 20, 1.0);
    draw_text(
        &score_line,
        center.x - score_dims.width * 0.5,
        panel_y + 114.0,
        20.0,
        accent,
    );

    let stats_line = format!(
        "SECTORS CLEARED: {}   SECTOR: {}",
        state.sectors_cleared, state.sector.code
    );
    let stats_dims = measure_text(&stats_line, None, 18, 1.0);
    draw_text(
        &stats_line,
        center.x - stats_dims.width * 0.5,
        panel_y + 146.0,
        18.0,
        muted,
    );

    let restart_prompt = if state.can_restart_from_game_over_with_launch() {
        "SPACE / CLICK / R: RESTART   ESC / BACKSPACE: TITLE"
    } else {
        "R: RESTART   ESC / BACKSPACE: TITLE"
    };
    let prompt_dims = measure_text(restart_prompt, None, 17, 1.0);
    draw_text(
        restart_prompt,
        center.x - prompt_dims.width * 0.5,
        panel_y + 180.0,
        17.0,
        primary,
    );
}
