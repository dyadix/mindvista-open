//! Standard arcade falling power-ups, drop spawning/motion/collection, and active paddle modules.

pub mod drops;
pub mod effects;

pub use drops::{
    CollectedPowerUp, DEFAULT_DROP_RNG_SEED, DEFAULT_MAX_CONCURRENT_POWERUPS,
    DEFAULT_POWERUP_FALL_SPEED, DEFAULT_POWERUP_GRAVITY, DEFAULT_POWERUP_HEIGHT,
    DEFAULT_POWERUP_MAX_FALL_SPEED, DEFAULT_POWERUP_WIDTH, DropRng, PowerUpDropConfig,
    PowerUpDropWeights, PowerUpStepEvents, PowerUpStepOutcome, spawn_powerup_at,
    step_falling_powerup, step_falling_powerups, try_spawn_powerup_from_brick,
};
pub use effects::{
    DEFAULT_BONUS_SCORE_INSTANT_POINTS, DEFAULT_INTEGRITY_FULL_BONUS_POINTS,
    DEFAULT_INTEGRITY_REPAIR_AMOUNT, DEFAULT_LASER_BASE_COOLDOWN, DEFAULT_LASER_BOLT_HEIGHT,
    DEFAULT_LASER_BOLT_WIDTH, DEFAULT_LASER_COOLDOWN_STEP_REDUCTION, DEFAULT_LASER_DURATION,
    DEFAULT_LASER_MAX_DURATION, DEFAULT_LASER_MAX_STACKS, DEFAULT_LASER_MIN_COOLDOWN,
    DEFAULT_LASER_SPEED, DEFAULT_LASER_STACK_EXTENSION, DEFAULT_MAX_ACTIVE_BALLS,
    DEFAULT_MAX_ACTIVE_LASERS, DEFAULT_MAX_PADDLE_PLAYFIELD_RATIO, DEFAULT_MULTIBALL_SPAWN_COUNT,
    DEFAULT_MULTIBALL_SPREAD_ANGLE_DEG, DEFAULT_OVERSIZED_BASE_WIDTH_MULTIPLIER,
    DEFAULT_OVERSIZED_DURATION, DEFAULT_OVERSIZED_MAX_DURATION, DEFAULT_OVERSIZED_MAX_STACKS,
    DEFAULT_OVERSIZED_PER_STACK_WIDTH_BONUS, DEFAULT_OVERSIZED_STACK_EXTENSION,
    DEFAULT_SCORE_BOOST_DURATION, DEFAULT_SCORE_BOOST_MAX_DURATION, DEFAULT_SCORE_BOOST_MAX_STACKS,
    DEFAULT_SCORE_BOOST_STACK_EXTENSION, LaserBrickHit, LaserStepEvents, ModuleEffectsConfig,
    PowerUpEffectOutcome, compute_effective_paddle_width, laser_emitter_xs, spawn_laser_volley,
    spawn_multiball_clones, step_lasers_with_bricks,
};

use crate::levels::Rgba;
use crate::physics::{Rect, Vec2};

/// Pure visual styling specification for a falling power-up pickup, decoupled from Macroquad.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PowerUpVisualSpec {
    /// Primary pickup capsule fill color.
    pub fill: Rgba,
    /// Top bevel / inner accent highlight color.
    pub highlight: Rgba,
    /// Outer border color for strong contrast against the dark playfield.
    pub border: Rgba,
    /// Foreground badge glyph color.
    pub badge_text: Rgba,
    /// Compact 1-2 character arcade badge printed on the pickup primitive.
    pub short_code: &'static str,
}

/// Standard arcade power-ups dropped by broken bricks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PowerUpKind {
    /// Temporarily widens the paddle (`OVERSIZED [BEAM]`).
    OversizedBeam,
    /// Equips paddle-mounted laser blasters (`LASER [EXT]`).
    LaserExt,
    /// Spawns additional balls in play.
    MultiBall,
    /// Grants instant bonus score / multiplier boost.
    BonusScore,
    /// Restores one unit of System Integrity up to the cap.
    IntegrityRepair,
}

impl PowerUpKind {
    /// All standard arcade power-up kinds in canonical order.
    pub const ALL: [Self; 5] = [
        Self::OversizedBeam,
        Self::LaserExt,
        Self::MultiBall,
        Self::BonusScore,
        Self::IntegrityRepair,
    ];

