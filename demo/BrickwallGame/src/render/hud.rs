//! Simplified initial HUD rendering aligned with the `Screenshot.jpeg` layout:
//! - Top-left: `SCORE // 042,850` & `HIGH SCORE // 150,000`
//! - Top-center: Sector title (`SECTOR 03-B // BRICK FABRICATION`) & progress bar with percentage
//! - Top-right: `SYSTEM INTEGRITY //` label & glowing triangular integrity icons
//! - Right margin: Chamfered `COMBO xN` box (plus optional `BOOST xN` badge)
//! - Bottom-right: `MODULES:` active paddle modules bar (`LASER [EXT] | OVERSIZED [BEAM]`)
//!
//! Pure layout and formatting helpers are separated from Macroquad draw calls so alignment,
//! non-overlap against the playfield, progress fill/marker math, integrity slots, and
//! module ordering can be unit-tested headlessly.

use macroquad::prelude::*;

use crate::game::{GamePhase, GameState, IntegrityStatus, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, format_score};
use crate::levels::Rgba;
use crate::physics::{Rect, Vec2 as SimVec2};
use crate::powerups::{ActiveModule, PowerUpKind};
use crate::render::RenderAssets;
use crate::render::shaders::GlowShaderSet;

/// Horizontal outer margin for edge-anchored HUD elements in virtual coordinates.
pub const HUD_MARGIN_X: f32 = 24.0;
/// Height of the upper HUD row containing Score, Sector title, and System Integrity.
pub const HUD_TOP_ROW_HEIGHT: f32 = 46.0;
/// Total height of the top HUD band above the playfield top wall (`top_wall().top() = 86.0`).
pub const HUD_TOP_BAND_HEIGHT: f32 = 82.0;
/// Width of the top-center sector progress bar track.
pub const HUD_PROGRESS_BAR_WIDTH: f32 = 340.0;
/// Height of the top-center sector progress bar track.
pub const HUD_PROGRESS_BAR_HEIGHT: f32 = 12.0;
/// Width of each top-right System Integrity triangular icon.
pub const HUD_INTEGRITY_ICON_WIDTH: f32 = 22.0;
/// Height of each top-right System Integrity triangular icon.
pub const HUD_INTEGRITY_ICON_HEIGHT: f32 = 19.0;
/// Horizontal spacing between adjacent System Integrity icons.
pub const HUD_INTEGRITY_ICON_GAP: f32 = 8.0;
/// Width of the right-margin Combo box (`COMBO xN`).
pub const HUD_COMBO_BOX_WIDTH: f32 = 124.0;
/// Height of the right-margin Combo box (`COMBO xN`).
pub const HUD_COMBO_BOX_HEIGHT: f32 = 84.0;
/// Corner triangle chamfer size for the Combo box accents matching `Screenshot.jpeg`.
pub const HUD_COMBO_CHAMFER_SIZE: f32 = 12.0;
/// Height of the bottom-right Active Modules bar.
pub const HUD_MODULES_BAR_HEIGHT: f32 = 26.0;
/// Threshold (seconds) below which an active module timer shows a low-time warning color.
pub const HUD_MODULE_LOW_TIME_SECONDS: f32 = 3.0;
/// Width of the bottom-left Pilot `SYS // ACTIVE` badge matching `Screenshot.jpeg`.
pub const HUD_PILOT_BADGE_WIDTH: f32 = 108.0;
/// Height of the bottom-left Pilot `SYS // ACTIVE` badge matching `Screenshot.jpeg`.
pub const HUD_PILOT_BADGE_HEIGHT: f32 = 124.0;
/// Height of the `SYS // ACTIVE` footer band inside the Pilot badge.
pub const HUD_PILOT_FOOTER_HEIGHT: f32 = 24.0;

const HUD_HEADER_BG: Color = Color::new(0.06, 0.07, 0.09, 0.92);
const HUD_HEADER_SUB_BG: Color = Color::new(0.08, 0.09, 0.11, 0.72);
const HUD_DIVIDER_LINE: Color = Color::new(0.28, 0.32, 0.37, 0.90);
const HUD_DIVIDER_SHADOW: Color = Color::new(0.03, 0.04, 0.05, 0.90);

const HUD_TEXT_PRIMARY: Color = Color::new(0.95, 0.96, 0.98, 1.0);
const HUD_ACCENT_AMBER: Color = Color::new(0.98, 0.68, 0.25, 1.0);
const HUD_AMBER_HIGHLIGHT: Color = Color::new(1.0, 0.88, 0.56, 0.95);
const HUD_AMBER_FILL: Color = Color::new(0.98, 0.68, 0.25, 0.32);
const HUD_AMBER_GLOW: Color = Color::new(0.98, 0.64, 0.20, 0.22);
const HUD_CRITICAL_RED: Color = Color::new(0.96, 0.34, 0.22, 1.0);
const HUD_CRITICAL_FILL: Color = Color::new(0.96, 0.34, 0.22, 0.38);
const HUD_DEPLETED_OUTLINE: Color = Color::new(0.65, 0.26, 0.22, 0.72);
const HUD_MUTED: Color = Color::new(0.56, 0.61, 0.67, 1.0);
const HUD_MUTED_DARK: Color = Color::new(0.32, 0.36, 0.42, 0.85);
const HUD_PANEL_BG: Color = Color::new(0.10, 0.12, 0.15, 0.92);
const HUD_PANEL_INNER: Color = Color::new(0.18, 0.21, 0.25, 0.75);
const HUD_BAR_TRACK: Color = Color::new(0.07, 0.08, 0.10, 0.95);
const HUD_BAR_BORDER: Color = Color::new(0.52, 0.56, 0.62, 0.95);

/// Formatted top-left Score & High Score HUD fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScoreHudData {
    pub score_label: &'static str,
    pub score_value: String,
    pub high_score_label: &'static str,
    pub high_score_value: String,
    pub is_new_high_score: bool,
}

