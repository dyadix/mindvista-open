//! Simplified 2D primitive rendering for the industrial playfield scene:
//! - Recessed playfield background grid and bounded industrial walls
//! - Staggered running-bond color-coded bricks with surface motifs and damage cues
//! - Industrial chassis paddle with active module wings (`OVERSIZED [BEAM]`) and turrets (`LASER [EXT]`)
//! - Metallic arcade ball with subtle serving launch aim dots
//! - High-contrast laser bolts with inner hot core and pointed tips
//! - Distinct geometric 2D primitive pickup icons for all standard arcade power-ups
//!
//! Pure geometry/layout helpers are separated from Macroquad draw calls so grid alignment,
//! crack containment, paddle/turret alignment, and pickup icon mapping can be unit-tested headlessly.

use macroquad::prelude::*;

use crate::game::{Ball, GamePhase, GameState, LaserBolt, Paddle};
use crate::levels::{Brick, BrickDamageState, BrickSurfaceDetail, Rgba};
use crate::physics::{
    BallPhysicsConfig, PlayfieldBounds, Rect, Vec2 as SimVec2, compute_serve_velocity,
};
use crate::powerups::{FallingPowerUp, PowerUpKind};

/// Default grid cell width matching half of the running-bond masonry brick pitch (`84.0 / 2.0`).
pub const DEFAULT_GRID_CELL_WIDTH: f32 = 42.0;
/// Default grid cell height producing square industrial background tiles.
pub const DEFAULT_GRID_CELL_HEIGHT: f32 = 42.0;
/// Subtle emphasis interval for major playfield grid lines.
pub const DEFAULT_GRID_MAJOR_INTERVAL: usize = 4;

const PLAYFIELD_BG: Color = Color::new(0.11, 0.13, 0.15, 1.0);
const PLAYFIELD_GRID_MINOR: Color = Color::new(0.17, 0.20, 0.23, 0.72);
const PLAYFIELD_GRID_MAJOR: Color = Color::new(0.22, 0.26, 0.30, 0.85);
const PLAYFIELD_GRID_NODE: Color = Color::new(0.27, 0.31, 0.36, 0.55);

const PLAYFIELD_WALL_OUTER: Color = Color::new(0.16, 0.18, 0.21, 1.0);
const PLAYFIELD_WALL_FILL: Color = Color::new(0.26, 0.29, 0.34, 1.0);
const PLAYFIELD_WALL_HIGHLIGHT: Color = Color::new(0.38, 0.42, 0.48, 1.0);
const PLAYFIELD_BORDER: Color = Color::new(0.50, 0.54, 0.60, 1.0);
const PLAYFIELD_WALL_AMBER_GLOW: Color = Color::new(0.96, 0.58, 0.20, 0.28);
const PLAYFIELD_WALL_AMBER_STRIP: Color = Color::new(0.98, 0.68, 0.25, 0.88);

const MISS_ZONE_BG: Color = Color::new(0.06, 0.06, 0.07, 1.0);
const MISS_ZONE_LINE: Color = Color::new(0.78, 0.32, 0.20, 0.72);
const MISS_ZONE_DASH_DIM: Color = Color::new(0.30, 0.16, 0.14, 0.55);

const BRICK_SHADOW_BEVEL: Color = Color::new(0.06, 0.07, 0.08, 0.58);
const BRICK_CRACK_HIGHLIGHT: Color = Color::new(0.92, 0.90, 0.86, 0.32);
const BRICK_CRITICAL_RIM: Color = Color::new(0.96, 0.52, 0.22, 0.58);
const BRICK_PIP_ACTIVE: Color = Color::new(0.98, 0.76, 0.36, 0.92);
const BRICK_PIP_SPENT: Color = Color::new(0.12, 0.13, 0.15, 0.85);

const PADDLE_BODY: Color = Color::new(0.76, 0.80, 0.85, 1.0);
const PADDLE_HIGHLIGHT: Color = Color::new(0.92, 0.94, 0.97, 0.95);
const PADDLE_SHADOW: Color = Color::new(0.30, 0.34, 0.39, 1.0);
const PADDLE_BORDER: Color = Color::new(0.12, 0.14, 0.17, 1.0);
const PADDLE_CAP: Color = Color::new(0.46, 0.50, 0.56, 1.0);
const PADDLE_COIL_RECESS: Color = Color::new(0.14, 0.16, 0.19, 1.0);
const PADDLE_COIL_RIB: Color = Color::new(0.76, 0.50, 0.26, 0.90);
const PADDLE_CORE_RECESS: Color = Color::new(0.16, 0.13, 0.10, 1.0);
const PADDLE_CORE_AMBER: Color = Color::new(0.98, 0.64, 0.22, 1.0);
const PADDLE_CORE_FILAMENT: Color = Color::new(1.0, 0.92, 0.72, 1.0);
const PADDLE_OVERSIZED_BEAM: Color = Color::new(0.24, 0.72, 0.90, 1.0);
const PADDLE_OVERSIZED_RAIL: Color = Color::new(0.68, 0.94, 1.0, 0.95);
const PADDLE_LASER_HOUSING: Color = Color::new(0.34, 0.38, 0.44, 1.0);
const PADDLE_LASER_TURRET: Color = Color::new(0.90, 0.32, 0.20, 1.0);
const PADDLE_LASER_COOLING: Color = Color::new(0.58, 0.24, 0.18, 0.85);

const BALL_OUTLINE: Color = Color::new(0.10, 0.12, 0.15, 1.0);
const BALL_BASE: Color = Color::new(0.78, 0.82, 0.87, 1.0);
const BALL_SHADE: Color = Color::new(0.54, 0.59, 0.65, 0.85);
const BALL_SPECULAR: Color = Color::new(0.96, 0.98, 1.0, 0.95);
const BALL_GLINT: Color = Color::new(1.0, 1.0, 1.0, 1.0);
const SERVE_AIM_DOT: Color = Color::new(0.98, 0.72, 0.30, 0.82);

const LASER_HALO: Color = Color::new(1.0, 0.42, 0.18, 0.28);
const LASER_BODY: Color = Color::new(1.0, 0.46, 0.22, 1.0);
const LASER_CORE: Color = Color::new(1.0, 0.94, 0.78, 1.0);

const PICKUP_SHADOW: Color = Color::new(0.04, 0.05, 0.06, 0.65);
const PICKUP_WELL_BG: Color = Color::new(0.10, 0.12, 0.15, 0.92);

/// Configuration for the industrial playfield background grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayfieldGridConfig {
    pub cell_width: f32,
    pub cell_height: f32,
    pub major_interval: usize,
}

impl Default for PlayfieldGridConfig {
    fn default() -> Self {
        Self {
            cell_width: DEFAULT_GRID_CELL_WIDTH,
            cell_height: DEFAULT_GRID_CELL_HEIGHT,
            major_interval: DEFAULT_GRID_MAJOR_INTERVAL,
        }
    }
}

/// Single interior grid line coordinate with major/minor styling flag.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridLine {
    pub coord: f32,
    pub is_major: bool,
}

/// Computed set of interior vertical and horizontal grid lines for a playfield area.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayfieldGridLines {
    pub vertical: Vec<GridLine>,
    pub horizontal: Vec<GridLine>,
}

