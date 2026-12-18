//! Clean minimal industrial overlays for Title/Start, Pause, Sector Clear, and Game Over
//! screens, plus the lightweight Serving launch cue.
//!
//! Styled to harmonize with the `Screenshot.jpeg` industrial slate/amber aesthetic used by
//! `playfield` and `hud` using Macroquad 2D primitives only (no heavy post-processing).
//! Pure layout and copy computation is separated from Macroquad draw calls so screen selection,
//! panel containment, chamfer geometry, progress bars, and desktop-only control prompts can be
//! verified headlessly in unit tests.

use macroquad::prelude::*;

use crate::game::{GamePhase, GameState, ResumePhase, format_score};
use crate::physics::{Rect, Vec2 as SimVec2};

/// Minimum inset between a modal overlay panel and the playfield inner walls.
pub const OVERLAY_PANEL_MARGIN: f32 = 16.0;
/// Corner triangle chamfer size echoing the `COMBO` HUD box in `Screenshot.jpeg`.
pub const OVERLAY_CHAMFER_SIZE: f32 = 14.0;
/// Height of the top status/kicker header strip inside each modal overlay panel.
pub const OVERLAY_HEADER_BAND_HEIGHT: f32 = 34.0;
/// Height of the bottom desktop-controls footer strip inside each modal overlay panel.
pub const OVERLAY_FOOTER_BAND_HEIGHT: f32 = 40.0;
/// Width of the Sector Clear auto-advance progress bar track.
pub const OVERLAY_PROGRESS_BAR_WIDTH: f32 = 280.0;
/// Height of the Sector Clear auto-advance progress bar track.
pub const OVERLAY_PROGRESS_BAR_HEIGHT: f32 = 8.0;

/// Canonical panel width for the Title/Start overlay.
pub const OVERLAY_TITLE_PANEL_WIDTH: f32 = 620.0;
/// Canonical panel height for the Title/Start overlay.
pub const OVERLAY_TITLE_PANEL_HEIGHT: f32 = 248.0;
/// Canonical panel width for the Pause overlay.
pub const OVERLAY_PAUSE_PANEL_WIDTH: f32 = 580.0;
/// Canonical panel height for the Pause overlay.
pub const OVERLAY_PAUSE_PANEL_HEIGHT: f32 = 224.0;
/// Canonical panel width for the Sector Clear overlay.
pub const OVERLAY_SECTOR_CLEAR_PANEL_WIDTH: f32 = 620.0;
/// Canonical panel height for the Sector Clear overlay when an auto-advance bar is shown.
pub const OVERLAY_SECTOR_CLEAR_PANEL_HEIGHT: f32 = 252.0;
/// Canonical panel height for the Sector Clear overlay without an auto-advance bar.
pub const OVERLAY_SECTOR_CLEAR_COMPACT_HEIGHT: f32 = 224.0;
/// Canonical panel width for the Game Over overlay.
pub const OVERLAY_GAME_OVER_PANEL_WIDTH: f32 = 620.0;
/// Canonical panel height for the Game Over overlay.
pub const OVERLAY_GAME_OVER_PANEL_HEIGHT: f32 = 256.0;

/// Width of the compact floating prompt pill shown during `GamePhase::Serving`.
pub const SERVING_PROMPT_WIDTH: f32 = 360.0;
/// Height of the compact floating prompt pill shown during `GamePhase::Serving`.
pub const SERVING_PROMPT_HEIGHT: f32 = 30.0;

const OVERLAY_PANEL_BG: Color = Color::new(0.08, 0.10, 0.12, 0.94);
const OVERLAY_HEADER_BG: Color = Color::new(0.06, 0.07, 0.09, 0.96);
const OVERLAY_FOOTER_BG: Color = Color::new(0.06, 0.07, 0.09, 0.90);
const OVERLAY_INNER_BORDER: Color = Color::new(0.20, 0.24, 0.29, 0.80);
const OVERLAY_DIVIDER: Color = Color::new(0.28, 0.32, 0.37, 0.85);

