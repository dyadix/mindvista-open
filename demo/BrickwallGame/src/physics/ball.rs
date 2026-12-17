//! Pure ball physics: serve/launch velocity, wall reflection, hit-offset paddle bounce angles,
//! speed clamping, and anti-stuck safeguards.
//!
//! Decoupled from Macroquad rendering so ball dynamics can be exhaustively unit-tested headlessly.

use crate::physics::brick::{BrickCollider, BrickCollisionEvent, resolve_ball_bricks_substep};
use crate::physics::{PlayfieldBounds, PlayfieldCircleContact, Rect, Vec2, circle_vs_rect};

/// Default ball radius in virtual playfield units.
pub const DEFAULT_BALL_RADIUS: f32 = 11.0;
/// Default launch/serve speed in virtual units per second.
pub const DEFAULT_BALL_SPEED: f32 = 480.0;
/// Minimum allowed speed for a free (in-play) ball in virtual units per second.
pub const MIN_BALL_SPEED: f32 = 360.0;
/// Maximum allowed speed for a free (in-play) ball in virtual units per second.
pub const MAX_BALL_SPEED: f32 = 820.0;
/// Default launch angle from vertical (`+Y` down, `-Y` up) when serving from a stationary paddle.
pub const DEFAULT_SERVE_ANGLE_DEG: f32 = 15.0;
/// Minimum serve angle from vertical when serving from a moving paddle.
pub const MIN_SERVE_ANGLE_DEG: f32 = 10.0;
/// Maximum serve angle from vertical when serving from a moving paddle.
pub const MAX_SERVE_ANGLE_DEG: f32 = 35.0;
/// Maximum deflection angle from vertical (`±60°`) at the extreme left/right edges of the paddle.
pub const MAX_PADDLE_BOUNCE_ANGLE_DEG: f32 = 60.0;
/// Minimum `|vy| / speed` ratio (~11.5° from horizontal) to prevent endless horizontal wall-to-wall loops.
pub const MIN_VERTICAL_SPEED_RATIO: f32 = 0.20;
/// Threshold `|vx| / speed` below which a bounce is counted as near-vertical (~4.6°).
pub const MIN_HORIZONTAL_SPEED_RATIO: f32 = 0.08;
/// Horizontal speed ratio injected when breaking a repeated near-vertical bounce loop (~11.5°).
pub const ANTI_STUCK_HORIZONTAL_NUDGE_RATIO: f32 = 0.20;
/// Maximum consecutive wall hits without a paddle/brick hit before anti-stuck steers toward the paddle.
pub const MAX_CONSECUTIVE_WALL_BOUNCES: u32 = 6;
/// Maximum consecutive near-vertical bounces before anti-stuck injects a horizontal deflection.
pub const MAX_CONSECUTIVE_VERTICAL_BOUNCES: u32 = 3;
/// Minimum downward `|vy| / speed` ratio used when breaking a repeated wall-only bounce loop.
const WALL_LOOP_BREAK_VERTICAL_RATIO: f32 = 0.35;
/// Maximum displacement per substep as a fraction of ball radius (`0.25 * r`),
/// ensuring fast balls cannot tunnel past thin bricks or misclassify entry faces.
pub const MAX_SUBSTEP_RADIUS_FRACTION: f32 = 0.25;
/// Upper bound on displacement sub-steps per `step_ball` invocation to guard pathological `dt` values.
pub const MAX_BALL_SUBSTEPS: u32 = 1024;

/// Tunable parameters governing ball launch, bounce angles, speed clamping, and anti-stuck behavior.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BallPhysicsConfig {
    pub launch_speed: f32,
    pub min_speed: f32,
    pub max_speed: f32,
    pub default_serve_angle_rad: f32,
    pub min_serve_angle_rad: f32,
    pub max_serve_angle_rad: f32,
    pub max_paddle_bounce_angle_rad: f32,
    pub min_vertical_ratio: f32,
    pub min_horizontal_ratio: f32,
    pub anti_stuck_horizontal_nudge_ratio: f32,
    pub max_consecutive_wall_bounces: u32,
    pub max_consecutive_vertical_bounces: u32,
}