/// Computes symmetric interior grid lines strictly inside `area`.
///
/// Vertical lines radiate symmetrically from `area.center().x` so that with the default
/// `42.0` cell width, every vertical line aligns with the running-bond masonry brick centers
/// and vertical mortar seams. Horizontal lines descend from `area.top()`.
pub fn compute_playfield_grid(area: Rect, config: PlayfieldGridConfig) -> PlayfieldGridLines {
    if !area.x.is_finite()
        || !area.y.is_finite()
        || !area.width.is_finite()
        || !area.height.is_finite()
        || area.width <= 0.0
        || area.height <= 0.0
        || !config.cell_width.is_finite()
        || !config.cell_height.is_finite()
        || config.cell_width <= 0.0
        || config.cell_height <= 0.0
    {
        return PlayfieldGridLines::default();
    }

    const EDGE_EPS: f32 = 0.5;
    let min_x = area.left() + EDGE_EPS;
    let max_x = area.right() - EDGE_EPS;
    let min_y = area.top() + EDGE_EPS;
    let max_y = area.bottom() - EDGE_EPS;

    let mut vertical = Vec::new();
    let center_x = area.center().x;
    let is_major_step =
        |step: usize| config.major_interval > 0 && step.is_multiple_of(config.major_interval);

    if center_x > min_x && center_x < max_x {
        vertical.push(GridLine {
            coord: center_x,
            is_major: is_major_step(0),
        });
    }

    let mut step = 1usize;
    loop {
        let offset = step as f32 * config.cell_width;
        let left_x = center_x - offset;
        let right_x = center_x + offset;
        let mut added = false;

        if left_x > min_x && left_x < max_x {
            vertical.push(GridLine {
                coord: left_x,
                is_major: is_major_step(step),
            });
            added = true;
        }
        if right_x > min_x && right_x < max_x {
            vertical.push(GridLine {
                coord: right_x,
                is_major: is_major_step(step),
            });
            added = true;
        }
        if !added {
            break;
        }
        step += 1;
    }
    vertical.sort_by(|a, b| a.coord.total_cmp(&b.coord));

    let mut horizontal = Vec::new();
    let mut row = 1usize;
    loop {
        let y = area.top() + row as f32 * config.cell_height;
        if y >= max_y {
            break;
        }
        if y > min_y {
            horizontal.push(GridLine {
                coord: y,
                is_major: is_major_step(row),
            });
        }
        row += 1;
    }

    PlayfieldGridLines {
        vertical,
        horizontal,
    }
}

/// Computes deterministic fracture line segments strictly bounded inside `bounds` for a
/// brick's damage crack tier (`0` = none, `1` = cracked, `2+` = heavily cracked).
pub fn brick_crack_segments(bounds: Rect, crack_level: u8) -> Vec<(SimVec2, SimVec2)> {
    if crack_level == 0
        || !bounds.x.is_finite()
        || !bounds.y.is_finite()
        || !bounds.width.is_finite()
        || !bounds.height.is_finite()
        || bounds.width <= 2.0
        || bounds.height <= 2.0
    {
        return Vec::new();
    }

    let pt = |fx: f32, fy: f32| -> SimVec2 {
        SimVec2::new(
            (bounds.x + bounds.width * fx).clamp(bounds.left() + 1.0, bounds.right() - 1.0),
            (bounds.y + bounds.height * fy).clamp(bounds.top() + 1.0, bounds.bottom() - 1.0),
        )
    };

    // Primary jagged fracture across the right-center face (echoing cracked stone in Screenshot.jpeg).
    let p0 = pt(0.62, 0.04);
    let p1 = pt(0.54, 0.42);
    let p2 = pt(0.64, 0.68);
    let p3 = pt(0.56, 0.96);
    let branch = pt(0.79, 0.52);

    let mut segments = Vec::with_capacity(if crack_level >= 2 { 7 } else { 4 });
    segments.push((p0, p1));
    segments.push((p1, p2));
    segments.push((p2, p3));
    segments.push((p1, branch));

    // Secondary fracture web for critical (`HeavilyCracked`) high-HP bricks.
    if crack_level >= 2 {
        let q0 = pt(0.24, 0.04);
        let q1 = pt(0.34, 0.48);
        let q2 = pt(0.22, 0.96);
        segments.push((q0, q1));
        segments.push((q1, q2));
        segments.push((q1, p1));
    }

    segments
}

/// Compact durability pip layout rendered at the bottom margin of damaged multi-HP bricks.
#[derive(Debug, Clone, PartialEq)]
pub struct BrickDamagePips {
    pub total: u8,
    pub remaining: u8,
    pub rects: Vec<Rect>,
}

/// Computes clean bottom-centered HP pip rectangles for damaged, alive multi-HP bricks.
///
/// Returns `None` for intact, indestructible, 1-HP, or destroyed bricks so intact masonry stays clean.
pub fn brick_damage_pips(brick: &Brick) -> Option<BrickDamagePips> {
    if !brick.is_destructible()
        || !brick.is_alive()
        || brick.max_hp < 2
        || brick.hp >= brick.max_hp
    {
        return None;
    }

    let b = brick.bounds;
    if b.width < 12.0 || b.height < 10.0 {
        return None;
    }

    let count = brick.max_hp as usize;
    let gap = 3.0;
    let max_span = (b.width - 10.0).max(4.0);
    let pip_w = ((max_span - gap * (count.saturating_sub(1) as f32)) / count as f32).clamp(2.5, 8.0);
    let pip_h = 2.5;
    let total_w = pip_w * count as f32 + gap * (count.saturating_sub(1) as f32);
    let start_x = b.center().x - total_w * 0.5;
    let y = b.bottom() - pip_h - 3.0;

    let mut rects = Vec::with_capacity(count);
    for idx in 0..count {
        rects.push(Rect::new(start_x + idx as f32 * (pip_w + gap), y, pip_w, pip_h));
    }

    Some(BrickDamagePips {
        total: brick.max_hp,
        remaining: brick.hp,
        rects,
    })
}

/// Pure geometric primitive icon assigned to each standard arcade [`PowerUpKind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PickupIconKind {
    /// Horizontal paddle bar flanked by outward expansion chevrons (`OVERSIZED [BEAM]`).
    ExpandPaddle,
    /// Twin upward blaster beams rising from a compact turret base (`LASER [EXT]`).
    TwinLasers,
    /// Triad of three metallic arcade spheres (`MultiBall`).
    TriadBalls,
    /// Coin ring enclosing a centered 4-point star emblem (`BonusScore`).
    StarCoin,
    /// Triangular integrity emblem containing a centered repair cross (`IntegrityRepair`).
    IntegrityCross,
}

impl PickupIconKind {
    /// Canonical 1-to-1 icon mapping for every standard arcade [`PowerUpKind`].
    pub const fn for_powerup(kind: PowerUpKind) -> Self {
        match kind {
            PowerUpKind::OversizedBeam => Self::ExpandPaddle,
            PowerUpKind::LaserExt => Self::TwinLasers,
            PowerUpKind::MultiBall => Self::TriadBalls,
            PowerUpKind::BonusScore => Self::StarCoin,
            PowerUpKind::IntegrityRepair => Self::IntegrityCross,
        }
    }
}

