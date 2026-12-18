//! Brickwall Game core library.
//!
//! Pure game logic modules (`audio`, `game`, `physics`, `levels`, `powerups`) are decoupled
//! from Macroquad rendering (`render`) so simulation logic can be tested headlessly.

pub mod audio;
pub mod game;
pub mod levels;
pub mod physics;
pub mod powerups;
#[cfg(feature = "render")]
pub mod render;

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::PathBuf;

    use crate::game::{
        Ball, BallLossOutcome, DEFAULT_GAME_OVER_RESTART_LOCKOUT_SECONDS,
        DEFAULT_MAX_COMBO_MULTIPLIER, DEFAULT_MAX_INTEGRITY, DesktopPlatform, FIXED_TIMESTEP_DT,
        FixedTimestep, GamePhase, GameState, HIGH_SCORE_FILENAME, HighScoreError, HighScoreStore,
        INITIAL_INTEGRITY, InputLatch, InputState, IntegrityStatus, LaserBolt, Paddle,
        PhaseTransition, ResumePhase, ScoreState, ScoringConfig, StateMachineConfig,
        SystemIntegrity, TransitionReason, VIRTUAL_ASPECT_RATIO, VIRTUAL_HEIGHT, VIRTUAL_WIDTH,
        VirtualViewport, brick_hit_base_points, format_score, parse_high_score,
        resolve_high_score_path_for, serialize_high_score,
    };
    use crate::levels::{
        Brick, BrickDamageState, BrickDurability, BrickHitOutcome, BrickKind, BrickSurfaceDetail,
        DEFAULT_SECTOR_CLEAR_AUTO_ADVANCE_SECONDS, NextSectorTarget, SectorBlueprint,
        SectorCatalog, SectorClearTransition, SectorLayoutError, SectorParseError, SectorProgress,
        SectorProgressionConfig, WallLayoutConfig, WallLayoutStyle, build_wall_bricks,
        load_sector_from_file, resolve_next_sector,
    };
    use crate::physics::{
        ANTI_STUCK_HORIZONTAL_NUDGE_RATIO, BallAntiStuckState, BallPhysicsConfig,
        DEFAULT_BALL_RADIUS, DEFAULT_BALL_SPEED, DEFAULT_SERVE_ANGLE_DEG, MAX_BALL_SPEED,
        MAX_BALL_SUBSTEPS, MAX_CONSECUTIVE_VERTICAL_BOUNCES, MAX_CONSECUTIVE_WALL_BOUNCES,
        MAX_PADDLE_BOUNCE_ANGLE_DEG, MAX_SUBSTEP_RADIUS_FRACTION, MIN_BALL_SPEED,
        MIN_VERTICAL_SPEED_RATIO, PlayfieldBounds, PlayfieldWall, Rect, Vec2, circle_vs_rect,
        clamp_ball_speed, compute_ball_substeps, compute_paddle_bounce_velocity,
        compute_serve_velocity, enforce_min_vertical_velocity, reflect_off_playfield_walls,
        resolve_ball_brick_collision, resolve_ball_paddle_collision, step_ball,
        step_ball_with_bricks,
    };
    use crate::powerups::{
        ActiveModule, ActiveModules, CollectedPowerUp, DEFAULT_BONUS_SCORE_INSTANT_POINTS,
        DEFAULT_DROP_RNG_SEED, DEFAULT_INTEGRITY_FULL_BONUS_POINTS, DEFAULT_LASER_BASE_COOLDOWN,
        DEFAULT_LASER_DURATION, DEFAULT_LASER_MAX_DURATION, DEFAULT_LASER_MAX_STACKS,
        DEFAULT_LASER_MIN_COOLDOWN, DEFAULT_MAX_ACTIVE_BALLS, DEFAULT_MAX_ACTIVE_LASERS,
        DEFAULT_MAX_CONCURRENT_POWERUPS, DEFAULT_MULTIBALL_SPAWN_COUNT,
        DEFAULT_OVERSIZED_BASE_WIDTH_MULTIPLIER, DEFAULT_OVERSIZED_DURATION,
        DEFAULT_OVERSIZED_MAX_DURATION, DEFAULT_OVERSIZED_MAX_STACKS, DEFAULT_POWERUP_FALL_SPEED,
        DEFAULT_POWERUP_HEIGHT, DEFAULT_POWERUP_MAX_FALL_SPEED, DEFAULT_POWERUP_WIDTH,
        DEFAULT_SCORE_BOOST_DURATION, DEFAULT_SCORE_BOOST_MAX_STACKS, DropRng, FallingPowerUp,
        ModuleEffectsConfig, PowerUpDropConfig, PowerUpDropWeights, PowerUpEffectOutcome,
        PowerUpKind, PowerUpStepOutcome, compute_effective_paddle_width, laser_emitter_xs,
        spawn_laser_volley, spawn_multiball_clones, spawn_powerup_at, step_falling_powerup,
        step_falling_powerups, step_lasers_with_bricks, try_spawn_powerup_from_brick,
    };

    #[test]
    fn initial_game_state_is_consistent() {
        let state = GameState::new();
        assert_eq!(state.phase, GamePhase::Title);
        assert_eq!(state.integrity, INITIAL_INTEGRITY);
        assert_eq!(state.balls.len(), 1);
        assert!(state.balls[0].attached_to_paddle);
        assert_eq!(state.score.score, 0);
        assert_eq!(state.score.combo_multiplier, 1);
    }

    #[test]
    fn rect_intersection_and_vec_normalization_work() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        let b = Rect::new(5.0, 5.0, 10.0, 10.0);
        let c = Rect::new(20.0, 20.0, 5.0, 5.0);
        assert!(a.intersects(&b));
        assert!(!a.intersects(&c));

        let n = Vec2::new(3.0, 4.0).normalized();
        assert!((n.x - 0.6).abs() < 1e-5);
        assert!((n.y - 0.8).abs() < 1e-5);
    }

    #[test]
    fn sector_progress_ignores_indestructible_steel_grates() {
        let mut destroyed_terracotta = Brick::new(BrickKind::Terracotta, Rect::new(0.0, 0.0, 40.0, 20.0));
        destroyed_terracotta.hp = 0;

        let bricks = vec![
            destroyed_terracotta,
            Brick::new(BrickKind::ReinforcedStone, Rect::new(40.0, 0.0, 40.0, 20.0)),
            Brick::new(BrickKind::SteelGrate, Rect::new(80.0, 0.0, 40.0, 20.0)),
        ];

        let progress = SectorProgress::from_bricks(&bricks);
        assert_eq!(progress.total_destructible, 2);
        assert_eq!(progress.destroyed, 1);
        assert!((progress.ratio() - 0.5).abs() < 1e-5);
        assert!(!progress.is_cleared());
    }

    #[test]
    fn active_modules_tick_and_expire() {
        let mut state = GameState::new();
        state.phase = GamePhase::Playing;
        state
            .active_modules
            .activate_or_refresh(PowerUpKind::OversizedBeam, 5.0);
        assert!(state.active_modules.is_active(PowerUpKind::OversizedBeam));

        state.update(3.0, &InputState::default());
        assert!(state.active_modules.is_active(PowerUpKind::OversizedBeam));

        state.update(2.5, &InputState::default());
        assert!(!state.active_modules.is_active(PowerUpKind::OversizedBeam));
    }

    #[test]
    fn viewport_exact_16_9_has_no_letterbox_bars() {
        let vp = VirtualViewport::fit(2560.0, 1440.0);
        assert!(vp.is_valid());
        assert!((vp.scale - 2.0).abs() < 1e-5);
        assert!((vp.destination.x).abs() < 1e-5);
        assert!((vp.destination.y).abs() < 1e-5);
        assert!((vp.destination.width - 2560.0).abs() < 1e-5);
        assert!((vp.destination.height - 1440.0).abs() < 1e-5);

        for bar in vp.letterbox_bars() {
            assert!(bar.width <= 1e-5 || bar.height <= 1e-5);
        }
    }

    #[test]
    fn viewport_wider_window_uses_centered_pillarboxing() {
        let vp = VirtualViewport::fit(1920.0, 720.0);
        assert!(vp.is_valid());
        assert!((vp.scale - 1.0).abs() < 1e-5);
        assert!((vp.destination.x - 320.0).abs() < 1e-5);
        assert!((vp.destination.y).abs() < 1e-5);
        assert!((vp.destination.width - VIRTUAL_WIDTH).abs() < 1e-5);
        assert!((vp.destination.height - VIRTUAL_HEIGHT).abs() < 1e-5);

        let [left, right, top, bottom] = vp.letterbox_bars();
        assert!((left.width - 320.0).abs() < 1e-5);
        assert!((right.x - 1600.0).abs() < 1e-5);
        assert!((right.width - 320.0).abs() < 1e-5);
        assert!(top.height <= 1e-5);
        assert!(bottom.height <= 1e-5);

        assert!(!vp.contains_screen_point(Vec2::new(100.0, 360.0)));
        assert!(vp.contains_screen_point(Vec2::new(960.0, 360.0)));
    }

    #[test]
    fn viewport_taller_window_uses_centered_letterboxing_and_preserves_aspect() {
        let vp = VirtualViewport::fit(800.0, 600.0);
        assert!(vp.is_valid());
        let expected_scale = 800.0 / VIRTUAL_WIDTH;
        let expected_h = VIRTUAL_HEIGHT * expected_scale;
        let expected_offset_y = (600.0 - expected_h) * 0.5;

        assert!((vp.scale - expected_scale).abs() < 1e-5);
        assert!((vp.destination.x).abs() < 1e-5);
        assert!((vp.destination.y - expected_offset_y).abs() < 1e-5);
        assert!((vp.destination.width / vp.destination.height - VIRTUAL_ASPECT_RATIO).abs() < 1e-5);

        let [left, right, top, bottom] = vp.letterbox_bars();
        assert!(left.width <= 1e-5);
        assert!(right.width <= 1e-5);
        assert!((top.height - expected_offset_y).abs() < 1e-5);
        assert!((bottom.height - expected_offset_y).abs() < 1e-5);
    }

    #[test]
    fn viewport_screen_virtual_round_trip_and_clamping() {
        let vp = VirtualViewport::fit(1600.0, 1200.0);
        let original = Vec2::new(412.5, 588.25);
        let screen = vp.virtual_to_screen(original);
        let mapped_back = vp.screen_to_virtual(screen).expect("valid viewport");
        assert!((mapped_back.x - original.x).abs() < 1e-4);
        assert!((mapped_back.y - original.y).abs() < 1e-4);

        let clamped = vp
            .screen_to_virtual_clamped(Vec2::new(-50.0, 1300.0))
            .expect("valid viewport");
        assert!((clamped.x - 0.0).abs() < 1e-5);
        assert!((clamped.y - VIRTUAL_HEIGHT).abs() < 1e-5);
    }

    #[test]
    fn viewport_handles_degenerate_window_dimensions_safely() {
        for (w, h) in [(0.0, 720.0), (1280.0, 0.0), (-100.0, 500.0), (f32::NAN, 720.0)] {
            let vp = VirtualViewport::fit(w, h);
            assert!(!vp.is_valid());
            assert_eq!(vp.screen_to_virtual(Vec2::new(10.0, 10.0)), None);
            assert!(!vp.contains_screen_point(Vec2::new(10.0, 10.0)));
        }
    }

    #[test]
    fn fixed_timestep_accumulates_fractional_frames_and_catches_up() {
        let mut clock = FixedTimestep::default();
        let mut executed_dts = Vec::new();

        // Two half-step frames (~120 Hz): first runs 0 steps, second triggers 1 exact fixed step.
        let steps_a = clock.advance(FIXED_TIMESTEP_DT * 0.5, |dt| executed_dts.push(dt));
        assert_eq!(steps_a, 0);
        assert!((clock.interpolation_alpha() - 0.5).abs() < 1e-5);

        let steps_b = clock.advance(FIXED_TIMESTEP_DT * 0.5, |dt| executed_dts.push(dt));
        assert_eq!(steps_b, 1);
        assert_eq!(executed_dts.len(), 1);
        assert!((executed_dts[0] - FIXED_TIMESTEP_DT).abs() < 1e-6);
        assert_eq!(clock.total_steps(), 1);

        // A 30 Hz frame (2x fixed step) executes 2 steps.
        let steps_c = clock.advance(FIXED_TIMESTEP_DT * 2.0, |dt| executed_dts.push(dt));
        assert_eq!(steps_c, 2);
        assert_eq!(clock.total_steps(), 3);
    }

    #[test]
    fn fixed_timestep_clamps_spiral_of_death_and_ignores_invalid_deltas() {
        let mut clock = FixedTimestep::new(1.0 / 60.0, 0.25, 4);
        let mut count = 0;

        assert_eq!(clock.advance(-0.1, |_| count += 1), 0);
        assert_eq!(clock.advance(0.0, |_| count += 1), 0);
        assert_eq!(clock.advance(f32::NAN, |_| count += 1), 0);
        assert_eq!(clock.advance(f32::INFINITY, |_| count += 1), 0);
        assert_eq!(count, 0);

        // Huge 5-second stall is clamped and capped at 4 steps, draining excess backlog.
        let steps = clock.advance(5.0, |_| count += 1);
        assert_eq!(steps, 4);
        assert_eq!(count, 4);
        assert_eq!(clock.accumulator(), 0.0);

        // Subsequent normal frame runs exactly 1 step cleanly.
        assert_eq!(clock.advance(1.0 / 60.0, |_| count += 1), 1);
    }

    #[test]
    fn input_latch_preserves_edges_across_zero_step_frames_and_avoids_double_fire() {
        let mut latch = InputLatch::default();

        // Frame 1 (0 steps executed): user presses launch/pause/restart/title/audio toggles and moves pointer.
        latch.push_frame_input(InputState {
            move_left: true,
            move_right: false,
            pointer_x: Some(512.0),
            launch_or_fire: true,
            fire_held: true,
            pause_pressed: true,
            restart_pressed: true,
            return_to_title_pressed: true,
            mute_toggle_pressed: true,
            music_toggle_pressed: true,
        });

        // Frame 2 (before step runs): keys released, pointer stationary.
        latch.push_frame_input(InputState {
            move_left: true,
            move_right: false,
            pointer_x: None,
            launch_or_fire: false,
            fire_held: false,
            pause_pressed: false,
            restart_pressed: false,
            return_to_title_pressed: false,
            mute_toggle_pressed: false,
            music_toggle_pressed: false,
        });

        // Wait — keyboard move_left cleared pointer_x; let's check both behaviors explicitly:
        // Edge presses MUST still be latched for step 1!
        let step1 = latch.take_step_input();
        assert!(step1.move_left);
        assert!(step1.launch_or_fire);
        assert!(step1.pause_pressed);
        assert!(step1.restart_pressed);
        assert!(step1.return_to_title_pressed);
        assert!(step1.mute_toggle_pressed);
        assert!(step1.music_toggle_pressed);
        assert_eq!(step1.pointer_x, None);

        // Step 2 in the same multi-step catch-up frame: continuous input persists, edges do not.
        let step2 = latch.take_step_input();
        assert!(step2.move_left);
        assert!(!step2.launch_or_fire);
        assert!(!step2.pause_pressed);
        assert!(!step2.restart_pressed);
        assert!(!step2.return_to_title_pressed);
        assert!(!step2.mute_toggle_pressed);
        assert!(!step2.music_toggle_pressed);

        // Pointer move latched across a 0-step frame without keyboard override survives to step.
        latch.push_frame_input(InputState {
            pointer_x: Some(740.0),
            ..InputState::default()
        });
        latch.push_frame_input(InputState::default());
        let step3 = latch.take_step_input();
        assert_eq!(step3.pointer_x, Some(740.0));
        let step4 = latch.take_step_input();
        assert_eq!(step4.pointer_x, None);
    }

    #[test]
    fn playfield_walls_and_miss_zone_geometry_align_within_virtual_canvas() {
        let pf = PlayfieldBounds::default_virtual();
        let left = pf.left_wall();
        let right = pf.right_wall();
        let top = pf.top_wall();
        let miss = pf.miss_zone();

        // Walls sit flush outside the playable interior on left, right, and top.
        assert!((left.right() - pf.left()).abs() < 1e-5);
        assert!((right.left() - pf.right()).abs() < 1e-5);
        assert!((top.bottom() - pf.top()).abs() < 1e-5);
        assert!(left.left() >= 0.0);
        assert!(right.right() <= VIRTUAL_WIDTH);
        assert!(top.top() >= 0.0);

        // Bottom is open into the miss zone extending cleanly to the bottom of the canvas.
        assert!((miss.top() - pf.miss_line_y()).abs() < 1e-5);
        assert!((miss.left() - pf.left()).abs() < 1e-5);
        assert!((miss.right() - pf.right()).abs() < 1e-5);
        assert!(miss.bottom() <= VIRTUAL_HEIGHT + 1e-5);

        let solid = pf.solid_walls();
        assert_eq!(solid.len(), 3);
        assert_eq!(solid[0].0, PlayfieldWall::Left);
        assert_eq!(solid[1].0, PlayfieldWall::Right);
        assert_eq!(solid[2].0, PlayfieldWall::Top);
        assert_eq!(PlayfieldWall::Left.inward_normal(), Vec2::new(1.0, 0.0));
        assert_eq!(PlayfieldWall::Right.inward_normal(), Vec2::new(-1.0, 0.0));
        assert_eq!(PlayfieldWall::Top.inward_normal(), Vec2::new(0.0, 1.0));
    }

    #[test]
    fn playfield_circle_bounds_detects_solid_walls_corners_and_open_bottom_miss_zone() {
        let pf = PlayfieldBounds::default_virtual();
        let r = 11.0;

        // Clean interior circle: no wall hits, not in miss zone.
        let center_check = pf.check_circle_bounds(pf.area.center(), r);
        assert!(!center_check.hit_any_wall());
        assert!(!center_check.entered_miss_zone);
        assert_eq!(center_check.clamped_position, pf.area.center());

        // Left wall penetration.
        let left_check = pf.check_circle_bounds(Vec2::new(pf.left() + 5.0, 300.0), r);
        let left_hit = left_check.hit_left.expect("expected left wall hit");
        assert_eq!(left_hit.normal, Vec2::new(1.0, 0.0));
        assert!((left_hit.penetration - 6.0).abs() < 1e-5);
        assert!((left_check.clamped_position.x - (pf.left() + r)).abs() < 1e-5);
        assert!(!left_check.entered_miss_zone);

        // Right + top corner penetration resolves both axes simultaneously.
        let corner_check =
            pf.check_circle_bounds(Vec2::new(pf.right() - 2.0, pf.top() + 3.0), r);
        let right_hit = corner_check.hit_right.expect("expected right wall hit");
        let top_hit = corner_check.hit_top.expect("expected top wall hit");
        assert_eq!(right_hit.normal, Vec2::new(-1.0, 0.0));
        assert!((right_hit.penetration - 9.0).abs() < 1e-5);
        assert_eq!(top_hit.normal, Vec2::new(0.0, 1.0));
        assert!((top_hit.penetration - 8.0).abs() < 1e-5);
        assert!((corner_check.clamped_position.x - (pf.right() - r)).abs() < 1e-5);
        assert!((corner_check.clamped_position.y - (pf.top() + r)).abs() < 1e-5);

        // Partially crossing the bottom line is not clamped upward and not yet fully missed.
        let partial_bottom = pf.check_circle_bounds(Vec2::new(640.0, pf.miss_line_y() + 5.0), r);
        assert!(!partial_bottom.hit_any_wall());
        assert!(!partial_bottom.entered_miss_zone);
        assert!((partial_bottom.clamped_position.y - (pf.miss_line_y() + 5.0)).abs() < 1e-5);

        // Fully below the bottom miss line triggers miss zone without upward bounce.
        let missed = pf.check_circle_bounds(Vec2::new(640.0, pf.miss_line_y() + r + 0.5), r);
        assert!(!missed.hit_any_wall());
        assert!(missed.entered_miss_zone);
        assert!((missed.clamped_position.y - (pf.miss_line_y() + r + 0.5)).abs() < 1e-5);

        // Rect miss-zone check (e.g. falling pickups).
        assert!(!pf.is_rect_in_miss_zone(&Rect::new(600.0, pf.miss_line_y() - 4.0, 20.0, 20.0)));
        assert!(pf.is_rect_in_miss_zone(&Rect::new(600.0, pf.miss_line_y() + 1.0, 20.0, 20.0)));
    }

    #[test]
    fn playfield_horizontal_clamp_handles_wide_entities_and_nan_safely() {
        let pf = PlayfieldBounds::new(Rect::new(100.0, 50.0, 200.0, 300.0));
        assert!((pf.clamp_horizontal_x(50.0, 40.0) - 100.0).abs() < 1e-5);
        assert!((pf.clamp_horizontal_x(290.0, 40.0) - 260.0).abs() < 1e-5);

        // Entity wider than playfield centers cleanly without panicking.
        let wide_x = pf.clamp_horizontal_x(0.0, 250.0);
        assert!((wide_x - (pf.area.center().x - 125.0)).abs() < 1e-5);

        // Non-finite inputs fall back to centered placement.
        let nan_x = pf.clamp_horizontal_x(f32::NAN, 40.0);
        assert!((nan_x - (pf.area.center().x - 20.0)).abs() < 1e-5);
    }

    #[test]
    fn paddle_keyboard_movement_respects_speed_cancellation_and_wall_bounds() {
        let pf = PlayfieldBounds::default_virtual();
        let mut paddle = Paddle::centered_in(&pf);
        let start_x = paddle.bounds.x;

        // Move right for 0.25s.
        paddle.update(
            0.25,
            &InputState {
                move_right: true,
                ..InputState::default()
            },
            &pf,
        );
        assert!((paddle.bounds.x - (start_x + paddle.speed * 0.25)).abs() < 1e-4);
        assert!((paddle.velocity_x - paddle.speed).abs() < 1e-3);

        // Holding both left and right cancels movement cleanly.
        let before_cancel = paddle.bounds.x;
        paddle.update(
            0.25,
            &InputState {
                move_left: true,
                move_right: true,
                pointer_x: Some(pf.left()),
                ..InputState::default()
            },
            &pf,
        );
        assert!((paddle.bounds.x - before_cancel).abs() < 1e-5);
        assert_eq!(paddle.velocity_x, 0.0);

        // Driving far right clamps flush to the right wall and zeroes velocity once pinned.
        paddle.update(
            5.0,
            &InputState {
                move_right: true,
                ..InputState::default()
            },
            &pf,
        );
        assert!((paddle.bounds.right() - pf.right()).abs() < 1e-5);
        paddle.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                move_right: true,
                ..InputState::default()
            },
            &pf,
        );
        assert!((paddle.bounds.right() - pf.right()).abs() < 1e-5);
        assert_eq!(paddle.velocity_x, 0.0);

        // Driving far left clamps flush to the left wall.
        paddle.update(
            5.0,
            &InputState {
                move_left: true,
                ..InputState::default()
            },
            &pf,
        );
        assert!((paddle.bounds.left() - pf.left()).abs() < 1e-5);
    }

    #[test]
    fn paddle_mouse_pointer_tracking_clamps_to_walls_and_preserves_bounds_on_resize() {
        let pf = PlayfieldBounds::default_virtual();
        let mut paddle = Paddle::centered_in(&pf);

        // 1:1 tracking inside playfield.
        paddle.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                pointer_x: Some(500.0),
                ..InputState::default()
            },
            &pf,
        );
        assert!((paddle.center_x() - 500.0).abs() < 1e-5);

        // Pointer outside left edge clamps flush against left wall.
        paddle.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                pointer_x: Some(0.0),
                ..InputState::default()
            },
            &pf,
        );
        assert!((paddle.bounds.left() - pf.left()).abs() < 1e-5);

        // Widening paddle while pinned at left wall keeps it strictly inside playfield.
        paddle.set_width_clamped(240.0, &pf);
        assert!((paddle.bounds.width - 240.0).abs() < 1e-5);
        assert!((paddle.bounds.left() - pf.left()).abs() < 1e-5);

        // Pointer outside right edge clamps flush against right wall.
        paddle.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                pointer_x: Some(VIRTUAL_WIDTH),
                ..InputState::default()
            },
            &pf,
        );
        assert!((paddle.bounds.right() - pf.right()).abs() < 1e-5);
    }

    #[test]
    fn game_state_updates_paddle_and_attached_ball_only_in_active_phases() {
        let mut state = GameState::new();
        let initial_paddle_x = state.paddle.bounds.x;

        // Title ignores paddle movement until launch/start is pressed.
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                move_right: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Title);
        assert!((state.paddle.bounds.x - initial_paddle_x).abs() < 1e-5);

        // Pressing launch transitions Title -> Serving.
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                launch_or_fire: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Serving);

        // In Serving, moving paddle via pointer also moves attached ball.
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                pointer_x: Some(820.0),
                ..InputState::default()
            },
        );
        assert!((state.paddle.center_x() - 820.0).abs() < 1e-5);
        assert!((state.balls[0].position.x - state.paddle.center_x()).abs() < 1e-5);

        // Frozen phases ignore paddle controls.
        for frozen_phase in [GamePhase::Paused, GamePhase::SectorClear, GamePhase::GameOver] {
            state.phase = frozen_phase;
            let before = state.paddle.bounds.x;
            state.update(
                FIXED_TIMESTEP_DT,
                &InputState {
                    move_left: true,
                    ..InputState::default()
                },
            );
            assert!((state.paddle.bounds.x - before).abs() < 1e-5);
            assert_eq!(state.paddle.velocity_x, 0.0);
        }
    }

    #[test]
    fn circle_vs_rect_detects_face_corner_interior_and_ignores_tangent() {
        let rect = Rect::new(100.0, 200.0, 80.0, 20.0);
        let r = 10.0;

        // Exact tangent on top edge returns None (no phantom re-collision).
        assert_eq!(circle_vs_rect(Vec2::new(140.0, 190.0), r, &rect), None);

        // Top face overlap pushes upward.
        let top_hit = circle_vs_rect(Vec2::new(140.0, 194.0), r, &rect).expect("top hit");
        assert!((top_hit.normal.x).abs() < 1e-5);
        assert!((top_hit.normal.y - (-1.0)).abs() < 1e-5);
        assert!((top_hit.penetration - 4.0).abs() < 1e-5);

        // Top-left corner overlap yields normalized diagonal normal.
        let corner_hit = circle_vs_rect(Vec2::new(96.0, 197.0), r, &rect).expect("corner hit");
        assert!((corner_hit.normal.length() - 1.0).abs() < 1e-5);
        assert!(corner_hit.normal.x < 0.0 && corner_hit.normal.y < 0.0);
        assert!((corner_hit.penetration - 5.0).abs() < 1e-5);

        // Center inside rect near top edge escapes upward with penetration = dist_to_top + r.
        let inside_hit = circle_vs_rect(Vec2::new(140.0, 202.0), r, &rect).expect("inside hit");
        assert_eq!(inside_hit.normal, Vec2::new(0.0, -1.0));
        assert!((inside_hit.penetration - 12.0).abs() < 1e-5);

        // Degenerate inputs return None safely.
        assert_eq!(circle_vs_rect(Vec2::new(f32::NAN, 195.0), r, &rect), None);
        assert_eq!(circle_vs_rect(Vec2::new(140.0, 195.0), 0.0, &rect), None);
    }

    #[test]
    fn ball_serve_launches_upward_from_stationary_and_moving_paddle() {
        let config = BallPhysicsConfig::default();

        // Stationary paddle launches upward at default serve angle and default speed.
        let stationary = compute_serve_velocity(0.0, 680.0, &config);
        let expected_angle = DEFAULT_SERVE_ANGLE_DEG.to_radians();
        assert!((stationary.length() - DEFAULT_BALL_SPEED).abs() < 1e-3);
        assert!((stationary.x - DEFAULT_BALL_SPEED * expected_angle.sin()).abs() < 1e-3);
        assert!((stationary.y - (-DEFAULT_BALL_SPEED * expected_angle.cos())).abs() < 1e-3);

        // Moving paddle left biases launch upward-left; moving right biases upward-right.
        let left_serve = compute_serve_velocity(-680.0, 680.0, &config);
        let right_serve = compute_serve_velocity(680.0, 680.0, &config);
        assert!(left_serve.x < 0.0 && left_serve.y < 0.0);
        assert!(right_serve.x > 0.0 && right_serve.y < 0.0);
        assert!((left_serve.x + right_serve.x).abs() < 1e-3);
        assert!((left_serve.y - right_serve.y).abs() < 1e-3);
        assert!((left_serve.length() - DEFAULT_BALL_SPEED).abs() < 1e-3);

        // GameState transitions Serving -> Playing and detaches ball on launch_or_fire.
        let mut state = GameState::new();
        state.phase = GamePhase::Serving;
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                move_left: true,
                launch_or_fire: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Playing);
        assert!(!state.balls[0].attached_to_paddle);
        assert!(state.balls[0].velocity.x < 0.0);
        assert!(state.balls[0].velocity.y < 0.0);
        assert!((state.balls[0].velocity.length() - DEFAULT_BALL_SPEED).abs() < 1e-3);
    }

    #[test]
    fn ball_wall_reflection_handles_left_right_top_and_corner_hits() {
        let pf = PlayfieldBounds::default_virtual();
        let config = BallPhysicsConfig::default();
        let r = 11.0;

        // Left wall hit flips vx positive while preserving downward vy.
        let (pos, vel, contact, _) = reflect_off_playfield_walls(
            Vec2::new(pf.left() + 4.0, 300.0),
            Vec2::new(-300.0, 400.0),
            r,
            &pf,
            &config,
        );
        assert!(contact.hit_left.is_some());
        assert!((pos.x - (pf.left() + r)).abs() < 1e-5);
        assert!(vel.x > 0.0 && vel.y > 0.0);
        assert!((vel.length() - 500.0).abs() < 1e-3);

        // Right wall hit flips vx negative.
        let (pos, vel, contact, _) = reflect_off_playfield_walls(
            Vec2::new(pf.right() - 3.0, 300.0),
            Vec2::new(300.0, -400.0),
            r,
            &pf,
            &config,
        );
        assert!(contact.hit_right.is_some());
        assert!((pos.x - (pf.right() - r)).abs() < 1e-5);
        assert!(vel.x < 0.0 && vel.y < 0.0);

        // Top wall hit flips vy positive (downward).
        let (pos, vel, contact, _) = reflect_off_playfield_walls(
            Vec2::new(600.0, pf.top() + 2.0),
            Vec2::new(300.0, -400.0),
            r,
            &pf,
            &config,
        );
        assert!(contact.hit_top.is_some());
        assert!((pos.y - (pf.top() + r)).abs() < 1e-5);
        assert!(vel.x > 0.0 && vel.y > 0.0);

        // Simultaneous top-left corner hit flips both axes inward cleanly.
        let (pos, vel, contact, _) = reflect_off_playfield_walls(
            Vec2::new(pf.left() + 2.0, pf.top() + 2.0),
            Vec2::new(-300.0, -400.0),
            r,
            &pf,
            &config,
        );
        assert!(contact.hit_left.is_some() && contact.hit_top.is_some());
        assert!((pos.x - (pf.left() + r)).abs() < 1e-5);
        assert!((pos.y - (pf.top() + r)).abs() < 1e-5);
        assert!(vel.x > 0.0 && vel.y > 0.0);
    }

    #[test]
    fn paddle_hit_offset_maps_monotonically_to_bounce_angles_and_preserves_speed() {
        let config = BallPhysicsConfig::default();
        let speed = 540.0;
        let max_angle = MAX_PADDLE_BOUNCE_ANGLE_DEG.to_radians();

        let offsets = [-1.0_f32, -0.5, 0.0, 0.5, 1.0];
        let velocities: Vec<Vec2> = offsets
            .iter()
            .map(|&offset| compute_paddle_bounce_velocity(offset, speed, &config))
            .collect();

        // Speed is preserved and every bounce travels upward.
        for vel in &velocities {
            assert!((vel.length() - speed).abs() < 1e-3);
            assert!(vel.y < 0.0);
        }

        // Horizontal component increases strictly monotonically from left edge to right edge.
        for pair in velocities.windows(2) {
            assert!(pair[0].x < pair[1].x);
        }

        // Exact center hit goes straight up; extreme edges match ±max_paddle_bounce_angle.
        assert!(velocities[2].x.abs() < 1e-4);
        assert!((velocities[2].y - (-speed)).abs() < 1e-3);
        assert!((velocities[0].x - (-speed * max_angle.sin())).abs() < 1e-3);
        assert!((velocities[0].y - (-speed * max_angle.cos())).abs() < 1e-3);
        assert!((velocities[4].x - (speed * max_angle.sin())).abs() < 1e-3);
        assert!((velocities[4].y - (-speed * max_angle.cos())).abs() < 1e-3);

        // Full stepped ball collision against right half of paddle snaps above top edge and bounces up-right.
        let pf = PlayfieldBounds::default_virtual();
        let paddle = Paddle::centered_in(&pf);
        let hit_x = paddle.bounds.center().x + paddle.bounds.width * 0.25;
        let mut ball = Ball::free(
            Vec2::new(hit_x, paddle.bounds.top() - 25.0),
            Vec2::new(0.0, 500.0),
        );
        let events = ball.step(0.05, &pf, &paddle, &config);
        assert!(events.hit_paddle);
        assert!(ball.velocity.x > 0.0 && ball.velocity.y < 0.0);
        assert!(ball.position.y <= paddle.bounds.top() - ball.radius + 1e-3);
        assert!((ball.velocity.length() - 500.0).abs() < 1e-3);
    }

    #[test]
    fn ball_speed_clamping_bounds_extremes_and_recovers_degenerate_velocities() {
        let config = BallPhysicsConfig::default();

        // Below minimum speed scales up to MIN_BALL_SPEED preserving direction.
        let slow = clamp_ball_speed(Vec2::new(30.0, 40.0), &config);
        assert!((slow.length() - MIN_BALL_SPEED).abs() < 1e-3);
        assert!((slow.normalized().x - 0.6).abs() < 1e-4);
        assert!((slow.normalized().y - 0.8).abs() < 1e-4);

        // Above maximum speed scales down to MAX_BALL_SPEED preserving direction.
        let fast = clamp_ball_speed(Vec2::new(-1200.0, 1600.0), &config);
        assert!((fast.length() - MAX_BALL_SPEED).abs() < 1e-3);
        assert!((fast.normalized().x - (-0.6)).abs() < 1e-4);
        assert!((fast.normalized().y - 0.8).abs() < 1e-4);

        // Zero and non-finite velocities recover safely without NaN/freezing.
        for bad in [
            Vec2::ZERO,
            Vec2::new(f32::NAN, 100.0),
            Vec2::new(f32::INFINITY, -200.0),
        ] {
            let recovered = clamp_ball_speed(bad, &config);
            assert!(recovered.is_finite());
            assert!(recovered.length() >= MIN_BALL_SPEED - 1e-3);
            assert!(recovered.length() <= MAX_BALL_SPEED + 1e-3);
            assert!(recovered.y < 0.0);
        }
    }

    #[test]
    fn anti_stuck_prevents_horizontal_wall_loops_vertical_loops_and_wall_paddle_pinch() {
        let pf = PlayfieldBounds::default_virtual();
        let config = BallPhysicsConfig::default();

        // 1. Near-horizontal velocity is immediately lifted to >= MIN_VERTICAL_SPEED_RATIO.
        let (lifted, adjusted) = enforce_min_vertical_velocity(Vec2::new(500.0, 0.0), &config);
        assert!(adjusted);
        assert!((lifted.length() - 500.0).abs() < 1e-3);
        assert!(lifted.y.abs() / lifted.length() >= MIN_VERTICAL_SPEED_RATIO - 1e-4);
        assert!(lifted.x > 0.0);

        // 2. Repeated wall-only bounces trigger anti-stuck break steering decisively downward.
        let shallow_config = BallPhysicsConfig {
            min_vertical_ratio: 0.01,
            max_consecutive_wall_bounces: MAX_CONSECUTIVE_WALL_BOUNCES,
            ..BallPhysicsConfig::default()
        };
        let mut pos = Vec2::new(pf.area.center().x, pf.top() + 80.0);
        let mut vel = Vec2::new(600.0, -10.0);
        let mut anti_stuck = BallAntiStuckState::default();
        let paddle_out_of_way = Rect::new(pf.left(), pf.bottom() - 20.0, 40.0, 10.0);

        let mut broke_wall_loop = false;
        for _ in 0..650 {
            let ev = step_ball(
                &mut pos,
                &mut vel,
                11.0,
                &mut anti_stuck,
                FIXED_TIMESTEP_DT,
                &pf,
                &paddle_out_of_way,
                &shallow_config,
            );
            if ev.anti_stuck_triggered && vel.y > 0.0 {
                broke_wall_loop = true;
                break;
            }
        }
        assert!(broke_wall_loop, "expected wall-only loop breaker to trigger");
        assert!(vel.y / vel.length() >= 0.34);
        assert!(anti_stuck.total_nudges >= 1);

        // 3. Repeated dead-vertical bounces between ceiling and paddle center break out horizontally.
        let paddle = Paddle::centered_in(&pf);
        let mut vertical_ball = Ball::free(
            Vec2::new(paddle.center_x(), paddle.bounds.top() - 40.0),
            Vec2::new(0.0, 500.0),
        );
        // First bounce off exact paddle center goes straight up (count = 1).
        let first_bounce = vertical_ball.step(0.10, &pf, &paddle, &config);
        assert!(first_bounce.hit_paddle);
        assert!(vertical_ball.velocity.x.abs() < 1e-3);
        assert!(vertical_ball.velocity.y < 0.0);
        assert_eq!(vertical_ball.anti_stuck.consecutive_vertical_bounces, 1);

        // Continue simulating straight up to ceiling (count = 2) and back to paddle center (count = 3 -> nudge!).
        let mut vertical_nudged = false;
        for _ in 0..300 {
            let ev = vertical_ball.step(FIXED_TIMESTEP_DT, &pf, &paddle, &config);
            if ev.anti_stuck_triggered {
                vertical_nudged = true;
                break;
            }
        }
        assert!(
            vertical_nudged,
            "expected dead-vertical loop to trigger horizontal nudge after {} bounces",
            MAX_CONSECUTIVE_VERTICAL_BOUNCES
        );
        assert!(
            vertical_ball.velocity.x.abs() / vertical_ball.velocity.length()
                >= ANTI_STUCK_HORIZONTAL_NUDGE_RATIO - 1e-3
        );

        // 4. Wall-paddle pinch: paddle flush against left wall, ball squeezed at left edge escapes upward.
        let mut pinned_paddle = Paddle::centered_in(&pf);
        pinned_paddle.bounds.x = pf.left();
        let (escaped_pos, escaped_vel, is_top) = resolve_ball_paddle_collision(
            Vec2::new(pf.left() + 6.0, pinned_paddle.bounds.bottom() - 4.0),
            Vec2::new(-300.0, 300.0),
            11.0,
            &pinned_paddle.bounds,
            &pf,
            &config,
        )
        .expect("pinch should resolve");
        assert!(is_top);
        assert!(escaped_pos.x >= pf.left() + 11.0 - 1e-4);
        assert!(escaped_pos.y <= pinned_paddle.bounds.top() - 11.0 + 1e-4);
        assert!(escaped_vel.x > 0.0 && escaped_vel.y < 0.0);
    }

    #[test]
    fn game_state_serves_bounces_and_reserves_after_bottom_miss() {
        let mut state = GameState::new();

        // Title -> Serving -> Playing.
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                launch_or_fire: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Serving);

        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                launch_or_fire: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Playing);
        assert!(!state.balls[0].attached_to_paddle);

        // Move paddle far to the left edge so the ball misses after rebounding off the top wall.
        let mut returned_to_serving = false;
        for _ in 0..400 {
            state.update(
                FIXED_TIMESTEP_DT,
                &InputState {
                    pointer_x: Some(state.playfield.left()),
                    ..InputState::default()
                },
            );
            if state.phase == GamePhase::Serving {
                returned_to_serving = true;
                break;
            }
        }

        assert!(
            returned_to_serving,
            "missed ball should re-serve a new attached ball in Serving phase"
        );
        assert_eq!(state.balls.len(), 1);
        assert!(state.balls[0].attached_to_paddle);
        assert!((state.balls[0].position.x - state.paddle.center_x()).abs() < 1e-4);
    }

    #[test]
    fn compute_ball_substeps_scales_with_displacement_and_guards_extremes() {
        let r = DEFAULT_BALL_RADIUS;
        let max_step = r * MAX_SUBSTEP_RADIUS_FRACTION;

        // Typical 60 Hz frame at MAX_BALL_SPEED divides into multiple displacement-bounded substeps.
        let fast_steps = compute_ball_substeps(MAX_BALL_SPEED, FIXED_TIMESTEP_DT, r);
        let expected_fast = ((MAX_BALL_SPEED * FIXED_TIMESTEP_DT) / max_step).ceil() as u32;
        assert_eq!(fast_steps, expected_fast);
        assert!(fast_steps >= 4);
        assert!(MAX_BALL_SPEED * FIXED_TIMESTEP_DT / fast_steps as f32 <= max_step + 1e-4);

        // Very short travel uses a single substep.
        assert_eq!(compute_ball_substeps(100.0, FIXED_TIMESTEP_DT, r), 1);

        // Pathological huge dt is bounded cleanly by MAX_BALL_SUBSTEPS.
        assert_eq!(
            compute_ball_substeps(5000.0, 10.0, r),
            MAX_BALL_SUBSTEPS
        );

        // Non-positive or non-finite inputs safely return 1.
        for (speed, dt) in [(0.0, 0.016), (500.0, 0.0), (-500.0, 0.016), (f32::NAN, 0.016)] {
            assert_eq!(compute_ball_substeps(speed, dt, r), 1);
        }
    }

    #[test]
    fn brick_collision_resolves_all_four_faces_and_corner_with_speed_preservation() {
        let config = BallPhysicsConfig::default();
        let r = 10.0;
        let brick_rect = Rect::new(300.0, 200.0, 80.0, 24.0);

        // Bottom face impact: flips vy downward, preserves vx and speed.
        let mut bricks = [Brick::new(BrickKind::SteelGrate, brick_rect)];
        let bottom = resolve_ball_brick_collision(
            Vec2::new(340.0, brick_rect.bottom() + r - 2.0),
            Vec2::new(240.0, -400.0),
            r,
            &mut bricks,
            &config,
        )
        .expect("bottom face hit");
        assert_eq!(bottom.event.brick_index, 0);
        assert!(!bottom.event.destroyed);
        assert!((bottom.event.hit.normal.x).abs() < 1e-5);
        assert!((bottom.event.hit.normal.y - 1.0).abs() < 1e-5);
        assert!((bottom.event.contact_point.x - 340.0).abs() < 1e-5);
        assert!((bottom.event.contact_point.y - brick_rect.bottom()).abs() < 1e-5);
        assert!((bottom.velocity.x - 240.0).abs() < 1e-3);
        assert!((bottom.velocity.y - 400.0).abs() < 1e-3);
        assert_eq!(circle_vs_rect(bottom.position, r, &brick_rect), None);

        // Top face impact: flips vy upward.
        let top = resolve_ball_brick_collision(
            Vec2::new(340.0, brick_rect.top() - r + 2.0),
            Vec2::new(-240.0, 400.0),
            r,
            &mut bricks,
            &config,
        )
        .expect("top face hit");
        assert!((top.event.hit.normal.y - (-1.0)).abs() < 1e-5);
        assert!((top.velocity.x - (-240.0)).abs() < 1e-3);
        assert!((top.velocity.y - (-400.0)).abs() < 1e-3);
        assert_eq!(circle_vs_rect(top.position, r, &brick_rect), None);

        // Left face impact: flips vx leftward.
        let left = resolve_ball_brick_collision(
            Vec2::new(brick_rect.left() - r + 2.0, brick_rect.center().y),
            Vec2::new(400.0, -240.0),
            r,
            &mut bricks,
            &config,
        )
        .expect("left face hit");
        assert!((left.event.hit.normal.x - (-1.0)).abs() < 1e-5);
        assert!((left.velocity.x - (-400.0)).abs() < 1e-3);
        assert!((left.velocity.y - (-240.0)).abs() < 1e-3);
        assert_eq!(circle_vs_rect(left.position, r, &brick_rect), None);

        // Right face impact: flips vx rightward.
        let right = resolve_ball_brick_collision(
            Vec2::new(brick_rect.right() + r - 2.0, brick_rect.center().y),
            Vec2::new(-400.0, 240.0),
            r,
            &mut bricks,
            &config,
        )
        .expect("right face hit");
        assert!((right.event.hit.normal.x - 1.0).abs() < 1e-5);
        assert!((right.velocity.x - 400.0).abs() < 1e-3);
        assert!((right.velocity.y - 240.0).abs() < 1e-3);
        assert_eq!(circle_vs_rect(right.position, r, &brick_rect), None);

        // 45-degree bottom-left corner hit reflects diagonally and preserves speed.
        let corner_vel = Vec2::new(360.0, -360.0);
        let corner = resolve_ball_brick_collision(
            Vec2::new(brick_rect.left() - 6.0, brick_rect.bottom() + 6.0),
            corner_vel,
            r,
            &mut bricks,
            &config,
        )
        .expect("corner hit");
        assert!(corner.event.hit.normal.x < 0.0 && corner.event.hit.normal.y > 0.0);
        assert!((corner.velocity.x - (-360.0)).abs() < 1e-2);
        assert!((corner.velocity.y - 360.0).abs() < 1e-2);
        assert!((corner.velocity.length() - corner_vel.length()).abs() < 1e-2);
        assert_eq!(circle_vs_rect(corner.position, r, &brick_rect), None);

        // Separating velocity (already moving away from brick) does not trigger a false hit.
        let separating = resolve_ball_brick_collision(
            Vec2::new(340.0, brick_rect.bottom() + r - 1.0),
            Vec2::new(200.0, 400.0),
            r,
            &mut bricks,
            &config,
        );
        assert_eq!(separating, None);
    }

    #[test]
    fn substepped_brick_collision_prevents_high_speed_tunneling_through_thin_bricks() {
        let pf = PlayfieldBounds::default_virtual();
        let paddle = Rect::new(pf.left(), pf.bottom() - 20.0, 40.0, 10.0);
        let high_speed_config = BallPhysicsConfig {
            max_speed: 3200.0,
            ..BallPhysicsConfig::default()
        };

        // 1. Ultra-thin horizontal brick (4px tall) with a second brick right behind it.
        // In a single 0.05s step at 3200 u/s the ball would travel 160px — far more than
        // brick thickness + ball diameter (26px) — so naive single-step checks would tunnel straight past.
        let front_brick = Brick::new(BrickKind::Terracotta, Rect::new(500.0, 260.0, 120.0, 4.0));
        let back_brick = Brick::new(BrickKind::Terracotta, Rect::new(500.0, 240.0, 120.0, 4.0));
        let mut bricks = vec![front_brick, back_brick];

        let mut pos = Vec2::new(560.0, 310.0);
        let mut vel = Vec2::new(0.0, -3200.0);
        let mut anti_stuck = BallAntiStuckState::default();

        let events = step_ball_with_bricks(
            &mut pos,
            &mut vel,
            DEFAULT_BALL_RADIUS,
            &mut anti_stuck,
            0.05,
            &pf,
            &paddle,
            &mut bricks,
            &high_speed_config,
        );

        assert!(events.substeps_executed >= 50);
        assert_eq!(events.brick_hits.len(), 1);
        assert_eq!(events.brick_hits[0].brick_index, 0);
        assert!(events.brick_hits[0].destroyed);
        assert!(!bricks[0].is_alive(), "front brick should be destroyed");
        assert!(
            bricks[1].is_alive(),
            "back brick behind the front brick must NOT be hit by tunneling"
        );
        assert!(vel.y > 0.0, "ball must bounce downward off the front brick");
        assert!(
            pos.y > front_brick.bounds.bottom(),
            "ball must stay on the entry side after rebounding"
        );

        // 2. Ultra-thin vertical brick (4px wide) struck horizontally at high speed.
        let wall_brick = Brick::new(BrickKind::ReinforcedStone, Rect::new(620.0, 220.0, 4.0, 140.0));
        let mut side_bricks = vec![wall_brick];
        let mut side_pos = Vec2::new(560.0, 290.0);
        let mut side_vel = Vec2::new(2800.0, -700.0);
        let mut side_anti_stuck = BallAntiStuckState::default();

        let side_events = step_ball_with_bricks(
            &mut side_pos,
            &mut side_vel,
            DEFAULT_BALL_RADIUS,
            &mut side_anti_stuck,
            0.04,
            &pf,
            &paddle,
            &mut side_bricks,
            &high_speed_config,
        );

        assert_eq!(side_events.brick_hits.len(), 1);
        assert_eq!(side_bricks[0].hp, 1, "2-HP brick should take exactly 1 hit");
        assert!(side_vel.x < 0.0, "ball must reflect leftward off thin vertical brick");
        assert!(
            side_pos.x < wall_brick.bounds.left(),
            "ball must not tunnel through thin vertical brick"
        );
    }

    #[test]
    fn brick_seam_collision_avoids_ghost_corners_and_double_damage() {
        let pf = PlayfieldBounds::default_virtual();
        let paddle = Rect::new(pf.left(), pf.bottom() - 20.0, 40.0, 10.0);
        let config = BallPhysicsConfig::default();

        // 1. Zero-gap adjacent bricks: approaching slightly left of seam should bounce cleanly
        // off Brick A's flat bottom face without catching Brick B's internal corner.
        let mut flush_bricks = vec![
            Brick::new(BrickKind::Terracotta, Rect::new(400.0, 240.0, 80.0, 24.0)),
            Brick::new(BrickKind::Terracotta, Rect::new(480.0, 240.0, 80.0, 24.0)),
        ];
        let mut pos = Vec2::new(474.0, 290.0);
        let mut vel = Vec2::new(150.0, -500.0);
        let mut anti_stuck = BallAntiStuckState::default();

        let events = step_ball_with_bricks(
            &mut pos,
            &mut vel,
            DEFAULT_BALL_RADIUS,
            &mut anti_stuck,
            0.06,
            &pf,
            &paddle,
            &mut flush_bricks,
            &config,
        );

        assert_eq!(events.brick_hits.len(), 1, "seam hit must damage only one brick");
        assert_eq!(events.brick_hits[0].brick_index, 0);
        assert!(!flush_bricks[0].is_alive());
        assert!(flush_bricks[1].is_alive());
        assert!(
            (vel.x - 150.0).abs() < 1e-2,
            "flat seam bounce must preserve vx without ghost-corner reversal"
        );
        assert!((vel.y - 500.0).abs() < 1e-2);

        // 2. Small 2px mortar gap between adjacent bricks struck dead-center from below:
        // damages only one brick, bounces downward, and leaves zero residual overlap with either brick.
        let mut mortar_bricks = vec![
            Brick::new(BrickKind::ReinforcedStone, Rect::new(400.0, 240.0, 79.0, 24.0)),
            Brick::new(BrickKind::ReinforcedStone, Rect::new(481.0, 240.0, 79.0, 24.0)),
        ];
        let mut mpos = Vec2::new(480.0, 282.0);
        let mut mvel = Vec2::new(0.0, -500.0);
        let mut m_anti_stuck = BallAntiStuckState::default();

        let mevents = step_ball_with_bricks(
            &mut mpos,
            &mut mvel,
            DEFAULT_BALL_RADIUS,
            &mut m_anti_stuck,
            0.025,
            &pf,
            &paddle,
            &mut mortar_bricks,
            &config,
        );

        assert_eq!(mevents.brick_hits.len(), 1);
        let total_hp: u8 = mortar_bricks.iter().map(|b| b.hp).sum();
        assert_eq!(total_hp, 3, "only one 2-HP brick should take damage on mortar seam hit");
        assert!(mvel.y > 0.0);
        for brick in &mortar_bricks {
            assert_eq!(circle_vs_rect(mpos, DEFAULT_BALL_RADIUS, &brick.bounds), None);
        }
    }

    #[test]
    fn brick_inner_corner_pocket_resolves_both_adjacent_bricks_cleanly() {
        let pf = PlayfieldBounds::default_virtual();
        let paddle = Rect::new(pf.left(), pf.bottom() - 20.0, 40.0, 10.0);
        let config = BallPhysicsConfig::default();

        // L-shaped 90-degree inner pocket: Brick 0 forms the ceiling, Brick 1 forms the right wall.
        let mut bricks = vec![
            Brick::new(BrickKind::SteelGrate, Rect::new(400.0, 200.0, 80.0, 24.0)),
            Brick::new(BrickKind::SteelGrate, Rect::new(480.0, 224.0, 80.0, 48.0)),
        ];

        // Fire ball diagonally up-right straight into the inner corner (480, 224).
        let mut pos = Vec2::new(455.0, 249.0);
        let mut vel = Vec2::new(400.0, -400.0);
        let mut anti_stuck = BallAntiStuckState::default();

        let events = step_ball_with_bricks(
            &mut pos,
            &mut vel,
            DEFAULT_BALL_RADIUS,
            &mut anti_stuck,
            0.06,
            &pf,
            &paddle,
            &mut bricks,
            &config,
        );

        assert_eq!(events.brick_hits.len(), 2, "inner corner must resolve both bounding bricks");
        assert!(vel.x < 0.0 && vel.y > 0.0, "ball must reverse cleanly out of 90° pocket");
        assert!((vel.x - (-400.0)).abs() < 1e-2);
        assert!((vel.y - 400.0).abs() < 1e-2);
        for brick in &bricks {
            assert_eq!(circle_vs_rect(pos, DEFAULT_BALL_RADIUS, &brick.bounds), None);
        }
    }

    #[test]
    fn brick_durability_solidity_and_vertical_trap_anti_stuck_work_together() {
        let pf = PlayfieldBounds::default_virtual();
        let paddle = Rect::new(pf.left(), pf.bottom() - 20.0, 40.0, 10.0);
        let config = BallPhysicsConfig::default();

        // 1. Multi-HP durability and post-destruction pass-through.
        let mut brick_terracotta =
            Brick::new(BrickKind::Terracotta, Rect::new(400.0, 200.0, 60.0, 20.0));
        let mut brick_stone =
            Brick::new(BrickKind::ReinforcedStone, Rect::new(400.0, 200.0, 60.0, 20.0));
        let mut brick_metal =
            Brick::new(BrickKind::RivetedMetal, Rect::new(400.0, 200.0, 60.0, 20.0));
        let mut brick_grate =
            Brick::new(BrickKind::SteelGrate, Rect::new(400.0, 200.0, 60.0, 20.0));

        assert!(brick_terracotta.apply_hit());
        assert!(!brick_terracotta.is_alive());
        assert!(!brick_terracotta.apply_hit());

        assert!(!brick_stone.apply_hit());
        assert_eq!(brick_stone.hp, 1);
        assert!(brick_stone.apply_hit());
        assert!(!brick_stone.is_alive());

        assert!(!brick_metal.apply_hit());
        assert!(!brick_metal.apply_hit());
        assert!(brick_metal.apply_hit());
        assert!(!brick_metal.is_alive());

        for _ in 0..5 {
            assert!(!brick_grate.apply_hit());
            assert!(brick_grate.is_alive());
        }

        // 2. Dead-vertical trap between two indestructible SteelGrate bricks triggers horizontal nudge.
        let mut grates = vec![
            Brick::new(BrickKind::SteelGrate, Rect::new(500.0, 180.0, 120.0, 24.0)),
            Brick::new(BrickKind::SteelGrate, Rect::new(500.0, 260.0, 120.0, 24.0)),
        ];
        let mut pos = Vec2::new(560.0, 232.0);
        let mut vel = Vec2::new(0.0, -500.0);
        let mut anti_stuck = BallAntiStuckState::default();

        let mut broke_vertical_trap = false;
        for _ in 0..120 {
            let ev = step_ball_with_bricks(
                &mut pos,
                &mut vel,
                DEFAULT_BALL_RADIUS,
                &mut anti_stuck,
                FIXED_TIMESTEP_DT,
                &pf,
                &paddle,
                &mut grates,
                &config,
            );
            if ev.anti_stuck_triggered {
                broke_vertical_trap = true;
                break;
            }
        }

        assert!(
            broke_vertical_trap,
            "vertical bounce trap between indestructible bricks must break out horizontally"
        );
        assert!(
            vel.x.abs() / vel.length() >= ANTI_STUCK_HORIZONTAL_NUDGE_RATIO - 1e-3,
            "expected anti-stuck nudge to inject horizontal velocity"
        );
    }

    #[test]
    fn game_state_resolves_ball_brick_collisions_and_updates_sector_progress() {
        let mut state = GameState::new();
        state.phase = GamePhase::Playing;

        // Place a terracotta brick directly above a free ascending ball.
        let target_x = state.playfield.area.center().x;
        state.bricks = vec![
            Brick::new(
                BrickKind::Terracotta,
                Rect::new(target_x - 40.0, 260.0, 80.0, 24.0),
            ),
            Brick::new(
                BrickKind::ReinforcedStone,
                Rect::new(target_x + 80.0, 260.0, 80.0, 24.0),
            ),
        ];
        state.balls = vec![Ball::free(
            Vec2::new(target_x, 340.0),
            Vec2::new(0.0, -MAX_BALL_SPEED),
        )];

        assert_eq!(state.sector_progress().total_destructible, 2);
        assert_eq!(state.sector_progress().destroyed, 0);

        let mut bounced = false;
        for _ in 0..20 {
            state.update(FIXED_TIMESTEP_DT, &InputState::default());
            if state.balls[0].velocity.y > 0.0 {
                bounced = true;
                break;
            }
        }

        assert!(bounced, "ball should bounce downward after breaking terracotta brick");
        assert!(!state.bricks[0].is_alive());
        assert!(state.bricks[1].is_alive());
        assert_eq!(state.sector_progress().destroyed, 1);
        assert!((state.sector_progress().ratio() - 0.5).abs() < 1e-5);
    }

    #[test]
    fn brick_kind_specs_match_screenshot_archetypes_and_symbol_parsing() {
        assert_eq!(
            BrickKind::ALL,
            [
                BrickKind::Terracotta,
                BrickKind::ReinforcedStone,
                BrickKind::RivetedMetal,
                BrickKind::SteelGrate,
            ]
        );

        // Terracotta: standard 1-HP masonry brick.
        let terracotta = BrickKind::Terracotta.spec();
        assert_eq!(terracotta.name, "Terracotta");
        assert_eq!(terracotta.symbol, 'T');
        assert_eq!(terracotta.durability, BrickDurability::Destructible(1));
        assert_eq!(BrickKind::Terracotta.max_hp(), 1);
        assert!(BrickKind::Terracotta.is_destructible());
        assert!(!BrickKind::Terracotta.has_cracked_state());
        assert_eq!(terracotta.base_points, 100);
        assert_eq!(terracotta.visual.surface, BrickSurfaceDetail::PlainMasonry);

        // Reinforced stone: multi-HP block with visible cracked state.
        let stone = BrickKind::ReinforcedStone.spec();
        assert_eq!(stone.name, "Reinforced Stone");
        assert_eq!(stone.symbol, 'S');
        assert_eq!(stone.durability, BrickDurability::Destructible(2));
        assert_eq!(BrickKind::ReinforcedStone.max_hp(), 2);
        assert!(BrickKind::ReinforcedStone.is_destructible());
        assert!(BrickKind::ReinforcedStone.has_cracked_state());
        assert_eq!(stone.base_points, 200);
        assert!(stone.chip_points > 0);
        assert_eq!(stone.visual.surface, BrickSurfaceDetail::StoneBlock);

        // Riveted metal: high-HP riveted steel plate.
        let metal = BrickKind::RivetedMetal.spec();
        assert_eq!(metal.name, "Riveted Metal");
        assert_eq!(metal.symbol, 'M');
        assert_eq!(metal.durability, BrickDurability::Destructible(3));
        assert_eq!(BrickKind::RivetedMetal.max_hp(), 3);
        assert!(BrickKind::RivetedMetal.is_destructible());
        assert!(BrickKind::RivetedMetal.has_cracked_state());
        assert_eq!(metal.base_points, 500);
        assert!(metal.chip_points > stone.chip_points);
        assert_eq!(metal.visual.surface, BrickSurfaceDetail::RivetedPlate);

        // Steel grate: indestructible obstacle.
        let grate = BrickKind::SteelGrate.spec();
        assert_eq!(grate.name, "Steel Grate");
        assert_eq!(grate.symbol, 'G');
        assert_eq!(grate.durability, BrickDurability::Indestructible);
        assert_eq!(BrickKind::SteelGrate.max_hp(), 0);
        assert!(!BrickKind::SteelGrate.is_destructible());
        assert!(!BrickKind::SteelGrate.has_cracked_state());
        assert_eq!(grate.base_points, 0);
        assert_eq!(grate.drop_chance, 0.0);
        assert_eq!(grate.visual.surface, BrickSurfaceDetail::SteelGrate);

        // Drop chances increase with destructible toughness and stay in [0, 1].
        assert!(terracotta.drop_chance > 0.0);
        assert!(stone.drop_chance > terracotta.drop_chance);
        assert!(metal.drop_chance > stone.drop_chance);
        assert!(metal.drop_chance <= 1.0);

        // Case-insensitive ASCII symbol round-trip and distinct visual colors in valid [0, 1] range.
        for kind in BrickKind::ALL {
            let sym = kind.symbol();
            assert_eq!(BrickKind::from_symbol(sym), Some(kind));
            assert_eq!(BrickKind::from_symbol(sym.to_ascii_lowercase()), Some(kind));
            let vis = kind.visual();
            for rgba in [
                vis.base_fill,
                vis.damaged_fill,
                vis.critical_fill,
                vis.highlight,
                vis.border,
                vis.detail_accent,
                vis.crack_color,
            ] {
                for ch in rgba.to_array() {
                    assert!((0.0..=1.0).contains(&ch));
                }
            }
        }
        assert_eq!(BrickKind::from_symbol('.'), None);
        assert_eq!(BrickKind::from_symbol(' '), None);
        assert_eq!(BrickKind::from_symbol('X'), None);
    }

    #[test]
    fn brick_damage_states_cracked_transitions_and_hit_outcomes_work_for_all_types() {
        let bounds = Rect::new(200.0, 140.0, 80.0, 24.0);

        // 1. Terracotta: Intact -> Destroyed in one hit, never enters Cracked state.
        let mut terracotta = Brick::new(BrickKind::Terracotta, bounds);
        assert_eq!(terracotta.damage_state(), BrickDamageState::Intact);
        assert!(!terracotta.is_cracked());
        assert!((terracotta.health_ratio() - 1.0).abs() < 1e-5);
        assert_eq!(terracotta.fill_color(), BrickKind::Terracotta.visual().base_fill);

        assert_eq!(terracotta.hit(), BrickHitOutcome::Destroyed { points: 100 });
        assert_eq!(terracotta.damage_state(), BrickDamageState::Destroyed);
        assert!(!terracotta.is_alive());
        assert!(!terracotta.is_cracked());
        assert_eq!(terracotta.damage_taken(), 1);
        assert_eq!(terracotta.health_ratio(), 0.0);
        assert_eq!(terracotta.hit(), BrickHitOutcome::Ignored);

        // 2. ReinforcedStone: Intact (2 HP) -> Cracked (1 HP) -> Destroyed (0 HP).
        let mut stone = Brick::new(BrickKind::ReinforcedStone, bounds);
        assert_eq!(stone.damage_state(), BrickDamageState::Intact);
        assert_eq!(stone.damage_state().crack_level(), 0);

        let stone_hit1 = stone.hit();
        assert_eq!(
            stone_hit1,
            BrickHitOutcome::Damaged {
                remaining_hp: 1,
                state: BrickDamageState::Cracked,
                chip_points: 25,
            }
        );
        assert!(stone_hit1.was_damaged());
        assert!(!stone_hit1.is_destroyed());
        assert_eq!(stone.damage_state(), BrickDamageState::Cracked);
        assert!(stone.is_cracked());
        assert_eq!(stone.damage_state().crack_level(), 1);
        assert_eq!(stone.damage_taken(), 1);
        assert!((stone.health_ratio() - 0.5).abs() < 1e-5);
        assert_eq!(stone.fill_color(), BrickKind::ReinforcedStone.visual().damaged_fill);

        let stone_hit2 = stone.hit();
        assert_eq!(stone_hit2, BrickHitOutcome::Destroyed { points: 200 });
        assert!(stone_hit2.is_destroyed());
        assert_eq!(stone.damage_state(), BrickDamageState::Destroyed);
        assert!(!stone.is_alive());

        // 3. RivetedMetal: Intact (3 HP) -> Cracked (2 HP) -> HeavilyCracked (1 HP) -> Destroyed.
        let mut metal = Brick::new(BrickKind::RivetedMetal, bounds);
        assert_eq!(metal.damage_state(), BrickDamageState::Intact);

        assert_eq!(
            metal.hit(),
            BrickHitOutcome::Damaged {
                remaining_hp: 2,
                state: BrickDamageState::Cracked,
                chip_points: 50,
            }
        );
        assert!(metal.is_cracked());
        assert_eq!(metal.damage_state().crack_level(), 1);
        assert_eq!(metal.fill_color(), BrickKind::RivetedMetal.visual().damaged_fill);

        assert_eq!(
            metal.hit(),
            BrickHitOutcome::Damaged {
                remaining_hp: 1,
                state: BrickDamageState::HeavilyCracked,
                chip_points: 50,
            }
        );
        assert!(metal.is_cracked());
        assert_eq!(metal.damage_state().crack_level(), 2);
        assert_eq!(metal.damage_taken(), 2);
        assert_eq!(metal.fill_color(), BrickKind::RivetedMetal.visual().critical_fill);

        assert_eq!(metal.hit(), BrickHitOutcome::Destroyed { points: 500 });
        assert_eq!(metal.damage_state(), BrickDamageState::Destroyed);

        // 4. SteelGrate: Indestructible regardless of repeated or heavy hits.
        let mut grate = Brick::new(BrickKind::SteelGrate, bounds);
        assert_eq!(grate.damage_state(), BrickDamageState::Indestructible);
        assert!(!grate.is_cracked());
        assert_eq!(grate.damage_state().crack_level(), 0);
        assert_eq!(grate.hit(), BrickHitOutcome::Deflected);
        assert!(grate.take_damage(10).was_deflected());
        assert!(grate.is_alive());
        assert_eq!(grate.damage_taken(), 0);
        assert!((grate.health_ratio() - 1.0).abs() < 1e-5);
        assert_eq!(grate.fill_color(), BrickKind::SteelGrate.visual().base_fill);
    }

    #[test]
    fn brick_custom_hp_and_multi_damage_handle_edge_cases_safely() {
        let bounds = Rect::new(300.0, 160.0, 80.0, 24.0);

        // Destructible custom HP clamps 0 -> 1; indestructible always forces 0.
        let clamped_stone = Brick::with_hp(BrickKind::ReinforcedStone, bounds, 0);
        assert_eq!(clamped_stone.max_hp, 1);
        assert_eq!(clamped_stone.hp, 1);
        assert_eq!(clamped_stone.damage_state(), BrickDamageState::Intact);

        let custom_grate = Brick::with_hp(BrickKind::SteelGrate, bounds, 5);
        assert_eq!(custom_grate.max_hp, 0);
        assert_eq!(custom_grate.hp, 0);
        assert_eq!(custom_grate.damage_state(), BrickDamageState::Indestructible);

        // Zero damage is ignored; multi-damage saturates cleanly without underflow.
        let mut heavy_metal = Brick::with_hp(BrickKind::RivetedMetal, bounds, 4);
        assert_eq!(heavy_metal.take_damage(0), BrickHitOutcome::Ignored);
        assert_eq!(heavy_metal.hp, 4);
        assert_eq!(heavy_metal.damage_state(), BrickDamageState::Intact);

        assert_eq!(
            heavy_metal.take_damage(2),
            BrickHitOutcome::Damaged {
                remaining_hp: 2,
                state: BrickDamageState::Cracked,
                chip_points: 50,
            }
        );
        assert_eq!(
            heavy_metal.take_damage(5),
            BrickHitOutcome::Destroyed { points: 500 }
        );
        assert_eq!(heavy_metal.hp, 0);
        assert_eq!(heavy_metal.take_damage(1), BrickHitOutcome::Ignored);
    }

    #[test]
    fn ball_impacts_transition_stone_and_metal_bricks_into_cracked_states() {
        let pf = PlayfieldBounds::default_virtual();
        let paddle = Rect::new(pf.left(), pf.bottom() - 20.0, 40.0, 10.0);
        let config = BallPhysicsConfig::default();

        // Reinforced stone transitions Intact -> Cracked on ball impact.
        let mut stone_bricks = vec![Brick::new(
            BrickKind::ReinforcedStone,
            Rect::new(500.0, 220.0, 100.0, 24.0),
        )];
        let mut pos = Vec2::new(550.0, 270.0);
        let mut vel = Vec2::new(0.0, -500.0);
        let mut anti_stuck = BallAntiStuckState::default();

        let ev = step_ball_with_bricks(
            &mut pos,
            &mut vel,
            DEFAULT_BALL_RADIUS,
            &mut anti_stuck,
            0.06,
            &pf,
            &paddle,
            &mut stone_bricks,
            &config,
        );
        assert_eq!(ev.brick_hits.len(), 1);
        assert!(!ev.brick_hits[0].destroyed);
        assert_eq!(stone_bricks[0].damage_state(), BrickDamageState::Cracked);
        assert!(stone_bricks[0].is_cracked());
        assert!(vel.y > 0.0);

        // Riveted metal transitions Intact -> Cracked -> HeavilyCracked across two impacts.
        let mut metal_bricks = vec![Brick::new(
            BrickKind::RivetedMetal,
            Rect::new(500.0, 220.0, 100.0, 24.0),
        )];
        for expected_state in [BrickDamageState::Cracked, BrickDamageState::HeavilyCracked] {
            let mut mpos = Vec2::new(550.0, 270.0);
            let mut mvel = Vec2::new(0.0, -500.0);
            let mut m_anti = BallAntiStuckState::default();
            let mev = step_ball_with_bricks(
                &mut mpos,
                &mut mvel,
                DEFAULT_BALL_RADIUS,
                &mut m_anti,
                0.06,
                &pf,
                &paddle,
                &mut metal_bricks,
                &config,
            );
            assert_eq!(mev.brick_hits.len(), 1);
            assert!(!mev.brick_hits[0].destroyed);
            assert_eq!(metal_bricks[0].damage_state(), expected_state);
            assert!(metal_bricks[0].is_cracked());
        }
    }

    #[test]
    fn running_bond_layout_metrics_and_seam_alignment_are_exact() {
        let pf = PlayfieldBounds::default_virtual();
        let config = WallLayoutConfig::running_bond_default();
        let metrics = config
            .compute_metrics(&pf)
            .expect("default running-bond config should fit virtual playfield");

        assert!((metrics.wall_left - (pf.left() + 12.0)).abs() < 1e-5);
        assert!((metrics.wall_top - (pf.top() + 12.0)).abs() < 1e-5);
        assert!((metrics.wall_width - 920.0).abs() < 1e-5);
        assert!((metrics.full_brick_width - 80.0).abs() < 1e-5);
        assert!((metrics.half_brick_width - 38.0).abs() < 1e-5);
        assert!((metrics.pitch_x - 84.0).abs() < 1e-5);
        assert!((metrics.brick_height - 34.0).abs() < 1e-5);

        // Even row: 11 full-width bricks flush with left and right wall margins.
        assert_eq!(metrics.expected_slots_for_row(0), 11);
        let even_first = metrics.slot_rect(0, 0).expect("even col 0");
        let even_last = metrics.slot_rect(0, 10).expect("even col 10");
        assert!(metrics.slot_rect(0, 11).is_none());
        assert!((even_first.left() - metrics.wall_left).abs() < 1e-5);
        assert!((even_last.right() - metrics.wall_right()).abs() < 1e-5);
        assert!((even_first.width - 80.0).abs() < 1e-5);

        // Odd row: 12 slots = left half-brick, 10 staggered full bricks, right half-brick.
        assert_eq!(metrics.expected_slots_for_row(1), 12);
        assert!(metrics.is_half_slot(1, 0));
        assert!(!metrics.is_half_slot(1, 1));
        assert!(metrics.is_half_slot(1, 11));
        assert!(!metrics.is_half_slot(0, 0));

        let odd_left_cap = metrics.slot_rect(1, 0).expect("odd left half-brick");
        let odd_right_cap = metrics.slot_rect(1, 11).expect("odd right half-brick");
        assert!(metrics.slot_rect(1, 12).is_none());
        assert!((odd_left_cap.left() - metrics.wall_left).abs() < 1e-5);
        assert!((odd_left_cap.width - 38.0).abs() < 1e-5);
        assert!((odd_right_cap.right() - metrics.wall_right()).abs() < 1e-5);
        assert!((odd_right_cap.width - 38.0).abs() < 1e-5);

        // Every interior full brick on odd row 1 centers directly over the mortar seam
        // between even-row bricks (col - 1) and (col), with uniform horizontal and vertical gaps.
        for col in 1..11 {
            let odd_brick = metrics.slot_rect(1, col).expect("odd full brick");
            let prev_odd = metrics.slot_rect(1, col - 1).expect("prev odd brick");
            let even_left = metrics.slot_rect(0, col - 1).expect("even left");
            let even_right = metrics.slot_rect(0, col).expect("even right");
            let mortar_midpoint = (even_left.right() + even_right.left()) * 0.5;

            assert!((odd_brick.width - 80.0).abs() < 1e-5);
            assert!((odd_brick.center().x - mortar_midpoint).abs() < 1e-4);
            assert!((odd_brick.left() - prev_odd.right() - metrics.gap_x).abs() < 1e-4);
            assert!((odd_brick.top() - even_left.bottom() - metrics.gap_y).abs() < 1e-4);
        }
        let odd_last_full = metrics.slot_rect(1, 10).expect("odd col 10");
        assert!((odd_right_cap.left() - odd_last_full.right() - metrics.gap_x).abs() < 1e-4);

        // StaggeredFullOnly shifts odd rows by 0.5 * pitch_x without half-brick end-caps.
        let staggered_full = WallLayoutConfig {
            style: WallLayoutStyle::StaggeredFullOnly,
            columns: 8,
            ..WallLayoutConfig::default()
        };
        let sf_metrics = staggered_full.compute_metrics(&pf).expect("staggered_full_only");
        assert_eq!(sf_metrics.expected_slots_for_row(0), 8);
        assert_eq!(sf_metrics.expected_slots_for_row(1), 7);
        let sf_even0 = sf_metrics.slot_rect(0, 0).expect("even 0");
        let sf_odd0 = sf_metrics.slot_rect(1, 0).expect("odd 0");
        assert!((sf_odd0.left() - (sf_even0.left() + 0.5 * sf_metrics.pitch_x)).abs() < 1e-4);
        assert!((sf_odd0.width - sf_even0.width).abs() < 1e-5);

        // UniformGrid aligns every row identically.
        let uniform = WallLayoutConfig {
            style: WallLayoutStyle::UniformGrid,
            columns: 10,
            ..WallLayoutConfig::default()
        };
        let u_metrics = uniform.compute_metrics(&pf).expect("uniform_grid");
        assert_eq!(u_metrics.expected_slots_for_row(0), 10);
        assert_eq!(u_metrics.expected_slots_for_row(1), 10);
        assert!(
            (u_metrics.slot_rect(0, 3).unwrap().left()
                - u_metrics.slot_rect(1, 3).unwrap().left())
            .abs()
                < 1e-5
        );
    }

    #[test]
    fn builtin_sector_catalog_loads_and_instantiates_all_sectors_validly() {
        let pf = PlayfieldBounds::default_virtual();
        let paddle = Paddle::centered_in(&pf);
        let catalog = SectorCatalog::builtin();

        assert!(catalog.len() >= 4);
        assert!(!catalog.is_empty());

        // First sector is SECTOR 03-B // BRICK FABRICATION matching Screenshot.jpeg.
        let first = catalog.get(0).expect("opening sector");
        assert_eq!(first.code, "SECTOR 03-B");
        assert_eq!(first.title, "BRICK FABRICATION");
        assert_eq!(first.display_header(), "SECTOR 03-B // BRICK FABRICATION");
        assert_eq!(first.layout.style, WallLayoutStyle::RunningBond);
        assert_eq!(first.layout.columns, 11);
        assert_eq!(first.row_count(), 7);
        assert_eq!(first.total_brick_count(), 80);
        assert_eq!(first.destructible_brick_count(), 77);
        assert_eq!(first.indestructible_brick_count(), 3);

        // Case-insensitive lookup by sector code works.
        let (found_idx, found_bp) = catalog
            .find_by_code("  sector 03-b ")
            .expect("should find SECTOR 03-B");
        assert_eq!(found_idx, 0);
        assert_eq!(found_bp.title, "BRICK FABRICATION");

        let sector_03b = catalog
            .instantiate(0, &pf)
            .expect("sector 0 exists")
            .expect("sector 0 instantiates");
        for kind in BrickKind::ALL {
            assert!(
                sector_03b.bricks.iter().any(|b| b.kind == kind),
                "SECTOR 03-B should include brick archetype {:?}",
                kind
            );
        }

        // Every built-in sector instantiates cleanly inside the playfield with zero brick overlap.
        for idx in 0..catalog.len() {
            let def = catalog
                .instantiate(idx, &pf)
                .expect("catalog index in bounds")
                .expect("built-in sector must fit playfield");

            let progress = SectorProgress::from_bricks(&def.bricks);
            assert!(
                progress.total_destructible > 0,
                "sector {} must have destructible bricks",
                def.display_header()
            );
            assert_eq!(progress.destroyed, 0);
            assert!(!progress.is_cleared());

            for (i, brick) in def.bricks.iter().enumerate() {
                let b = brick.bounds;
                assert!(b.width > 0.0 && b.height > 0.0);
                assert!(b.left() >= pf.left() - 1e-4);
                assert!(b.right() <= pf.right() + 1e-4);
                assert!(b.top() >= pf.top() - 1e-4);
                assert!(
                    b.bottom() <= paddle.bounds.top() - 100.0,
                    "sector {} brick {} should leave ample launch clearance above paddle",
                    def.display_header(),
                    i
                );

                for other in &def.bricks[(i + 1)..] {
                    assert!(
                        !b.intersects(&other.bounds),
                        "sector {} bricks must never overlap",
                        def.display_header()
                    );
                }
            }
        }
    }

    #[test]
    fn sector_parser_handles_data_driven_formats_comments_and_file_loading() {
        // Minimal running-bond definition with inferred columns, CRLF, comments, mixed case, and empties.
        let raw = "# Custom test sector\r\n\
                   code: SECTOR 99-X # inline comment\r\n\
                   title: TEST RIG\r\n\
                   layout:\r\n\
                     t  S  m  g\r\n\
                   S  .  T  .  M\r\n";

        let bp = SectorBlueprint::parse(raw).expect("valid custom sector should parse");
        assert_eq!(bp.code, "SECTOR 99-X");
        assert_eq!(bp.title, "TEST RIG");
        assert_eq!(bp.layout.style, WallLayoutStyle::RunningBond);
        assert_eq!(bp.layout.columns, 4);
        assert_eq!(bp.row_count(), 2);
        assert_eq!(bp.total_brick_count(), 7);
        assert_eq!(bp.destructible_brick_count(), 6);
        assert_eq!(bp.indestructible_brick_count(), 1);

        let pf = PlayfieldBounds::default_virtual();
        let def = bp.instantiate(&pf).expect("custom sector should instantiate");
        assert_eq!(def.bricks.len(), 7);
        assert_eq!(def.bricks[0].kind, BrickKind::Terracotta);
        assert_eq!(def.bricks[1].kind, BrickKind::ReinforcedStone);
        assert_eq!(def.bricks[2].kind, BrickKind::RivetedMetal);
        assert_eq!(def.bricks[3].kind, BrickKind::SteelGrate);
        // Row 1 col 0 and col 4 are half-width end-caps.
        let full_w = def.bricks[0].bounds.width;
        let half_w = def.bricks[4].bounds.width;
        assert!((half_w * 2.0 + bp.layout.gap_x - full_w).abs() < 1e-4);
        assert!((def.bricks[6].bounds.width - half_w).abs() < 1e-4);

        // StaggeredFullOnly & UniformGrid parsing.
        let staggered_src = "code: S-1\ntitle: STAG\nstyle: staggered_full_only\nlayout:\nT S M T\nS T S\n";
        let staggered_bp = SectorBlueprint::parse(staggered_src).expect("staggered_full_only");
        assert_eq!(staggered_bp.layout.style, WallLayoutStyle::StaggeredFullOnly);
        assert_eq!(staggered_bp.layout.columns, 4);
        assert_eq!(staggered_bp.total_brick_count(), 7);

        let uniform_src = "code: U-1\ntitle: GRID\nstyle: uniform_grid\ncolumns: 3\nlayout:\nT S M\nM . T\n";
        let uniform_bp = SectorBlueprint::parse(uniform_src).expect("uniform_grid");
        assert_eq!(uniform_bp.layout.style, WallLayoutStyle::UniformGrid);
        assert_eq!(uniform_bp.total_brick_count(), 5);

        // Disk loader parses the real assets/sectors/sector_03b_brick_fabrication.sector file.
        let asset_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/sectors/sector_03b_brick_fabrication.sector");
        let loaded = load_sector_from_file(&asset_path)
            .expect("built-in sector file on disk should load and parse");
        assert_eq!(loaded, *SectorCatalog::builtin().get(0).unwrap());
    }

    #[test]
    fn sector_parser_and_layout_reject_malformed_definitions_with_clear_errors() {
        // Missing required metadata fields.
        assert_eq!(
            SectorBlueprint::parse("title: ONLY TITLE\nlayout:\nT T\n"),
            Err(SectorParseError::MissingField("code"))
        );
        assert_eq!(
            SectorBlueprint::parse("code: S-0\nlayout:\nT T\n"),
            Err(SectorParseError::MissingField("title"))
        );
        assert_eq!(
            SectorBlueprint::parse("code: S-0\ntitle: EMPTY\nlayout:\n"),
            Err(SectorParseError::EmptyLayout)
        );

        // Unknown header and invalid field value.
        assert!(matches!(
            SectorBlueprint::parse("code: S-0\ntitle: X\nbogus: 1\nlayout:\nT\n"),
            Err(SectorParseError::UnknownField { line: 3, .. })
        ));
        assert!(matches!(
            SectorBlueprint::parse("code: S-0\ntitle: X\nstyle: diagonal\nlayout:\nT\n"),
            Err(SectorParseError::InvalidFieldValue { line: 3, .. })
        ));
        assert!(matches!(
            SectorBlueprint::parse("code: S-0\ntitle: X\nbrick_height: NaN\nlayout:\nT\n"),
            Err(SectorParseError::InvalidFieldValue { line: 3, .. })
        ));

        // Unknown brick symbol reports line, row, and column.
        assert_eq!(
            SectorBlueprint::parse("code: S-0\ntitle: X\nlayout:\nT Z T\n"),
            Err(SectorParseError::UnknownBrickSymbol {
                line: 4,
                row: 0,
                col: 1,
                symbol: 'Z',
            })
        );

        // Odd running-bond row missing end-cap slot triggers RowWidthMismatch.
        assert_eq!(
            SectorBlueprint::parse("code: S-0\ntitle: X\ncolumns: 4\nlayout:\nT T T T\nT T T T\n"),
            Err(SectorParseError::RowWidthMismatch {
                line: 6,
                row: 1,
                expected: 5,
                actual: 4,
            })
        );

        // All-indestructible layout is rejected.
        assert_eq!(
            SectorBlueprint::parse("code: S-0\ntitle: GRATES\ncolumns: 2\nlayout:\nG G\n. G .\n"),
            Err(SectorParseError::NoDestructibleBricks)
        );

        // Wall exceeding playfield vertical clearance is rejected during instantiation.
        let pf = PlayfieldBounds::default_virtual();
        let tall_cfg = WallLayoutConfig {
            style: WallLayoutStyle::UniformGrid,
            columns: 2,
            brick_height: 200.0,
            ..WallLayoutConfig::default()
        };
        let tall_rows = vec![
            vec![Some(BrickKind::Terracotta), Some(BrickKind::Terracotta)],
            vec![Some(BrickKind::Terracotta), Some(BrickKind::Terracotta)],
            vec![Some(BrickKind::Terracotta), Some(BrickKind::Terracotta)],
        ];
        assert!(matches!(
            build_wall_bricks(&tall_rows, &tall_cfg, &pf),
            Err(SectorLayoutError::ExceedsPlayfieldHeight { .. })
        ));

        // Excessive horizontal gap that collapses half-brick width is rejected.
        let cramped_cfg = WallLayoutConfig {
            style: WallLayoutStyle::RunningBond,
            columns: 20,
            gap_x: 40.0,
            ..WallLayoutConfig::default()
        };
        assert!(matches!(
            cramped_cfg.compute_metrics(&pf),
            Err(SectorLayoutError::DegenerateBrickDimensions { .. })
        ));
    }

    #[test]
    fn game_state_loads_running_bond_sector_03b_and_switches_catalog_sectors() {
        let mut state = GameState::new();
        assert_eq!(state.sector_index, 0);
        assert_eq!(state.sector.display_header(), "SECTOR 03-B // BRICK FABRICATION");
        assert!(state.sector_count() >= 4);
        assert_eq!(state.bricks.len(), 80);
        assert_eq!(state.sector_progress().total_destructible, 77);
        assert_eq!(state.sector_progress().destroyed, 0);

        // Switching to sector 1 loads SECTOR 04-A // FOUNDRY KILN.
        assert!(state.load_sector(1));
        assert_eq!(state.sector_index, 1);
        assert_eq!(state.sector.display_header(), "SECTOR 04-A // FOUNDRY KILN");
        assert!(state.sector_progress().total_destructible > 0);

        // Out-of-range sector load fails safely without clobbering current sector.
        assert!(!state.load_sector(999));
        assert_eq!(state.sector_index, 1);
        assert_eq!(state.sector.code, "SECTOR 04-A");

        // Reloading sector 0 and launching the ball damages or destroys bricks in the staggered wall.
        assert!(state.load_sector(0));
        state.phase = GamePhase::Serving;
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                launch_or_fire: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Playing);

        let initial_total_hp: u32 = state.bricks.iter().map(|b| b.hp as u32).sum();
        for _ in 0..120 {
            state.update(FIXED_TIMESTEP_DT, &InputState::default());
        }
        let remaining_total_hp: u32 = state.bricks.iter().map(|b| b.hp as u32).sum();
        assert!(
            remaining_total_hp < initial_total_hp,
            "launched ball should strike and damage the running-bond SECTOR 03-B brick wall"
        );
    }

    #[test]
    fn sector_progress_tracks_exact_and_rounded_percentages_and_never_falsely_reports_100() {
        // Empty or indestructible-only brick lists stay at 0% and never report cleared.
        let empty = SectorProgress::from_bricks(&[]);
        assert_eq!(empty.total_destructible, 0);
        assert_eq!(empty.destroyed, 0);
        assert_eq!(empty.remaining(), 0);
        assert_eq!(empty.ratio(), 0.0);
        assert_eq!(empty.percentage(), 0.0);
        assert_eq!(empty.percentage_rounded(), 0);
        assert!(!empty.is_cleared());

        let grates_only = vec![
            Brick::new(BrickKind::SteelGrate, Rect::new(0.0, 0.0, 40.0, 20.0)),
            Brick::new(BrickKind::SteelGrate, Rect::new(40.0, 0.0, 40.0, 20.0)),
        ];
        let grates_progress = SectorProgress::from_bricks(&grates_only);
        assert_eq!(grates_progress.total_destructible, 0);
        assert_eq!(grates_progress.percentage_rounded(), 0);
        assert!(!grates_progress.is_cleared());

        // 199 of 200 destructible bricks destroyed (99.5%) must clamp display percentage to 99%.
        let mut bricks: Vec<Brick> = (0..200)
            .map(|i| {
                let mut b = Brick::new(
                    BrickKind::Terracotta,
                    Rect::new(i as f32 * 2.0, 0.0, 1.0, 1.0),
                );
                if i < 199 {
                    b.hp = 0;
                }
                b
            })
            .collect();
        bricks.push(Brick::new(
            BrickKind::SteelGrate,
            Rect::new(500.0, 0.0, 40.0, 20.0),
        ));

        let almost = SectorProgress::from_bricks(&bricks);
        assert_eq!(almost.total_destructible, 200);
        assert_eq!(almost.destroyed, 199);
        assert_eq!(almost.remaining(), 1);
        assert!((almost.percentage() - 99.5).abs() < 1e-4);
        assert_eq!(almost.percentage_rounded(), 99);
        assert!(!almost.is_cleared());

        // Destroying the final destructible brick reaches 100% and clears despite SteelGrate.
        bricks[199].hp = 0;
        let done = SectorProgress::from_bricks(&bricks);
        assert_eq!(done.destroyed, 200);
        assert_eq!(done.remaining(), 0);
        assert!((done.percentage() - 100.0).abs() < 1e-4);
        assert_eq!(done.percentage_rounded(), 100);
        assert!(done.is_cleared());
    }

    #[test]
    fn resolve_next_sector_handles_sequential_looping_non_looping_and_empty_catalogs() {
        let catalog = SectorCatalog::builtin();
        assert_eq!(catalog.len(), 4);

        let next_from_0 = resolve_next_sector(&catalog, 0, true).expect("sector 1 should follow 0");
        assert_eq!(
            next_from_0,
            NextSectorTarget {
                index: 1,
                code: "SECTOR 04-A".to_string(),
                title: "FOUNDRY KILN".to_string(),
                wrapped_cycle: false,
            }
        );
        assert_eq!(next_from_0.display_header(), "SECTOR 04-A // FOUNDRY KILN");

        let wrap_from_last =
            resolve_next_sector(&catalog, 3, true).expect("looping catalog should wrap to 0");
        assert_eq!(wrap_from_last.index, 0);
        assert_eq!(wrap_from_last.code, "SECTOR 03-B");
        assert!(wrap_from_last.wrapped_cycle);

        // Non-looping stops after the final sector.
        assert_eq!(resolve_next_sector(&catalog, 3, false), None);

        // Empty catalog always returns None safely.
        let empty_catalog = SectorCatalog::from_blueprints(Vec::new());
        assert_eq!(resolve_next_sector(&empty_catalog, 0, true), None);
        assert_eq!(resolve_next_sector(&empty_catalog, 0, false), None);
    }

    #[test]
    fn breaking_final_destructible_brick_triggers_sector_clear_ignoring_steel_grates() {
        let mut state = GameState::new();
        state.phase = GamePhase::Playing;
        state.score.score = 12_500;
        state.score.high_score = 50_000;
        state.integrity = 2;

        let target_x = state.playfield.area.center().x;
        // One destructible brick left + one indestructible steel grate.
        state.bricks = vec![
            Brick::new(
                BrickKind::Terracotta,
                Rect::new(target_x - 40.0, 260.0, 80.0, 24.0),
            ),
            Brick::new(
                BrickKind::SteelGrate,
                Rect::new(target_x + 80.0, 260.0, 80.0, 24.0),
            ),
        ];
        // Also place a second ball already entering the bottom miss zone on the same tick
        // to verify sector clear takes precedence over ball loss.
        state.balls = vec![
            Ball::free(
                Vec2::new(target_x, 294.0),
                Vec2::new(0.0, -MAX_BALL_SPEED),
            ),
            Ball::free(
                Vec2::new(target_x + 120.0, state.playfield.miss_line_y() + 20.0),
                Vec2::new(0.0, DEFAULT_BALL_SPEED),
            ),
        ];
        state.lasers.push(LaserBolt {
            bounds: Rect::new(target_x, 400.0, 4.0, 14.0),
            velocity_y: -600.0,
        });
        state.falling_powerups.push(FallingPowerUp {
            kind: PowerUpKind::BonusScore,
            position: Vec2::new(target_x, 380.0),
            velocity: Vec2::new(0.0, 120.0),
            size: Vec2::new(24.0, 24.0),
        });
        state
            .active_modules
            .activate_or_refresh(PowerUpKind::OversizedBeam, 8.0);
        state.paddle.set_width_clamped(240.0, &state.playfield);
        state.paddle.set_center_x_clamped(300.0, &state.playfield);

        assert!((state.sector_progress_percent() - 0.0).abs() < 1e-5);

        let mut cleared = false;
        for _ in 0..10 {
            state.update(FIXED_TIMESTEP_DT, &InputState::default());
            if state.phase == GamePhase::SectorClear {
                cleared = true;
                break;
            }
        }

        assert!(cleared, "breaking final destructible brick must enter SectorClear");
        assert_eq!(state.sectors_cleared, 1);
        assert_eq!(state.sector_progress().percentage_rounded(), 100);
        assert!(state.bricks[1].is_alive(), "steel grate remains intact");

        let transition = state
            .sector_clear
            .as_ref()
            .expect("SectorClearTransition metadata should be populated");
        assert_eq!(transition.cleared_sector_index, 0);
        assert_eq!(
            transition.cleared_display_header(),
            "SECTOR 03-B // BRICK FABRICATION"
        );
        assert_eq!(
            transition.next_display_header().as_deref(),
            Some("SECTOR 04-A // FOUNDRY KILN")
        );
        assert!(!transition.wrapped_campaign_cycle());
        assert_eq!(transition.final_progress.percentage_rounded(), 100);

        // Confirming with launch_or_fire immediately transitions to sector 1 in Serving phase
        // with clean playfield entities while preserving score and integrity.
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                launch_or_fire: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Serving);
        assert_eq!(state.sector_index, 1);
        assert_eq!(state.sector.display_header(), "SECTOR 04-A // FOUNDRY KILN");
        assert_eq!(state.campaign_cycle, 1);
        assert!(state.sector_clear.is_none());
        assert_eq!(state.sector_progress().destroyed, 0);
        assert_eq!(state.sector_progress().percentage_rounded(), 0);
        assert_eq!(state.balls.len(), 1);
        assert!(state.balls[0].attached_to_paddle);
        assert!((state.paddle.bounds.width - state.paddle.base_width).abs() < 1e-5);
        assert!(
            (state.paddle.center_x() - state.playfield.area.center().x).abs() < 1e-4,
            "paddle should re-center on new sector"
        );
        assert!(state.lasers.is_empty());
        assert!(state.falling_powerups.is_empty());
        assert!(state.active_modules.modules.is_empty());
        assert_eq!(state.score.score, 12_500 + BrickKind::Terracotta.base_points());
        assert_eq!(state.score.high_score, 50_000);
        assert_eq!(state.score.combo_multiplier, 1);
        assert_eq!(state.integrity, 2);
    }

    #[test]
    fn sector_clear_auto_advances_after_delay_and_supports_manual_only_mode() {
        let mut state = GameState::new();
        state.progression = SectorProgressionConfig {
            auto_advance_delay: Some(1.0),
            loop_catalog: true,
        };
        state.phase = GamePhase::Playing;
        for brick in &mut state.bricks {
            if brick.is_destructible() {
                brick.hp = 0;
            }
        }

        // One tick in Playing detects 100% progress and enters SectorClear.
        state.update(FIXED_TIMESTEP_DT, &InputState::default());
        assert_eq!(state.phase, GamePhase::SectorClear);
        assert_eq!(state.sector_index, 0);

        // Advance 0.5s: still in SectorClear at 50% of auto-advance timer.
        state.update(0.5, &InputState::default());
        assert_eq!(state.phase, GamePhase::SectorClear);
        let transition = state.sector_clear.as_ref().unwrap();
        assert!((transition.remaining_auto_advance_seconds().unwrap() - 0.5).abs() < 1e-4);
        assert!((transition.auto_advance_ratio().unwrap() - 0.5).abs() < 1e-4);

        // Advance another 0.5s: reaches 1.0s delay and auto-advances to sector 1.
        state.update(0.5, &InputState::default());
        assert_eq!(state.phase, GamePhase::Serving);
        assert_eq!(state.sector_index, 1);
        assert_eq!(state.sector.code, "SECTOR 04-A");

        // Manual-only mode (`auto_advance_delay: None`) stays in SectorClear until launch_or_fire.
        state.progression.auto_advance_delay = None;
        state.phase = GamePhase::Playing;
        for brick in &mut state.bricks {
            if brick.is_destructible() {
                brick.hp = 0;
            }
        }
        state.update(FIXED_TIMESTEP_DT, &InputState::default());
        assert_eq!(state.phase, GamePhase::SectorClear);

        state.update(DEFAULT_SECTOR_CLEAR_AUTO_ADVANCE_SECONDS * 4.0, &InputState::default());
        assert_eq!(state.phase, GamePhase::SectorClear);
        assert_eq!(state.sector_index, 1);
        assert_eq!(
            state
                .sector_clear
                .as_ref()
                .unwrap()
                .remaining_auto_advance_seconds(),
            None
        );

        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                launch_or_fire: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Serving);
        assert_eq!(state.sector_index, 2);
        assert_eq!(state.sector.code, "SECTOR 05-C");
    }

    #[test]
    fn full_catalog_progression_wraps_campaign_cycle_and_respects_non_looping_mode() {
        let mut state = GameState::new();
        assert_eq!(state.sector_count(), 4);
        assert_eq!(state.campaign_cycle, 1);
        assert_eq!(state.sectors_cleared, 0);

        let expected_codes = ["SECTOR 03-B", "SECTOR 04-A", "SECTOR 05-C", "SECTOR 06-D"];
        for (idx, expected_code) in expected_codes.iter().enumerate() {
            assert_eq!(state.sector_index, idx);
            assert_eq!(state.sector.code, *expected_code);

            state.phase = GamePhase::Playing;
            for brick in &mut state.bricks {
                if brick.is_destructible() {
                    brick.hp = 0;
                }
            }
            state.update(FIXED_TIMESTEP_DT, &InputState::default());
            assert_eq!(state.phase, GamePhase::SectorClear);
            assert_eq!(state.sectors_cleared, (idx + 1) as u32);
            let transition = state.sector_clear.as_ref().unwrap();
            assert_eq!(transition.wrapped_campaign_cycle(), idx == 3);

            state.update(
                FIXED_TIMESTEP_DT,
                &InputState {
                    launch_or_fire: true,
                    ..InputState::default()
                },
            );
            assert_eq!(state.phase, GamePhase::Serving);
        }

        // After clearing all 4 sectors, catalog wraps back to SECTOR 03-B on campaign cycle 2.
        assert_eq!(state.sector_index, 0);
        assert_eq!(state.sector.code, "SECTOR 03-B");
        assert_eq!(state.campaign_cycle, 2);
        assert_eq!(state.sectors_cleared, 4);
        assert_eq!(state.sector_progress().destroyed, 0);

        // Non-looping mode at the final sector stays cleanly in SectorClear with no next sector.
        state.progression = SectorProgressionConfig {
            auto_advance_delay: Some(0.5),
            loop_catalog: false,
        };
        assert!(state.load_sector(3));
        state.phase = GamePhase::Playing;
        for brick in &mut state.bricks {
            if brick.is_destructible() {
                brick.hp = 0;
            }
        }
        state.update(FIXED_TIMESTEP_DT, &InputState::default());
        assert_eq!(state.phase, GamePhase::SectorClear);
        let final_transition: &SectorClearTransition = state.sector_clear.as_ref().unwrap();
        assert!(!final_transition.has_next_sector());
        assert_eq!(final_transition.next_display_header(), None);
        assert_eq!(final_transition.remaining_auto_advance_seconds(), None);

        // Neither timer nor confirm input panics or leaves SectorClear when no next sector exists.
        state.update(2.0, &InputState::default());
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                launch_or_fire: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::SectorClear);
        assert_eq!(state.sector_index, 3);
    }

    #[test]
    fn brick_point_values_and_hit_outcomes_score_all_archetypes_accurately() {
        assert_eq!(brick_hit_base_points(BrickKind::Terracotta, true), 100);
        assert_eq!(brick_hit_base_points(BrickKind::Terracotta, false), 0);
        assert_eq!(brick_hit_base_points(BrickKind::ReinforcedStone, false), 25);
        assert_eq!(brick_hit_base_points(BrickKind::ReinforcedStone, true), 200);
        assert_eq!(brick_hit_base_points(BrickKind::RivetedMetal, false), 50);
        assert_eq!(brick_hit_base_points(BrickKind::RivetedMetal, true), 500);
        assert_eq!(brick_hit_base_points(BrickKind::SteelGrate, false), 0);
        assert_eq!(brick_hit_base_points(BrickKind::SteelGrate, true), 0);

        // Verify Brick::hit() outcomes feed cleanly into ScoreState::record_brick_outcome.
        let mut score = ScoreState::new();
        let mut stone = Brick::new(BrickKind::ReinforcedStone, Rect::new(0.0, 0.0, 64.0, 24.0));
        let chip = score.record_brick_outcome(stone.kind, stone.hit());
        assert_eq!(chip.base_points, 25);
        assert_eq!(chip.multiplier, 1);
        assert_eq!(chip.awarded_points, 25);
        assert_eq!(score.bricks_destroyed, 0);

        let broken = score.record_brick_outcome(stone.kind, stone.hit());
        assert_eq!(broken.base_points, 200);
        assert_eq!(broken.multiplier, 2);
        assert_eq!(broken.awarded_points, 400);
        assert_eq!(score.score, 425);
        assert_eq!(score.bricks_destroyed, 1);

        // Deflected indestructible brick and Ignored already-broken brick yield 0 and preserve combo.
        let mut grate = Brick::new(BrickKind::SteelGrate, Rect::new(64.0, 0.0, 64.0, 24.0));
        let deflected = score.record_brick_outcome(grate.kind, grate.hit());
        assert_eq!(deflected.awarded_points, 0);
        assert_eq!(score.combo_multiplier, 2);

        let ignored = score.record_brick_outcome(stone.kind, stone.hit());
        assert_eq!(ignored.awarded_points, 0);
        assert_eq!(score.combo_multiplier, 2);
        assert_eq!(score.score, 425);
    }

    #[test]
    fn combo_multiplier_scales_on_consecutive_hits_caps_and_resets_cleanly() {
        let mut score = ScoreState::with_high_score(1_000);
        assert!(!score.is_combo_active());
        assert!(!score.has_unsaved_high_score());

        // Consecutive destructible hits climb x1 -> x2 -> x3 -> x4 -> x5 -> x6 -> ... -> x10 (capped).
        let expected_multipliers = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 10, 10];
        let mut running_total = 0u32;
        for (idx, &expected_mult) in expected_multipliers.iter().enumerate() {
            let award = score.record_brick_hit(BrickKind::Terracotta, true);
            assert_eq!(award.consecutive_hits, (idx + 1) as u32);
            assert_eq!(award.multiplier, expected_mult);
            assert_eq!(award.awarded_points, 100 * expected_mult);
            running_total += award.awarded_points;
            assert_eq!(score.score, running_total);
            assert_eq!(score.combo_multiplier, expected_mult);
        }
        assert!(score.is_combo_active());
        assert_eq!(score.max_combo_reached, DEFAULT_MAX_COMBO_MULTIPLIER);
        assert_eq!(score.high_score, running_total);
        assert!(score.has_unsaved_high_score());

        // Indestructible deflection preserves combo by default.
        let deflect = score.record_brick_hit(BrickKind::SteelGrate, false);
        assert_eq!(deflect.awarded_points, 0);
        assert_eq!(score.combo_multiplier, DEFAULT_MAX_COMBO_MULTIPLIER);

        // Paddle hit resets combo back to x1 while preserving score and high score.
        score.on_paddle_hit();
        assert_eq!(score.combo_multiplier, 1);
        assert_eq!(score.consecutive_hits, 0);
        assert!(!score.is_combo_active());
        assert_eq!(score.score, running_total);

        // Next brick hit starts fresh at x1, followed by x2, then ball loss resets combo.
        let metal_chip = score.record_brick_hit(BrickKind::RivetedMetal, false);
        assert_eq!(metal_chip.multiplier, 1);
        assert_eq!(metal_chip.awarded_points, 50);
        let metal_break = score.record_brick_hit(BrickKind::RivetedMetal, true);
        assert_eq!(metal_break.multiplier, 2);
        assert_eq!(metal_break.awarded_points, 1_000);
        score.on_ball_lost();
        assert_eq!(score.combo_multiplier, 1);
        assert_eq!(score.consecutive_hits, 0);

        // Bonus points support both unscaled and combo-scaled awards without overflow.
        let _ = score.record_brick_hit(BrickKind::Terracotta, true); // x1
        let _ = score.record_brick_hit(BrickKind::Terracotta, true); // x2
        let bonus = score.award_bonus_points(250, true);
        assert_eq!(bonus.multiplier, 2);
        assert_eq!(bonus.awarded_points, 500);

        let best_before_reset = score.high_score;
        score.reset_for_new_run();
        assert_eq!(score.score, 0);
        assert_eq!(score.combo_multiplier, 1);
        assert_eq!(score.consecutive_hits, 0);
        assert_eq!(score.bricks_destroyed, 0);
        assert_eq!(score.high_score, best_before_reset);

        // Custom ScoringConfig: 2 hits per step, max x4, preserve on paddle, reset on indestructible.
        let custom_cfg = ScoringConfig {
            max_combo_multiplier: 4,
            hits_per_combo_step: 2,
            reset_combo_on_paddle_hit: false,
            reset_combo_on_indestructible_hit: true,
        };
        assert_eq!(custom_cfg.multiplier_for_streak(0), 1);
        assert_eq!(custom_cfg.multiplier_for_streak(1), 1);
        assert_eq!(custom_cfg.multiplier_for_streak(2), 1);
        assert_eq!(custom_cfg.multiplier_for_streak(3), 2);
        assert_eq!(custom_cfg.multiplier_for_streak(5), 3);
        assert_eq!(custom_cfg.multiplier_for_streak(7), 4);
        assert_eq!(custom_cfg.multiplier_for_streak(20), 4);

        let mut custom_score = ScoreState::with_config(custom_cfg, 0);
        for _ in 0..3 {
            custom_score.record_brick_hit(BrickKind::Terracotta, true);
        }
        assert_eq!(custom_score.combo_multiplier, 2);
        custom_score.on_paddle_hit();
        assert_eq!(custom_score.combo_multiplier, 2);
        custom_score.record_brick_hit(BrickKind::SteelGrate, false);
        assert_eq!(custom_score.combo_multiplier, 1);

        // Score HUD formatting matches Screenshot.jpeg comma-grouped 6-digit style.
        assert_eq!(format_score(0), "000,000");
        assert_eq!(format_score(42_850), "042,850");
        assert_eq!(format_score(150_000), "150,000");
        assert_eq!(format_score(1_234_567), "1,234,567");
    }

    #[test]
    fn high_score_path_resolution_matches_linux_macos_and_windows_conventions() {
        // Linux: absolute XDG_DATA_HOME takes priority.
        let linux_xdg = resolve_high_score_path_for(DesktopPlatform::Linux, |k| match k {
            "XDG_DATA_HOME" => Some(OsString::from("/custom/xdg")),
            "HOME" => Some(OsString::from("/home/pilot")),
            _ => None,
        });
        assert_eq!(
            linux_xdg,
            Some(PathBuf::from("/custom/xdg/brickwall-game").join(HIGH_SCORE_FILENAME))
        );

        // Linux: relative XDG_DATA_HOME is ignored per XDG spec, falling back to $HOME/.local/share.
        let linux_home = resolve_high_score_path_for(DesktopPlatform::Linux, |k| match k {
            "XDG_DATA_HOME" => Some(OsString::from("relative/path")),
            "HOME" => Some(OsString::from("/home/pilot")),
            _ => None,
        });
        assert_eq!(
            linux_home,
            Some(PathBuf::from("/home/pilot/.local/share/brickwall-game").join(HIGH_SCORE_FILENAME))
        );

        // macOS: $HOME/Library/Application Support/BrickwallGame/high_score.dat.
        let macos = resolve_high_score_path_for(DesktopPlatform::MacOs, |k| match k {
            "HOME" => Some(OsString::from("/Users/pilot")),
            _ => None,
        });
        assert_eq!(
            macos,
            Some(
                PathBuf::from("/Users/pilot/Library/Application Support/BrickwallGame")
                    .join(HIGH_SCORE_FILENAME)
            )
        );

        // Windows: LOCALAPPDATA -> APPDATA -> USERPROFILE/AppData/Local fallback chain.
        let win_local = resolve_high_score_path_for(DesktopPlatform::Windows, |k| match k {
            "LOCALAPPDATA" => Some(OsString::from("C:/Users/Pilot/AppData/Local")),
            "APPDATA" => Some(OsString::from("C:/Users/Pilot/AppData/Roaming")),
            _ => None,
        });
        assert_eq!(
            win_local,
            Some(
                PathBuf::from("C:/Users/Pilot/AppData/Local")
                    .join("BrickwallGame")
                    .join(HIGH_SCORE_FILENAME)
            )
        );

        let win_roaming = resolve_high_score_path_for(DesktopPlatform::Windows, |k| match k {
            "LOCALAPPDATA" => Some(OsString::from("")),
            "APPDATA" => Some(OsString::from("C:/Users/Pilot/AppData/Roaming")),
            _ => None,
        });
        assert_eq!(
            win_roaming,
            Some(
                PathBuf::from("C:/Users/Pilot/AppData/Roaming")
                    .join("BrickwallGame")
                    .join(HIGH_SCORE_FILENAME)
            )
        );

        let win_profile = resolve_high_score_path_for(DesktopPlatform::Windows, |k| match k {
            "USERPROFILE" => Some(OsString::from("C:/Users/Pilot")),
            _ => None,
        });
        assert_eq!(
            win_profile,
            Some(
                PathBuf::from("C:/Users/Pilot")
                    .join("AppData")
                    .join("Local")
                    .join("BrickwallGame")
                    .join(HIGH_SCORE_FILENAME)
            )
        );

        // Missing env vars return None cleanly on all platforms.
        for os in [
            DesktopPlatform::Linux,
            DesktopPlatform::MacOs,
            DesktopPlatform::Windows,
        ] {
            assert_eq!(resolve_high_score_path_for(os, |_| None), None);
        }
    }

    #[test]
    fn high_score_store_persists_atomically_parses_resiliently_and_preserves_best() {
        // Serialization & parsing round-trip, CRLF, BOM, comments, unknown keys, bare integer.
        let serialized = serialize_high_score(150_000);
        assert_eq!(parse_high_score(&serialized).unwrap(), 150_000);
        assert_eq!(
            parse_high_score("\u{feff}# Brickwall record\r\nversion = 1\r\nfuture_key = foo\r\nhigh_score = 42850\r\n").unwrap(),
            42_850
        );
        assert_eq!(parse_high_score("  99500 \n").unwrap(), 99_500);
        assert!(matches!(
            parse_high_score("version=99\nhigh_score=100\n"),
            Err(HighScoreError::Parse(_))
        ));
        assert!(matches!(
            parse_high_score("high_score=not_a_number\n"),
            Err(HighScoreError::Parse(_))
        ));

        // Real filesystem round-trip in an isolated unique temporary directory.
        let unique_dir = std::env::temp_dir().join(format!(
            "brickwall_game_highscore_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let save_path = unique_dir.join("nested").join(HIGH_SCORE_FILENAME);
        let store = HighScoreStore::at_path(&save_path);

        // Missing file loads cleanly as 0 without creating directories.
        assert_eq!(store.load().unwrap(), 0);
        assert!(!unique_dir.exists());

        // Saving creates nested directories and persists value cleanly with no leftover temp files.
        store.save(12_400).unwrap();
        assert_eq!(store.load().unwrap(), 12_400);
        let dir_entries: Vec<_> = std::fs::read_dir(save_path.parent().unwrap())
            .unwrap()
            .filter_map(Result::ok)
            .collect();
        assert_eq!(
            dir_entries.len(),
            1,
            "atomic write must leave no temporary sibling files behind"
        );

        // save_if_higher never downgrades an existing higher record.
        assert_eq!(store.save_if_higher(5_000).unwrap(), 12_400);
        assert_eq!(store.load().unwrap(), 12_400);
        assert_eq!(store.save_if_higher(28_900).unwrap(), 28_900);
        assert_eq!(store.load().unwrap(), 28_900);

        // sync_score persists dirty records and adopts higher on-disk values.
        let mut score_state = ScoreState::with_high_score(store.load_or_default());
        assert!(!store.sync_score(&mut score_state).unwrap());
        score_state.award_bonus_points(35_000, false);
        assert!(score_state.has_unsaved_high_score());
        assert!(store.sync_score(&mut score_state).unwrap());
        assert!(!score_state.has_unsaved_high_score());
        assert_eq!(store.load().unwrap(), 35_000);

        // Corrupted file fails load() explicitly and falls back safely to 0 on load_or_default().
        std::fs::write(&save_path, "corrupted_payload").unwrap();
        assert!(store.load().is_err());
        assert_eq!(store.load_or_default(), 0);

        // Disabled store no-ops safely.
        let disabled = HighScoreStore::disabled();
        assert_eq!(disabled.path(), None);
        assert_eq!(disabled.load().unwrap(), 0);
        assert!(disabled.save(999).is_ok());

        let _ = std::fs::remove_dir_all(&unique_dir);
    }

    #[test]
    fn game_state_scores_consecutive_brick_hits_resets_combo_on_paddle_and_miss_and_persists_high_score()
    {
        let mut state = GameState::with_high_score(200);
        state.phase = GamePhase::Playing;

        // Place two bricks vertically in a narrow vertical channel so a single volley hits
        // Brick 0 (Terracotta, 100 pts @ x1), rebounds down into Brick 1 (ReinforcedStone,
        // 25 chip pts @ x2), and then bounces off the paddle (resetting combo to x1).
        let cx = state.playfield.area.center().x;
        state.paddle.set_center_x_clamped(cx, &state.playfield);
        state.bricks = vec![
            Brick::new(BrickKind::Terracotta, Rect::new(cx - 50.0, 260.0, 100.0, 24.0)),
            Brick::new(
                BrickKind::ReinforcedStone,
                Rect::new(cx - 50.0, 340.0, 100.0, 24.0),
            ),
            // Keep an extra destructible brick far away so the sector does not clear early.
            Brick::new(
                BrickKind::RivetedMetal,
                Rect::new(state.playfield.left() + 10.0, 120.0, 60.0, 24.0),
            ),
        ];

        // Launch ball straight upward between the two bricks to hit Brick 0 first, bounce down into Brick 1.
        state.balls = vec![Ball::free(
            Vec2::new(cx, 310.0),
            Vec2::new(0.0, -DEFAULT_BALL_SPEED),
        )];

        // Step until both bricks have been hit (without touching the paddle yet).
        for _ in 0..30 {
            state.update(FIXED_TIMESTEP_DT, &InputState::default());
            if state.score.consecutive_hits >= 2 {
                break;
            }
        }

        // Hit 1: Terracotta destroyed -> 100 * x1 = 100.
        // Hit 2: ReinforcedStone chipped -> 25 * x2 = 50 -> total 150, COMBO x2.
        assert!(!state.bricks[0].is_alive());
        assert_eq!(state.bricks[1].hp, 1);
        assert_eq!(state.score.consecutive_hits, 2);
        assert_eq!(state.score.combo_multiplier, 2);
        assert_eq!(state.score.score, 150);
        // Still below seeded high score of 200.
        assert_eq!(state.score.high_score, 200);
        assert!(!state.score.has_unsaved_high_score());

        // Now shoot the ball back down onto ReinforcedStone to break it at COMBO x3!
        // Hit 3: ReinforcedStone destroyed -> 200 * x3 = 600 -> total 750 (> 200 high score!).
        state.balls = vec![Ball::free(
            Vec2::new(cx, 320.0),
            Vec2::new(0.0, DEFAULT_BALL_SPEED),
        )];
        for _ in 0..20 {
            state.update(FIXED_TIMESTEP_DT, &InputState::default());
            if !state.bricks[1].is_alive() {
                break;
            }
        }
        assert!(!state.bricks[1].is_alive());
        assert_eq!(state.score.consecutive_hits, 3);
        assert_eq!(state.score.combo_multiplier, 3);
        assert_eq!(state.score.score, 750);
        assert_eq!(state.score.high_score, 750);
        assert!(state.score.has_unsaved_high_score());

        // Persist the new high score and verify reload in a brand-new GameState session.
        let unique_path = std::env::temp_dir().join(format!(
            "brickwall_game_session_hs_{}_{}.dat",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let store = HighScoreStore::at_path(&unique_path);
        assert!(store.sync_score(&mut state.score).unwrap());
        assert!(!state.score.has_unsaved_high_score());

        let reloaded = GameState::with_high_score(store.load_or_default());
        assert_eq!(reloaded.score.high_score, 750);
        assert_eq!(reloaded.score.score, 0);
        assert_eq!(reloaded.score.combo_multiplier, 1);

        // Verify paddle bounce resets active combo back to x1.
        state.balls = vec![Ball::free(
            Vec2::new(cx, state.paddle.bounds.top() - 20.0),
            Vec2::new(0.0, DEFAULT_BALL_SPEED),
        )];
        for _ in 0..10 {
            state.update(FIXED_TIMESTEP_DT, &InputState::default());
            if state.score.combo_multiplier == 1 {
                break;
            }
        }
        assert_eq!(state.score.combo_multiplier, 1);
        assert_eq!(state.score.consecutive_hits, 0);

        // Rebuild a combo streak and verify losing the ball in the miss zone resets it too.
        state.score.record_brick_hit(BrickKind::Terracotta, true);
        state.score.record_brick_hit(BrickKind::Terracotta, true);
        assert_eq!(state.score.combo_multiplier, 2);
        state.balls = vec![Ball::free(
            Vec2::new(state.playfield.right() - 20.0, state.playfield.miss_line_y() + 5.0),
            Vec2::new(0.0, DEFAULT_BALL_SPEED),
        )];
        for _ in 0..10 {
            state.update(FIXED_TIMESTEP_DT, &InputState::default());
            if state.phase == GamePhase::Serving {
                break;
            }
        }
        assert_eq!(state.phase, GamePhase::Serving);
        assert_eq!(state.score.combo_multiplier, 1);
        assert_eq!(state.score.consecutive_hits, 0);

        let _ = std::fs::remove_file(&unique_path);
    }

    #[test]
    fn system_integrity_counter_tracks_three_lives_status_repairs_and_depletion() {
        let mut integrity = SystemIntegrity::new();
        assert_eq!(integrity.current, INITIAL_INTEGRITY);
        assert_eq!(integrity.max, DEFAULT_MAX_INTEGRITY);
        assert_eq!(integrity.current, 3);
        assert_eq!(integrity.status(), IntegrityStatus::Nominal);
        assert!(integrity.is_full());
        assert!(!integrity.is_critical());
        assert!(!integrity.is_depleted());
        assert!((integrity.ratio() - 1.0).abs() < 1e-5);

        // Life 1 lost: 3 -> 2 (Degraded, re-serve).
        let loss1 = integrity.lose_life();
        assert_eq!(
            loss1,
            BallLossOutcome::ResetForServe {
                remaining_integrity: 2
            }
        );
        assert!(!loss1.is_game_over());
        assert_eq!(loss1.remaining_integrity(), 2);
        assert_eq!(integrity.status(), IntegrityStatus::Degraded);
        assert!(!integrity.is_full());
        assert!((integrity.ratio() - (2.0 / 3.0)).abs() < 1e-5);

        // Life 2 lost: 2 -> 1 (Critical, re-serve).
        let loss2 = integrity.lose_life();
        assert_eq!(
            loss2,
            BallLossOutcome::ResetForServe {
                remaining_integrity: 1
            }
        );
        assert!(integrity.is_critical());
        assert_eq!(integrity.status(), IntegrityStatus::Critical);

        // Life 3 lost: 1 -> 0 (Depleted, Game Over).
        let loss3 = integrity.lose_life();
        assert_eq!(loss3, BallLossOutcome::GameOver);
        assert!(loss3.is_game_over());
        assert_eq!(loss3.remaining_integrity(), 0);
        assert!(integrity.is_depleted());
        assert_eq!(integrity.status(), IntegrityStatus::Depleted);
        assert!((integrity.ratio() - 0.0).abs() < 1e-5);

        // Additional loss at 0 stays saturated at 0 and still reports GameOver.
        assert_eq!(integrity.lose_life(), BallLossOutcome::GameOver);
        assert_eq!(integrity.current, 0);

        // Repair restores up to max cap without exceeding it.
        assert_eq!(integrity.repair(0), 0);
        assert_eq!(integrity.repair(1), 1);
        assert_eq!(integrity.current, 1);
        assert_eq!(integrity.repair(10), 2);
        assert_eq!(integrity.current, 3);
        assert_eq!(integrity.repair(1), 0);

        // Reset restores full max capacity.
        integrity.lose_life();
        integrity.lose_life();
        integrity.reset();
        assert_eq!(integrity.current, 3);
        assert_eq!(integrity.status(), IntegrityStatus::Nominal);

        // Edge cases: zero max capacity and over-cap snapshots never panic or shrink on repair.
        let zero_max = SystemIntegrity::with_max(0);
        assert!(zero_max.is_depleted());
        assert_eq!(zero_max.status(), IntegrityStatus::Depleted);
        assert!((zero_max.ratio() - 0.0).abs() < 1e-5);

        let mut over_cap = SystemIntegrity::from_counts(5, 3);
        assert!(over_cap.is_full());
        assert_eq!(over_cap.repair(2), 0);
        assert_eq!(over_cap.current, 5);
        assert!((over_cap.ratio() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn ball_loss_resets_round_entities_preserves_brick_progress_and_triggers_game_over_at_zero() {
        let mut state = GameState::with_high_score(500);
        assert_eq!(state.integrity, 3);
        assert_eq!(state.max_integrity, 3);
        assert_eq!(state.integrity_status(), IntegrityStatus::Nominal);
        assert!(!state.is_integrity_depleted());

        // Set up an active Playing state with partial brick progress, combo, score, and transient entities.
        state.phase = GamePhase::Playing;
        let cx = state.playfield.area.center().x;
        let mut damaged_stone = Brick::new(
            BrickKind::ReinforcedStone,
            Rect::new(cx - 40.0, 200.0, 80.0, 24.0),
        );
        damaged_stone.hit(); // HP 2 -> 1 (cracked)
        let mut broken_terracotta = Brick::new(
            BrickKind::Terracotta,
            Rect::new(cx + 60.0, 200.0, 80.0, 24.0),
        );
        broken_terracotta.hit(); // HP 1 -> 0 (destroyed)
        state.bricks = vec![damaged_stone, broken_terracotta];
        state.score.record_brick_hit(BrickKind::Terracotta, true);
        state.score.record_brick_hit(BrickKind::ReinforcedStone, false);
        let score_before_miss = state.score.score;
        assert_eq!(state.score.combo_multiplier, 2);

        state
            .active_modules
            .activate_or_refresh(PowerUpKind::OversizedBeam, 10.0);
        state
            .active_modules
            .activate_or_refresh(PowerUpKind::LaserExt, 10.0);
        state.paddle.set_width_clamped(240.0, &state.playfield);
        state
            .paddle
            .set_center_x_clamped(state.playfield.left() + 140.0, &state.playfield);
        state.lasers.push(LaserBolt {
            bounds: Rect::new(cx, 350.0, 4.0, 14.0),
            velocity_y: -600.0,
        });
        state.falling_powerups.push(FallingPowerUp {
            kind: PowerUpKind::BonusScore,
            position: Vec2::new(cx, 360.0),
            velocity: Vec2::new(0.0, 140.0),
            size: Vec2::new(24.0, 24.0),
        });

        // Helper to drop a single ball past the bottom miss zone.
        let drop_ball_into_miss_zone = |gs: &mut GameState| {
            gs.balls = vec![Ball::free(
                Vec2::new(
                    gs.playfield.right() - 24.0,
                    gs.playfield.miss_line_y() + 4.0,
                ),
                Vec2::new(0.0, DEFAULT_BALL_SPEED),
            )];
            for _ in 0..10 {
                gs.update(FIXED_TIMESTEP_DT, &InputState::default());
                if gs.phase != GamePhase::Playing {
                    break;
                }
            }
        };

        // Miss #1: 3 -> 2 lives, resets transient entities and re-serves while preserving bricks & score.
        drop_ball_into_miss_zone(&mut state);
        assert_eq!(state.integrity, 2);
        assert_eq!(state.integrity_status(), IntegrityStatus::Degraded);
        assert_eq!(state.phase, GamePhase::Serving);
        assert_eq!(state.balls.len(), 1);
        assert!(state.balls[0].attached_to_paddle);
        assert!((state.paddle.bounds.width - state.paddle.base_width).abs() < 1e-5);
        assert!((state.paddle.center_x() - state.playfield.area.center().x).abs() < 1e-4);
        assert_eq!(state.paddle.velocity_x, 0.0);
        assert!((state.balls[0].position.x - state.paddle.center_x()).abs() < 1e-4);
        assert!(state.lasers.is_empty());
        assert!(state.falling_powerups.is_empty());
        assert!(state.active_modules.modules.is_empty());
        assert_eq!(state.score.combo_multiplier, 1);
        assert_eq!(state.score.score, score_before_miss);
        assert_eq!(state.score.high_score, 500);
        assert_eq!(state.bricks[0].hp, 1, "damaged brick progress must persist");
        assert!(!state.bricks[1].is_alive(), "broken brick must stay broken");

        // Launch again and miss #2: 2 -> 1 life (Critical).
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                launch_or_fire: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Playing);
        drop_ball_into_miss_zone(&mut state);
        assert_eq!(state.integrity, 1);
        assert_eq!(state.integrity_status(), IntegrityStatus::Critical);
        assert_eq!(state.phase, GamePhase::Serving);

        // Verify repair_integrity caps at max_integrity and reset_integrity restores max.
        assert_eq!(state.repair_integrity(1), 1);
        assert_eq!(state.integrity, 2);
        assert_eq!(state.repair_integrity(5), 1);
        assert_eq!(state.integrity, 3);
        assert_eq!(state.repair_integrity(1), 0);

        // Drop down to final life, add active hazards, and miss the final ball -> Game Over!
        state.integrity = 1;
        state.phase = GamePhase::Playing;
        state
            .active_modules
            .activate_or_refresh(PowerUpKind::OversizedBeam, 6.0);
        state.paddle.set_width_clamped(220.0, &state.playfield);
        state.lasers.push(LaserBolt {
            bounds: Rect::new(cx, 300.0, 4.0, 14.0),
            velocity_y: -600.0,
        });
        state.falling_powerups.push(FallingPowerUp {
            kind: PowerUpKind::IntegrityRepair,
            position: Vec2::new(cx, 310.0),
            velocity: Vec2::new(0.0, 120.0),
            size: Vec2::new(24.0, 24.0),
        });
        state.score.record_brick_hit(BrickKind::RivetedMetal, true);
        let final_score = state.score.score;
        let final_high_score = state.score.high_score;

        drop_ball_into_miss_zone(&mut state);
        assert_eq!(state.integrity, 0);
        assert!(state.is_integrity_depleted());
        assert_eq!(state.integrity_status(), IntegrityStatus::Depleted);
        assert_eq!(state.phase, GamePhase::GameOver);
        assert!(state.balls.is_empty(), "GameOver must leave no active balls");
        assert!(state.lasers.is_empty());
        assert!(state.falling_powerups.is_empty());
        assert!(state.active_modules.modules.is_empty());
        assert!((state.paddle.bounds.width - state.paddle.base_width).abs() < 1e-5);
        assert_eq!(state.paddle.velocity_x, 0.0);
        assert_eq!(state.score.combo_multiplier, 1);
        assert_eq!(state.score.score, final_score);
        assert_eq!(state.score.high_score, final_high_score);

        // Simulation stays cleanly frozen in GameOver.
        for _ in 0..5 {
            state.update(
                FIXED_TIMESTEP_DT,
                &InputState {
                    move_right: true,
                    launch_or_fire: true,
                    ..InputState::default()
                },
            );
        }
        assert_eq!(state.phase, GamePhase::GameOver);
        assert_eq!(state.integrity, 0);
        assert!(state.balls.is_empty());

        // reset_integrity restores max capacity cleanly.
        state.reset_integrity();
        assert_eq!(state.integrity, state.max_integrity);
    }

    #[test]
    fn multiball_single_miss_preserves_integrity_and_simultaneous_all_miss_costs_one_life() {
        let mut state = GameState::new();
        state.phase = GamePhase::Playing;
        state.score.record_brick_hit(BrickKind::Terracotta, true);
        state.score.record_brick_hit(BrickKind::Terracotta, true);
        state.score.record_brick_hit(BrickKind::Terracotta, true);
        assert_eq!(state.score.combo_multiplier, 3);
        state
            .active_modules
            .activate_or_refresh(PowerUpKind::LaserExt, 12.0);
        state.falling_powerups.push(FallingPowerUp {
            kind: PowerUpKind::MultiBall,
            position: Vec2::new(state.playfield.area.center().x, 300.0),
            velocity: Vec2::new(0.0, 120.0),
            size: Vec2::new(24.0, 24.0),
        });

        // Two free balls: ball 0 exits the bottom miss zone while ball 1 stays safely in play.
        state.balls = vec![
            Ball::free(
                Vec2::new(
                    state.playfield.right() - 24.0,
                    state.playfield.miss_line_y() + 8.0,
                ),
                Vec2::new(0.0, DEFAULT_BALL_SPEED),
            ),
            Ball::free(
                Vec2::new(state.playfield.area.center().x, 420.0),
                Vec2::new(120.0, -300.0),
            ),
        ];

        for _ in 0..5 {
            state.update(FIXED_TIMESTEP_DT, &InputState::default());
            if state.balls.len() == 1 {
                break;
            }
        }
        assert_eq!(state.balls.len(), 1);
        assert_eq!(state.integrity, 3, "losing 1 of 2 balls must not cost integrity");
        assert_eq!(state.phase, GamePhase::Playing);
        assert_eq!(state.score.combo_multiplier, 3);
        assert!(state.active_modules.is_active(PowerUpKind::LaserExt));
        assert_eq!(state.falling_powerups.len(), 1);

        // Two balls entering the miss zone simultaneously on the same tick cost only ONE life.
        state.balls = vec![
            Ball::free(
                Vec2::new(
                    state.playfield.left() + 30.0,
                    state.playfield.miss_line_y() + DEFAULT_BALL_RADIUS + 4.0,
                ),
                Vec2::new(0.0, DEFAULT_BALL_SPEED),
            ),
            Ball::free(
                Vec2::new(
                    state.playfield.right() - 30.0,
                    state.playfield.miss_line_y() + DEFAULT_BALL_RADIUS + 4.0,
                ),
                Vec2::new(0.0, DEFAULT_BALL_SPEED),
            ),
        ];
        state.update(FIXED_TIMESTEP_DT, &InputState::default());
        assert_eq!(
            state.integrity, 2,
            "losing all balls on the same tick must deduct exactly 1 integrity"
        );
        assert_eq!(state.phase, GamePhase::Serving);
        assert_eq!(state.balls.len(), 1);
        assert!(state.balls[0].attached_to_paddle);
        assert_eq!(state.score.combo_multiplier, 1);
        assert!(state.active_modules.modules.is_empty());
        assert!(state.falling_powerups.is_empty());
    }

    #[test]
    fn state_machine_phase_metadata_and_config_sanitization_work() {
        let cases = [
            (GamePhase::Title, "TITLE", false, false, true, false),
            (GamePhase::Serving, "SERVING", true, true, false, true),
            (GamePhase::Playing, "PLAYING", true, true, false, true),
            (GamePhase::Paused, "PAUSED", false, false, true, false),
            (GamePhase::SectorClear, "SECTOR CLEAR", false, false, true, false),
            (GamePhase::GameOver, "GAME OVER", false, false, true, false),
        ];

        for (phase, label, active, pausable, frozen, paddle_ctrl) in cases {
            assert_eq!(phase.label(), label);
            assert_eq!(phase.is_active_play(), active);
            assert_eq!(phase.is_pausable(), pausable);
            assert_eq!(phase.is_simulation_frozen(), frozen);
            assert_eq!(phase.allows_paddle_control(), paddle_ctrl);
        }

        assert_eq!(ResumePhase::from_phase(GamePhase::Serving), Some(ResumePhase::Serving));
        assert_eq!(ResumePhase::from_phase(GamePhase::Playing), Some(ResumePhase::Playing));
        assert_eq!(ResumePhase::from_phase(GamePhase::Title), None);
        assert_eq!(ResumePhase::from_phase(GamePhase::Paused), None);
        assert_eq!(ResumePhase::from_phase(GamePhase::SectorClear), None);
        assert_eq!(ResumePhase::from_phase(GamePhase::GameOver), None);
        assert_eq!(ResumePhase::Serving.into_phase(), GamePhase::Serving);
        assert_eq!(ResumePhase::Playing.into_phase(), GamePhase::Playing);

        let default_cfg = StateMachineConfig::default();
        assert!(
            (default_cfg.sanitized_game_over_lockout() - DEFAULT_GAME_OVER_RESTART_LOCKOUT_SECONDS)
                .abs()
                < 1e-6
        );
        assert_eq!(
            StateMachineConfig {
                game_over_restart_lockout_seconds: -2.0
            }
            .sanitized_game_over_lockout(),
            0.0
        );
        assert!(
            (StateMachineConfig {
                game_over_restart_lockout_seconds: f32::NAN
            }
            .sanitized_game_over_lockout()
                - DEFAULT_GAME_OVER_RESTART_LOCKOUT_SECONDS)
                .abs()
                < 1e-6
        );
        assert!(
            (StateMachineConfig {
                game_over_restart_lockout_seconds: f32::INFINITY
            }
            .sanitized_game_over_lockout()
                - DEFAULT_GAME_OVER_RESTART_LOCKOUT_SECONDS)
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn pause_and_resume_preserve_serving_and_playing_state_and_freeze_simulation() {
        let mut state = GameState::new();

        // Title is not pausable.
        assert!(!state.pause());
        assert!(!state.resume());
        assert!(!state.toggle_pause());
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                pause_pressed: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Title);

        // Start game: Title -> Serving.
        assert!(state.start_game());
        assert_eq!(state.phase, GamePhase::Serving);
        assert!(!state.start_game(), "start_game only transitions from Title");

        // Move paddle slightly in Serving, then press pause AND launch on the same tick:
        // Pause takes priority so the ball is NOT launched.
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                pointer_x: Some(740.0),
                ..InputState::default()
            },
        );
        let serving_paddle_x = state.paddle.bounds.x;
        let serving_ball_pos = state.balls[0].position;

        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                pause_pressed: true,
                launch_or_fire: true,
                move_left: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Paused);
        assert_eq!(state.paused_from(), Some(ResumePhase::Serving));
        assert_eq!(state.paddle.velocity_x, 0.0);
        assert!((state.paddle.bounds.x - serving_paddle_x).abs() < 1e-5);
        assert!(state.balls[0].attached_to_paddle);
        assert_eq!(state.balls[0].position, serving_ball_pos);
        assert_eq!(
            state.last_transition(),
            Some(PhaseTransition {
                from: GamePhase::Serving,
                to: GamePhase::Paused,
                reason: TransitionReason::Pause,
            })
        );

        // While paused from Serving, movement and launch inputs leave everything frozen.
        for _ in 0..10 {
            state.update(
                FIXED_TIMESTEP_DT,
                &InputState {
                    move_right: true,
                    launch_or_fire: true,
                    ..InputState::default()
                },
            );
        }
        assert_eq!(state.phase, GamePhase::Paused);
        assert!((state.paddle.bounds.x - serving_paddle_x).abs() < 1e-5);
        assert!(state.balls[0].attached_to_paddle);

        // Press pause again to resume back to Serving.
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                pause_pressed: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Serving);
        assert_eq!(state.paused_from(), None);
        assert!(state.balls[0].attached_to_paddle);

        // Launch into Playing and set up active module timer + known ball state.
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                launch_or_fire: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Playing);
        state
            .active_modules
            .activate_or_refresh(PowerUpKind::OversizedBeam, 8.0);
        state.balls = vec![Ball::free(
            Vec2::new(state.playfield.area.center().x, 450.0),
            Vec2::new(140.0, -320.0),
        )];
        let playing_ball_pos = state.balls[0].position;
        let playing_ball_vel = state.balls[0].velocity;
        let playing_paddle_x = state.paddle.bounds.x;

        // Pause during Playing via pause_pressed.
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                pause_pressed: true,
                move_left: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Paused);
        assert_eq!(state.paused_from(), Some(ResumePhase::Playing));
        assert_eq!(state.balls[0].position, playing_ball_pos);
        assert_eq!(state.balls[0].velocity, playing_ball_vel);

        // Hold Paused for 2.0 seconds of simulation ticks: ball, paddle, and module timers freeze!
        for _ in 0..120 {
            state.update(
                FIXED_TIMESTEP_DT,
                &InputState {
                    move_left: true,
                    pointer_x: Some(300.0),
                    ..InputState::default()
                },
            );
        }
        assert_eq!(state.phase, GamePhase::Paused);
        assert_eq!(state.balls[0].position, playing_ball_pos);
        assert_eq!(state.balls[0].velocity, playing_ball_vel);
        assert!((state.paddle.bounds.x - playing_paddle_x).abs() < 1e-5);
        assert!(
            (state.active_modules.modules[0].remaining_seconds - 8.0).abs() < 1e-5,
            "active module timers must not decay while paused"
        );

        // Resume back to Playing and verify physics & module timer resume on the following tick.
        assert!(state.toggle_pause());
        assert_eq!(state.phase, GamePhase::Playing);
        assert_eq!(state.paused_from(), None);
        state.update(FIXED_TIMESTEP_DT, &InputState::default());
        assert!(state.balls[0].position.y < playing_ball_pos.y);
        assert!(state.active_modules.modules[0].remaining_seconds < 8.0);

        // External direct phase mutation to Paused still recovers cleanly via ball-state fallback.
        state.phase = GamePhase::Paused;
        assert!(state.resume());
        assert_eq!(state.phase, GamePhase::Playing);

        state.balls = vec![Ball::resting_on(&state.paddle)];
        state.phase = GamePhase::Paused;
        assert!(state.resume());
        assert_eq!(state.phase, GamePhase::Serving);
    }

    #[test]
    fn game_over_restart_and_return_to_title_reset_run_while_preserving_high_score() {
        let mut state = GameState::with_high_score(1_000);
        assert!(state.start_game());
        assert!(state.load_sector(2));
        state.campaign_cycle = 2;
        state.sectors_cleared = 6;
        state.phase = GamePhase::Playing;

        // Score past the initial high score, damage bricks, and add active hazards.
        state.score.record_brick_hit(BrickKind::RivetedMetal, true);
        state.score.record_brick_hit(BrickKind::RivetedMetal, true);
        state.score.record_brick_hit(BrickKind::RivetedMetal, true);
        assert!(state.score.score > 1_000);
        let peak_high_score = state.score.high_score;
        assert!(state.score.has_unsaved_high_score());

        for brick in state.bricks.iter_mut().take(3) {
            brick.hit();
        }
        state
            .active_modules
            .activate_or_refresh(PowerUpKind::LaserExt, 10.0);
        state.integrity = 1;
        assert_eq!(state.handle_ball_loss(), BallLossOutcome::GameOver);
        assert_eq!(state.phase, GamePhase::GameOver);
        assert!(!state.can_restart_from_game_over_with_launch());

        // Brief lockout prevents accidental Space/Click dismissal right after losing the last ball.
        state.update(
            0.2,
            &InputState {
                launch_or_fire: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::GameOver);
        assert!(!state.can_restart_from_game_over_with_launch());

        // Once lockout elapses, Space/Click (`launch_or_fire`) restarts cleanly into Serving.
        state.update(
            DEFAULT_GAME_OVER_RESTART_LOCKOUT_SECONDS,
            &InputState {
                launch_or_fire: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Serving);
        assert_eq!(
            state.last_transition(),
            Some(PhaseTransition {
                from: GamePhase::GameOver,
                to: GamePhase::Serving,
                reason: TransitionReason::RestartGame,
            })
        );
        assert_eq!(state.sector_index, 0);
        assert_eq!(state.sector.code, "SECTOR 03-B");
        assert_eq!(state.campaign_cycle, 1);
        assert_eq!(state.sectors_cleared, 0);
        assert_eq!(state.sector_clear, None);
        assert_eq!(state.sector_progress().destroyed, 0);
        assert_eq!(state.integrity, INITIAL_INTEGRITY);
        assert_eq!(state.score.score, 0);
        assert_eq!(state.score.combo_multiplier, 1);
        assert_eq!(state.score.consecutive_hits, 0);
        assert_eq!(state.score.bricks_destroyed, 0);
        assert_eq!(
            state.score.high_score, peak_high_score,
            "restart must preserve high_score"
        );
        assert!(
            state.score.has_unsaved_high_score(),
            "restart must not drop unsaved high_score dirty flag"
        );
        assert_eq!(state.balls.len(), 1);
        assert!(state.balls[0].attached_to_paddle);
        assert!((state.paddle.center_x() - state.playfield.area.center().x).abs() < 1e-4);
        assert!((state.paddle.bounds.width - state.paddle.base_width).abs() < 1e-5);
        assert!(state.lasers.is_empty());
        assert!(state.falling_powerups.is_empty());
        assert!(state.active_modules.modules.is_empty());

        // Explicit `restart_pressed` (`R`) restarts immediately in GameOver even during lockout.
        state.integrity = 1;
        state.phase = GamePhase::Playing;
        state.handle_ball_loss();
        assert_eq!(state.phase, GamePhase::GameOver);
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                restart_pressed: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Serving);
        assert_eq!(state.integrity, INITIAL_INTEGRITY);

        // Esc (`pause_pressed`) or Backspace (`return_to_title_pressed`) in GameOver returns to Title cleanly.
        state.integrity = 1;
        state.phase = GamePhase::Playing;
        state.score.record_brick_hit(BrickKind::Terracotta, true);
        state.handle_ball_loss();
        assert_eq!(state.phase, GamePhase::GameOver);
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                pause_pressed: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Title);
        assert_eq!(state.integrity, INITIAL_INTEGRITY);
        assert_eq!(state.score.score, 0);
        assert_eq!(state.score.high_score, peak_high_score);
        assert_eq!(state.balls.len(), 1);
        assert!(state.balls[0].attached_to_paddle);

        // Restart and Return-to-Title also work cleanly from Paused and non-looping SectorClear.
        assert!(state.start_game());
        assert!(state.load_sector(1));
        state.score.record_brick_hit(BrickKind::RivetedMetal, true);
        assert!(state.pause());
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                restart_pressed: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Serving);
        assert_eq!(state.sector_index, 0);
        assert_eq!(state.score.score, 0);

        assert!(state.pause());
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                return_to_title_pressed: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Title);

        // Non-looping campaign complete in SectorClear can be restarted with R.
        state.progression = SectorProgressionConfig {
            auto_advance_delay: None,
            loop_catalog: false,
        };
        assert!(state.start_game());
        assert!(state.load_sector(state.sector_count() - 1));
        state.phase = GamePhase::Playing;
        for brick in &mut state.bricks {
            if brick.is_destructible() {
                brick.hp = 0;
            }
        }
        state.update(FIXED_TIMESTEP_DT, &InputState::default());
        assert_eq!(state.phase, GamePhase::SectorClear);
        assert!(!state.sector_clear.as_ref().unwrap().has_next_sector());
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                restart_pressed: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Serving);
        assert_eq!(state.sector_index, 0);
        assert_eq!(state.sectors_cleared, 0);
    }

    #[test]
    fn full_game_state_machine_lifecycle_traverses_all_six_phases() {
        let mut state = GameState::with_high_score(250);
        assert_eq!(state.phase, GamePhase::Title);
        assert_eq!(state.state_machine.transition_count(), 0);

        // 1. Title -> Serving
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                launch_or_fire: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Serving);
        assert_eq!(
            state.last_transition().unwrap().reason,
            TransitionReason::StartGame
        );

        // 2. Serving -> Paused -> Serving
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                pause_pressed: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Paused);
        assert_eq!(state.paused_from(), Some(ResumePhase::Serving));
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                pause_pressed: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Serving);

        // 3. Serving -> Playing
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                launch_or_fire: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Playing);
        assert_eq!(
            state.last_transition().unwrap().reason,
            TransitionReason::LaunchBall
        );

        // 4. Playing -> Paused -> Playing
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                pause_pressed: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Paused);
        assert_eq!(state.paused_from(), Some(ResumePhase::Playing));
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                pause_pressed: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Playing);

        // 5. Playing -> SectorClear -> Serving (Sector 1)
        state.score.record_brick_hit(BrickKind::RivetedMetal, true);
        for brick in &mut state.bricks {
            if brick.is_destructible() {
                brick.hp = 0;
            }
        }
        state.update(FIXED_TIMESTEP_DT, &InputState::default());
        assert_eq!(state.phase, GamePhase::SectorClear);
        assert_eq!(state.sectors_cleared, 1);
        assert_eq!(
            state.last_transition().unwrap().reason,
            TransitionReason::SectorCleared
        );

        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                launch_or_fire: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Serving);
        assert_eq!(state.sector_index, 1);
        assert_eq!(
            state.last_transition().unwrap().reason,
            TransitionReason::AdvanceNextSector
        );

        // 6. Serving -> Playing -> BallLostReset -> Serving -> Playing -> ... -> GameOver
        for expected_remaining in [2u8, 1, 0] {
            state.update(
                FIXED_TIMESTEP_DT,
                &InputState {
                    launch_or_fire: true,
                    ..InputState::default()
                },
            );
            assert_eq!(state.phase, GamePhase::Playing);
            state.balls = vec![Ball::free(
                Vec2::new(
                    state.playfield.right() - 24.0,
                    state.playfield.miss_line_y() + DEFAULT_BALL_RADIUS + 4.0,
                ),
                Vec2::new(0.0, DEFAULT_BALL_SPEED),
            )];
            state.update(FIXED_TIMESTEP_DT, &InputState::default());
            assert_eq!(state.integrity, expected_remaining);
            if expected_remaining > 0 {
                assert_eq!(state.phase, GamePhase::Serving);
                assert_eq!(
                    state.last_transition().unwrap().reason,
                    TransitionReason::BallLostReset
                );
            } else {
                assert_eq!(state.phase, GamePhase::GameOver);
                assert_eq!(
                    state.last_transition().unwrap().reason,
                    TransitionReason::IntegrityDepleted
                );
            }
        }

        // 7. GameOver -> Serving (Restart) -> Paused -> Title
        state.update(
            DEFAULT_GAME_OVER_RESTART_LOCKOUT_SECONDS,
            &InputState {
                launch_or_fire: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Serving);
        assert_eq!(state.sector_index, 0);
        assert_eq!(state.integrity, INITIAL_INTEGRITY);
        assert_eq!(state.score.score, 0);
        assert_eq!(state.score.high_score, 500);

        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                pause_pressed: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Paused);
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                return_to_title_pressed: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Title);
        assert_eq!(
            state.last_transition().unwrap().reason,
            TransitionReason::ReturnToTitle
        );
        assert!(state.state_machine.transition_count() >= 15);
    }

    #[test]
    fn drop_rng_and_weighted_selection_are_deterministic_and_respect_weights() {
        // Identical seeds yield identical streams; seed 0 is safely non-degenerate.
        let mut rng_a = DropRng::new(DEFAULT_DROP_RNG_SEED);
        let mut rng_b = DropRng::new(DEFAULT_DROP_RNG_SEED);
        let mut rng_zero = DropRng::new(0);
        for _ in 0..64 {
            let a = rng_a.next_u64();
            let b = rng_b.next_u64();
            assert_eq!(a, b);
            assert_eq!(a, rng_zero.next_u64());
        }

        let mut rng_bounds = DropRng::new(0x1234_5678_9ABC_DEF0);
        for _ in 0..500 {
            let f = rng_bounds.next_f32();
            assert!((0.0..1.0).contains(&f), "next_f32 must lie in [0.0, 1.0)");
            assert!(rng_bounds.next_u32_below(7) < 7);
        }
        assert_eq!(rng_bounds.next_u32_below(0), 0);
        assert_eq!(rng_bounds.next_u32_below(1), 0);

        // Exact roll boundary mapping on default weights (28 + 24 + 20 + 20 + 8 = 100).
        let weights = PowerUpDropWeights::default();
        assert_eq!(weights.total_weight(), 100);
        assert_eq!(weights.select_with_roll(0), Some(PowerUpKind::OversizedBeam));
        assert_eq!(weights.select_with_roll(27), Some(PowerUpKind::OversizedBeam));
        assert_eq!(weights.select_with_roll(28), Some(PowerUpKind::LaserExt));
        assert_eq!(weights.select_with_roll(51), Some(PowerUpKind::LaserExt));
        assert_eq!(weights.select_with_roll(52), Some(PowerUpKind::MultiBall));
        assert_eq!(weights.select_with_roll(71), Some(PowerUpKind::MultiBall));
        assert_eq!(weights.select_with_roll(72), Some(PowerUpKind::BonusScore));
        assert_eq!(weights.select_with_roll(91), Some(PowerUpKind::BonusScore));
        assert_eq!(weights.select_with_roll(92), Some(PowerUpKind::IntegrityRepair));
        assert_eq!(weights.select_with_roll(99), Some(PowerUpKind::IntegrityRepair));
        assert_eq!(weights.select_with_roll(100), None);

        // Zero weights safely return None.
        let empty = PowerUpDropWeights {
            oversized_beam: 0,
            laser_ext: 0,
            multi_ball: 0,
            bonus_score: 0,
            integrity_repair: 0,
        };
        assert_eq!(empty.select(&mut rng_bounds), None);

        // Empirical distribution hits every standard arcade power-up proportional to weights.
        let mut counts = [0u32; 5];
        let mut sample_rng = DropRng::new(0xCAFE_BABE_1337);
        for _ in 0..5_000 {
            let kind = weights.select(&mut sample_rng).expect("non-empty weights");
            let idx = PowerUpKind::ALL
                .iter()
                .position(|&k| k == kind)
                .expect("standard kind");
            counts[idx] += 1;
        }
        for (idx, &kind) in PowerUpKind::ALL.iter().enumerate() {
            assert!(counts[idx] > 200, "{kind:?} should appear reliably in 5000 draws");
            assert!(!kind.name().is_empty());
            assert!(!kind.short_code().is_empty());
        }
        assert!(
            counts[0] > counts[4],
            "OversizedBeam (28%) should outnumber IntegrityRepair (8%)"
        );
    }

    #[test]
    fn powerup_drop_spawning_respects_brick_drop_rates_caps_and_playfield_clamping() {
        let pf = PlayfieldBounds::default_virtual();
        let center_brick = Rect::new(500.0, 220.0, 72.0, 24.0);

        // Indestructible SteelGrate never spawns drops even with huge drop_chance_scale.
        let forced = PowerUpDropConfig {
            drop_chance_scale: 100.0,
            ..PowerUpDropConfig::default()
        };
        let mut rng = DropRng::new(42);
        assert_eq!(forced.effective_drop_chance(BrickKind::SteelGrate), 0.0);
        for _ in 0..20 {
            assert_eq!(
                try_spawn_powerup_from_brick(
                    BrickKind::SteelGrate,
                    center_brick,
                    &pf,
                    0,
                    &forced,
                    &mut rng,
                ),
                None
            );
        }

        // Destructible bricks with forced drop chance always spawn centered with default velocity/size.
        let spawned = try_spawn_powerup_from_brick(
            BrickKind::Terracotta,
            center_brick,
            &pf,
            0,
            &forced,
            &mut rng,
        )
        .expect("forced drop should spawn");
        assert!((spawned.position.x - center_brick.center().x).abs() < 1e-4);
        assert!((spawned.position.y - center_brick.center().y).abs() < 1e-4);
        assert!((spawned.velocity.x).abs() < 1e-5);
        assert!((spawned.velocity.y - DEFAULT_POWERUP_FALL_SPEED).abs() < 1e-4);
        assert!((spawned.size.x - DEFAULT_POWERUP_WIDTH).abs() < 1e-4);
        assert!((spawned.size.y - DEFAULT_POWERUP_HEIGHT).abs() < 1e-4);

        // Concurrent drop cap and zero scale disable spawning cleanly.
        assert_eq!(
            try_spawn_powerup_from_brick(
                BrickKind::RivetedMetal,
                center_brick,
                &pf,
                DEFAULT_MAX_CONCURRENT_POWERUPS,
                &forced,
                &mut rng,
            ),
            None
        );
        let disabled = PowerUpDropConfig {
            drop_chance_scale: 0.0,
            ..PowerUpDropConfig::default()
        };
        assert_eq!(
            try_spawn_powerup_from_brick(
                BrickKind::RivetedMetal,
                center_brick,
                &pf,
                0,
                &disabled,
                &mut rng,
            ),
            None
        );

        // Edge-brick spawns clamp strictly inside left, right, and top playfield walls.
        let left_edge_pickup = spawn_powerup_at(
            PowerUpKind::OversizedBeam,
            Vec2::new(pf.left() - 20.0, pf.top() - 10.0),
            &pf,
            &forced,
        );
        let lb = left_edge_pickup.bounds();
        assert!(lb.left() >= pf.left() - 1e-4);
        assert!(lb.top() >= pf.top() - 1e-4);

        let right_edge_pickup = spawn_powerup_at(
            PowerUpKind::LaserExt,
            Vec2::new(pf.right() + 50.0, 200.0),
            &pf,
            &forced,
        );
        assert!(right_edge_pickup.bounds().right() <= pf.right() + 1e-4);

        // Empirical drop rates preserve Terracotta (12%) < ReinforcedStone (22%) < RivetedMetal (35%).
        let default_cfg = PowerUpDropConfig::default();
        let mut rate_rng = DropRng::new(98765);
        let sample_count = 3_000;
        let mut terra_drops = 0u32;
        let mut stone_drops = 0u32;
        let mut metal_drops = 0u32;
        for _ in 0..sample_count {
            if try_spawn_powerup_from_brick(
                BrickKind::Terracotta,
                center_brick,
                &pf,
                0,
                &default_cfg,
                &mut rate_rng,
            )
            .is_some()
            {
                terra_drops += 1;
            }
            if try_spawn_powerup_from_brick(
                BrickKind::ReinforcedStone,
                center_brick,
                &pf,
                0,
                &default_cfg,
                &mut rate_rng,
            )
            .is_some()
            {
                stone_drops += 1;
            }
            if try_spawn_powerup_from_brick(
                BrickKind::RivetedMetal,
                center_brick,
                &pf,
                0,
                &default_cfg,
                &mut rate_rng,
            )
            .is_some()
            {
                metal_drops += 1;
            }
        }
        assert!(terra_drops > 200 && terra_drops < 550);
        assert!(stone_drops > terra_drops);
        assert!(metal_drops > stone_drops);

        // Config sanitization guards against NaN and non-positive dimensions/speeds.
        let bad = PowerUpDropConfig {
            drop_chance_scale: f32::NAN,
            max_concurrent_drops: 4,
            fall_speed: -10.0,
            gravity: f32::INFINITY,
            max_fall_speed: 0.0,
            pickup_size: Vec2::new(0.0, f32::NAN),
            weights: PowerUpDropWeights::default(),
        }
        .sanitized();
        assert_eq!(bad.drop_chance_scale, 0.0);
        assert!((bad.fall_speed - DEFAULT_POWERUP_FALL_SPEED).abs() < 1e-4);
        assert_eq!(bad.gravity, 0.0);
        assert!((bad.max_fall_speed - DEFAULT_POWERUP_MAX_FALL_SPEED).abs() < 1e-4);
        assert!((bad.pickup_size.x - DEFAULT_POWERUP_WIDTH).abs() < 1e-4);
        assert!((bad.pickup_size.y - DEFAULT_POWERUP_HEIGHT).abs() < 1e-4);
    }

    #[test]
    fn falling_powerup_motion_gravity_wall_containment_and_miss_zone_despawn() {
        let pf = PlayfieldBounds::default_virtual();
        let paddle_far_left = Rect::new(pf.left(), pf.bottom() - 48.0, 80.0, 22.0);
        let steady_cfg = PowerUpDropConfig::default();

        // 1. Steady downward arcade descent (gravity = 0.0).
        let mut pickup = spawn_powerup_at(
            PowerUpKind::MultiBall,
            Vec2::new(pf.area.center().x, 220.0),
            &pf,
            &steady_cfg,
        );
        let outcome = step_falling_powerup(&mut pickup, 0.5, &pf, &paddle_far_left, &steady_cfg);
        assert_eq!(outcome, PowerUpStepOutcome::Falling);
        assert!((pickup.position.y - (220.0 + DEFAULT_POWERUP_FALL_SPEED * 0.5)).abs() < 1e-3);
        assert!((pickup.velocity.y - DEFAULT_POWERUP_FALL_SPEED).abs() < 1e-4);

        // Non-positive and NaN dt are safe no-ops.
        let frozen_pos = pickup.position;
        assert_eq!(
            step_falling_powerup(&mut pickup, 0.0, &pf, &paddle_far_left, &steady_cfg),
            PowerUpStepOutcome::Falling
        );
        assert_eq!(
            step_falling_powerup(&mut pickup, f32::NAN, &pf, &paddle_far_left, &steady_cfg),
            PowerUpStepOutcome::Falling
        );
        assert_eq!(pickup.position, frozen_pos);

        // 2. Gravity accelerates fall speed up to max_fall_speed terminal velocity.
        let gravity_cfg = PowerUpDropConfig {
            fall_speed: 100.0,
            gravity: 400.0,
            max_fall_speed: 220.0,
            ..PowerUpDropConfig::default()
        };
        let mut accel_pickup = spawn_powerup_at(
            PowerUpKind::BonusScore,
            Vec2::new(pf.area.center().x, 200.0),
            &pf,
            &gravity_cfg,
        );
        step_falling_powerup(&mut accel_pickup, 0.25, &pf, &paddle_far_left, &gravity_cfg);
        assert!((accel_pickup.velocity.y - 200.0).abs() < 1e-3);
        step_falling_powerup(&mut accel_pickup, 0.25, &pf, &paddle_far_left, &gravity_cfg);
        assert!(
            (accel_pickup.velocity.y - 220.0).abs() < 1e-3,
            "gravity must clamp at max_fall_speed"
        );

        // 3. Horizontal drift stays contained within left/right walls and upward pop clamps at top.
        let mut drifting = FallingPowerUp::new(
            PowerUpKind::OversizedBeam,
            Vec2::new(pf.left() + 18.0, pf.top() + 18.0),
            Vec2::new(-120.0, -80.0),
            Vec2::new(28.0, 28.0),
        );
        let drift_outcome =
            step_falling_powerup(&mut drifting, 0.2, &pf, &paddle_far_left, &steady_cfg);
        assert_eq!(drift_outcome, PowerUpStepOutcome::Falling);
        assert!(drifting.bounds().left() >= pf.left() - 1e-4);
        assert!(drifting.bounds().top() >= pf.top() - 1e-4);
        assert!(drifting.velocity.x > 0.0, "left wall bounce should reflect vx inward");
        assert!(drifting.velocity.y > 0.0, "top wall clamp should reflect vy downward");

        // 4. Falling completely past the bottom miss line despawns as Missed.
        let mut falling_out = spawn_powerup_at(
            PowerUpKind::IntegrityRepair,
            Vec2::new(pf.right() - 40.0, pf.miss_line_y() - 5.0),
            &pf,
            &steady_cfg,
        );
        let mut missed = false;
        for _ in 0..30 {
            if step_falling_powerup(
                &mut falling_out,
                FIXED_TIMESTEP_DT,
                &pf,
                &paddle_far_left,
                &steady_cfg,
            ) == PowerUpStepOutcome::Missed
            {
                missed = true;
                break;
            }
        }
        assert!(missed, "pickup dropping past miss line must despawn as Missed");
        assert!(pf.is_rect_in_miss_zone(&falling_out.bounds()));

        // 5. Degenerate non-finite pickup safely despawns as Missed.
        let mut corrupt = FallingPowerUp::new(
            PowerUpKind::LaserExt,
            Vec2::new(f32::NAN, 300.0),
            Vec2::new(0.0, 150.0),
            Vec2::new(28.0, 28.0),
        );
        assert_eq!(
            step_falling_powerup(&mut corrupt, FIXED_TIMESTEP_DT, &pf, &paddle_far_left, &steady_cfg),
            PowerUpStepOutcome::Missed
        );
    }

    #[test]
    fn falling_powerup_paddle_collection_handles_direct_edge_and_swept_high_speed_hits() {
        let pf = PlayfieldBounds::default_virtual();
        let paddle = Paddle::centered_in(&pf);
        let cfg = PowerUpDropConfig::default();

        // 1. Direct descent onto paddle center collects cleanly.
        let mut direct = spawn_powerup_at(
            PowerUpKind::OversizedBeam,
            Vec2::new(paddle.center_x(), paddle.bounds.top() - 20.0),
            &pf,
            &cfg,
        );
        let direct_outcome =
            step_falling_powerup(&mut direct, 0.1, &pf, &paddle.bounds, &cfg);
        assert!(matches!(
            direct_outcome,
            PowerUpStepOutcome::Collected(CollectedPowerUp {
                kind: PowerUpKind::OversizedBeam,
                ..
            })
        ));

        // 2. Right-edge graze still registers collection.
        let mut edge = spawn_powerup_at(
            PowerUpKind::LaserExt,
            Vec2::new(paddle.bounds.right() + 10.0, paddle.bounds.top() - 16.0),
            &pf,
            &cfg,
        );
        let edge_outcome = step_falling_powerup(&mut edge, 0.05, &pf, &paddle.bounds, &cfg);
        assert!(matches!(
            edge_outcome,
            PowerUpStepOutcome::Collected(CollectedPowerUp {
                kind: PowerUpKind::LaserExt,
                ..
            })
        ));

        // 3. Swept AABB check catches a very fast pickup that would otherwise tunnel through paddle.
        let mut fast_drop = FallingPowerUp::new(
            PowerUpKind::MultiBall,
            Vec2::new(paddle.center_x(), paddle.bounds.top() - 40.0),
            Vec2::new(0.0, 1200.0),
            Vec2::new(24.0, 24.0),
        );
        let swept_outcome =
            step_falling_powerup(&mut fast_drop, 0.15, &pf, &paddle.bounds, &cfg);
        assert!(
            matches!(
                swept_outcome,
                PowerUpStepOutcome::Collected(CollectedPowerUp {
                    kind: PowerUpKind::MultiBall,
                    ..
                })
            ),
            "high-speed drop crossing paddle in one step must be collected without tunneling"
        );

        // 4. Batch step separates collected, missed, and surviving airborne pickups in order.
        let mut batch = vec![
            spawn_powerup_at(
                PowerUpKind::BonusScore,
                Vec2::new(paddle.center_x(), paddle.bounds.top() - 18.0),
                &pf,
                &cfg,
            ),
            spawn_powerup_at(
                PowerUpKind::OversizedBeam,
                Vec2::new(pf.area.center().x, 260.0),
                &pf,
                &cfg,
            ),
            spawn_powerup_at(
                PowerUpKind::IntegrityRepair,
                Vec2::new(pf.left() + 30.0, pf.miss_line_y() + 10.0),
                &pf,
                &cfg,
            ),
            spawn_powerup_at(
                PowerUpKind::LaserExt,
                Vec2::new(pf.area.center().x + 80.0, 300.0),
                &pf,
                &cfg,
            ),
        ];

        let events = step_falling_powerups(&mut batch, 0.1, &pf, &paddle.bounds, &cfg);
        assert_eq!(events.collected.len(), 1);
        assert_eq!(events.collected[0].kind, PowerUpKind::BonusScore);
        assert_eq!(events.missed, vec![PowerUpKind::IntegrityRepair]);
        assert_eq!(batch.len(), 2);
        assert_eq!(batch[0].kind, PowerUpKind::OversizedBeam);
        assert_eq!(batch[1].kind, PowerUpKind::LaserExt);
    }

    #[test]
    fn game_state_spawns_powerups_only_on_brick_destruction_falls_and_collects_with_paddle() {
        let mut state = GameState::new();
        state.phase = GamePhase::Playing;
        state.powerup_drops = PowerUpDropConfig {
            drop_chance_scale: 100.0,
            ..PowerUpDropConfig::default()
        };
        state.seed_powerup_rng(2026);

        let stone_rect = Rect::new(520.0, 240.0, 72.0, 24.0);
        let grate_rect = Rect::new(320.0, 240.0, 72.0, 24.0);
        let keep_alive_rect = Rect::new(820.0, 240.0, 72.0, 24.0);
        state.bricks = vec![
            Brick::new(BrickKind::ReinforcedStone, stone_rect), // 2 HP
            Brick::new(BrickKind::SteelGrate, grate_rect),      // indestructible
            Brick::new(BrickKind::Terracotta, keep_alive_rect), // prevents immediate sector clear
        ];

        // 1. Deflecting off SteelGrate never spawns a power-up.
        state.balls = vec![Ball::free(
            Vec2::new(grate_rect.center().x, grate_rect.bottom() + DEFAULT_BALL_RADIUS + 4.0),
            Vec2::new(0.0, -DEFAULT_BALL_SPEED),
        )];
        for _ in 0..5 {
            state.update(FIXED_TIMESTEP_DT, &InputState::default());
        }
        assert!(state.falling_powerups.is_empty());
        assert_eq!(state.powerups_spawned, 0);

        // 2. First (non-lethal) hit on 2-HP ReinforcedStone cracks it without spawning a drop.
        state.balls = vec![Ball::free(
            Vec2::new(stone_rect.center().x, stone_rect.bottom() + DEFAULT_BALL_RADIUS + 4.0),
            Vec2::new(0.0, -DEFAULT_BALL_SPEED),
        )];
        for _ in 0..4 {
            state.update(FIXED_TIMESTEP_DT, &InputState::default());
            if state.bricks[0].hp == 1 {
                break;
            }
        }
        assert_eq!(state.bricks[0].hp, 1);
        assert!(
            state.falling_powerups.is_empty(),
            "non-lethal brick crack must not spawn a power-up"
        );
        assert_eq!(state.powerups_spawned, 0);

        // 3. Second (lethal) hit destroys ReinforcedStone and spawns a FallingPowerUp at its center.
        state.balls = vec![Ball::free(
            Vec2::new(stone_rect.center().x, stone_rect.bottom() + DEFAULT_BALL_RADIUS + 4.0),
            Vec2::new(0.0, -DEFAULT_BALL_SPEED),
        )];
        for _ in 0..4 {
            state.update(FIXED_TIMESTEP_DT, &InputState::default());
            if !state.bricks[0].is_alive() {
                break;
            }
        }
        assert!(!state.bricks[0].is_alive());
        assert_eq!(state.falling_powerups.len(), 1);
        assert_eq!(state.powerups_spawned, 1);
        let spawned = state.falling_powerups[0];
        assert!((spawned.position.x - stone_rect.center().x).abs() < 1e-3);
        assert!((spawned.position.y - stone_rect.center().y).abs() < 1e-3);
        let expected_kind = spawned.kind;

        // 4. Pausing freezes falling power-ups in place; resuming continues descent cleanly.
        assert!(state.pause());
        let paused_y = state.falling_powerups[0].position.y;
        state.update(0.5, &InputState::default());
        assert!((state.falling_powerups[0].position.y - paused_y).abs() < 1e-5);
        assert!(state.resume());

        // Keep ball safely hovering upward out of the miss zone while steering paddle under drop.
        let mut collected = false;
        for _ in 0..240 {
            state.balls = vec![Ball::free(
                Vec2::new(state.playfield.left() + 40.0, 320.0),
                Vec2::new(0.0, -260.0),
            )];
            state.update(
                FIXED_TIMESTEP_DT,
                &InputState {
                    pointer_x: Some(stone_rect.center().x),
                    ..InputState::default()
                },
            );
            if !state.last_powerup_events.collected.is_empty() {
                collected = true;
                break;
            }
        }
        assert!(collected, "falling power-up should descend and be collected by paddle");
        assert!(state.falling_powerups.is_empty());
        assert_eq!(state.powerups_collected, 1);
        assert_eq!(state.last_powerup_events.collected.len(), 1);
        assert_eq!(state.last_powerup_events.collected[0].kind, expected_kind);

        // Per-step events clear on the following tick.
        state.balls = vec![Ball::free(
            Vec2::new(state.playfield.left() + 40.0, 320.0),
            Vec2::new(0.0, -260.0),
        )];
        state.update(FIXED_TIMESTEP_DT, &InputState::default());
        assert!(state.last_powerup_events.is_empty());

        // 5. Missed pickup drops past bottom miss line and increments powerups_missed.
        state.paddle.set_center_x_clamped(state.playfield.left() + 80.0, &state.playfield);
        state.spawn_powerup(
            PowerUpKind::BonusScore,
            Vec2::new(state.playfield.right() - 40.0, state.playfield.miss_line_y() - 20.0),
        );
        assert_eq!(state.powerups_spawned, 2);

        let mut missed = false;
        for _ in 0..40 {
            state.balls = vec![Ball::free(
                Vec2::new(state.playfield.left() + 40.0, 320.0),
                Vec2::new(0.0, -260.0),
            )];
            state.update(FIXED_TIMESTEP_DT, &InputState::default());
            if !state.last_powerup_events.missed.is_empty() {
                missed = true;
                break;
            }
        }
        assert!(missed, "uncaught power-up should despawn in bottom miss zone");
        assert!(state.falling_powerups.is_empty());
        assert_eq!(state.powerups_missed, 1);
        assert_eq!(state.last_powerup_events.missed, vec![PowerUpKind::BonusScore]);

        // 6. Restarting clears active pickups, events, and run power-up counters.
        state.spawn_powerup(PowerUpKind::LaserExt, Vec2::new(500.0, 260.0));
        state.restart_game();
        assert!(state.falling_powerups.is_empty());
        assert!(state.last_powerup_events.is_empty());
        assert_eq!(state.powerups_spawned, 0);
        assert_eq!(state.powerups_collected, 0);
        assert_eq!(state.powerups_missed, 0);
    }

    #[test]
    fn active_modules_stacking_duration_capping_hud_labels_and_expiration() {
        let mut modules = ActiveModules::default();
        assert_eq!(modules.stacks(PowerUpKind::OversizedBeam), 0);
        assert_eq!(modules.remaining_seconds(PowerUpKind::OversizedBeam), 0.0);

        // Stack 1 activation
        let m1 = modules.activate_or_stack(PowerUpKind::OversizedBeam, 10.0, 5.0, 18.0, 3);
        assert_eq!(m1.stacks, 1);
        assert!((m1.remaining_seconds - 10.0).abs() < 1e-5);
        assert!((m1.remaining_ratio() - 1.0).abs() < 1e-5);
        assert_eq!(m1.hud_label().as_deref(), Some("OVERSIZED [BEAM]"));

        // Tick down 2.0s -> 8.0s left, then stack 2 extends by +5.0s -> 13.0s
        assert!(modules.tick_and_collect_expired(2.0).is_empty());
        let m2 = modules.activate_or_stack(PowerUpKind::OversizedBeam, 10.0, 5.0, 18.0, 3);
        assert_eq!(m2.stacks, 2);
        assert!((m2.remaining_seconds - 13.0).abs() < 1e-5);
        assert_eq!(m2.hud_label().as_deref(), Some("OVERSIZED [BEAM] x2"));

        // Stack 3 extends +5.0s -> 18.0s (cap), stack 4 stays capped at 3 stacks & 18.0s
        let m3 = modules.activate_or_stack(PowerUpKind::OversizedBeam, 10.0, 5.0, 18.0, 3);
        assert_eq!(m3.stacks, 3);
        assert!((m3.remaining_seconds - 18.0).abs() < 1e-5);
        let m4 = modules.activate_or_stack(PowerUpKind::OversizedBeam, 10.0, 5.0, 18.0, 3);
        assert_eq!(m4.stacks, 3);
        assert!((m4.remaining_seconds - 18.0).abs() < 1e-5);

        // BonusScore HUD badge shows BONUS [x2] .. BONUS [x4]
        let b1 = modules.activate_or_stack(PowerUpKind::BonusScore, 6.0, 4.0, 15.0, 3);
        assert_eq!(b1.hud_label().as_deref(), Some("BONUS [x2]"));
        let b2 = modules.activate_or_stack(PowerUpKind::BonusScore, 6.0, 4.0, 15.0, 3);
        assert_eq!(b2.hud_label().as_deref(), Some("BONUS [x3]"));

        // Invalid dt values are safely ignored
        assert!(modules.tick_and_collect_expired(0.0).is_empty());
        assert!(modules.tick_and_collect_expired(-2.0).is_empty());
        assert!(modules.tick_and_collect_expired(f32::NAN).is_empty());
        assert_eq!(modules.stacks(PowerUpKind::OversizedBeam), 3);

        // BonusScore expires first while OversizedBeam stays active
        let expired_first = modules.tick_and_collect_expired(10.5);
        assert_eq!(expired_first, vec![PowerUpKind::BonusScore]);
        assert!(!modules.is_active(PowerUpKind::BonusScore));
        assert!(modules.is_active(PowerUpKind::OversizedBeam));
        assert!(modules.get(PowerUpKind::OversizedBeam).unwrap().remaining_ratio() < 0.5);

        // Instant-only kinds return None for HUD module labels
        assert_eq!(ActiveModule::new(PowerUpKind::MultiBall, 5.0).hud_label(), None);
        assert_eq!(ActiveModule::new(PowerUpKind::IntegrityRepair, 5.0).hud_label(), None);

        // Config sanitization recovers safely from NaN / zero / negative fields
        let broken_cfg = ModuleEffectsConfig {
            oversized_duration: f32::NAN,
            oversized_max_stacks: 0,
            oversized_base_width_multiplier: 0.2,
            laser_speed: -100.0,
            laser_min_cooldown: 0.0,
            max_active_balls: 0,
            multiball_spread_angle_deg: f32::INFINITY,
            ..ModuleEffectsConfig::default()
        };
        let sanitized = broken_cfg.sanitized();
        assert_eq!(sanitized.oversized_duration, DEFAULT_OVERSIZED_DURATION);
        assert_eq!(sanitized.oversized_max_stacks, 1);
        assert_eq!(
            sanitized.oversized_base_width_multiplier,
            DEFAULT_OVERSIZED_BASE_WIDTH_MULTIPLIER
        );
        assert_eq!(sanitized.laser_min_cooldown, DEFAULT_LASER_MIN_COOLDOWN);
        assert_eq!(sanitized.max_active_balls, 1);
        assert!(sanitized.timed_module_params(PowerUpKind::OversizedBeam).is_some());
        assert!(sanitized.timed_module_params(PowerUpKind::LaserExt).is_some());
        assert!(sanitized.timed_module_params(PowerUpKind::BonusScore).is_some());
        assert!(sanitized.timed_module_params(PowerUpKind::MultiBall).is_none());
        assert!(sanitized.timed_module_params(PowerUpKind::IntegrityRepair).is_none());
    }

    #[test]
    fn oversized_beam_widens_stacks_clamps_to_walls_and_restores_on_expiry() {
        let mut state = GameState::new();
        state.phase = GamePhase::Playing;
        let base_w = state.paddle.base_width;
        let pf = state.playfield;

        // Place paddle flush against the right playfield wall before widening.
        state.paddle.set_center_x_clamped(pf.right(), &pf);
        assert!((state.paddle.bounds.right() - pf.right()).abs() < 1e-4);

        // Stack 1 widens paddle to 1.35x and keeps it clamped inside the right wall.
        let out1 = state.apply_powerup(PowerUpKind::OversizedBeam);
        let expected_w1 = compute_effective_paddle_width(base_w, 1, &pf, &state.module_effects);
        assert!(expected_w1 > base_w);
        assert_eq!(
            out1,
            PowerUpEffectOutcome::OversizedBeam {
                stacks: 1,
                remaining_seconds: DEFAULT_OVERSIZED_DURATION,
                paddle_width: expected_w1,
            }
        );
        assert!((state.paddle.bounds.width - expected_w1).abs() < 1e-4);
        assert!(state.paddle.bounds.right() <= pf.right() + 1e-4);
        assert!(state.paddle.bounds.left() >= pf.left() - 1e-4);

        // Stack 2 & 3 progressively widen paddle up to stack cap; 4th stays capped.
        let out2 = state.apply_powerup(PowerUpKind::OversizedBeam);
        let expected_w2 = compute_effective_paddle_width(base_w, 2, &pf, &state.module_effects);
        assert!(expected_w2 > expected_w1);
        assert!(matches!(
            out2,
            PowerUpEffectOutcome::OversizedBeam { stacks: 2, paddle_width, .. }
            if (paddle_width - expected_w2).abs() < 1e-4
        ));

        let out3 = state.apply_powerup(PowerUpKind::OversizedBeam);
        let expected_w3 = compute_effective_paddle_width(base_w, 3, &pf, &state.module_effects);
        assert!(expected_w3 > expected_w2);
        assert!(matches!(
            out3,
            PowerUpEffectOutcome::OversizedBeam { stacks: 3, paddle_width, remaining_seconds }
            if (paddle_width - expected_w3).abs() < 1e-4
                && (remaining_seconds - DEFAULT_OVERSIZED_MAX_DURATION).abs() < 1e-4
        ));

        let out4 = state.apply_powerup(PowerUpKind::OversizedBeam);
        assert!(matches!(
            out4,
            PowerUpEffectOutcome::OversizedBeam { stacks, paddle_width, remaining_seconds }
            if stacks == DEFAULT_OVERSIZED_MAX_STACKS
                && (paddle_width - expected_w3).abs() < 1e-4
                && (remaining_seconds - DEFAULT_OVERSIZED_MAX_DURATION).abs() < 1e-4
        ));

        // Keep ball safely hovering while pausing and verifying timer/width freeze.
        state.balls = vec![Ball::free(Vec2::new(pf.area.center().x, 360.0), Vec2::new(0.0, -260.0))];
        assert!(state.pause());
        state.update(5.0, &InputState::default());
        assert!((state.paddle.bounds.width - expected_w3).abs() < 1e-4);
        assert!(
            (state.active_modules.remaining_seconds(PowerUpKind::OversizedBeam)
                - DEFAULT_OVERSIZED_MAX_DURATION)
                .abs()
                < 1e-4
        );
        assert!(state.resume());

        // Expire module cleanly and confirm paddle shrinks back to base_width inside walls.
        state.active_modules.tick(DEFAULT_OVERSIZED_MAX_DURATION - 0.1);
        state.update(0.25, &InputState::default());
        assert!(!state.active_modules.is_active(PowerUpKind::OversizedBeam));
        assert!((state.paddle.bounds.width - base_w).abs() < 1e-4);
        assert!(state.paddle.bounds.left() >= pf.left() - 1e-4);
        assert!(state.paddle.bounds.right() <= pf.right() + 1e-4);
    }

    #[test]
    fn laser_ext_fires_volleys_stacks_cooldown_and_hits_bricks_without_tunneling() {
        let mut state = GameState::new();
        state.phase = GamePhase::Playing;
        let pf = state.playfield;
        state.balls = vec![Ball::free(
            Vec2::new(pf.left() + 40.0, 380.0),
            Vec2::new(0.0, -260.0),
        )];
        state.bricks = vec![
            // Vertically stacked pair above the left laser emitter to verify bottom-up impact order.
            Brick::new(BrickKind::Terracotta, Rect::new(500.0, 260.0, 120.0, 14.0)),
            Brick::new(BrickKind::Terracotta, Rect::new(500.0, 240.0, 120.0, 14.0)),
            // Reinforced Stone (2 HP) and indestructible Steel Grate
            Brick::new(BrickKind::ReinforcedStone, Rect::new(660.0, 260.0, 120.0, 24.0)),
            Brick::new(BrickKind::SteelGrate, Rect::new(340.0, 260.0, 120.0, 24.0)),
        ];

        // Inactive LASER [EXT] cannot fire.
        assert_eq!(state.try_fire_lasers(), 0);
        assert!(state.lasers.is_empty());

        // Activate stack 1: twin wing blasters at base cooldown.
        let out1 = state.apply_powerup(PowerUpKind::LaserExt);
        assert_eq!(
            out1,
            PowerUpEffectOutcome::LaserExt {
                stacks: 1,
                remaining_seconds: DEFAULT_LASER_DURATION,
                fire_cooldown_seconds: DEFAULT_LASER_BASE_COOLDOWN,
                bolts_per_volley: 2,
            }
        );
        assert_eq!(state.laser_emitter_xs().len(), 2);

        // Tap launch_or_fire fires 2 bolts and starts cooldown; immediate second press is rate-limited.
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                launch_or_fire: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.lasers.len(), 2);
        assert_eq!(state.lasers_fired, 2);
        assert!(state.laser_cooldown > 0.0);
        assert_eq!(state.try_fire_lasers(), 0);

        // Holding fire_held fires again once cooldown elapses.
        let mut fired_second_volley = false;
        for _ in 0..30 {
            state.balls = vec![Ball::free(
                Vec2::new(pf.left() + 40.0, 380.0),
                Vec2::new(0.0, -260.0),
            )];
            state.update(
                FIXED_TIMESTEP_DT,
                &InputState {
                    fire_held: true,
                    ..InputState::default()
                },
            );
            if state.lasers_fired >= 4 {
                fired_second_volley = true;
                break;
            }
        }
        assert!(fired_second_volley, "holding fire_held should sustain laser volleys");

        // Stack to tier 2 & 3: faster cooldown and triple-barrel volley at stack 3.
        let out2 = state.apply_powerup(PowerUpKind::LaserExt);
        let cd2 = match out2 {
            PowerUpEffectOutcome::LaserExt {
                stacks,
                fire_cooldown_seconds,
                bolts_per_volley,
                ..
            } => {
                assert_eq!(stacks, 2);
                assert_eq!(bolts_per_volley, 2);
                assert!(fire_cooldown_seconds < DEFAULT_LASER_BASE_COOLDOWN);
                fire_cooldown_seconds
            }
            other => panic!("expected LaserExt outcome, got {other:?}"),
        };

        let out3 = state.apply_powerup(PowerUpKind::LaserExt);
        match out3 {
            PowerUpEffectOutcome::LaserExt {
                stacks,
                remaining_seconds,
                fire_cooldown_seconds,
                bolts_per_volley,
            } => {
                assert_eq!(stacks, DEFAULT_LASER_MAX_STACKS);
                assert!(remaining_seconds <= DEFAULT_LASER_MAX_DURATION + 1e-4);
                assert!(fire_cooldown_seconds < cd2);
                assert_eq!(bolts_per_volley, 3);
            }
            other => panic!("expected LaserExt outcome, got {other:?}"),
        }
        assert_eq!(state.laser_emitter_xs().len(), 3);
        assert!(laser_emitter_xs(&state.paddle.bounds, 0).is_empty());
        assert_eq!(laser_emitter_xs(&state.paddle.bounds, 2).len(), 2);
        assert_eq!(laser_emitter_xs(&state.paddle.bounds, 3).len(), 3);

        // Cap enforcement: spawn_laser_volley never exceeds max_active_lasers.
        let capped = spawn_laser_volley(
            &state.paddle.bounds,
            3,
            &pf,
            DEFAULT_MAX_ACTIVE_LASERS - 1,
            &state.module_effects,
        );
        assert_eq!(capped.len(), 1);

        // Swept collision test: single fast bolt sweeping across BOTH stacked Terracotta bricks
        // must strike ONLY the lower brick (index 0) and stop without piercing brick 1.
        let mut stacked_bricks = vec![
            Brick::new(BrickKind::Terracotta, Rect::new(500.0, 260.0, 80.0, 12.0)),
            Brick::new(BrickKind::Terracotta, Rect::new(500.0, 240.0, 80.0, 12.0)),
        ];
        let mut fast_bolt = vec![LaserBolt {
            bounds: Rect::new(538.0, 285.0, 5.0, 16.0),
            velocity_y: -3_000.0, // Moves 50 px in 1/60s, spanning both bricks
        }];
        let sweep_events = step_lasers_with_bricks(
            &mut fast_bolt,
            FIXED_TIMESTEP_DT,
            &pf,
            &mut stacked_bricks,
        );
        assert!(fast_bolt.is_empty(), "bolt must despawn on brick impact");
        assert_eq!(sweep_events.brick_hits.len(), 1);
        assert_eq!(sweep_events.brick_hits[0].brick_index, 0);
        assert!(!stacked_bricks[0].is_alive(), "lower brick must be destroyed");
        assert!(stacked_bricks[1].is_alive(), "upper brick must remain shielded");

        // SteelGrate absorbs bolt without damage; top wall despawns unobstructed bolt.
        let mut grate_bricks = vec![Brick::new(
            BrickKind::SteelGrate,
            Rect::new(340.0, 260.0, 80.0, 20.0),
        )];
        let mut mixed_bolts = vec![
            LaserBolt {
                bounds: Rect::new(378.0, 284.0, 5.0, 16.0),
                velocity_y: -800.0,
            },
            LaserBolt {
                bounds: Rect::new(220.0, pf.top() + 4.0, 5.0, 16.0),
                velocity_y: -800.0,
            },
        ];
        let mixed_events = step_lasers_with_bricks(
            &mut mixed_bolts,
            FIXED_TIMESTEP_DT,
            &pf,
            &mut grate_bricks,
        );
        assert!(mixed_bolts.is_empty());
        assert_eq!(mixed_events.brick_hits.len(), 1);
        assert_eq!(mixed_events.brick_hits[0].outcome, BrickHitOutcome::Deflected);
        assert!(grate_bricks[0].is_alive());
        assert_eq!(mixed_events.wall_despawns, 1);

        // Laser destroying the last destructible brick in GameState awards score and clears sector.
        let mut clear_state = GameState::new();
        clear_state.phase = GamePhase::Playing;
        clear_state.bricks = vec![
            Brick::new(BrickKind::Terracotta, Rect::new(560.0, 260.0, 80.0, 24.0)),
            Brick::new(BrickKind::SteelGrate, Rect::new(320.0, 260.0, 80.0, 24.0)),
        ];
        clear_state.balls = vec![Ball::free(
            Vec2::new(pf.left() + 40.0, 380.0),
            Vec2::new(0.0, -260.0),
        )];
        clear_state.lasers = vec![LaserBolt {
            bounds: Rect::new(598.0, 286.0, 5.0, 18.0),
            velocity_y: -800.0,
        }];
        clear_state.update(FIXED_TIMESTEP_DT, &InputState::default());
        assert_eq!(clear_state.phase, GamePhase::SectorClear);
        assert_eq!(clear_state.score.score, BrickKind::Terracotta.base_points());
        assert_eq!(clear_state.last_laser_events.brick_hits.len(), 1);
    }

    #[test]
    fn bonus_score_awards_instant_points_and_stacks_timed_score_multiplier() {
        let mut state = GameState::new();
        state.phase = GamePhase::Playing;
        let pf = state.playfield;
        state.balls = vec![Ball::free(
            Vec2::new(pf.left() + 40.0, 380.0),
            Vec2::new(0.0, -260.0),
        )];

        // Build combo x2 first (100 * 1 + 100 * 2 = 300).
        state.score.record_brick_hit(BrickKind::Terracotta, true);
        state.score.record_brick_hit(BrickKind::Terracotta, true);
        assert_eq!(state.score.score, 300);
        assert_eq!(state.score.combo_multiplier, 2);
        assert_eq!(state.score.bonus_multiplier, 1);

        // First BonusScore: awards instant 500 * combo(2) * bonus(1) = 1000, activates BONUS [x2].
        let out1 = state.apply_powerup(PowerUpKind::BonusScore);
        match out1 {
            PowerUpEffectOutcome::BonusScore {
                award,
                stacks,
                remaining_seconds,
                bonus_multiplier,
            } => {
                assert_eq!(award.base_points, DEFAULT_BONUS_SCORE_INSTANT_POINTS);
                assert_eq!(award.multiplier, 2);
                assert_eq!(award.awarded_points, DEFAULT_BONUS_SCORE_INSTANT_POINTS * 2);
                assert_eq!(stacks, 1);
                assert!((remaining_seconds - DEFAULT_SCORE_BOOST_DURATION).abs() < 1e-4);
                assert_eq!(bonus_multiplier, 2);
            }
            other => panic!("expected BonusScore outcome, got {other:?}"),
        }
        assert_eq!(state.score.score, 1_300);
        assert_eq!(state.score.bonus_multiplier, 2);
        assert_eq!(state.score.effective_multiplier(), 4);

        // Brick hit while BONUS [x2] is active: combo becomes x3, effective = 3 * 2 = 6 -> +600.
        let brick_award = state.score.record_brick_hit(BrickKind::Terracotta, true);
        assert_eq!(brick_award.multiplier, 6);
        assert_eq!(brick_award.awarded_points, 600);
        assert_eq!(state.score.score, 1_900);

        // Second BonusScore: instant award uses current effective (3 * 2 = 6 -> +3000) and stacks to x3.
        let out2 = state.apply_powerup(PowerUpKind::BonusScore);
        match out2 {
            PowerUpEffectOutcome::BonusScore {
                award,
                stacks,
                bonus_multiplier,
                ..
            } => {
                assert_eq!(award.multiplier, 6);
                assert_eq!(award.awarded_points, DEFAULT_BONUS_SCORE_INSTANT_POINTS * 6);
                assert_eq!(stacks, 2);
                assert_eq!(bonus_multiplier, 3);
            }
            other => panic!("expected BonusScore outcome, got {other:?}"),
        }
        assert_eq!(state.score.bonus_multiplier, 3);

        // Third & fourth BonusScore cap at DEFAULT_SCORE_BOOST_MAX_STACKS (x4).
        let _ = state.apply_powerup(PowerUpKind::BonusScore);
        let out4 = state.apply_powerup(PowerUpKind::BonusScore);
        assert!(matches!(
            out4,
            PowerUpEffectOutcome::BonusScore {
                stacks,
                bonus_multiplier,
                ..
            } if stacks == DEFAULT_SCORE_BOOST_MAX_STACKS && bonus_multiplier == 4
        ));

        // Expiring the timed module restores bonus_multiplier back to 1 on next update.
        state.active_modules.tick(100.0);
        state.update(FIXED_TIMESTEP_DT, &InputState::default());
        assert!(!state.active_modules.is_active(PowerUpKind::BonusScore));
        assert_eq!(state.score.bonus_multiplier, 1);
        assert!(!state.score.is_bonus_multiplier_active());
    }

    #[test]
    fn multiball_clones_balls_within_bounds_respects_cap_and_avoids_floor_traps() {
        let mut state = GameState::new();
        state.phase = GamePhase::Playing;
        let pf = state.playfield;
        let physics = state.ball_physics;

        state.balls = vec![Ball::free(
            Vec2::new(pf.area.center().x, 340.0),
            Vec2::new(120.0, -DEFAULT_BALL_SPEED),
        )];

        // First MultiBall spawns DEFAULT_MULTIBALL_SPAWN_COUNT (2) -> 3 total balls.
        let out1 = state.apply_powerup(PowerUpKind::MultiBall);
        assert_eq!(
            out1,
            PowerUpEffectOutcome::MultiBall {
                spawned_balls: DEFAULT_MULTIBALL_SPAWN_COUNT,
                total_balls: 1 + DEFAULT_MULTIBALL_SPAWN_COUNT,
            }
        );
        assert_eq!(state.balls.len(), 3);
        for ball in &state.balls {
            assert!(!ball.attached_to_paddle);
            assert!(ball.position.x >= pf.left() + ball.radius - 1e-4);
            assert!(ball.position.x <= pf.right() - ball.radius + 1e-4);
            let speed = ball.velocity.length();
            assert!(
                speed >= physics.min_speed - 1e-3 && speed <= physics.max_speed + 1e-3,
                "cloned ball speed {speed} out of bounds"
            );
            assert!(
                ball.velocity.y.abs() >= speed * physics.min_vertical_ratio - 1e-3,
                "cloned ball must obey minimum vertical speed ratio"
            );
        }
        // Cloned balls fan out with distinct trajectories.
        assert!((state.balls[1].velocity.x - state.balls[2].velocity.x).abs() > 10.0);

        // Repeated MultiBall pickups cap cleanly at DEFAULT_MAX_ACTIVE_BALLS (6).
        let out2 = state.apply_powerup(PowerUpKind::MultiBall);
        assert_eq!(
            out2,
            PowerUpEffectOutcome::MultiBall {
                spawned_balls: 2,
                total_balls: 5,
            }
        );
        let out3 = state.apply_powerup(PowerUpKind::MultiBall);
        assert_eq!(
            out3,
            PowerUpEffectOutcome::MultiBall {
                spawned_balls: 1,
                total_balls: DEFAULT_MAX_ACTIVE_BALLS,
            }
        );
        let out4 = state.apply_powerup(PowerUpKind::MultiBall);
        assert_eq!(
            out4,
            PowerUpEffectOutcome::MultiBall {
                spawned_balls: 0,
                total_balls: DEFAULT_MAX_ACTIVE_BALLS,
            }
        );

        // Floor-trap protection: reference ball plunging near miss line clones upward safely.
        let mut floor_balls = vec![Ball::free(
            Vec2::new(pf.right() - 2.0, pf.miss_line_y() - 6.0),
            Vec2::new(90.0, 420.0),
        )];
        let spawned = spawn_multiball_clones(
            &mut floor_balls,
            &state.paddle,
            &pf,
            &physics,
            &state.module_effects,
        );
        assert_eq!(spawned, DEFAULT_MULTIBALL_SPAWN_COUNT);
        for clone in &floor_balls[1..] {
            assert!(clone.velocity.y < 0.0, "clones near miss line must launch upward");
            assert!(clone.position.x <= pf.right() - clone.radius + 1e-4);
            assert!(clone.position.y < pf.miss_line_y() - clone.radius);
        }

        // Attached-only fallback spawns free upward balls above the paddle.
        let mut attached_only = vec![Ball::resting_on(&state.paddle)];
        let spawned_from_paddle = spawn_multiball_clones(
            &mut attached_only,
            &state.paddle,
            &pf,
            &physics,
            &state.module_effects,
        );
        assert_eq!(spawned_from_paddle, DEFAULT_MULTIBALL_SPAWN_COUNT);
        assert!(attached_only[1..].iter().all(|b| !b.attached_to_paddle && b.velocity.y < 0.0));
    }

    #[test]
    fn integrity_repair_restores_up_to_cap_and_awards_overflow_bonus_when_full() {
        let mut state = GameState::new();
        state.phase = GamePhase::Playing;
        state.integrity = 1;
        assert_eq!(state.integrity_status(), IntegrityStatus::Critical);

        // 1 -> 2 (Degraded), no overflow score
        let out1 = state.apply_powerup(PowerUpKind::IntegrityRepair);
        assert_eq!(
            out1,
            PowerUpEffectOutcome::IntegrityRepair {
                repaired_amount: 1,
                current_integrity: 2,
                overflow_award: None,
            }
        );
        assert_eq!(state.integrity, 2);
        assert_eq!(state.score.score, 0);

        // 2 -> 3 (Nominal), no overflow score
        let out2 = state.apply_powerup(PowerUpKind::IntegrityRepair);
        assert_eq!(
            out2,
            PowerUpEffectOutcome::IntegrityRepair {
                repaired_amount: 1,
                current_integrity: 3,
                overflow_award: None,
            }
        );
        assert_eq!(state.integrity, 3);
        assert_eq!(state.integrity_status(), IntegrityStatus::Nominal);

        // Already full (3/3): stays capped and converts overflow into bonus score scaled by multiplier.
        state.score.set_bonus_multiplier(2);
        let out3 = state.apply_powerup(PowerUpKind::IntegrityRepair);
        match out3 {
            PowerUpEffectOutcome::IntegrityRepair {
                repaired_amount,
                current_integrity,
                overflow_award: Some(award),
            } => {
                assert_eq!(repaired_amount, 0);
                assert_eq!(current_integrity, 3);
                assert_eq!(award.base_points, DEFAULT_INTEGRITY_FULL_BONUS_POINTS);
                assert_eq!(award.multiplier, 2);
                assert_eq!(award.awarded_points, DEFAULT_INTEGRITY_FULL_BONUS_POINTS * 2);
            }
            other => panic!("expected IntegrityRepair overflow award, got {other:?}"),
        }
        assert_eq!(state.score.score, DEFAULT_INTEGRITY_FULL_BONUS_POINTS * 2);
    }

    #[test]
    fn end_to_end_falling_powerup_collection_triggers_stacked_module_effects_and_resets_cleanly() {
        let mut state = GameState::new();
        state.phase = GamePhase::Playing;
        state.integrity = 2;
        let pf = state.playfield;
        let px = state.paddle.center_x();
        let py = state.paddle.bounds.top() - 10.0;

        // Place target bricks directly above the widened paddle wing emitters + a keeper brick.
        state.bricks = vec![
            Brick::new(BrickKind::Terracotta, Rect::new(px - 140.0, 260.0, 280.0, 24.0)),
            Brick::new(BrickKind::Terracotta, Rect::new(pf.left() + 20.0, 140.0, 60.0, 24.0)),
        ];
        state.balls = vec![Ball::free(
            Vec2::new(pf.left() + 40.0, 380.0),
            Vec2::new(0.0, -260.0),
        )];

        // Spawn falling OversizedBeam, LaserExt, BonusScore, MultiBall, and IntegrityRepair right above paddle.
        for kind in PowerUpKind::ALL {
            state.spawn_powerup(kind, Vec2::new(px, py));
        }
        assert_eq!(state.falling_powerups.len(), 5);

        // Single fixed tick collects all 5 falling power-ups and executes every effect!
        state.update(FIXED_TIMESTEP_DT, &InputState::default());
        assert!(state.falling_powerups.is_empty());
        assert_eq!(state.powerups_collected, 5);
        assert_eq!(state.last_module_outcomes.len(), 5);
        assert!(state.active_modules.is_active(PowerUpKind::OversizedBeam));
        assert!(state.active_modules.is_active(PowerUpKind::LaserExt));
        assert!(state.active_modules.is_active(PowerUpKind::BonusScore));
        assert!(state.paddle.bounds.width > state.paddle.base_width);
        assert_eq!(state.balls.len(), 1 + DEFAULT_MULTIBALL_SPAWN_COUNT);
        assert_eq!(state.integrity, 3);
        assert_eq!(state.score.bonus_multiplier, 2);
        assert_eq!(state.score.score, DEFAULT_BONUS_SCORE_INSTANT_POINTS);

        // Fire LASER [EXT] while OVERSIZED [BEAM] and BONUS [x2] are active together!
        let score_before_laser = state.score.score;
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                launch_or_fire: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.lasers.len(), 2);

        // Advance until lasers strike the wide Terracotta brick, earning boosted x2 score.
        let mut laser_hit = false;
        for _ in 0..45 {
            state.balls = vec![Ball::free(
                Vec2::new(pf.left() + 40.0, 380.0),
                Vec2::new(0.0, -260.0),
            )];
            state.update(FIXED_TIMESTEP_DT, &InputState::default());
            if !state.bricks[0].is_alive() {
                laser_hit = true;
                break;
            }
        }
        assert!(laser_hit, "active paddle lasers should travel upward and break target brick");
        assert!(
            state.score.score >= score_before_laser + BrickKind::Terracotta.base_points() * 2,
            "laser brick kill must benefit from active BONUS [x2] multiplier"
        );

        // Ball loss resets active modules, paddle width, laser cooldown, and bonus multiplier.
        state.handle_ball_loss();
        assert!(state.active_modules.modules.is_empty());
        assert!(state.lasers.is_empty());
        assert_eq!(state.laser_cooldown, 0.0);
        assert_eq!(state.score.bonus_multiplier, 1);
        assert!((state.paddle.bounds.width - state.paddle.base_width).abs() < 1e-4);

        // Full restart resets lasers_fired and all module state cleanly while preserving high score.
        let best = state.score.high_score;
        state.restart_game();
        assert_eq!(state.lasers_fired, 0);
        assert_eq!(state.laser_cooldown, 0.0);
        assert!(state.last_laser_events.is_empty());
        assert!(state.last_module_outcomes.is_empty());
        assert_eq!(state.score.high_score, best);
    }
}

