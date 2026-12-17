//! Macroquad 2D primitive rendering for the playfield, entities, and HUD.

pub mod hud;

use macroquad::prelude::*;

use crate::game::{GamePhase, GameState, VirtualViewport};
use crate::levels::BrickKind;

const LETTERBOX_COLOR: Color = Color::new(0.02, 0.02, 0.03, 1.0);
const BG_COLOR: Color = Color::new(0.08, 0.09, 0.11, 1.0);
const PLAYFIELD_BG: Color = Color::new(0.13, 0.15, 0.17, 1.0);
const PLAYFIELD_WALL_FILL: Color = Color::new(0.28, 0.31, 0.36, 1.0);
const PLAYFIELD_BORDER: Color = Color::new(0.46, 0.50, 0.56, 1.0);
const MISS_ZONE_BG: Color = Color::new(0.07, 0.06, 0.07, 1.0);
const MISS_ZONE_LINE: Color = Color::new(0.75, 0.32, 0.20, 0.70);
const PADDLE_COLOR: Color = Color::new(0.82, 0.85, 0.90, 1.0);
const PADDLE_CORE_ACCENT: Color = Color::new(0.98, 0.68, 0.25, 1.0);
const BALL_COLOR: Color = Color::new(0.95, 0.95, 0.97, 1.0);
const LASER_COLOR: Color = Color::new(1.0, 0.45, 0.25, 1.0);
const PICKUP_COLOR: Color = Color::new(0.98, 0.72, 0.26, 1.0);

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
        let color = brick_color(brick.kind);
        draw_rectangle(
            brick.bounds.x,
            brick.bounds.y,
            brick.bounds.width,
            brick.bounds.height,
            color,
        );
        draw_rectangle_lines(
            brick.bounds.x,
            brick.bounds.y,
            brick.bounds.width,
            brick.bounds.height,
            1.5,
            BG_COLOR,
        );
    }

    for pickup in &state.falling_powerups {
        let b = pickup.bounds();
        draw_rectangle(b.x, b.y, b.width, b.height, PICKUP_COLOR);
    }

    for laser in &state.lasers {
        draw_rectangle(
            laser.bounds.x,
            laser.bounds.y,
            laser.bounds.width,
            laser.bounds.height,
            LASER_COLOR,
        );
    }

    draw_rectangle(
        state.paddle.bounds.x,
        state.paddle.bounds.y,
        state.paddle.bounds.width,
        state.paddle.bounds.height,
        PADDLE_COLOR,
    );
    let accent_w = (state.paddle.bounds.width * 0.36).clamp(16.0, state.paddle.bounds.width);
    let accent_h = 4.0;
    draw_rectangle(
        state.paddle.bounds.center().x - accent_w * 0.5,
        state.paddle.bounds.center().y - accent_h * 0.5,
        accent_w,
        accent_h,
        PADDLE_CORE_ACCENT,
    );

    for ball in &state.balls {
        draw_circle(ball.position.x, ball.position.y, ball.radius, BALL_COLOR);
    }

    hud::render_hud(state);

    if state.phase == GamePhase::Title {
        let prompt = "BRICKWALL GAME // PRESS SPACE OR CLICK TO START";
        let dims = measure_text(prompt, None, 28, 1.0);
        let center = area.center();
        draw_text(
            prompt,
            center.x - dims.width * 0.5,
            center.y,
            28.0,
            Color::new(0.98, 0.68, 0.25, 1.0),
        );
    } else if state.phase == GamePhase::Serving {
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

    // Restore default screen-space camera and mask letterbox/pillarbox margins.
    set_default_camera();
    for bar in viewport.letterbox_bars() {
        if bar.width > 0.0 && bar.height > 0.0 {
            draw_rectangle(bar.x, bar.y, bar.width, bar.height, LETTERBOX_COLOR);
        }
    }
}

fn brick_color(kind: BrickKind) -> Color {
    match kind {
        BrickKind::Terracotta => Color::new(0.75, 0.36, 0.22, 1.0),
        BrickKind::ReinforcedStone => Color::new(0.64, 0.64, 0.61, 1.0),
        BrickKind::RivetedMetal => Color::new(0.45, 0.49, 0.54, 1.0),
        BrickKind::SteelGrate => Color::new(0.32, 0.36, 0.40, 1.0),
    }
}