/// Computes the dark recessed inner icon well rectangle strictly inside a pickup's bounds.
pub fn pickup_icon_well(bounds: Rect) -> Rect {
    let inset = (bounds.width.min(bounds.height) * 0.14).clamp(1.5, 4.0);
    let w = (bounds.width - inset * 2.0).max(0.0);
    let h = (bounds.height - inset * 2.0).max(0.0);
    Rect::new(bounds.x + inset, bounds.y + inset, w, h)
}

/// Computed sub-geometry for a single `LASER [EXT]` turret mounted on top of the paddle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaddleTurretVisual {
    pub emitter_x: f32,
    pub mount: Rect,
    pub barrel: Rect,
    pub tip: Rect,
}

/// Pure visual layout breakdown for the industrial paddle and its active module attachments.
#[derive(Debug, Clone, PartialEq)]
pub struct PaddleVisualLayout {
    pub body: Rect,
    pub left_cap: Rect,
    pub right_cap: Rect,
    pub oversized_wings: Option<(Rect, Rect)>,
    pub left_coil_bay: Option<Rect>,
    pub right_coil_bay: Option<Rect>,
    pub center_core: Rect,
    pub turrets: Vec<PaddleTurretVisual>,
    pub laser_ready: bool,
}

/// Computes the exact 2D primitive layout of the paddle, keeping all internal details strictly
/// inside `state.paddle.bounds` and aligning laser turrets with `state.laser_emitter_xs()`.
pub fn compute_paddle_visual_layout(state: &GameState) -> PaddleVisualLayout {
    let pb = state.paddle.bounds;
    let cap_w = (pb.height * 0.46).clamp(6.0, pb.width * 0.16);
    let left_cap = Rect::new(pb.x, pb.y, cap_w, pb.height);
    let right_cap = Rect::new(pb.right() - cap_w, pb.y, cap_w, pb.height);

    let oversized_wings = if state.active_modules.is_active(PowerUpKind::OversizedBeam) {
        let wing_w = ((pb.width - state.paddle.base_width) * 0.5)
            .max(12.0)
            .min((pb.width - cap_w * 2.0) * 0.34)
            .max(0.0);
        if wing_w > 1.0 {
            Some((
                Rect::new(pb.x + cap_w, pb.y + 1.5, wing_w, (pb.height - 3.0).max(1.0)),
                Rect::new(
                    pb.right() - cap_w - wing_w,
                    pb.y + 1.5,
                    wing_w,
                    (pb.height - 3.0).max(1.0),
                ),
            ))
        } else {
            None
        }
    } else {
        None
    };

    let core_w = (pb.width * 0.34).clamp(18.0, (pb.width - cap_w * 2.0).max(6.0));
    let core_h = (pb.height * 0.34).clamp(4.0, (pb.height - 6.0).max(2.0));
    let center_core = Rect::new(
        pb.center().x - core_w * 0.5,
        pb.center().y - core_h * 0.5,
        core_w,
        core_h,
    );

    let inner_left = oversized_wings.map_or(left_cap.right(), |(lw, _)| lw.right()) + 4.0;
    let inner_right = oversized_wings.map_or(right_cap.left(), |(_, rw)| rw.left()) - 4.0;
    let coil_h = (pb.height * 0.46).clamp(4.0, (pb.height - 6.0).max(2.0));
    let coil_y = pb.center().y - coil_h * 0.5;
    let left_coil_w = center_core.left() - 5.0 - inner_left;
    let right_coil_w = inner_right - (center_core.right() + 5.0);

    let left_coil_bay = (left_coil_w >= 10.0).then_some(Rect::new(
        inner_left,
        coil_y,
        left_coil_w,
        coil_h,
    ));
    let right_coil_bay = (right_coil_w >= 10.0).then_some(Rect::new(
        center_core.right() + 5.0,
        coil_y,
        right_coil_w,
        coil_h,
    ));

    let turrets = state
        .laser_emitter_xs()
        .into_iter()
        .map(|emitter_x| {
            let mount_w = 12.0;
            let mount_h = 4.0;
            let barrel_w = 6.0;
            let barrel_h = 7.0;
            let tip_w = 3.0;
            let tip_h = 3.0;
            PaddleTurretVisual {
                emitter_x,
                mount: Rect::new(
                    emitter_x - mount_w * 0.5,
                    pb.top() - mount_h,
                    mount_w,
                    mount_h,
                ),
                barrel: Rect::new(
                    emitter_x - barrel_w * 0.5,
                    pb.top() - mount_h - barrel_h + 1.0,
                    barrel_w,
                    barrel_h,
                ),
                tip: Rect::new(
                    emitter_x - tip_w * 0.5,
                    pb.top() - mount_h - barrel_h - tip_h + 1.0,
                    tip_w,
                    tip_h,
                ),
            }
        })
        .collect();

    PaddleVisualLayout {
        body: pb,
        left_cap,
        right_cap,
        oversized_wings,
        left_coil_bay,
        right_coil_bay,
        center_core,
        turrets,
        laser_ready: state.laser_cooldown <= 0.0,
    }
}

/// Computes segmented aim guide dot positions above an attached ball during `GamePhase::Serving`.
pub fn compute_serve_aim_dots(
    ball: &Ball,
    paddle: &Paddle,
    config: &BallPhysicsConfig,
    count: usize,
) -> Vec<SimVec2> {
    if !ball.attached_to_paddle || count == 0 {
        return Vec::new();
    }
    let dir = compute_serve_velocity(paddle.velocity_x, paddle.speed, config).normalized();
    if !dir.is_finite() || dir.length_squared() <= f32::EPSILON {
        return Vec::new();
    }

    let start_dist = ball.radius + 10.0;
    let spacing = 11.0;
    (0..count)
        .map(|idx| ball.position + dir * (start_dist + idx as f32 * spacing))
        .collect()
}

/// Pure 2D primitive layout for a single upward-moving laser bolt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaserVisualLayout {
    pub halo: Rect,
    pub body: Rect,
    pub core: Rect,
    pub nose_tip: [SimVec2; 3],
}

/// Computes halo, body, hot inner core, and pointed leading-edge nose geometry for `bolt`.
pub fn compute_laser_visual_layout(bolt: &LaserBolt) -> LaserVisualLayout {
    let b = bolt.bounds;
    let halo = Rect::new(b.x - 2.0, b.y - 2.0, b.width + 4.0, b.height + 4.0);
    let core_w = (b.width * 0.44).clamp(1.4, b.width.max(1.4));
    let core_h = (b.height - 4.0).max(2.0);
    let core = Rect::new(b.center().x - core_w * 0.5, b.y + 2.0, core_w, core_h);
    let tip_h = (b.width * 0.95).clamp(3.0, 6.0);
    let nose_tip = [
        SimVec2::new(b.center().x, b.top() - tip_h),
        SimVec2::new(b.left(), b.top() + 0.5),
        SimVec2::new(b.right(), b.top() + 0.5),
    ];

    LaserVisualLayout {
        halo,
        body: b,
        core,
        nose_tip,
    }
}

use crate::render::{RenderAssets, effects, environment};

/// Renders the entire playfield scene using Macroquad 2D primitives (legacy fallback path).
pub fn render_playfield_scene(state: &GameState) {
    render_playfield_scene_with_assets(state, None);
}