impl BallPhysicsConfig {
    /// Returns sanitized `(min_speed, max_speed)` bounds with `0 < min_speed <= max_speed`.
    pub fn effective_speed_bounds(&self) -> (f32, f32) {
        let min = if self.min_speed.is_finite() && self.min_speed > 0.0 {
            self.min_speed
        } else {
            MIN_BALL_SPEED
        };
        let max = if self.max_speed.is_finite() && self.max_speed >= min {
            self.max_speed
        } else {
            MAX_BALL_SPEED.max(min)
        };
        (min, max)
    }

    /// Returns the launch speed clamped to `effective_speed_bounds()`.
    pub fn effective_launch_speed(&self) -> f32 {
        let (min, max) = self.effective_speed_bounds();
        let raw = if self.launch_speed.is_finite() && self.launch_speed > 0.0 {
            self.launch_speed
        } else {
            DEFAULT_BALL_SPEED
        };
        raw.clamp(min, max)
    }

    fn effective_min_vertical_ratio(&self) -> f32 {
        if self.min_vertical_ratio.is_finite() {
            self.min_vertical_ratio.clamp(0.0, 0.95)
        } else {
            MIN_VERTICAL_SPEED_RATIO
        }
    }

    fn effective_min_horizontal_ratio(&self) -> f32 {
        if self.min_horizontal_ratio.is_finite() {
            self.min_horizontal_ratio.clamp(0.0, 0.90)
        } else {
            MIN_HORIZONTAL_SPEED_RATIO
        }
    }

    fn effective_horizontal_nudge_ratio(&self) -> f32 {
        if self.anti_stuck_horizontal_nudge_ratio.is_finite() {
            self.anti_stuck_horizontal_nudge_ratio.clamp(0.05, 0.85)
        } else {
            ANTI_STUCK_HORIZONTAL_NUDGE_RATIO
        }
    }
}

impl Default for BallPhysicsConfig {
    fn default() -> Self {
        Self {
            launch_speed: DEFAULT_BALL_SPEED,
            min_speed: MIN_BALL_SPEED,
            max_speed: MAX_BALL_SPEED,
            default_serve_angle_rad: DEFAULT_SERVE_ANGLE_DEG.to_radians(),
            min_serve_angle_rad: MIN_SERVE_ANGLE_DEG.to_radians(),
            max_serve_angle_rad: MAX_SERVE_ANGLE_DEG.to_radians(),
            max_paddle_bounce_angle_rad: MAX_PADDLE_BOUNCE_ANGLE_DEG.to_radians(),
            min_vertical_ratio: MIN_VERTICAL_SPEED_RATIO,
            min_horizontal_ratio: MIN_HORIZONTAL_SPEED_RATIO,
            anti_stuck_horizontal_nudge_ratio: ANTI_STUCK_HORIZONTAL_NUDGE_RATIO,
            max_consecutive_wall_bounces: MAX_CONSECUTIVE_WALL_BOUNCES,
            max_consecutive_vertical_bounces: MAX_CONSECUTIVE_VERTICAL_BOUNCES,
        }
    }
}

/// Per-ball counters tracking repetitive wall or near-vertical bounce loops.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BallAntiStuckState {
    /// Consecutive wall hits without touching the paddle or any brick.
    pub consecutive_wall_bounces: u32,
    /// Consecutive bounces whose trajectory remained nearly vertical.
    pub consecutive_vertical_bounces: u32,
    /// Cumulative number of anti-stuck corrections applied to this ball.
    pub total_nudges: u32,
}

impl BallAntiStuckState {
    /// Resets transient bounce-loop counters (e.g. when serving/launching a ball).
    pub fn reset_loop_counters(&mut self) {
        self.consecutive_wall_bounces = 0;
        self.consecutive_vertical_bounces = 0;
    }

    /// Updates anti-stuck counters after a brick collision (resets wall-only loop tracking).
    pub fn on_brick_hit(&mut self, velocity: Vec2, config: &BallPhysicsConfig) {
        self.consecutive_wall_bounces = 0;
        let speed = velocity.length();
        if speed > f32::EPSILON && velocity.x.abs() < speed * config.effective_min_horizontal_ratio()
        {
            self.consecutive_vertical_bounces = self.consecutive_vertical_bounces.saturating_add(1);
        } else {
            self.consecutive_vertical_bounces = 0;
        }
    }
}

