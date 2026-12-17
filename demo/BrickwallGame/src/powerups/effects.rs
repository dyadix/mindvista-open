//! Pure, zero-dependency timed/stacked paddle module effects and laser projectile simulation.
//!
//! Covers all five standard arcade power-ups:
//! - `OVERSIZED [BEAM]`: timed, stackable wider paddle clamped safely inside the playfield walls.
//! - `LASER [EXT]`: timed, stackable paddle-mounted laser blasters with fire cooldown and swept
//!   brick-collision resolution (respecting brick HP, cracking, scoring, drops, and Steel Grates).
//! - `BonusScore`: instant bonus score award plus a timed, stackable score multiplier boost.
//! - `MultiBall`: spawns additional angled free balls safely inside the playfield up to a cap.
//! - `IntegrityRepair`: restores System Integrity up to `max_integrity`, converting full-health
//!   overflow into a bonus score award.

use crate::game::{Ball, LaserBolt, Paddle, ScoreAward};
use crate::levels::{Brick, BrickHitOutcome, BrickKind};
use crate::physics::{
    BallPhysicsConfig, DEFAULT_BALL_RADIUS, PlayfieldBounds, Rect, Vec2, clamp_ball_speed,
    compute_serve_velocity, enforce_min_vertical_velocity,
};
use crate::powerups::PowerUpKind;

/// Default initial duration (seconds) for `OVERSIZED [BEAM]`.
pub const DEFAULT_OVERSIZED_DURATION: f32 = 12.0;
/// Duration added (seconds) when collecting another `OVERSIZED [BEAM]` while already active.
pub const DEFAULT_OVERSIZED_STACK_EXTENSION: f32 = 6.0;
/// Maximum stacked duration (seconds) for `OVERSIZED [BEAM]`.
pub const DEFAULT_OVERSIZED_MAX_DURATION: f32 = 24.0;
/// Maximum simultaneous stack tier for `OVERSIZED [BEAM]`.
pub const DEFAULT_OVERSIZED_MAX_STACKS: u8 = 3;
/// Paddle width multiplier at stack 1 of `OVERSIZED [BEAM]` (e.g. 160 -> 216 virtual units).
pub const DEFAULT_OVERSIZED_BASE_WIDTH_MULTIPLIER: f32 = 1.35;
/// Additional paddle width multiplier added per extra `OVERSIZED [BEAM]` stack (1.60x, 1.85x).
pub const DEFAULT_OVERSIZED_PER_STACK_WIDTH_BONUS: f32 = 0.25;
/// Hard ceiling on widened paddle width as a fraction of playfield interior width.
pub const DEFAULT_MAX_PADDLE_PLAYFIELD_RATIO: f32 = 0.55;

/// Default initial duration (seconds) for `LASER [EXT]`.
pub const DEFAULT_LASER_DURATION: f32 = 10.0;
/// Duration added (seconds) when collecting another `LASER [EXT]` while already active.
pub const DEFAULT_LASER_STACK_EXTENSION: f32 = 5.0;
/// Maximum stacked duration (seconds) for `LASER [EXT]`.
pub const DEFAULT_LASER_MAX_DURATION: f32 = 20.0;
/// Maximum simultaneous stack tier for `LASER [EXT]`.
pub const DEFAULT_LASER_MAX_STACKS: u8 = 3;
/// Base cooldown (seconds) between laser volleys at stack 1.
pub const DEFAULT_LASER_BASE_COOLDOWN: f32 = 0.34;
/// Cooldown reduction (seconds) granted per additional `LASER [EXT]` stack.
pub const DEFAULT_LASER_COOLDOWN_STEP_REDUCTION: f32 = 0.08;
/// Minimum allowed cooldown (seconds) between laser volleys.
pub const DEFAULT_LASER_MIN_COOLDOWN: f32 = 0.14;
/// Upward speed of paddle laser bolts in virtual units per second.
pub const DEFAULT_LASER_SPEED: f32 = 760.0;
/// Width of a single laser bolt hitbox in virtual units.
pub const DEFAULT_LASER_BOLT_WIDTH: f32 = 5.0;
/// Height of a single laser bolt hitbox in virtual units.
pub const DEFAULT_LASER_BOLT_HEIGHT: f32 = 18.0;
/// Maximum simultaneous active laser bolts allowed in the playfield.
pub const DEFAULT_MAX_ACTIVE_LASERS: usize = 24;

