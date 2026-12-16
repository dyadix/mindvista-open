//! Standard arcade falling power-ups and timed active paddle modules.

use crate::physics::{Rect, Vec2};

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
    /// Short HUD label for active timed modules.
    pub const fn module_label(self) -> Option<&'static str> {
        match self {
            Self::OversizedBeam => Some("OVERSIZED [BEAM]"),
            Self::LaserExt => Some("LASER [EXT]"),
            Self::MultiBall | Self::BonusScore | Self::IntegrityRepair => None,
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
