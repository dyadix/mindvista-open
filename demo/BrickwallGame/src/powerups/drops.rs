//! Pure, deterministic power-up drop spawning, falling motion, and paddle collection.
//!
//! Kept 100% decoupled from Macroquad rendering and external RNG crates so drop rates,
//! weighted selection, falling kinematics, wall containment, miss-zone despawning,
//! and swept paddle collection can be unit-tested deterministically across platforms.

use crate::levels::BrickKind;
use crate::physics::{PlayfieldBounds, Rect, Vec2};
use crate::powerups::{FallingPowerUp, PowerUpKind};

/// Default deterministic seed (`"BRICKWAL"` in ASCII) for reproducible simulations/tests.
pub const DEFAULT_DROP_RNG_SEED: u64 = 0x4252_4943_4B57_414C;

/// Default width of a falling power-up pickup in virtual playfield units.
pub const DEFAULT_POWERUP_WIDTH: f32 = 28.0;
/// Default height of a falling power-up pickup in virtual playfield units.
pub const DEFAULT_POWERUP_HEIGHT: f32 = 28.0;
/// Default downward fall speed of a newly spawned power-up in virtual units per second.
pub const DEFAULT_POWERUP_FALL_SPEED: f32 = 165.0;
/// Default downward acceleration (`0.0` = steady arcade descent).
pub const DEFAULT_POWERUP_GRAVITY: f32 = 0.0;
/// Default terminal fall speed when gravity is enabled, in virtual units per second.
pub const DEFAULT_POWERUP_MAX_FALL_SPEED: f32 = 280.0;
/// Default cap on simultaneous falling power-ups in the playfield.
pub const DEFAULT_MAX_CONCURRENT_POWERUPS: usize = 6;

const MIN_PICKUP_DIMENSION: f32 = 4.0;
const MIN_FALL_SPEED: f32 = 1.0;

/// Zero-dependency deterministic 64-bit SplitMix64 PRNG used for power-up drop rolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DropRng {
    state: u64,
}

impl DropRng {
    /// Creates a new deterministic RNG from `seed`.
    ///
    /// A seed of `0` is mixed with a non-zero constant so the sequence is never degenerate.
    pub const fn new(seed: u64) -> Self {
        let mixed = if seed == 0 {
            DEFAULT_DROP_RNG_SEED
        } else {
            seed
        };
        Self { state: mixed }
    }

    /// Returns the next uniformly distributed 64-bit pseudo-random integer.
    pub const fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Returns a uniform floating-point sample in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        // Use the top 24 bits for exact IEEE-754 f32 mantissa precision in [0.0, 1.0).
        const SCALE: f32 = 1.0 / ((1u32 << 24) as f32);
        let bits = (self.next_u64() >> 40) as u32;
        (bits as f32) * SCALE
    }

    /// Returns an unbiased pseudo-random integer in `0..bound` (or `0` if `bound <= 1`).
    pub fn next_u32_below(&mut self, bound: u32) -> u32 {
        if bound <= 1 {
            return 0;
        }
        let bound_u64 = bound as u64;
        let threshold = (u64::MAX - bound_u64 + 1) % bound_u64;
        loop {
            let sample = self.next_u64();
            if sample >= threshold {
                return (sample % bound_u64) as u32;
            }
        }
    }
}

impl Default for DropRng {
    fn default() -> Self {
        Self::new(DEFAULT_DROP_RNG_SEED)
    }
}

/// Relative spawn weights for standard arcade power-up drops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerUpDropWeights {
    pub oversized_beam: u32,
    pub laser_ext: u32,
    pub multi_ball: u32,
    pub bonus_score: u32,
    pub integrity_repair: u32,
}

impl PowerUpDropWeights {
    /// Returns the configured relative weight for `kind`.
    pub const fn weight_for(&self, kind: PowerUpKind) -> u32 {
        match kind {
            PowerUpKind::OversizedBeam => self.oversized_beam,
            PowerUpKind::LaserExt => self.laser_ext,
            PowerUpKind::MultiBall => self.multi_ball,
            PowerUpKind::BonusScore => self.bonus_score,
            PowerUpKind::IntegrityRepair => self.integrity_repair,
        }
    }

    /// Sum of all configured weights across every [`PowerUpKind`].
    pub const fn total_weight(&self) -> u32 {
        self.oversized_beam
            .saturating_add(self.laser_ext)
            .saturating_add(self.multi_ball)
            .saturating_add(self.bonus_score)
            .saturating_add(self.integrity_repair)
    }