/// Instant base bonus points awarded on collecting `BonusScore` (scaled by active multiplier).
pub const DEFAULT_BONUS_SCORE_INSTANT_POINTS: u32 = 500;
/// Default initial duration (seconds) for the `BonusScore` score multiplier boost.
pub const DEFAULT_SCORE_BOOST_DURATION: f32 = 10.0;
/// Duration added (seconds) when stacking `BonusScore` while already active.
pub const DEFAULT_SCORE_BOOST_STACK_EXTENSION: f32 = 5.0;
/// Maximum stacked duration (seconds) for the `BonusScore` score multiplier boost.
pub const DEFAULT_SCORE_BOOST_MAX_DURATION: f32 = 20.0;
/// Maximum simultaneous stack tier for `BonusScore` (stacks 1..=3 -> `x2`, `x3`, `x4`).
pub const DEFAULT_SCORE_BOOST_MAX_STACKS: u8 = 3;

/// Number of additional balls spawned per `MultiBall` pickup.
pub const DEFAULT_MULTIBALL_SPAWN_COUNT: usize = 2;
/// Maximum simultaneous balls allowed in the playfield.
pub const DEFAULT_MAX_ACTIVE_BALLS: usize = 6;
/// Angular spread step (degrees) between cloned balls spawned by `MultiBall`.
pub const DEFAULT_MULTIBALL_SPREAD_ANGLE_DEG: f32 = 22.0;

/// Units of System Integrity restored by one `IntegrityRepair` pickup.
pub const DEFAULT_INTEGRITY_REPAIR_AMOUNT: u8 = 1;
/// Fallback base bonus score awarded when `IntegrityRepair` is collected at full integrity.
pub const DEFAULT_INTEGRITY_FULL_BONUS_POINTS: u32 = 1_000;

const MIN_DURATION_SECONDS: f32 = 0.25;
const MIN_LASER_SPEED: f32 = 60.0;
const MIN_LASER_DIM: f32 = 2.0;
const MIN_MULTIBALL_SPREAD_DEG: f32 = 5.0;
const MAX_MULTIBALL_SPREAD_DEG: f32 = 60.0;
const MULTIBALL_FLOOR_SAFETY_MARGIN: f32 = 72.0;

/// Tuning parameters governing all timed, stacked, and instant power-up module effects.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModuleEffectsConfig {
    pub oversized_duration: f32,
    pub oversized_stack_extension: f32,
    pub oversized_max_duration: f32,
    pub oversized_max_stacks: u8,
    pub oversized_base_width_multiplier: f32,
    pub oversized_per_stack_width_bonus: f32,
    pub max_paddle_playfield_ratio: f32,

    pub laser_duration: f32,
    pub laser_stack_extension: f32,
    pub laser_max_duration: f32,
    pub laser_max_stacks: u8,
    pub laser_base_cooldown: f32,
    pub laser_cooldown_step_reduction: f32,
    pub laser_min_cooldown: f32,
    pub laser_speed: f32,
    pub laser_bolt_width: f32,
    pub laser_bolt_height: f32,
    pub max_active_lasers: usize,

    pub bonus_score_instant_points: u32,
    pub score_boost_duration: f32,
    pub score_boost_stack_extension: f32,
    pub score_boost_max_duration: f32,
    pub score_boost_max_stacks: u8,

    pub multiball_spawn_count: usize,
    pub max_active_balls: usize,
    pub multiball_spread_angle_deg: f32,

    pub integrity_repair_amount: u8,
    pub integrity_full_bonus_points: u32,
}

