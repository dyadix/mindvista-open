//! Pure brick point scoring, consecutive-hit combo multiplier (`COMBO xN`), and HUD score formatting.
//!
//! Kept 100% decoupled from Macroquad rendering and filesystem I/O so scoring curves,
//! combo progression/resets, and high-score tracking can be unit-tested deterministically.

use crate::levels::{BrickHitOutcome, BrickKind};

/// Minimum valid combo multiplier (`x1`).
pub const MIN_COMBO_MULTIPLIER: u32 = 1;
/// Default maximum combo multiplier cap (`x10`), comfortably covering `COMBO x6` streaks
/// while keeping arcade score scaling bounded.
pub const DEFAULT_MAX_COMBO_MULTIPLIER: u32 = 10;
/// Default consecutive destructible brick hits required per +1 combo multiplier step.
pub const DEFAULT_HITS_PER_COMBO_STEP: u32 = 1;

/// Returns the unmultiplied base point value for a single impact on a brick of `kind`.
///
/// - Destroying a destructible brick awards its `base_points` (`Terracotta`: 100,
///   `ReinforcedStone`: 200, `RivetedMetal`: 500).
/// - Damaging (chipping) a multi-HP brick without destroying it awards its `chip_points`
///   (`ReinforcedStone`: 25, `RivetedMetal`: 50).
/// - Indestructible bricks (`SteelGrate`) always yield `0`.
pub const fn brick_hit_base_points(kind: BrickKind, destroyed: bool) -> u32 {
    if !kind.is_destructible() {
        0
    } else if destroyed {
        kind.base_points()
    } else {
        kind.chip_points()
    }
}

/// Configurable rules governing combo multiplier growth and reset conditions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScoringConfig {
    /// Upper bound on `combo_multiplier` (sanitized to at least `1`).
    pub max_combo_multiplier: u32,
    /// Number of consecutive destructible brick hits per +1 multiplier step (sanitized to at least `1`).
    pub hits_per_combo_step: u32,
    /// Whether bouncing the ball off the paddle resets the consecutive brick-hit streak.
    pub reset_combo_on_paddle_hit: bool,
    /// Whether deflecting off an indestructible brick (`SteelGrate`) resets the combo streak.
    pub reset_combo_on_indestructible_hit: bool,
}

impl ScoringConfig {
    /// Returns the sanitized maximum combo multiplier (`>= 1`).
    pub const fn effective_max_combo(&self) -> u32 {
        if self.max_combo_multiplier < MIN_COMBO_MULTIPLIER {
            MIN_COMBO_MULTIPLIER
        } else {
            self.max_combo_multiplier
        }
    }

    /// Returns the sanitized hits-per-combo-step threshold (`>= 1`).
    pub const fn effective_hits_per_step(&self) -> u32 {
        if self.hits_per_combo_step == 0 {
            1
        } else {
            self.hits_per_combo_step
        }
    }

    /// Computes the active combo multiplier (`COMBO xN`) for a given consecutive hit streak.
    ///
    /// With default settings (`hits_per_combo_step = 1`, `max_combo_multiplier = 10`):
    /// - `0` or `1` hit -> `x1`
    /// - `2` hits -> `x2`
    /// - `6` hits -> `x6`
    /// - `10+` hits -> `x10` (capped)
    pub const fn multiplier_for_streak(&self, consecutive_hits: u32) -> u32 {
        if consecutive_hits <= 1 {
            return MIN_COMBO_MULTIPLIER;
        }
        let step = self.effective_hits_per_step();
        let bonus = (consecutive_hits - 1) / step;
        let raw = MIN_COMBO_MULTIPLIER.saturating_add(bonus);
        let max_combo = self.effective_max_combo();
        if raw > max_combo { max_combo } else { raw }
    }
}

impl Default for ScoringConfig {
    fn default() -> Self {
        Self {
            max_combo_multiplier: DEFAULT_MAX_COMBO_MULTIPLIER,
            hits_per_combo_step: DEFAULT_HITS_PER_COMBO_STEP,
            reset_combo_on_paddle_hit: true,
            reset_combo_on_indestructible_hit: false,
        }
    }
}

/// Detailed result returned whenever points are awarded by [`ScoreState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScoreAward {
    /// Unmultiplied point value of the brick impact or bonus event.
    pub base_points: u32,
    /// Combo multiplier applied to `base_points` (`>= 1`).
    pub multiplier: u32,
    /// Total points added to the player's score (`base_points * multiplier`, saturating).
    pub awarded_points: u32,
    /// Active consecutive destructible-brick hit streak after this event.
    pub consecutive_hits: u32,
    /// `true` if this award raised `high_score` to a new session record.
    pub new_high_score: bool,
}

