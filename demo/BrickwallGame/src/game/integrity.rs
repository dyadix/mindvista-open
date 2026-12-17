//! Pure System Integrity (lives) counter, ball-loss outcomes, and health status classification.
//!
//! Kept 100% decoupled from Macroquad rendering so life depletion, repair caps,
//! and ball-loss / game-over triggers can be unit-tested headlessly.

/// Starting System Integrity (lives) count for a new game session.
pub const INITIAL_INTEGRITY: u8 = 3;

/// Default maximum System Integrity capacity (matches the 3-icon HUD display in `Screenshot.jpeg`).
pub const DEFAULT_MAX_INTEGRITY: u8 = INITIAL_INTEGRITY;

/// Qualitative status band for the player's remaining System Integrity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntegrityStatus {
    /// Full integrity (`current >= max` and `current > 1`).
    Nominal,
    /// Partially damaged with more than one life remaining (`1 < current < max`).
    Degraded,
    /// Final life remaining (`current == 1`).
    Critical,
    /// Zero lives remaining (`current == 0`).
    Depleted,
}

/// Outcome produced when the last active ball in play enters the bottom miss zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BallLossOutcome {
    /// Lives remain after decrementing System Integrity; reset round entities and re-serve.
    ResetForServe { remaining_integrity: u8 },
    /// System Integrity reached zero; transition to Game Over.
    GameOver,
}

impl BallLossOutcome {
    /// Returns `true` when the ball loss depleted System Integrity and triggered Game Over.
    pub const fn is_game_over(self) -> bool {
        matches!(self, Self::GameOver)
    }

    /// Returns the remaining System Integrity count after the ball loss.
    pub const fn remaining_integrity(self) -> u8 {
        match self {
            Self::ResetForServe {
                remaining_integrity,
            } => remaining_integrity,
            Self::GameOver => 0,
        }
    }
}

/// Pure System Integrity (lives) counter with repair cap and ball-loss evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemIntegrity {
    pub current: u8,
    pub max: u8,
}

impl SystemIntegrity {
    /// Creates a full System Integrity counter initialized to [`INITIAL_INTEGRITY`] (3 lives).
    pub const fn new() -> Self {
        Self {
            current: INITIAL_INTEGRITY,
            max: DEFAULT_MAX_INTEGRITY,
        }
    }

    /// Creates a full System Integrity counter with an explicit maximum capacity.
    pub const fn with_max(max: u8) -> Self {
        Self { current: max, max }
    }

    /// Constructs a System Integrity snapshot/counter from explicit `current` and `max` counts.
    pub const fn from_counts(current: u8, max: u8) -> Self {
        Self { current, max }
    }

    /// Returns `true` when zero lives remain.
    pub const fn is_depleted(&self) -> bool {
        self.current == 0
    }

    /// Returns `true` when exactly one life remains.
    pub const fn is_critical(&self) -> bool {
        self.current == 1
    }

    /// Returns `true` when current integrity is at or above `max`.
    pub const fn is_full(&self) -> bool {
        self.current >= self.max
    }

    /// Classifies the current integrity level for gameplay/HUD feedback.
    pub const fn status(&self) -> IntegrityStatus {
        if self.current == 0 {
            IntegrityStatus::Depleted
        } else if self.current == 1 {
            IntegrityStatus::Critical
        } else if self.current >= self.max {
            IntegrityStatus::Nominal
        } else {
            IntegrityStatus::Degraded
        }
    }

    /// Returns normalized integrity in `[0.0, 1.0]`, returning `0.0` safely if `max == 0`.
    pub fn ratio(&self) -> f32 {
        if self.max == 0 {
            0.0
        } else {
            (self.current as f32 / self.max as f32).clamp(0.0, 1.0)
        }
    }

    /// Decrements System Integrity by one unit (saturating at `0`) and reports whether
    /// play should reset for a fresh serve or trigger Game Over.
    pub fn lose_life(&mut self) -> BallLossOutcome {
        self.current = self.current.saturating_sub(1);
        if self.current == 0 {
            BallLossOutcome::GameOver
        } else {
            BallLossOutcome::ResetForServe {
                remaining_integrity: self.current,
            }
        }
    }

    /// Restores up to `amount` units of System Integrity without exceeding `max`
    /// (and never reducing `current` if it already exceeds `max`).
    ///
    /// Returns the number of integrity units actually restored.
    pub fn repair(&mut self, amount: u8) -> u8 {
        if amount == 0 || self.current >= self.max {
            return 0;
        }
        let target = self.current.saturating_add(amount).min(self.max);
        let restored = target - self.current;
        self.current = target;
        restored
    }

    /// Restores System Integrity back to its full `max` capacity.
    pub fn reset(&mut self) {
        self.current = self.max;
    }
}

impl Default for SystemIntegrity {
    fn default() -> Self {
        Self::new()
    }
}