impl ModuleEffectsConfig {
    /// Returns a sanitized copy with finite, safe gameplay bounds.
    pub fn sanitized(&self) -> Self {
        let oversized_duration = sanitize_duration(self.oversized_duration, DEFAULT_OVERSIZED_DURATION);
        let oversized_stack_extension =
            sanitize_non_negative(self.oversized_stack_extension, DEFAULT_OVERSIZED_STACK_EXTENSION);
        let oversized_max_duration =
            sanitize_duration(self.oversized_max_duration, DEFAULT_OVERSIZED_MAX_DURATION)
                .max(oversized_duration);
        let oversized_max_stacks = self.oversized_max_stacks.max(1);
        let oversized_base_width_multiplier = if self.oversized_base_width_multiplier.is_finite()
            && self.oversized_base_width_multiplier >= 1.0
        {
            self.oversized_base_width_multiplier
        } else {
            DEFAULT_OVERSIZED_BASE_WIDTH_MULTIPLIER
        };
        let oversized_per_stack_width_bonus = sanitize_non_negative(
            self.oversized_per_stack_width_bonus,
            DEFAULT_OVERSIZED_PER_STACK_WIDTH_BONUS,
        );
        let max_paddle_playfield_ratio = if self.max_paddle_playfield_ratio.is_finite()
            && self.max_paddle_playfield_ratio > 0.1
        {
            self.max_paddle_playfield_ratio.clamp(0.1, 0.95)
        } else {
            DEFAULT_MAX_PADDLE_PLAYFIELD_RATIO
        };

        let laser_duration = sanitize_duration(self.laser_duration, DEFAULT_LASER_DURATION);
        let laser_stack_extension =
            sanitize_non_negative(self.laser_stack_extension, DEFAULT_LASER_STACK_EXTENSION);
        let laser_max_duration =
            sanitize_duration(self.laser_max_duration, DEFAULT_LASER_MAX_DURATION)
                .max(laser_duration);
        let laser_max_stacks = self.laser_max_stacks.max(1);
        let laser_min_cooldown = if self.laser_min_cooldown.is_finite() && self.laser_min_cooldown > 0.02
        {
            self.laser_min_cooldown
        } else {
            DEFAULT_LASER_MIN_COOLDOWN
        };
        let laser_base_cooldown =
            if self.laser_base_cooldown.is_finite() && self.laser_base_cooldown >= laser_min_cooldown
            {
                self.laser_base_cooldown
            } else {
                DEFAULT_LASER_BASE_COOLDOWN.max(laser_min_cooldown)
            };
        let laser_cooldown_step_reduction = sanitize_non_negative(
            self.laser_cooldown_step_reduction,
            DEFAULT_LASER_COOLDOWN_STEP_REDUCTION,
        );
        let laser_speed = if self.laser_speed.is_finite() && self.laser_speed >= MIN_LASER_SPEED {
            self.laser_speed
        } else {
            DEFAULT_LASER_SPEED
        };
        let laser_bolt_width =
            if self.laser_bolt_width.is_finite() && self.laser_bolt_width >= MIN_LASER_DIM {
                self.laser_bolt_width
            } else {
                DEFAULT_LASER_BOLT_WIDTH
            };
        let laser_bolt_height =
            if self.laser_bolt_height.is_finite() && self.laser_bolt_height >= MIN_LASER_DIM {
                self.laser_bolt_height
            } else {
                DEFAULT_LASER_BOLT_HEIGHT
            };

        let score_boost_duration =
            sanitize_duration(self.score_boost_duration, DEFAULT_SCORE_BOOST_DURATION);
        let score_boost_stack_extension = sanitize_non_negative(
            self.score_boost_stack_extension,
            DEFAULT_SCORE_BOOST_STACK_EXTENSION,
        );
        let score_boost_max_duration =
            sanitize_duration(self.score_boost_max_duration, DEFAULT_SCORE_BOOST_MAX_DURATION)
                .max(score_boost_duration);
        let score_boost_max_stacks = self.score_boost_max_stacks.max(1);

        let max_active_balls = self.max_active_balls.max(1);
        let multiball_spread_angle_deg = if self.multiball_spread_angle_deg.is_finite()
            && self.multiball_spread_angle_deg >= MIN_MULTIBALL_SPREAD_DEG
        {
            self.multiball_spread_angle_deg
                .clamp(MIN_MULTIBALL_SPREAD_DEG, MAX_MULTIBALL_SPREAD_DEG)
        } else {
            DEFAULT_MULTIBALL_SPREAD_ANGLE_DEG
        };

        Self {
            oversized_duration,
            oversized_stack_extension,
            oversized_max_duration,
            oversized_max_stacks,
            oversized_base_width_multiplier,
            oversized_per_stack_width_bonus,
            max_paddle_playfield_ratio,
            laser_duration,
            laser_stack_extension,
            laser_max_duration,
            laser_max_stacks,
            laser_base_cooldown,
            laser_cooldown_step_reduction,
            laser_min_cooldown,
            laser_speed,
            laser_bolt_width,
            laser_bolt_height,
            max_active_lasers: self.max_active_lasers,
            bonus_score_instant_points: self.bonus_score_instant_points,
            score_boost_duration,
            score_boost_stack_extension,
            score_boost_max_duration,
            score_boost_max_stacks,
            multiball_spawn_count: self.multiball_spawn_count,
            max_active_balls,
            multiball_spread_angle_deg,
            integrity_repair_amount: self.integrity_repair_amount,
            integrity_full_bonus_points: self.integrity_full_bonus_points,
        }
    }

