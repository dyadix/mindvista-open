//! Destructible brick completion tracking and sector clear / next-level transition state.
//!
//! Pure game logic module decoupled from Macroquad rendering so progress percentage
//! calculation, sector completion detection, and catalog progression transitions can be
//! verified deterministically in headless unit tests.

use crate::levels::brick::Brick;
use crate::levels::sector_data::SectorCatalog;

/// Default delay (in seconds) before `GamePhase::SectorClear` automatically advances
/// to the next sector if the player does not press Space/Click sooner.
pub const DEFAULT_SECTOR_CLEAR_AUTO_ADVANCE_SECONDS: f32 = 2.5;

/// Tracks destructible brick completion within the active sector.
///
/// Indestructible bricks (such as `SteelGrate`) are excluded from both total and
/// destroyed counts so sectors clear once every destructible brick is broken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SectorProgress {
    pub total_destructible: usize,
    pub destroyed: usize,
}

impl SectorProgress {
    /// Computes progress directly from the live brick slice.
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

    /// Number of alive destructible bricks still remaining in the sector.
    pub fn remaining(&self) -> usize {
        self.total_destructible.saturating_sub(self.destroyed)
    }

    /// Completion fraction in `[0.0, 1.0]`.
    pub fn ratio(&self) -> f32 {
        if self.total_destructible == 0 {
            0.0
        } else {
            (self.destroyed as f32 / self.total_destructible as f32).clamp(0.0, 1.0)
        }
    }

    /// Exact completion percentage in `[0.0, 100.0]`.
    pub fn percentage(&self) -> f32 {
        self.ratio() * 100.0
    }

    /// Whole-number display percentage in `0..=100`.
    ///
    /// Guarantees `100` is returned if and only if [`Self::is_cleared`] is `true`,
    /// capping near-complete sectors (e.g. 99.6% with 1 brick left) at `99%` so the
    /// HUD never reports 100% before the sector is actually cleared.
    pub fn percentage_rounded(&self) -> u8 {
        if self.total_destructible == 0 {
            return 0;
        }
        if self.is_cleared() {
            return 100;
        }
        (self.percentage().round() as u8).min(99)
    }

    /// Returns `true` when the sector has at least one destructible brick and all of them
    /// have been destroyed.
    pub fn is_cleared(&self) -> bool {
        self.total_destructible > 0 && self.destroyed >= self.total_destructible
    }
}

/// Configuration controlling how sector clear transitions advance through a [`SectorCatalog`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectorProgressionConfig {
    /// Optional automatic transition delay (seconds) during `GamePhase::SectorClear`.
    /// When `None`, the game waits for explicit player confirmation (`launch_or_fire`).
    pub auto_advance_delay: Option<f32>,
    /// When `true`, clearing the final sector in the catalog wraps back to sector `0`
    /// and increments `campaign_cycle` for endless arcade play.
    pub loop_catalog: bool,
}

impl SectorProgressionConfig {
    /// Returns a sanitized non-negative finite auto-advance delay, if configured.
    pub fn sanitized_auto_advance_delay(&self) -> Option<f32> {
        self.auto_advance_delay.map(|d| {
            if d.is_finite() {
                d.max(0.0)
            } else {
                DEFAULT_SECTOR_CLEAR_AUTO_ADVANCE_SECONDS
            }
        })
    }
}

impl Default for SectorProgressionConfig {
    fn default() -> Self {
        Self {
            auto_advance_delay: Some(DEFAULT_SECTOR_CLEAR_AUTO_ADVANCE_SECONDS),
            loop_catalog: true,
        }
    }
}

/// Resolved destination sector for a next-level transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextSectorTarget {
    pub index: usize,
    pub code: String,
    pub title: String,
    /// `true` if advancing to this target completes a full pass through the catalog
    /// and loops back to the first sector.
    pub wrapped_cycle: bool,
}

impl NextSectorTarget {
    pub fn display_header(&self) -> String {
        format!("{} // {}", self.code, self.title)
    }
}

/// Resolves which sector in `catalog` follows `current_index`.
///
/// Returns `None` when the catalog is empty or when `current_index` is at (or past)
/// the last sector and `loop_catalog` is `false`.
pub fn resolve_next_sector(
    catalog: &SectorCatalog,
    current_index: usize,
    loop_catalog: bool,
) -> Option<NextSectorTarget> {
    let count = catalog.len();
    if count == 0 {
        return None;
    }

    let next_idx = current_index.saturating_add(1);
    let (target_index, wrapped_cycle) = if next_idx < count {
        (next_idx, false)
    } else if loop_catalog {
        (0, true)
    } else {
        return None;
    };

    let blueprint = catalog.get(target_index)?;
    Some(NextSectorTarget {
        index: target_index,
        code: blueprint.code.clone(),
        title: blueprint.title.clone(),
        wrapped_cycle,
    })
}

/// Active transition metadata captured when a sector is cleared.
#[derive(Debug, Clone, PartialEq)]
pub struct SectorClearTransition {
    pub cleared_sector_index: usize,
    pub cleared_sector_code: String,
    pub cleared_sector_title: String,
    pub final_progress: SectorProgress,
    pub next_sector: Option<NextSectorTarget>,
    pub elapsed_seconds: f32,
    pub auto_advance_delay: Option<f32>,
}

impl SectorClearTransition {
    pub fn new(
        cleared_sector_index: usize,
        cleared_sector_code: String,
        cleared_sector_title: String,
        final_progress: SectorProgress,
        next_sector: Option<NextSectorTarget>,
        config: &SectorProgressionConfig,
    ) -> Self {
        Self {
            cleared_sector_index,
            cleared_sector_code,
            cleared_sector_title,
            final_progress,
            next_sector,
            elapsed_seconds: 0.0,
            auto_advance_delay: config.sanitized_auto_advance_delay(),
        }
    }

    pub fn cleared_display_header(&self) -> String {
        format!("{} // {}", self.cleared_sector_code, self.cleared_sector_title)
    }

    pub fn next_display_header(&self) -> Option<String> {
        self.next_sector
            .as_ref()
            .map(NextSectorTarget::display_header)
    }

    pub fn has_next_sector(&self) -> bool {
        self.next_sector.is_some()
    }

    pub fn wrapped_campaign_cycle(&self) -> bool {
        self.next_sector
            .as_ref()
            .is_some_and(|target| target.wrapped_cycle)
    }

    /// Seconds remaining until automatic next-level transition, if enabled and a next sector exists.
    pub fn remaining_auto_advance_seconds(&self) -> Option<f32> {
        if !self.has_next_sector() {
            return None;
        }
        let delay = self.auto_advance_delay?;
        Some((delay - self.elapsed_seconds).max(0.0))
    }

    /// Normalized `[0.0, 1.0]` progress through the auto-advance delay, if enabled.
    pub fn auto_advance_ratio(&self) -> Option<f32> {
        if !self.has_next_sector() {
            return None;
        }
        let delay = self.auto_advance_delay?;
        if delay <= 0.0 {
            Some(1.0)
        } else {
            Some((self.elapsed_seconds / delay).clamp(0.0, 1.0))
        }
    }

    /// Advances the transition timer by `dt` seconds and returns `true` once the
    /// configured auto-advance delay has elapsed and a destination sector exists.
    pub fn tick(&mut self, dt: f32) -> bool {
        if !dt.is_finite() || dt <= 0.0 {
            return false;
        }
        self.elapsed_seconds += dt;
        if !self.has_next_sector() {
            return false;
        }
        match self.auto_advance_delay {
            Some(delay) => self.elapsed_seconds >= delay,
            None => false,
        }
    }
}