    /// Deterministically maps an integer roll in `0..self.total_weight()` to a [`PowerUpKind`].
    ///
    /// Returns `None` if all weights are zero or `roll >= self.total_weight()`.
    pub const fn select_with_roll(&self, roll: u32) -> Option<PowerUpKind> {
        let total = self.total_weight();
        if total == 0 || roll >= total {
            return None;
        }

        let mut cursor = roll;
        if cursor < self.oversized_beam {
            return Some(PowerUpKind::OversizedBeam);
        }
        cursor -= self.oversized_beam;

        if cursor < self.laser_ext {
            return Some(PowerUpKind::LaserExt);
        }
        cursor -= self.laser_ext;

        if cursor < self.multi_ball {
            return Some(PowerUpKind::MultiBall);
        }
        cursor -= self.multi_ball;

        if cursor < self.bonus_score {
            return Some(PowerUpKind::BonusScore);
        }
        cursor -= self.bonus_score;

        if cursor < self.integrity_repair {
            Some(PowerUpKind::IntegrityRepair)
        } else {
            None
        }
    }

    /// Draws a weighted [`PowerUpKind`] using `rng`.
    pub fn select(&self, rng: &mut DropRng) -> Option<PowerUpKind> {
        let total = self.total_weight();
        if total == 0 {
            return None;
        }
        let roll = rng.next_u32_below(total);
        self.select_with_roll(roll)
    }
}

impl Default for PowerUpDropWeights {
    fn default() -> Self {
        Self {
            oversized_beam: PowerUpKind::OversizedBeam.default_drop_weight(),
            laser_ext: PowerUpKind::LaserExt.default_drop_weight(),
            multi_ball: PowerUpKind::MultiBall.default_drop_weight(),
            bonus_score: PowerUpKind::BonusScore.default_drop_weight(),
            integrity_repair: PowerUpKind::IntegrityRepair.default_drop_weight(),
        }
    }
}

/// Tuning parameters governing power-up drop probabilities, spawn sizing, and falling motion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PowerUpDropConfig {
    /// Multiplier applied to each brick's base `BrickKind::drop_chance()` (clamped to `[0.0, 1.0]`).
    pub drop_chance_scale: f32,
    /// Maximum number of falling power-ups allowed in the playfield simultaneously.
    pub max_concurrent_drops: usize,
    /// Initial downward fall speed in virtual units per second.
    pub fall_speed: f32,
    /// Optional downward gravity acceleration in virtual units per second squared (`>= 0.0`).
    pub gravity: f32,
    /// Maximum downward fall speed when gravity is active.
    pub max_fall_speed: f32,
    /// Pickup hitbox width and height in virtual playfield units.
    pub pickup_size: Vec2,
    /// Relative spawn weights for standard arcade power-ups.
    pub weights: PowerUpDropWeights,
}

impl PowerUpDropConfig {
    /// Returns a sanitized copy with finite, positive dimensions and speeds.
    pub fn sanitized(&self) -> Self {
        let drop_chance_scale = if self.drop_chance_scale.is_finite() && self.drop_chance_scale > 0.0
        {
            self.drop_chance_scale
        } else {
            0.0
        };
        let fall_speed = if self.fall_speed.is_finite() && self.fall_speed >= MIN_FALL_SPEED {
            self.fall_speed
        } else {
            DEFAULT_POWERUP_FALL_SPEED
        };
        let gravity = if self.gravity.is_finite() && self.gravity > 0.0 {
            self.gravity
        } else {
            0.0
        };
        let max_fall_speed = if self.max_fall_speed.is_finite() && self.max_fall_speed >= fall_speed
        {
            self.max_fall_speed
        } else {
            fall_speed.max(DEFAULT_POWERUP_MAX_FALL_SPEED)
        };
        let width = if self.pickup_size.x.is_finite() && self.pickup_size.x >= MIN_PICKUP_DIMENSION {
            self.pickup_size.x
        } else {
            DEFAULT_POWERUP_WIDTH
        };
        let height =
            if self.pickup_size.y.is_finite() && self.pickup_size.y >= MIN_PICKUP_DIMENSION {
                self.pickup_size.y
            } else {
                DEFAULT_POWERUP_HEIGHT
            };

        Self {
            drop_chance_scale,
            max_concurrent_drops: self.max_concurrent_drops,
            fall_speed,
            gravity,
            max_fall_speed,
            pickup_size: Vec2::new(width, height),
            weights: self.weights,
        }
    }

