//! Simplified initial HUD rendering aligned with the Screenshot.jpeg layout:
//! - Top-left: Score & High Score
//! - Top-center: Sector title & progress bar
//! - Top-right: System Integrity indicators
//! - Right: Combo multiplier badge
//! - Bottom-right: Active paddle modules bar

use macroquad::prelude::*;

use crate::game::{GameState, IntegrityStatus, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, format_score};

const HUD_TEXT_PRIMARY: Color = Color::new(0.95, 0.96, 0.98, 1.0);
const HUD_ACCENT_AMBER: Color = Color::new(0.98, 0.68, 0.25, 1.0);
const HUD_AMBER_FILL: Color = Color::new(0.98, 0.68, 0.25, 0.32);
const HUD_CRITICAL_RED: Color = Color::new(0.96, 0.34, 0.22, 1.0);
const HUD_CRITICAL_FILL: Color = Color::new(0.96, 0.34, 0.22, 0.38);
const HUD_DEPLETED_OUTLINE: Color = Color::new(0.65, 0.26, 0.22, 0.70);
const HUD_MUTED: Color = Color::new(0.55, 0.60, 0.66, 1.0);
const HUD_PANEL_BG: Color = Color::new(0.11, 0.13, 0.15, 0.90);

/// Draws the top, side, and bottom HUD elements in virtual canvas coordinates.
pub fn render_hud(state: &GameState) {
    // Top-left: Score & High Score
    draw_text(
        format!("SCORE // {}", format_score(state.score.score)),
        24.0,
        38.0,
        28.0,
        HUD_ACCENT_AMBER,
    );
    draw_text(
        format!("HIGH SCORE // {}", format_score(state.score.high_score)),
        24.0,
        64.0,
        20.0,
        HUD_TEXT_PRIMARY,
    );

    // Top-center: Sector title & destructible brick progress bar + percentage
    let header = if state.campaign_cycle > 1 {
        format!("{} [CYCLE {}]", state.sector.display_header(), state.campaign_cycle)
    } else {
        state.sector.display_header()
    };
    let header_dims = measure_text(&header, None, 24, 1.0);
    let header_x = (VIRTUAL_WIDTH - header_dims.width) * 0.5;
    draw_text(&header, header_x, 34.0, 24.0, HUD_TEXT_PRIMARY);

    let bar_w = 300.0;
    let bar_h = 10.0;
    let bar_x = (VIRTUAL_WIDTH - bar_w) * 0.5;
    let bar_y = 50.0;
    draw_rectangle(bar_x, bar_y, bar_w, bar_h, HUD_PANEL_BG);
    let progress = state.sector_progress();
    let fill_w = bar_w * progress.ratio();
    draw_rectangle(bar_x, bar_y, fill_w, bar_h, HUD_ACCENT_AMBER);
    if fill_w > 0.0 && fill_w < bar_w {
        draw_line(
            bar_x + fill_w,
            bar_y - 2.0,
            bar_x + fill_w,
            bar_y + bar_h + 2.0,
            2.0,
            HUD_TEXT_PRIMARY,
        );
    }
    draw_rectangle_lines(bar_x, bar_y, bar_w, bar_h, 1.5, HUD_MUTED);

    let pct_text = format!("{}%", progress.percentage_rounded());
    draw_text(
        &pct_text,
        bar_x + bar_w + 10.0,
        bar_y + bar_h,
        16.0,
        HUD_ACCENT_AMBER,
    );

    // Top-right: System Integrity label + triangular icons matching Screenshot.jpeg
    render_system_integrity(state);

    // Right: Combo box
    let combo_x = VIRTUAL_WIDTH - 144.0;
    let combo_y = 96.0;
    let combo_w = 120.0;
    let combo_h = 74.0;
    let combo_active = state.score.is_combo_active();
    let combo_border = if combo_active {
        HUD_ACCENT_AMBER
    } else {
        HUD_MUTED
    };
    let combo_value_color = if combo_active {
        HUD_ACCENT_AMBER
    } else {
        HUD_TEXT_PRIMARY
    };
    draw_rectangle(combo_x, combo_y, combo_w, combo_h, HUD_PANEL_BG);
    draw_rectangle_lines(combo_x, combo_y, combo_w, combo_h, 1.5, combo_border);
    let combo_label_dims = measure_text("COMBO", None, 22, 1.0);
    draw_text(
        "COMBO",
        combo_x + (combo_w - combo_label_dims.width) * 0.5,
        combo_y + 28.0,
        22.0,
        if combo_active { HUD_ACCENT_AMBER } else { HUD_TEXT_PRIMARY },
    );
    let combo_text = format!("x{}", state.score.combo_multiplier);
    let combo_text_dims = measure_text(&combo_text, None, 30, 1.0);
    draw_text(
        &combo_text,
        combo_x + (combo_w - combo_text_dims.width) * 0.5,
        combo_y + 60.0,
        30.0,
        combo_value_color,
    );

    if state.score.is_bonus_multiplier_active() {
        let boost_text = format!("BOOST x{}", state.score.bonus_multiplier);
        let boost_dims = measure_text(&boost_text, None, 16, 1.0);
        let boost_y = combo_y + combo_h + 22.0;
        draw_rectangle(combo_x, combo_y + combo_h + 4.0, combo_w, 24.0, HUD_PANEL_BG);
        draw_rectangle_lines(
            combo_x,
            combo_y + combo_h + 4.0,
            combo_w,
            24.0,
            1.2,
            HUD_ACCENT_AMBER,
        );
        draw_text(
            &boost_text,
            combo_x + (combo_w - boost_dims.width) * 0.5,
            boost_y,
            16.0,
            HUD_ACCENT_AMBER,
        );
    }

    // Bottom-right: Active modules summary with stack levels & remaining timers
    let module_entries: Vec<String> = state
        .active_modules
        .modules
        .iter()
        .filter(|m| m.is_active())
        .filter_map(|m| {
            let label = m.hud_label()?;
            Some(format!("{label} ({:.0}s)", m.remaining_seconds.ceil()))
        })
        .collect();
    let (modules_text, modules_color) = if module_entries.is_empty() {
        ("MODULES: NONE".to_string(), HUD_MUTED)
    } else {
        (
            format!("MODULES: {}", module_entries.join(" | ")),
            HUD_ACCENT_AMBER,
        )
    };
    let mod_dims = measure_text(&modules_text, None, 18, 1.0);
    draw_text(
        &modules_text,
        VIRTUAL_WIDTH - mod_dims.width - 24.0,
        VIRTUAL_HEIGHT - 18.0,
        18.0,
        modules_color,
    );
}

