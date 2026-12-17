//! Brick definitions, staggered wall layout descriptors, and sector progression state.

use crate::physics::{BrickCollider, Rect};

/// Brick archetypes inspired by the industrial brickwall theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrickKind {
    /// Standard terracotta brick (1 HP).
    Terracotta,
    /// Reinforced stone brick (multi-HP with visible cracked state).
    ReinforcedStone,
    /// Riveted metal plate brick (high HP).
    RivetedMetal,
    /// Indestructible steel grate obstacle.
    SteelGrate,
}

impl BrickKind {
    /// Default hit points for this brick kind (`0` means indestructible).
    pub const fn max_hp(self) -> u8 {
        match self {
            Self::Terracotta => 1,
            Self::ReinforcedStone => 2,
            Self::RivetedMetal => 3,
            Self::SteelGrate => 0,
        }
    }

    /// Base score awarded when this brick is destroyed.
    pub const fn base_points(self) -> u32 {
        match self {
            Self::Terracotta => 100,
            Self::ReinforcedStone => 200,
            Self::RivetedMetal => 500,
            Self::SteelGrate => 0,
        }
    }

    /// Whether this brick can be destroyed to advance sector completion.
    pub const fn is_destructible(self) -> bool {
        !matches!(self, Self::SteelGrate)
    }
}

/// Individual brick instance placed inside the playfield.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Brick {
    pub kind: BrickKind,
    pub bounds: Rect,
    pub hp: u8,
    pub max_hp: u8,
}

impl Brick {
    pub const fn new(kind: BrickKind, bounds: Rect) -> Self {
        let max_hp = kind.max_hp();
        Self {
            kind,
            bounds,
            hp: max_hp,
            max_hp,
        }
    }

    pub const fn is_destructible(&self) -> bool {
        self.kind.is_destructible()
    }

    pub const fn is_alive(&self) -> bool {
        !self.is_destructible() || self.hp > 0
    }

    /// Applies one hit of damage to this brick.
    ///
    /// Destructible bricks decrement `hp` by 1 and return `true` on the hit that destroys them.
    /// Indestructible bricks (`SteelGrate`) and already-destroyed bricks return `false`.
    pub fn apply_hit(&mut self) -> bool {
        if !self.is_destructible() || self.hp == 0 {
            return false;
        }
        self.hp -= 1;
        self.hp == 0
    }
}

impl BrickCollider for Brick {
    fn is_solid(&self) -> bool {
        self.is_alive()
    }

    fn collider_bounds(&self) -> Rect {
        self.bounds
    }

    fn on_ball_hit(&mut self) -> bool {
        self.apply_hit()
    }
}

/// Static definition for a game sector (level).
#[derive(Debug, Clone, PartialEq)]
pub struct SectorDefinition {
    pub code: String,
    pub title: String,
    pub bricks: Vec<Brick>,
}

impl SectorDefinition {
    /// Initial placeholder sector metadata matching the industrial theme.
    pub fn initial_placeholder() -> Self {
        Self {
            code: "SECTOR 03-B".to_string(),
            title: "BRICK FABRICATION".to_string(),
            bricks: Vec::new(),
        }
    }

    pub fn display_header(&self) -> String {
        format!("{} // {}", self.code, self.title)
    }
}

/// Tracks destructible brick completion within the active sector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SectorProgress {
    pub total_destructible: usize,
    pub destroyed: usize,
}

impl SectorProgress {
    pub fn from_bricks(bricks: &[Brick]) -> Self {
        let total_destructible = bricks.iter().filter(|b| b.is_destructible()).count();
        let destroyed = bricks
            .iter()
            .filter(|b| b.is_destructible() && !b.is_alive())
            .count();
        Self {
            total_destructible,
            destroyed,
        }
    }

    /// Completion fraction in `[0.0, 1.0]`.
    pub fn ratio(&self) -> f32 {
        if self.total_destructible == 0 {
            0.0
        } else {
            (self.destroyed as f32 / self.total_destructible as f32).clamp(0.0, 1.0)
        }
    }

    pub fn is_cleared(&self) -> bool {
        self.total_destructible > 0 && self.destroyed >= self.total_destructible
    }
}