/// Renders the entire playfield scene (recessed industrial backplate, metallic riveted frame
/// with glowing amber light strips, textured staggered bricks, falling pickup tokens with
/// glowing wakes, plasma laser bolts, industrial chassis paddle, metallic ball sphere, and
/// shader-bloomed impact effects).
pub fn render_playfield_scene_with_assets(state: &GameState, assets: Option<&RenderAssets>) {
    let shaders = assets.map(|a| &a.shaders);

    if let Some(a) = assets {
        render_textured_playfield_backdrop(&state.playfield, &a.textures);
        environment::render_metallic_playfield_frame(&state.playfield, &a.textures, &a.shaders);
    } else {
        render_playfield_backdrop_and_grid(&state.playfield);
        render_playfield_walls(&state.playfield);
    }

    for brick in state.bricks.iter().filter(|b| b.is_alive()) {
        if let Some(a) = assets {
            draw_textured_brick(brick, a);
        } else {
            draw_brick(brick);
        }
    }

    effects::render_pickup_trails_with_shaders(&state.falling_powerups, shaders);
    for pickup in &state.falling_powerups {
        if let Some(a) = assets {
            draw_textured_falling_powerup(pickup, a);
        } else {
            draw_falling_powerup(pickup);
        }
    }

    for laser in &state.lasers {
        if let Some(a) = assets {
            draw_shader_laser(laser, a);
        } else {
            draw_laser(laser);
        }
    }

    if let Some(a) = assets {
        draw_textured_paddle(state, a);
    } else {
        draw_paddle(state);
    }

    // Ball glow trails sit cleanly between the paddle top and the metallic ball sphere.
    effects::render_ball_trails_with_shaders(&state.effects, shaders);

    let show_serve_guide = state.phase == GamePhase::Serving;
    for ball in &state.balls {
        if show_serve_guide && ball.attached_to_paddle {
            draw_serve_aim_guide(ball, &state.paddle, &state.ball_physics);
        }
        if let Some(a) = assets {
            draw_textured_ball(ball, a);
        } else {
            draw_ball(ball);
        }
    }

    // Foreground impact feedback layers: radial flashes, brick debris chunks, glowing sparks, and popups.
    effects::render_impact_flashes_with_shaders(&state.effects, shaders);
    effects::render_debris(&state.effects);
    effects::render_sparks_with_shaders(&state.effects, shaders);
    effects::render_floating_popups(&state.effects);
}

fn render_textured_playfield_backdrop(
    playfield: &PlayfieldBounds,
    textures: &crate::render::textures::IndustrialTextures,
) {
    let area = playfield.area;
    let tile_size = DEFAULT_GRID_CELL_WIDTH * 4.0; // 168.0 matches 4x4 grid cells of 42.0

    // Align tiled backplate cleanly to area.center().x so vertical grooves match masonry pitch
    let origin_x = area.center().x - ((area.center().x - area.left()) / tile_size).ceil() * tile_size;
    let mut y = area.top();
    while y < area.bottom() {
        let h = tile_size.min(area.bottom() - y);
        let src_h = textures.playfield_tile.height() * (h / tile_size);
        let mut x = origin_x;
        while x < area.right() {
            let clip_left = (area.left() - x).max(0.0);
            let clip_right = ((x + tile_size) - area.right()).max(0.0);
            let draw_w = tile_size - clip_left - clip_right;
            if draw_w > 0.0 {
                let src_x = textures.playfield_tile.width() * (clip_left / tile_size);
                let src_w = textures.playfield_tile.width() * (draw_w / tile_size);
                draw_texture_ex(
                    &textures.playfield_tile,
                    x + clip_left,
                    y,
                    WHITE,
                    DrawTextureParams {
                        dest_size: Some(vec2(draw_w, h)),
                        source: Some(macroquad::math::Rect::new(src_x, 0.0, src_w, src_h)),
                        ..Default::default()
                    },
                );
            }
            x += tile_size;
        }
        y += tile_size;
    }

    // Open bottom miss zone below the playfield floor line.
    let miss_zone = playfield.miss_zone();
    if miss_zone.width > 0.0 && miss_zone.height > 0.0 {
        draw_rectangle(
            miss_zone.x,
            miss_zone.y,
            miss_zone.width,
            miss_zone.height,
            MISS_ZONE_BG,
        );
    }

    // Segmented caution threshold along the open bottom miss line.
    let miss_y = playfield.miss_line_y();
    draw_line(area.left(), miss_y, area.right(), miss_y, 1.5, MISS_ZONE_DASH_DIM);
    let dash_len = 16.0;
    let dash_gap = 12.0;
    let mut x = area.left() + 6.0;
    while x < area.right() - 4.0 {
        let end_x = (x + dash_len).min(area.right() - 4.0);
        draw_line(x, miss_y, end_x, miss_y, 2.0, MISS_ZONE_LINE);
        x += dash_len + dash_gap;
    }
}

fn draw_textured_brick(brick: &Brick, assets: &RenderAssets) {
    let b = brick.bounds;
    if b.width <= 0.0 || b.height <= 0.0 {
        return;
    }

    // Grounded mortar drop shadow behind each masonry block
    draw_rectangle(
        b.x + 2.0,
        b.y + 2.5,
        b.width,
        b.height,
        Color::new(0.02, 0.02, 0.03, 0.48),
    );

    let tex = assets.textures.brick_texture(brick);
    draw_texture_ex(
        tex,
        b.x,
        b.y,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(b.width, b.height)),
            ..Default::default()
        },
    );

    // Subtle glowing stress rim when a high-HP brick is critically damaged (`HeavilyCracked`)
    if brick.damage_state() == BrickDamageState::HeavilyCracked {
        assets.shaders.draw_radial_glow(
            b.center().x,
            b.center().y,
            b.width.max(b.height) * 0.62,
            Color::new(1.0, 0.46, 0.14, 0.28),
            2.6,
            0.35,
            5.0,
            0.12,
        );
    }

    // Compact bottom durability pips on damaged multi-HP bricks for immediate hit-count readability
    if let Some(pips) = brick_damage_pips(brick) {
        for (idx, rect) in pips.rects.iter().enumerate() {
            let color = if (idx as u8) < pips.remaining {
                BRICK_PIP_ACTIVE
            } else {
                BRICK_PIP_SPENT
            };
            draw_rectangle(rect.x, rect.y, rect.width, rect.height, color);
        }
    }
}