#[cfg(all(test, feature = "render"))]
mod render_tests {
    use macroquad::camera::Camera;
    use macroquad::prelude::vec3;

    use crate::game::{
        Ball, BallLossOutcome, DEFAULT_GAME_OVER_RESTART_LOCKOUT_SECONDS, FIXED_TIMESTEP_DT,
        GamePhase, GameState, InputState, IntegrityStatus, LaserBolt, VIRTUAL_HEIGHT,
        VIRTUAL_WIDTH, VirtualViewport,
    };
    use crate::levels::{Brick, BrickKind, SectorCatalog, SectorProgressionConfig};
    use crate::physics::{PlayfieldBounds, Rect, Vec2};
    use crate::powerups::{
        DEFAULT_POWERUP_FALL_SPEED, DEFAULT_POWERUP_HEIGHT, DEFAULT_POWERUP_WIDTH, FallingPowerUp,
        PowerUpKind,
    };
    use crate::render::{
        DEFAULT_GRID_CELL_HEIGHT, DEFAULT_GRID_CELL_WIDTH, HUD_COMBO_BOX_HEIGHT,
        HUD_COMBO_BOX_WIDTH, HUD_INTEGRITY_ICON_WIDTH, HUD_PROGRESS_BAR_WIDTH,
        OVERLAY_SECTOR_CLEAR_COMPACT_HEIGHT, OVERLAY_SECTOR_CLEAR_PANEL_HEIGHT, OverlayKind,
        OverlayLineRole, OverlayTone, PickupIconKind, PlayfieldGridConfig, brick_crack_segments,
        brick_damage_pips, collect_active_module_entries, compute_hud_layout,
        compute_laser_visual_layout, compute_overlay_layout, compute_paddle_visual_layout,
        compute_playfield_grid, compute_serve_aim_dots, compute_serving_prompt_layout,
        create_virtual_camera, pickup_icon_well,
    };