/// Pure geometry and text for the top-center Sector title and destructible-brick progress bar.
#[derive(Debug, Clone, PartialEq)]
pub struct SectorProgressHudLayout {
    pub header_text: String,
    pub percentage_text: String,
    pub ratio: f32,
    pub track_rect: Rect,
    pub fill_rect: Rect,
    /// X coordinate of the vertical leading-edge notch when progress is strictly between 0% and 100%.
    pub marker_x: Option<f32>,
}

/// Geometry of a single top-right System Integrity triangular icon slot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IntegritySlotLayout {
    pub bounds: Rect,
    pub outer_triangle: [SimVec2; 3],
    pub inner_triangle: [SimVec2; 3],
    pub active: bool,
}

/// Pure layout for the top-right System Integrity label and triangle icons.
#[derive(Debug, Clone, PartialEq)]
pub struct IntegrityHudLayout {
    pub label: &'static str,
    pub status: IntegrityStatus,
    pub slots: Vec<IntegritySlotLayout>,
    pub icons_bounds: Rect,
}

/// Optional compact `BOOST xN` badge shown beneath the Combo box during `BonusScore` boosts.
#[derive(Debug, Clone, PartialEq)]
pub struct BoostBadgeLayout {
    pub rect: Rect,
    pub text: String,
    pub remaining_ratio: f32,
}

/// Pure geometry and text for the right-margin `COMBO xN` box.
#[derive(Debug, Clone, PartialEq)]
pub struct ComboHudLayout {
    pub box_rect: Rect,
    pub top_left_chamfer: [SimVec2; 3],
    pub bottom_right_chamfer: [SimVec2; 3],
    pub label: &'static str,
    pub value_text: String,
    pub is_active: bool,
    pub boost_badge: Option<BoostBadgeLayout>,
}

/// Single formatted active module entry for the bottom-right Active Modules bar.
#[derive(Debug, Clone, PartialEq)]
pub struct HudModuleEntry {
    pub kind: PowerUpKind,
    pub label: String,
    pub timer_text: String,
    pub remaining_ratio: f32,
    pub accent_color: Rgba,
    pub low_time_warning: bool,
}

/// Pure formatted data and anchor geometry for the bottom-right Active Modules bar.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveModulesHudData {
    pub prefix: &'static str,
    pub empty_text: &'static str,
    pub entries: Vec<HudModuleEntry>,
    pub full_text: String,
    pub anchor_right_x: f32,
    pub bar_y: f32,
    pub bar_height: f32,
}

/// Pure geometry and status copy for the bottom-left Pilot `SYS // ACTIVE` badge.
#[derive(Debug, Clone, PartialEq)]
pub struct PilotBadgeHudLayout {
    pub box_rect: Rect,
    pub portrait_rect: Rect,
    pub footer_rect: Rect,
    pub status_text: &'static str,
    pub status: IntegrityStatus,
    pub is_active: bool,
}

/// Pure layout and copy for the top-right row-2 industrial Audio / Mute & BGM status readout.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioHudData {
    pub bounds: Rect,
    pub label: &'static str,
    pub status_text: &'static str,
    pub bgm_text: &'static str,
    pub full_text: String,
    pub muted: bool,
    pub music_enabled: bool,
}

/// Complete pure HUD layout snapshot derived from [`GameState`], decoupled from Macroquad draw calls.
#[derive(Debug, Clone, PartialEq)]
pub struct HudLayout {
    pub top_band: Rect,
    pub header_divider_y: f32,
    pub score: ScoreHudData,
    pub sector: SectorProgressHudLayout,
    pub integrity: IntegrityHudLayout,
    pub audio: AudioHudData,
    pub combo: ComboHudLayout,
    pub modules: ActiveModulesHudData,
    pub pilot_badge: PilotBadgeHudLayout,
}

/// Canonical display priority for active timed modules matching `Screenshot.jpeg`
/// (`LASER [EXT] | OVERSIZED [BEAM]`, followed by `BONUS [xN]`).
const fn module_display_priority(kind: PowerUpKind) -> u8 {
    match kind {
        PowerUpKind::LaserExt => 0,
        PowerUpKind::OversizedBeam => 1,
        PowerUpKind::BonusScore => 2,
        PowerUpKind::MultiBall => 3,
        PowerUpKind::IntegrityRepair => 4,
    }
}

/// Collects currently active timed HUD modules in deterministic canonical order.
pub fn collect_active_module_entries(state: &GameState) -> Vec<HudModuleEntry> {
    let mut active: Vec<&ActiveModule> = state
        .active_modules
        .modules
        .iter()
        .filter(|m| m.is_active() && m.hud_label().is_some())
        .collect();

    active.sort_by_key(|m| module_display_priority(m.kind));

    active
        .into_iter()
        .filter_map(|m| {
            let label = m.hud_label()?;
            let secs = m.remaining_seconds.ceil().max(1.0) as u32;
            Some(HudModuleEntry {
                kind: m.kind,
                label,
                timer_text: format!("{secs}s"),
                remaining_ratio: m.remaining_ratio(),
                accent_color: m.kind.visual().highlight,
                low_time_warning: m.remaining_seconds <= HUD_MODULE_LOW_TIME_SECONDS,
            })
        })
        .collect()
}