fn draw_textured_paddle(state: &GameState, assets: &RenderAssets) {
    let layout = compute_paddle_visual_layout(state);
    let pb = layout.body;
    if pb.width <= 0.0 || pb.height <= 0.0 {
        return;
    }

    // Subtle grounded shadow underneath the hovering industrial bumper
    draw_rectangle(
        pb.x + 2.0,
        pb.y + 4.0,
        pb.width,
        pb.height,
        Color::new(0.02, 0.02, 0.03, 0.48),
    );

    // Cyan plasma wing extensions when `OVERSIZED [BEAM]` is active
    if let Some((left_wing, right_wing)) = layout.oversized_wings {
        for wing in [left_wing, right_wing] {
            assets.shaders.draw_strip_glow(
                wing.x - 4.0,
                wing.y - 6.0,
                wing.width + 8.0,
                wing.height + 12.0,
                Color::new(0.24, 0.84, 1.0, 0.65),
                false,
                3.6,
                4.2,
                0.10,
            );
            draw_texture_ex(
                &assets.textures.paddle_oversized_wing,
                wing.x,
                wing.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(wing.width, wing.height)),
                    ..Default::default()
                },
            );
        }
    }

    // Main detailed industrial paddle chassis sprite (hazard shoulders, copper coils, amber core)
    draw_texture_ex(
        &assets.textures.paddle_chassis,
        pb.x,
        pb.y,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(pb.width, pb.height)),
            ..Default::default()
        },
    );

    // Additive amber plasma core glow bar + warm side emitter bulb blooms
    let core = layout.center_core;
    assets.shaders.draw_strip_glow(
        core.x - 10.0,
        core.y - 10.0,
        core.width + 20.0,
        core.height + 20.0,
        Color::new(1.0, 0.64, 0.18, 0.82),
        false,
        4.2,
        3.2,
        0.10,
    );
    let bulb_col = if layout.oversized_wings.is_some() {
        Color::new(0.32, 0.88, 1.0, 0.68)
    } else {
        Color::new(1.0, 0.60, 0.16, 0.72)
    };
    assets.shaders.draw_radial_glow(
        pb.left() + 4.0,
        pb.center().y,
        18.0,
        bulb_col,
        3.0,
        0.55,
        3.5,
        0.08,
    );
    assets.shaders.draw_radial_glow(
        pb.right() - 4.0,
        pb.center().y,
        18.0,
        bulb_col,
        3.0,
        0.55,
        3.5,
        0.08,
    );

    // `LASER [EXT]` twin mechanical blaster turrets aligned strictly with emitter X positions
    for turret in &layout.turrets {
        let tw = turret.mount.width + 2.0;
        let th = turret.mount.height + turret.barrel.height + turret.tip.height;
        let tx = turret.emitter_x - tw * 0.5;
        let ty = pb.top() - th + 2.0;
        draw_texture_ex(
            &assets.textures.paddle_turret,
            tx,
            ty,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(tw, th)),
                ..Default::default()
            },
        );
        if layout.laser_ready {
            assets.shaders.draw_radial_glow(
                turret.emitter_x,
                turret.tip.center().y,
                11.0,
                Color::new(1.0, 0.56, 0.18, 0.72),
                3.2,
                0.75,
                6.0,
                0.12,
            );
        }
    }
}

fn draw_textured_ball(ball: &Ball, assets: &RenderAssets) {
    let r = ball.radius;
    if r <= 0.0 {
        return;
    }
    let cx = ball.position.x;
    let cy = ball.position.y;

    // Warm subtle incandescent bloom around the moving metallic ball
    let glow_alpha = if ball.attached_to_paddle { 0.30 } else { 0.48 };
    assets.shaders.draw_radial_glow(
        cx,
        cy,
        r * 2.15,
        Color::new(1.0, 0.64, 0.22, glow_alpha),
        3.2,
        0.35,
        4.5,
        0.08,
    );

    let diameter = r * 2.18;
    draw_texture_ex(
        &assets.textures.ball_sphere,
        cx - diameter * 0.5,
        cy - diameter * 0.5,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(diameter, diameter)),
            ..Default::default()
        },
    );
}

fn draw_shader_laser(bolt: &LaserBolt, assets: &RenderAssets) {
    if bolt.bounds.width <= 0.0 || bolt.bounds.height <= 0.0 {
        return;
    }
    let layout = compute_laser_visual_layout(bolt);
    // Additive plasma glow halo around the laser bolt
    assets.shaders.draw_strip_glow(
        layout.body.x - 8.0,
        layout.body.y - 8.0,
        layout.body.width + 16.0,
        layout.body.height + 16.0,
        Color::new(1.0, 0.44, 0.16, 0.92),
        true,
        4.4,
        12.0,
        0.08,
    );
    draw_rectangle(
        layout.body.x,
        layout.body.y,
        layout.body.width,
        layout.body.height,
        LASER_BODY,
    );
    draw_triangle(
        vec2(layout.nose_tip[0].x, layout.nose_tip[0].y),
        vec2(layout.nose_tip[1].x, layout.nose_tip[1].y),
        vec2(layout.nose_tip[2].x, layout.nose_tip[2].y),
        LASER_CORE,
    );
    draw_rectangle(
        layout.core.x,
        layout.core.y,
        layout.core.width,
        layout.core.height,
        LASER_CORE,
    );
}

fn draw_textured_falling_powerup(pickup: &FallingPowerUp, assets: &RenderAssets) {
    let b = pickup.bounds();
    if b.width <= 0.0 || b.height <= 0.0 {
        return;
    }

    let accent = to_mq_color(pickup.kind.visual().highlight);
    let cx = b.center().x;
    let cy = b.center().y;

    // Additive radial glow halo around the falling industrial medallion
    assets.shaders.draw_radial_glow(
        cx,
        cy,
        b.width.max(b.height) * 0.92,
        Color::new(accent.r, accent.g, accent.b, 0.56),
        2.8,
        0.45,
        4.8,
        0.10,
    );

    // Subtle dark drop shadow
    draw_circle(
        cx + 1.5,
        cy + 2.5,
        b.width.min(b.height) * 0.46,
        Color::new(0.02, 0.02, 0.03, 0.50),
    );

    let tex = assets.textures.pickup_texture(pickup.kind);
    let draw_w = b.width * 1.12;
    let draw_h = b.height * 1.12;
    draw_texture_ex(
        tex,
        cx - draw_w * 0.5,
        cy - draw_h * 0.5,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(draw_w, draw_h)),
            ..Default::default()
        },
    );
}

fn to_mq_color(rgba: Rgba) -> Color {
    Color::new(rgba.r, rgba.g, rgba.b, rgba.a)
}

fn render_playfield_backdrop_and_grid(playfield: &PlayfieldBounds) {
    let area = playfield.area;
    draw_rectangle(area.x, area.y, area.width, area.height, PLAYFIELD_BG);

    // Subtle industrial grid lines matching Screenshot.jpeg's tiled backplate.
    let grid = compute_playfield_grid(area, PlayfieldGridConfig::default());
    for line in &grid.vertical {
        let color = if line.is_major {
            PLAYFIELD_GRID_MAJOR
        } else {
            PLAYFIELD_GRID_MINOR
        };
        draw_line(line.coord, area.top(), line.coord, area.bottom(), 1.0, color);
    }
    for line in &grid.horizontal {
        let color = if line.is_major {
            PLAYFIELD_GRID_MAJOR
        } else {
            PLAYFIELD_GRID_MINOR
        };
        draw_line(area.left(), line.coord, area.right(), line.coord, 1.0, color);
    }

    // Subtle intersection ticks at major grid crossings for crisp depth without visual noise.
    for vx in grid.vertical.iter().filter(|l| l.is_major) {
        for hy in grid.horizontal.iter().filter(|l| l.is_major) {
            draw_rectangle(vx.coord - 1.5, hy.coord - 1.5, 3.0, 3.0, PLAYFIELD_GRID_NODE);
        }
    }

    // Open bottom miss zone below the playfield floor line.
    let miss_zone = playfield.miss_zone();
    if miss_zone.width > 0.0 && miss_zone.height > 0.0 {
        draw_rectangle(
            miss_zone.x,
            miss_zone.y,
            miss_zone.width,
            miss_zone.height,
            MISS_ZONE_BG,
        );
    }

    // Segmented caution threshold along the open bottom miss line.
    let miss_y = playfield.miss_line_y();
    draw_line(area.left(), miss_y, area.right(), miss_y, 1.5, MISS_ZONE_DASH_DIM);
    let dash_len = 16.0;
    let dash_gap = 12.0;
    let mut x = area.left() + 6.0;
    while x < area.right() - 4.0 {
        let end_x = (x + dash_len).min(area.right() - 4.0);
        draw_line(x, miss_y, end_x, miss_y, 2.0, MISS_ZONE_LINE);
        x += dash_len + dash_gap;
    }
}

