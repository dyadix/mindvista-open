//! Data-driven sector/level blueprint parser, disk loader, and built-in sector catalog.
//!
//! Sector definitions are stored in human-readable `.sector` text files under `assets/sectors/`
//! and embedded at compile time via `include_str!` so desktop builds across Linux, Windows,
//! and macOS work regardless of working directory. External `.sector` strings or files can
//! also be parsed directly via [`SectorBlueprint::parse`] and [`load_sector_from_file`].

use std::fmt;
use std::path::Path;

use crate::levels::SectorDefinition;
use crate::levels::brick::BrickKind;
use crate::levels::layout::{
    SectorLayoutError, WallLayoutConfig, WallLayoutStyle, build_wall_bricks,
};
use crate::physics::PlayfieldBounds;

/// Canonical ASCII symbol representing an empty masonry cell in `.sector` layout blocks.
pub const EMPTY_CELL_SYMBOL: char = '.';

/// Embedded built-in industrial sector data sources in progression order.
pub const BUILTIN_SECTOR_SOURCES: [&str; 4] = [
    include_str!("../../assets/sectors/sector_03b_brick_fabrication.sector"),
    include_str!("../../assets/sectors/sector_04a_foundry_kiln.sector"),
    include_str!("../../assets/sectors/sector_05c_smelter_baffles.sector"),
    include_str!("../../assets/sectors/sector_06d_slag_reactor.sector"),
];

/// Errors produced while parsing a declarative `.sector` definition.
#[derive(Debug, Clone, PartialEq)]
pub enum SectorParseError {
    MissingField(&'static str),
    InvalidHeaderLine {
        line: usize,
    },
    UnknownField {
        line: usize,
        key: String,
    },
    InvalidFieldValue {
        line: usize,
        key: String,
        value: String,
    },
    EmptyLayout,
    UnknownBrickSymbol {
        line: usize,
        row: usize,
        col: usize,
        symbol: char,
    },
    RowWidthMismatch {
        line: usize,
        row: usize,
        expected: usize,
        actual: usize,
    },
    InvalidLayoutConfig(SectorLayoutError),
    NoDestructibleBricks,
}

impl fmt::Display for SectorParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingField(field) => write!(f, "missing required sector field '{field}'"),
            Self::InvalidHeaderLine { line } => {
                write!(f, "line {line}: expected 'key: value' header or 'layout:'")
            }
            Self::UnknownField { line, key } => {
                write!(f, "line {line}: unknown sector header field '{key}'")
            }
            Self::InvalidFieldValue { line, key, value } => {
                write!(f, "line {line}: invalid value '{value}' for field '{key}'")
            }
            Self::EmptyLayout => write!(f, "sector layout contains no brick rows"),
            Self::UnknownBrickSymbol {
                line,
                row,
                col,
                symbol,
            } => write!(
                f,
                "line {line} (row {row}, col {col}): unknown brick symbol '{symbol}'"
            ),
            Self::RowWidthMismatch {
                line,
                row,
                expected,
                actual,
            } => write!(
                f,
                "line {line} (row {row}): found {actual} cells, expected {expected}"
            ),
            Self::InvalidLayoutConfig(err) => write!(f, "{err}"),
            Self::NoDestructibleBricks => {
                write!(f, "sector layout must contain at least one destructible brick")
            }
        }
    }
}

impl std::error::Error for SectorParseError {}

/// Errors returned when loading a `.sector` file from disk.
#[derive(Debug)]
pub enum SectorLoadError {
    Io(std::io::Error),
    Parse(SectorParseError),
}

impl fmt::Display for SectorLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "failed to read sector file: {err}"),
            Self::Parse(err) => write!(f, "failed to parse sector file: {err}"),
        }
    }
}

impl std::error::Error for SectorLoadError {}

impl From<std::io::Error> for SectorLoadError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<SectorParseError> for SectorLoadError {
    fn from(err: SectorParseError) -> Self {
        Self::Parse(err)
    }
}

/// Declarative, resolution-independent blueprint for a game sector.
///
/// Can be parsed from text data and instantiated against any compatible [`PlayfieldBounds`].
#[derive(Debug, Clone, PartialEq)]
pub struct SectorBlueprint {
    pub code: String,
    pub title: String,
    pub layout: WallLayoutConfig,
    pub rows: Vec<Vec<Option<BrickKind>>>,
}