/// Score, persisted high score, and consecutive-hit combo multiplier (`COMBO xN`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScoreState {
    pub score: u32,
    pub high_score: u32,
    pub combo_multiplier: u32,
    /// Active timed score-multiplier boost from `BonusScore` modules (`1` = inactive, `2+` = boosted).
    pub bonus_multiplier: u32,
    /// Current number of consecutive destructible brick hits without a combo break.
    pub consecutive_hits: u32,
    /// Peak combo multiplier achieved during the current run.
    pub max_combo_reached: u32,
    /// Total destructible bricks destroyed during the current run.
    pub bricks_destroyed: u32,
    /// Scoring and combo progression rules.
    pub config: ScoringConfig,
    /// Tracks whether `high_score` has increased since the last persistence sync.
    high_score_dirty: bool,
}

impl ScoreState {
    /// Creates a fresh score state with `score = 0`, `high_score = 0`, and `combo_multiplier = 1`.
    pub fn new() -> Self {
        Self::with_config(ScoringConfig::default(), 0)
    }

    /// Creates a fresh score state seeded with a previously persisted `high_score`.
    pub fn with_high_score(high_score: u32) -> Self {
        Self::with_config(ScoringConfig::default(), high_score)
    }

    /// Creates a score state with explicit [`ScoringConfig`] and persisted `high_score`.
    pub fn with_config(config: ScoringConfig, high_score: u32) -> Self {
        Self {
            score: 0,
            high_score,
            combo_multiplier: MIN_COMBO_MULTIPLIER,
            bonus_multiplier: MIN_COMBO_MULTIPLIER,
            consecutive_hits: 0,
            max_combo_reached: MIN_COMBO_MULTIPLIER,
            bricks_destroyed: 0,
            config,
            high_score_dirty: false,
        }
    }

    /// Sets the active timed bonus score multiplier (clamped to at least `1`).
    pub fn set_bonus_multiplier(&mut self, multiplier: u32) {
        self.bonus_multiplier = multiplier.max(MIN_COMBO_MULTIPLIER);
    }

    /// Returns the combined active score multiplier (`combo_multiplier * bonus_multiplier`).
    pub const fn effective_multiplier(&self) -> u32 {
        let combo = if self.combo_multiplier < MIN_COMBO_MULTIPLIER {
            MIN_COMBO_MULTIPLIER
        } else {
            self.combo_multiplier
        };
        let bonus = if self.bonus_multiplier < MIN_COMBO_MULTIPLIER {
            MIN_COMBO_MULTIPLIER
        } else {
            self.bonus_multiplier
        };
        combo.saturating_mul(bonus)
    }

    /// Returns `true` when a timed score-multiplier boost (`x2` or higher) is active.
    pub const fn is_bonus_multiplier_active(&self) -> bool {
        self.bonus_multiplier > MIN_COMBO_MULTIPLIER
    }

    /// Applies a persisted high score loaded from storage without marking it dirty.
    ///
    /// Keeps the larger of the current and loaded high scores. If the active session
    /// already beat the loaded high score, the dirty flag remains set so it will still persist.
    pub fn apply_loaded_high_score(&mut self, loaded_high_score: u32) {
        if loaded_high_score >= self.high_score {
            self.high_score = loaded_high_score;
            self.high_score_dirty = false;
        }
    }

    /// Returns `true` when the player currently has an active combo multiplier (`x2` or higher).
    pub const fn is_combo_active(&self) -> bool {
        self.combo_multiplier > MIN_COMBO_MULTIPLIER
    }

    /// Returns `true` if `high_score` has increased and not yet been persisted.
    pub const fn has_unsaved_high_score(&self) -> bool {
        self.high_score_dirty
    }

    /// Clears the unsaved high-score flag after persistence succeeds.
    pub fn mark_high_score_saved(&mut self) {
        self.high_score_dirty = false;
    }

    /// Returns the new high score if it needs to be persisted, clearing the dirty flag.
    pub fn take_unsaved_high_score(&mut self) -> Option<u32> {
        if self.high_score_dirty {
            self.high_score_dirty = false;
            Some(self.high_score)
        } else {
            None
        }
    }

