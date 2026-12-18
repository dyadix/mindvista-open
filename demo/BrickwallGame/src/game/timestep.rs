//! Fixed-timestep simulation accumulator and edge-triggered input latch.
//!
//! Decouples deterministic physics/gameplay updates from variable display frame rates
//! and guards against spiral-of-death frame-time spikes (e.g. window drag or stalls).

use crate::game::InputState;

/// Default simulation update frequency in Hz.
pub const FIXED_TIMESTEP_HZ: f32 = 60.0;
/// Canonical fixed simulation delta time in seconds (`1 / 60`).
pub const FIXED_TIMESTEP_DT: f32 = 1.0 / FIXED_TIMESTEP_HZ;
/// Maximum raw frame delta accepted before clamping to prevent spiral-of-death stalls.
pub const DEFAULT_MAX_FRAME_DT: f32 = 0.25;
/// Maximum number of fixed simulation steps permitted in a single rendered frame.
pub const DEFAULT_MAX_STEPS_PER_FRAME: u32 = 8;

/// Accumulator-based fixed-timestep driver ("Fix Your Timestep").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FixedTimestep {
    fixed_dt: f32,
    max_frame_dt: f32,
    max_steps_per_frame: u32,
    accumulator: f32,
    total_steps: u64,
}

impl FixedTimestep {
    /// Creates a new fixed-timestep accumulator with explicit step size and safety clamps.
    ///
    /// # Panics
    /// Panics if `fixed_dt` is not positive/finite, `max_frame_dt` is negative/non-finite,
    /// or `max_steps_per_frame` is zero.
    pub fn new(fixed_dt: f32, max_frame_dt: f32, max_steps_per_frame: u32) -> Self {
        assert!(
            fixed_dt.is_finite() && fixed_dt > 0.0,
            "fixed_dt must be finite and positive"
        );
        assert!(
            max_frame_dt.is_finite() && max_frame_dt >= 0.0,
            "max_frame_dt must be finite and non-negative"
        );
        assert!(
            max_steps_per_frame > 0,
            "max_steps_per_frame must be at least 1"
        );

        Self {
            fixed_dt,
            max_frame_dt,
            max_steps_per_frame,
            accumulator: 0.0,
            total_steps: 0,
        }
    }

    pub fn fixed_dt(&self) -> f32 {
        self.fixed_dt
    }

    pub fn accumulator(&self) -> f32 {
        self.accumulator
    }

    pub fn total_steps(&self) -> u64 {
        self.total_steps
    }

    /// Fractional progress `[0.0, 1.0)` toward the next fixed simulation step, usable for
    /// optional render interpolation.
    pub fn interpolation_alpha(&self) -> f32 {
        (self.accumulator / self.fixed_dt).clamp(0.0, 1.0)
    }

    /// Clears any buffered fractional time (e.g. after resuming from a long external stall).
    pub fn reset(&mut self) {
        self.accumulator = 0.0;
    }

    /// Feeds one rendered frame's elapsed time (`frame_dt`) and invokes `step(fixed_dt)`
    /// for each accumulated fixed simulation tick.
    ///
    /// Returns the number of fixed steps executed during this call.
    pub fn advance<F>(&mut self, frame_dt: f32, mut step: F) -> u32
    where
        F: FnMut(f32),
    {
        if !frame_dt.is_finite() || frame_dt <= 0.0 {
            return 0;
        }

        let clamped_dt = frame_dt.min(self.max_frame_dt);
        self.accumulator += clamped_dt;

        let mut steps_run = 0;
        while self.accumulator >= self.fixed_dt && steps_run < self.max_steps_per_frame {
            step(self.fixed_dt);
            self.accumulator -= self.fixed_dt;
            steps_run += 1;
            self.total_steps += 1;
        }

        // Drop excess backlog if the per-frame step cap was reached to prevent spiral of death.
        if steps_run == self.max_steps_per_frame && self.accumulator >= self.fixed_dt {
            self.accumulator = 0.0;
        }

        steps_run
    }
}

impl Default for FixedTimestep {
    fn default() -> Self {
        Self::new(
            FIXED_TIMESTEP_DT,
            DEFAULT_MAX_FRAME_DT,
            DEFAULT_MAX_STEPS_PER_FRAME,
        )
    }
}

/// Bridges per-render-frame desktop input sampling with a fixed-timestep simulation loop.
///
/// - Continuous actions (`move_left`, `move_right`, `fire_held`) always reflect the latest sampled frame.
/// - Edge-triggered actions (`launch_or_fire`, `pause_pressed`, `restart_pressed`,
///   `return_to_title_pressed`) and mouse moves (`pointer_x`)
///   are latched across 0-step frames (e.g. 120/144 Hz displays) so presses are never dropped,
///   and consumed on the first simulation step so multi-step catch-up frames never double-fire.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct InputLatch {
    move_left: bool,
    move_right: bool,
    fire_held: bool,
    pending_pointer_x: Option<f32>,
    pending_launch_or_fire: bool,
    pending_pause_pressed: bool,
    pending_restart_pressed: bool,
    pending_return_to_title_pressed: bool,
    pending_mute_toggle_pressed: bool,
    pending_music_toggle_pressed: bool,
}

impl InputLatch {
    /// Records one render frame's raw desktop input snapshot.
    pub fn push_frame_input(&mut self, raw: InputState) {
        self.move_left = raw.move_left;
        self.move_right = raw.move_right;
        self.fire_held = raw.fire_held;

        if raw.pointer_x.is_some() {
            self.pending_pointer_x = raw.pointer_x;
        } else if raw.move_left || raw.move_right {
            self.pending_pointer_x = None;
        }

        self.pending_launch_or_fire |= raw.launch_or_fire;
        self.pending_pause_pressed |= raw.pause_pressed;
        self.pending_restart_pressed |= raw.restart_pressed;
        self.pending_return_to_title_pressed |= raw.return_to_title_pressed;
        self.pending_mute_toggle_pressed |= raw.mute_toggle_pressed;
        self.pending_music_toggle_pressed |= raw.music_toggle_pressed;
    }

    /// Produces the input snapshot for one fixed simulation step and consumes latched edges.
    pub fn take_step_input(&mut self) -> InputState {
        let input = InputState {
            move_left: self.move_left,
            move_right: self.move_right,
            pointer_x: self.pending_pointer_x.take(),
            launch_or_fire: self.pending_launch_or_fire,
            fire_held: self.fire_held,
            pause_pressed: self.pending_pause_pressed,
            restart_pressed: self.pending_restart_pressed,
            return_to_title_pressed: self.pending_return_to_title_pressed,
            mute_toggle_pressed: self.pending_mute_toggle_pressed,
            music_toggle_pressed: self.pending_music_toggle_pressed,
        };
        self.pending_launch_or_fire = false;
        self.pending_pause_pressed = false;
        self.pending_restart_pressed = false;
        self.pending_return_to_title_pressed = false;
        self.pending_mute_toggle_pressed = false;
        self.pending_music_toggle_pressed = false;
        input
    }
}