    #[test]
    fn virtual_camera_maps_canvas_corners_right_side_up_with_letterboxing() {
        // Wider window (pillarbox): 1920x720 -> canvas spans x in [320..1600], NDC x in [-2/3..2/3]
        let wide_vp = VirtualViewport::fit(1920.0, 720.0);
        let wide_cam = create_virtual_camera(&wide_vp);
        let wide_mat = wide_cam.matrix();

        let top_left = wide_mat.transform_point3(vec3(0.0, 0.0, 0.0));
        let bottom_right = wide_mat.transform_point3(vec3(VIRTUAL_WIDTH, VIRTUAL_HEIGHT, 0.0));
        assert!((top_left.x - (-2.0 / 3.0)).abs() < 1e-4);
        assert!((top_left.y - 1.0).abs() < 1e-4, "top edge must map to +1 NDC");
        assert!((bottom_right.x - (2.0 / 3.0)).abs() < 1e-4);
        assert!(
            (bottom_right.y - (-1.0)).abs() < 1e-4,
            "bottom edge must map to -1 NDC"
        );

        // Taller window (letterbox): 1280x1080 -> canvas spans y in [180..900], NDC y in [-2/3..2/3]
        let tall_vp = VirtualViewport::fit(1280.0, 1080.0);
        let tall_cam = create_virtual_camera(&tall_vp);
        let tall_mat = tall_cam.matrix();

        let top_left = tall_mat.transform_point3(vec3(0.0, 0.0, 0.0));
        let bottom_right = tall_mat.transform_point3(vec3(VIRTUAL_WIDTH, VIRTUAL_HEIGHT, 0.0));
        assert!((top_left.x - (-1.0)).abs() < 1e-4);
        assert!((top_left.y - (2.0 / 3.0)).abs() < 1e-4);
        assert!((bottom_right.x - 1.0).abs() < 1e-4);
        assert!((bottom_right.y - (-2.0 / 3.0)).abs() < 1e-4);
    }