const OVERLAY_TEXT_PRIMARY: Color = Color::new(0.95, 0.96, 0.98, 1.0);
const OVERLAY_TEXT_MUTED: Color = Color::new(0.64, 0.69, 0.75, 1.0);
const OVERLAY_ACCENT_AMBER: Color = Color::new(0.98, 0.68, 0.25, 1.0);
const OVERLAY_AMBER_HIGHLIGHT: Color = Color::new(1.0, 0.88, 0.56, 0.96);
const OVERLAY_AMBER_GLOW: Color = Color::new(0.98, 0.64, 0.20, 0.22);
const OVERLAY_DANGER_RED: Color = Color::new(0.96, 0.34, 0.22, 1.0);
const OVERLAY_DANGER_GLOW: Color = Color::new(0.96, 0.34, 0.22, 0.22);
const OVERLAY_BAR_TRACK: Color = Color::new(0.07, 0.08, 0.10, 0.95);
const OVERLAY_BAR_BORDER: Color = Color::new(0.50, 0.54, 0.60, 0.92);
const OVERLAY_CTA_BG: Color = Color::new(0.14, 0.12, 0.09, 0.72);
const OVERLAY_CTA_DANGER_BG: Color = Color::new(0.17, 0.09, 0.09, 0.72);

/// Semantic screen identity for full modal overlays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OverlayKind {
    Title,
    Paused,
    SectorClear,
    GameOver,
}

/// Visual accent tone applied to an overlay panel's borders, header tag, and title.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OverlayTone {
    /// Standard industrial amber used for Title, Pause, and Sector Clear screens.
    Amber,
    /// Critical warning red used for Game Over (System Integrity Depleted).
    Danger,
}

/// Visual emphasis role for each body line inside an overlay panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OverlayLineRole {
    /// Primary contextual subtitle (sector header, resume status, next sector).
    Subtitle,
    /// Emphasized numeric/score highlight line.
    Highlight,
    /// Secondary run-metadata detail line.
    Detail,
    /// Primary call-to-action prompt (e.g. "PRESS SPACE, ENTER, OR CLICK TO START").
    ActionPrompt,
}

/// Single formatted body line rendered inside an overlay panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayLine {
    pub text: String,
    pub role: OverlayLineRole,
}

/// Optional progress bar displayed inside an overlay (e.g. Sector Clear auto-advance timer).
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayProgressBar {
    pub track_rect: Rect,
    pub fill_rect: Rect,
    pub ratio: f32,
    pub label: Option<String>,
}

/// Complete pure layout and copy snapshot for a modal overlay screen, decoupled from Macroquad.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayLayout {
    pub kind: OverlayKind,
    pub tone: OverlayTone,
    pub scrim_rect: Rect,
    pub scrim_alpha: f32,
    pub panel_rect: Rect,
    pub header_rect: Rect,
    pub footer_rect: Rect,
    pub top_left_chamfer: [SimVec2; 3],
    pub bottom_right_chamfer: [SimVec2; 3],
    pub kicker: String,
    pub title: String,
    pub lines: Vec<OverlayLine>,
    pub progress_bar: Option<OverlayProgressBar>,
    pub controls_hint: String,
    /// For `GameOver`, indicates whether the accidental-dismissal lockout has expired so
    /// `Space / Enter / Click` restarts the run.
    pub launch_restart_ready: bool,
}

/// Lightweight non-blocking launch prompt shown during `GamePhase::Serving`.
#[derive(Debug, Clone, PartialEq)]
pub struct ServingPromptLayout {
    pub pill_rect: Rect,
    pub text: &'static str,
}

fn is_valid_rect(rect: Rect) -> bool {
    rect.x.is_finite()
        && rect.y.is_finite()
        && rect.width.is_finite()
        && rect.height.is_finite()
        && rect.width > 0.0
        && rect.height > 0.0
}