impl SectorBlueprint {
    /// Formatted sector banner matching the HUD header (`"SECTOR 03-B // BRICK FABRICATION"`).
    pub fn display_header(&self) -> String {
        format!("{} // {}", self.code, self.title)
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    pub fn total_brick_count(&self) -> usize {
        self.rows
            .iter()
            .flat_map(|row| row.iter())
            .filter(|cell| cell.is_some())
            .count()
    }

    pub fn destructible_brick_count(&self) -> usize {
        self.rows
            .iter()
            .flat_map(|row| row.iter())
            .filter_map(|cell| *cell)
            .filter(|kind| kind.is_destructible())
            .count()
    }

    pub fn indestructible_brick_count(&self) -> usize {
        self.rows
            .iter()
            .flat_map(|row| row.iter())
            .filter_map(|cell| *cell)
            .filter(|kind| !kind.is_destructible())
            .count()
    }

    /// Parses a `.sector` text definition into a validated [`SectorBlueprint`].
    pub fn parse(source: &str) -> Result<Self, SectorParseError> {
        let mut code: Option<String> = None;
        let mut title: Option<String> = None;
        let mut layout = WallLayoutConfig::default();
        let mut explicit_columns: Option<usize> = None;
        let mut in_layout = false;
        let mut raw_rows: Vec<(usize, Vec<Option<BrickKind>>)> = Vec::new();

        for (idx, raw_line) in source.lines().enumerate() {
            let line_num = idx + 1;
            let stripped = strip_comment(raw_line).trim();
            if stripped.is_empty() {
                continue;
            }

            if !in_layout {
                let Some((raw_key, raw_value)) = stripped.split_once(':') else {
                    return Err(SectorParseError::InvalidHeaderLine { line: line_num });
                };
                let key = raw_key.trim().to_ascii_lowercase();
                let value = raw_value.trim();

                match key.as_str() {
                    "layout" => {
                        if !value.is_empty() {
                            return Err(SectorParseError::InvalidFieldValue {
                                line: line_num,
                                key,
                                value: value.to_string(),
                            });
                        }
                        in_layout = true;
                    }
                    "code" => {
                        if value.is_empty() {
                            return Err(SectorParseError::InvalidFieldValue {
                                line: line_num,
                                key,
                                value: value.to_string(),
                            });
                        }
                        code = Some(value.to_string());
                    }
                    "title" => {
                        if value.is_empty() {
                            return Err(SectorParseError::InvalidFieldValue {
                                line: line_num,
                                key,
                                value: value.to_string(),
                            });
                        }
                        title = Some(value.to_string());
                    }
                    "style" => {
                        let parsed = WallLayoutStyle::parse(value).ok_or_else(|| {
                            SectorParseError::InvalidFieldValue {
                                line: line_num,
                                key: key.clone(),
                                value: value.to_string(),
                            }
                        })?;
                        layout.style = parsed;
                    }
                    "columns" => {
                        let parsed = value.parse::<usize>().map_err(|_| {
                            SectorParseError::InvalidFieldValue {
                                line: line_num,
                                key: key.clone(),
                                value: value.to_string(),
                            }
                        })?;
                        explicit_columns = Some(parsed);
                    }
                    "brick_height" => {
                        layout.brick_height = parse_f32_field(line_num, &key, value)?;
                    }
                    "gap_x" => {
                        layout.gap_x = parse_f32_field(line_num, &key, value)?;
                    }
                    "gap_y" => {
                        layout.gap_y = parse_f32_field(line_num, &key, value)?;
                    }
                    "margin_x" => {
                        layout.margin_x = parse_f32_field(line_num, &key, value)?;
                    }
                    "margin_top" => {
                        layout.margin_top = parse_f32_field(line_num, &key, value)?;
                    }
                    "min_bottom_clearance" => {
                        layout.min_bottom_clearance = parse_f32_field(line_num, &key, value)?;
                    }
                    _ => {
                        return Err(SectorParseError::UnknownField {
                            line: line_num,
                            key,
                        });
                    }
                }
            } else {
                let row_idx = raw_rows.len();
                let mut cells = Vec::new();
                for ch in stripped.chars().filter(|c| !c.is_whitespace()) {
                    let col_idx = cells.len();
                    if ch == EMPTY_CELL_SYMBOL {
                        cells.push(None);
                    } else if let Some(kind) = BrickKind::from_symbol(ch) {
                        cells.push(Some(kind));
                    } else {
                        return Err(SectorParseError::UnknownBrickSymbol {
                            line: line_num,
                            row: row_idx,
                            col: col_idx,
                            symbol: ch,
                        });
                    }
                }
                raw_rows.push((line_num, cells));
            }
        }

        let code = code.ok_or(SectorParseError::MissingField("code"))?;
        let title = title.ok_or(SectorParseError::MissingField("title"))?;

        if !in_layout || raw_rows.is_empty() {
            return Err(SectorParseError::EmptyLayout);
        }

        layout.columns = explicit_columns.unwrap_or_else(|| raw_rows[0].1.len());
        layout
            .validate()
            .map_err(SectorParseError::InvalidLayoutConfig)?;

        let mut rows = Vec::with_capacity(raw_rows.len());
        let mut destructible_count = 0usize;

        for (row_idx, (line_num, cells)) in raw_rows.into_iter().enumerate() {
            let expected = layout.expected_slots_for_row(row_idx);
            if cells.len() != expected {
                return Err(SectorParseError::RowWidthMismatch {
                    line: line_num,
                    row: row_idx,
                    expected,
                    actual: cells.len(),
                });
            }
            destructible_count += cells
                .iter()
                .filter_map(|c| *c)
                .filter(|k| k.is_destructible())
                .count();
            rows.push(cells);
        }

        if destructible_count == 0 {
            return Err(SectorParseError::NoDestructibleBricks);
        }

        Ok(Self {
            code,
            title,
            layout,
            rows,
        })
    }

    /// Instantiates this blueprint into a playable [`SectorDefinition`] with positioned bricks
    /// inside `playfield`.
    pub fn instantiate(
        &self,
        playfield: &PlayfieldBounds,
    ) -> Result<SectorDefinition, SectorLayoutError> {
        let (_, bricks) = build_wall_bricks(&self.rows, &self.layout, playfield)?;
        Ok(SectorDefinition {
            code: self.code.clone(),
            title: self.title.clone(),
            layout: self.layout,
            bricks,
        })
    }
}

/// Loads and parses a `.sector` blueprint file from disk.
pub fn load_sector_from_file(path: impl AsRef<Path>) -> Result<SectorBlueprint, SectorLoadError> {
    let contents = std::fs::read_to_string(path)?;
    Ok(SectorBlueprint::parse(&contents)?)
}

/// Ordered collection of data-driven sector blueprints forming the campaign progression.
#[derive(Debug, Clone, PartialEq)]
pub struct SectorCatalog {
    sectors: Vec<SectorBlueprint>,
}

impl SectorCatalog {
    /// Parses and returns the built-in industrial sector progression starting with
    /// `SECTOR 03-B // BRICK FABRICATION`.
    pub fn builtin() -> Self {
        Self::from_sources(BUILTIN_SECTOR_SOURCES)
            .expect("built-in .sector assets must always parse cleanly")
    }

