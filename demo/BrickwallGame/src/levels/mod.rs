//! Brick definitions, staggered wall layout descriptors, and sector progression state.

pub mod brick;

pub use brick::{
    Brick, BrickDamageState, BrickDurability, BrickHitOutcome, BrickKind, BrickSpec,
    BrickSurfaceDetail, BrickVisualSpec, Rgba,
};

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