/// Computes the complete pure HUD layout in canonical 1280x720 virtual coordinates.
pub fn compute_hud_layout(state: &GameState) -> HudLayout {
    let top_wall_top = state.playfield.top_wall().top();
    let top_band_h = if top_wall_top.is_finite() && top_wall_top > 0.0 {
        HUD_TOP_BAND_HEIGHT.min(top_wall_top)
    } else {
        HUD_TOP_BAND_HEIGHT
    };
    let top_band = Rect::new(0.0, 0.0, VIRTUAL_WIDTH, top_band_h);
    let header_divider_y = HUD_TOP_ROW_HEIGHT.min(top_band_h * 0.60);

    // Top-left: Score & High Score
    let score = ScoreHudData {
        score_label: "SCORE //",
        score_value: format_score(state.score.score),
        high_score_label: "HIGH SCORE //",
        high_score_value: format_score(state.score.high_score),
        is_new_high_score: state.score.score > 0 && state.score.score >= state.score.high_score,
    };

    // Top-center: Sector title & destructible-brick progress bar
    let header_text = if state.campaign_cycle > 1 {
        format!(
            "{} [CYCLE {}]",
            state.sector.display_header(),
            state.campaign_cycle
        )
    } else {
        state.sector.display_header()
    };
    let progress = state.sector_progress();
    let ratio = progress.ratio().clamp(0.0, 1.0);
    let track_x = (VIRTUAL_WIDTH - HUD_PROGRESS_BAR_WIDTH) * 0.5;
    let row2_center_y = header_divider_y + (top_band_h - header_divider_y) * 0.5;
    let track_y = row2_center_y - HUD_PROGRESS_BAR_HEIGHT * 0.5;
    let track_rect = Rect::new(
        track_x,
        track_y,
        HUD_PROGRESS_BAR_WIDTH,
        HUD_PROGRESS_BAR_HEIGHT,
    );
    let fill_w = track_rect.width * ratio;
    let fill_rect = Rect::new(track_rect.x, track_rect.y, fill_w, track_rect.height);
    let marker_x = (ratio > 0.0 && ratio < 1.0).then_some(track_rect.x + fill_w);

    let sector = SectorProgressHudLayout {
        header_text,
        percentage_text: format!("{}%", progress.percentage_rounded()),
        ratio,
        track_rect,
        fill_rect,
        marker_x,
    };

    // Top-right row 1: System Integrity icons
    let integrity = compute_integrity_layout(state, header_divider_y);

    // Top-right row 2: Compact industrial Audio / Mute & BGM indicator
    let audio = compute_audio_hud_layout(state, header_divider_y, top_band_h);

    // Right margin: Combo box + optional score boost badge
    let combo = compute_combo_layout(state, top_band_h);

    // Bottom-right: Active modules bar
    let entries = collect_active_module_entries(state);
    let full_text = if entries.is_empty() {
        "MODULES: NONE".to_string()
    } else {
        let joined = entries
            .iter()
            .map(|e| format!("{} ({})", e.label, e.timer_text))
            .collect::<Vec<_>>()
            .join(" | ");
        format!("MODULES: {joined}")
    };
    let modules = ActiveModulesHudData {
        prefix: "MODULES:",
        empty_text: "NONE",
        entries,
        full_text,
        anchor_right_x: VIRTUAL_WIDTH - 18.0,
        bar_y: VIRTUAL_HEIGHT - HUD_MODULES_BAR_HEIGHT - 4.0,
        bar_height: HUD_MODULES_BAR_HEIGHT,
    };

    // Bottom-left: Pilot SYS // ACTIVE tactical badge matching Screenshot.jpeg
    let pilot_badge = compute_pilot_badge_layout(state);

    HudLayout {
        top_band,
        header_divider_y,
        score,
        sector,
        integrity,
        audio,
        combo,
        modules,
        pilot_badge,
    }
}

fn compute_audio_hud_layout(
    state: &GameState,
    header_divider_y: f32,
    top_band_h: f32,
) -> AudioHudData {
    let settings = state.audio_settings;
    let status_text = settings.hud_status_label();
    let bgm_text = if settings.muted || !settings.music_enabled {
        "BGM: OFF [B]"
    } else {
        "BGM: ON [B]"
    };
    let full_text = if settings.muted {
        "AUDIO // MUTED [M]".to_string()
    } else {
        format!("AUDIO // {status_text} [M]  {bgm_text}")
    };

    let row2_h = (top_band_h - header_divider_y).max(16.0);
    let box_h = (row2_h - 10.0).clamp(18.0, 24.0);
    let box_w = if settings.muted { 190.0 } else { 296.0 };
    let box_x = VIRTUAL_WIDTH - HUD_MARGIN_X - box_w;
    let box_y = header_divider_y + (row2_h - box_h) * 0.5;

    AudioHudData {
        bounds: Rect::new(box_x, box_y, box_w, box_h),
        label: "AUDIO //",
        status_text,
        bgm_text,
        full_text,
        muted: settings.muted,
        music_enabled: settings.music_enabled,
    }
}

fn compute_pilot_badge_layout(state: &GameState) -> PilotBadgeHudLayout {
    let left_wall_outer = state.playfield.left_wall().left();
    let max_w = (left_wall_outer - 22.0).max(76.0);
    let badge_w = HUD_PILOT_BADGE_WIDTH.min(max_w);
    let badge_h = HUD_PILOT_BADGE_HEIGHT;
    let badge_x = 14.0_f32.min((left_wall_outer - badge_w - 8.0).max(4.0));
    let badge_y = (VIRTUAL_HEIGHT - badge_h - 12.0).max(HUD_TOP_BAND_HEIGHT + 12.0);

    let box_rect = Rect::new(badge_x, badge_y, badge_w, badge_h);
    let footer_h = HUD_PILOT_FOOTER_HEIGHT.min(badge_h * 0.25);
    let portrait_h = (badge_h - footer_h).max(16.0);
    let portrait_rect = Rect::new(box_rect.x + 4.0, box_rect.y + 4.0, (box_rect.width - 8.0).max(8.0), (portrait_h - 6.0).max(8.0));
    let footer_rect = Rect::new(box_rect.x, box_rect.bottom() - footer_h, box_rect.width, footer_h);

    let status = state.integrity_status();
    let (status_text, is_active) = match (state.phase, status) {
        (GamePhase::GameOver, _) | (_, IntegrityStatus::Depleted) => ("SYS // OFFLINE", false),
        (GamePhase::Paused, _) => ("SYS // STANDBY", true),
        _ => ("SYS // ACTIVE", true),
    };

    PilotBadgeHudLayout {
        box_rect,
        portrait_rect,
        footer_rect,
        status_text,
        status,
        is_active,
    }
}