    /// Human-readable display name for this power-up kind.
    pub const fn name(self) -> &'static str {
        match self {
            Self::OversizedBeam => "Oversized Beam",
            Self::LaserExt => "Laser Ext",
            Self::MultiBall => "Multi-Ball",
            Self::BonusScore => "Bonus Score",
            Self::IntegrityRepair => "Integrity Repair",
        }
    }

    /// Short HUD label for active timed modules.
    pub const fn module_label(self) -> Option<&'static str> {
        match self {
            Self::OversizedBeam => Some("OVERSIZED [BEAM]"),
            Self::LaserExt => Some("LASER [EXT]"),
            Self::BonusScore => Some("BONUS [MULT]"),
            Self::MultiBall | Self::IntegrityRepair => None,
        }
    }

    /// Returns `true` if this power-up activates a timed paddle module tracked in [`ActiveModules`].
    pub const fn is_timed_module(self) -> bool {
        self.module_label().is_some()
    }

    /// Compact 1-2 character badge displayed on the falling pickup primitive.
    pub const fn short_code(self) -> &'static str {
        self.visual().short_code
    }

    /// Default relative spawn weight in the drop table (sum = 100 across all kinds).
    pub const fn default_drop_weight(self) -> u32 {
        match self {
            Self::OversizedBeam => 28,
            Self::LaserExt => 24,
            Self::MultiBall => 20,
            Self::BonusScore => 20,
            Self::IntegrityRepair => 8,
        }
    }

    /// Pure color & badge styling metadata for simplified 2D primitive rendering.
    pub const fn visual(self) -> PowerUpVisualSpec {
        match self {
            Self::OversizedBeam => PowerUpVisualSpec {
                fill: Rgba::rgb(0.18, 0.56, 0.74),
                highlight: Rgba::rgb(0.45, 0.84, 0.96),
                border: Rgba::rgb(0.08, 0.24, 0.34),
                badge_text: Rgba::rgb(0.96, 0.98, 1.0),
                short_code: "W",
            },
            Self::LaserExt => PowerUpVisualSpec {
                fill: Rgba::rgb(0.84, 0.28, 0.20),
                highlight: Rgba::rgb(1.0, 0.56, 0.42),
                border: Rgba::rgb(0.38, 0.10, 0.08),
                badge_text: Rgba::rgb(1.0, 0.96, 0.92),
                short_code: "L",
            },
            Self::MultiBall => PowerUpVisualSpec {
                fill: Rgba::rgb(0.88, 0.56, 0.18),
                highlight: Rgba::rgb(1.0, 0.80, 0.42),
                border: Rgba::rgb(0.38, 0.22, 0.06),
                badge_text: Rgba::rgb(0.12, 0.10, 0.08),
                short_code: "M",
            },
            Self::BonusScore => PowerUpVisualSpec {
                fill: Rgba::rgb(0.84, 0.72, 0.20),
                highlight: Rgba::rgb(1.0, 0.92, 0.52),
                border: Rgba::rgb(0.36, 0.30, 0.06),
                badge_text: Rgba::rgb(0.12, 0.11, 0.06),
                short_code: "$",
            },
            Self::IntegrityRepair => PowerUpVisualSpec {
                fill: Rgba::rgb(0.22, 0.68, 0.38),
                highlight: Rgba::rgb(0.50, 0.92, 0.64),
                border: Rgba::rgb(0.08, 0.30, 0.16),
                badge_text: Rgba::rgb(0.95, 1.0, 0.96),
                short_code: "+",
            },
        }
    }
}

/// Falling pickup entity moving downward toward the paddle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FallingPowerUp {
    pub kind: PowerUpKind,
    pub position: Vec2,
    pub velocity: Vec2,
    pub size: Vec2,
}

impl FallingPowerUp {
    pub const fn new(kind: PowerUpKind, position: Vec2, velocity: Vec2, size: Vec2) -> Self {
        Self {
            kind,
            position,
            velocity,
            size,
        }
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(
            self.position.x - self.size.x * 0.5,
            self.position.y - self.size.y * 0.5,
            self.size.x,
            self.size.y,
        )
    }
}

/// Active timed/stacked paddle module tracked for HUD display and gameplay modifiers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActiveModule {
    pub kind: PowerUpKind,
    pub remaining_seconds: f32,
    pub max_duration_seconds: f32,
    pub stacks: u8,
}

impl ActiveModule {
    /// Creates a new stack-1 active module with the given duration.
    pub fn new(kind: PowerUpKind, duration_seconds: f32) -> Self {
        let safe_duration = if duration_seconds.is_finite() && duration_seconds > 0.0 {
            duration_seconds
        } else {
            0.0
        };
        Self {
            kind,
            remaining_seconds: safe_duration,
            max_duration_seconds: safe_duration,
            stacks: if safe_duration > 0.0 { 1 } else { 0 },
        }
    }

    /// Returns `true` when this module still has positive remaining time and at least 1 stack.
    pub fn is_active(&self) -> bool {
        self.remaining_seconds.is_finite() && self.remaining_seconds > 0.0 && self.stacks > 0
    }

    /// Returns normalized remaining duration in `[0.0, 1.0]` for HUD timer bars.
    pub fn remaining_ratio(&self) -> f32 {
        if !self.remaining_seconds.is_finite()
            || !self.max_duration_seconds.is_finite()
            || self.max_duration_seconds <= 0.0
        {
            0.0
        } else {
            (self.remaining_seconds / self.max_duration_seconds).clamp(0.0, 1.0)
        }
    }