    #[test]
    fn playfield_grid_is_symmetric_strictly_interior_and_aligns_with_running_bond_bricks() {
        let pf = PlayfieldBounds::default_virtual();
        let area = pf.area;
        let cfg = PlayfieldGridConfig::default();
        assert!((cfg.cell_width - DEFAULT_GRID_CELL_WIDTH).abs() < 1e-5);
        assert!((cfg.cell_height - DEFAULT_GRID_CELL_HEIGHT).abs() < 1e-5);

        let grid = compute_playfield_grid(area, cfg);
        assert!(!grid.vertical.is_empty());
        assert!(!grid.horizontal.is_empty());

        // All vertical lines strictly inside playfield, sorted ascending, symmetric around center X.
        let center_x = area.center().x;
        for pair in grid.vertical.windows(2) {
            assert!(pair[0].coord < pair[1].coord);
        }
        for line in &grid.vertical {
            assert!(line.coord > area.left() && line.coord < area.right());
        }
        let n = grid.vertical.len();
        for i in 0..n {
            let left_dist = (center_x - grid.vertical[i].coord).abs();
            let right_dist = (grid.vertical[n - 1 - i].coord - center_x).abs();
            assert!((left_dist - right_dist).abs() < 1e-4);
            assert_eq!(grid.vertical[i].is_major, grid.vertical[n - 1 - i].is_major);
        }

        // Every even-row brick center in the default running-bond wall aligns with a vertical grid line.
        let state = GameState::new();
        for brick in state.bricks.iter().take(11) {
            let bx = brick.bounds.center().x;
            assert!(
                grid.vertical.iter().any(|l| (l.coord - bx).abs() < 1e-3),
                "brick center {bx} should align with a playfield grid column"
            );
        }

        // All horizontal lines strictly inside playfield and ascending.
        for pair in grid.horizontal.windows(2) {
            assert!(pair[0].coord < pair[1].coord);
        }
        for line in &grid.horizontal {
            assert!(line.coord > area.top() && line.coord < area.bottom());
        }

        // Degenerate or non-finite inputs safely produce empty grids.
        assert!(
            compute_playfield_grid(Rect::new(0.0, 0.0, 0.0, 100.0), cfg)
                .vertical
                .is_empty()
        );
        assert!(
            compute_playfield_grid(
                area,
                PlayfieldGridConfig {
                    cell_width: -10.0,
                    cell_height: f32::NAN,
                    major_interval: 4,
                },
            )
            .horizontal
            .is_empty()
        );
    }