/// Chronological scoring-relevant contact recorded during a ball simulation step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BallContactEvent {
    /// Ball rebounded off the player paddle.
    Paddle,
    /// Ball impacted brick `brick_index`; `destroyed` is `true` if that hit broke it.
    Brick { brick_index: usize, destroyed: bool },
}

/// Summary of collision and safeguard events generated while stepping a ball.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BallStepEvents {
    pub substeps_executed: u32,
    pub wall_hits: u32,
    pub hit_left_wall: bool,
    pub hit_right_wall: bool,
    pub hit_top_wall: bool,
    pub hit_paddle: bool,
    pub brick_hits: Vec<BrickCollisionEvent>,
    /// Exact chronological order of paddle and brick contacts across all substeps.
    pub contact_sequence: Vec<BallContactEvent>,
    pub anti_stuck_triggered: bool,
    pub entered_miss_zone: bool,
}

impl BallStepEvents {
    /// Returns `true` if the ball impacted at least one brick during this step.
    pub fn hit_any_brick(&self) -> bool {
        !self.brick_hits.is_empty()
    }
}

/// Computes the number of displacement-bounded substeps required to advance a ball
/// moving at `speed` over `dt` seconds without moving more than `MAX_SUBSTEP_RADIUS_FRACTION * radius`
/// per substep (clamped to `[1, MAX_BALL_SUBSTEPS]`).
pub fn compute_ball_substeps(speed: f32, dt: f32, radius: f32) -> u32 {
    if !speed.is_finite() || !dt.is_finite() || speed <= 0.0 || dt <= 0.0 {
        return 1;
    }
    let r = if radius.is_finite() && radius > 0.0 {
        radius
    } else {
        DEFAULT_BALL_RADIUS
    };
    let max_step_dist = (r * MAX_SUBSTEP_RADIUS_FRACTION).max(0.25);
    let travel = speed * dt;
    ((travel / max_step_dist).ceil() as u32).clamp(1, MAX_BALL_SUBSTEPS)
}

fn fallback_velocity(config: &BallPhysicsConfig) -> Vec2 {
    let speed = config.effective_launch_speed();
    let angle = if config.default_serve_angle_rad.is_finite() {
        config.default_serve_angle_rad.clamp(-1.2, 1.2)
    } else {
        DEFAULT_SERVE_ANGLE_DEG.to_radians()
    };
    Vec2::new(speed * angle.sin(), -speed * angle.cos())
}

/// Clamps a free ball's speed into `[config.min_speed, config.max_speed]`.
///
/// Degenerate (zero-length or non-finite) velocities are recovered safely to an upward-angled
/// launch velocity at `config.effective_launch_speed()`.
pub fn clamp_ball_speed(velocity: Vec2, config: &BallPhysicsConfig) -> Vec2 {
    let (min_speed, max_speed) = config.effective_speed_bounds();
    if !velocity.is_finite() {
        return fallback_velocity(config);
    }

    let len = velocity.length();
    if !len.is_finite() || len <= f32::EPSILON {
        return fallback_velocity(config);
    }

    let clamped = len.clamp(min_speed, max_speed);
    let scale = clamped / len;
    Vec2::new(velocity.x * scale, velocity.y * scale)
}

/// Enforces speed clamping and a minimum vertical velocity ratio (`|vy| / speed >= min_vertical_ratio`)
/// so a ball can never get stuck bouncing horizontally between walls forever.
///
/// Returns `(adjusted_velocity, was_adjusted)`.
pub fn enforce_min_vertical_velocity(velocity: Vec2, config: &BallPhysicsConfig) -> (Vec2, bool) {
    let invalid_input = !velocity.is_finite() || velocity.length() <= f32::EPSILON;
    let clamped = clamp_ball_speed(velocity, config);
    let speed = clamped.length();
    let min_ratio = config.effective_min_vertical_ratio();
    let min_vy = speed * min_ratio;

    if clamped.y.abs() + 1e-5 >= min_vy {
        return (clamped, invalid_input);
    }

    // Preserve vertical direction; if strictly horizontal (`0.0`), steer downward toward the paddle.
    let sign_y = if clamped.y < 0.0 { -1.0 } else { 1.0 };
    // Preserve horizontal direction, including signed `-0.0`.
    let sign_x = if clamped.x.is_sign_negative() {
        -1.0
    } else {
        1.0
    };

    let new_vy = sign_y * min_vy;
    let new_vx = sign_x * (speed * speed - new_vy * new_vy).max(0.0).sqrt();
    (Vec2::new(new_vx, new_vy), true)
}

