//! Staggered running-bond brick wall geometry and layout instantiation.
//!
//! Translates declarative row/column brick blueprints into positioned [`Brick`] instances
//! bounded strictly inside a [`PlayfieldBounds`]. The default [`WallLayoutStyle::RunningBond`]
//! matches the industrial masonry wall in `Screenshot.jpeg`:
//! - Even rows (`0, 2, 4, ...`) contain `columns` full-width bricks flush with both margins.
//! - Odd rows (`1, 3, 5, ...`) are staggered by half a brick pitch with half-width end-cap
//!   bricks on the left and right margins (`columns + 1` slots), so every vertical mortar seam
//!   aligns with the horizontal center of the adjacent row's bricks while keeping flush edges.
//!
//! Kept 100% decoupled from Macroquad for headless cross-platform unit testing.

use std::fmt;

use crate::levels::brick::{Brick, BrickKind};
use crate::physics::{PlayfieldBounds, Rect};

/// Default number of full-width bricks on even rows (matches the 11-brick span in `Screenshot.jpeg`).
pub const DEFAULT_WALL_COLUMNS: usize = 11;
/// Default left/right inset from the playfield inner walls to the masonry wall edges.
pub const DEFAULT_WALL_MARGIN_X: f32 = 12.0;
/// Default top inset from the playfield top wall to the top masonry course.
pub const DEFAULT_WALL_MARGIN_TOP: f32 = 12.0;
/// Default brick height in virtual coordinates (yields an exact 80x34 masonry brick on 1280x720).
pub const DEFAULT_BRICK_HEIGHT: f32 = 34.0;
/// Default horizontal mortar gap between adjacent bricks.
pub const DEFAULT_BRICK_GAP_X: f32 = 4.0;
/// Default vertical mortar gap between brick courses.
pub const DEFAULT_BRICK_GAP_Y: f32 = 4.0;
/// Default minimum vertical clearance kept between the bottom masonry row and the playfield floor.
pub const DEFAULT_MIN_BOTTOM_CLEARANCE: f32 = 120.0;

/// Horizontal alignment pattern across consecutive brick courses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum WallLayoutStyle {
    /// Traditional flush running bond: even rows hold `columns` full bricks; odd rows hold a
    /// left half-brick, `columns - 1` full bricks shifted by half a pitch, and a right half-brick.
    #[default]
    RunningBond,
    /// Staggered running bond without half-bricks: even rows hold `columns` full bricks;
    /// odd rows hold `columns - 1` full bricks centered with a half-pitch inset on both sides.
    StaggeredFullOnly,
    /// Vertically aligned rectangular grid: every row holds `columns` full bricks.
    UniformGrid,
}

impl WallLayoutStyle {
    /// Canonical lowercase identifier used in `.sector` data files.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RunningBond => "running_bond",
            Self::StaggeredFullOnly => "staggered_full_only",
            Self::UniformGrid => "uniform_grid",
        }
    }

    /// Parses a layout style identifier (case-insensitive).
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "running_bond" | "running-bond" | "runningbond" => Some(Self::RunningBond),
            "staggered_full_only" | "staggered-full-only" | "staggered" => {
                Some(Self::StaggeredFullOnly)
            }
            "uniform_grid" | "uniform-grid" | "uniform" | "grid" => Some(Self::UniformGrid),
            _ => None,
        }
    }

    /// Returns `true` when odd rows are horizontally shifted by half a brick pitch.
    pub const fn is_staggered(self) -> bool {
        matches!(self, Self::RunningBond | Self::StaggeredFullOnly)
    }

    /// Returns `true` when odd rows include flush half-width end-cap bricks at both margins.
    pub const fn uses_half_end_caps(self) -> bool {
        matches!(self, Self::RunningBond)
    }
}

/// Geometry configuration controlling how a brick blueprint is laid out inside a playfield.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WallLayoutConfig {
    pub style: WallLayoutStyle,
    pub columns: usize,
    pub margin_x: f32,
    pub margin_top: f32,
    pub brick_height: f32,
    pub gap_x: f32,
    pub gap_y: f32,
    pub min_bottom_clearance: f32,
}

