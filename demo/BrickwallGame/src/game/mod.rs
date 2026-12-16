//! Top-level game state, entities, desktop input snapshot, and simulation facade.

pub mod timestep;
pub mod viewport;

pub use timestep::{
    DEFAULT_MAX_FRAME_DT, DEFAULT_MAX_STEPS_PER_FRAME, FIXED_TIMESTEP_DT, FIXED_TIMESTEP_HZ,
    FixedTimestep, InputLatch,
};
pub use viewport::{VIRTUAL_ASPECT_RATIO, VirtualViewport};

use crate::levels::{Brick, SectorDefinition, SectorProgress};
use crate::physics::{PlayfieldBounds, Rect, Vec2};
use crate::powerups::{ActiveModules, FallingPowerUp};

/// Canonical virtual canvas width (16:9 desktop aspect ratio).
pub const VIRTUAL_WIDTH: f32 = 1280.0;
/// Canonical virtual canvas height (16:9 desktop aspect ratio).
pub const VIRTUAL_HEIGHT: f32 = 720.0;
/// Starting System Integrity (lives) count.
pub const INITIAL_INTEGRITY: u8 = 3;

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

/// Player-controlled paddle at the bottom of the playfield.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paddle {
    pub bounds: Rect,
    pub base_width: f32,
    pub speed: f32,
}

impl Paddle {
    pub fn centered_in(playfield: &PlayfieldBounds) -> Self {
        let base_width = 160.0;
        let height = 22.0;
        let x = playfield.area.center().x - base_width * 0.5;
        let y = playfield.area.bottom() - 48.0;
        Self {
            bounds: Rect::new(x, y, base_width, height),
            base_width,
            speed: 680.0,
        }
    }
}

/// Active ball entity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ball {
    pub position: Vec2,
    pub velocity: Vec2,
    pub radius: f32,
    pub attached_to_paddle: bool,
}

impl Ball {
    pub fn resting_on(paddle: &Paddle) -> Self {
        let radius = 11.0;
        Self {
            position: Vec2::new(paddle.bounds.center().x, paddle.bounds.top() - radius - 2.0),
            velocity: Vec2::ZERO,
            radius,
            attached_to_paddle: true,
        }
    }
}

/// Projectile fired from the paddle when `LASER [EXT]` is active.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaserBolt {
    pub bounds: Rect,
    pub velocity_y: f32,
}

/// Score, persisted high score, and active combo multiplier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScoreState {
    pub score: u32,
    pub high_score: u32,
    pub combo_multiplier: u32,
}

impl ScoreState {
    pub fn new() -> Self {
        Self {
            score: 0,
            high_score: 0,
            combo_multiplier: 1,
        }
    }
}

/// Complete mutable state of a Brickwall Game session.
#[derive(Debug, Clone)]
pub struct GameState {
    pub phase: GamePhase,
    pub playfield: PlayfieldBounds,
    pub sector_index: usize,
    pub sector: SectorDefinition,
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
    /// Creates a clean initial game state ready for simulation and rendering.
    pub fn new() -> Self {
        let playfield = PlayfieldBounds::default_virtual();
        let sector = SectorDefinition::initial_placeholder();
        let bricks = sector.bricks.clone();
        let paddle = Paddle::centered_in(&playfield);
        let balls = vec![Ball::resting_on(&paddle)];

        Self {
            phase: GamePhase::Title,
            playfield,
            sector_index: 0,
            sector,
            bricks,
            paddle,
            balls,
            lasers: Vec::new(),
            falling_powerups: Vec::new(),
            active_modules: ActiveModules::default(),
            score: ScoreState::new(),
            integrity: INITIAL_INTEGRITY,
            max_integrity: INITIAL_INTEGRITY,
        }
    }

    /// Computes current destructible-brick completion progress for the active sector.
    pub fn sector_progress(&self) -> SectorProgress {
        SectorProgress::from_bricks(&self.bricks)
    }

    /// Advances the simulation by one fixed step.
    ///
    /// Detailed gameplay physics, paddle controls, collisions, and state transitions
    /// will be filled in by subsequent implementation steps.
    pub fn update(&mut self, dt: f32, _input: &InputState) {
        if self.phase == GamePhase::Playing {
            self.active_modules.tick(dt);
        }
    }
}

impl Default for GameState {
    fn default() -> Self {
        Self::new()
    }
}
