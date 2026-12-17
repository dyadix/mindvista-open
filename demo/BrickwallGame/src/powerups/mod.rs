//! Standard arcade falling power-ups, drop spawning/motion/collection, and active paddle modules.

pub mod drops;

pub use drops::{
    CollectedPowerUp, DEFAULT_DROP_RNG_SEED, DEFAULT_MAX_CONCURRENT_POWERUPS,
    DEFAULT_POWERUP_FALL_SPEED, DEFAULT_POWERUP_GRAVITY, DEFAULT_POWERUP_HEIGHT,
    DEFAULT_POWERUP_MAX_FALL_SPEED, DEFAULT_POWERUP_WIDTH, DropRng, PowerUpDropConfig,
    PowerUpDropWeights, PowerUpStepEvents, PowerUpStepOutcome, spawn_powerup_at,
    step_falling_powerup, step_falling_powerups, try_spawn_powerup_from_brick,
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
            Self::MultiBall | Self::BonusScore | Self::IntegrityRepair => None,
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

/// Active timed paddle module tracked for HUD display and gameplay modifiers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActiveModule {
    pub kind: PowerUpKind,
    pub remaining_seconds: f32,
}

/// Collection of currently active timed paddle modules.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ActiveModules {
    pub modules: Vec<ActiveModule>,
}

impl ActiveModules {
    pub fn activate_or_refresh(&mut self, kind: PowerUpKind, duration_seconds: f32) {
        if let Some(existing) = self.modules.iter_mut().find(|m| m.kind == kind) {
            existing.remaining_seconds = existing.remaining_seconds.max(duration_seconds);
        } else {
            self.modules.push(ActiveModule {
                kind,
                remaining_seconds: duration_seconds,
            });
        }
    }

    pub fn is_active(&self, kind: PowerUpKind) -> bool {
        self.modules
            .iter()
            .any(|m| m.kind == kind && m.remaining_seconds > 0.0)
    }

    pub fn tick(&mut self, dt: f32) {
        for module in &mut self.modules {
            module.remaining_seconds -= dt;
        }
        self.modules.retain(|m| m.remaining_seconds > 0.0);
    }

    pub fn clear(&mut self) {
        self.modules.clear();
    }
}
