//! Brick definitions, staggered running-bond wall layouts, data-driven sector blueprints,
//! and sector progression state.

pub mod brick;
pub mod layout;
pub mod sector_data;

pub use brick::{
    Brick, BrickDamageState, BrickDurability, BrickHitOutcome, BrickKind, BrickSpec,
    BrickSurfaceDetail, BrickVisualSpec, Rgba,
};
pub use layout::{
    DEFAULT_BRICK_GAP_X, DEFAULT_BRICK_GAP_Y, DEFAULT_BRICK_HEIGHT, DEFAULT_MIN_BOTTOM_CLEARANCE,
    DEFAULT_WALL_COLUMNS, DEFAULT_WALL_MARGIN_TOP, DEFAULT_WALL_MARGIN_X, SectorLayoutError,
    WallLayoutConfig, WallLayoutMetrics, WallLayoutStyle, build_wall_bricks,
};
pub use sector_data::{
    BUILTIN_SECTOR_SOURCES, EMPTY_CELL_SYMBOL, SectorBlueprint, SectorCatalog, SectorLoadError,
    SectorParseError, load_sector_from_file,
};

use crate::physics::PlayfieldBounds;

/// Instantiated definition for a game sector (level) bound to a specific playfield.
#[derive(Debug, Clone, PartialEq)]
pub struct SectorDefinition {
    pub code: String,
    pub title: String,
    pub layout: WallLayoutConfig,
    pub bricks: Vec<Brick>,
}

impl SectorDefinition {
    /// Instantiates a [`SectorDefinition`] from a declarative [`SectorBlueprint`].
    pub fn from_blueprint(
        blueprint: &SectorBlueprint,
        playfield: &PlayfieldBounds,
    ) -> Result<Self, SectorLayoutError> {
        blueprint.instantiate(playfield)
    }

    /// Instantiates the opening built-in sector (`SECTOR 03-B // BRICK FABRICATION`)
    /// fitted to `playfield`.
    pub fn default_for_playfield(playfield: &PlayfieldBounds) -> Self {
        SectorCatalog::builtin()
            .instantiate(0, playfield)
            .expect("built-in catalog must contain sector 0")
            .expect("opening built-in sector must fit the target playfield")
    }

    /// Empty placeholder sector metadata matching the industrial theme.
    pub fn initial_placeholder() -> Self {
        Self {
            code: "SECTOR 03-B".to_string(),
            title: "BRICK FABRICATION".to_string(),
            layout: WallLayoutConfig::default(),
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