fn build_centered_panel(area: Rect, desired_w: f32, desired_h: f32) -> Rect {
    let max_w = (area.width - OVERLAY_PANEL_MARGIN * 2.0).max(0.0);
    let max_h = (area.height - OVERLAY_PANEL_MARGIN * 2.0).max(0.0);
    let panel_w = desired_w.min(max_w);
    let panel_h = desired_h.min(max_h);
    let center = area.center();
    Rect::new(
        center.x - panel_w * 0.5,
        center.y - panel_h * 0.5,
        panel_w,
        panel_h,
    )
}

fn compute_panel_bands(panel: Rect) -> (Rect, Rect, [SimVec2; 3], [SimVec2; 3]) {
    let header_h = OVERLAY_HEADER_BAND_HEIGHT.min(panel.height * 0.25);
    let footer_h = OVERLAY_FOOTER_BAND_HEIGHT.min(panel.height * 0.25);
    let header_rect = Rect::new(panel.x, panel.y, panel.width, header_h);
    let footer_rect = Rect::new(panel.x, panel.bottom() - footer_h, panel.width, footer_h);

    let c = OVERLAY_CHAMFER_SIZE
        .min(panel.width * 0.12)
        .min(panel.height * 0.12);
    let top_left_chamfer = [
        SimVec2::new(panel.left(), panel.top()),
        SimVec2::new(panel.left() + c, panel.top()),
        SimVec2::new(panel.left(), panel.top() + c),
    ];
    let bottom_right_chamfer = [
        SimVec2::new(panel.right(), panel.bottom()),
        SimVec2::new(panel.right() - c, panel.bottom()),
        SimVec2::new(panel.right(), panel.bottom() - c),
    ];

    (header_rect, footer_rect, top_left_chamfer, bottom_right_chamfer)
}

/// Computes the pure modal overlay layout for `state`, returning `Some` for
/// `Title`, `Paused`, `SectorClear`, and `GameOver`, and `None` during active play
/// (`Serving` and `Playing`) or invalid playfield bounds.
pub fn compute_overlay_layout(state: &GameState) -> Option<OverlayLayout> {
    let area = state.playfield.area;
    if !is_valid_rect(area) {
        return None;
    }

    match state.phase {
        GamePhase::Title => Some(build_title_overlay(state, area)),
        GamePhase::Paused => Some(build_paused_overlay(state, area)),
        GamePhase::SectorClear => Some(build_sector_clear_overlay(state, area)),
        GamePhase::GameOver => Some(build_game_over_overlay(state, area)),
        GamePhase::Serving | GamePhase::Playing => None,
    }
}

fn build_title_overlay(state: &GameState, area: Rect) -> OverlayLayout {
    let panel_rect = build_centered_panel(
        area,
        OVERLAY_TITLE_PANEL_WIDTH,
        OVERLAY_TITLE_PANEL_HEIGHT,
    );
    let (header_rect, footer_rect, top_left_chamfer, bottom_right_chamfer) =
        compute_panel_bands(panel_rect);

    let high_score_role = if state.score.high_score > 0 {
        OverlayLineRole::Highlight
    } else {
        OverlayLineRole::Detail
    };

    let lines = vec![
        OverlayLine {
            text: state.sector.display_header(),
            role: OverlayLineRole::Subtitle,
        },
        OverlayLine {
            text: format!("HIGH SCORE // {}", format_score(state.score.high_score)),
            role: high_score_role,
        },
        OverlayLine {
            text: "PRESS SPACE, ENTER, OR CLICK TO START".to_string(),
            role: OverlayLineRole::ActionPrompt,
        },
    ];

    OverlayLayout {
        kind: OverlayKind::Title,
        tone: OverlayTone::Amber,
        scrim_rect: area,
        scrim_alpha: 0.52,
        panel_rect,
        header_rect,
        footer_rect,
        top_left_chamfer,
        bottom_right_chamfer,
        kicker: "SYS // STANDBY".to_string(),
        title: "BRICKWALL GAME".to_string(),
        lines,
        progress_bar: None,
        controls_hint:
            "MOVE: A/D, ARROWS, MOUSE   LAUNCH/FIRE: SPACE / CLICK   PAUSE: P / ESC   M: MUTE   B: BGM"
                .to_string(),
        launch_restart_ready: true,
    }
}