    /// Builds a catalog from an iterator of `.sector` text sources.
    pub fn from_sources<'a>(
        sources: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self, SectorParseError> {
        let mut sectors = Vec::new();
        for src in sources {
            sectors.push(SectorBlueprint::parse(src)?);
        }
        Ok(Self { sectors })
    }

    /// Wraps pre-constructed blueprints into a catalog.
    pub fn from_blueprints(sectors: Vec<SectorBlueprint>) -> Self {
        Self { sectors }
    }

    pub fn len(&self) -> usize {
        self.sectors.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sectors.is_empty()
    }

    pub fn blueprints(&self) -> &[SectorBlueprint] {
        &self.sectors
    }

    pub fn get(&self, index: usize) -> Option<&SectorBlueprint> {
        self.sectors.get(index)
    }

    /// Looks up a sector by its code (case-insensitive, e.g. `"SECTOR 03-B"`).
    pub fn find_by_code(&self, code: &str) -> Option<(usize, &SectorBlueprint)> {
        self.sectors
            .iter()
            .enumerate()
            .find(|(_, bp)| bp.code.eq_ignore_ascii_case(code.trim()))
    }

    /// Instantiates the sector at `index` for `playfield`.
    pub fn instantiate(
        &self,
        index: usize,
        playfield: &PlayfieldBounds,
    ) -> Option<Result<SectorDefinition, SectorLayoutError>> {
        self.sectors
            .get(index)
            .map(|bp| bp.instantiate(playfield))
    }
}

impl Default for SectorCatalog {
    fn default() -> Self {
        Self::builtin()
    }
}

fn strip_comment(line: &str) -> &str {
    match line.find('#') {
        Some(idx) => &line[..idx],
        None => line,
    }
}

fn parse_f32_field(line: usize, key: &str, value: &str) -> Result<f32, SectorParseError> {
    let parsed = value
        .parse::<f32>()
        .map_err(|_| SectorParseError::InvalidFieldValue {
            line,
            key: key.to_string(),
            value: value.to_string(),
        })?;
    if !parsed.is_finite() {
        return Err(SectorParseError::InvalidFieldValue {
            line,
            key: key.to_string(),
            value: value.to_string(),
        });
    }
    Ok(parsed)
}
