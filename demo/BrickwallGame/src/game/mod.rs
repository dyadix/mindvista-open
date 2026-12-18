//! Top-level game state, entities, desktop input snapshot, and simulation facade.

pub mod effects;
pub mod highscore;
pub mod integrity;
pub mod scoring;
pub mod state_machine;
pub mod timestep;
pub mod viewport;

pub use effects::{
    BALL_TRAIL_MAX_AGE, BALL_TRAIL_MIN_SAMPLE_DIST, BallTrail, BallTrailSample,
    CRUSH_CALLOUT_COOLDOWN_SECONDS, CRUSH_COMBO_THRESHOLD, DEFAULT_EFFECTS_RNG_SEED,
    DEFAULT_SHAKE_DECAY_RATE, DEFAULT_SHAKE_MAX_OFFSET_X, DEFAULT_SHAKE_MAX_OFFSET_Y,
    DebrisParticle, EffectsRng, FloatingPopup, ImpactEffects, ImpactFlash, MAX_BALL_TRAIL_SAMPLES,
    MAX_DEBRIS_PARTICLES, MAX_FLOATING_POPUPS, MAX_IMPACT_FLASHES, MAX_SPARK_PARTICLES, PopupKind,
    ScreenShake, SparkKind, SparkParticle, clamp_popup_x, format_popup_points,
};

pub use highscore::{
    DESKTOP_APP_DIR, DesktopPlatform, HIGH_SCORE_FILE_VERSION, HIGH_SCORE_FILENAME, HighScoreError,
    HighScoreStore, LINUX_APP_DIR, default_high_score_path, parse_high_score,
    resolve_high_score_path_for, serialize_high_score,
};
pub use integrity::{
    BallLossOutcome, DEFAULT_MAX_INTEGRITY, INITIAL_INTEGRITY, IntegrityStatus, SystemIntegrity,
};
pub use scoring::{
    DEFAULT_HITS_PER_COMBO_STEP, DEFAULT_MAX_COMBO_MULTIPLIER, MIN_COMBO_MULTIPLIER, ScoreAward,
    ScoreState, ScoringConfig, brick_hit_base_points, format_score,
};
pub use state_machine::{
    DEFAULT_GAME_OVER_RESTART_LOCKOUT_SECONDS, GamePhase, PhaseTransition, ResumePhase,
    StateMachineConfig, StateMachineState, TransitionReason,
};
pub use timestep::{
    DEFAULT_MAX_FRAME_DT, DEFAULT_MAX_STEPS_PER_FRAME, FIXED_TIMESTEP_DT, FIXED_TIMESTEP_HZ,
    FixedTimestep, InputLatch,
};
pub use viewport::{VIRTUAL_ASPECT_RATIO, VirtualViewport};

use crate::audio::{AudioEventQueue, AudioSettings, SoundEffect};
use crate::levels::{
    Brick, NextSectorTarget, SectorCatalog, SectorClearTransition, SectorDefinition,
    SectorProgress, SectorProgressionConfig, resolve_next_sector,
};
use crate::physics::{
    BallAntiStuckState, BallContactEvent, BallPhysicsConfig, BallStepEvents, BrickCollider,
    DEFAULT_BALL_RADIUS, PlayfieldBounds, Rect, Vec2, compute_serve_velocity,
    step_ball_with_bricks,
};
use crate::powerups::{
    ActiveModules, CollectedPowerUp, DropRng, FallingPowerUp, LaserStepEvents, ModuleEffectsConfig,
    PowerUpDropConfig, PowerUpEffectOutcome, PowerUpKind, PowerUpStepEvents,
    compute_effective_paddle_width, laser_emitter_xs, spawn_laser_volley, spawn_multiball_clones,
    spawn_powerup_at, step_falling_powerups, step_lasers_with_bricks,
    try_spawn_powerup_from_brick,
};

/// Canonical virtual canvas width (16:9 desktop aspect ratio).
pub const VIRTUAL_WIDTH: f32 = 1280.0;
/// Canonical virtual canvas height (16:9 desktop aspect ratio).
pub const VIRTUAL_HEIGHT: f32 = 720.0;

/// Desktop-only player input snapshot (keyboard + mouse/pointer, no touch controls).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct InputState {
    pub move_left: bool,
    pub move_right: bool,
    /// Optional mouse X coordinate in virtual playfield space when pointer moved.
    pub pointer_x: Option<f32>,
    pub launch_or_fire: bool,
    /// Continuous hold state for Space / Enter / Left Mouse Button (sustained `LASER [EXT]` fire).
    pub fire_held: bool,
    pub pause_pressed: bool,
    pub restart_pressed: bool,
    pub return_to_title_pressed: bool,
    /// Edge press (`M`) toggling master audio mute.
    pub mute_toggle_pressed: bool,
    /// Edge press (`B`) toggling optional looping background audio.
    pub music_toggle_pressed: bool,
}

/// Default paddle width in virtual units.
pub const DEFAULT_PADDLE_WIDTH: f32 = 160.0;
/// Default paddle height in virtual units.
pub const DEFAULT_PADDLE_HEIGHT: f32 = 22.0;
/// Default vertical offset from the playfield bottom line to the paddle top edge.
pub const DEFAULT_PADDLE_BOTTOM_OFFSET: f32 = 48.0;
/// Default keyboard paddle movement speed in virtual units per second.
pub const DEFAULT_PADDLE_SPEED: f32 = 680.0;

/// Player-controlled paddle at the bottom of the playfield.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paddle {
    pub bounds: Rect,
    pub base_width: f32,
    pub speed: f32,
    /// Actual horizontal velocity during the most recent simulation step (virtual units/s).
    pub velocity_x: f32,
}

impl Paddle {
    pub fn centered_in(playfield: &PlayfieldBounds) -> Self {
        let base_width = DEFAULT_PADDLE_WIDTH;
        let height = DEFAULT_PADDLE_HEIGHT;
        let x = playfield.clamp_horizontal_x(
            playfield.area.center().x - base_width * 0.5,
            base_width,
        );
        let y = playfield.bottom() - DEFAULT_PADDLE_BOTTOM_OFFSET;
        Self {
            bounds: Rect::new(x, y, base_width, height),
            base_width,
            speed: DEFAULT_PADDLE_SPEED,
            velocity_x: 0.0,
        }
    }