impl WallLayoutConfig {
    /// Default running-bond layout tuned to `PlayfieldBounds::default_virtual()` (`944x600`),
    /// producing exact integer dimensions (`full = 80x34`, `half = 38x34`, `gap = 4`).
    pub const fn running_bond_default() -> Self {
        Self {
            style: WallLayoutStyle::RunningBond,
            columns: DEFAULT_WALL_COLUMNS,
            margin_x: DEFAULT_WALL_MARGIN_X,
            margin_top: DEFAULT_WALL_MARGIN_TOP,
            brick_height: DEFAULT_BRICK_HEIGHT,
            gap_x: DEFAULT_BRICK_GAP_X,
            gap_y: DEFAULT_BRICK_GAP_Y,
            min_bottom_clearance: DEFAULT_MIN_BOTTOM_CLEARANCE,
        }
    }

    /// Number of cell slots expected for row `row` (0-indexed from the top course).
    pub const fn expected_slots_for_row(&self, row: usize) -> usize {
        match self.style {
            WallLayoutStyle::RunningBond => {
                if row % 2 == 0 {
                    self.columns
                } else {
                    self.columns + 1
                }
            }
            WallLayoutStyle::StaggeredFullOnly => {
                if row % 2 == 0 {
                    self.columns
                } else {
                    self.columns.saturating_sub(1)
                }
            }
            WallLayoutStyle::UniformGrid => self.columns,
        }
    }

    /// Returns `true` if `(row, col)` corresponds to a half-width running-bond end-cap brick.
    pub const fn is_half_slot(&self, row: usize, col: usize) -> bool {
        matches!(self.style, WallLayoutStyle::RunningBond)
            && row % 2 == 1
            && (col == 0 || col == self.columns)
    }

    /// Validates configuration parameters independent of a specific playfield.
    pub fn validate(&self) -> Result<(), SectorLayoutError> {
        if self.columns == 0 {
            return Err(SectorLayoutError::InvalidConfig("columns must be >= 1"));
        }
        if matches!(self.style, WallLayoutStyle::StaggeredFullOnly) && self.columns < 2 {
            return Err(SectorLayoutError::InvalidConfig(
                "staggered_full_only layout requires columns >= 2",
            ));
        }
        if !self.margin_x.is_finite() || self.margin_x < 0.0 {
            return Err(SectorLayoutError::InvalidConfig(
                "margin_x must be finite and >= 0",
            ));
        }
        if !self.margin_top.is_finite() || self.margin_top < 0.0 {
            return Err(SectorLayoutError::InvalidConfig(
                "margin_top must be finite and >= 0",
            ));
        }
        if !self.brick_height.is_finite() || self.brick_height <= 0.0 {
            return Err(SectorLayoutError::InvalidConfig(
                "brick_height must be finite and > 0",
            ));
        }
        if !self.gap_x.is_finite() || self.gap_x < 0.0 {
            return Err(SectorLayoutError::InvalidConfig(
                "gap_x must be finite and >= 0",
            ));
        }
        if !self.gap_y.is_finite() || self.gap_y < 0.0 {
            return Err(SectorLayoutError::InvalidConfig(
                "gap_y must be finite and >= 0",
            ));
        }
        if !self.min_bottom_clearance.is_finite() || self.min_bottom_clearance < 0.0 {
            return Err(SectorLayoutError::InvalidConfig(
                "min_bottom_clearance must be finite and >= 0",
            ));
        }
        Ok(())
    }