fn render_playfield_walls(playfield: &PlayfieldBounds) {
    let area = playfield.area;

    // Solid bounded walls on left, right, and top sides with layered metallic bevels.
    for (_, wall) in playfield.solid_walls() {
        draw_rectangle(wall.x, wall.y, wall.width, wall.height, PLAYFIELD_WALL_FILL);
        draw_rectangle_lines(wall.x, wall.y, wall.width, wall.height, 1.5, PLAYFIELD_WALL_OUTER);
    }

    // Inner metallic lip highlight along top and side frames.
    let top_wall = playfield.top_wall();
    if top_wall.height >= 4.0 {
        draw_line(
            top_wall.left() + 2.0,
            top_wall.top() + 2.0,
            top_wall.right() - 2.0,
            top_wall.top() + 2.0,
            1.5,
            PLAYFIELD_WALL_HIGHLIGHT,
        );
    }

    // Subtle amber vertical side-marker strips on the lower walls (echoing Screenshot.jpeg).
    let strip_h = (area.height * 0.24).clamp(60.0, 150.0);
    let strip_y = area.bottom() - strip_h - 48.0;
    if strip_y > area.top() + 24.0 {
        let strip_w = 3.0;
        let left_x = area.left() - playfield.wall_thickness * 0.5 - strip_w * 0.5;
        let right_x = area.right() + playfield.wall_thickness * 0.5 - strip_w * 0.5;
        for sx in [left_x, right_x] {
            draw_rectangle(sx - 2.0, strip_y - 3.0, strip_w + 4.0, strip_h + 6.0, PLAYFIELD_WALL_AMBER_GLOW);
            draw_rectangle(sx, strip_y, strip_w, strip_h, PLAYFIELD_WALL_AMBER_STRIP);
        }
    }

    // Crisp inner wall edge lines (left, top, right — bottom intentionally open).
    draw_line(area.left(), area.top(), area.left(), area.bottom(), 2.0, PLAYFIELD_BORDER);
    draw_line(area.right(), area.top(), area.right(), area.bottom(), 2.0, PLAYFIELD_BORDER);
    draw_line(area.left(), area.top(), area.right(), area.top(), 2.0, PLAYFIELD_BORDER);
}

/// Renders a single alive brick using color-coded Macroquad 2D primitives, industrial surface
/// motifs (masonry, stone frame, riveted steel plate, steel grate bars), and simple damage cues.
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

    // Top/left bright bevel and bottom/right shadow bevel for crisp staggered masonry depth.
    draw_line(b.x + 1.5, b.y + 1.5, b.right() - 1.5, b.y + 1.5, 1.5, highlight);
    draw_line(b.x + 1.5, b.y + 1.5, b.x + 1.5, b.bottom() - 1.5, 1.5, highlight);
    draw_line(b.x + 1.5, b.bottom() - 1.5, b.right() - 1.5, b.bottom() - 1.5, 1.5, BRICK_SHADOW_BEVEL);
    draw_line(b.right() - 1.5, b.y + 1.5, b.right() - 1.5, b.bottom() - 1.5, 1.5, BRICK_SHADOW_BEVEL);

    match visual.surface {
        BrickSurfaceDetail::PlainMasonry => {
            draw_line(
                b.x + 3.0,
                b.bottom() - 3.0,
                b.right() - 3.0,
                b.bottom() - 3.0,
                1.2,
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
            draw_corner_rivets(b, border, accent);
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
                    draw_line(
                        bar_x - 0.8,
                        inner_y + 1.5,
                        bar_x - 0.8,
                        inner_y + inner_h - 1.5,
                        0.8,
                        highlight,
                    );
                }
                draw_rectangle_lines(inner_x, inner_y, inner_w, inner_h, 1.0, highlight);
            }
            draw_corner_rivets(b, border, accent);
        }
    }

    // Subtle warm critical rim when a high-HP brick is down to its final hit (`HeavilyCracked`).
    if damage_state == BrickDamageState::HeavilyCracked && b.width > 6.0 && b.height > 6.0 {
        draw_rectangle_lines(
            b.x + 2.5,
            b.y + 2.5,
            b.width - 5.0,
            b.height - 5.0,
            1.2,
            BRICK_CRITICAL_RIM,
        );
    }

    // Embossed fracture overlays for cracked and heavily cracked multi-HP bricks.
    let crack_level = damage_state.crack_level();
    if crack_level >= 1 {
        let segments = brick_crack_segments(b, crack_level);
        for (idx, (a, c)) in segments.iter().enumerate() {
            let thickness = if idx == 3 { 1.4 } else { 1.8 };
            draw_line(
                (a.x + 1.0).min(b.right() - 1.0),
                (a.y + 0.8).min(b.bottom() - 1.0),
                (c.x + 1.0).min(b.right() - 1.0),
                (c.y + 0.8).min(b.bottom() - 1.0),
                thickness,
                BRICK_CRACK_HIGHLIGHT,
            );
            draw_line(a.x, a.y, c.x, c.y, thickness, crack);
        }
    }

    // Compact bottom durability pips on damaged multi-HP bricks for immediate hit-count readability.
    if let Some(pips) = brick_damage_pips(brick) {
        for (idx, rect) in pips.rects.iter().enumerate() {
            let color = if (idx as u8) < pips.remaining {
                BRICK_PIP_ACTIVE
            } else {
                BRICK_PIP_SPENT
            };
            draw_rectangle(rect.x, rect.y, rect.width, rect.height, color);
        }
    }

    draw_rectangle_lines(b.x, b.y, b.width, b.height, 1.5, border);
}

fn draw_corner_rivets(b: Rect, socket_color: Color, head_color: Color) {
    let inset_x = (b.width * 0.08).clamp(3.0, 6.0);
    let inset_y = (b.height * 0.22).clamp(3.0, 6.0);
    let radius = (b.height * 0.075).clamp(1.2, 2.2);
    let corners = [
        (b.x + inset_x, b.y + inset_y),
        (b.right() - inset_x, b.y + inset_y),
        (b.x + inset_x, b.bottom() - inset_y),
        (b.right() - inset_x, b.bottom() - inset_y),
    ];
    for (cx, cy) in corners {
        draw_circle(cx, cy, radius + 0.6, socket_color);
        draw_circle(cx, cy, radius, head_color);
    }
}