    pub fn center_x(&self) -> f32 {
        self.bounds.center().x
    }

    /// Clamps the paddle strictly between the solid left and right playfield walls.
    pub fn clamp_to_playfield(&mut self, playfield: &PlayfieldBounds) {
        self.bounds.x = playfield.clamp_horizontal_x(self.bounds.x, self.bounds.width);
    }

    /// Positions the paddle centered at `target_center_x`, clamped within the playfield walls.
    pub fn set_center_x_clamped(&mut self, target_center_x: f32, playfield: &PlayfieldBounds) {
        if !target_center_x.is_finite() {
            return;
        }
        self.bounds.x = playfield
            .clamp_horizontal_x(target_center_x - self.bounds.width * 0.5, self.bounds.width);
    }

    /// Resizes the paddle width around its current center while keeping it inside the walls.
    pub fn set_width_clamped(&mut self, new_width: f32, playfield: &PlayfieldBounds) {
        if !new_width.is_finite() || new_width <= 0.0 {
            return;
        }
        let center_x = self.center_x();
        let clamped_width = new_width.min(playfield.area.width.max(1.0));
        self.bounds.width = clamped_width;
        self.set_center_x_clamped(center_x, playfield);
    }

    /// Updates horizontal paddle position from desktop keyboard (Left/Right or A/D)
    /// or 1:1 mouse/pointer tracking, always bounded by the left and right playfield walls.
    pub fn update(&mut self, dt: f32, input: &InputState, playfield: &PlayfieldBounds) {
        let prev_x = self.bounds.x;
        let keyboard_active = input.move_left || input.move_right;

        if keyboard_active {
            let dir = (input.move_right as i8 - input.move_left as i8) as f32;
            if dt.is_finite() && dt > 0.0 {
                self.bounds.x += dir * self.speed * dt;
            }
            self.clamp_to_playfield(playfield);
        } else if let Some(pointer_x) = input.pointer_x {
            if pointer_x.is_finite() {
                self.set_center_x_clamped(pointer_x, playfield);
            } else {
                self.clamp_to_playfield(playfield);
            }
        } else {
            self.clamp_to_playfield(playfield);
        }

        self.velocity_x = if dt.is_finite() && dt > f32::EPSILON {
            (self.bounds.x - prev_x) / dt
        } else {
            0.0
        };
    }
}

/// Active ball entity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ball {
    pub position: Vec2,
    pub velocity: Vec2,
    pub radius: f32,
    pub attached_to_paddle: bool,
    pub anti_stuck: BallAntiStuckState,
}

impl Ball {
    pub fn resting_on(paddle: &Paddle) -> Self {
        let mut ball = Self {
            position: Vec2::ZERO,
            velocity: Vec2::ZERO,
            radius: DEFAULT_BALL_RADIUS,
            attached_to_paddle: true,
            anti_stuck: BallAntiStuckState::default(),
        };
        ball.sync_to_paddle(paddle);
        ball
    }

    /// Creates a free (in-play) ball at `position` with initial `velocity`.
    pub fn free(position: Vec2, velocity: Vec2) -> Self {
        Self {
            position,
            velocity,
            radius: DEFAULT_BALL_RADIUS,
            attached_to_paddle: false,
            anti_stuck: BallAntiStuckState::default(),
        }
    }

    /// Keeps an attached ball centered directly above the paddle's top surface.
    pub fn sync_to_paddle(&mut self, paddle: &Paddle) {
        self.position = Vec2::new(
            paddle.bounds.center().x,
            paddle.bounds.top() - self.radius - 2.0,
        );
        self.velocity = Vec2::ZERO;
    }

    /// Detaches the ball from the paddle and launches it upward using paddle motion influence.
    pub fn launch_from_paddle(&mut self, paddle: &Paddle, config: &BallPhysicsConfig) {
        self.sync_to_paddle(paddle);
        self.attached_to_paddle = false;
        self.anti_stuck.reset_loop_counters();
        self.velocity = compute_serve_velocity(paddle.velocity_x, paddle.speed, config);
    }

    /// Advances a free ball by `dt` seconds with wall reflections, hit-offset paddle bounce,
    /// sub-stepped brick collisions, speed clamping, and anti-stuck safeguards.
    pub fn step_with_bricks<B: BrickCollider>(
        &mut self,
        dt: f32,
        playfield: &PlayfieldBounds,
        paddle: &Paddle,
        bricks: &mut [B],
        config: &BallPhysicsConfig,
    ) -> BallStepEvents {
        if self.attached_to_paddle {
            self.sync_to_paddle(paddle);
            return BallStepEvents::default();
        }
        step_ball_with_bricks(
            &mut self.position,
            &mut self.velocity,
            self.radius,
            &mut self.anti_stuck,
            dt,
            playfield,
            &paddle.bounds,
            bricks,
            config,
        )
    }

    /// Advances a free ball by `dt` seconds without brick obstacles (wall reflections,
    /// hit-offset paddle bounce, speed clamping, and anti-stuck safeguards).
    pub fn step(
        &mut self,
        dt: f32,
        playfield: &PlayfieldBounds,
        paddle: &Paddle,
        config: &BallPhysicsConfig,
    ) -> BallStepEvents {
        let mut no_bricks: [Rect; 0] = [];
        self.step_with_bricks(dt, playfield, paddle, &mut no_bricks, config)
    }
}

/// Projectile fired from the paddle when `LASER [EXT]` is active.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaserBolt {
    pub bounds: Rect,
    pub velocity_y: f32,
}