    /// Computes the effective drop probability in `[0.0, 1.0]` when a brick of `brick_kind` breaks.
    ///
    /// Indestructible bricks (`SteelGrate`) always yield `0.0`.
    pub fn effective_drop_chance(&self, brick_kind: BrickKind) -> f32 {
        if !brick_kind.is_destructible() {
            return 0.0;
        }
        let scale = if self.drop_chance_scale.is_finite() && self.drop_chance_scale > 0.0 {
            self.drop_chance_scale
        } else {
            return 0.0;
        };
        let base = brick_kind.drop_chance();
        if !base.is_finite() || base <= 0.0 {
            return 0.0;
        }
        (base * scale).clamp(0.0, 1.0)
    }
}

impl Default for PowerUpDropConfig {
    fn default() -> Self {
        Self {
            drop_chance_scale: 1.0,
            max_concurrent_drops: DEFAULT_MAX_CONCURRENT_POWERUPS,
            fall_speed: DEFAULT_POWERUP_FALL_SPEED,
            gravity: DEFAULT_POWERUP_GRAVITY,
            max_fall_speed: DEFAULT_POWERUP_MAX_FALL_SPEED,
            pickup_size: Vec2::new(DEFAULT_POWERUP_WIDTH, DEFAULT_POWERUP_HEIGHT),
            weights: PowerUpDropWeights::default(),
        }
    }
}

/// Structured event recorded when a falling power-up is caught by the player's paddle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollectedPowerUp {
    pub kind: PowerUpKind,
    pub position: Vec2,
}

/// Per-step resolution outcome for a single [`FallingPowerUp`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PowerUpStepOutcome {
    /// Pickup remains airborne inside the playfield.
    Falling,
    /// Pickup was caught by the paddle and removed from the playfield.
    Collected(CollectedPowerUp),
    /// Pickup dropped completely past the bottom miss line and despawned.
    Missed,
}

/// Aggregate events produced while stepping all falling power-ups for one fixed tick.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PowerUpStepEvents {
    pub collected: Vec<CollectedPowerUp>,
    pub missed: Vec<PowerUpKind>,
}

impl PowerUpStepEvents {
    pub fn clear(&mut self) {
        self.collected.clear();
        self.missed.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.collected.is_empty() && self.missed.is_empty()
    }
}

/// Constructs a [`FallingPowerUp`] of `kind` spawned near `target_center`, clamped cleanly
/// inside `playfield`'s solid left, right, and top walls.
pub fn spawn_powerup_at(
    kind: PowerUpKind,
    target_center: Vec2,
    playfield: &PlayfieldBounds,
    config: &PowerUpDropConfig,
) -> FallingPowerUp {
    let cfg = config.sanitized();
    let raw_center = if target_center.is_finite() {
        target_center
    } else {
        playfield.area.center()
    };

    let clamped_x = playfield.clamp_horizontal_center(raw_center.x, cfg.pickup_size.x);
    let min_y = playfield.top() + cfg.pickup_size.y * 0.5;
    let clamped_y = raw_center.y.max(min_y);

    FallingPowerUp {
        kind,
        position: Vec2::new(clamped_x, clamped_y),
        velocity: Vec2::new(0.0, cfg.fall_speed),
        size: cfg.pickup_size,
    }
}

/// Evaluates whether a destroyed brick spawns a falling power-up and, if triggered,
/// creates a playfield-clamped [`FallingPowerUp`] centered on `brick_bounds`.
///
/// Returns `None` when:
/// - `brick_kind` is indestructible (`SteelGrate`)
/// - `active_drop_count >= config.max_concurrent_drops` (or cap is `0`)
/// - effective drop chance is `0.0` or all power-up weights are `0`
/// - the deterministic probability roll does not trigger a drop
pub fn try_spawn_powerup_from_brick(
    brick_kind: BrickKind,
    brick_bounds: Rect,
    playfield: &PlayfieldBounds,
    active_drop_count: usize,
    config: &PowerUpDropConfig,
    rng: &mut DropRng,
) -> Option<FallingPowerUp> {
    if !brick_kind.is_destructible() {
        return None;
    }
    if config.max_concurrent_drops == 0 || active_drop_count >= config.max_concurrent_drops {
        return None;
    }
    if config.weights.total_weight() == 0 {
        return None;
    }

    let chance = config.effective_drop_chance(brick_kind);
    if chance <= 0.0 {
        return None;
    }

    let roll = rng.next_f32();
    if roll >= chance {
        return None;
    }

    let kind = config.weights.select(rng)?;
    Some(spawn_powerup_at(kind, brick_bounds.center(), playfield, config))
}