fn render_system_integrity(state: &GameState) {
    let status = state.integrity_status();
    let slot_count = state.max_integrity.max(state.integrity) as usize;
    let icon_w = 20.0;
    let icon_h = 18.0;
    let icon_gap = 8.0;
    let right_margin = 24.0;

    let icons_total_w = if slot_count == 0 {
        0.0
    } else {
        slot_count as f32 * icon_w + (slot_count - 1) as f32 * icon_gap
    };
    let icons_start_x = VIRTUAL_WIDTH - right_margin - icons_total_w;
    let icon_top_y = 22.0;

    let label = "SYSTEM INTEGRITY //";
    let label_size = 20.0;
    let label_dims = measure_text(label, None, label_size as u16, 1.0);
    let label_color = match status {
        IntegrityStatus::Depleted => HUD_CRITICAL_RED,
        _ => HUD_TEXT_PRIMARY,
    };
    draw_text(
        label,
        icons_start_x - label_dims.width - 10.0,
        38.0,
        label_size,
        label_color,
    );

    let (active_fill, active_outline) = match status {
        IntegrityStatus::Critical => (HUD_CRITICAL_FILL, HUD_CRITICAL_RED),
        _ => (HUD_AMBER_FILL, HUD_ACCENT_AMBER),
    };
    let empty_outline = match status {
        IntegrityStatus::Depleted => HUD_DEPLETED_OUTLINE,
        _ => Color::new(HUD_MUTED.r, HUD_MUTED.g, HUD_MUTED.b, 0.55),
    };

    for idx in 0..slot_count {
        let x = icons_start_x + idx as f32 * (icon_w + icon_gap);
        let top = vec2(x + icon_w * 0.5, icon_top_y);
        let bottom_left = vec2(x, icon_top_y + icon_h);
        let bottom_right = vec2(x + icon_w, icon_top_y + icon_h);

        let is_active = (idx as u8) < state.integrity;
        if is_active {
            draw_triangle(top, bottom_left, bottom_right, active_fill);
            draw_triangle_lines(top, bottom_left, bottom_right, 2.0, active_outline);
            // Small inner chevron highlight echoing Screenshot.jpeg's glowing triangle core.
            let inner_top = vec2(x + icon_w * 0.5, icon_top_y + 6.0);
            let inner_bl = vec2(x + 5.5, icon_top_y + icon_h - 3.5);
            let inner_br = vec2(x + icon_w - 5.5, icon_top_y + icon_h - 3.5);
            draw_triangle_lines(inner_top, inner_bl, inner_br, 1.2, active_outline);
        } else {
            draw_triangle(top, bottom_left, bottom_right, HUD_PANEL_BG);
            draw_triangle_lines(top, bottom_left, bottom_right, 1.5, empty_outline);
        }
    }
}