fn compute_integrity_layout(state: &GameState, header_divider_y: f32) -> IntegrityHudLayout {
    let status = state.integrity_status();
    let slot_count = state.max_integrity.max(state.integrity) as usize;
    let icons_total_w = if slot_count == 0 {
        0.0
    } else {
        slot_count as f32 * HUD_INTEGRITY_ICON_WIDTH
            + (slot_count - 1) as f32 * HUD_INTEGRITY_ICON_GAP
    };
    let icons_start_x = VIRTUAL_WIDTH - HUD_MARGIN_X - icons_total_w;
    let icon_top_y = (header_divider_y - HUD_INTEGRITY_ICON_HEIGHT) * 0.5 + 1.0;

    let mut slots = Vec::with_capacity(slot_count);
    for idx in 0..slot_count {
        let x = icons_start_x + idx as f32 * (HUD_INTEGRITY_ICON_WIDTH + HUD_INTEGRITY_ICON_GAP);
        let bounds = Rect::new(
            x,
            icon_top_y,
            HUD_INTEGRITY_ICON_WIDTH,
            HUD_INTEGRITY_ICON_HEIGHT,
        );
        let outer_triangle = [
            SimVec2::new(bounds.center().x, bounds.top()),
            SimVec2::new(bounds.left(), bounds.bottom()),
            SimVec2::new(bounds.right(), bounds.bottom()),
        ];
        let inner_triangle = [
            SimVec2::new(bounds.center().x, bounds.top() + 6.0),
            SimVec2::new(bounds.left() + 5.5, bounds.bottom() - 3.5),
            SimVec2::new(bounds.right() - 5.5, bounds.bottom() - 3.5),
        ];
        slots.push(IntegritySlotLayout {
            bounds,
            outer_triangle,
            inner_triangle,
            active: (idx as u8) < state.integrity,
        });
    }

    IntegrityHudLayout {
        label: "SYSTEM INTEGRITY //",
        status,
        slots,
        icons_bounds: Rect::new(
            icons_start_x,
            icon_top_y,
            icons_total_w,
            HUD_INTEGRITY_ICON_HEIGHT,
        ),
    }
}

fn compute_combo_layout(state: &GameState, top_band_h: f32) -> ComboHudLayout {
    let right_wall_outer = state.playfield.right_wall().right();
    let gutter_w = (VIRTUAL_WIDTH - right_wall_outer).max(0.0);
    let combo_w = HUD_COMBO_BOX_WIDTH.min((gutter_w - 8.0).max(96.0));
    let combo_h = HUD_COMBO_BOX_HEIGHT;

    let combo_x = if gutter_w >= combo_w + 8.0 {
        right_wall_outer + (gutter_w - combo_w) * 0.5
    } else {
        (VIRTUAL_WIDTH - combo_w - 12.0).max(0.0)
    };
    let combo_y = (state.playfield.top_wall().top() + 4.0).max(top_band_h + 6.0);
    let box_rect = Rect::new(combo_x, combo_y, combo_w, combo_h);

    let c = HUD_COMBO_CHAMFER_SIZE.min(combo_w * 0.25).min(combo_h * 0.25);
    let top_left_chamfer = [
        SimVec2::new(box_rect.left(), box_rect.top()),
        SimVec2::new(box_rect.left() + c, box_rect.top()),
        SimVec2::new(box_rect.left(), box_rect.top() + c),
    ];
    let bottom_right_chamfer = [
        SimVec2::new(box_rect.right(), box_rect.bottom()),
        SimVec2::new(box_rect.right() - c, box_rect.bottom()),
        SimVec2::new(box_rect.right(), box_rect.bottom() - c),
    ];

    let boost_badge = if state.score.is_bonus_multiplier_active() {
        let remaining_ratio = state
            .active_modules
            .get(PowerUpKind::BonusScore)
            .map_or(1.0, |m| m.remaining_ratio());
        Some(BoostBadgeLayout {
            rect: Rect::new(box_rect.x, box_rect.bottom() + 8.0, box_rect.width, 30.0),
            text: format!("BOOST x{}", state.score.bonus_multiplier),
            remaining_ratio,
        })
    } else {
        None
    };

    ComboHudLayout {
        box_rect,
        top_left_chamfer,
        bottom_right_chamfer,
        label: "COMBO",
        value_text: format!("x{}", state.score.combo_multiplier),
        is_active: state.score.is_combo_active(),
        boost_badge,
    }
}

fn to_mq_vec(v: SimVec2) -> Vec2 {
    vec2(v.x, v.y)
}

fn to_mq_color(rgba: Rgba) -> Color {
    Color::new(rgba.r, rgba.g, rgba.b, rgba.a)
}

/// Draws the complete HUD matching the `Screenshot.jpeg` layout in virtual canvas coordinates.
pub fn render_hud(state: &GameState) {
    render_hud_with_assets(state, None);
}

/// Draws the complete HUD including the bottom-left Pilot `SYS // ACTIVE` badge and
/// GPU shader glow accents when `assets` is provided.
pub fn render_hud_with_assets(state: &GameState, assets: Option<&RenderAssets>) {
    let layout = compute_hud_layout(state);
    let shaders = assets.map(|a| &a.shaders);

    render_top_header_band(&layout);
    render_score_section(&layout.score, layout.header_divider_y, layout.top_band.bottom());
    render_sector_section(&layout.sector, layout.header_divider_y, shaders);
    render_system_integrity(&layout.integrity, layout.header_divider_y, shaders);
    render_audio_status(&layout.audio);
    render_combo_box(&layout.combo, shaders);
    render_pilot_badge(&layout.pilot_badge, assets);
    render_active_modules_bar(&layout.modules);
}

fn render_top_header_band(layout: &HudLayout) {
    // Upper row backdrop (Score / Sector Title / System Integrity)
    draw_rectangle(
        layout.top_band.x,
        layout.top_band.y,
        layout.top_band.width,
        layout.header_divider_y,
        HUD_HEADER_BG,
    );

    // Lower row backdrop (High Score / Progress bar)
    let row2_h = (layout.top_band.height - layout.header_divider_y).max(0.0);
    if row2_h > 0.0 {
        draw_rectangle(
            layout.top_band.x,
            layout.header_divider_y,
            layout.top_band.width,
            row2_h,
            HUD_HEADER_SUB_BG,
        );
    }

    // Crisp horizontal industrial divider rail separating header row 1 and row 2
    draw_line(
        16.0,
        layout.header_divider_y,
        VIRTUAL_WIDTH - 16.0,
        layout.header_divider_y,
        1.5,
        HUD_DIVIDER_LINE,
    );
    draw_line(
        16.0,
        layout.header_divider_y + 1.5,
        VIRTUAL_WIDTH - 16.0,
        layout.header_divider_y + 1.5,
        1.0,
        HUD_DIVIDER_SHADOW,
    );
}

