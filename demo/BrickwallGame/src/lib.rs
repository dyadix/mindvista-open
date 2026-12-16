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
        FIXED_TIMESTEP_DT, FixedTimestep, GamePhase, GameState, INITIAL_INTEGRITY, InputLatch,
        InputState, VIRTUAL_ASPECT_RATIO, VIRTUAL_HEIGHT, VIRTUAL_WIDTH, VirtualViewport,
    };
    use crate::levels::{Brick, BrickKind, SectorProgress};
    use crate::physics::{Rect, Vec2};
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
}