fn build_paused_overlay(state: &GameState, area: Rect) -> OverlayLayout {
    let panel_rect = build_centered_panel(
        area,
        OVERLAY_PAUSE_PANEL_WIDTH,
        OVERLAY_PAUSE_PANEL_HEIGHT,
    );
    let (header_rect, footer_rect, top_left_chamfer, bottom_right_chamfer) =
        compute_panel_bands(panel_rect);

    let resume_label = match state.paused_from() {
        Some(ResumePhase::Serving) => "SERVING",
        Some(ResumePhase::Playing) => "PLAYING",
        None if state.balls.iter().any(|b| !b.attached_to_paddle) => "PLAYING",
        None => "SERVING",
    };
    let pct = state.sector_progress().percentage_rounded();

    let lines = vec![
        OverlayLine {
            text: format!("{} // {}   PROGRESS: {}%", state.sector.code, resume_label, pct),
            role: OverlayLineRole::Subtitle,
        },
        OverlayLine {
            text: format!(
                "SCORE // {}   INTEGRITY: {}/{}",
                format_score(state.score.score),
                state.integrity,
                state.max_integrity
            ),
            role: OverlayLineRole::Detail,
        },
    ];

    OverlayLayout {
        kind: OverlayKind::Paused,
        tone: OverlayTone::Amber,
        scrim_rect: area,
        scrim_alpha: 0.58,
        panel_rect,
        header_rect,
        footer_rect,
        top_left_chamfer,
        bottom_right_chamfer,
        kicker: "SYS // SUSPENDED".to_string(),
        title: "PAUSED".to_string(),
        lines,
        progress_bar: None,
        controls_hint:
            "P / ESC: RESUME   R: RESTART   BACKSPACE: TITLE   M: MUTE   B: BGM".to_string(),
        launch_restart_ready: true,
    }
}

fn build_sector_clear_overlay(state: &GameState, area: Rect) -> OverlayLayout {
    let auto_ratio = state
        .sector_clear
        .as_ref()
        .and_then(|t| t.auto_advance_ratio())
        .map(|r| r.clamp(0.0, 1.0));
    let remaining_secs = state
        .sector_clear
        .as_ref()
        .and_then(|t| t.remaining_auto_advance_seconds());

    let desired_h = if auto_ratio.is_some() {
        OVERLAY_SECTOR_CLEAR_PANEL_HEIGHT
    } else {
        OVERLAY_SECTOR_CLEAR_COMPACT_HEIGHT
    };
    let panel_rect = build_centered_panel(area, OVERLAY_SECTOR_CLEAR_PANEL_WIDTH, desired_h);
    let (header_rect, footer_rect, top_left_chamfer, bottom_right_chamfer) =
        compute_panel_bands(panel_rect);

    let cleared_code = state
        .sector_clear
        .as_ref()
        .map(|t| t.cleared_sector_code.as_str())
        .unwrap_or(state.sector.code.as_str());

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
    let has_next_sector = state
        .sector_clear
        .as_ref()
        .map(|t| t.has_next_sector())
        .unwrap_or_else(|| next_header.is_some());

    let kicker = if wrapped_cycle {
        format!("CYCLE {} COMPLETE // 100%", state.campaign_cycle)
    } else if has_next_sector {
        "SECTOR COMPLETE // 100%".to_string()
    } else {
        "CAMPAIGN COMPLETE // 100%".to_string()
    };

    let subtitle = match next_header {
        Some(next) => format!("NEXT: {next}"),
        None => "ALL SECTORS CLEARED".to_string(),
    };

    let stats_line = format!(
        "SCORE // {}   INTEGRITY: {}/{}   CLEARED: {}",
        format_score(state.score.score),
        state.integrity,
        state.max_integrity,
        state.sectors_cleared
    );

    let progress_bar = auto_ratio.map(|ratio| {
        let bar_w = OVERLAY_PROGRESS_BAR_WIDTH.min((panel_rect.width - 64.0).max(40.0));
        let bar_h = OVERLAY_PROGRESS_BAR_HEIGHT;
        let bar_x = panel_rect.center().x - bar_w * 0.5;
        let bar_y = (footer_rect.top() - 34.0).max(header_rect.bottom() + 4.0);
        let track_rect = Rect::new(bar_x, bar_y, bar_w, bar_h);
        let fill_rect = Rect::new(bar_x, bar_y, bar_w * ratio, bar_h);
        let label = remaining_secs.map(|s| format!("AUTO-ADVANCE IN {:.1}S", s.max(0.0)));
        OverlayProgressBar {
            track_rect,
            fill_rect,
            ratio,
            label,
        }
    });

    let controls_hint = if has_next_sector {
        "SPACE / ENTER / CLICK: NEXT SECTOR   R: RESTART   BACKSPACE: TITLE".to_string()
    } else {
        "R: RESTART CAMPAIGN   BACKSPACE: TITLE".to_string()
    };

    let lines = vec![
        OverlayLine {
            text: subtitle,
            role: OverlayLineRole::Subtitle,
        },
        OverlayLine {
            text: stats_line,
            role: OverlayLineRole::Highlight,
        },
    ];

    OverlayLayout {
        kind: OverlayKind::SectorClear,
        tone: OverlayTone::Amber,
        scrim_rect: area,
        scrim_alpha: 0.48,
        panel_rect,
        header_rect,
        footer_rect,
        top_left_chamfer,
        bottom_right_chamfer,
        kicker,
        title: format!("{cleared_code} CLEARED"),
        lines,
        progress_bar,
        controls_hint,
        launch_restart_ready: true,
    }
}