/// Renders the industrial chassis paddle with end-caps, coil bays, glowing amber core bar,
/// `OVERSIZED [BEAM]` cyan wing extensions, and `LASER [EXT]` mounted turrets.
fn draw_paddle(state: &GameState) {
    let layout = compute_paddle_visual_layout(state);
    let pb = layout.body;
    if pb.width <= 0.0 || pb.height <= 0.0 {
        return;
    }

    // Main metallic chassis with top bevel highlight and bottom shadow.
    draw_rectangle(pb.x, pb.y, pb.width, pb.height, PADDLE_BODY);
    draw_line(pb.x + 1.5, pb.y + 1.5, pb.right() - 1.5, pb.y + 1.5, 2.0, PADDLE_HIGHLIGHT);
    draw_line(
        pb.x + 1.5,
        pb.bottom() - 2.0,
        pb.right() - 1.5,
        pb.bottom() - 2.0,
        2.0,
        PADDLE_SHADOW,
    );

    // Armored end-cap housings with status LED accents.
    let cap_led = if layout.oversized_wings.is_some() {
        PADDLE_OVERSIZED_RAIL
    } else {
        PADDLE_CORE_AMBER
    };
    for cap in [layout.left_cap, layout.right_cap] {
        draw_rectangle(cap.x, cap.y, cap.width, cap.height, PADDLE_CAP);
        draw_rectangle_lines(cap.x, cap.y, cap.width, cap.height, 1.2, PADDLE_BORDER);
        let led_h = (cap.height * 0.42).clamp(4.0, 10.0);
        let led_w = 2.5;
        draw_rectangle(
            cap.center().x - led_w * 0.5,
            cap.center().y - led_h * 0.5,
            led_w,
            led_h,
            cap_led,
        );
    }

    // Cyan beam extensions when `OVERSIZED [BEAM]` is active.
    if let Some((left_wing, right_wing)) = layout.oversized_wings {
        for wing in [left_wing, right_wing] {
            draw_rectangle(wing.x, wing.y, wing.width, wing.height, PADDLE_OVERSIZED_BEAM);
            draw_line(
                wing.x + 1.0,
                wing.y + 2.0,
                wing.right() - 1.0,
                wing.y + 2.0,
                1.6,
                PADDLE_OVERSIZED_RAIL,
            );
            draw_line(
                wing.x + 1.0,
                wing.bottom() - 2.0,
                wing.right() - 1.0,
                wing.bottom() - 2.0,
                1.4,
                PADDLE_OVERSIZED_RAIL,
            );
            draw_rectangle_lines(wing.x, wing.y, wing.width, wing.height, 1.0, PADDLE_BORDER);
        }
    }

    // Recessed dark industrial coil bays with vertical metallic ribs flanking the core.
    for bay in [layout.left_coil_bay, layout.right_coil_bay].into_iter().flatten() {
        draw_rectangle(bay.x, bay.y, bay.width, bay.height, PADDLE_COIL_RECESS);
        let rib_count = ((bay.width / 8.0).floor() as usize).clamp(2, 6);
        let step = bay.width / (rib_count + 1) as f32;
        for idx in 1..=rib_count {
            let rx = bay.x + step * idx as f32;
            draw_line(rx, bay.y + 1.5, rx, bay.bottom() - 1.5, 1.6, PADDLE_COIL_RIB);
        }
        draw_rectangle_lines(bay.x, bay.y, bay.width, bay.height, 1.0, PADDLE_SHADOW);
    }

    // Central amber energy bar with bright filament core.
    let core = layout.center_core;
    draw_rectangle(core.x - 1.5, core.y - 1.5, core.width + 3.0, core.height + 3.0, PADDLE_CORE_RECESS);
    draw_rectangle(core.x, core.y, core.width, core.height, PADDLE_CORE_AMBER);
    let filament_h = (core.height * 0.36).clamp(1.2, 2.5);
    draw_rectangle(
        core.x + 2.0,
        core.center().y - filament_h * 0.5,
        (core.width - 4.0).max(2.0),
        filament_h,
        PADDLE_CORE_FILAMENT,
    );

    // Outer chassis outline.
    draw_rectangle_lines(pb.x, pb.y, pb.width, pb.height, 1.8, PADDLE_BORDER);

    // `LASER [EXT]` twin blaster turrets aligned strictly with actual laser emitter X positions.
    let tip_color = if layout.laser_ready {
        LASER_CORE
    } else {
        PADDLE_LASER_COOLING
    };
    for turret in &layout.turrets {
        draw_rectangle(
            turret.mount.x,
            turret.mount.y,
            turret.mount.width,
            turret.mount.height,
            PADDLE_LASER_HOUSING,
        );
        draw_rectangle_lines(
            turret.mount.x,
            turret.mount.y,
            turret.mount.width,
            turret.mount.height,
            1.0,
            PADDLE_BORDER,
        );
        draw_rectangle(
            turret.barrel.x,
            turret.barrel.y,
            turret.barrel.width,
            turret.barrel.height,
            PADDLE_LASER_TURRET,
        );
        draw_rectangle_lines(
            turret.barrel.x,
            turret.barrel.y,
            turret.barrel.width,
            turret.barrel.height,
            1.0,
            PADDLE_BORDER,
        );
        draw_rectangle(
            turret.tip.x,
            turret.tip.y,
            turret.tip.width,
            turret.tip.height,
            tip_color,
        );
    }
}

/// Renders a subtle segmented launch direction guide above an attached ball while serving.
fn draw_serve_aim_guide(ball: &Ball, paddle: &Paddle, config: &BallPhysicsConfig) {
    let dots = compute_serve_aim_dots(ball, paddle, config, 4);
    for (idx, pos) in dots.iter().enumerate() {
        let radius = (2.8 - idx as f32 * 0.45).max(1.2);
        let alpha = (SERVE_AIM_DOT.a - idx as f32 * 0.16).max(0.25);
        draw_circle(
            pos.x,
            pos.y,
            radius,
            Color::new(SERVE_AIM_DOT.r, SERVE_AIM_DOT.g, SERVE_AIM_DOT.b, alpha),
        );
    }
}

/// Renders a metallic arcade sphere using layered Macroquad 2D circle primitives.
fn draw_ball(ball: &Ball) {
    let r = ball.radius;
    if r <= 0.0 {
        return;
    }

    let cx = ball.position.x;
    let cy = ball.position.y;

    // Dark outer rim for crisp readability against both dark grid and bright bricks.
    draw_circle(cx, cy, r + 1.0, BALL_OUTLINE);
    // Primary metallic steel body.
    draw_circle(cx, cy, r, BALL_BASE);
    // Subtle lower-right shading crescent.
    draw_circle(cx + r * 0.18, cy + r * 0.18, r * 0.68, BALL_SHADE);
    // Upper-left metallic highlight and crisp pinpoint glint.
    draw_circle(cx - r * 0.24, cy - r * 0.26, r * 0.44, BALL_SPECULAR);
    draw_circle(cx - r * 0.34, cy - r * 0.36, (r * 0.18).max(1.0), BALL_GLINT);
    draw_circle_lines(cx, cy, r, 1.0, BALL_OUTLINE);
}