    #[test]
    fn brick_crack_segments_and_damage_pips_stay_bounded_on_full_and_half_bricks() {
        let full_rect = Rect::new(180.0, 108.0, 80.0, 34.0);
        let half_rect = Rect::new(180.0, 146.0, 38.0, 34.0);

        for rect in [full_rect, half_rect] {
            assert!(brick_crack_segments(rect, 0).is_empty());

            let cracked = brick_crack_segments(rect, 1);
            assert_eq!(cracked.len(), 4);
            let heavy = brick_crack_segments(rect, 2);
            assert_eq!(heavy.len(), 7);

            for (a, b) in heavy {
                for pt in [a, b] {
                    assert!(pt.x >= rect.left() && pt.x <= rect.right());
                    assert!(pt.y >= rect.top() && pt.y <= rect.bottom());
                }
            }

            // Intact, 1-HP, and indestructible bricks do not display damage pips.
            let intact_stone = Brick::new(BrickKind::ReinforcedStone, rect);
            assert!(brick_damage_pips(&intact_stone).is_none());
            let terracotta = Brick::new(BrickKind::Terracotta, rect);
            assert!(brick_damage_pips(&terracotta).is_none());
            let grate = Brick::new(BrickKind::SteelGrate, rect);
            assert!(brick_damage_pips(&grate).is_none());

            // Damaged RivetedMetal displays 3 pips with accurate remaining count inside bounds.
            let mut metal = Brick::new(BrickKind::RivetedMetal, rect);
            metal.hit();
            let pips_2 = brick_damage_pips(&metal).expect("cracked metal should show damage pips");
            assert_eq!(pips_2.total, 3);
            assert_eq!(pips_2.remaining, 2);
            assert_eq!(pips_2.rects.len(), 3);
            for r in &pips_2.rects {
                assert!(r.left() >= rect.left() && r.right() <= rect.right());
                assert!(r.top() >= rect.top() && r.bottom() <= rect.bottom());
            }

            metal.hit();
            let pips_1 =
                brick_damage_pips(&metal).expect("heavily cracked metal should show 1 remaining pip");
            assert_eq!(pips_1.remaining, 1);

            metal.hit();
            assert!(brick_damage_pips(&metal).is_none());
        }
    }