    /// Computes the laser fire cooldown (seconds) for the given `LASER [EXT]` stack tier.
    pub fn laser_cooldown_for_stacks(&self, stacks: u8) -> f32 {
        let cfg = self.sanitized();
        let clamped_stacks = stacks.clamp(1, cfg.laser_max_stacks);
        let reduction = cfg.laser_cooldown_step_reduction * (clamped_stacks - 1) as f32;
        (cfg.laser_base_cooldown - reduction).max(cfg.laser_min_cooldown)
    }

    /// Computes the active bonus score multiplier (`1` when inactive, `2` at stack 1, `3` at stack 2, etc.).
    pub fn score_bonus_multiplier_for_stacks(&self, stacks: u8) -> u32 {
        if stacks == 0 {
            1
        } else {
            let max_stacks = self.score_boost_max_stacks.max(1);
            1 + stacks.min(max_stacks) as u32
        }
    }

    /// Returns the `(base_duration, stack_extension, max_duration, max_stacks)` tuple
    /// for a timed [`PowerUpKind`], or `None` for instant-only power-ups.
    pub fn timed_module_params(&self, kind: PowerUpKind) -> Option<(f32, f32, f32, u8)> {
        let cfg = self.sanitized();
        match kind {
            PowerUpKind::OversizedBeam => Some((
                cfg.oversized_duration,
                cfg.oversized_stack_extension,
                cfg.oversized_max_duration,
                cfg.oversized_max_stacks,
            )),
            PowerUpKind::LaserExt => Some((
                cfg.laser_duration,
                cfg.laser_stack_extension,
                cfg.laser_max_duration,
                cfg.laser_max_stacks,
            )),
            PowerUpKind::BonusScore => Some((
                cfg.score_boost_duration,
                cfg.score_boost_stack_extension,
                cfg.score_boost_max_duration,
                cfg.score_boost_max_stacks,
            )),
            PowerUpKind::MultiBall | PowerUpKind::IntegrityRepair => None,
        }
    }
}

impl Default for ModuleEffectsConfig {
    fn default() -> Self {
        Self {
            oversized_duration: DEFAULT_OVERSIZED_DURATION,
            oversized_stack_extension: DEFAULT_OVERSIZED_STACK_EXTENSION,
            oversized_max_duration: DEFAULT_OVERSIZED_MAX_DURATION,
            oversized_max_stacks: DEFAULT_OVERSIZED_MAX_STACKS,
            oversized_base_width_multiplier: DEFAULT_OVERSIZED_BASE_WIDTH_MULTIPLIER,
            oversized_per_stack_width_bonus: DEFAULT_OVERSIZED_PER_STACK_WIDTH_BONUS,
            max_paddle_playfield_ratio: DEFAULT_MAX_PADDLE_PLAYFIELD_RATIO,
            laser_duration: DEFAULT_LASER_DURATION,
            laser_stack_extension: DEFAULT_LASER_STACK_EXTENSION,
            laser_max_duration: DEFAULT_LASER_MAX_DURATION,
            laser_max_stacks: DEFAULT_LASER_MAX_STACKS,
            laser_base_cooldown: DEFAULT_LASER_BASE_COOLDOWN,
            laser_cooldown_step_reduction: DEFAULT_LASER_COOLDOWN_STEP_REDUCTION,
            laser_min_cooldown: DEFAULT_LASER_MIN_COOLDOWN,
            laser_speed: DEFAULT_LASER_SPEED,
            laser_bolt_width: DEFAULT_LASER_BOLT_WIDTH,
            laser_bolt_height: DEFAULT_LASER_BOLT_HEIGHT,
            max_active_lasers: DEFAULT_MAX_ACTIVE_LASERS,
            bonus_score_instant_points: DEFAULT_BONUS_SCORE_INSTANT_POINTS,
            score_boost_duration: DEFAULT_SCORE_BOOST_DURATION,
            score_boost_stack_extension: DEFAULT_SCORE_BOOST_STACK_EXTENSION,
            score_boost_max_duration: DEFAULT_SCORE_BOOST_MAX_DURATION,
            score_boost_max_stacks: DEFAULT_SCORE_BOOST_MAX_STACKS,
            multiball_spawn_count: DEFAULT_MULTIBALL_SPAWN_COUNT,
            max_active_balls: DEFAULT_MAX_ACTIVE_BALLS,
            multiball_spread_angle_deg: DEFAULT_MULTIBALL_SPREAD_ANGLE_DEG,
            integrity_repair_amount: DEFAULT_INTEGRITY_REPAIR_AMOUNT,
            integrity_full_bonus_points: DEFAULT_INTEGRITY_FULL_BONUS_POINTS,
        }
    }
}