/// Complete mutable state of a Brickwall Game session.
#[derive(Debug, Clone)]
pub struct GameState {
    pub phase: GamePhase,
    pub state_machine: StateMachineState,
    pub playfield: PlayfieldBounds,
    pub ball_physics: BallPhysicsConfig,
    pub catalog: SectorCatalog,
    pub progression: SectorProgressionConfig,
    pub sector_index: usize,
    pub campaign_cycle: u32,
    pub sectors_cleared: u32,
    pub sector: SectorDefinition,
    pub sector_clear: Option<SectorClearTransition>,
    pub bricks: Vec<Brick>,
    pub paddle: Paddle,
    pub balls: Vec<Ball>,
    pub lasers: Vec<LaserBolt>,
    pub falling_powerups: Vec<FallingPowerUp>,
    pub active_modules: ActiveModules,
    pub module_effects: ModuleEffectsConfig,
    pub laser_cooldown: f32,
    pub lasers_fired: u32,
    pub last_laser_events: LaserStepEvents,
    pub last_module_outcomes: Vec<PowerUpEffectOutcome>,
    pub powerup_drops: PowerUpDropConfig,
    pub powerup_rng: DropRng,
    pub last_powerup_events: PowerUpStepEvents,
    pub powerups_spawned: u32,
    pub powerups_collected: u32,
    pub powerups_missed: u32,
    pub score: ScoreState,
    pub integrity: u8,
    pub max_integrity: u8,
    pub effects: ImpactEffects,
    pub audio_settings: AudioSettings,
    pub audio: AudioEventQueue,
}

impl GameState {
    /// Creates a clean initial game state loaded with the built-in data-driven sector catalog
    /// (starting at `SECTOR 03-B // BRICK FABRICATION`).
    pub fn new() -> Self {
        Self::with_catalog(PlayfieldBounds::default_virtual(), SectorCatalog::builtin())
    }

    /// Creates a clean initial game state seeded with a persisted high score.
    pub fn with_high_score(high_score: u32) -> Self {
        let mut state = Self::new();
        state.score.apply_loaded_high_score(high_score);
        state
    }

    /// Creates an initial game state for a custom playfield and [`SectorCatalog`].
    pub fn with_catalog(playfield: PlayfieldBounds, catalog: SectorCatalog) -> Self {
        let sector = catalog
            .instantiate(0, &playfield)
            .and_then(Result::ok)
            .unwrap_or_else(SectorDefinition::initial_placeholder);
        let bricks = sector.bricks.clone();
        let paddle = Paddle::centered_in(&playfield);
        let balls = vec![Ball::resting_on(&paddle)];

        Self {
            phase: GamePhase::Title,
            state_machine: StateMachineState::new(GamePhase::Title),
            playfield,
            ball_physics: BallPhysicsConfig::default(),
            catalog,
            progression: SectorProgressionConfig::default(),
            sector_index: 0,
            campaign_cycle: 1,
            sectors_cleared: 0,
            sector,
            sector_clear: None,
            bricks,
            paddle,
            balls,
            lasers: Vec::new(),
            falling_powerups: Vec::new(),
            active_modules: ActiveModules::default(),
            module_effects: ModuleEffectsConfig::default(),
            laser_cooldown: 0.0,
            lasers_fired: 0,
            last_laser_events: LaserStepEvents::default(),
            last_module_outcomes: Vec::new(),
            powerup_drops: PowerUpDropConfig::default(),
            powerup_rng: DropRng::default(),
            last_powerup_events: PowerUpStepEvents::default(),
            powerups_spawned: 0,
            powerups_collected: 0,
            powerups_missed: 0,
            score: ScoreState::new(),
            integrity: INITIAL_INTEGRITY,
            max_integrity: DEFAULT_MAX_INTEGRITY,
            effects: ImpactEffects::new(),
            audio_settings: AudioSettings::new(),
            audio: AudioEventQueue::new(),
        }
    }

    /// Active phase remembered while paused (`Serving` or `Playing`), if any.
    pub const fn paused_from(&self) -> Option<ResumePhase> {
        self.state_machine.resume_phase()
    }

    /// Elapsed time (seconds) spent continuously in the current [`GamePhase`].
    pub const fn phase_elapsed(&self) -> f32 {
        self.state_machine.phase_elapsed()
    }

    /// Most recent structured transition recorded by the game state machine.
    pub const fn last_transition(&self) -> Option<PhaseTransition> {
        self.state_machine.last_transition()
    }

    /// Returns `true` when in [`GamePhase::GameOver`] and the brief lockout has elapsed
    /// so `launch_or_fire` (Space / Enter / Click) triggers a restart.
    pub fn can_restart_from_game_over_with_launch(&self) -> bool {
        self.state_machine
            .can_restart_from_game_over_with_launch(self.phase)
    }

    /// Toggles master audio mute (`M`) and returns the new `muted` state.
    pub fn toggle_mute(&mut self) -> bool {
        let muted = self.audio_settings.toggle_mute();
        if !muted {
            self.audio.push_centered(SoundEffect::UiToggle);
        }
        muted
    }

    /// Toggles optional looping background audio (`B`) and returns the new `music_enabled` state.
    pub fn toggle_music(&mut self) -> bool {
        let enabled = self.audio_settings.toggle_music();
        self.audio.push_centered(SoundEffect::UiToggle);
        enabled
    }

    /// Transitions from [`GamePhase::Title`] into [`GamePhase::Serving`] to begin a session.
    ///
    /// Returns `false` if the game is not currently on the Title screen.
    pub fn start_game(&mut self) -> bool {
        self.state_machine.sync_external_phase(self.phase);
        if self.phase != GamePhase::Title {
            return false;
        }
        if self.integrity == 0 || self.balls.is_empty() {
            self.reset_run_state();
        }
        self.paddle.velocity_x = 0.0;
        self.transition_phase(GamePhase::Serving, TransitionReason::StartGame);
        self.audio.push_centered(SoundEffect::UiToggle);
        true
    }

    /// Pauses active gameplay (`Serving` or `Playing`), freezing simulation state and
    /// remembering which active phase to restore on [`Self::resume`].
    ///
    /// Returns `false` if the current phase is not pausable (`Title`, `Paused`, `SectorClear`, `GameOver`).
    pub fn pause(&mut self) -> bool {
        self.state_machine.sync_external_phase(self.phase);
        if !self.phase.is_pausable() {
            return false;
        }
        self.paddle.velocity_x = 0.0;
        self.transition_phase(GamePhase::Paused, TransitionReason::Pause);
        self.audio.push_centered(SoundEffect::UiToggle);
        true
    }