    /// Scores a ball or laser impact against a brick of `kind`, updating the consecutive-hit
    /// combo multiplier (`COMBO xN`), session score, and high score.
    ///
    /// - Destructible bricks increment `consecutive_hits`, update `combo_multiplier`, and award
    ///   `brick_hit_base_points(kind, destroyed) * combo_multiplier`.
    /// - Indestructible bricks (`SteelGrate`) award `0` points and preserve the current combo
    ///   (unless `config.reset_combo_on_indestructible_hit` is enabled).
    pub fn record_brick_hit(&mut self, kind: BrickKind, destroyed: bool) -> ScoreAward {
        if !kind.is_destructible() {
            if self.config.reset_combo_on_indestructible_hit {
                self.reset_combo();
            }
            return ScoreAward {
                base_points: 0,
                multiplier: self.combo_multiplier.max(MIN_COMBO_MULTIPLIER),
                awarded_points: 0,
                consecutive_hits: self.consecutive_hits,
                new_high_score: false,
            };
        }

        self.consecutive_hits = self.consecutive_hits.saturating_add(1);
        self.combo_multiplier = self.config.multiplier_for_streak(self.consecutive_hits);
        self.max_combo_reached = self.max_combo_reached.max(self.combo_multiplier);
        if destroyed {
            self.bricks_destroyed = self.bricks_destroyed.saturating_add(1);
        }

        let base_points = brick_hit_base_points(kind, destroyed);
        let multiplier = self.effective_multiplier();
        let awarded_points = base_points.saturating_mul(multiplier);
        let new_high_score = self.add_raw_points(awarded_points);

        ScoreAward {
            base_points,
            multiplier,
            awarded_points,
            consecutive_hits: self.consecutive_hits,
            new_high_score,
        }
    }

    /// Scores a [`BrickHitOutcome`] produced directly by [`crate::levels::Brick::hit`] or
    /// [`crate::levels::Brick::take_damage`].
    pub fn record_brick_outcome(&mut self, kind: BrickKind, outcome: BrickHitOutcome) -> ScoreAward {
        match outcome {
            BrickHitOutcome::Destroyed { .. } => self.record_brick_hit(kind, true),
            BrickHitOutcome::Damaged { .. } => self.record_brick_hit(kind, false),
            BrickHitOutcome::Deflected => self.record_brick_hit(BrickKind::SteelGrate, false),
            BrickHitOutcome::Ignored => ScoreAward {
                base_points: 0,
                multiplier: self.combo_multiplier.max(MIN_COMBO_MULTIPLIER),
                awarded_points: 0,
                consecutive_hits: self.consecutive_hits,
                new_high_score: false,
            },
        }
    }

    /// Awards non-brick bonus points (e.g. from `BonusScore` pickups or sector clears),
    /// optionally scaled by the active effective multiplier (`combo_multiplier * bonus_multiplier`).
    pub fn award_bonus_points(&mut self, base_points: u32, apply_combo: bool) -> ScoreAward {
        let multiplier = if apply_combo {
            self.effective_multiplier()
        } else {
            MIN_COMBO_MULTIPLIER
        };
        let awarded_points = base_points.saturating_mul(multiplier);
        let new_high_score = self.add_raw_points(awarded_points);

        ScoreAward {
            base_points,
            multiplier,
            awarded_points,
            consecutive_hits: self.consecutive_hits,
            new_high_score,
        }
    }

    /// Handles a paddle bounce, resetting the consecutive-hit combo when configured.
    pub fn on_paddle_hit(&mut self) {
        if self.config.reset_combo_on_paddle_hit {
            self.reset_combo();
        }
    }

    /// Handles losing the active ball (entering the bottom miss zone), resetting the combo.
    pub fn on_ball_lost(&mut self) {
        self.reset_combo();
    }

    /// Resets the active consecutive-hit streak back to `COMBO x1`.
    pub fn reset_combo(&mut self) {
        self.consecutive_hits = 0;
        self.combo_multiplier = MIN_COMBO_MULTIPLIER;
    }

    /// Resets run-local scoring counters for a fresh game while preserving `high_score`.
    pub fn reset_for_new_run(&mut self) {
        self.score = 0;
        self.consecutive_hits = 0;
        self.combo_multiplier = MIN_COMBO_MULTIPLIER;
        self.bonus_multiplier = MIN_COMBO_MULTIPLIER;
        self.max_combo_reached = MIN_COMBO_MULTIPLIER;
        self.bricks_destroyed = 0;
    }

    fn add_raw_points(&mut self, points: u32) -> bool {
        self.score = self.score.saturating_add(points);
        if self.score > self.high_score {
            self.high_score = self.score;
            self.high_score_dirty = true;
            true
        } else {
            false
        }
    }
}

impl Default for ScoreState {
    fn default() -> Self {
        Self::new()
    }
}

/// Formats an arcade score with thousands commas and at least 6 digits
/// matching the HUD style in `Screenshot.jpeg` (e.g. `0` -> `"000,000"`,
/// `42_850` -> `"042,850"`, `150_000` -> `"150,000"`, `1_234_567` -> `"1,234,567"`).
pub fn format_score(score: u32) -> String {
    let raw = format!("{score:06}");
    let bytes = raw.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len + len / 3);
    for (idx, &b) in bytes.iter().enumerate() {
        if idx > 0 && (len - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}
