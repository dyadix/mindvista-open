//! Macroquad 2D primitive rendering for the playfield, entities, and HUD.

pub mod hud;

use macroquad::prelude::*;

use crate::game::{GamePhase, GameState, ResumePhase, VirtualViewport, format_score};
use crate::levels::{Brick, BrickSurfaceDetail, Rgba};
use crate::powerups::{FallingPowerUp, PowerUpKind};

const LETTERBOX_COLOR: Color = Color::new(0.02, 0.02, 0.03, 1.0);
const BG_COLOR: Color = Color::new(0.08, 0.09, 0.11, 1.0);
const PLAYFIELD_BG: Color = Color::new(0.13, 0.15, 0.17, 1.0);
const PLAYFIELD_WALL_FILL: Color = Color::new(0.28, 0.31, 0.36, 1.0);
const PLAYFIELD_BORDER: Color = Color::new(0.46, 0.50, 0.56, 1.0);
const MISS_ZONE_BG: Color = Color::new(0.07, 0.06, 0.07, 1.0);
const MISS_ZONE_LINE: Color = Color::new(0.75, 0.32, 0.20, 0.70);
const PADDLE_COLOR: Color = Color::new(0.82, 0.85, 0.90, 1.0);
const PADDLE_CORE_ACCENT: Color = Color::new(0.98, 0.68, 0.25, 1.0);
const PADDLE_OVERSIZED_BEAM: Color = Color::new(0.32, 0.78, 0.94, 1.0);
const PADDLE_LASER_TURRET: Color = Color::new(0.92, 0.34, 0.22, 1.0);
const BALL_COLOR: Color = Color::new(0.95, 0.95, 0.97, 1.0);
const LASER_COLOR: Color = Color::new(1.0, 0.45, 0.25, 1.0);
const LASER_CORE_COLOR: Color = Color::new(1.0, 0.92, 0.72, 1.0);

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
    draw_rectangle(area.x, area.y, area.width, area.height, PLAYFIELD_BG);

    // Open bottom miss zone below the playfield floor line.
    let miss_zone = state.playfield.miss_zone();
    if miss_zone.width > 0.0 && miss_zone.height > 0.0 {
        draw_rectangle(
            miss_zone.x,
            miss_zone.y,
            miss_zone.width,
            miss_zone.height,
            MISS_ZONE_BG,
        );
    }
    draw_line(
        area.left(),
        state.playfield.miss_line_y(),
        area.right(),
        state.playfield.miss_line_y(),
        2.0,
        MISS_ZONE_LINE,
    );

    // Solid bounded walls on left, right, and top sides.
    for (_, wall) in state.playfield.solid_walls() {
        draw_rectangle(wall.x, wall.y, wall.width, wall.height, PLAYFIELD_WALL_FILL);
    }
    // Crisp inner wall edge lines (left, top, right — bottom intentionally open).
    draw_line(area.left(), area.top(), area.left(), area.bottom(), 2.0, PLAYFIELD_BORDER);
    draw_line(area.right(), area.top(), area.right(), area.bottom(), 2.0, PLAYFIELD_BORDER);
    draw_line(area.left(), area.top(), area.right(), area.top(), 2.0, PLAYFIELD_BORDER);

    for brick in state.bricks.iter().filter(|b| b.is_alive()) {
        draw_brick(brick);
    }

    for pickup in &state.falling_powerups {
        draw_falling_powerup(pickup);
    }

    for laser in &state.lasers {
        draw_rectangle(
            laser.bounds.x,
            laser.bounds.y,
            laser.bounds.width,
            laser.bounds.height,
            LASER_COLOR,
        );
        let core_w = (laser.bounds.width * 0.45).max(1.5);
        let core_h = (laser.bounds.height - 4.0).max(2.0);
        draw_rectangle(
            laser.bounds.center().x - core_w * 0.5,
            laser.bounds.y + 2.0,
            core_w,
            core_h,
            LASER_CORE_COLOR,
        );
    }

    draw_paddle(state);

    for ball in &state.balls {
        draw_circle(ball.position.x, ball.position.y, ball.radius, BALL_COLOR);
    }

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

fn to_mq_color(rgba: Rgba) -> Color {
    Color::new(rgba.r, rgba.g, rgba.b, rgba.a)
}