    /// Resumes from [`GamePhase::Paused`] back to the remembered active phase (`Serving` or `Playing`),
    /// preserving all entity positions, ball velocities, brick damage, score, and module timers.
    ///
    /// Returns `false` if the game is not currently paused.
    pub fn resume(&mut self) -> bool {
        self.state_machine.sync_external_phase(self.phase);
        if self.phase != GamePhase::Paused {
            return false;
        }
        let has_free_ball = self.balls.iter().any(|b| !b.attached_to_paddle);
        let target = self
            .state_machine
            .resolve_resume_phase(has_free_ball)
            .into_phase();
        self.transition_phase(target, TransitionReason::Resume);
        self.audio.push_centered(SoundEffect::UiToggle);
        true
    }

    /// Toggles between active gameplay (`Serving` / `Playing`) and [`GamePhase::Paused`].
    ///
    /// Returns `true` if the phase changed, or `false` in non-pausable phases.
    pub fn toggle_pause(&mut self) -> bool {
        if self.phase == GamePhase::Paused {
            self.resume()
        } else {
            self.pause()
        }
    }

    /// Performs a full run restart from any phase: reloads Sector 0 with undamaged bricks,
    /// restores System Integrity to `max_integrity`, resets run score/combo/campaign counters
    /// while preserving `high_score`, clears transient hazards/modules, centers the paddle with
    /// a fresh serve ball, and enters [`GamePhase::Serving`].
    pub fn restart_game(&mut self) {
        self.state_machine.sync_external_phase(self.phase);
        self.reset_run_state();
        self.transition_phase(GamePhase::Serving, TransitionReason::RestartGame);
    }

    /// Resets the run cleanly (preserving `high_score`) and returns to [`GamePhase::Title`].
    pub fn return_to_title(&mut self) {
        self.state_machine.sync_external_phase(self.phase);
        self.reset_run_state();
        if self.phase != GamePhase::Title {
            self.transition_phase(GamePhase::Title, TransitionReason::ReturnToTitle);
        } else {
            self.state_machine.sync_external_phase(GamePhase::Title);
        }
    }

    /// Returns a pure [`SystemIntegrity`] snapshot reflecting current and maximum lives.
    pub const fn system_integrity(&self) -> SystemIntegrity {
        SystemIntegrity::from_counts(self.integrity, self.max_integrity)
    }

    /// Returns the qualitative [`IntegrityStatus`] band (`Nominal`, `Degraded`, `Critical`, `Depleted`).
    pub const fn integrity_status(&self) -> IntegrityStatus {
        self.system_integrity().status()
    }

    /// Returns `true` when System Integrity has reached zero.
    pub const fn is_integrity_depleted(&self) -> bool {
        self.integrity == 0
    }

    /// Restores up to `amount` units of System Integrity capped at `max_integrity`.
    /// Returns the actual number of units restored.
    pub fn repair_integrity(&mut self, amount: u8) -> u8 {
        let mut tracker = self.system_integrity();
        let restored = tracker.repair(amount);
        self.integrity = tracker.current;
        restored
    }

    /// Restores System Integrity back to `max_integrity`.
    pub fn reset_integrity(&mut self) {
        let mut tracker = self.system_integrity();
        tracker.reset();
        self.integrity = tracker.current;
    }

    /// Resolves losing the final active ball in play:
    /// - Resets the active combo multiplier while preserving score and high score.
    /// - Decrements System Integrity by 1 (saturating at 0).
    /// - If lives remain, resets transient playfield entities (paddle centered at base width,
    ///   fresh attached serve ball, cleared lasers, falling power-ups, and active modules)
    ///   while preserving brick damage/sector progress, and enters [`GamePhase::Serving`].
    /// - If System Integrity reaches 0, clears active play hazards/balls and transitions
    ///   to [`GamePhase::GameOver`].
    pub fn handle_ball_loss(&mut self) -> BallLossOutcome {
        self.score.on_ball_lost();
        let mut tracker = self.system_integrity();
        let outcome = tracker.lose_life();
        self.integrity = tracker.current;

        match outcome {
            BallLossOutcome::ResetForServe { .. } => {
                self.reset_playfield_entities();
                self.transition_phase(GamePhase::Serving, TransitionReason::BallLostReset);
            }
            BallLossOutcome::GameOver => {
                self.trigger_game_over();
            }
        }

        outcome
    }

    /// Total number of sectors registered in the active [`SectorCatalog`].
    pub fn sector_count(&self) -> usize {
        self.catalog.len()
    }

    /// Instantiates and loads sector `index` from the active [`SectorCatalog`],
    /// resetting transient playfield entities (paddle, attached serve ball, lasers,
    /// falling power-ups, active modules, and any pending sector-clear transition)
    /// while preserving campaign progression, score, and System Integrity.
    ///
    /// Returns `true` if `index` was valid and instantiated cleanly against `self.playfield`.
    pub fn load_sector(&mut self, index: usize) -> bool {
        let Some(Ok(sector)) = self.catalog.instantiate(index, &self.playfield) else {
            return false;
        };
        self.sector_index = index;
        self.bricks = sector.bricks.clone();
        self.sector = sector;
        self.sector_clear = None;
        self.reset_playfield_entities();
        self.effects.clear_all();
        true
    }

    /// Computes current destructible-brick completion progress for the active sector.
    pub fn sector_progress(&self) -> SectorProgress {
        SectorProgress::from_bricks(&self.bricks)
    }

    /// Returns the exact destructible-brick completion percentage in `[0.0, 100.0]`.
    pub fn sector_progress_percent(&self) -> f32 {
        self.sector_progress().percentage()
    }

    /// Resolves the upcoming sector in the catalog according to [`Self::progression`].
    pub fn next_sector_target(&self) -> Option<NextSectorTarget> {
        resolve_next_sector(
            &self.catalog,
            self.sector_index,
            self.progression.loop_catalog,
        )
    }