fn render_score_section(score: &ScoreHudData, divider_y: f32, band_bottom: f32) {
    // Top-left row 1: "SCORE // " (primary white) + "042,850" (amber) matching Screenshot.jpeg
    let score_font = 28.0;
    let score_prefix = format!("{} ", score.score_label);
    let score_prefix_dims = measure_text(&score_prefix, None, score_font as u16, 1.0);
    let row1_baseline = (divider_y + score_prefix_dims.offset_y) * 0.5;

    draw_text(
        &score_prefix,
        HUD_MARGIN_X,
        row1_baseline,
        score_font,
        HUD_TEXT_PRIMARY,
    );
    draw_text(
        &score.score_value,
        HUD_MARGIN_X + score_prefix_dims.width,
        row1_baseline,
        score_font,
        HUD_ACCENT_AMBER,
    );

    // Top-left row 2: "HIGH SCORE // " (amber) + "150,000" (primary white) matching Screenshot.jpeg
    let high_font = 20.0;
    let high_prefix = format!("{} ", score.high_score_label);
    let high_prefix_dims = measure_text(&high_prefix, None, high_font as u16, 1.0);
    let row2_center_y = divider_y + (band_bottom - divider_y) * 0.5;
    let row2_baseline = row2_center_y + high_prefix_dims.offset_y * 0.5;

    draw_text(
        &high_prefix,
        HUD_MARGIN_X,
        row2_baseline,
        high_font,
        HUD_ACCENT_AMBER,
    );
    let high_val_color = if score.is_new_high_score {
        HUD_AMBER_HIGHLIGHT
    } else {
        HUD_TEXT_PRIMARY
    };
    draw_text(
        &score.high_score_value,
        HUD_MARGIN_X + high_prefix_dims.width,
        row2_baseline,
        high_font,
        high_val_color,
    );
}

fn render_sector_section(
    sector: &SectorProgressHudLayout,
    divider_y: f32,
    shaders: Option<&GlowShaderSet>,
) {
    // Top-center row 1: Sector title
    let header_font = 24.0;
    let header_dims = measure_text(&sector.header_text, None, header_font as u16, 1.0);
    let header_x = (VIRTUAL_WIDTH - header_dims.width) * 0.5;
    let header_baseline = (divider_y + header_dims.offset_y) * 0.5;
    draw_text(
        &sector.header_text,
        header_x,
        header_baseline,
        header_font,
        HUD_TEXT_PRIMARY,
    );

    // Top-center row 2: Industrial progress bar matching Screenshot.jpeg
    let track = sector.track_rect;
    draw_rectangle(track.x, track.y, track.width, track.height, HUD_BAR_TRACK);

    // Recessed inner shadow along top edge of track
    draw_line(
        track.left() + 1.0,
        track.top() + 1.5,
        track.right() - 1.0,
        track.top() + 1.5,
        1.0,
        HUD_DIVIDER_SHADOW,
    );

    // Amber fill with inner specular core strip
    let fill = sector.fill_rect;
    if fill.width > 0.5 {
        let inset = 1.5;
        let inner_w = (fill.width - inset).max(1.0).min(track.width - inset * 2.0);
        let inner_h = (track.height - inset * 2.0).max(2.0);
        draw_rectangle(
            track.x + inset,
            track.y + inset,
            inner_w,
            inner_h,
            HUD_ACCENT_AMBER,
        );
        if inner_h >= 4.0 {
            draw_rectangle(
                track.x + inset,
                track.y + inset + 1.0,
                inner_w,
                (inner_h * 0.35).max(1.5),
                HUD_AMBER_HIGHLIGHT,
            );
        }
    }

    // Outer metallic frame around progress bar
    draw_rectangle_lines(
        track.x,
        track.y,
        track.width,
        track.height,
        1.5,
        HUD_BAR_BORDER,
    );

    // Vertical leading-edge marker notch extending slightly above and below the bar
    if let Some(mx) = sector.marker_x {
        if let Some(sh) = shaders {
            let fill = sector.fill_rect;
            if fill.width > 4.0 {
                sh.draw_strip_glow(
                    fill.x - 4.0,
                    track.y - 6.0,
                    fill.width + 8.0,
                    track.height + 12.0,
                    Color::new(1.0, 0.64, 0.18, 0.45),
                    false,
                    4.2,
                    2.6,
                    0.06,
                );
            }
            sh.draw_radial_glow(
                mx,
                track.center().y,
                16.0,
                Color::new(1.0, 0.74, 0.28, 0.72),
                2.8,
                0.70,
                4.2,
                0.10,
            );
        }
        draw_line(
            mx,
            track.top() - 4.0,
            mx,
            track.bottom() + 4.0,
            4.0,
            HUD_AMBER_GLOW,
        );
        draw_line(
            mx,
            track.top() - 3.5,
            mx,
            track.bottom() + 3.5,
            2.0,
            HUD_AMBER_HIGHLIGHT,
        );
    }

    // Compact percentage readout right of the progress bar
    let pct_font = 16.0;
    let pct_dims = measure_text(&sector.percentage_text, None, pct_font as u16, 1.0);
    let pct_color = if sector.ratio > 0.0 {
        HUD_ACCENT_AMBER
    } else {
        HUD_MUTED
    };
    draw_text(
        &sector.percentage_text,
        track.right() + 10.0,
        track.center().y + pct_dims.offset_y * 0.5,
        pct_font,
        pct_color,
    );
}