    /// Formats the HUD label for this active module, including stack level when stacked.
    pub fn hud_label(&self) -> Option<String> {
        let base = self.kind.module_label()?;
        match self.kind {
            PowerUpKind::BonusScore => {
                let mult = 1u32 + self.stacks.max(1) as u32;
                Some(format!("BONUS [x{mult}]"))
            }
            _ if self.stacks > 1 => Some(format!("{base} x{}", self.stacks)),
            _ => Some(base.to_string()),
        }
    }
}

/// Collection of currently active timed/stacked paddle modules.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ActiveModules {
    pub modules: Vec<ActiveModule>,
}

impl ActiveModules {
    /// Activates `kind` for `duration_seconds` or refreshes its remaining duration without
    /// increasing stack count.
    pub fn activate_or_refresh(&mut self, kind: PowerUpKind, duration_seconds: f32) {
        if !duration_seconds.is_finite() || duration_seconds <= 0.0 {
            return;
        }
        if let Some(existing) = self.modules.iter_mut().find(|m| m.kind == kind) {
            existing.remaining_seconds = existing.remaining_seconds.max(duration_seconds);
            existing.max_duration_seconds = existing
                .max_duration_seconds
                .max(existing.remaining_seconds);
            if existing.stacks == 0 {
                existing.stacks = 1;
            }
        } else {
            self.modules.push(ActiveModule::new(kind, duration_seconds));
        }
    }

    /// Activates `kind` at stack 1 for `duration_seconds`, or—if already active—increments
    /// its stack count up to `max_stacks` and extends its remaining duration by
    /// `stack_extension_seconds` (capped at `max_duration_seconds`).
    pub fn activate_or_stack(
        &mut self,
        kind: PowerUpKind,
        duration_seconds: f32,
        stack_extension_seconds: f32,
        max_duration_seconds: f32,
        max_stacks: u8,
    ) -> ActiveModule {
        let base_dur = if duration_seconds.is_finite() && duration_seconds > 0.0 {
            duration_seconds
        } else {
            0.0
        };
        let ext_dur = if stack_extension_seconds.is_finite() && stack_extension_seconds > 0.0 {
            stack_extension_seconds
        } else {
            0.0
        };
        let max_dur = if max_duration_seconds.is_finite() && max_duration_seconds >= base_dur {
            max_duration_seconds
        } else {
            base_dur
        };
        let stack_cap = max_stacks.max(1);

        if base_dur <= 0.0 {
            return ActiveModule::new(kind, 0.0);
        }

        if let Some(existing) = self.modules.iter_mut().find(|m| m.kind == kind) {
            existing.stacks = existing.stacks.saturating_add(1).min(stack_cap);
            existing.remaining_seconds = (existing.remaining_seconds + ext_dur)
                .max(base_dur)
                .min(max_dur);
            existing.max_duration_seconds = existing
                .max_duration_seconds
                .max(existing.remaining_seconds)
                .min(max_dur);
            *existing
        } else {
            let module = ActiveModule::new(kind, base_dur);
            self.modules.push(module);
            module
        }
    }

    /// Looks up the active module entry for `kind`, if present and not expired.
    pub fn get(&self, kind: PowerUpKind) -> Option<&ActiveModule> {
        self.modules
            .iter()
            .find(|m| m.kind == kind && m.is_active())
    }

    /// Returns the active stack count for `kind` (`0` when inactive).
    pub fn stacks(&self, kind: PowerUpKind) -> u8 {
        self.get(kind).map_or(0, |m| m.stacks)
    }

    /// Returns remaining active seconds for `kind` (`0.0` when inactive).
    pub fn remaining_seconds(&self, kind: PowerUpKind) -> f32 {
        self.get(kind).map_or(0.0, |m| m.remaining_seconds)
    }

    pub fn is_active(&self, kind: PowerUpKind) -> bool {
        self.get(kind).is_some()
    }

    /// Advances all active module timers by `dt` seconds and removes expired modules.
    pub fn tick(&mut self, dt: f32) {
        let _ = self.tick_and_collect_expired(dt);
    }

    /// Advances all active module timers by `dt` seconds, removing expired modules and
    /// returning the [`PowerUpKind`]s that expired on this step.
    pub fn tick_and_collect_expired(&mut self, dt: f32) -> Vec<PowerUpKind> {
        if !dt.is_finite() || dt <= 0.0 {
            return Vec::new();
        }
        let mut expired = Vec::new();
        self.modules.retain_mut(|module| {
            module.remaining_seconds -= dt;
            if module.remaining_seconds > 0.0 && module.stacks > 0 {
                true
            } else {
                expired.push(module.kind);
                false
            }
        });
        expired
    }

    pub fn clear(&mut self) {
        self.modules.clear();
    }
}