    /// Advances from the current sector to the next sector in the catalog, incrementing
    /// [`Self::campaign_cycle`] if the catalog wraps around, resetting round entities,
    /// and entering [`GamePhase::Serving`] ready for launch.
    ///
    /// Returns `false` if no next sector is available (e.g. empty catalog or non-looping
    /// final sector) or if the next sector fails to instantiate.
    pub fn advance_to_next_sector(&mut self) -> bool {
        let Some(target) = self.next_sector_target() else {
            return false;
        };
        if !self.load_sector(target.index) {
            return false;
        }
        if target.wrapped_cycle {
            self.campaign_cycle = self.campaign_cycle.saturating_add(1);
        }
        self.transition_phase(GamePhase::Serving, TransitionReason::AdvanceNextSector);
        true
    }

    /// Launches every ball currently attached to the paddle and returns how many were launched.
    pub fn launch_attached_balls(&mut self) -> usize {
        let mut launched = 0;
        let mut launch_events = Vec::new();
        for ball in &mut self.balls {
            if ball.attached_to_paddle {
                ball.launch_from_paddle(&self.paddle, &self.ball_physics);
                launch_events.push((ball.position, ball.velocity));
                launched += 1;
            }
        }
        for (pos, vel) in launch_events {
            self.effects.on_ball_launch(pos, vel);
            self.audio
                .push_at_x(SoundEffect::BallLaunch, pos.x, &self.playfield);
        }
        launched
    }

    /// Re-seeds the deterministic power-up drop RNG (used for varied desktop sessions or tests).
    pub fn seed_powerup_rng(&mut self, seed: u64) {
        self.powerup_rng = DropRng::new(seed);
    }

    /// Spawns a specific falling power-up at `position` (clamped inside the playfield walls).
    pub fn spawn_powerup(&mut self, kind: PowerUpKind, position: Vec2) -> FallingPowerUp {
        let pickup = spawn_powerup_at(kind, position, &self.playfield, &self.powerup_drops);
        self.falling_powerups.push(pickup);
        self.powerups_spawned = self.powerups_spawned.saturating_add(1);
        pickup
    }

    /// Evaluates the power-up drop table for a destroyed brick at `brick_index` and spawns
    /// a [`FallingPowerUp`] into the playfield when the roll succeeds.
    pub fn try_spawn_powerup_for_brick(&mut self, brick_index: usize) -> Option<FallingPowerUp> {
        let brick = self.bricks.get(brick_index).copied()?;
        let pickup = try_spawn_powerup_from_brick(
            brick.kind,
            brick.bounds,
            &self.playfield,
            self.falling_powerups.len(),
            &self.powerup_drops,
            &mut self.powerup_rng,
        )?;
        self.falling_powerups.push(pickup);
        self.powerups_spawned = self.powerups_spawned.saturating_add(1);
        Some(pickup)
    }

    /// Computes the target paddle width derived from active `OVERSIZED [BEAM]` stacks.
    pub fn effective_paddle_width(&self) -> f32 {
        compute_effective_paddle_width(
            self.paddle.base_width,
            self.active_modules.stacks(PowerUpKind::OversizedBeam),
            &self.playfield,
            &self.module_effects,
        )
    }

    /// Computes the active bonus score multiplier derived from `BonusScore` module stacks.
    pub fn effective_bonus_multiplier(&self) -> u32 {
        self.module_effects
            .score_bonus_multiplier_for_stacks(self.active_modules.stacks(PowerUpKind::BonusScore))
    }

    /// Horizontal X coordinates of currently mounted `LASER [EXT]` paddle emitters (empty if inactive).
    pub fn laser_emitter_xs(&self) -> Vec<f32> {
        laser_emitter_xs(
            &self.paddle.bounds,
            self.active_modules.stacks(PowerUpKind::LaserExt),
        )
    }

    /// Applies the gameplay effect for `kind` immediately (timed/stacked module activation,
    /// paddle resize, laser blaster unlock, bonus score/multiplier boost, multi-ball split,
    /// or System Integrity repair) and returns its structured [`PowerUpEffectOutcome`].
    pub fn apply_powerup(&mut self, kind: PowerUpKind) -> PowerUpEffectOutcome {
        let cfg = self.module_effects.sanitized();
        match kind {
            PowerUpKind::OversizedBeam => {
                let module = self.active_modules.activate_or_stack(
                    PowerUpKind::OversizedBeam,
                    cfg.oversized_duration,
                    cfg.oversized_stack_extension,
                    cfg.oversized_max_duration,
                    cfg.oversized_max_stacks,
                );
                let target_width = self.effective_paddle_width();
                self.paddle.set_width_clamped(target_width, &self.playfield);
                PowerUpEffectOutcome::OversizedBeam {
                    stacks: module.stacks,
                    remaining_seconds: module.remaining_seconds,
                    paddle_width: self.paddle.bounds.width,
                }
            }
            PowerUpKind::LaserExt => {
                let module = self.active_modules.activate_or_stack(
                    PowerUpKind::LaserExt,
                    cfg.laser_duration,
                    cfg.laser_stack_extension,
                    cfg.laser_max_duration,
                    cfg.laser_max_stacks,
                );
                let cooldown = cfg.laser_cooldown_for_stacks(module.stacks);
                self.laser_cooldown = self.laser_cooldown.min(cooldown);
                let bolts_per_volley = laser_emitter_xs(&self.paddle.bounds, module.stacks).len();
                PowerUpEffectOutcome::LaserExt {
                    stacks: module.stacks,
                    remaining_seconds: module.remaining_seconds,
                    fire_cooldown_seconds: cooldown,
                    bolts_per_volley,
                }
            }
            PowerUpKind::BonusScore => {
                let award = self
                    .score
                    .award_bonus_points(cfg.bonus_score_instant_points, true);
                let module = self.active_modules.activate_or_stack(
                    PowerUpKind::BonusScore,
                    cfg.score_boost_duration,
                    cfg.score_boost_stack_extension,
                    cfg.score_boost_max_duration,
                    cfg.score_boost_max_stacks,
                );
                let bonus_multiplier = cfg.score_bonus_multiplier_for_stacks(module.stacks);
                self.score.set_bonus_multiplier(bonus_multiplier);
                PowerUpEffectOutcome::BonusScore {
                    award,
                    stacks: module.stacks,
                    remaining_seconds: module.remaining_seconds,
                    bonus_multiplier,
                }
            }
            PowerUpKind::MultiBall => {
                let spawned_balls = spawn_multiball_clones(
                    &mut self.balls,
                    &self.paddle,
                    &self.playfield,
                    &self.ball_physics,
                    &cfg,
                );
                PowerUpEffectOutcome::MultiBall {
                    spawned_balls,
                    total_balls: self.balls.len(),
                }
            }
            PowerUpKind::IntegrityRepair => {
                let repaired_amount = self.repair_integrity(cfg.integrity_repair_amount);
                let overflow_award = if repaired_amount == 0 && cfg.integrity_full_bonus_points > 0
                {
                    Some(
                        self.score
                            .award_bonus_points(cfg.integrity_full_bonus_points, true),
                    )
                } else {
                    None
                };
                PowerUpEffectOutcome::IntegrityRepair {
                    repaired_amount,
                    current_integrity: self.integrity,
                    overflow_award,
                }
            }
        }
    }

