//! Pure game state machine definitions, transition rules, pause/resume memory,
//! and Game Over restart lockout timing.
//!
//! Kept 100% decoupled from Macroquad rendering so phase transitions, pause/resume
//! restoration, and full-run restart semantics can be unit-tested headlessly.

/// Default brief input lockout (seconds) after entering [`GamePhase::GameOver`]
/// before `launch_or_fire` (Space / Enter / Click) triggers a restart.
///
/// Prevents players who were pressing fire/launch on the final frame of a run from
/// accidentally dismissing the Game Over summary before seeing their score.
/// Explicit `restart_pressed` (`R`) always works immediately.
pub const DEFAULT_GAME_OVER_RESTART_LOCKOUT_SECONDS: f32 = 0.5;

/// High-level state machine phases for a Brickwall Game session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GamePhase {
    Title,
    Serving,
    Playing,
    Paused,
    SectorClear,
    GameOver,
}

impl GamePhase {
    /// Human-readable uppercase phase label suitable for HUD/overlay headers.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Title => "TITLE",
            Self::Serving => "SERVING",
            Self::Playing => "PLAYING",
            Self::Paused => "PAUSED",
            Self::SectorClear => "SECTOR CLEAR",
            Self::GameOver => "GAME OVER",
        }
    }

    /// Returns `true` during interactive play phases (`Serving` and `Playing`).
    pub const fn is_active_play(self) -> bool {
        matches!(self, Self::Serving | Self::Playing)
    }

    /// Returns `true` when the player may pause the session (`Serving` or `Playing`).
    pub const fn is_pausable(self) -> bool {
        self.is_active_play()
    }

    /// Returns `true` when gameplay simulation entities (paddle, balls, timers) are frozen.
    pub const fn is_simulation_frozen(self) -> bool {
        !self.is_active_play()
    }

    /// Returns `true` when horizontal paddle input is processed.
    pub const fn allows_paddle_control(self) -> bool {
        self.is_active_play()
    }
}

/// Active gameplay phase remembered while [`GamePhase::Paused`] so resuming returns
/// the player seamlessly to either [`GamePhase::Serving`] or [`GamePhase::Playing`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResumePhase {
    Serving,
    Playing,
}

impl ResumePhase {
    /// Converts this remembered resume target back into a [`GamePhase`].
    pub const fn into_phase(self) -> GamePhase {
        match self {
            Self::Serving => GamePhase::Serving,
            Self::Playing => GamePhase::Playing,
        }
    }

    /// Extracts a valid resume phase if `phase` is pausable (`Serving` or `Playing`).
    pub const fn from_phase(phase: GamePhase) -> Option<Self> {
        match phase {
            GamePhase::Serving => Some(Self::Serving),
            GamePhase::Playing => Some(Self::Playing),
            GamePhase::Title
            | GamePhase::Paused
            | GamePhase::SectorClear
            | GamePhase::GameOver => None,
        }
    }
}

/// Semantic cause of a transition between two [`GamePhase`] states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransitionReason {
    /// Player started a session from `Title`.
    StartGame,
    /// Player launched the serve ball from the paddle (`Serving -> Playing`).
    LaunchBall,
    /// Player paused active gameplay (`Serving | Playing -> Paused`).
    Pause,
    /// Player resumed paused gameplay (`Paused -> Serving | Playing`).
    Resume,
    /// Last active ball exited the miss zone with lives remaining (`Playing -> Serving`).
    BallLostReset,
    /// All destructible bricks in the sector were destroyed (`Playing -> SectorClear`).
    SectorCleared,
    /// Advanced to the next sector in the catalog (`SectorClear -> Serving`).
    AdvanceNextSector,
    /// System Integrity reached zero (`Playing -> GameOver`).
    IntegrityDepleted,
    /// Player restarted a fresh run (`* -> Serving`).
    RestartGame,
    /// Player returned to the title screen (`* -> Title`).
    ReturnToTitle,
}

/// Completed transition between two [`GamePhase`] states.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhaseTransition {
    pub from: GamePhase,
    pub to: GamePhase,
    pub reason: TransitionReason,
}

/// Configurable timing rules for [`StateMachineState`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StateMachineConfig {
    /// Minimum elapsed seconds in [`GamePhase::GameOver`] before `launch_or_fire`
    /// triggers a restart. Negative values are clamped to `0.0`; non-finite values
    /// fall back to [`DEFAULT_GAME_OVER_RESTART_LOCKOUT_SECONDS`].
    pub game_over_restart_lockout_seconds: f32,
}

impl StateMachineConfig {
    /// Returns a finite, non-negative Game Over restart lockout duration in seconds.
    pub fn sanitized_game_over_lockout(&self) -> f32 {
        let raw = self.game_over_restart_lockout_seconds;
        if raw.is_finite() {
            raw.max(0.0)
        } else {
            DEFAULT_GAME_OVER_RESTART_LOCKOUT_SECONDS
        }
    }
}