fn build_game_over_overlay(state: &GameState, area: Rect) -> OverlayLayout {
    let panel_rect = build_centered_panel(
        area,
        OVERLAY_GAME_OVER_PANEL_WIDTH,
        OVERLAY_GAME_OVER_PANEL_HEIGHT,
    );
    let (header_rect, footer_rect, top_left_chamfer, bottom_right_chamfer) =
        compute_panel_bands(panel_rect);

    let is_new_high_score = state.score.score > 0 && state.score.score >= state.score.high_score;
    let kicker = if is_new_high_score {
        "NEW HIGH SCORE // INTEGRITY DEPLETED".to_string()
    } else {
        "SYSTEM INTEGRITY DEPLETED".to_string()
    };

    let launch_restart_ready = state.can_restart_from_game_over_with_launch();

    let action_prompt = if launch_restart_ready {
        "PRESS SPACE, CLICK, OR R TO RESTART".to_string()
    } else {
        "PRESS R TO RESTART".to_string()
    };
    let controls_hint = if launch_restart_ready {
        "SPACE / CLICK / R: RESTART   ESC / BACKSPACE: TITLE".to_string()
    } else {
        "R: RESTART   ESC / BACKSPACE: TITLE".to_string()
    };

    let lines = vec![
        OverlayLine {
            text: format!(
                "SCORE // {}   HIGH SCORE // {}",
                format_score(state.score.score),
                format_score(state.score.high_score)
            ),
            role: OverlayLineRole::Highlight,
        },
        OverlayLine {
            text: format!(
                "SECTORS CLEARED: {}   MAX COMBO: x{}   {}",
                state.sectors_cleared, state.score.max_combo_reached, state.sector.code
            ),
            role: OverlayLineRole::Detail,
        },
        OverlayLine {
            text: action_prompt,
            role: OverlayLineRole::ActionPrompt,
        },
    ];

    OverlayLayout {
        kind: OverlayKind::GameOver,
        tone: OverlayTone::Danger,
        scrim_rect: area,
        scrim_alpha: 0.64,
        panel_rect,
        header_rect,
        footer_rect,
        top_left_chamfer,
        bottom_right_chamfer,
        kicker,
        title: "GAME OVER".to_string(),
        lines,
        progress_bar: None,
        controls_hint,
        launch_restart_ready,
    }
}