    /// Fires a paddle-mounted `LASER [EXT]` volley when the module is active and its cooldown is ready.
    ///
    /// Returns the number of laser bolts spawned (0 if inactive, on cooldown, or at the active bolt cap).
    pub fn try_fire_lasers(&mut self) -> usize {
        let stacks = self.active_modules.stacks(PowerUpKind::LaserExt);
        if stacks == 0 || self.laser_cooldown > 0.0 {
            return 0;
        }
        let bolts = spawn_laser_volley(
            &self.paddle.bounds,
            stacks,
            &self.playfield,
            self.lasers.len(),
            &self.module_effects,
        );
        let fired = bolts.len();
        if fired > 0 {
            let muzzles: Vec<Vec2> = bolts
                .iter()
                .map(|b| Vec2::new(b.bounds.center().x, b.bounds.top()))
                .collect();
            self.lasers.extend(bolts);
            self.lasers_fired = self.lasers_fired.saturating_add(fired as u32);
            self.laser_cooldown = self.module_effects.laser_cooldown_for_stacks(stacks);
            self.effects.on_laser_fired(&muzzles);
            self.audio.push_at_x(
                SoundEffect::LaserFire {
                    volley_size: fired.min(u8::MAX as usize) as u8,
                },
                self.paddle.center_x(),
                &self.playfield,
            );
        }
        fired
    }