    #[test]
    fn paddle_visual_layout_contains_details_and_aligns_turrets_with_emitters() {
        let mut state = GameState::new();
        let base_layout = compute_paddle_visual_layout(&state);
        assert!(base_layout.oversized_wings.is_none());
        assert!(base_layout.turrets.is_empty());
        assert!(base_layout.left_coil_bay.is_some());
        assert!(base_layout.right_coil_bay.is_some());
        assert!(base_layout.left_cap.left() >= base_layout.body.left());
        assert!(base_layout.right_cap.right() <= base_layout.body.right());
        assert!(base_layout.center_core.left() >= base_layout.body.left());
        assert!(base_layout.center_core.right() <= base_layout.body.right());

        // Activate OVERSIZED [BEAM] and LASER [EXT] together and verify wing containment & turret alignment.
        state.start_game();
        state.apply_powerup(PowerUpKind::OversizedBeam);
        state.apply_powerup(PowerUpKind::LaserExt);
        state.laser_cooldown = 0.2;

        let mod_layout = compute_paddle_visual_layout(&state);
        let (lw, rw) = mod_layout
            .oversized_wings
            .expect("OVERSIZED [BEAM] should render wing extensions");
        assert!(lw.left() >= mod_layout.body.left() && lw.right() <= mod_layout.body.right());
        assert!(rw.left() >= mod_layout.body.left() && rw.right() <= mod_layout.body.right());
        assert!((lw.width - rw.width).abs() < 1e-4);
        assert!(!mod_layout.laser_ready);

        let emitters = state.laser_emitter_xs();
        assert_eq!(mod_layout.turrets.len(), emitters.len());
        for (turret, emitter_x) in mod_layout.turrets.iter().zip(emitters.iter()) {
            assert!((turret.emitter_x - *emitter_x).abs() < 1e-4);
            assert!((turret.barrel.center().x - *emitter_x).abs() < 1e-4);
            assert!((turret.tip.center().x - *emitter_x).abs() < 1e-4);
            assert!(turret.barrel.bottom() <= mod_layout.body.top() + 1.5);
            assert!(turret.tip.top() < turret.barrel.top());
        }
    }