/// Structured result produced when a collected power-up applies its gameplay effect.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PowerUpEffectOutcome {
    /// Activated or stacked `OVERSIZED [BEAM]`, widening the paddle.
    OversizedBeam {
        stacks: u8,
        remaining_seconds: f32,
        paddle_width: f32,
    },
    /// Activated or stacked `LASER [EXT]` paddle blasters.
    LaserExt {
        stacks: u8,
        remaining_seconds: f32,
        fire_cooldown_seconds: f32,
        bolts_per_volley: usize,
    },
    /// Awarded instant bonus score and activated/stacked the timed score multiplier module.
    BonusScore {
        award: ScoreAward,
        stacks: u8,
        remaining_seconds: f32,
        bonus_multiplier: u32,
    },
    /// Spawned additional angled free balls into the playfield (capped at `max_active_balls`).
    MultiBall {
        spawned_balls: usize,
        total_balls: usize,
    },
    /// Restored System Integrity or awarded overflow bonus points when already at max integrity.
    IntegrityRepair {
        repaired_amount: u8,
        current_integrity: u8,
        overflow_award: Option<ScoreAward>,
    },
}

/// Record of a single laser bolt impacting a brick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaserBrickHit {
    pub brick_index: usize,
    pub brick_kind: BrickKind,
    pub outcome: BrickHitOutcome,
}

/// Aggregate events produced while stepping all active laser bolts for one fixed tick.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaserStepEvents {
    pub brick_hits: Vec<LaserBrickHit>,
    pub wall_despawns: u32,
}

impl LaserStepEvents {
    pub fn clear(&mut self) {
        self.brick_hits.clear();
        self.wall_despawns = 0;
    }

    pub fn is_empty(&self) -> bool {
        self.brick_hits.is_empty() && self.wall_despawns == 0
    }
}

/// Computes the target paddle width for `base_width` given the active `OVERSIZED [BEAM]` stack count,
/// clamped safely within `playfield`'s interior width.
pub fn compute_effective_paddle_width(
    base_width: f32,
    oversized_stacks: u8,
    playfield: &PlayfieldBounds,
    config: &ModuleEffectsConfig,
) -> f32 {
    let playfield_w = playfield.area.width.max(1.0);
    let safe_base = if base_width.is_finite() && base_width > 0.0 {
        base_width.min(playfield_w)
    } else {
        1.0
    };
    if oversized_stacks == 0 {
        return safe_base;
    }

    let cfg = config.sanitized();
    let clamped_stacks = oversized_stacks.min(cfg.oversized_max_stacks);
    let multiplier = cfg.oversized_base_width_multiplier
        + cfg.oversized_per_stack_width_bonus * (clamped_stacks - 1) as f32;
    let max_width = (playfield_w * cfg.max_paddle_playfield_ratio)
        .max(safe_base)
        .min(playfield_w);

    (safe_base * multiplier).clamp(safe_base, max_width)
}