    /// Advances the simulation by one fixed step.
    pub fn update(&mut self, dt: f32, input: &InputState) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }

        if input.mute_toggle_pressed {
            self.toggle_mute();
        }
        if input.music_toggle_pressed {
            self.toggle_music();
        }

        self.state_machine.sync_external_phase(self.phase);
        self.state_machine.tick_phase_elapsed(dt);
        self.last_powerup_events.clear();
        self.last_laser_events.clear();
        self.last_module_outcomes.clear();

        match self.phase {
            GamePhase::Title => {
                self.paddle.velocity_x = 0.0;
                if input.launch_or_fire || input.restart_pressed {
                    self.start_game();
                }
            }
            GamePhase::Serving => {
                if input.pause_pressed {
                    self.pause();
                    return;
                }
                self.effects.tick(dt);
                self.update_paddle_and_attached_balls(dt, input);
                if input.launch_or_fire && self.launch_attached_balls() > 0 {
                    self.transition_phase(GamePhase::Playing, TransitionReason::LaunchBall);
                }
            }
            GamePhase::Playing => {
                if input.pause_pressed {
                    self.pause();
                    return;
                }
                self.effects.tick(dt);
                self.active_modules.tick(dt);
                self.sync_module_modifiers();
                if self.active_modules.is_active(PowerUpKind::LaserExt) {
                    self.laser_cooldown = (self.laser_cooldown - dt).max(0.0);
                } else {
                    self.laser_cooldown = 0.0;
                }
                self.update_paddle_and_attached_balls(dt, input);
                if input.launch_or_fire {
                    let launched = self.launch_attached_balls();
                    if launched == 0 {
                        self.try_fire_lasers();
                    }
                } else if input.fire_held {
                    self.try_fire_lasers();
                }
                self.update_falling_powerups(dt);
                self.update_lasers(dt);
                if self.phase != GamePhase::Playing {
                    return;
                }
                self.update_free_balls(dt);
                if self.phase == GamePhase::Playing && self.sector_progress().is_cleared() {
                    self.trigger_sector_clear();
                }
            }
            GamePhase::Paused => {
                self.paddle.velocity_x = 0.0;
                if input.pause_pressed {
                    self.resume();
                } else if input.restart_pressed {
                    self.restart_game();
                } else if input.return_to_title_pressed {
                    self.return_to_title();
                }
            }
            GamePhase::SectorClear => {
                self.paddle.velocity_x = 0.0;
                self.effects.tick(dt);
                if input.restart_pressed {
                    self.restart_game();
                    return;
                }
                if input.return_to_title_pressed {
                    self.return_to_title();
                    return;
                }
                let should_advance = if input.launch_or_fire {
                    true
                } else if let Some(transition) = self.sector_clear.as_mut() {
                    transition.tick(dt)
                } else {
                    false
                };
                if should_advance {
                    self.advance_to_next_sector();
                }
            }
            GamePhase::GameOver => {
                self.paddle.velocity_x = 0.0;
                self.effects.tick(dt);
                if input.restart_pressed {
                    self.restart_game();
                } else if input.return_to_title_pressed || input.pause_pressed {
                    self.return_to_title();
                } else if input.launch_or_fire && self.can_restart_from_game_over_with_launch() {
                    self.restart_game();
                }
            }
        }
    }

    fn update_paddle_and_attached_balls(&mut self, dt: f32, input: &InputState) {
        self.paddle.update(dt, input, &self.playfield);
        for ball in &mut self.balls {
            if ball.attached_to_paddle {
                ball.sync_to_paddle(&self.paddle);
            }
        }
    }

    fn update_falling_powerups(&mut self, dt: f32) {
        let events = step_falling_powerups(
            &mut self.falling_powerups,
            dt,
            &self.playfield,
            &self.paddle.bounds,
            &self.powerup_drops,
        );
        self.powerups_collected = self
            .powerups_collected
            .saturating_add(events.collected.len() as u32);
        self.powerups_missed = self
            .powerups_missed
            .saturating_add(events.missed.len() as u32);
        for collected in &events.collected {
            self.on_powerup_collected(*collected);
        }
        if !self.falling_powerups.is_empty() {
            let pickup_samples: Vec<(Vec2, crate::levels::Rgba)> = self
                .falling_powerups
                .iter()
                .map(|p| (p.position, p.kind.visual().highlight))
                .collect();
            self.effects
                .emit_falling_pickup_ambient(&pickup_samples, dt);
        }
        self.last_powerup_events = events;
    }

    /// Dispatch hook invoked whenever the paddle collects a falling power-up.
    fn on_powerup_collected(&mut self, collected: CollectedPowerUp) {
        let outcome = self.apply_powerup(collected.kind);
        self.effects.on_powerup_collected(
            collected.kind,
            collected.position,
            &outcome,
            &self.playfield,
        );
        self.audio.push_at_x(
            SoundEffect::PowerUpPickup {
                kind: collected.kind,
            },
            collected.position.x,
            &self.playfield,
        );
        self.last_module_outcomes.push(outcome);
    }

    fn sync_module_modifiers(&mut self) {
        let target_width = self.effective_paddle_width();
        if (self.paddle.bounds.width - target_width).abs() > 1e-4 {
            self.paddle.set_width_clamped(target_width, &self.playfield);
        }
        self.score
            .set_bonus_multiplier(self.effective_bonus_multiplier());
    }

    fn update_lasers(&mut self, dt: f32) {
        let events = step_lasers_with_bricks(&mut self.lasers, dt, &self.playfield, &mut self.bricks);
        let destroyed_count = events
            .brick_hits
            .iter()
            .filter(|h| h.outcome.is_destroyed())
            .count();
        for hit in &events.brick_hits {
            let award = self.score.record_brick_outcome(hit.brick_kind, hit.outcome);
            if let Some(brick) = self.bricks.get(hit.brick_index).copied() {
                let contact = Vec2::new(brick.bounds.center().x, brick.bounds.bottom());
                self.effects.on_brick_impact(
                    hit.brick_kind,
                    brick.bounds,
                    contact,
                    Vec2::new(0.0, 1.0),
                    hit.outcome.is_destroyed(),
                    award,
                    self.score.combo_multiplier,
                    &self.playfield,
                    true,
                    destroyed_count >= 2,
                );
                let sfx = if hit.outcome.is_destroyed() {
                    SoundEffect::BrickBreak {
                        kind: hit.brick_kind,
                        combo: self.score.combo_multiplier,
                    }
                } else {
                    SoundEffect::BrickCrack {
                        kind: hit.brick_kind,
                    }
                };
                self.audio.push_at_x(sfx, contact.x, &self.playfield);
            }
            if hit.outcome.is_destroyed() {
                self.try_spawn_powerup_for_brick(hit.brick_index);
            }
        }
        self.last_laser_events = events;

        if self.sector_progress().is_cleared() {
            self.trigger_sector_clear();
        }
    }

    fn update_free_balls(&mut self, dt: f32) {
        let mut missed_balls: Vec<(usize, f32)> = Vec::new();
        for (idx, ball) in self.balls.iter_mut().enumerate() {
            if ball.attached_to_paddle {
                continue;
            }
            let prev_pos = ball.position;
            let events = ball.step_with_bricks(
                dt,
                &self.playfield,
                &self.paddle,
                &mut self.bricks,
                &self.ball_physics,
            );
            let mut bounce_points: Vec<Vec2> = Vec::new();
            let mut had_impact = false;

            if events.hit_left_wall {
                let pt = Vec2::new(self.playfield.left(), ball.position.y);
                bounce_points.push(Vec2::new(self.playfield.left() + ball.radius, ball.position.y));
                self.effects.on_wall_bounce(pt, Vec2::new(1.0, 0.0));
                self.audio
                    .push_at_x(SoundEffect::WallBounce, pt.x, &self.playfield);
                had_impact = true;
            }
            if events.hit_right_wall {
                let pt = Vec2::new(self.playfield.right(), ball.position.y);
                bounce_points.push(Vec2::new(
                    self.playfield.right() - ball.radius,
                    ball.position.y,
                ));
                self.effects.on_wall_bounce(pt, Vec2::new(-1.0, 0.0));
                self.audio
                    .push_at_x(SoundEffect::WallBounce, pt.x, &self.playfield);
                had_impact = true;
            }
            if events.hit_top_wall {
                let pt = Vec2::new(ball.position.x, self.playfield.top());
                bounce_points.push(Vec2::new(ball.position.x, self.playfield.top() + ball.radius));
                self.effects.on_wall_bounce(pt, Vec2::new(0.0, 1.0));
                self.audio
                    .push_at_x(SoundEffect::WallBounce, pt.x, &self.playfield);
                had_impact = true;
            }

            let step_destroyed_count = events.brick_hits.iter().filter(|h| h.destroyed).count();
            let mut brick_hit_iter = events.brick_hits.iter();
            for contact in &events.contact_sequence {
                match *contact {
                    BallContactEvent::Paddle => {
                        self.score.on_paddle_hit();
                        let contact_x = ball
                            .position
                            .x
                            .clamp(self.paddle.bounds.left(), self.paddle.bounds.right());
                        let contact_pt = Vec2::new(contact_x, self.paddle.bounds.top());
                        bounce_points.push(Vec2::new(
                            contact_x,
                            self.paddle.bounds.top() - ball.radius,
                        ));
                        self.effects.on_paddle_bounce(contact_pt, ball.velocity);
                        let half_w = (self.paddle.bounds.width * 0.5).max(1.0);
                        let hit_offset =
                            ((contact_x - self.paddle.bounds.center().x) / half_w).clamp(-1.0, 1.0);
                        self.audio.push_at_x(
                            SoundEffect::PaddleBounce { hit_offset },
                            contact_x,
                            &self.playfield,
                        );
                        had_impact = true;
                    }
                    BallContactEvent::Brick {
                        brick_index,
                        destroyed,
                    } => {
                        let detailed_hit = brick_hit_iter.next().copied();
                        if let Some(brick) = self.bricks.get(brick_index).copied() {
                            let award = self.score.record_brick_hit(brick.kind, destroyed);
                            let (contact_pt, normal) = detailed_hit.map_or_else(
                                || (brick.bounds.center(), Vec2::new(0.0, 1.0)),
                                |h| (h.contact_point, h.hit.normal),
                            );
                            bounce_points.push(contact_pt + normal * (ball.radius * 0.6));
                            self.effects.on_brick_impact(
                                brick.kind,
                                brick.bounds,
                                contact_pt,
                                normal,
                                destroyed,
                                award,
                                self.score.combo_multiplier,
                                &self.playfield,
                                false,
                                step_destroyed_count >= 2,
                            );
                            let sfx = if destroyed {
                                SoundEffect::BrickBreak {
                                    kind: brick.kind,
                                    combo: self.score.combo_multiplier,
                                }
                            } else {
                                SoundEffect::BrickCrack { kind: brick.kind }
                            };
                            self.audio.push_at_x(sfx, contact_pt.x, &self.playfield);
                            had_impact = true;
                            if destroyed
                                && let Some(pickup) = try_spawn_powerup_from_brick(
                                    brick.kind,
                                    brick.bounds,
                                    &self.playfield,
                                    self.falling_powerups.len(),
                                    &self.powerup_drops,
                                    &mut self.powerup_rng,
                                )
                            {
                                self.falling_powerups.push(pickup);
                                self.powerups_spawned = self.powerups_spawned.saturating_add(1);
                            }
                        }
                    }
                }
            }

            self.effects.record_ball_motion(
                prev_pos,
                ball.position,
                ball.radius,
                dt,
                &bounce_points,
                had_impact,
            );

            if events.entered_miss_zone {
                missed_balls.push((idx, ball.position.x));
            }
        }

        if self.sector_progress().is_cleared() {
            self.trigger_sector_clear();
            return;
        }

        if !missed_balls.is_empty() {
            let will_lose_life = missed_balls.len() >= self.balls.len();
            for &(idx, miss_x) in missed_balls.iter().rev() {
                self.balls.remove(idx);
                self.effects
                    .on_ball_missed(miss_x, &self.playfield, will_lose_life);
                self.audio.push_at_x(
                    SoundEffect::BallMiss {
                        life_lost: will_lose_life,
                    },
                    miss_x,
                    &self.playfield,
                );
            }
            if self.balls.is_empty() {
                self.handle_ball_loss();
            }
        }
    }

    fn reset_run_state(&mut self) {
        self.campaign_cycle = 1;
        self.sectors_cleared = 0;
        self.sector_clear = None;
        self.powerups_spawned = 0;
        self.powerups_collected = 0;
        self.powerups_missed = 0;
        self.lasers_fired = 0;
        self.laser_cooldown = 0.0;
        self.last_powerup_events.clear();
        self.last_laser_events.clear();
        self.last_module_outcomes.clear();
        self.reset_integrity();
        self.score.reset_for_new_run();
        if !self.load_sector(0) {
            let sector = SectorDefinition::initial_placeholder();
            self.sector_index = 0;
            self.bricks = sector.bricks.clone();
            self.sector = sector;
            self.sector_clear = None;
            self.reset_playfield_entities();
            self.effects.clear_all();
        }
    }

    fn transition_phase(&mut self, to: GamePhase, reason: TransitionReason) {
        let from = self.phase;
        self.phase = to;
        self.state_machine.record_transition(from, to, reason);
    }

    fn reset_playfield_entities(&mut self) {
        self.paddle = Paddle::centered_in(&self.playfield);
        self.balls = vec![Ball::resting_on(&self.paddle)];
        self.lasers.clear();
        self.laser_cooldown = 0.0;
        self.falling_powerups.clear();
        self.last_powerup_events.clear();
        self.last_laser_events.clear();
        self.last_module_outcomes.clear();
        self.active_modules.clear();
        self.score.reset_combo();
        self.score.set_bonus_multiplier(MIN_COMBO_MULTIPLIER);
        self.effects.clear_ball_trails();
    }

    fn trigger_game_over(&mut self) {
        self.balls.clear();
        self.lasers.clear();
        self.laser_cooldown = 0.0;
        self.falling_powerups.clear();
        self.last_powerup_events.clear();
        self.last_laser_events.clear();
        self.last_module_outcomes.clear();
        self.active_modules.clear();
        self.effects.clear_ball_trails();
        self.score.set_bonus_multiplier(MIN_COMBO_MULTIPLIER);
        self.paddle
            .set_width_clamped(self.paddle.base_width, &self.playfield);
        self.paddle.velocity_x = 0.0;
        self.sector_clear = None;
        self.transition_phase(GamePhase::GameOver, TransitionReason::IntegrityDepleted);
        self.audio.push_centered(SoundEffect::GameOver);
    }

    fn trigger_sector_clear(&mut self) {
        let progress = self.sector_progress();
        let next_sector = self.next_sector_target();
        self.sectors_cleared = self.sectors_cleared.saturating_add(1);
        self.paddle.velocity_x = 0.0;
        self.sector_clear = Some(SectorClearTransition::new(
            self.sector_index,
            self.sector.code.clone(),
            self.sector.title.clone(),
            progress,
            next_sector,
            &self.progression,
        ));
        self.transition_phase(GamePhase::SectorClear, TransitionReason::SectorCleared);
        self.audio.push_centered(SoundEffect::SectorClear);
    }
}

impl Default for GameState {
    fn default() -> Self {
        Self::new()
    }
}