/// Computes the lightweight non-blocking serve prompt pill layout during `GamePhase::Serving`.
///
/// Positioned vertically inside the open corridor between the lowest alive brick and the
/// paddle/attached-ball serve guide so it never obscures bricks or the paddle.
pub fn compute_serving_prompt_layout(state: &GameState) -> Option<ServingPromptLayout> {
    if state.phase != GamePhase::Serving {
        return None;
    }
    let area = state.playfield.area;
    if !is_valid_rect(area) {
        return None;
    }

    let pill_w = SERVING_PROMPT_WIDTH.min((area.width - 24.0).max(0.0));
    let pill_h = SERVING_PROMPT_HEIGHT.min((area.height - 24.0).max(0.0));
    if pill_w <= 0.0 || pill_h <= 0.0 {
        return None;
    }

    let lowest_brick_bottom = state
        .bricks
        .iter()
        .filter(|b| b.is_alive())
        .map(|b| b.bounds.bottom())
        .fold(area.top() + 80.0, f32::max);

    let mut serve_clearance_top = state.paddle.bounds.top() - 28.0;
    for ball in state.balls.iter().filter(|b| b.attached_to_paddle) {
        serve_clearance_top = serve_clearance_top.min(ball.position.y - ball.radius - 52.0);
    }

    let corridor_center_y = if serve_clearance_top > lowest_brick_bottom + pill_h {
        (lowest_brick_bottom + serve_clearance_top) * 0.5
    } else {
        area.center().y + 40.0
    };

    let min_y = area.top() + 12.0;
    let max_y = (area.bottom() - pill_h - 12.0).max(min_y);
    let pill_y = (corridor_center_y - pill_h * 0.5).clamp(min_y, max_y);
    let pill_x = area.center().x - pill_w * 0.5;

    Some(ServingPromptLayout {
        pill_rect: Rect::new(pill_x, pill_y, pill_w, pill_h),
        text: "PRESS SPACE OR CLICK TO LAUNCH",
    })
}

fn to_mq_vec(v: SimVec2) -> Vec2 {
    vec2(v.x, v.y)
}

/// Draws text horizontally centered at `center_x`, shrinking the font size proportionally if
/// the measured string would otherwise exceed `max_width`.
fn draw_centered_fitted_text(
    text: &str,
    center_x: f32,
    baseline_y: f32,
    desired_font_size: f32,
    max_width: f32,
    color: Color,
) {
    if text.is_empty() || max_width <= 4.0 {
        return;
    }
    let desired_u16 = desired_font_size.round().clamp(10.0, 64.0) as u16;
    let raw_dims = measure_text(text, None, desired_u16, 1.0);
    let (font_size, dims) = if raw_dims.width > max_width && raw_dims.width > 0.0 {
        let scaled = (desired_font_size * (max_width / raw_dims.width)).clamp(11.0, desired_font_size);
        let scaled_u16 = scaled.floor().clamp(11.0, 64.0) as u16;
        (scaled_u16 as f32, measure_text(text, None, scaled_u16, 1.0))
    } else {
        (desired_u16 as f32, raw_dims)
    };

    draw_text(text, center_x - dims.width * 0.5, baseline_y, font_size, color);
}

/// Renders the active screen overlay for `state` (modal overlay for `Title`, `Paused`,
/// `SectorClear`, `GameOver`, or lightweight launch cue for `Serving`).
pub fn render_overlay(state: &GameState) {
    if let Some(layout) = compute_overlay_layout(state) {
        draw_modal_overlay(&layout);
    } else if let Some(serving) = compute_serving_prompt_layout(state) {
        draw_serving_prompt(&serving);
    }
}