/// Computes the horizontal X coordinates of paddle-mounted `LASER [EXT]` emitters.
///
/// - Stacks 1..=2 mount twin wing blasters near the left and right edges of the paddle.
/// - Stack 3+ adds a central blaster barrel for a triple-bolt volley.
pub fn laser_emitter_xs(paddle_bounds: &Rect, laser_stacks: u8) -> Vec<f32> {
    if laser_stacks == 0 || !paddle_bounds.width.is_finite() || paddle_bounds.width <= 0.0 {
        return Vec::new();
    }

    let inset = (paddle_bounds.width * 0.12)
        .clamp(10.0, 24.0)
        .min(paddle_bounds.width * 0.4);
    let left_x = paddle_bounds.left() + inset;
    let right_x = paddle_bounds.right() - inset;

    if laser_stacks >= 3 && paddle_bounds.width >= 36.0 {
        vec![left_x, paddle_bounds.center().x, right_x]
    } else if (right_x - left_x).abs() <= 1.0 {
        vec![paddle_bounds.center().x]
    } else {
        vec![left_x, right_x]
    }
}

/// Spawns one `LASER [EXT]` volley from the paddle's mounted emitters, respecting
/// `config.max_active_lasers` and clamping bolt X coordinates cleanly inside `playfield`.
pub fn spawn_laser_volley(
    paddle_bounds: &Rect,
    laser_stacks: u8,
    playfield: &PlayfieldBounds,
    existing_laser_count: usize,
    config: &ModuleEffectsConfig,
) -> Vec<LaserBolt> {
    if laser_stacks == 0 {
        return Vec::new();
    }
    let cfg = config.sanitized();
    let available = cfg.max_active_lasers.saturating_sub(existing_laser_count);
    if available == 0 {
        return Vec::new();
    }

    let emitters = laser_emitter_xs(paddle_bounds, laser_stacks);
    let bolt_y = (paddle_bounds.top() - cfg.laser_bolt_height).max(playfield.top() + 1.0);
    let mut bolts = Vec::with_capacity(emitters.len().min(available));

    for emitter_x in emitters.into_iter().take(available) {
        let clamped_x = playfield.clamp_horizontal_x(
            emitter_x - cfg.laser_bolt_width * 0.5,
            cfg.laser_bolt_width,
        );
        bolts.push(LaserBolt {
            bounds: Rect::new(clamped_x, bolt_y, cfg.laser_bolt_width, cfg.laser_bolt_height),
            velocity_y: -cfg.laser_speed,
        });
    }

    bolts
}

/// Advances all active laser bolts by `dt` seconds with swept vertical brick collision detection.
///
/// - Fast bolts cannot tunnel through thin bricks.
/// - When an upward bolt sweeps through multiple stacked bricks in one tick, it strikes the
///   lowest (closest) solid brick first and terminates immediately without piercing through.
/// - Indestructible bricks (`SteelGrate`) absorb/deflect laser bolts without taking damage.
/// - Bolts reaching the solid top wall despawn cleanly.
pub fn step_lasers_with_bricks(
    lasers: &mut Vec<LaserBolt>,
    dt: f32,
    playfield: &PlayfieldBounds,
    bricks: &mut [Brick],
) -> LaserStepEvents {
    let mut events = LaserStepEvents::default();
    if !dt.is_finite() || dt <= 0.0 || lasers.is_empty() {
        return events;
    }

    lasers.retain_mut(|laser| {
        if !laser.bounds.x.is_finite()
            || !laser.bounds.y.is_finite()
            || !laser.bounds.width.is_finite()
            || !laser.bounds.height.is_finite()
            || laser.bounds.width <= 0.0
            || laser.bounds.height <= 0.0
            || !laser.velocity_y.is_finite()
            || laser.velocity_y.abs() <= f32::EPSILON
        {
            events.wall_despawns = events.wall_despawns.saturating_add(1);
            return false;
        }

        let prev_bounds = laser.bounds;
        laser.bounds.y += laser.velocity_y * dt;

        let swept_top = prev_bounds.top().min(laser.bounds.top());
        let swept_bottom = prev_bounds.bottom().max(laser.bounds.bottom());
        let swept = Rect::new(
            laser.bounds.x,
            swept_top,
            laser.bounds.width,
            swept_bottom - swept_top,
        );

        let moving_up = laser.velocity_y < 0.0;
        let mut best_hit: Option<(usize, f32)> = None;

        for (idx, brick) in bricks.iter().enumerate() {
            if !brick.is_alive() || !swept.intersects(&brick.bounds) {
                continue;
            }
            let edge_y = if moving_up {
                brick.bounds.bottom()
            } else {
                brick.bounds.top()
            };
            let is_closer = match best_hit {
                None => true,
                Some((_, best_edge)) => {
                    if moving_up {
                        edge_y > best_edge
                    } else {
                        edge_y < best_edge
                    }
                }
            };
            if is_closer {
                best_hit = Some((idx, edge_y));
            }
        }

        if let Some((brick_index, _)) = best_hit {
            let brick_kind = bricks[brick_index].kind;
            let outcome = bricks[brick_index].hit();
            events.brick_hits.push(LaserBrickHit {
                brick_index,
                brick_kind,
                outcome,
            });
            return false;
        }

        if laser.bounds.top() <= playfield.top() || playfield.is_rect_in_miss_zone(&laser.bounds) {
            events.wall_despawns = events.wall_despawns.saturating_add(1);
            return false;
        }

        true
    });

    events
}