fn render_system_integrity(
    integrity: &IntegrityHudLayout,
    header_divider_y: f32,
    shaders: Option<&GlowShaderSet>,
) {
    let label_font = 20.0;
    let label_dims = measure_text(integrity.label, None, label_font as u16, 1.0);
    let label_color = match integrity.status {
        IntegrityStatus::Depleted => HUD_CRITICAL_RED,
        _ => HUD_TEXT_PRIMARY,
    };
    let label_baseline = (header_divider_y + label_dims.offset_y) * 0.5;
    draw_text(
        integrity.label,
        integrity.icons_bounds.left() - label_dims.width - 10.0,
        label_baseline,
        label_font,
        label_color,
    );

    let (active_fill, active_outline, active_glow) = match integrity.status {
        IntegrityStatus::Critical => (
            HUD_CRITICAL_FILL,
            HUD_CRITICAL_RED,
            Color::new(0.96, 0.34, 0.22, 0.22),
        ),
        _ => (HUD_AMBER_FILL, HUD_ACCENT_AMBER, HUD_AMBER_GLOW),
    };
    let empty_outline = match integrity.status {
        IntegrityStatus::Depleted => HUD_DEPLETED_OUTLINE,
        _ => Color::new(HUD_MUTED.r, HUD_MUTED.g, HUD_MUTED.b, 0.55),
    };

    for slot in &integrity.slots {
        let [t, bl, br] = slot.outer_triangle.map(to_mq_vec);
        if slot.active {
            // Luminous GPU radial bloom behind active integrity triangles
            if let Some(sh) = shaders {
                let glow_col = match integrity.status {
                    IntegrityStatus::Critical => Color::new(1.0, 0.30, 0.16, 0.62),
                    _ => Color::new(1.0, 0.66, 0.18, 0.50),
                };
                sh.draw_radial_glow(
                    slot.bounds.center().x,
                    slot.bounds.center().y + 1.0,
                    slot.bounds.width * 1.15,
                    glow_col,
                    2.8,
                    0.45,
                    if integrity.status == IntegrityStatus::Critical { 7.0 } else { 2.4 },
                    if integrity.status == IntegrityStatus::Critical { 0.20 } else { 0.06 },
                );
            }
            // Subtle outer halo echoing Screenshot.jpeg's illuminated amber triangles
            let glow_t = vec2(t.x, t.y - 2.0);
            let glow_bl = vec2(bl.x - 2.0, bl.y + 1.5);
            let glow_br = vec2(br.x + 2.0, br.y + 1.5);
            draw_triangle(glow_t, glow_bl, glow_br, active_glow);

            draw_triangle(t, bl, br, active_fill);
            draw_triangle_lines(t, bl, br, 2.0, active_outline);

            let [it, ibl, ibr] = slot.inner_triangle.map(to_mq_vec);
            draw_triangle_lines(it, ibl, ibr, 1.3, active_outline);
        } else {
            draw_triangle(t, bl, br, HUD_PANEL_BG);
            draw_triangle_lines(t, bl, br, 1.5, empty_outline);
        }
    }
}

fn render_audio_status(audio: &AudioHudData) {
    let b = audio.bounds;
    let accent = if audio.muted {
        HUD_CRITICAL_RED
    } else {
        HUD_ACCENT_AMBER
    };
    let border = if audio.muted {
        HUD_DEPLETED_OUTLINE
    } else {
        Color::new(HUD_ACCENT_AMBER.r, HUD_ACCENT_AMBER.g, HUD_ACCENT_AMBER.b, 0.52)
    };

    draw_rectangle(b.x, b.y, b.width, b.height, HUD_PANEL_BG);
    draw_rectangle(b.x, b.y, 3.0, b.height, accent);
    draw_rectangle_lines(b.x, b.y, b.width, b.height, 1.0, border);

    // Compact geometric speaker icon on the left side of the pill
    let icon_x = b.x + 10.0;
    let icon_cy = b.center().y;
    let speaker_col = if audio.muted { HUD_MUTED } else { accent };
    draw_rectangle(icon_x, icon_cy - 3.0, 4.0, 6.0, speaker_col);
    draw_triangle(
        vec2(icon_x + 3.5, icon_cy - 3.0),
        vec2(icon_x + 8.5, icon_cy - 6.0),
        vec2(icon_x + 8.5, icon_cy + 6.0),
        speaker_col,
    );
    draw_triangle(
        vec2(icon_x + 3.5, icon_cy + 3.0),
        vec2(icon_x + 3.5, icon_cy - 3.0),
        vec2(icon_x + 8.5, icon_cy + 6.0),
        speaker_col,
    );
    if audio.muted {
        draw_line(
            icon_x - 1.0,
            icon_cy - 6.0,
            icon_x + 11.0,
            icon_cy + 6.0,
            1.8,
            HUD_CRITICAL_RED,
        );
    } else {
        draw_line(
            icon_x + 11.0,
            icon_cy - 3.0,
            icon_x + 11.0,
            icon_cy + 3.0,
            1.3,
            HUD_AMBER_HIGHLIGHT,
        );
        if audio.music_enabled {
            draw_line(
                icon_x + 14.0,
                icon_cy - 5.0,
                icon_x + 14.0,
                icon_cy + 5.0,
                1.3,
                HUD_ACCENT_AMBER,
            );
        }
    }

    let font_size = 14.0;
    let dims = measure_text(&audio.full_text, None, font_size as u16, 1.0);
    let baseline = b.center().y + dims.offset_y * 0.45;
    let text_x = (b.right() - dims.width - 8.0).max(icon_x + 19.0);
    let text_col = if audio.muted {
        HUD_CRITICAL_RED
    } else {
        HUD_TEXT_PRIMARY
    };
    draw_text(&audio.full_text, text_x, baseline, font_size, text_col);
}