    #[test]
    fn pickup_icons_map_uniquely_for_all_powerups_and_wells_stay_inside_bounds() {
        let mut seen = Vec::new();
        for kind in PowerUpKind::ALL {
            let icon = PickupIconKind::for_powerup(kind);
            assert!(
                !seen.contains(&icon),
                "each standard arcade power-up must have a unique 2D primitive icon"
            );
            seen.push(icon);

            let pickup = FallingPowerUp::new(
                kind,
                Vec2::new(500.0, 300.0),
                Vec2::new(0.0, DEFAULT_POWERUP_FALL_SPEED),
                Vec2::new(DEFAULT_POWERUP_WIDTH, DEFAULT_POWERUP_HEIGHT),
            );
            let b = pickup.bounds();
            let well = pickup_icon_well(b);
            assert!(well.width > 0.0 && well.height > 0.0);
            assert!(well.left() > b.left() && well.right() < b.right());
            assert!(well.top() > b.top() && well.bottom() < b.bottom());
        }
        assert_eq!(seen.len(), 5);
    }

    #[test]
    fn serve_aim_dots_and_laser_visual_layout_track_physics_direction() {
        let state = GameState::new();
        let ball = state.balls[0];
        assert!(ball.attached_to_paddle);

        let dots = compute_serve_aim_dots(&ball, &state.paddle, &state.ball_physics, 4);
        assert_eq!(dots.len(), 4);
        for pair in dots.windows(2) {
            assert!(pair[1].y < pair[0].y, "serve aim dots must ascend upward from ball");
        }

        let free_ball = Ball::free(Vec2::new(500.0, 400.0), Vec2::new(100.0, -300.0));
        assert!(compute_serve_aim_dots(&free_ball, &state.paddle, &state.ball_physics, 4).is_empty());

        let bolt = LaserBolt {
            bounds: Rect::new(400.0, 300.0, 5.0, 18.0),
            velocity_y: -760.0,
        };
        let laser_vis = compute_laser_visual_layout(&bolt);
        assert!(laser_vis.halo.width > laser_vis.body.width);
        assert!(laser_vis.halo.height > laser_vis.body.height);
        assert!(laser_vis.core.left() >= laser_vis.body.left());
        assert!(laser_vis.core.right() <= laser_vis.body.right());
        assert!(laser_vis.nose_tip[0].y < laser_vis.body.top());
        assert!((laser_vis.nose_tip[0].x - laser_vis.body.center().x).abs() < 1e-4);
    }