/// Spawns additional angled free balls into `balls` for the `MultiBall` power-up,
/// respecting `config.max_active_balls`, playfield wall containment, speed bounds,
/// and anti-flat-angle invariants.
///
/// Returns the exact number of newly spawned balls.
pub fn spawn_multiball_clones(
    balls: &mut Vec<Ball>,
    paddle: &Paddle,
    playfield: &PlayfieldBounds,
    ball_physics: &BallPhysicsConfig,
    config: &ModuleEffectsConfig,
) -> usize {
    let cfg = config.sanitized();
    let capacity_remaining = cfg.max_active_balls.saturating_sub(balls.len());
    let spawn_count = cfg.multiball_spawn_count.min(capacity_remaining);
    if spawn_count == 0 {
        return 0;
    }

    let reference = balls
        .iter()
        .find(|b| {
            !b.attached_to_paddle
                && b.position.is_finite()
                && b.velocity.is_finite()
                && b.velocity.length() > f32::EPSILON
        })
        .copied();

    let (radius, raw_origin, mut base_velocity) = match reference {
        Some(ball) => {
            let r = if ball.radius.is_finite() && ball.radius > 0.0 {
                ball.radius
            } else {
                DEFAULT_BALL_RADIUS
            };
            (r, ball.position, ball.velocity)
        }
        None => {
            let r = DEFAULT_BALL_RADIUS;
            let origin = Vec2::new(paddle.center_x(), paddle.bounds.top() - r - 2.0);
            let vel = compute_serve_velocity(paddle.velocity_x, paddle.speed, ball_physics);
            (r, origin, vel)
        }
    };

    let min_y = playfield.top() + radius + 2.0;
    let max_y = (playfield.miss_line_y() - radius - 24.0).max(min_y);
    let safe_origin = Vec2::new(
        playfield.clamp_horizontal_center(raw_origin.x, radius * 2.0),
        raw_origin.y.clamp(min_y, max_y),
    );

    // If cloning near the floor while heading downward, redirect clones upward so they stay playable.
    if safe_origin.y > playfield.miss_line_y() - MULTIBALL_FLOOR_SAFETY_MARGIN
        && base_velocity.y > 0.0
    {
        base_velocity.y = -base_velocity.y.abs();
    }
    base_velocity = clamp_ball_speed(base_velocity, ball_physics);

    let mut spawned = 0;
    for i in 0..spawn_count {
        let ring = (i / 2 + 1) as f32;
        let sign = if i % 2 == 0 { -1.0 } else { 1.0 };
        let angle_rad = (sign * ring * cfg.multiball_spread_angle_deg).to_radians();
        let (sin_a, cos_a) = angle_rad.sin_cos();

        let rotated = Vec2::new(
            base_velocity.x * cos_a - base_velocity.y * sin_a,
            base_velocity.x * sin_a + base_velocity.y * cos_a,
        );
        let (adjusted_vel, _) = enforce_min_vertical_velocity(rotated, ball_physics);
        let safe_vel = clamp_ball_speed(adjusted_vel, ball_physics);

        let mut clone = Ball::free(safe_origin, safe_vel);
        clone.radius = radius;
        balls.push(clone);
        spawned += 1;
    }

    spawned
}

fn sanitize_duration(value: f32, fallback: f32) -> f32 {
    if value.is_finite() && value >= MIN_DURATION_SECONDS {
        value
    } else {
        fallback
    }
}

fn sanitize_non_negative(value: f32, fallback: f32) -> f32 {
    if value.is_finite() && value >= 0.0 {
        value
    } else {
        fallback
    }
}