/// Advances a single [`FallingPowerUp`] by `dt` seconds, keeping it horizontally contained
/// between the left and right playfield walls, detecting swept/AABB collection against
/// `paddle_bounds`, and despawning it once it drops past the bottom miss line.
pub fn step_falling_powerup(
    pickup: &mut FallingPowerUp,
    dt: f32,
    playfield: &PlayfieldBounds,
    paddle_bounds: &Rect,
    config: &PowerUpDropConfig,
) -> PowerUpStepOutcome {
    if !dt.is_finite() || dt <= 0.0 {
        return PowerUpStepOutcome::Falling;
    }
    if !pickup.position.is_finite()
        || !pickup.velocity.is_finite()
        || !pickup.size.is_finite()
        || pickup.size.x <= 0.0
        || pickup.size.y <= 0.0
    {
        return PowerUpStepOutcome::Missed;
    }

    let cfg = config.sanitized();
    let prev_bounds = pickup.bounds();

    if cfg.gravity > 0.0 {
        pickup.velocity.y = (pickup.velocity.y + cfg.gravity * dt).min(cfg.max_fall_speed);
    }

    pickup.position.x += pickup.velocity.x * dt;
    pickup.position.y += pickup.velocity.y * dt;

    // Keep falling pickups strictly inside the solid left, right, and top playfield walls.
    let half_w = pickup.size.x * 0.5;
    let half_h = pickup.size.y * 0.5;
    let min_x = playfield.left() + half_w;
    let max_x = playfield.right() - half_w;
    if min_x > max_x {
        pickup.position.x = playfield.area.center().x;
        pickup.velocity.x = 0.0;
    } else if pickup.position.x < min_x {
        pickup.position.x = min_x;
        pickup.velocity.x = pickup.velocity.x.abs();
    } else if pickup.position.x > max_x {
        pickup.position.x = max_x;
        pickup.velocity.x = -pickup.velocity.x.abs();
    }

    let min_y = playfield.top() + half_h;
    if pickup.position.y < min_y {
        pickup.position.y = min_y;
        pickup.velocity.y = pickup.velocity.y.abs();
    }

    let curr_bounds = pickup.bounds();

    // Swept bounding hull over the step prevents fast drops from tunneling through a thin paddle.
    let swept_left = prev_bounds.left().min(curr_bounds.left());
    let swept_right = prev_bounds.right().max(curr_bounds.right());
    let swept_top = prev_bounds.top().min(curr_bounds.top());
    let swept_bottom = prev_bounds.bottom().max(curr_bounds.bottom());
    let swept_bounds = Rect::new(
        swept_left,
        swept_top,
        swept_right - swept_left,
        swept_bottom - swept_top,
    );

    if swept_bounds.intersects(paddle_bounds) {
        return PowerUpStepOutcome::Collected(CollectedPowerUp {
            kind: pickup.kind,
            position: pickup.position,
        });
    }

    if playfield.is_rect_in_miss_zone(&curr_bounds) {
        return PowerUpStepOutcome::Missed;
    }

    PowerUpStepOutcome::Falling
}

/// Advances all falling power-ups in `pickups` for one fixed step, removing collected and
/// missed pickups while preserving the relative order of remaining airborne pickups.
pub fn step_falling_powerups(
    pickups: &mut Vec<FallingPowerUp>,
    dt: f32,
    playfield: &PlayfieldBounds,
    paddle_bounds: &Rect,
    config: &PowerUpDropConfig,
) -> PowerUpStepEvents {
    let mut events = PowerUpStepEvents::default();
    if !dt.is_finite() || dt <= 0.0 || pickups.is_empty() {
        return events;
    }

    pickups.retain_mut(|pickup| {
        match step_falling_powerup(pickup, dt, playfield, paddle_bounds, config) {
            PowerUpStepOutcome::Falling => true,
            PowerUpStepOutcome::Collected(collected) => {
                events.collected.push(collected);
                false
            }
            PowerUpStepOutcome::Missed => {
                events.missed.push(pickup.kind);
                false
            }
        }
    });

    events
}
