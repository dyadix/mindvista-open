//! Pure, Macroquad-independent particle effects and impact feedback simulation:
//! - Brick debris chunks (tumbling angular masonry/metal shards with gravity)
//! - Impact sparks (fiery radial streak sparks, 4-point star sparkles, and glowing embers)
//! - Impact flash rings/flares on brick/paddle/wall hits
//! - Ball glow trails (per-ball trajectory ribbons with bounce vertices and post-impact heat)
//! - Floating score (`+200`, `+500`) and callout (`IMPACT // CRUSH`, module tags) popups
//! - Subtle trauma-based damped screen shake
//!
//! Kept 100% decoupled from Macroquad rendering so particle lifetimes, deterministic bursts,
//! trail tracking, popup clamping, pause freezing, and shake decay can be unit-tested headlessly.

use crate::game::ScoreAward;
use crate::levels::{BrickKind, Rgba};
use crate::physics::{PlayfieldBounds, Rect, Vec2};
use crate::powerups::{PowerUpEffectOutcome, PowerUpKind};

/// Hard cap on simultaneous brick debris chunks to keep frame time bounded under heavy MultiBall/laser action.
pub const MAX_DEBRIS_PARTICLES: usize = 220;
/// Hard cap on simultaneous spark / star / ember particles.
pub const MAX_SPARK_PARTICLES: usize = 420;
/// Hard cap on simultaneous impact flash flares.
pub const MAX_IMPACT_FLASHES: usize = 48;
/// Hard cap on simultaneous floating score / callout popups.
pub const MAX_FLOATING_POPUPS: usize = 32;
/// Maximum trail samples retained per ball.
pub const MAX_BALL_TRAIL_SAMPLES: usize = 22;
/// Maximum age (seconds) of a ball glow trail sample before fading completely.
pub const BALL_TRAIL_MAX_AGE: f32 = 0.24;
/// Minimum travel distance (virtual units) between consecutive steady-state ball trail samples.
pub const BALL_TRAIL_MIN_SAMPLE_DIST: f32 = 4.5;
/// Maximum horizontal screen shake displacement in canonical virtual units (subtle, non-disorienting).
pub const DEFAULT_SHAKE_MAX_OFFSET_X: f32 = 5.5;
/// Maximum vertical screen shake displacement in canonical virtual units.
pub const DEFAULT_SHAKE_MAX_OFFSET_Y: f32 = 4.5;
/// Linear trauma decay rate per second (`trauma` decays from `1.0` to `0.0` in ~0.4s).
pub const DEFAULT_SHAKE_DECAY_RATE: f32 = 2.5;
/// Minimum cooldown (seconds) between `IMPACT // CRUSH` banner popups to prevent overlapping spam.
pub const CRUSH_CALLOUT_COOLDOWN_SECONDS: f32 = 0.35;
/// Combo multiplier threshold at which destroying a brick triggers an `IMPACT // CRUSH` callout.
pub const CRUSH_COMBO_THRESHOLD: u32 = 3;
/// Default deterministic PRNG seed for particle spread and debris geometry.
pub const DEFAULT_EFFECTS_RNG_SEED: u64 = 0x5EED_B12C_CAFE_0027;

const AMBER_CORE: Rgba = Rgba::rgb(1.0, 0.96, 0.80);
const AMBER_GLOW: Rgba = Rgba::rgb(0.99, 0.64, 0.18);
const AMBER_DEEP: Rgba = Rgba::rgb(0.95, 0.42, 0.10);
const SPARK_WHITE: Rgba = Rgba::rgb(1.0, 0.98, 0.92);
const STEEL_SPARK_GLOW: Rgba = Rgba::rgb(0.88, 0.92, 0.98);
const MISS_RED_CORE: Rgba = Rgba::rgb(1.0, 0.78, 0.54);
const MISS_RED_GLOW: Rgba = Rgba::rgb(0.96, 0.28, 0.16);
const SCORE_POPUP_COLOR: Rgba = Rgba::rgb(1.0, 0.90, 0.62);
const HIGH_SCORE_POPUP_COLOR: Rgba = Rgba::rgb(1.0, 0.96, 0.78);
const CRUSH_POPUP_COLOR: Rgba = Rgba::rgb(1.0, 0.76, 0.30);

/// Deterministic xorshift64* PRNG dedicated to visual effects (never perturbs gameplay RNG).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectsRng {
    state: u64,
}

impl EffectsRng {
    pub const fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                DEFAULT_EFFECTS_RNG_SEED
            } else {
                seed
            },
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Returns a uniform float in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        let bits = (self.next_u64() >> 40) as u32;
        (bits as f32) / ((1u32 << 24) as f32)
    }

    /// Returns a uniform float in `[min, max]`.
    pub fn range(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.next_f32()
    }
}

impl Default for EffectsRng {
    fn default() -> Self {
        Self::new(DEFAULT_EFFECTS_RNG_SEED)
    }
}

/// Tumbling angular brick chunk spawned when a brick fractures or shatters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DebrisParticle {
    pub position: Vec2,
    pub velocity: Vec2,
    pub gravity: f32,
    pub rotation: f32,
    pub angular_velocity: f32,
    /// Approximate half-width and half-height of the irregular masonry chunk.
    pub size: Vec2,
    /// Deterministic polygon profile selector (`0..4`) for irregular jagged silhouettes.
    pub shape_variant: u8,
    pub fill: Rgba,
    pub highlight: Rgba,
    pub border: Rgba,
    pub age: f32,
    pub lifetime: f32,
}

impl DebrisParticle {
    /// Normalized lifetime progress in `[0.0, 1.0]`.
    pub fn progress(&self) -> f32 {
        if self.lifetime <= f32::EPSILON {
            1.0
        } else {
            (self.age / self.lifetime).clamp(0.0, 1.0)
        }
    }

    /// Smooth fade-out opacity (holds solid for the first 55% of life, then fades out cleanly).
    pub fn alpha(&self) -> f32 {
        let t = self.progress();
        if t < 0.55 {
            1.0
        } else {
            (1.0 - (t - 0.55) / 0.45).clamp(0.0, 1.0)
        }
    }

    /// Returns `true` while the particle is still alive.
    pub fn is_alive(&self) -> bool {
        self.age < self.lifetime
    }
}

/// Visual archetype of a spark/glow particle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SparkKind {
    /// Fast fiery streak line aligned along its travel vector (brick explosions, paddle sparks).
    Streak,
    /// Crisp 4-point twinkling star sparkle (matching `Screenshot.jpeg` impact bursts).
    Star,
    /// Soft glowing circular ember or hot dust mote trailing behind impacts and the ball.
    Ember,
}