/// Computes the initial upward velocity when launching/serving a ball from the paddle.
///
/// - When the paddle is stationary, launches upward at `config.default_serve_angle_rad`
///   (slightly angled to avoid immediate dead-vertical column bounces).
/// - When the paddle is moving horizontally, biases the launch direction with paddle motion
///   between `min_serve_angle_rad` and `max_serve_angle_rad`.
pub fn compute_serve_velocity(
    paddle_velocity_x: f32,
    paddle_speed: f32,
    config: &BallPhysicsConfig,
) -> Vec2 {
    let speed = config.effective_launch_speed();
    let default_angle = if config.default_serve_angle_rad.is_finite() {
        config.default_serve_angle_rad.clamp(-1.2, 1.2)
    } else {
        DEFAULT_SERVE_ANGLE_DEG.to_radians()
    };
    let min_angle = if config.min_serve_angle_rad.is_finite() {
        config.min_serve_angle_rad.clamp(0.0, 1.2)
    } else {
        MIN_SERVE_ANGLE_DEG.to_radians()
    };
    let max_angle = if config.max_serve_angle_rad.is_finite() {
        config.max_serve_angle_rad.clamp(min_angle, 1.35)
    } else {
        MAX_SERVE_ANGLE_DEG.to_radians().max(min_angle)
    };

    let angle = if paddle_velocity_x.is_finite() && paddle_velocity_x.abs() > 1e-3 {
        let norm_denom = if paddle_speed.is_finite() && paddle_speed > f32::EPSILON {
            paddle_speed
        } else {
            paddle_velocity_x.abs()
        };
        let ratio = (paddle_velocity_x / norm_denom).clamp(-1.0, 1.0);
        let mag = (ratio.abs() * max_angle).clamp(min_angle, max_angle);
        ratio.signum() * mag
    } else {
        default_angle
    };

    let raw = Vec2::new(speed * angle.sin(), -speed * angle.cos());
    let (safe, _) = enforce_min_vertical_velocity(raw, config);
    safe
}