    #[test]
    fn hud_layout_stays_within_virtual_canvas_and_clear_of_playfield_walls() {
        let state = GameState::with_high_score(150_000);
        let hud = compute_hud_layout(&state);

        // Top HUD band sits strictly above the playfield top wall.
        assert!(hud.top_band.top() >= 0.0);
        assert!(hud.top_band.bottom() <= state.playfield.top_wall().top());
        assert!(hud.header_divider_y > hud.top_band.top());
        assert!(hud.header_divider_y < hud.top_band.bottom());

        // Top-left score & high-score formatting match Screenshot.jpeg style.
        assert_eq!(hud.score.score_label, "SCORE //");
        assert_eq!(hud.score.score_value, "000,000");
        assert_eq!(hud.score.high_score_label, "HIGH SCORE //");
        assert_eq!(hud.score.high_score_value, "150,000");
        assert!(!hud.score.is_new_high_score);

        // Top-center sector header and centered progress bar track stay inside top band.
        assert_eq!(hud.sector.header_text, "SECTOR 03-B // BRICK FABRICATION");
        assert_eq!(hud.sector.percentage_text, "0%");
        assert!((hud.sector.track_rect.width - HUD_PROGRESS_BAR_WIDTH).abs() < 1e-4);
        assert!((hud.sector.track_rect.center().x - VIRTUAL_WIDTH * 0.5).abs() < 1e-4);
        assert!(hud.sector.track_rect.top() >= hud.header_divider_y);
        assert!(hud.sector.track_rect.bottom() <= hud.top_band.bottom());
        assert_eq!(hud.sector.fill_rect.width, 0.0);
        assert_eq!(hud.sector.marker_x, None);

        // Top-right System Integrity shows 3 active triangular slots inside the top row.
        assert_eq!(hud.integrity.label, "SYSTEM INTEGRITY //");
        assert_eq!(hud.integrity.status, IntegrityStatus::Nominal);
        assert_eq!(hud.integrity.slots.len(), 3);
        assert!(hud.integrity.slots.iter().all(|s| s.active));
        assert!(hud.integrity.icons_bounds.right() < VIRTUAL_WIDTH);
        assert!(hud.integrity.icons_bounds.bottom() <= hud.header_divider_y);
        for slot in &hud.integrity.slots {
            assert!((slot.bounds.width - HUD_INTEGRITY_ICON_WIDTH).abs() < 1e-4);
            for pt in slot.inner_triangle {
                assert!(pt.x > slot.bounds.left() && pt.x < slot.bounds.right());
                assert!(pt.y > slot.bounds.top() && pt.y < slot.bounds.bottom());
            }
        }

        // Right-margin Combo box sits strictly in the right gutter outside the right wall.
        assert!((hud.combo.box_rect.width - HUD_COMBO_BOX_WIDTH).abs() < 1e-4);
        assert!((hud.combo.box_rect.height - HUD_COMBO_BOX_HEIGHT).abs() < 1e-4);
        assert!(hud.combo.box_rect.left() > state.playfield.right_wall().right());
        assert!(hud.combo.box_rect.right() < VIRTUAL_WIDTH);
        assert!(hud.combo.box_rect.top() > hud.top_band.bottom());
        assert_eq!(hud.combo.label, "COMBO");
        assert_eq!(hud.combo.value_text, "x1");
        assert!(!hud.combo.is_active);
        assert!(hud.combo.boost_badge.is_none());

        // Bottom-right Active Modules bar sits below the paddle and inside virtual height.
        assert_eq!(hud.modules.full_text, "MODULES: NONE");
        assert!(hud.modules.entries.is_empty());
        assert!(hud.modules.bar_y > state.paddle.bounds.bottom());
        assert!(hud.modules.bar_y + hud.modules.bar_height <= VIRTUAL_HEIGHT);
        assert!(hud.modules.anchor_right_x < VIRTUAL_WIDTH);
    }

    #[test]
    fn hud_sector_progress_tracks_partial_completion_marker_cycle_and_full_clear() {
        let mut state = GameState::new();
        state.campaign_cycle = 2;

        // Destroy half of the destructible bricks and verify partial fill + leading-edge marker.
        let destructible_indices: Vec<usize> = state
            .bricks
            .iter()
            .enumerate()
            .filter(|(_, b)| b.kind.is_destructible())
            .map(|(i, _)| i)
            .collect();
        let half = destructible_indices.len() / 2;
        for &idx in &destructible_indices[..half] {
            state.bricks[idx].hp = 0;
        }

        let partial = compute_hud_layout(&state);
        assert_eq!(
            partial.sector.header_text,
            "SECTOR 03-B // BRICK FABRICATION [CYCLE 2]"
        );
        assert!(partial.sector.ratio > 0.0 && partial.sector.ratio < 1.0);
        assert!(partial.sector.fill_rect.width > 0.0);
        assert!(partial.sector.fill_rect.width < partial.sector.track_rect.width);
        let marker_x = partial
            .sector
            .marker_x
            .expect("partial progress must place a vertical leading-edge marker");
        assert!((marker_x - partial.sector.fill_rect.right()).abs() < 1e-4);
        assert!(marker_x > partial.sector.track_rect.left());
        assert!(marker_x < partial.sector.track_rect.right());

        // Destroy all remaining destructible bricks -> 100%, full fill, no intermediate marker.
        for &idx in &destructible_indices[half..] {
            state.bricks[idx].hp = 0;
        }
        let cleared = compute_hud_layout(&state);
        assert_eq!(cleared.sector.percentage_text, "100%");
        assert!((cleared.sector.fill_rect.width - cleared.sector.track_rect.width).abs() < 1e-4);
        assert_eq!(cleared.sector.marker_x, None);
    }

    #[test]
    fn hud_integrity_combo_boost_and_active_modules_reflect_live_gameplay_state() {
        let mut state = GameState::with_high_score(150_000);
        state.start_game();

        // Build a 6-hit combo streak (COMBO x6) and push score above 42,850 style formatting.
        for _ in 0..6 {
            state.score.record_brick_hit(BrickKind::RivetedMetal, true);
        }
        assert_eq!(state.score.combo_multiplier, 6);

        // Activate OVERSIZED [BEAM] first, then LASER [EXT], then BonusScore -> verify canonical
        // Screenshot.jpeg order (LASER [EXT] | OVERSIZED [BEAM] | BONUS [x2]) and BOOST badge.
        state.apply_powerup(PowerUpKind::OversizedBeam);
        state.apply_powerup(PowerUpKind::LaserExt);
        state.apply_powerup(PowerUpKind::BonusScore);

        // Drop System Integrity to 1 life (Critical status).
        state.integrity = 1;

        let hud = compute_hud_layout(&state);
        assert_eq!(hud.integrity.status, IntegrityStatus::Critical);
        assert_eq!(hud.integrity.slots.len(), 3);
        assert!(hud.integrity.slots[0].active);
        assert!(!hud.integrity.slots[1].active);
        assert!(!hud.integrity.slots[2].active);

        assert!(hud.combo.is_active);
        assert_eq!(hud.combo.value_text, "x6");
        for pt in hud.combo.top_left_chamfer.into_iter().chain(hud.combo.bottom_right_chamfer) {
            assert!(pt.x >= hud.combo.box_rect.left() && pt.x <= hud.combo.box_rect.right());
            assert!(pt.y >= hud.combo.box_rect.top() && pt.y <= hud.combo.box_rect.bottom());
        }
        let boost = hud
            .combo
            .boost_badge
            .as_ref()
            .expect("BonusScore should display a BOOST badge beneath the Combo box");
        assert_eq!(boost.text, "BOOST x2");
        assert!(boost.rect.top() > hud.combo.box_rect.bottom());
        assert!((boost.rect.left() - hud.combo.box_rect.left()).abs() < 1e-4);
        assert!(boost.remaining_ratio > 0.0 && boost.remaining_ratio <= 1.0);

        let entries = collect_active_module_entries(&state);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].kind, PowerUpKind::LaserExt);
        assert_eq!(entries[0].label, "LASER [EXT]");
        assert_eq!(entries[1].kind, PowerUpKind::OversizedBeam);
        assert_eq!(entries[1].label, "OVERSIZED [BEAM]");
        assert_eq!(entries[2].kind, PowerUpKind::BonusScore);
        assert_eq!(entries[2].label, "BONUS [x2]");
        assert!(hud.modules.full_text.starts_with("MODULES: LASER [EXT] ("));
        assert!(hud.modules.full_text.contains(" | OVERSIZED [BEAM] ("));
        assert!(hud.modules.full_text.contains(" | BONUS [x2] ("));

        // Verify low-time warning triggers when a module drops to <= 3 seconds.
        if let Some(m) = state
            .active_modules
            .modules
            .iter_mut()
            .find(|m| m.kind == PowerUpKind::LaserExt)
        {
            m.remaining_seconds = 2.2;
        }
        let low_hud = compute_hud_layout(&state);
        assert!(low_hud.modules.entries[0].low_time_warning);
        assert_eq!(low_hud.modules.entries[0].timer_text, "3s");
        assert!(!low_hud.modules.entries[1].low_time_warning);

        // Depleted integrity (0 lives) keeps all slots inactive and switches status to Depleted.
        state.integrity = 0;
        let depleted = compute_hud_layout(&state);
        assert_eq!(depleted.integrity.status, IntegrityStatus::Depleted);
        assert!(depleted.integrity.slots.iter().all(|s| !s.active));
    }

    #[test]
    fn overlay_layout_renders_title_pause_and_serving_prompt_cleanly_inside_playfield() {
        let mut state = GameState::new();
        let area = state.playfield.area;

        // Title phase: Amber modal overlay strictly contained inside playfield area.
        let title_no_hi = compute_overlay_layout(&state).expect("Title should show modal overlay");
        assert_eq!(title_no_hi.kind, OverlayKind::Title);
        assert_eq!(title_no_hi.tone, OverlayTone::Amber);
        assert_eq!(title_no_hi.scrim_rect, area);
        assert!(title_no_hi.panel_rect.left() > area.left());
        assert!(title_no_hi.panel_rect.right() < area.right());
        assert!(title_no_hi.panel_rect.top() > area.top());
        assert!(title_no_hi.panel_rect.bottom() < area.bottom());
        assert!(title_no_hi.header_rect.bottom() < title_no_hi.footer_rect.top());
        for pt in title_no_hi
            .top_left_chamfer
            .into_iter()
            .chain(title_no_hi.bottom_right_chamfer)
        {
            assert!(pt.x >= title_no_hi.panel_rect.left() && pt.x <= title_no_hi.panel_rect.right());
            assert!(pt.y >= title_no_hi.panel_rect.top() && pt.y <= title_no_hi.panel_rect.bottom());
        }
        assert_eq!(title_no_hi.title, "BRICKWALL GAME");
        assert_eq!(title_no_hi.lines[0].text, "SECTOR 03-B // BRICK FABRICATION");
        assert_eq!(title_no_hi.lines[1].text, "HIGH SCORE // 000,000");
        assert_eq!(title_no_hi.lines[1].role, OverlayLineRole::Detail);
        assert_eq!(title_no_hi.lines[2].role, OverlayLineRole::ActionPrompt);
        assert!(title_no_hi.controls_hint.contains("MOUSE"));
        assert!(!title_no_hi.controls_hint.contains("TOUCH"));
        assert!(compute_serving_prompt_layout(&state).is_none());

        // Non-zero persisted high score upgrades the high-score line to Highlight emphasis.
        state.score.apply_loaded_high_score(150_000);
        let title_with_hi = compute_overlay_layout(&state).expect("Title with high score");
        assert_eq!(title_with_hi.lines[1].text, "HIGH SCORE // 150,000");
        assert_eq!(title_with_hi.lines[1].role, OverlayLineRole::Highlight);

        // Serving phase: no modal overlay, lightweight launch pill clears bricks and paddle.
        assert!(state.start_game());
        assert_eq!(state.phase, GamePhase::Serving);
        assert!(compute_overlay_layout(&state).is_none());
        let serve_prompt =
            compute_serving_prompt_layout(&state).expect("Serving should show launch prompt");
        let lowest_brick_bottom = state
            .bricks
            .iter()
            .filter(|b| b.is_alive())
            .map(|b| b.bounds.bottom())
            .fold(area.top(), f32::max);
        assert!(serve_prompt.pill_rect.left() >= area.left());
        assert!(serve_prompt.pill_rect.right() <= area.right());
        assert!(serve_prompt.pill_rect.top() > lowest_brick_bottom);
        assert!(serve_prompt.pill_rect.bottom() < state.paddle.bounds.top());
        assert_eq!(serve_prompt.text, "PRESS SPACE OR CLICK TO LAUNCH");

        // Paused from Serving remembers SERVING status and current progress.
        assert!(state.pause());
        let paused_serving = compute_overlay_layout(&state).expect("Paused should show overlay");
        assert_eq!(paused_serving.kind, OverlayKind::Paused);
        assert_eq!(paused_serving.tone, OverlayTone::Amber);
        assert_eq!(paused_serving.title, "PAUSED");
        assert!(paused_serving.lines[0].text.contains("SECTOR 03-B // SERVING"));
        assert!(paused_serving.lines[0].text.contains("PROGRESS: 0%"));
        assert!(paused_serving.controls_hint.contains("P / ESC: RESUME"));
        assert!(paused_serving.controls_hint.contains("R: RESTART"));
        assert!(paused_serving.controls_hint.contains("BACKSPACE: TITLE"));

        // Resume, launch into Playing (no overlay, no serve prompt), then pause from Playing.
        assert!(state.resume());
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                launch_or_fire: true,
                ..InputState::default()
            },
        );
        assert_eq!(state.phase, GamePhase::Playing);
        assert!(compute_overlay_layout(&state).is_none());
        assert!(compute_serving_prompt_layout(&state).is_none());

        assert!(state.pause());
        let paused_playing = compute_overlay_layout(&state).expect("Paused from Playing");
        assert!(paused_playing.lines[0].text.contains("SECTOR 03-B // PLAYING"));
    }

    #[test]
    fn overlay_layout_handles_sector_clear_auto_advance_manual_cycle_wrap_and_campaign_complete() {
        let mut state = GameState::new();
        state.progression = SectorProgressionConfig {
            auto_advance_delay: Some(2.0),
            loop_catalog: true,
        };
        state.start_game();
        state.phase = GamePhase::Playing;
        for brick in &mut state.bricks {
            if brick.is_destructible() {
                brick.hp = 0;
            }
        }

        // Enter SectorClear on sector 0 with auto-advance enabled.
        state.update(FIXED_TIMESTEP_DT, &InputState::default());
        assert_eq!(state.phase, GamePhase::SectorClear);
        state.update(0.5, &InputState::default());

        let auto_clear =
            compute_overlay_layout(&state).expect("SectorClear should produce modal overlay");
        assert_eq!(auto_clear.kind, OverlayKind::SectorClear);
        assert_eq!(auto_clear.tone, OverlayTone::Amber);
        assert_eq!(auto_clear.kicker, "SECTOR COMPLETE // 100%");
        assert_eq!(auto_clear.title, "SECTOR 03-B CLEARED");
        assert_eq!(auto_clear.lines[0].text, "NEXT: SECTOR 04-A // FOUNDRY KILN");
        assert!((auto_clear.panel_rect.height - OVERLAY_SECTOR_CLEAR_PANEL_HEIGHT).abs() < 1e-4);
        assert!(auto_clear.controls_hint.contains("NEXT SECTOR"));

        let bar = auto_clear
            .progress_bar
            .as_ref()
            .expect("auto-advance mode should include a progress bar");
        assert!((bar.ratio - 0.25).abs() < 1e-3);
        assert!((bar.fill_rect.width - bar.track_rect.width * bar.ratio).abs() < 1e-3);
        assert!(bar.track_rect.left() > auto_clear.panel_rect.left());
        assert!(bar.track_rect.right() < auto_clear.panel_rect.right());
        assert!(bar.track_rect.top() > auto_clear.header_rect.bottom());
        assert!(bar.track_rect.bottom() < auto_clear.footer_rect.top());
        assert_eq!(bar.label.as_deref(), Some("AUTO-ADVANCE IN 1.5S"));

        // Manual-only mode omits the progress bar and uses compact panel height.
        state.progression.auto_advance_delay = None;
        assert!(state.load_sector(3));
        state.phase = GamePhase::Playing;
        for brick in &mut state.bricks {
            if brick.is_destructible() {
                brick.hp = 0;
            }
        }
        state.update(FIXED_TIMESTEP_DT, &InputState::default());
        assert_eq!(state.phase, GamePhase::SectorClear);

        let wrapped_manual =
            compute_overlay_layout(&state).expect("final sector clear with looping enabled");
        assert_eq!(wrapped_manual.kicker, "CYCLE 1 COMPLETE // 100%");
        assert_eq!(wrapped_manual.title, "SECTOR 06-D CLEARED");
        assert_eq!(
            wrapped_manual.lines[0].text,
            "NEXT: SECTOR 03-B // BRICK FABRICATION"
        );
        assert!(wrapped_manual.progress_bar.is_none());
        assert!(
            (wrapped_manual.panel_rect.height - OVERLAY_SECTOR_CLEAR_COMPACT_HEIGHT).abs() < 1e-4
        );

        // Non-looping final sector displays Campaign Complete without a next sector or timer bar.
        state.progression.loop_catalog = false;
        assert!(state.load_sector(3));
        state.phase = GamePhase::Playing;
        for brick in &mut state.bricks {
            if brick.is_destructible() {
                brick.hp = 0;
            }
        }
        state.update(FIXED_TIMESTEP_DT, &InputState::default());
        assert_eq!(state.phase, GamePhase::SectorClear);

        let campaign_done =
            compute_overlay_layout(&state).expect("non-looping final sector clear");
        assert_eq!(campaign_done.kicker, "CAMPAIGN COMPLETE // 100%");
        assert_eq!(campaign_done.lines[0].text, "ALL SECTORS CLEARED");
        assert!(campaign_done.progress_bar.is_none());
        assert!(campaign_done.controls_hint.contains("R: RESTART CAMPAIGN"));
        assert!(!campaign_done.controls_hint.contains("NEXT SECTOR"));
    }

    #[test]
    fn overlay_layout_handles_game_over_lockout_new_high_score_and_small_playfield_clamping() {
        let mut state = GameState::with_high_score(100_000);
        state.start_game();
        state.phase = GamePhase::Playing;
        state.integrity = 1;
        state.sectors_cleared = 2;
        for _ in 0..4 {
            state.score.record_brick_hit(BrickKind::RivetedMetal, true);
        }

        // Lose final life -> GameOver enters accidental-dismissal lockout immediately.
        assert_eq!(state.handle_ball_loss(), BallLossOutcome::GameOver);
        assert_eq!(state.phase, GamePhase::GameOver);

        let locked = compute_overlay_layout(&state).expect("GameOver should show modal overlay");
        assert_eq!(locked.kind, OverlayKind::GameOver);
        assert_eq!(locked.tone, OverlayTone::Danger);
        assert_eq!(locked.kicker, "SYSTEM INTEGRITY DEPLETED");
        assert_eq!(locked.title, "GAME OVER");
        assert!(!locked.launch_restart_ready);
        assert_eq!(locked.lines[2].text, "PRESS R TO RESTART");
        assert_eq!(locked.controls_hint, "R: RESTART   ESC / BACKSPACE: TITLE");
        assert!(locked.lines[1].text.contains("SECTORS CLEARED: 2"));
        assert!(locked.lines[1].text.contains("MAX COMBO: x4"));
        assert!(locked.lines[1].text.contains("SECTOR 03-B"));

        // Advancing past the lockout duration unlocks Space / Click restart messaging.
        state.update(
            DEFAULT_GAME_OVER_RESTART_LOCKOUT_SECONDS + 0.05,
            &InputState::default(),
        );
        let unlocked = compute_overlay_layout(&state).expect("GameOver after lockout");
        assert!(unlocked.launch_restart_ready);
        assert!(unlocked.lines[2].text.contains("SPACE, CLICK, OR R"));
        assert!(unlocked.controls_hint.contains("SPACE / CLICK / R: RESTART"));

        // Setting a new high score highlights the record in the Game Over kicker.
        state.score.score = 150_000;
        state.score.high_score = 150_000;
        let record = compute_overlay_layout(&state).expect("GameOver with new high score");
        assert_eq!(record.kicker, "NEW HIGH SCORE // INTEGRITY DEPLETED");
        assert!(record.lines[0].text.contains("SCORE // 150,000"));
        assert!(record.lines[0].text.contains("HIGH SCORE // 150,000"));

        // Compact custom playfield clamps the panel strictly inside playfield bounds.
        let compact_pf = PlayfieldBounds::new(Rect::new(40.0, 40.0, 300.0, 200.0));
        let mut compact_state = GameState::with_catalog(compact_pf, SectorCatalog::builtin());
        let compact_overlay =
            compute_overlay_layout(&compact_state).expect("compact playfield overlay");
        assert!(compact_overlay.panel_rect.left() >= compact_pf.area.left());
        assert!(compact_overlay.panel_rect.right() <= compact_pf.area.right());
        assert!(compact_overlay.panel_rect.top() >= compact_pf.area.top());
        assert!(compact_overlay.panel_rect.bottom() <= compact_pf.area.bottom());

        // Degenerate playfield bounds safely return None without NaN/panic.
        compact_state.playfield.area = Rect::new(0.0, 0.0, 0.0, 0.0);
        assert!(compute_overlay_layout(&compact_state).is_none());
        compact_state.phase = GamePhase::Serving;
        assert!(compute_serving_prompt_layout(&compact_state).is_none());
    }
}