impl Default for StateMachineConfig {
    fn default() -> Self {
        Self {
            game_over_restart_lockout_seconds: DEFAULT_GAME_OVER_RESTART_LOCKOUT_SECONDS,
        }
    }
}

/// Pure state-machine bookkeeping paired with `GameState::phase`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StateMachineState {
    pub config: StateMachineConfig,
    resume_phase: Option<ResumePhase>,
    phase_elapsed: f32,
    last_tracked_phase: GamePhase,
    last_transition: Option<PhaseTransition>,
    transition_count: u64,
}

impl StateMachineState {
    /// Creates a new state-machine tracker anchored at `initial_phase`.
    pub fn new(initial_phase: GamePhase) -> Self {
        Self::with_config(initial_phase, StateMachineConfig::default())
    }

    /// Creates a state-machine tracker with explicit [`StateMachineConfig`].
    pub fn with_config(initial_phase: GamePhase, config: StateMachineConfig) -> Self {
        Self {
            config,
            resume_phase: None,
            phase_elapsed: 0.0,
            last_tracked_phase: initial_phase,
            last_transition: None,
            transition_count: 0,
        }
    }

    /// Remembered phase to restore when leaving [`GamePhase::Paused`], if any.
    pub const fn resume_phase(&self) -> Option<ResumePhase> {
        self.resume_phase
    }

    /// Elapsed time (seconds) spent continuously in the current phase.
    pub const fn phase_elapsed(&self) -> f32 {
        self.phase_elapsed
    }

    /// Most recent structured transition recorded by the state machine.
    pub const fn last_transition(&self) -> Option<PhaseTransition> {
        self.last_transition
    }

    /// Total count of structured phase transitions performed during this session.
    pub const fn transition_count(&self) -> u64 {
        self.transition_count
    }

    /// Re-synchronizes phase tracking if `GameState::phase` was mutated directly
    /// (for example in unit tests setting up a specific phase fixture).
    pub fn sync_external_phase(&mut self, current_phase: GamePhase) {
        if current_phase != self.last_tracked_phase {
            self.last_tracked_phase = current_phase;
            self.phase_elapsed = 0.0;
            if current_phase != GamePhase::Paused {
                self.resume_phase = None;
            }
        }
    }

    /// Advances the elapsed-time counter for the current phase.
    pub fn tick_phase_elapsed(&mut self, dt: f32) {
        if dt.is_finite() && dt > 0.0 {
            self.phase_elapsed += dt;
        }
    }

    /// Returns `true` when `current_phase` is [`GamePhase::GameOver`] and the brief
    /// accidental-dismissal lockout has expired so `launch_or_fire` may restart.
    pub fn can_restart_from_game_over_with_launch(&self, current_phase: GamePhase) -> bool {
        current_phase == GamePhase::GameOver
            && self.phase_elapsed >= self.config.sanitized_game_over_lockout()
    }

    /// Remaining seconds before `launch_or_fire` triggers restart in [`GamePhase::GameOver`].
    pub fn game_over_lockout_remaining(&self, current_phase: GamePhase) -> f32 {
        if current_phase != GamePhase::GameOver {
            return 0.0;
        }
        (self.config.sanitized_game_over_lockout() - self.phase_elapsed).max(0.0)
    }

    /// Resolves which phase should be restored when resuming from [`GamePhase::Paused`].
    ///
    /// Uses the remembered `resume_phase` when available; if `Paused` was entered
    /// externally without calling `pause()`, infers `Playing` when any free ball exists
    /// and `Serving` otherwise.
    pub const fn resolve_resume_phase(&self, has_free_ball: bool) -> ResumePhase {
        match self.resume_phase {
            Some(saved) => saved,
            None if has_free_ball => ResumePhase::Playing,
            None => ResumePhase::Serving,
        }
    }

    /// Records a structured phase transition, updating resume memory and resetting `phase_elapsed`.
    pub fn record_transition(
        &mut self,
        from: GamePhase,
        to: GamePhase,
        reason: TransitionReason,
    ) -> PhaseTransition {
        if to == GamePhase::Paused {
            if let Some(saved) = ResumePhase::from_phase(from) {
                self.resume_phase = Some(saved);
            }
        } else {
            self.resume_phase = None;
        }

        self.phase_elapsed = 0.0;
        self.last_tracked_phase = to;
        let transition = PhaseTransition { from, to, reason };
        self.last_transition = Some(transition);
        self.transition_count = self.transition_count.saturating_add(1);
        transition
    }
}

impl Default for StateMachineState {
    fn default() -> Self {
        Self::new(GamePhase::Title)
    }
}