/// Computes the upward rebound velocity after hitting the top of the paddle at normalized
/// horizontal offset `hit_offset` in `[-1.0, 1.0]` (`-1.0` = left edge, `0.0` = center, `+1.0` = right edge).
pub fn compute_paddle_bounce_velocity(
    hit_offset: f32,
    current_speed: f32,
    config: &BallPhysicsConfig,
) -> Vec2 {
    let (min_speed, max_speed) = config.effective_speed_bounds();
    let speed = if current_speed.is_finite() && current_speed > 0.0 {
        current_speed.clamp(min_speed, max_speed)
    } else {
        config.effective_launch_speed()
    };

    let offset = if hit_offset.is_finite() {
        hit_offset.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let max_angle = if config.max_paddle_bounce_angle_rad.is_finite() {
        config.max_paddle_bounce_angle_rad.clamp(0.0, 1.45)
    } else {
        MAX_PADDLE_BOUNCE_ANGLE_DEG.to_radians()
    };

    let angle = offset * max_angle;
    let raw = Vec2::new(speed * angle.sin(), -speed * angle.cos());
    let (mut safe, _) = enforce_min_vertical_velocity(raw, config);
    // Guarantee paddle top bounce always travels upward.
    if safe.y > 0.0 {
        safe.y = -safe.y;
    }
    safe
}

/// Checks a ball against the solid left, right, and top playfield walls (and open bottom miss zone),
/// clamping penetration and reflecting velocity away from every contacted wall.
///
/// Returns `(clamped_position, reflected_velocity, contact, was_vertical_adjusted)`.
pub fn reflect_off_playfield_walls(
    position: Vec2,
    velocity: Vec2,
    radius: f32,
    playfield: &PlayfieldBounds,
    config: &BallPhysicsConfig,
) -> (Vec2, Vec2, PlayfieldCircleContact, bool) {
    let contact = playfield.check_circle_bounds(position, radius);
    let mut reflected = velocity;

    if contact.hit_left.is_some() {
        reflected.x = reflected.x.abs();
    }
    if contact.hit_right.is_some() {
        reflected.x = -reflected.x.abs();
    }
    if contact.hit_top.is_some() {
        reflected.y = reflected.y.abs();
    }

    let (mut adjusted, was_adjusted) = if contact.hit_any_wall() {
        enforce_min_vertical_velocity(reflected, config)
    } else {
        (reflected, false)
    };

    // Guarantee post-adjustment velocity never points back into a contacted solid wall.
    if contact.hit_left.is_some() && adjusted.x < 0.0 {
        adjusted.x = adjusted.x.abs();
    }
    if contact.hit_right.is_some() && adjusted.x > 0.0 {
        adjusted.x = -adjusted.x.abs();
    }
    if contact.hit_top.is_some() && adjusted.y < 0.0 {
        adjusted.y = adjusted.y.abs();
    }

    (contact.clamped_position, adjusted, contact, was_adjusted)
}

/// Checks and resolves collision between a free ball and the paddle rectangle.
///
/// - Top hits reflect upward using the normalized hit offset along the paddle width.
/// - Side hits below the paddle midpoint push the ball cleanly outside the paddle side edge.
/// - If a side hit would pinch the ball between the paddle and a playfield wall, the ball
///   escapes upward onto the paddle top angled inward to prevent trapping.
///
/// Returns `Some((resolved_position, new_velocity, is_top_bounce))` when a collision was resolved.
pub fn resolve_ball_paddle_collision(
    position: Vec2,
    velocity: Vec2,
    radius: f32,
    paddle_bounds: &Rect,
    playfield: &PlayfieldBounds,
    config: &BallPhysicsConfig,
) -> Option<(Vec2, Vec2, bool)> {
    let hit = circle_vs_rect(position, radius, paddle_bounds)?;
    let clamped_vel = clamp_ball_speed(velocity, config);
    let speed = clamped_vel.length();
    let r = radius.max(0.0);
    let min_x = playfield.left() + r;
    let max_x = playfield.right() - r;
    let clamp_x = |x: f32| {
        if min_x > max_x {
            playfield.area.center().x
        } else {
            x.clamp(min_x, max_x)
        }
    };

    // Case 1: Ball is descending (or moving horizontally) onto the paddle top surface/upper corner.
    if clamped_vel.y >= 0.0 && (position.y <= paddle_bounds.center().y || hit.normal.y < -0.25) {
        let half_w = (paddle_bounds.width * 0.5).max(f32::EPSILON);
        let hit_offset = ((position.x - paddle_bounds.center().x) / half_w).clamp(-1.0, 1.0);
        let new_vel = compute_paddle_bounce_velocity(hit_offset, speed, config);
        let new_pos = Vec2::new(clamp_x(position.x), paddle_bounds.top() - r);
        return Some((new_pos, new_vel, true));
    }

    // Case 2: Ball is already ascending while overlapping upper half of paddle (e.g. fast lateral
    // paddle sweep right after bounce) — separate cleanly upward without reversing vy downward.
    if clamped_vel.y < 0.0 && position.y <= paddle_bounds.center().y {
        let new_pos = Vec2::new(clamp_x(position.x), paddle_bounds.top() - r);
        return Some((new_pos, clamped_vel, false));
    }

    // Case 3: Side/lower-edge graze. Check whether there is clearance between paddle edge and wall.
    let is_left_side = position.x < paddle_bounds.center().x;
    let pinched_left = is_left_side && paddle_bounds.left() - r < playfield.left();
    let pinched_right = !is_left_side && paddle_bounds.right() + r > playfield.right();

    if pinched_left || pinched_right {
        // Wall-paddle pinch safeguard: pop ball cleanly onto paddle top angled away from the wall.
        let escape_offset = if pinched_left { 0.45 } else { -0.45 };
        let new_vel = compute_paddle_bounce_velocity(escape_offset, speed, config);
        let new_pos = Vec2::new(clamp_x(position.x), paddle_bounds.top() - r);
        return Some((new_pos, new_vel, true));
    }

    let (new_x, new_vx) = if is_left_side {
        (
            paddle_bounds.left() - r,
            -clamped_vel.x.abs().max(speed * 0.25),
        )
    } else {
        (
            paddle_bounds.right() + r,
            clamped_vel.x.abs().max(speed * 0.25),
        )
    };
    let new_vy = if clamped_vel.y < 0.0 {
        clamped_vel.y
    } else {
        clamped_vel.y.abs().max(speed * config.effective_min_vertical_ratio())
    };
    let (mut side_vel, _) = enforce_min_vertical_velocity(Vec2::new(new_vx, new_vy), config);
    if is_left_side && side_vel.x > 0.0 {
        side_vel.x = -side_vel.x;
    } else if !is_left_side && side_vel.x < 0.0 {
        side_vel.x = side_vel.x.abs();
    }

    Some((Vec2::new(clamp_x(new_x), position.y), side_vel, false))
}

fn choose_inward_horizontal_sign(
    position: Vec2,
    playfield: &PlayfieldBounds,
    nudge_count: u32,
) -> f32 {
    let dx = position.x - playfield.area.center().x;
    if dx.abs() > 1.0 {
        if dx < 0.0 { 1.0 } else { -1.0 }
    } else if nudge_count.is_multiple_of(2) {
        1.0
    } else {
        -1.0
    }
}

pub(crate) fn apply_vertical_loop_nudge(
    position: Vec2,
    velocity: Vec2,
    playfield: &PlayfieldBounds,
    anti_stuck: &mut BallAntiStuckState,
    config: &BallPhysicsConfig,
    force_sign_x: Option<f32>,
) -> Vec2 {
    let clamped = clamp_ball_speed(velocity, config);
    let speed = clamped.length();
    let nudge_ratio = config.effective_horizontal_nudge_ratio();
    let sign_x = force_sign_x
        .unwrap_or_else(|| choose_inward_horizontal_sign(position, playfield, anti_stuck.total_nudges));
    let sign_y = if clamped.y < 0.0 { -1.0 } else { 1.0 };

    let new_vx = sign_x * speed * nudge_ratio;
    let new_vy = sign_y * speed * (1.0 - nudge_ratio * nudge_ratio).max(0.0).sqrt();
    let (mut nudged, _) = enforce_min_vertical_velocity(Vec2::new(new_vx, new_vy), config);
    if sign_x < 0.0 && nudged.x > 0.0 {
        nudged.x = -nudged.x;
    } else if sign_x > 0.0 && nudged.x < 0.0 {
        nudged.x = nudged.x.abs();
    }
    if sign_y < 0.0 && nudged.y > 0.0 {
        nudged.y = -nudged.y;
    } else if sign_y > 0.0 && nudged.y < 0.0 {
        nudged.y = nudged.y.abs();
    }

    anti_stuck.consecutive_vertical_bounces = 0;
    anti_stuck.total_nudges = anti_stuck.total_nudges.saturating_add(1);
    nudged
}

fn apply_wall_loop_break(
    position: Vec2,
    velocity: Vec2,
    contact: &PlayfieldCircleContact,
    playfield: &PlayfieldBounds,
    anti_stuck: &mut BallAntiStuckState,
    config: &BallPhysicsConfig,
) -> Vec2 {
    let clamped = clamp_ball_speed(velocity, config);
    let speed = clamped.length();
    let target_vy_ratio = config
        .effective_min_vertical_ratio()
        .clamp(WALL_LOOP_BREAK_VERTICAL_RATIO, 0.85);

    let sign_x = if contact.hit_left.is_some() {
        1.0
    } else if contact.hit_right.is_some() {
        -1.0
    } else {
        choose_inward_horizontal_sign(position, playfield, anti_stuck.total_nudges)
    };

    // Steer decisively downward toward the paddle while preserving non-trivial inward horizontal speed.
    let new_vy = speed * target_vy_ratio;
    let new_vx = sign_x * (speed * speed - new_vy * new_vy).max(0.0).sqrt();

    anti_stuck.reset_loop_counters();
    anti_stuck.total_nudges = anti_stuck.total_nudges.saturating_add(1);
    Vec2::new(new_vx, new_vy)
}

fn handle_wall_anti_stuck(
    position: Vec2,
    velocity: &mut Vec2,
    contact: &PlayfieldCircleContact,
    playfield: &PlayfieldBounds,
    anti_stuck: &mut BallAntiStuckState,
    config: &BallPhysicsConfig,
) -> bool {
    anti_stuck.consecutive_wall_bounces = anti_stuck.consecutive_wall_bounces.saturating_add(1);

    let speed = velocity.length();
    if speed > f32::EPSILON && velocity.x.abs() < speed * config.effective_min_horizontal_ratio() {
        anti_stuck.consecutive_vertical_bounces =
            anti_stuck.consecutive_vertical_bounces.saturating_add(1);
    } else {
        anti_stuck.consecutive_vertical_bounces = 0;
    }

    if config.max_consecutive_wall_bounces > 0
        && anti_stuck.consecutive_wall_bounces >= config.max_consecutive_wall_bounces
    {
        *velocity = apply_wall_loop_break(position, *velocity, contact, playfield, anti_stuck, config);
        return true;
    }

    if config.max_consecutive_vertical_bounces > 0
        && anti_stuck.consecutive_vertical_bounces >= config.max_consecutive_vertical_bounces
    {
        let forced_x = if contact.hit_left.is_some() {
            Some(1.0)
        } else if contact.hit_right.is_some() {
            Some(-1.0)
        } else {
            None
        };
        *velocity =
            apply_vertical_loop_nudge(position, *velocity, playfield, anti_stuck, config, forced_x);
        return true;
    }

    false
}

fn handle_paddle_anti_stuck(
    position: Vec2,
    velocity: &mut Vec2,
    playfield: &PlayfieldBounds,
    anti_stuck: &mut BallAntiStuckState,
    config: &BallPhysicsConfig,
) -> bool {
    anti_stuck.consecutive_wall_bounces = 0;

    let speed = velocity.length();
    if speed > f32::EPSILON && velocity.x.abs() < speed * config.effective_min_horizontal_ratio() {
        anti_stuck.consecutive_vertical_bounces =
            anti_stuck.consecutive_vertical_bounces.saturating_add(1);
    } else {
        anti_stuck.consecutive_vertical_bounces = 0;
    }

    if config.max_consecutive_vertical_bounces > 0
        && anti_stuck.consecutive_vertical_bounces >= config.max_consecutive_vertical_bounces
    {
        *velocity =
            apply_vertical_loop_nudge(position, *velocity, playfield, anti_stuck, config, None);
        return true;
    }

    false
}

/// Advances a free ball by `dt` seconds using displacement-bounded sub-steps, resolving
/// playfield wall reflections, hit-offset paddle bounces, brick circle-vs-AABB collisions,
/// speed clamping, anti-stuck safeguards, and open bottom miss-zone detection.
#[allow(clippy::too_many_arguments)]
pub fn step_ball_with_bricks<B: BrickCollider>(
    position: &mut Vec2,
    velocity: &mut Vec2,
    radius: f32,
    anti_stuck: &mut BallAntiStuckState,
    dt: f32,
    playfield: &PlayfieldBounds,
    paddle_bounds: &Rect,
    bricks: &mut [B],
    config: &BallPhysicsConfig,
) -> BallStepEvents {
    let mut events = BallStepEvents::default();
    if !dt.is_finite() || dt <= 0.0 {
        return events;
    }

    let r = if radius.is_finite() && radius > 0.0 {
        radius
    } else {
        DEFAULT_BALL_RADIUS
    };

    if !position.is_finite() {
        *position = playfield.area.center();
        events.anti_stuck_triggered = true;
        anti_stuck.total_nudges = anti_stuck.total_nudges.saturating_add(1);
    }

    // Sanitize speed and minimum vertical ratio before stepping.
    let (safe_vel, corrected) = enforce_min_vertical_velocity(*velocity, config);
    *velocity = safe_vel;
    if corrected {
        events.anti_stuck_triggered = true;
        anti_stuck.total_nudges = anti_stuck.total_nudges.saturating_add(1);
    }

    // Resolve any pre-existing paddle overlap (e.g. fast lateral paddle sweep into the ball).
    if let Some((resolved_pos, bounced_vel, _is_top)) =
        resolve_ball_paddle_collision(*position, *velocity, r, paddle_bounds, playfield, config)
    {
        *position = resolved_pos;
        *velocity = bounced_vel;
        events.hit_paddle = true;
        events.contact_sequence.push(BallContactEvent::Paddle);
        if handle_paddle_anti_stuck(*position, velocity, playfield, anti_stuck, config) {
            events.anti_stuck_triggered = true;
        }
    }

    let substeps = compute_ball_substeps(velocity.length(), dt, r);
    let sub_dt = dt / substeps as f32;

    for _ in 0..substeps {
        events.substeps_executed = events.substeps_executed.saturating_add(1);
        position.x += velocity.x * sub_dt;
        position.y += velocity.y * sub_dt;

        let (clamped_pos, reflected_vel, contact, wall_adjusted) =
            reflect_off_playfield_walls(*position, *velocity, r, playfield, config);
        *position = clamped_pos;
        *velocity = reflected_vel;

        if contact.hit_any_wall() {
            events.wall_hits = events.wall_hits.saturating_add(1);
            events.hit_left_wall |= contact.hit_left.is_some();
            events.hit_right_wall |= contact.hit_right.is_some();
            events.hit_top_wall |= contact.hit_top.is_some();
            if wall_adjusted {
                events.anti_stuck_triggered = true;
                anti_stuck.total_nudges = anti_stuck.total_nudges.saturating_add(1);
            }
            if handle_wall_anti_stuck(*position, velocity, &contact, playfield, anti_stuck, config) {
                events.anti_stuck_triggered = true;
            }
        }

        if contact.entered_miss_zone {
            events.entered_miss_zone = true;
            break;
        }

        if let Some((resolved_pos, bounced_vel, _is_top)) =
            resolve_ball_paddle_collision(*position, *velocity, r, paddle_bounds, playfield, config)
        {
            *position = resolved_pos;
            *velocity = bounced_vel;
            events.hit_paddle = true;
            events.contact_sequence.push(BallContactEvent::Paddle);
            if handle_paddle_anti_stuck(*position, velocity, playfield, anti_stuck, config) {
                events.anti_stuck_triggered = true;
            }

            // Re-verify solid walls in case a corner bounce sits flush against a boundary.
            let post_contact = playfield.check_circle_bounds(*position, r);
            *position = post_contact.clamped_position;
        }

        if !bricks.is_empty() {
            let brick_outcome = resolve_ball_bricks_substep(
                position, velocity, r, bricks, playfield, anti_stuck, config,
            );
            for brick_hit in &brick_outcome.brick_hits {
                events.contact_sequence.push(BallContactEvent::Brick {
                    brick_index: brick_hit.brick_index,
                    destroyed: brick_hit.destroyed,
                });
            }
            events.brick_hits.extend(brick_outcome.brick_hits);
            events.anti_stuck_triggered |= brick_outcome.anti_stuck_triggered;
            for wall_contact in brick_outcome.secondary_wall_contacts {
                events.wall_hits = events.wall_hits.saturating_add(1);
                events.hit_left_wall |= wall_contact.hit_left.is_some();
                events.hit_right_wall |= wall_contact.hit_right.is_some();
                events.hit_top_wall |= wall_contact.hit_top.is_some();
            }
        }
    }

    events
}

/// Advances a free ball by `dt` seconds using displacement-bounded sub-steps without brick
/// obstacles (resolving playfield walls, paddle bounce, speed clamping, and anti-stuck).
#[allow(clippy::too_many_arguments)]
pub fn step_ball(
    position: &mut Vec2,
    velocity: &mut Vec2,
    radius: f32,
    anti_stuck: &mut BallAntiStuckState,
    dt: f32,
    playfield: &PlayfieldBounds,
    paddle_bounds: &Rect,
    config: &BallPhysicsConfig,
) -> BallStepEvents {
    let mut no_bricks: [Rect; 0] = [];
    step_ball_with_bricks(
        position,
        velocity,
        radius,
        anti_stuck,
        dt,
        playfield,
        paddle_bounds,
        &mut no_bricks,
        config,
    )
}