    /// Computes concrete wall geometry metrics for `playfield`.
    pub fn compute_metrics(
        &self,
        playfield: &PlayfieldBounds,
    ) -> Result<WallLayoutMetrics, SectorLayoutError> {
        self.validate()?;

        let area = playfield.area;
        if !area.x.is_finite()
            || !area.y.is_finite()
            || !area.width.is_finite()
            || !area.height.is_finite()
            || area.width <= 0.0
            || area.height <= 0.0
        {
            return Err(SectorLayoutError::InvalidPlayfield);
        }

        let wall_left = playfield.left() + self.margin_x;
        let wall_top = playfield.top() + self.margin_top;
        let wall_width = area.width - self.margin_x * 2.0;
        let max_wall_bottom = playfield.bottom() - self.min_bottom_clearance;

        if wall_width <= 0.0 || max_wall_bottom <= wall_top {
            return Err(SectorLayoutError::InvalidPlayfield);
        }

        let total_gaps = (self.columns.saturating_sub(1) as f32) * self.gap_x;
        let full_brick_width = (wall_width - total_gaps) / (self.columns as f32);
        let half_brick_width = (full_brick_width - self.gap_x) * 0.5;

        if !full_brick_width.is_finite()
            || full_brick_width <= 0.0
            || (self.style.uses_half_end_caps()
                && (!half_brick_width.is_finite() || half_brick_width <= 0.0))
        {
            return Err(SectorLayoutError::DegenerateBrickDimensions {
                full_width: full_brick_width,
                half_width: half_brick_width,
            });
        }

        Ok(WallLayoutMetrics {
            style: self.style,
            columns: self.columns,
            wall_left,
            wall_top,
            wall_width,
            full_brick_width,
            half_brick_width,
            brick_height: self.brick_height,
            gap_x: self.gap_x,
            gap_y: self.gap_y,
            pitch_x: full_brick_width + self.gap_x,
            pitch_y: self.brick_height + self.gap_y,
            max_wall_bottom,
        })
    }
}

impl Default for WallLayoutConfig {
    fn default() -> Self {
        Self::running_bond_default()
    }
}

/// Concrete resolved pixel/virtual metrics for placing bricks inside a playfield.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WallLayoutMetrics {
    pub style: WallLayoutStyle,
    pub columns: usize,
    pub wall_left: f32,
    pub wall_top: f32,
    pub wall_width: f32,
    pub full_brick_width: f32,
    pub half_brick_width: f32,
    pub brick_height: f32,
    pub gap_x: f32,
    pub gap_y: f32,
    pub pitch_x: f32,
    pub pitch_y: f32,
    pub max_wall_bottom: f32,
}

impl WallLayoutMetrics {
    /// Right X coordinate of the flush masonry wall boundary.
    pub fn wall_right(&self) -> f32 {
        self.wall_left + self.wall_width
    }

    /// Number of brick slots on `row`.
    pub const fn expected_slots_for_row(&self, row: usize) -> usize {
        match self.style {
            WallLayoutStyle::RunningBond => {
                if row % 2 == 0 {
                    self.columns
                } else {
                    self.columns + 1
                }
            }
            WallLayoutStyle::StaggeredFullOnly => {
                if row % 2 == 0 {
                    self.columns
                } else {
                    self.columns.saturating_sub(1)
                }
            }
            WallLayoutStyle::UniformGrid => self.columns,
        }
    }

    /// Returns `true` if `(row, col)` is a half-width running-bond end-cap slot.
    pub const fn is_half_slot(&self, row: usize, col: usize) -> bool {
        matches!(self.style, WallLayoutStyle::RunningBond)
            && row % 2 == 1
            && (col == 0 || col == self.columns)
    }

    /// Bottom Y coordinate reached by a wall containing `row_count` rows.
    pub fn wall_bottom_for_rows(&self, row_count: usize) -> f32 {
        if row_count == 0 {
            self.wall_top
        } else {
            self.wall_top
                + (row_count as f32) * self.brick_height
                + ((row_count - 1) as f32) * self.gap_y
        }
    }

    /// Computes the bounding rectangle of the brick slot at `(row, col)`.
    ///
    /// Returns `None` if `col` is out of bounds for `row`.
    pub fn slot_rect(&self, row: usize, col: usize) -> Option<Rect> {
        let slots = self.expected_slots_for_row(row);
        if col >= slots {
            return None;
        }

        let y = self.wall_top + (row as f32) * self.pitch_y;
        let is_odd = row % 2 == 1;

        let (x, width) = match self.style {
            WallLayoutStyle::UniformGrid => (
                self.wall_left + (col as f32) * self.pitch_x,
                self.full_brick_width,
            ),
            WallLayoutStyle::RunningBond => {
                if !is_odd {
                    (
                        self.wall_left + (col as f32) * self.pitch_x,
                        self.full_brick_width,
                    )
                } else if col == 0 {
                    (self.wall_left, self.half_brick_width)
                } else if col == self.columns {
                    // Flush against the right margin without accumulated floating-point drift.
                    (
                        self.wall_right() - self.half_brick_width,
                        self.half_brick_width,
                    )
                } else {
                    // Center of full brick `col` aligns exactly over the mortar seam between
                    // even-row brick `col - 1` and even-row brick `col`.
                    (
                        self.wall_left + 0.5 * self.pitch_x + ((col - 1) as f32) * self.pitch_x,
                        self.full_brick_width,
                    )
                }
            }
            WallLayoutStyle::StaggeredFullOnly => {
                if !is_odd {
                    (
                        self.wall_left + (col as f32) * self.pitch_x,
                        self.full_brick_width,
                    )
                } else {
                    (
                        self.wall_left + 0.5 * self.pitch_x + (col as f32) * self.pitch_x,
                        self.full_brick_width,
                    )
                }
            }
        };

        Some(Rect::new(x, y, width, self.brick_height))
    }
}