fn render_combo_box(combo: &ComboHudLayout, shaders: Option<&GlowShaderSet>) {
    let b = combo.box_rect;
    let border_color = if combo.is_active {
        HUD_ACCENT_AMBER
    } else {
        HUD_MUTED
    };
    let chamfer_color = if combo.is_active {
        HUD_ACCENT_AMBER
    } else {
        HUD_MUTED_DARK
    };
    let label_color = if combo.is_active {
        HUD_ACCENT_AMBER
    } else {
        HUD_TEXT_PRIMARY
    };
    let value_color = if combo.is_active {
        HUD_ACCENT_AMBER
    } else {
        HUD_TEXT_PRIMARY
    };

    // Subtle outer glow when a multi-hit combo is active
    if combo.is_active {
        if let Some(sh) = shaders {
            sh.draw_radial_glow(
                b.center().x,
                b.center().y,
                b.width.max(b.height) * 0.92,
                Color::new(1.0, 0.62, 0.16, 0.34),
                2.4,
                0.28,
                3.6,
                0.10,
            );
        }
        draw_rectangle_lines(
            b.x - 1.5,
            b.y - 1.5,
            b.width + 3.0,
            b.height + 3.0,
            2.0,
            HUD_AMBER_GLOW,
        );
    }

    draw_rectangle(b.x, b.y, b.width, b.height, HUD_PANEL_BG);
    draw_rectangle_lines(
        b.x + 3.0,
        b.y + 3.0,
        (b.width - 6.0).max(1.0),
        (b.height - 6.0).max(1.0),
        1.0,
        HUD_PANEL_INNER,
    );
    draw_rectangle_lines(b.x, b.y, b.width, b.height, 1.8, border_color);

    // Top-left & bottom-right chamfered corner accent triangles matching Screenshot.jpeg
    let [tl0, tl1, tl2] = combo.top_left_chamfer.map(to_mq_vec);
    draw_triangle(tl0, tl1, tl2, chamfer_color);
    let [br0, br1, br2] = combo.bottom_right_chamfer.map(to_mq_vec);
    draw_triangle(br0, br1, br2, chamfer_color);

    // "COMBO" header label
    let label_font = 22.0;
    let label_dims = measure_text(combo.label, None, label_font as u16, 1.0);
    draw_text(
        combo.label,
        b.center().x - label_dims.width * 0.5,
        b.top() + 30.0,
        label_font,
        label_color,
    );

    // Large "xN" multiplier value
    let value_font = 36.0;
    let value_dims = measure_text(&combo.value_text, None, value_font as u16, 1.0);
    draw_text(
        &combo.value_text,
        b.center().x - value_dims.width * 0.5,
        b.top() + 68.0,
        value_font,
        value_color,
    );

    // Optional timed score-boost badge directly below the Combo box
    if let Some(boost) = &combo.boost_badge {
        let br = boost.rect;
        draw_rectangle(br.x, br.y, br.width, br.height, HUD_PANEL_BG);
        draw_rectangle_lines(br.x, br.y, br.width, br.height, 1.4, HUD_ACCENT_AMBER);

        let boost_font = 16.0;
        let boost_dims = measure_text(&boost.text, None, boost_font as u16, 1.0);
        draw_text(
            &boost.text,
            br.center().x - boost_dims.width * 0.5,
            br.top() + 18.0,
            boost_font,
            HUD_AMBER_HIGHLIGHT,
        );

        // Compact remaining-duration bar at the bottom of the boost badge
        let bar_margin = 6.0;
        let bar_w = (br.width - bar_margin * 2.0).max(0.0);
        let bar_h = 3.0;
        let bar_x = br.left() + bar_margin;
        let bar_y = br.bottom() - 6.0;
        draw_rectangle(bar_x, bar_y, bar_w, bar_h, HUD_BAR_TRACK);
        draw_rectangle(
            bar_x,
            bar_y,
            bar_w * boost.remaining_ratio.clamp(0.0, 1.0),
            bar_h,
            HUD_ACCENT_AMBER,
        );
    }
}

/// Renders the bottom-left Pilot `SYS // ACTIVE` tactical monitor badge matching `Screenshot.jpeg`.
fn render_pilot_badge(badge: &PilotBadgeHudLayout, assets: Option<&RenderAssets>) {
    let b = badge.box_rect;
    let p = badge.portrait_rect;
    let f = badge.footer_rect;

    let accent = match (badge.is_active, badge.status) {
        (false, _) | (_, IntegrityStatus::Depleted) => HUD_CRITICAL_RED,
        (true, IntegrityStatus::Critical) => Color::new(1.0, 0.48, 0.22, 1.0),
        (true, _) => HUD_ACCENT_AMBER,
    };
    let glow_rgb = match (badge.is_active, badge.status) {
        (false, _) | (_, IntegrityStatus::Depleted) => [0.96, 0.32, 0.20],
        (true, IntegrityStatus::Critical) => [1.0, 0.50, 0.20],
        (true, _) => [0.82, 0.88, 0.96],
    };

    // Translucent dark tactical glass housing
    draw_rectangle(b.x, b.y, b.width, b.height, Color::new(0.06, 0.08, 0.10, 0.88));
    draw_rectangle_lines(
        b.x,
        b.y,
        b.width,
        b.height,
        1.2,
        Color::new(0.42, 0.48, 0.56, 0.72),
    );

    // Subtle footer strip backing + separator rail
    draw_rectangle(f.x, f.y, f.width, f.height, Color::new(0.05, 0.06, 0.08, 0.94));
    draw_line(
        f.left() + 4.0,
        f.top(),
        f.right() - 4.0,
        f.top(),
        1.0,
        Color::new(accent.r, accent.g, accent.b, 0.55),
    );

    // Technical line-art aviator/pilot helmet sprite with tactical scanline & phosphor shader
    if let Some(a) = assets {
        a.shaders.draw_holo_texture(
            &a.textures.pilot_portrait,
            p.x,
            p.y,
            p.width,
            p.height,
            WHITE,
            glow_rgb,
            0.85,
        );
        // Subtle status glow behind the bottom status strip
        a.shaders.draw_strip_glow(
            f.x + 6.0,
            f.y + 2.0,
            (f.width - 12.0).max(4.0),
            (f.height - 4.0).max(4.0),
            Color::new(accent.r, accent.g, accent.b, 0.30),
            false,
            3.4,
            2.4,
            0.08,
        );
    } else {
        // Minimal geometric fallback if called without GPU assets
        let cx = p.center().x;
        let cy = p.center().y;
        let r = p.width.min(p.height) * 0.32;
        draw_circle_lines(cx, cy, r, 1.5, HUD_TEXT_PRIMARY);
    }

    // Crisp outer tactical corner L-brackets matching Screenshot.jpeg
    let arm = 12.0;
    let brk_col = Color::new(0.84, 0.89, 0.95, 0.92);
    // Top-left
    draw_line(b.left() - 1.0, b.top() - 1.0, b.left() + arm, b.top() - 1.0, 2.0, brk_col);
    draw_line(b.left() - 1.0, b.top() - 1.0, b.left() - 1.0, b.top() + arm, 2.0, brk_col);
    // Top-right
    draw_line(b.right() + 1.0, b.top() - 1.0, b.right() - arm, b.top() - 1.0, 2.0, brk_col);
    draw_line(b.right() + 1.0, b.top() - 1.0, b.right() + 1.0, b.top() + arm, 2.0, brk_col);
    // Bottom-left
    draw_line(b.left() - 1.0, b.bottom() + 1.0, b.left() + arm, b.bottom() + 1.0, 2.0, brk_col);
    draw_line(b.left() - 1.0, b.bottom() + 1.0, b.left() - 1.0, b.bottom() - arm, 2.0, brk_col);
    // Bottom-right
    draw_line(b.right() + 1.0, b.bottom() + 1.0, b.right() - arm, b.bottom() + 1.0, 2.0, brk_col);
    draw_line(b.right() + 1.0, b.bottom() + 1.0, b.right() + 1.0, b.bottom() - arm, 2.0, brk_col);

    // Status label ("SYS // ACTIVE") centered inside the footer band
    let font_size = 14.0;
    let dims = measure_text(badge.status_text, None, font_size as u16, 1.0);
    let tx = f.center().x - dims.width * 0.5;
    let ty = f.center().y + dims.offset_y * 0.45;
    draw_text(badge.status_text, tx, ty, font_size, accent);
}

