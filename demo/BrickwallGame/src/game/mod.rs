//! Top-level game state, entities, desktop input snapshot, and simulation facade.

pub mod highscore;
pub mod integrity;
pub mod scoring;
pub mod timestep;
pub mod viewport;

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
pub use timestep::{
    DEFAULT_MAX_FRAME_DT, DEFAULT_MAX_STEPS_PER_FRAME, FIXED_TIMESTEP_DT, FIXED_TIMESTEP_HZ,
    FixedTimestep, InputLatch,
};
pub use viewport::{VIRTUAL_ASPECT_RATIO, VirtualViewport};

use crate::levels::{
    Brick, NextSectorTarget, SectorCatalog, SectorClearTransition, SectorDefinition,
    SectorProgress, SectorProgressionConfig, resolve_next_sector,
};
use crate::physics::{
    BallAntiStuckState, BallContactEvent, BallPhysicsConfig, BallStepEvents, BrickCollider,
    DEFAULT_BALL_RADIUS, PlayfieldBounds, Rect, Vec2, compute_serve_velocity,
    step_ball_with_bricks,
};
use crate::powerups::{ActiveModules, FallingPowerUp};

/// Canonical virtual canvas width (16:9 desktop aspect ratio).
pub const VIRTUAL_WIDTH: f32 = 1280.0;
/// Canonical virtual canvas height (16:9 desktop aspect ratio).
pub const VIRTUAL_HEIGHT: f32 = 720.0;

/// High-level state machine phases for the game session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamePhase {
    Title,
    Serving,
    Playing,
    Paused,
    SectorClear,
    GameOver,
}

/// Desktop-only player input snapshot (keyboard + mouse/pointer, no touch controls).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct InputState {
    pub move_left: bool,
    pub move_right: bool,
    /// Optional mouse X coordinate in virtual playfield space when pointer moved.
    pub pointer_x: Option<f32>,
    pub launch_or_fire: bool,
    pub pause_pressed: bool,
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
    pub score: ScoreState,
    pub integrity: u8,
    pub max_integrity: u8,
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
            score: ScoreState::new(),
            integrity: INITIAL_INTEGRITY,
            max_integrity: DEFAULT_MAX_INTEGRITY,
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
                self.phase = GamePhase::Serving;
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
        self.phase = GamePhase::Serving;
        true
    }

    /// Launches every ball currently attached to the paddle and returns how many were launched.
    pub fn launch_attached_balls(&mut self) -> usize {
        let mut launched = 0;
        for ball in &mut self.balls {
            if ball.attached_to_paddle {
                ball.launch_from_paddle(&self.paddle, &self.ball_physics);
                launched += 1;
            }
        }
        launched
    }

    /// Advances the simulation by one fixed step.
    pub fn update(&mut self, dt: f32, input: &InputState) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }

        match self.phase {
            GamePhase::Title => {
                self.paddle.velocity_x = 0.0;
                if input.launch_or_fire {
                    self.phase = GamePhase::Serving;
                }
            }
            GamePhase::Serving => {
                self.update_paddle_and_attached_balls(dt, input);
                if input.launch_or_fire && self.launch_attached_balls() > 0 {
                    self.phase = GamePhase::Playing;
                }
            }
            GamePhase::Playing => {
                self.active_modules.tick(dt);
                self.update_paddle_and_attached_balls(dt, input);
                if input.launch_or_fire {
                    self.launch_attached_balls();
                }
                self.update_free_balls(dt);
                if self.phase == GamePhase::Playing && self.sector_progress().is_cleared() {
                    self.trigger_sector_clear();
                }
            }
            GamePhase::SectorClear => {
                self.paddle.velocity_x = 0.0;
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
            GamePhase::Paused | GamePhase::GameOver => {
                self.paddle.velocity_x = 0.0;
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

    fn update_free_balls(&mut self, dt: f32) {
        let mut missed_indices = Vec::new();
        for (idx, ball) in self.balls.iter_mut().enumerate() {
            if ball.attached_to_paddle {
                continue;
            }
            let events = ball.step_with_bricks(
                dt,
                &self.playfield,
                &self.paddle,
                &mut self.bricks,
                &self.ball_physics,
            );
            for contact in &events.contact_sequence {
                match *contact {
                    BallContactEvent::Paddle => {
                        self.score.on_paddle_hit();
                    }
                    BallContactEvent::Brick {
                        brick_index,
                        destroyed,
                    } => {
                        if let Some(brick) = self.bricks.get(brick_index) {
                            self.score.record_brick_hit(brick.kind, destroyed);
                        }
                    }
                }
            }
            if events.entered_miss_zone {
                missed_indices.push(idx);
            }
        }

        if self.sector_progress().is_cleared() {
            self.trigger_sector_clear();
            return;
        }

        if !missed_indices.is_empty() {
            for idx in missed_indices.into_iter().rev() {
                self.balls.remove(idx);
            }
            if self.balls.is_empty() {
                self.handle_ball_loss();
            }
        }
    }

    fn reset_playfield_entities(&mut self) {
        self.paddle = Paddle::centered_in(&self.playfield);
        self.balls = vec![Ball::resting_on(&self.paddle)];
        self.lasers.clear();
        self.falling_powerups.clear();
        self.active_modules.clear();
        self.score.reset_combo();
    }

    fn trigger_game_over(&mut self) {
        self.balls.clear();
        self.lasers.clear();
        self.falling_powerups.clear();
        self.active_modules.clear();
        self.paddle
            .set_width_clamped(self.paddle.base_width, &self.playfield);
        self.paddle.velocity_x = 0.0;
        self.sector_clear = None;
        self.phase = GamePhase::GameOver;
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
        self.phase = GamePhase::SectorClear;
    }
}

impl Default for GameState {
    fn default() -> Self {
        Self::new()
    }
}