fn draw_modal_overlay(layout: &OverlayLayout) {
    let (accent, glow, cta_bg) = match layout.tone {
        OverlayTone::Amber => (OVERLAY_ACCENT_AMBER, OVERLAY_AMBER_GLOW, OVERLAY_CTA_BG),
        OverlayTone::Danger => (OVERLAY_DANGER_RED, OVERLAY_DANGER_GLOW, OVERLAY_CTA_DANGER_BG),
    };

    // Translucent scrim over the playfield interior (keeping the top HUD and right Combo box clear).
    let scrim = layout.scrim_rect;
    draw_rectangle(
        scrim.x,
        scrim.y,
        scrim.width,
        scrim.height,
        Color::new(0.03, 0.04, 0.06, layout.scrim_alpha),
    );

    let p = layout.panel_rect;
    if p.width <= 4.0 || p.height <= 4.0 {
        return;
    }

    // Subtle outer halo matching the active HUD accents.
    draw_rectangle_lines(
        p.x - 2.0,
        p.y - 2.0,
        p.width + 4.0,
        p.height + 4.0,
        2.0,
        glow,
    );

    // Main panel body + header/footer bands.
    draw_rectangle(p.x, p.y, p.width, p.height, OVERLAY_PANEL_BG);

    let header = layout.header_rect;
    draw_rectangle(header.x, header.y, header.width, header.height, OVERLAY_HEADER_BG);
    draw_rectangle(header.x, header.y, 4.0, header.height, accent);
    draw_line(
        header.left(),
        header.bottom(),
        header.right(),
        header.bottom(),
        1.2,
        OVERLAY_DIVIDER,
    );

    let footer = layout.footer_rect;
    draw_rectangle(footer.x, footer.y, footer.width, footer.height, OVERLAY_FOOTER_BG);
    draw_line(
        footer.left(),
        footer.top(),
        footer.right(),
        footer.top(),
        1.0,
        OVERLAY_DIVIDER,
    );

    // Recessed inner frame + crisp outer border.
    if p.width > 10.0 && p.height > 10.0 {
        draw_rectangle_lines(
            p.x + 4.0,
            p.y + 4.0,
            p.width - 8.0,
            p.height - 8.0,
            1.0,
            OVERLAY_INNER_BORDER,
        );
    }
    draw_rectangle_lines(p.x, p.y, p.width, p.height, 2.0, accent);

    // Chamfered corner accents echoing the HUD Combo box.
    let [tl0, tl1, tl2] = layout.top_left_chamfer.map(to_mq_vec);
    draw_triangle(tl0, tl1, tl2, accent);
    let [br0, br1, br2] = layout.bottom_right_chamfer.map(to_mq_vec);
    draw_triangle(br0, br1, br2, accent);

    let center_x = p.center().x;
    let max_text_w = (p.width - 40.0).max(20.0);

    // Header kicker text.
    let kicker_font = 16.0;
    let kicker_dims = measure_text(&layout.kicker, None, kicker_font as u16, 1.0);
    let kicker_baseline = header.center().y + kicker_dims.offset_y * 0.5;
    draw_centered_fitted_text(
        &layout.kicker,
        center_x,
        kicker_baseline,
        kicker_font,
        max_text_w,
        accent,
    );

    // Body region between header and footer.
    let body_top = header.bottom();
    let body_bottom = layout
        .progress_bar
        .as_ref()
        .map_or(footer.top(), |bar| bar.track_rect.top() - 8.0);
    let body_h = (body_bottom - body_top).max(20.0);

    // Main title near the upper third of the body region.
    let title_font = if layout.kind == OverlayKind::SectorClear {
        30.0
    } else {
        34.0
    };
    let title_y = body_top + (body_h * 0.24).clamp(28.0, 42.0);
    draw_centered_fitted_text(
        &layout.title,
        center_x,
        title_y,
        title_font,
        max_text_w,
        accent,
    );

    // Evenly distribute body lines in the remaining space below the title.
    let lines_top = title_y + 14.0;
    let lines_bottom = (body_bottom - 4.0).max(lines_top);
    let line_count = layout.lines.len();
    for (idx, line) in layout.lines.iter().enumerate() {
        let t = (idx as f32 + 0.5) / line_count.max(1) as f32;
        let baseline_y = lines_top + (lines_bottom - lines_top) * t;

        let (font_size, color) = match line.role {
            OverlayLineRole::Subtitle => (20.0, OVERLAY_TEXT_PRIMARY),
            OverlayLineRole::Highlight => (20.0, OVERLAY_ACCENT_AMBER),
            OverlayLineRole::Detail => (17.0, OVERLAY_TEXT_MUTED),
            OverlayLineRole::ActionPrompt => (19.0, OVERLAY_TEXT_PRIMARY),
        };

        if line.role == OverlayLineRole::ActionPrompt {
            let cta_h = 28.0;
            let cta_w = (p.width - 72.0).clamp(160.0, 480.0);
            let cta_x = center_x - cta_w * 0.5;
            let cta_y = baseline_y - cta_h * 0.68;
            draw_rectangle(cta_x, cta_y, cta_w, cta_h, cta_bg);
            draw_rectangle_lines(
                cta_x,
                cta_y,
                cta_w,
                cta_h,
                1.2,
                Color::new(accent.r, accent.g, accent.b, 0.72),
            );
        }

        draw_centered_fitted_text(&line.text, center_x, baseline_y, font_size, max_text_w, color);
    }

    // Optional Sector Clear auto-advance progress bar.
    if let Some(bar) = &layout.progress_bar {
        let track = bar.track_rect;
        draw_rectangle(track.x, track.y, track.width, track.height, OVERLAY_BAR_TRACK);
        if bar.fill_rect.width > 0.5 {
            draw_rectangle(
                bar.fill_rect.x,
                bar.fill_rect.y,
                bar.fill_rect.width,
                bar.fill_rect.height,
                accent,
            );
            if track.height >= 4.0 {
                draw_rectangle(
                    bar.fill_rect.x,
                    bar.fill_rect.y + 1.0,
                    bar.fill_rect.width,
                    (track.height * 0.32).max(1.2),
                    OVERLAY_AMBER_HIGHLIGHT,
                );
            }
        }
        draw_rectangle_lines(
            track.x,
            track.y,
            track.width,
            track.height,
            1.2,
            OVERLAY_BAR_BORDER,
        );

        if let Some(label) = &bar.label {
            let label_y = (track.bottom() + 17.0).min(footer.top() - 4.0);
            draw_centered_fitted_text(label, center_x, label_y, 14.0, max_text_w, OVERLAY_TEXT_MUTED);
        }
    }

    // Footer desktop controls strip.
    let footer_font = 16.0;
    let footer_dims = measure_text(&layout.controls_hint, None, footer_font as u16, 1.0);
    let footer_baseline = footer.center().y + footer_dims.offset_y * 0.5;
    draw_centered_fitted_text(
        &layout.controls_hint,
        center_x,
        footer_baseline,
        footer_font,
        max_text_w,
        OVERLAY_TEXT_MUTED,
    );
}

fn draw_serving_prompt(prompt: &ServingPromptLayout) {
    let r = prompt.pill_rect;
    if r.width <= 4.0 || r.height <= 4.0 {
        return;
    }

    draw_rectangle(r.x, r.y, r.width, r.height, Color::new(0.07, 0.09, 0.11, 0.84));
    draw_rectangle(r.x, r.y, 3.0, r.height, OVERLAY_ACCENT_AMBER);
    draw_rectangle_lines(
        r.x,
        r.y,
        r.width,
        r.height,
        1.2,
        Color::new(
            OVERLAY_ACCENT_AMBER.r,
            OVERLAY_ACCENT_AMBER.g,
            OVERLAY_ACCENT_AMBER.b,
            0.72,
        ),
    );

    let font_size = 18.0;
    let dims = measure_text(prompt.text, None, font_size as u16, 1.0);
    let baseline = r.center().y + dims.offset_y * 0.5;
    draw_centered_fitted_text(
        prompt.text,
        r.center().x,
        baseline,
        font_size,
        (r.width - 20.0).max(16.0),
        OVERLAY_ACCENT_AMBER,
    );
}
