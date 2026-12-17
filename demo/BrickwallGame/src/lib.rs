//! Brickwall Game core library.
//!
//! Pure game logic modules (`game`, `physics`, `levels`, `powerups`) are decoupled
//! from Macroquad rendering (`render`) so simulation logic can be tested headlessly.

pub mod game;
pub mod levels;
pub mod physics;
pub mod powerups;
pub mod render;

#[cfg(test)]
mod tests {
    use macroquad::camera::Camera;
    use macroquad::prelude::vec3;

    use crate::game::{
        Ball, FIXED_TIMESTEP_DT, FixedTimestep, GamePhase, GameState, INITIAL_INTEGRITY,
        InputLatch, InputState, Paddle, VIRTUAL_ASPECT_RATIO, VIRTUAL_HEIGHT, VIRTUAL_WIDTH,
        VirtualViewport,
    };
    use crate::levels::{Brick, BrickKind, SectorProgress};
    use crate::physics::{
        ANTI_STUCK_HORIZONTAL_NUDGE_RATIO, BallAntiStuckState, BallPhysicsConfig,
        DEFAULT_BALL_SPEED, DEFAULT_SERVE_ANGLE_DEG, MAX_BALL_SPEED,
        MAX_CONSECUTIVE_VERTICAL_BOUNCES, MAX_CONSECUTIVE_WALL_BOUNCES,
        MAX_PADDLE_BOUNCE_ANGLE_DEG, MIN_BALL_SPEED, MIN_VERTICAL_SPEED_RATIO, PlayfieldBounds,
        PlayfieldWall, Rect, Vec2, circle_vs_rect, clamp_ball_speed,
        compute_paddle_bounce_velocity, compute_serve_velocity, enforce_min_vertical_velocity,
        reflect_off_playfield_walls, resolve_ball_paddle_collision, step_ball,
    };
    use crate::powerups::PowerUpKind;
    use crate::render::create_virtual_camera;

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

        // Frame 1 (0 steps executed): user presses launch/pause and moves pointer.
        latch.push_frame_input(InputState {
            move_left: true,
            move_right: false,
            pointer_x: Some(512.0),
            launch_or_fire: true,
            pause_pressed: true,
        });

        // Frame 2 (before step runs): keys released, pointer stationary.
        latch.push_frame_input(InputState {
            move_left: true,
            move_right: false,
            pointer_x: None,
            launch_or_fire: false,
            pause_pressed: false,
        });

        // Wait — keyboard move_left cleared pointer_x; let's check both behaviors explicitly:
        // Edge presses MUST still be latched for step 1!
        let step1 = latch.take_step_input();
        assert!(step1.move_left);
        assert!(step1.launch_or_fire);
        assert!(step1.pause_pressed);
        assert_eq!(step1.pointer_x, None);

        // Step 2 in the same multi-step catch-up frame: continuous input persists, edges do not.
        let step2 = latch.take_step_input();
        assert!(step2.move_left);
        assert!(!step2.launch_or_fire);
        assert!(!step2.pause_pressed);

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
}