/// Renders a high-contrast upward laser bolt with subtle halo, pointed tip, and hot core.
fn draw_laser(bolt: &LaserBolt) {
    if bolt.bounds.width <= 0.0 || bolt.bounds.height <= 0.0 {
        return;
    }

    let layout = compute_laser_visual_layout(bolt);

    draw_rectangle(
        layout.halo.x,
        layout.halo.y,
        layout.halo.width,
        layout.halo.height,
        LASER_HALO,
    );
    draw_rectangle(
        layout.body.x,
        layout.body.y,
        layout.body.width,
        layout.body.height,
        LASER_BODY,
    );
    draw_triangle(
        vec2(layout.nose_tip[0].x, layout.nose_tip[0].y),
        vec2(layout.nose_tip[1].x, layout.nose_tip[1].y),
        vec2(layout.nose_tip[2].x, layout.nose_tip[2].y),
        LASER_CORE,
    );
    draw_rectangle(
        layout.core.x,
        layout.core.y,
        layout.core.width,
        layout.core.height,
        LASER_CORE,
    );
}

/// Renders a falling standard arcade power-up pickup as a color-coded badge with a distinct
/// geometric 2D primitive icon inside a dark recessed icon well.
fn draw_falling_powerup(pickup: &FallingPowerUp) {
    let b = pickup.bounds();
    if b.width <= 0.0 || b.height <= 0.0 {
        return;
    }

    let visual = pickup.kind.visual();
    let fill = to_mq_color(visual.fill);
    let highlight = to_mq_color(visual.highlight);
    let border = to_mq_color(visual.border);
    let icon_color = highlight;
    let icon_accent = Color::new(0.97, 0.98, 1.0, 1.0);

    // Subtle dark drop shadow behind the pickup capsule for crisp contrast over masonry/grid.
    draw_rectangle(b.x + 1.5, b.y + 2.0, b.width, b.height, PICKUP_SHADOW);

    // Color-coded outer pickup housing with top/left bevel highlight.
    draw_rectangle(b.x, b.y, b.width, b.height, fill);
    draw_line(b.x + 1.5, b.y + 1.5, b.right() - 1.5, b.y + 1.5, 1.6, highlight);
    draw_line(b.x + 1.5, b.y + 1.5, b.x + 1.5, b.bottom() - 1.5, 1.2, highlight);

    // Dark recessed inner well so the geometric icon pops clearly at a glance.
    let well = pickup_icon_well(b);
    if well.width > 2.0 && well.height > 2.0 {
        draw_rectangle(well.x, well.y, well.width, well.height, PICKUP_WELL_BG);
        draw_rectangle_lines(well.x, well.y, well.width, well.height, 1.0, border);
        draw_pickup_icon(
            PickupIconKind::for_powerup(pickup.kind),
            well,
            icon_color,
            icon_accent,
        );
    }

    draw_rectangle_lines(b.x, b.y, b.width, b.height, 1.8, border);
}

fn draw_pickup_icon(kind: PickupIconKind, well: Rect, primary: Color, accent: Color) {
    let cx = well.center().x;
    let cy = well.center().y;
    let hw = well.width * 0.5;
    let hh = well.height * 0.5;

    match kind {
        PickupIconKind::ExpandPaddle => {
            // Central horizontal paddle bar + outward left & right expansion chevrons.
            let bar_w = well.width * 0.44;
            let bar_h = (well.height * 0.22).clamp(2.5, 5.0);
            draw_rectangle(cx - bar_w * 0.5, cy - bar_h * 0.5, bar_w, bar_h, accent);

            let arrow_h = hh * 0.48;
            let left_tip = vec2(well.left() + 1.5, cy);
            let left_base_x = cx - bar_w * 0.5 - 1.5;
            draw_triangle(
                left_tip,
                vec2(left_base_x, cy - arrow_h),
                vec2(left_base_x, cy + arrow_h),
                primary,
            );

            let right_tip = vec2(well.right() - 1.5, cy);
            let right_base_x = cx + bar_w * 0.5 + 1.5;
            draw_triangle(
                right_tip,
                vec2(right_base_x, cy - arrow_h),
                vec2(right_base_x, cy + arrow_h),
                primary,
            );
        }
        PickupIconKind::TwinLasers => {
            // Compact turret base + twin upward blaster bolts with bright tips.
            let base_w = well.width * 0.72;
            let base_h = (well.height * 0.18).clamp(2.0, 4.0);
            let base_y = well.bottom() - base_h - 2.0;
            draw_rectangle(cx - base_w * 0.5, base_y, base_w, base_h, primary);

            let offset_x = hw * 0.42;
            let beam_w = (well.width * 0.14).clamp(2.0, 3.2);
            let beam_top = well.top() + 4.0;
            let beam_h = (base_y - beam_top - 1.0).max(3.0);
            for bx in [cx - offset_x, cx + offset_x] {
                draw_rectangle(bx - beam_w * 0.5, beam_top, beam_w, beam_h, primary);
                draw_triangle(
                    vec2(bx, well.top() + 1.5),
                    vec2(bx - beam_w * 0.75, beam_top + 1.0),
                    vec2(bx + beam_w * 0.75, beam_top + 1.0),
                    accent,
                );
            }
        }
        PickupIconKind::TriadBalls => {
            // Triad of three metallic spheres (1 upper, 2 lower).
            let r = (well.width.min(well.height) * 0.17).clamp(2.0, 4.0);
            let spread_x = hw * 0.40;
            let top_y = cy - hh * 0.34;
            let bot_y = cy + hh * 0.32;
            let centers = [
                (cx, top_y),
                (cx - spread_x, bot_y),
                (cx + spread_x, bot_y),
            ];
            for (bx, by) in centers {
                draw_circle(bx, by, r, primary);
                draw_circle(bx - r * 0.25, by - r * 0.25, (r * 0.38).max(0.8), accent);
            }
        }
        PickupIconKind::StarCoin => {
            // Coin ring enclosing a crisp 4-point star/diamond emblem.
            let ring_r = (well.width.min(well.height) * 0.40).max(3.0);
            draw_circle_lines(cx, cy, ring_r, 1.5, primary);

            let star_r = ring_r * 0.68;
            let inner_r = star_r * 0.34;
            // Vertical diamond axis
            draw_triangle(
                vec2(cx, cy - star_r),
                vec2(cx - inner_r, cy),
                vec2(cx + inner_r, cy),
                accent,
            );
            draw_triangle(
                vec2(cx, cy + star_r),
                vec2(cx - inner_r, cy),
                vec2(cx + inner_r, cy),
                accent,
            );
            // Horizontal diamond axis
            draw_triangle(
                vec2(cx - star_r, cy),
                vec2(cx, cy - inner_r),
                vec2(cx, cy + inner_r),
                primary,
            );
            draw_triangle(
                vec2(cx + star_r, cy),
                vec2(cx, cy - inner_r),
                vec2(cx, cy + inner_r),
                primary,
            );
        }
        PickupIconKind::IntegrityCross => {
            // Triangular integrity frame (matching HUD integrity icons) with a centered repair cross.
            let top = vec2(cx, well.top() + 2.0);
            let bl = vec2(well.left() + 2.0, well.bottom() - 2.5);
            let br = vec2(well.right() - 2.0, well.bottom() - 2.5);
            draw_triangle_lines(top, bl, br, 1.5, primary);

            let cross_y = cy + hh * 0.16;
            let arm = (well.width.min(well.height) * 0.36).clamp(4.0, 9.0);
            let thick = (arm * 0.34).clamp(1.8, 3.0);
            draw_rectangle(cx - arm * 0.5, cross_y - thick * 0.5, arm, thick, accent);
            draw_rectangle(cx - thick * 0.5, cross_y - arm * 0.5, thick, arm, accent);
        }
    }
}