/// Glowing spark streak, twinkling 4-point star, or ember particle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SparkParticle {
    pub kind: SparkKind,
    pub position: Vec2,
    pub prev_position: Vec2,
    pub velocity: Vec2,
    pub drag: f32,
    pub gravity: f32,
    pub size: f32,
    pub rotation: f32,
    pub core_color: Rgba,
    pub glow_color: Rgba,
    pub age: f32,
    pub lifetime: f32,
}

impl SparkParticle {
    pub fn progress(&self) -> f32 {
        if self.lifetime <= f32::EPSILON {
            1.0
        } else {
            (self.age / self.lifetime).clamp(0.0, 1.0)
        }
    }

    pub fn alpha(&self) -> f32 {
        let remaining = (1.0 - self.progress()).clamp(0.0, 1.0);
        remaining * remaining
    }

    pub fn is_alive(&self) -> bool {
        self.age < self.lifetime
    }
}

/// Short-lived bright radial flare / shockwave ring at an impact point (brick break, paddle bounce, wall hit).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImpactFlash {
    pub position: Vec2,
    pub start_radius: f32,
    pub end_radius: f32,
    pub color: Rgba,
    pub ring_only: bool,
    pub age: f32,
    pub lifetime: f32,
}

impl ImpactFlash {
    pub fn progress(&self) -> f32 {
        if self.lifetime <= f32::EPSILON {
            1.0
        } else {
            (self.age / self.lifetime).clamp(0.0, 1.0)
        }
    }

    pub fn current_radius(&self) -> f32 {
        let t = self.progress();
        let eased = 1.0 - (1.0 - t) * (1.0 - t);
        self.start_radius + (self.end_radius - self.start_radius) * eased
    }

    pub fn alpha(&self) -> f32 {
        let rem = (1.0 - self.progress()).clamp(0.0, 1.0);
        rem * rem
    }

    pub fn is_alive(&self) -> bool {
        self.age < self.lifetime
    }
}

/// Single vertex along a ball's glowing comet trail.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BallTrailSample {
    pub position: Vec2,
    pub radius: f32,
    pub age: f32,
    pub max_age: f32,
    /// Energy boost (`1.0` nominal, up to `1.8` right after a bounce/impact for hotter glow).
    pub heat: f32,
}

impl BallTrailSample {
    /// Remaining intensity factor in `[0.0, 1.0]` (`1.0` at birth, `0.0` at expiration).
    pub fn life_ratio(&self) -> f32 {
        if self.max_age <= f32::EPSILON {
            0.0
        } else {
            (1.0 - self.age / self.max_age).clamp(0.0, 1.0)
        }
    }
}

/// Ordered glow trail associated with a single free ball (oldest -> newest).
#[derive(Debug, Clone, PartialEq)]
pub struct BallTrail {
    pub samples: Vec<BallTrailSample>,
    pub last_position: Vec2,
    pub heat: f32,
    pub ember_accumulator: f32,
    pub active_this_step: bool,
}

impl BallTrail {
    fn new(start_pos: Vec2, radius: f32, heat: f32) -> Self {
        let mut samples = Vec::with_capacity(MAX_BALL_TRAIL_SAMPLES);
        samples.push(BallTrailSample {
            position: start_pos,
            radius,
            age: 0.0,
            max_age: BALL_TRAIL_MAX_AGE,
            heat,
        });
        Self {
            samples,
            last_position: start_pos,
            heat,
            ember_accumulator: 0.0,
            active_this_step: true,
        }
    }

    fn push_sample(&mut self, position: Vec2, radius: f32, heat: f32) {
        if !position.is_finite() {
            return;
        }
        self.samples.push(BallTrailSample {
            position,
            radius,
            age: 0.0,
            max_age: BALL_TRAIL_MAX_AGE,
            heat,
        });
        if self.samples.len() > MAX_BALL_TRAIL_SAMPLES {
            let excess = self.samples.len() - MAX_BALL_TRAIL_SAMPLES;
            self.samples.drain(0..excess);
        }
        self.last_position = position;
    }
}

/// Visual styling category for a floating playfield popup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PopupKind {
    /// Numeric score reward (`+100`, `+200`, `+500`, `+1,200`).
    Score,
    /// Stylized industrial impact banner (`IMPACT //` + `CRUSH`).
    ImpactCrush,
    /// Compact power-up activation callout (`LASER [EXT]`, `OVERSIZED [BEAM]`, etc.).
    ModuleTag,
}

/// Floating playfield text popup with smooth upward rise, punch-in scale, and fade-out.
#[derive(Debug, Clone, PartialEq)]
pub struct FloatingPopup {
    pub kind: PopupKind,
    pub primary_text: String,
    pub secondary_text: Option<String>,
    pub position: Vec2,
    pub velocity: Vec2,
    pub color: Rgba,
    pub accent_color: Rgba,
    pub base_font_size: f32,
    /// Subtle tilt in radians (non-zero for stylized `IMPACT // CRUSH` stamps).
    pub tilt_rad: f32,
    pub age: f32,
    pub lifetime: f32,
}

impl FloatingPopup {
    pub fn progress(&self) -> f32 {
        if self.lifetime <= f32::EPSILON {
            1.0
        } else {
            (self.age / self.lifetime).clamp(0.0, 1.0)
        }
    }

    /// Punch-in scale multiplier (`1.26 -> 1.0` over the initial 18% of lifetime).
    pub fn scale(&self) -> f32 {
        let t = self.progress();
        if t < 0.18 {
            let k = t / 0.18;
            let eased = 1.0 - (1.0 - k) * (1.0 - k);
            1.26 - 0.26 * eased
        } else {
            1.0
        }
    }

    /// Crisp hold-then-fade alpha curve (full opacity through 62% of life, smooth fade afterwards).
    pub fn alpha(&self) -> f32 {
        let t = self.progress();
        if t < 0.08 {
            (t / 0.08).clamp(0.0, 1.0)
        } else if t < 0.62 {
            1.0
        } else {
            (1.0 - (t - 0.62) / 0.38).clamp(0.0, 1.0)
        }
    }

    pub fn is_alive(&self) -> bool {
        self.age < self.lifetime
    }
}

/// Subtle trauma-based screen shake controller with quadratic intensity curve (`trauma^2`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenShake {
    /// Current trauma level in `[0.0, 1.0]`.
    pub trauma: f32,
    /// Maximum horizontal displacement in canonical virtual units.
    pub max_offset_x: f32,
    /// Maximum vertical displacement in canonical virtual units.
    pub max_offset_y: f32,
    /// Linear trauma decay rate per second.
    pub decay_rate: f32,
    /// Accumulated shake phase clock (seconds) driving smooth deterministic oscillation.
    pub clock: f32,
    /// Current damped camera displacement offset in canonical virtual units.
    pub offset: Vec2,
}