/// Errors returned when validating or instantiating a brick wall layout inside a playfield.
#[derive(Debug, Clone, PartialEq)]
pub enum SectorLayoutError {
    InvalidConfig(&'static str),
    InvalidPlayfield,
    DegenerateBrickDimensions { full_width: f32, half_width: f32 },
    RowWidthMismatch {
        row: usize,
        expected: usize,
        actual: usize,
    },
    ExceedsPlayfieldHeight { wall_bottom: f32, max_bottom: f32 },
    NoDestructibleBricks,
}

impl fmt::Display for SectorLayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(msg) => write!(f, "invalid wall layout config: {msg}"),
            Self::InvalidPlayfield => write!(f, "playfield dimensions cannot host brick wall"),
            Self::DegenerateBrickDimensions {
                full_width,
                half_width,
            } => write!(
                f,
                "brick dimensions are non-positive (full_width={full_width}, half_width={half_width})"
            ),
            Self::RowWidthMismatch {
                row,
                expected,
                actual,
            } => write!(
                f,
                "layout row {row} has {actual} slots, expected {expected}"
            ),
            Self::ExceedsPlayfieldHeight {
                wall_bottom,
                max_bottom,
            } => write!(
                f,
                "brick wall bottom ({wall_bottom:.1}) exceeds allowed playfield height ({max_bottom:.1})"
            ),
            Self::NoDestructibleBricks => {
                write!(f, "sector layout must contain at least one destructible brick")
            }
        }
    }
}

impl std::error::Error for SectorLayoutError {}

/// Instantiates a declarative row/column grid into positioned [`Brick`] entities
/// inside `playfield` according to `layout`.
pub fn build_wall_bricks(
    rows: &[Vec<Option<BrickKind>>],
    layout: &WallLayoutConfig,
    playfield: &PlayfieldBounds,
) -> Result<(WallLayoutMetrics, Vec<Brick>), SectorLayoutError> {
    let metrics = layout.compute_metrics(playfield)?;

    let wall_bottom = metrics.wall_bottom_for_rows(rows.len());
    if wall_bottom > metrics.max_wall_bottom + 1e-3 {
        return Err(SectorLayoutError::ExceedsPlayfieldHeight {
            wall_bottom,
            max_bottom: metrics.max_wall_bottom,
        });
    }

    let mut bricks = Vec::new();
    let mut destructible_count = 0usize;

    for (row_idx, row_cells) in rows.iter().enumerate() {
        let expected = metrics.expected_slots_for_row(row_idx);
        if row_cells.len() != expected {
            return Err(SectorLayoutError::RowWidthMismatch {
                row: row_idx,
                expected,
                actual: row_cells.len(),
            });
        }

        for (col_idx, cell) in row_cells.iter().enumerate() {
            if let Some(kind) = *cell {
                let bounds = metrics.slot_rect(row_idx, col_idx).ok_or(
                    SectorLayoutError::RowWidthMismatch {
                        row: row_idx,
                        expected,
                        actual: row_cells.len(),
                    },
                )?;
                if kind.is_destructible() {
                    destructible_count += 1;
                }
                bricks.push(Brick::new(kind, bounds));
            }
        }
    }

    if destructible_count == 0 {
        return Err(SectorLayoutError::NoDestructibleBricks);
    }

    Ok((metrics, bricks))
}