/// Renders the paddle with visual cues for active modules (`OVERSIZED [BEAM]` wing accents and
/// `LASER [EXT]` turret emitters aligned with actual bolt spawn positions).
fn draw_paddle(state: &GameState) {
    let pb = state.paddle.bounds;
    draw_rectangle(pb.x, pb.y, pb.width, pb.height, PADDLE_COLOR);

    if state.active_modules.is_active(PowerUpKind::OversizedBeam) {
        let wing_w = ((pb.width - state.paddle.base_width) * 0.5)
            .max(12.0)
            .min(pb.width * 0.32);
        draw_rectangle(pb.x, pb.y, wing_w, pb.height, PADDLE_OVERSIZED_BEAM);
        draw_rectangle(pb.right() - wing_w, pb.y, wing_w, pb.height, PADDLE_OVERSIZED_BEAM);
    }

    let accent_w = (pb.width * 0.36).clamp(16.0, pb.width);
    let accent_h = 4.0;
    draw_rectangle(
        pb.center().x - accent_w * 0.5,
        pb.center().y - accent_h * 0.5,
        accent_w,
        accent_h,
        PADDLE_CORE_ACCENT,
    );

    for emitter_x in state.laser_emitter_xs() {
        let turret_w = 8.0;
        let turret_h = 7.0;
        draw_rectangle(
            emitter_x - turret_w * 0.5,
            pb.top() - turret_h,
            turret_w,
            turret_h,
            PADDLE_LASER_TURRET,
        );
        draw_rectangle(
            emitter_x - 1.5,
            pb.top() - turret_h - 3.0,
            3.0,
            3.0,
            LASER_CORE_COLOR,
        );
    }
}

/// Renders a single falling power-up pickup using color-coded 2D primitives and a short badge.
fn draw_falling_powerup(pickup: &FallingPowerUp) {
    let b = pickup.bounds();
    if b.width <= 0.0 || b.height <= 0.0 {
        return;
    }

    let visual = pickup.kind.visual();
    let fill = to_mq_color(visual.fill);
    let highlight = to_mq_color(visual.highlight);
    let border = to_mq_color(visual.border);
    let badge_text = to_mq_color(visual.badge_text);

    draw_rectangle(b.x, b.y, b.width, b.height, fill);
    draw_line(
        b.x + 2.0,
        b.y + 2.0,
        b.right() - 2.0,
        b.y + 2.0,
        2.0,
        highlight,
    );
    draw_rectangle_lines(b.x, b.y, b.width, b.height, 1.8, border);

    let font_size = (b.height * 0.64).clamp(12.0, 22.0);
    let dims = measure_text(visual.short_code, None, font_size as u16, 1.0);
    draw_text(
        visual.short_code,
        b.center().x - dims.width * 0.5,
        b.center().y + dims.offset_y * 0.5,
        font_size,
        badge_text,
    );
}