impl ScreenShake {
    pub fn new(max_offset_x: f32, max_offset_y: f32, decay_rate: f32) -> Self {
        Self {
            trauma: 0.0,
            max_offset_x: if max_offset_x.is_finite() && max_offset_x >= 0.0 {
                max_offset_x
            } else {
                DEFAULT_SHAKE_MAX_OFFSET_X
            },
            max_offset_y: if max_offset_y.is_finite() && max_offset_y >= 0.0 {
                max_offset_y
            } else {
                DEFAULT_SHAKE_MAX_OFFSET_Y
            },
            decay_rate: if decay_rate.is_finite() && decay_rate > 0.0 {
                decay_rate
            } else {
                DEFAULT_SHAKE_DECAY_RATE
            },
            clock: 0.0,
            offset: Vec2::ZERO,
        }
    }

    /// Adds a trauma impulse (clamped to `[0.0, 1.0]`) and immediately refreshes the displacement offset.
    pub fn add_trauma(&mut self, amount: f32) {
        if !amount.is_finite() || amount <= 0.0 {
            return;
        }
        self.trauma = (self.trauma + amount).clamp(0.0, 1.0);
        // Advance phase slightly so consecutive hits in the same frame kick crisply.
        self.clock += 0.037;
        self.recompute_offset();
    }

    /// Decays trauma over `dt` seconds and updates the current displacement offset.
    pub fn tick(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        if self.trauma <= 0.0 {
            self.trauma = 0.0;
            self.offset = Vec2::ZERO;
            return;
        }
        self.clock += dt;
        self.trauma = (self.trauma - self.decay_rate * dt).max(0.0);
        self.recompute_offset();
    }

    /// Immediately silences screen shake to exact zero.
    pub fn reset(&mut self) {
        self.trauma = 0.0;
        self.offset = Vec2::ZERO;
    }

    /// Returns `true` when screen shake currently has non-zero trauma.
    pub fn is_active(&self) -> bool {
        self.trauma > f32::EPSILON
    }

    fn recompute_offset(&mut self) {
        if self.trauma <= f32::EPSILON {
            self.trauma = 0.0;
            self.offset = Vec2::ZERO;
            return;
        }
        // Quadratic falloff gives a crisp initial punch and a gentle settle.
        let intensity = self.trauma * self.trauma;
        // Blended incommensurate sinusoids produce organic, deterministic micro-shake.
        let t = self.clock;
        let nx = (t * 47.0).sin() * 0.65 + (t * 89.0 + 1.3).cos() * 0.35;
        let ny = (t * 53.0 + 2.1).cos() * 0.65 + (t * 97.0 + 0.7).sin() * 0.35;
        self.offset = Vec2::new(
            (nx * intensity * self.max_offset_x).clamp(-self.max_offset_x, self.max_offset_x),
            (ny * intensity * self.max_offset_y).clamp(-self.max_offset_y, self.max_offset_y),
        );
    }
}

impl Default for ScreenShake {
    fn default() -> Self {
        Self::new(
            DEFAULT_SHAKE_MAX_OFFSET_X,
            DEFAULT_SHAKE_MAX_OFFSET_Y,
            DEFAULT_SHAKE_DECAY_RATE,
        )
    }
}

/// Complete particle, trail, floating popup, and screen shake state for a `GameState` session.
#[derive(Debug, Clone)]
pub struct ImpactEffects {
    pub debris: Vec<DebrisParticle>,
    pub sparks: Vec<SparkParticle>,
    pub flashes: Vec<ImpactFlash>,
    pub ball_trails: Vec<BallTrail>,
    pub popups: Vec<FloatingPopup>,
    pub shake: ScreenShake,
    pub rng: EffectsRng,
    crush_callout_cooldown: f32,
    pickup_spark_accumulator: f32,
}

impl ImpactEffects {
    pub fn new() -> Self {
        Self::with_seed(DEFAULT_EFFECTS_RNG_SEED)
    }

    pub fn with_seed(seed: u64) -> Self {
        Self {
            debris: Vec::new(),
            sparks: Vec::new(),
            flashes: Vec::new(),
            ball_trails: Vec::new(),
            popups: Vec::new(),
            shake: ScreenShake::default(),
            rng: EffectsRng::new(seed),
            crush_callout_cooldown: 0.0,
            pickup_spark_accumulator: 0.0,
        }
    }

    /// Re-seeds the visual effects RNG without resetting active particles.
    pub fn seed_rng(&mut self, seed: u64) {
        self.rng = EffectsRng::new(seed);
    }

    /// Clears all active particles, trails, flashes, popups, and screen shake.
    pub fn clear_all(&mut self) {
        self.debris.clear();
        self.sparks.clear();
        self.flashes.clear();
        self.ball_trails.clear();
        self.popups.clear();
        self.shake.reset();
        self.crush_callout_cooldown = 0.0;
        self.pickup_spark_accumulator = 0.0;
    }

    /// Clears only ball glow trails (used when resetting balls onto the paddle while preserving
    /// lingering impact bursts and screen shake).
    pub fn clear_ball_trails(&mut self) {
        self.ball_trails.clear();
    }

    /// Returns the current camera shake displacement offset in canonical virtual units.
    pub fn camera_shake_offset(&self) -> Vec2 {
        self.shake.offset
    }

    /// Total count of all active visual effect elements (useful for diagnostics and tests).
    pub fn total_active_count(&self) -> usize {
        self.debris.len()
            + self.sparks.len()
            + self.flashes.len()
            + self.ball_trails.len()
            + self.popups.len()
    }

    /// Advances all particles, trails, flashes, popups, and screen shake by `dt` seconds.
    pub fn tick(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }

        self.crush_callout_cooldown = (self.crush_callout_cooldown - dt).max(0.0);
        self.shake.tick(dt);

        // Update tumbling brick debris chunks.
        for chunk in &mut self.debris {
            chunk.age += dt;
            chunk.velocity.y += chunk.gravity * dt;
            let air_drag = (1.0 - 0.55 * dt).clamp(0.0, 1.0);
            chunk.velocity.x *= air_drag;
            chunk.position.x += chunk.velocity.x * dt;
            chunk.position.y += chunk.velocity.y * dt;
            chunk.rotation += chunk.angular_velocity * dt;
        }
        self.debris.retain(DebrisParticle::is_alive);

        // Update glowing sparks, 4-point star sparkles, and floating embers.
        for spark in &mut self.sparks {
            spark.age += dt;
            spark.prev_position = spark.position;
            let drag_factor = (1.0 - spark.drag * dt).clamp(0.0, 1.0);
            spark.velocity.x *= drag_factor;
            spark.velocity.y = spark.velocity.y * drag_factor + spark.gravity * dt;
            spark.position.x += spark.velocity.x * dt;
            spark.position.y += spark.velocity.y * dt;
            if spark.kind == SparkKind::Star {
                spark.rotation += 2.6 * dt;
            }
        }
        self.sparks.retain(SparkParticle::is_alive);

