//! Simplified initial HUD rendering aligned with the Screenshot.jpeg layout:
//! - Top-left: Score & High Score
//! - Top-center: Sector title & progress bar
//! - Top-right: System Integrity indicators
//! - Right: Combo multiplier badge
//! - Bottom-right: Active paddle modules bar

use macroquad::prelude::*;

use crate::game::{GameState, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, format_score};

const HUD_TEXT_PRIMARY: Color = Color::new(0.95, 0.96, 0.98, 1.0);
const HUD_ACCENT_AMBER: Color = Color::new(0.98, 0.68, 0.25, 1.0);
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

    // Top-right: System Integrity
    draw_text(
        format!(
            "SYSTEM INTEGRITY // {}/{}",
            state.integrity, state.max_integrity
        ),
        VIRTUAL_WIDTH - 310.0,
        38.0,
        22.0,
        HUD_TEXT_PRIMARY,
    );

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

    // Bottom-right: Active modules summary
    let module_labels: Vec<&str> = state
        .active_modules
        .modules
        .iter()
        .filter_map(|m| m.kind.module_label())
        .collect();
    let modules_text = if module_labels.is_empty() {
        "MODULES: NONE".to_string()
    } else {
        format!("MODULES: {}", module_labels.join(" | "))
    };
    let mod_dims = measure_text(&modules_text, None, 18, 1.0);
    draw_text(
        &modules_text,
        VIRTUAL_WIDTH - mod_dims.width - 24.0,
        VIRTUAL_HEIGHT - 18.0,
        18.0,
        HUD_MUTED,
    );
}