fn render_active_modules_bar(modules: &ActiveModulesHudData) {
    let font_size = 17.0;
    let font_u16 = font_size as u16;
    let pad_x = 12.0;

    let prefix_text = format!("{} ", modules.prefix);
    let prefix_dims = measure_text(&prefix_text, None, font_u16, 1.0);
    let sep_text = " | ";
    let sep_dims = measure_text(sep_text, None, font_u16, 1.0);

    // Measure every rendered segment so the backing plate wraps cleanly and timer bars align
    let mut segment_widths = Vec::with_capacity(modules.entries.len());
    let mut content_w = prefix_dims.width;

    if modules.entries.is_empty() {
        content_w += measure_text(modules.empty_text, None, font_u16, 1.0).width;
    } else {
        for (idx, entry) in modules.entries.iter().enumerate() {
            if idx > 0 {
                content_w += sep_dims.width;
            }
            let label_w = measure_text(&entry.label, None, font_u16, 1.0).width;
            let timer_str = format!(" {}", entry.timer_text);
            let timer_w = measure_text(&timer_str, None, font_u16, 1.0).width;
            let total_seg_w = label_w + timer_w;
            segment_widths.push((label_w, timer_str, total_seg_w));
            content_w += total_seg_w;
        }
    }

    let has_active = !modules.entries.is_empty();
    let bar_w = content_w + pad_x * 2.0;
    let bar_x = (modules.anchor_right_x - bar_w).max(16.0);
    let bar_y = modules.bar_y;
    let bar_h = modules.bar_height;

    let border_color = if has_active {
        Color::new(HUD_ACCENT_AMBER.r, HUD_ACCENT_AMBER.g, HUD_ACCENT_AMBER.b, 0.72)
    } else {
        HUD_MUTED_DARK
    };

    // Subtle dark backing strip so bottom-right text stays crisp over the canvas edge
    draw_rectangle(bar_x, bar_y, bar_w, bar_h, HUD_PANEL_BG);
    draw_rectangle_lines(bar_x, bar_y, bar_w, bar_h, 1.2, border_color);
    if has_active {
        draw_rectangle(bar_x, bar_y, 3.0, bar_h, HUD_ACCENT_AMBER);
    }

    let text_baseline = bar_y + (bar_h + prefix_dims.offset_y) * 0.5 - 2.0;
    let mut cursor_x = bar_x + pad_x;

    // "MODULES: " prefix matching Screenshot.jpeg
    draw_text(&prefix_text, cursor_x, text_baseline, font_size, HUD_MUTED);
    cursor_x += prefix_dims.width;

    if modules.entries.is_empty() {
        draw_text(
            modules.empty_text,
            cursor_x,
            text_baseline,
            font_size,
            HUD_MUTED,
        );
        return;
    }

    for (idx, (entry, (label_w, timer_str, total_seg_w))) in modules
        .entries
        .iter()
        .zip(segment_widths.iter())
        .enumerate()
    {
        if idx > 0 {
            draw_text(sep_text, cursor_x, text_baseline, font_size, HUD_MUTED);
            cursor_x += sep_dims.width;
        }

        let seg_start_x = cursor_x;
        let timer_color = if entry.low_time_warning {
            HUD_CRITICAL_RED
        } else {
            HUD_ACCENT_AMBER
        };

        draw_text(
            &entry.label,
            cursor_x,
            text_baseline,
            font_size,
            HUD_TEXT_PRIMARY,
        );
        draw_text(
            timer_str,
            cursor_x + *label_w,
            text_baseline,
            font_size,
            timer_color,
        );

        // Compact remaining-time progress bar directly beneath this module segment
        let meter_y = bar_y + bar_h - 4.0;
        let meter_h = 2.0;
        let meter_color = if entry.low_time_warning {
            HUD_CRITICAL_RED
        } else {
            to_mq_color(entry.accent_color)
        };
        draw_rectangle(seg_start_x, meter_y, *total_seg_w, meter_h, HUD_BAR_TRACK);
        draw_rectangle(
            seg_start_x,
            meter_y,
            *total_seg_w * entry.remaining_ratio.clamp(0.0, 1.0),
            meter_h,
            meter_color,
        );

        cursor_x += *total_seg_w;
    }
}