        // Update short-lived impact flashes.
        for flash in &mut self.flashes {
            flash.age += dt;
        }
        self.flashes.retain(ImpactFlash::is_alive);

        // Age existing ball trail samples and prune empty trails.
        for trail in &mut self.ball_trails {
            trail.active_this_step = false;
            trail.heat = (trail.heat - 1.6 * dt).max(1.0);
            for sample in &mut trail.samples {
                sample.age += dt;
            }
            trail.samples.retain(|s| s.age < s.max_age);
        }
        self.ball_trails.retain(|t| !t.samples.is_empty());

        // Update floating score and IMPACT // CRUSH popups with ease-out vertical float.
        for popup in &mut self.popups {
            popup.age += dt;
            let damping = (1.0 - 2.2 * dt).clamp(0.0, 1.0);
            popup.position.x += popup.velocity.x * dt;
            popup.position.y += popup.velocity.y * dt;
            popup.velocity.x *= damping;
            popup.velocity.y *= damping;
        }
        self.popups.retain(FloatingPopup::is_alive);
    }

    /// Updates or creates the glowing trail for a free ball that moved from `prev_pos` to `curr_pos`
    /// during this fixed step, optionally inserting intermediate bounce vertices and shedding embers.
    pub fn record_ball_motion(
        &mut self,
        prev_pos: Vec2,
        curr_pos: Vec2,
        radius: f32,
        dt: f32,
        bounce_points: &[Vec2],
        had_impact: bool,
    ) {
        if !prev_pos.is_finite() || !curr_pos.is_finite() || radius <= 0.0 {
            return;
        }

        // Match this ball to its existing trail using its pre-step position.
        let matched_index = self
            .ball_trails
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.active_this_step)
            .filter_map(|(idx, t)| {
                let dist_sq = (t.last_position - prev_pos).length_squared();
                (dist_sq <= 64.0).then_some((idx, dist_sq))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(idx, _)| idx);

        let trail_idx = match matched_index {
            Some(idx) => {
                self.ball_trails[idx].active_this_step = true;
                idx
            }
            None => {
                let mut trail = BallTrail::new(prev_pos, radius, if had_impact { 1.5 } else { 1.1 });
                trail.active_this_step = true;
                self.ball_trails.push(trail);
                self.ball_trails.len() - 1
            }
        };

        if had_impact {
            self.ball_trails[trail_idx].heat = (self.ball_trails[trail_idx].heat + 0.55).min(1.85);
        }

        let heat = self.ball_trails[trail_idx].heat;
        for &vertex in bounce_points {
            if vertex.is_finite() {
                let last = self.ball_trails[trail_idx].last_position;
                if (vertex - last).length_squared() >= 2.0 {
                    self.ball_trails[trail_idx].push_sample(vertex, radius, heat.max(1.45));
                }
            }
        }

        let last = self.ball_trails[trail_idx].last_position;
        let step_dist_sq = (curr_pos - last).length_squared();
        if had_impact || step_dist_sq >= BALL_TRAIL_MIN_SAMPLE_DIST * BALL_TRAIL_MIN_SAMPLE_DIST {
            self.ball_trails[trail_idx].push_sample(curr_pos, radius, heat);
        } else if let Some(newest) = self.ball_trails[trail_idx].samples.last_mut() {
            // Keep the head pinned smoothly to the live ball center.
            newest.position = curr_pos;
            newest.age = 0.0;
            self.ball_trails[trail_idx].last_position = curr_pos;
        }

        // Shed subtle fiery ember sparks behind the moving ball.
        if dt.is_finite() && dt > 0.0 {
            let emit_interval = if heat > 1.25 { 0.022 } else { 0.042 };
            self.ball_trails[trail_idx].ember_accumulator += dt;
            if self.ball_trails[trail_idx].ember_accumulator >= emit_interval {
                self.ball_trails[trail_idx].ember_accumulator = 0.0;
                let travel = (curr_pos - prev_pos).normalized();
                let back_dir = if travel.length_squared() > 0.01 {
                    Vec2::new(-travel.x, -travel.y)
                } else {
                    Vec2::new(0.0, 1.0)
                };
                let perp = Vec2::new(-back_dir.y, back_dir.x);
                let lateral = self.rng.range(-radius * 0.45, radius * 0.45);
                let spawn_pos = curr_pos + back_dir * (radius * 0.55) + perp * lateral;
                let speed = self.rng.range(24.0, 72.0);
                let vel = back_dir * speed + perp * self.rng.range(-26.0, 26.0);
                let size = self.rng.range(1.4, 2.8);
                let lifetime = self.rng.range(0.14, 0.28);
                self.push_spark(SparkParticle {
                    kind: SparkKind::Ember,
                    position: spawn_pos,
                    prev_position: spawn_pos,
                    velocity: vel,
                    drag: 3.5,
                    gravity: 40.0,
                    size,
                    rotation: 0.0,
                    core_color: AMBER_CORE,
                    glow_color: AMBER_GLOW,
                    age: 0.0,
                    lifetime,
                });
            }
        }
    }

    /// Emits subtle warm trailing sparkle motes above falling power-ups (echoing `Screenshot.jpeg`).
    pub fn emit_falling_pickup_ambient(&mut self, pickup_positions: &[(Vec2, Rgba)], dt: f32) {
        if pickup_positions.is_empty() || !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.pickup_spark_accumulator += dt;
        const INTERVAL: f32 = 0.095;
        if self.pickup_spark_accumulator < INTERVAL {
            return;
        }
        self.pickup_spark_accumulator -= INTERVAL;

        for &(pos, accent) in pickup_positions {
            if !pos.is_finite() {
                continue;
            }
            let offset_x = self.rng.range(-8.0, 8.0);
            let spawn = Vec2::new(pos.x + offset_x, pos.y - 12.0);
            let vel = Vec2::new(self.rng.range(-12.0, 12.0), self.rng.range(-48.0, -20.0));
            let kind = if self.rng.next_f32() < 0.35 {
                SparkKind::Star
            } else {
                SparkKind::Ember
            };
            let size = self.rng.range(1.6, 3.0);
            let lifetime = self.rng.range(0.22, 0.40);
            let rotation = self.rng.range(0.0, std::f32::consts::TAU);
            self.push_spark(SparkParticle {
                kind,
                position: spawn,
                prev_position: spawn,
                velocity: vel,
                drag: 2.2,
                gravity: -10.0,
                size,
                rotation,
                core_color: AMBER_CORE,
                glow_color: blend_rgba(AMBER_GLOW, accent, 0.45),
                age: 0.0,
                lifetime,
            });
        }
    }

    /// Triggers brick debris, starburst sparks, star sparkles, impact flash, floating score /
    /// `IMPACT // CRUSH` popups, and subtle screen shake for a ball or laser impact on a brick.
    #[allow(clippy::too_many_arguments)]
    pub fn on_brick_impact(
        &mut self,
        brick_kind: BrickKind,
        brick_bounds: Rect,
        contact_point: Vec2,
        impact_normal: Vec2,
        destroyed: bool,
        award: ScoreAward,
        combo_multiplier: u32,
        playfield: &PlayfieldBounds,
        from_laser: bool,
        multi_break_step: bool,
    ) {
        let center = brick_bounds.center();
        let hit_pos = if contact_point.is_finite() {
            contact_point
        } else {
            center
        };
        let visual = brick_kind.visual();

        if !brick_kind.is_destructible() {
            // Indestructible Steel Grate: crisp metallic sparks + subtle clang shake.
            self.emit_directional_sparks(
                hit_pos,
                impact_normal,
                if from_laser { 5 } else { 8 },
                110.0,
                260.0,
                SPARK_WHITE,
                STEEL_SPARK_GLOW,
            );
            self.push_flash(ImpactFlash {
                position: hit_pos,
                start_radius: 4.0,
                end_radius: 18.0,
                color: STEEL_SPARK_GLOW,
                ring_only: true,
                age: 0.0,
                lifetime: 0.12,
            });
            self.shake.add_trauma(if from_laser { 0.05 } else { 0.10 });
            return;
        }

        if destroyed {
            // 1. Tumbling brick debris chunks matching the brick's industrial palette.
            let chunk_count = match brick_kind {
                BrickKind::Terracotta => 8,
                BrickKind::ReinforcedStone => 10,
                BrickKind::RivetedMetal => 12,
                BrickKind::SteelGrate => 0,
            };
            self.emit_brick_debris(brick_kind, brick_bounds, impact_normal, chunk_count, false);

            // 2. Radial starburst sparks + 4-point star sparkles + glowing embers (matching Screenshot.jpeg).
            let streak_count = match brick_kind {
                BrickKind::Terracotta => 13,
                BrickKind::ReinforcedStone => 16,
                BrickKind::RivetedMetal => 20,
                BrickKind::SteelGrate => 0,
            };
            let star_count = match brick_kind {
                BrickKind::Terracotta => 5,
                BrickKind::ReinforcedStone => 7,
                BrickKind::RivetedMetal => 9,
                BrickKind::SteelGrate => 0,
            };
            self.emit_radial_starburst(center, streak_count, star_count, visual.highlight);

            // 3. Brief glowing radial impact flash centered on the shattered brick.
            self.push_flash(ImpactFlash {
                position: center,
                start_radius: 8.0,
                end_radius: match brick_kind {
                    BrickKind::RivetedMetal => 44.0,
                    BrickKind::ReinforcedStone => 36.0,
                    _ => 30.0,
                },
                color: AMBER_GLOW,
                ring_only: false,
                age: 0.0,
                lifetime: 0.16,
            });

            // 4. Floating score popup (e.g. "+200", "+500", "+1,200").
            if award.awarded_points > 0 {
                let is_big = award.awarded_points >= 500 || combo_multiplier >= CRUSH_COMBO_THRESHOLD;
                self.spawn_score_popup(center, award.awarded_points, is_big, playfield);
            }

            // 5. Stylized "IMPACT // CRUSH" callout on heavy metal breaks, multi-breaks, or high combos.
            let trigger_crush = brick_kind == BrickKind::RivetedMetal
                || multi_break_step
                || combo_multiplier >= CRUSH_COMBO_THRESHOLD;
            let mut trauma = match brick_kind {
                BrickKind::Terracotta => 0.15,
                BrickKind::ReinforcedStone => 0.23,
                BrickKind::RivetedMetal => 0.33,
                BrickKind::SteelGrate => 0.10,
            };
            if from_laser {
                trauma *= 0.72;
            }
            if trigger_crush && self.crush_callout_cooldown <= 0.0 {
                self.spawn_impact_crush_popup(center, playfield);
                self.crush_callout_cooldown = CRUSH_CALLOUT_COOLDOWN_SECONDS;
                trauma += 0.10;
            }
            self.shake.add_trauma(trauma);
        } else {
            // Non-lethal brick damage (cracking Reinforced Stone / Riveted Metal):
            // smaller chips + directional sparks + crisp impact flare + light shake.
            self.emit_brick_debris(brick_kind, brick_bounds, impact_normal, 3, true);
            self.emit_directional_sparks(
                hit_pos,
                impact_normal,
                if from_laser { 6 } else { 9 },
                100.0,
                245.0,
                AMBER_CORE,
                AMBER_GLOW,
            );
            self.push_flash(ImpactFlash {
                position: hit_pos,
                start_radius: 4.0,
                end_radius: 20.0,
                color: AMBER_GLOW,
                ring_only: true,
                age: 0.0,
                lifetime: 0.11,
            });
            self.shake.add_trauma(if from_laser { 0.06 } else { 0.12 });
        }
    }

    /// Triggers fiery upward paddle bounce sparks, impact flare, and a subtle tactile thump
    /// (matching the glowing amber spark fountain off the paddle top in `Screenshot.jpeg`).
    pub fn on_paddle_bounce(&mut self, contact_point: Vec2, outgoing_velocity: Vec2) {
        if !contact_point.is_finite() {
            return;
        }
        let bounce_dir = if outgoing_velocity.is_finite() && outgoing_velocity.length_squared() > 1.0
        {
            outgoing_velocity.normalized()
        } else {
            Vec2::new(0.0, -1.0)
        };

        // Fan of fiery streaks shooting upward and outward from the paddle strike point.
        for i in 0..11 {
            let spread = self.rng.range(-1.15, 1.15);
            let base_angle = if i < 5 {
                bounce_dir.y.atan2(bounce_dir.x) + spread * 0.45
            } else {
                -std::f32::consts::FRAC_PI_2 + spread
            };
            let speed = self.rng.range(120.0, 310.0);
            let vel = Vec2::new(base_angle.cos() * speed, base_angle.sin() * speed);
            let lifetime = self.rng.range(0.18, 0.36);
            let size = self.rng.range(1.6, 2.8);
            self.push_spark(SparkParticle {
                kind: SparkKind::Streak,
                position: contact_point,
                prev_position: contact_point,
                velocity: vel,
                drag: 2.8,
                gravity: 280.0,
                size,
                rotation: 0.0,
                core_color: AMBER_CORE,
                glow_color: if i % 3 == 0 { AMBER_DEEP } else { AMBER_GLOW },
                age: 0.0,
                lifetime,
            });
        }

        // Two small crisp star glints near the paddle contact flash.
        for _ in 0..2 {
            let offset = Vec2::new(self.rng.range(-12.0, 12.0), self.rng.range(-10.0, -2.0));
            let pos = contact_point + offset;
            let vel = Vec2::new(self.rng.range(-35.0, 35.0), self.rng.range(-90.0, -35.0));
            let size = self.rng.range(2.6, 4.2);
            let lifetime = self.rng.range(0.16, 0.28);
            let rotation = self.rng.range(0.0, std::f32::consts::TAU);
            self.push_spark(SparkParticle {
                kind: SparkKind::Star,
                position: pos,
                prev_position: pos,
                velocity: vel,
                drag: 3.2,
                gravity: 40.0,
                size,
                rotation,
                core_color: SPARK_WHITE,
                glow_color: AMBER_GLOW,
                age: 0.0,
                lifetime,
            });
        }

        self.push_flash(ImpactFlash {
            position: contact_point,
            start_radius: 5.0,
            end_radius: 26.0,
            color: AMBER_GLOW,
            ring_only: false,
            age: 0.0,
            lifetime: 0.13,
        });

        self.shake.add_trauma(0.09);
    }

    /// Triggers a compact launch spark burst when serving the ball from the paddle.
    pub fn on_ball_launch(&mut self, launch_origin: Vec2, launch_velocity: Vec2) {
        if !launch_origin.is_finite() {
            return;
        }
        let dir = if launch_velocity.is_finite() && launch_velocity.length_squared() > 1.0 {
            launch_velocity.normalized()
        } else {
            Vec2::new(0.0, -1.0)
        };
        self.emit_directional_sparks(launch_origin, dir, 7, 90.0, 210.0, AMBER_CORE, AMBER_GLOW);
        self.push_flash(ImpactFlash {
            position: launch_origin,
            start_radius: 4.0,
            end_radius: 20.0,
            color: AMBER_GLOW,
            ring_only: false,
            age: 0.0,
            lifetime: 0.11,
        });
    }

    /// Triggers crisp sparks and a tiny wall flash when a ball ricochets off a solid playfield wall.
    pub fn on_wall_bounce(&mut self, contact_point: Vec2, inward_normal: Vec2) {
        if !contact_point.is_finite() {
            return;
        }
        self.emit_directional_sparks(
            contact_point,
            inward_normal,
            5,
            85.0,
            190.0,
            AMBER_CORE,
            AMBER_GLOW,
        );
        self.push_flash(ImpactFlash {
            position: contact_point,
            start_radius: 3.0,
            end_radius: 14.0,
            color: AMBER_GLOW,
            ring_only: true,
            age: 0.0,
            lifetime: 0.09,
        });
        self.shake.add_trauma(0.05);
    }

    /// Triggers compact muzzle flare sparks when paddle-mounted `LASER [EXT]` turrets fire.
    pub fn on_laser_fired(&mut self, muzzle_positions: &[Vec2]) {
        for &pos in muzzle_positions {
            if !pos.is_finite() {
                continue;
            }
            self.emit_directional_sparks(
                pos,
                Vec2::new(0.0, -1.0),
                3,
                70.0,
                160.0,
                AMBER_CORE,
                AMBER_DEEP,
            );
            self.push_flash(ImpactFlash {
                position: pos,
                start_radius: 2.5,
                end_radius: 11.0,
                color: AMBER_DEEP,
                ring_only: false,
                age: 0.0,
                lifetime: 0.08,
            });
        }
    }

    /// Triggers a celebration spark burst and module callout popup when collecting a falling power-up.
    pub fn on_powerup_collected(
        &mut self,
        kind: PowerUpKind,
        position: Vec2,
        outcome: &PowerUpEffectOutcome,
        playfield: &PlayfieldBounds,
    ) {
        let visual = kind.visual();
        let accent = visual.highlight;

        // Radial colored spark ring matching the pickup's color-coded visual accent.
        for i in 0..12 {
            let angle = (i as f32 / 12.0) * std::f32::consts::TAU + self.rng.range(-0.18, 0.18);
            let speed = self.rng.range(85.0, 210.0);
            let vel = Vec2::new(angle.cos() * speed, angle.sin() * speed - 30.0);
            let spark_kind = if i % 3 == 0 {
                SparkKind::Star
            } else {
                SparkKind::Streak
            };
            let size = self.rng.range(2.0, 3.8);
            let lifetime = self.rng.range(0.24, 0.44);
            let rotation = self.rng.range(0.0, std::f32::consts::TAU);
            self.push_spark(SparkParticle {
                kind: spark_kind,
                position,
                prev_position: position,
                velocity: vel,
                drag: 2.6,
                gravity: 120.0,
                size,
                rotation,
                core_color: SPARK_WHITE,
                glow_color: accent,
                age: 0.0,
                lifetime,
            });
        }

        self.push_flash(ImpactFlash {
            position,
            start_radius: 6.0,
            end_radius: 32.0,
            color: accent,
            ring_only: true,
            age: 0.0,
            lifetime: 0.18,
        });

        // Concise industrial callout popup (plus score popup when bonus points were awarded).
        let (label, bonus_points) = match *outcome {
            PowerUpEffectOutcome::OversizedBeam { stacks, .. } => (
                if stacks > 1 {
                    format!("OVERSIZED x{stacks}")
                } else {
                    "OVERSIZED [BEAM]".to_owned()
                },
                None,
            ),
            PowerUpEffectOutcome::LaserExt { stacks, .. } => (
                if stacks > 1 {
                    format!("LASER [EXT] x{stacks}")
                } else {
                    "LASER [EXT]".to_owned()
                },
                None,
            ),
            PowerUpEffectOutcome::BonusScore {
                award,
                bonus_multiplier,
                ..
            } => (
                format!("BOOST x{bonus_multiplier}"),
                (award.awarded_points > 0).then_some(award.awarded_points),
            ),
            PowerUpEffectOutcome::MultiBall { spawned_balls, .. } => (
                if spawned_balls > 0 {
                    format!("MULTI-BALL +{spawned_balls}")
                } else {
                    "MULTI-BALL MAX".to_owned()
                },
                None,
            ),
            PowerUpEffectOutcome::IntegrityRepair {
                repaired_amount,
                overflow_award,
                ..
            } => {
                if repaired_amount > 0 {
                    (format!("INTEGRITY +{repaired_amount}"), None)
                } else {
                    (
                        "INTEGRITY MAX".to_owned(),
                        overflow_award
                            .filter(|a| a.awarded_points > 0)
                            .map(|a| a.awarded_points),
                    )
                }
            }
        };

        let clamped_x = clamp_popup_x(position.x, playfield, 96.0);
        let base_y = (position.y - 18.0).clamp(playfield.top() + 26.0, playfield.bottom() - 28.0);
        self.push_popup(FloatingPopup {
            kind: PopupKind::ModuleTag,
            primary_text: label,
            secondary_text: None,
            position: Vec2::new(clamped_x, base_y),
            velocity: Vec2::new(0.0, -56.0),
            color: accent,
            accent_color: visual.fill,
            base_font_size: 18.0,
            tilt_rad: 0.0,
            age: 0.0,
            lifetime: 0.95,
        });

        if let Some(points) = bonus_points {
            self.spawn_score_popup(
                Vec2::new(position.x, position.y - 38.0),
                points,
                true,
                playfield,
            );
        }

        self.shake.add_trauma(0.11);
    }

    /// Triggers a warning spark surge along the bottom miss threshold and a noticeable screen shake
    /// when a ball drops into the miss zone (stronger when it was the final ball).
    pub fn on_ball_missed(&mut self, miss_x: f32, playfield: &PlayfieldBounds, lost_life: bool) {
        let clamped_x = miss_x.clamp(playfield.left() + 12.0, playfield.right() - 12.0);
        let origin = Vec2::new(clamped_x, playfield.miss_line_y());
        let spark_count = if lost_life { 16 } else { 8 };
        for _ in 0..spark_count {
            let angle = -std::f32::consts::FRAC_PI_2 + self.rng.range(-1.15, 1.15);
            let speed = self.rng.range(110.0, if lost_life { 320.0 } else { 220.0 });
            let vel = Vec2::new(angle.cos() * speed, angle.sin() * speed);
            let size = self.rng.range(1.8, 3.4);
            let lifetime = self.rng.range(0.22, 0.48);
            self.push_spark(SparkParticle {
                kind: SparkKind::Streak,
                position: origin,
                prev_position: origin,
                velocity: vel,
                drag: 2.2,
                gravity: 340.0,
                size,
                rotation: 0.0,
                core_color: MISS_RED_CORE,
                glow_color: MISS_RED_GLOW,
                age: 0.0,
                lifetime,
            });
        }
        self.push_flash(ImpactFlash {
            position: origin,
            start_radius: 6.0,
            end_radius: if lost_life { 46.0 } else { 26.0 },
            color: MISS_RED_GLOW,
            ring_only: true,
            age: 0.0,
            lifetime: 0.24,
        });
        self.shake.add_trauma(if lost_life { 0.48 } else { 0.16 });
    }

    fn emit_brick_debris(
        &mut self,
        brick_kind: BrickKind,
        bounds: Rect,
        impact_normal: Vec2,
        count: usize,
        small_chips: bool,
    ) {
        let visual = brick_kind.visual();
        let center = bounds.center();
        let half_w = (bounds.width * 0.44).max(2.0);
        let half_h = (bounds.height * 0.40).max(2.0);
        let n = if impact_normal.is_finite() && impact_normal.length_squared() > 0.01 {
            impact_normal.normalized()
        } else {
            Vec2::new(0.0, 1.0)
        };

        for idx in 0..count {
            let offset_x = self.rng.range(-half_w, half_w);
            let offset_y = self.rng.range(-half_h, half_h);
            let pos = Vec2::new(center.x + offset_x, center.y + offset_y);

            let radial = (pos - center).normalized();
            let dir = if radial.length_squared() > 0.01 {
                (radial * 0.72 + n * 0.28).normalized()
            } else {
                let angle = self.rng.range(0.0, std::f32::consts::TAU);
                Vec2::new(angle.cos(), angle.sin())
            };

            let speed = if small_chips {
                self.rng.range(70.0, 165.0)
            } else {
                self.rng.range(95.0, 255.0)
            };
            let upward_kick = if small_chips {
                self.rng.range(-75.0, -15.0)
            } else {
                self.rng.range(-120.0, -25.0)
            };
            let vel = Vec2::new(dir.x * speed, dir.y * speed + upward_kick);

            let (size_x, size_y) = if small_chips {
                (self.rng.range(2.4, 4.4), self.rng.range(1.8, 3.4))
            } else {
                // Mix of larger brick corners and medium masonry chunks (matching Screenshot.jpeg).
                if idx < 3 {
                    (self.rng.range(6.0, 10.0), self.rng.range(4.5, 7.8))
                } else {
                    (self.rng.range(3.5, 6.8), self.rng.range(2.8, 5.4))
                }
            };

            let fill = match idx % 3 {
                0 => visual.base_fill,
                1 => visual.damaged_fill,
                _ => blend_rgba(visual.base_fill, visual.highlight, 0.28),
            };
            let lifetime = if small_chips {
                self.rng.range(0.32, 0.54)
            } else {
                self.rng.range(0.55, 0.98)
            };
            let rotation = self.rng.range(0.0, std::f32::consts::TAU);
            let angular_velocity = self.rng.range(-9.5, 9.5);
            let gravity = self.rng.range(460.0, 620.0);
            let shape_variant = (self.rng.next_u64() % 4) as u8;

            self.push_debris(DebrisParticle {
                position: pos,
                velocity: vel,
                gravity,
                rotation,
                angular_velocity,
                size: Vec2::new(size_x, size_y),
                shape_variant,
                fill,
                highlight: visual.highlight,
                border: visual.border,
                age: 0.0,
                lifetime,
            });
        }
    }

    fn emit_radial_starburst(
        &mut self,
        origin: Vec2,
        streak_count: usize,
        star_count: usize,
        brick_accent: Rgba,
    ) {
        // Long fiery streaks radiating outward around 360° (matching Screenshot.jpeg explosions).
        for i in 0..streak_count {
            let base_angle = (i as f32 / streak_count.max(1) as f32) * std::f32::consts::TAU;
            let angle = base_angle + self.rng.range(-0.22, 0.22);
            let speed = self.rng.range(135.0, 360.0);
            let vel = Vec2::new(angle.cos() * speed, angle.sin() * speed);
            let lifetime = self.rng.range(0.20, 0.44);
            let size = self.rng.range(1.6, 3.0);
            let glow = if i % 4 == 0 {
                blend_rgba(AMBER_DEEP, brick_accent, 0.25)
            } else {
                AMBER_GLOW
            };
            self.push_spark(SparkParticle {
                kind: SparkKind::Streak,
                position: origin,
                prev_position: origin,
                velocity: vel,
                drag: 3.1,
                gravity: 165.0,
                size,
                rotation: 0.0,
                core_color: AMBER_CORE,
                glow_color: glow,
                age: 0.0,
                lifetime,
            });
        }

        // Crisp 4-point twinkling star sparkles expanding slightly slower than streaks.
        for _ in 0..star_count {
            let angle = self.rng.range(0.0, std::f32::consts::TAU);
            let dist = self.rng.range(4.0, 18.0);
            let pos = origin + Vec2::new(angle.cos() * dist, angle.sin() * dist);
            let speed = self.rng.range(35.0, 125.0);
            let vel = Vec2::new(angle.cos() * speed, angle.sin() * speed - 18.0);
            let size = self.rng.range(3.0, 5.8);
            let lifetime = self.rng.range(0.28, 0.56);
            let rotation = self.rng.range(0.0, std::f32::consts::TAU);
            self.push_spark(SparkParticle {
                kind: SparkKind::Star,
                position: pos,
                prev_position: pos,
                velocity: vel,
                drag: 2.6,
                gravity: 55.0,
                size,
                rotation,
                core_color: SPARK_WHITE,
                glow_color: AMBER_GLOW,
                age: 0.0,
                lifetime,
            });
        }

        // Warm glowing ember motes lingering briefly near the blast pocket.
        for _ in 0..5 {
            let angle = self.rng.range(0.0, std::f32::consts::TAU);
            let speed = self.rng.range(25.0, 95.0);
            let vel = Vec2::new(angle.cos() * speed, angle.sin() * speed - 20.0);
            let size = self.rng.range(1.6, 3.2);
            let lifetime = self.rng.range(0.30, 0.62);
            self.push_spark(SparkParticle {
                kind: SparkKind::Ember,
                position: origin,
                prev_position: origin,
                velocity: vel,
                drag: 2.0,
                gravity: 35.0,
                size,
                rotation: 0.0,
                core_color: AMBER_CORE,
                glow_color: AMBER_DEEP,
                age: 0.0,
                lifetime,
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_directional_sparks(
        &mut self,
        origin: Vec2,
        normal: Vec2,
        count: usize,
        min_speed: f32,
        max_speed: f32,
        core_color: Rgba,
        glow_color: Rgba,
    ) {
        let n = if normal.is_finite() && normal.length_squared() > 0.01 {
            normal.normalized()
        } else {
            Vec2::new(0.0, -1.0)
        };
        let base_angle = n.y.atan2(n.x);

        for _ in 0..count {
            let angle = base_angle + self.rng.range(-1.05, 1.05);
            let speed = self.rng.range(min_speed, max_speed);
            let vel = Vec2::new(angle.cos() * speed, angle.sin() * speed);
            let size = self.rng.range(1.4, 2.5);
            let lifetime = self.rng.range(0.14, 0.30);
            self.push_spark(SparkParticle {
                kind: SparkKind::Streak,
                position: origin,
                prev_position: origin,
                velocity: vel,
                drag: 3.4,
                gravity: 220.0,
                size,
                rotation: 0.0,
                core_color,
                glow_color,
                age: 0.0,
                lifetime,
            });
        }
    }

    fn spawn_score_popup(
        &mut self,
        origin: Vec2,
        points: u32,
        emphasized: bool,
        playfield: &PlayfieldBounds,
    ) {
        let clamped_x = clamp_popup_x(origin.x, playfield, 44.0);
        let clamped_y = origin.y.clamp(playfield.top() + 22.0, playfield.bottom() - 26.0);
        self.push_popup(FloatingPopup {
            kind: PopupKind::Score,
            primary_text: format_popup_points(points),
            secondary_text: None,
            position: Vec2::new(clamped_x, clamped_y),
            velocity: Vec2::new(0.0, if emphasized { -54.0 } else { -46.0 }),
            color: if emphasized {
                HIGH_SCORE_POPUP_COLOR
            } else {
                SCORE_POPUP_COLOR
            },
            accent_color: AMBER_GLOW,
            base_font_size: if emphasized { 25.0 } else { 21.0 },
            tilt_rad: 0.0,
            age: 0.0,
            lifetime: if emphasized { 0.92 } else { 0.78 },
        });
    }

    fn spawn_impact_crush_popup(&mut self, origin: Vec2, playfield: &PlayfieldBounds) {
        // Offset slightly right/up from the brick center (like Screenshot.jpeg's "IMPACT // CRUSH"
        // beside the "+500" burst) while keeping strictly inside the playfield walls.
        let desired_x = if origin.x > playfield.area.center().x + 120.0 {
            origin.x - 68.0
        } else {
            origin.x + 68.0
        };
        let clamped_x = clamp_popup_x(desired_x, playfield, 78.0);
        let clamped_y = (origin.y - 16.0).clamp(playfield.top() + 34.0, playfield.bottom() - 48.0);
        let tilt = if desired_x >= origin.x { 0.08 } else { -0.08 };

        self.push_popup(FloatingPopup {
            kind: PopupKind::ImpactCrush,
            primary_text: "IMPACT //".to_owned(),
            secondary_text: Some("CRUSH".to_owned()),
            position: Vec2::new(clamped_x, clamped_y),
            velocity: Vec2::new(0.0, -34.0),
            color: CRUSH_POPUP_COLOR,
            accent_color: AMBER_DEEP,
            base_font_size: 21.0,
            tilt_rad: tilt,
            age: 0.0,
            lifetime: 1.05,
        });
    }

    fn push_debris(&mut self, particle: DebrisParticle) {
        if self.debris.len() >= MAX_DEBRIS_PARTICLES {
            self.debris.remove(0);
        }
        self.debris.push(particle);
    }

    fn push_spark(&mut self, particle: SparkParticle) {
        if self.sparks.len() >= MAX_SPARK_PARTICLES {
            self.sparks.remove(0);
        }
        self.sparks.push(particle);
    }

    fn push_flash(&mut self, flash: ImpactFlash) {
        if self.flashes.len() >= MAX_IMPACT_FLASHES {
            self.flashes.remove(0);
        }
        self.flashes.push(flash);
    }

    fn push_popup(&mut self, popup: FloatingPopup) {
        if self.popups.len() >= MAX_FLOATING_POPUPS {
            self.popups.remove(0);
        }
        self.popups.push(popup);
    }
}

impl Default for ImpactEffects {
    fn default() -> Self {
        Self::new()
    }
}

/// Formats a positive point award for floating playfield popups (`200` -> `"+200"`, `1_500` -> `"+1,500"`).
pub fn format_popup_points(points: u32) -> String {
    let raw = points.to_string();
    let bytes = raw.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len + len / 3 + 1);
    out.push('+');
    for (idx, &b) in bytes.iter().enumerate() {
        if idx > 0 && (len - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

/// Clamps a popup's horizontal anchor inside the playfield walls with `margin` clearance.
pub fn clamp_popup_x(x: f32, playfield: &PlayfieldBounds, margin: f32) -> f32 {
    let safe_margin = margin.min(playfield.area.width * 0.45).max(0.0);
    let min_x = playfield.left() + safe_margin;
    let max_x = playfield.right() - safe_margin;
    if !x.is_finite() || min_x > max_x {
        playfield.area.center().x
    } else {
        x.clamp(min_x, max_x)
    }
}

fn blend_rgba(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let k = t.clamp(0.0, 1.0);
    Rgba::new(
        a.r + (b.r - a.r) * k,
        a.g + (b.g - a.g) * k,
        a.b + (b.b - a.b) * k,
        a.a + (b.a - a.a) * k,
    )
}