/// Renders a single alive brick using simplified Macroquad 2D primitives with
/// type-specific industrial cues (rivets, steel grate bars) and crack overlays.
fn draw_brick(brick: &Brick) {
    let b = brick.bounds;
    if b.width <= 0.0 || b.height <= 0.0 {
        return;
    }

    let visual = brick.kind.visual();
    let damage_state = brick.damage_state();
    let fill = to_mq_color(brick.fill_color());
    let highlight = to_mq_color(visual.highlight);
    let border = to_mq_color(visual.border);
    let accent = to_mq_color(visual.detail_accent);
    let crack = to_mq_color(visual.crack_color);

    draw_rectangle(b.x, b.y, b.width, b.height, fill);

    // Subtle top and left bevel highlight for readable masonry depth.
    draw_line(b.x + 1.5, b.y + 1.5, b.right() - 1.5, b.y + 1.5, 1.5, highlight);
    draw_line(b.x + 1.5, b.y + 1.5, b.x + 1.5, b.bottom() - 1.5, 1.5, highlight);

    match visual.surface {
        BrickSurfaceDetail::PlainMasonry => {
            draw_line(
                b.x + 2.0,
                b.bottom() - 2.0,
                b.right() - 2.0,
                b.bottom() - 2.0,
                1.5,
                accent,
            );
        }
        BrickSurfaceDetail::StoneBlock => {
            let inset = (b.height * 0.14).clamp(2.0, 4.0);
            if b.width > inset * 2.0 + 2.0 && b.height > inset * 2.0 + 2.0 {
                draw_rectangle_lines(
                    b.x + inset,
                    b.y + inset,
                    b.width - inset * 2.0,
                    b.height - inset * 2.0,
                    1.0,
                    accent,
                );
            }
        }
        BrickSurfaceDetail::RivetedPlate => {
            let inset = (b.height * 0.14).clamp(2.0, 4.0);
            if b.width > inset * 2.0 + 2.0 && b.height > inset * 2.0 + 2.0 {
                draw_rectangle_lines(
                    b.x + inset,
                    b.y + inset,
                    b.width - inset * 2.0,
                    b.height - inset * 2.0,
                    1.0,
                    border,
                );
            }
            draw_corner_rivets(b, accent);
        }
        BrickSurfaceDetail::SteelGrate => {
            let pad_x = (b.width * 0.11).clamp(4.0, 10.0);
            let pad_y = (b.height * 0.18).clamp(3.0, 6.0);
            let inner_w = b.width - pad_x * 2.0;
            let inner_h = b.height - pad_y * 2.0;
            if inner_w > 6.0 && inner_h > 4.0 {
                let inner_x = b.x + pad_x;
                let inner_y = b.y + pad_y;
                draw_rectangle(inner_x, inner_y, inner_w, inner_h, border);

                let bar_count = ((inner_w / 7.5).floor() as usize).clamp(3, 9);
                let step = inner_w / (bar_count + 1) as f32;
                for i in 1..=bar_count {
                    let bar_x = inner_x + step * i as f32;
                    draw_line(bar_x, inner_y + 1.0, bar_x, inner_y + inner_h - 1.0, 2.0, accent);
                }
                draw_rectangle_lines(inner_x, inner_y, inner_w, inner_h, 1.0, highlight);
            }
            draw_corner_rivets(b, accent);
        }
    }

    // Draw fracture overlays for cracked and heavily cracked multi-HP bricks.
    let crack_level = damage_state.crack_level();
    if crack_level >= 1 {
        draw_brick_cracks(b, crack_level, crack);
    }

    draw_rectangle_lines(b.x, b.y, b.width, b.height, 1.5, border);
}

fn draw_corner_rivets(b: crate::physics::Rect, color: Color) {
    let inset_x = (b.width * 0.08).clamp(3.0, 6.0);
    let inset_y = (b.height * 0.22).clamp(3.0, 6.0);
    let radius = (b.height * 0.08).clamp(1.2, 2.2);
    let corners = [
        (b.x + inset_x, b.y + inset_y),
        (b.right() - inset_x, b.y + inset_y),
        (b.x + inset_x, b.bottom() - inset_y),
        (b.right() - inset_x, b.bottom() - inset_y),
    ];
    for (cx, cy) in corners {
        draw_circle(cx, cy, radius, color);
    }
}

fn draw_brick_cracks(b: crate::physics::Rect, crack_level: u8, color: Color) {
    // Primary jagged fracture across the right-center face (matching cracked stone in Screenshot.jpeg).
    let p0 = (b.x + b.width * 0.62, b.y + 1.0);
    let p1 = (b.x + b.width * 0.54, b.y + b.height * 0.42);
    let p2 = (b.x + b.width * 0.64, b.y + b.height * 0.68);
    let p3 = (b.x + b.width * 0.56, b.bottom() - 1.0);
    let branch = (b.x + b.width * 0.78, b.y + b.height * 0.52);

    draw_line(p0.0, p0.1, p1.0, p1.1, 1.8, color);
    draw_line(p1.0, p1.1, p2.0, p2.1, 1.8, color);
    draw_line(p2.0, p2.1, p3.0, p3.1, 1.8, color);
    draw_line(p1.0, p1.1, branch.0, branch.1, 1.4, color);

    // Secondary fracture network when a high-HP brick reaches critical (HeavilyCracked) state.
    if crack_level >= 2 {
        let q0 = (b.x + b.width * 0.24, b.y + 1.0);
        let q1 = (b.x + b.width * 0.34, b.y + b.height * 0.48);
        let q2 = (b.x + b.width * 0.22, b.bottom() - 1.0);
        let cross = (b.x + b.width * 0.54, b.y + b.height * 0.42);

        draw_line(q0.0, q0.1, q1.0, q1.1, 1.8, color);
        draw_line(q1.0, q1.1, q2.0, q2.1, 1.8, color);
        draw_line(q1.0, q1.1, cross.0, cross.1, 1.5, color);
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
