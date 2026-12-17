//! Headless unit tests for pure collision physics (decoupled from rendering / Macroquad).
//!
//! Covers circle-vs-AABB geometry, wall reflections, paddle bounce angle mapping,
//! sub-stepped brick anti-tunneling, seam/corner resolution, anti-stuck loop breaking,
//! laser-vs-brick swept collisions, and falling power-up paddle collection.

use brickwall_game::game::{GameState, InputState, LaserBolt, Paddle};
use brickwall_game::levels::{Brick, BrickKind};
use brickwall_game::physics::{
    BallAntiStuckState, BallContactEvent, BallPhysicsConfig, BrickCollider, DEFAULT_BALL_RADIUS,
    DEFAULT_BALL_SPEED, MAX_BALL_SPEED, MAX_BALL_SUBSTEPS, MAX_PADDLE_BOUNCE_ANGLE_DEG,
    MIN_BALL_SPEED, PlayfieldBounds, Rect, Vec2, circle_vs_rect, clamp_ball_speed,
    closest_point_on_rect, compute_ball_substeps, compute_paddle_bounce_velocity,
    enforce_min_vertical_velocity, reflect_off_playfield_walls, reflect_velocity_off_brick,
    resolve_ball_brick_collision, resolve_ball_paddle_collision, step_ball, step_ball_with_bricks,
};
use brickwall_game::powerups::{
    FallingPowerUp, PowerUpDropConfig, PowerUpKind, PowerUpStepOutcome, step_falling_powerup,
    step_lasers_with_bricks,
};

#[test]
fn circle_vs_rect_rejects_invalid_inputs_and_handles_interior_tie_breaking() {
    let valid_rect = Rect::new(100.0, 100.0, 80.0, 40.0);

    // Invalid circle / rect parameters never panic or report false hits.
    assert!(circle_vs_rect(Vec2::new(f32::NAN, 120.0), 10.0, &valid_rect).is_none());
    assert!(circle_vs_rect(Vec2::new(120.0, f32::INFINITY), 10.0, &valid_rect).is_none());
    assert!(circle_vs_rect(Vec2::new(120.0, 120.0), 0.0, &valid_rect).is_none());
    assert!(circle_vs_rect(Vec2::new(120.0, 120.0), -5.0, &valid_rect).is_none());
    assert!(circle_vs_rect(Vec2::new(120.0, 120.0), f32::NAN, &valid_rect).is_none());
    assert!(circle_vs_rect(Vec2::new(120.0, 120.0), 10.0, &Rect::new(0.0, 0.0, 0.0, 20.0)).is_none());
    assert!(circle_vs_rect(Vec2::new(120.0, 120.0), 10.0, &Rect::new(0.0, 0.0, 20.0, -4.0)).is_none());
    assert!(
        circle_vs_rect(Vec2::new(120.0, 120.0), 10.0, &Rect::new(f32::NAN, 0.0, 20.0, 20.0))
            .is_none()
    );

    // Exact tangent contact on each edge is non-penetrating (None).
    assert!(circle_vs_rect(Vec2::new(140.0, 90.0), 10.0, &valid_rect).is_none());
    assert!(circle_vs_rect(Vec2::new(140.0, 150.0), 10.0, &valid_rect).is_none());
    assert!(circle_vs_rect(Vec2::new(90.0, 120.0), 10.0, &valid_rect).is_none());
    assert!(circle_vs_rect(Vec2::new(190.0, 120.0), 10.0, &valid_rect).is_none());

    // Center exactly in the middle of a square prefers top escape (-Y) on tie.
    let square = Rect::new(50.0, 50.0, 40.0, 40.0);
    let center_hit = circle_vs_rect(square.center(), 10.0, &square).expect("center overlap");
    assert_eq!(center_hit.normal, Vec2::new(0.0, -1.0));
    assert!((center_hit.penetration - 30.0).abs() < 1e-4);

    // Center near right edge escapes right (+X).
    let right_interior = circle_vs_rect(Vec2::new(86.0, 70.0), 10.0, &square).expect("right overlap");
    assert_eq!(right_interior.normal, Vec2::new(1.0, 0.0));
    assert!((right_interior.penetration - 14.0).abs() < 1e-4);

    // Closest point clamping works inside, on corners, and outside.
    assert_eq!(closest_point_on_rect(Vec2::new(0.0, 0.0), &square), Vec2::new(50.0, 50.0));
    assert_eq!(closest_point_on_rect(Vec2::new(200.0, 200.0), &square), Vec2::new(90.0, 90.0));
    assert_eq!(closest_point_on_rect(Vec2::new(70.0, 65.0), &square), Vec2::new(70.0, 65.0));
}

#[test]
fn reflect_velocity_off_brick_preserves_speed_and_always_separates() {
    let cfg = BallPhysicsConfig::default();

    // Shallow downward-right approach against left face: reflected velocity separates (-X)
    // and enforces minimum vertical velocity ratio while keeping speed in bounds.
    let shallow_in = Vec2::new(500.0, 10.0);
    let (reflected, adjusted) = reflect_velocity_off_brick(shallow_in, Vec2::new(-1.0, 0.0), &cfg);
    assert!(adjusted, "shallow impact should trigger minimum vertical velocity lift");
    assert!(reflected.dot(Vec2::new(-1.0, 0.0)) >= 0.0, "must separate from left face");
    assert!(reflected.y.abs() / reflected.length() + 1e-4 >= cfg.min_vertical_ratio);
    assert!((reflected.length() - shallow_in.length()).abs() < 1e-2);

    // Already separating velocity is not flipped back into the brick.
    let moving_away = Vec2::new(300.0, -400.0);
    let (sep_vel, _) = reflect_velocity_off_brick(moving_away, Vec2::new(1.0, 0.0), &cfg);
    assert!(sep_vel.x > 0.0, "separating velocity must remain moving away");

    // Zero/degenerate normal falls back cleanly without NaN.
    let (fallback_vel, _) = reflect_velocity_off_brick(Vec2::new(400.0, 0.0), Vec2::ZERO, &cfg);
    assert!(fallback_vel.is_finite());
    assert!(fallback_vel.length() >= MIN_BALL_SPEED - 1e-3);
}

#[test]
fn paddle_bounce_maps_edges_symmetrically_and_separates_ascending_overlap_without_double_bounce() {
    let cfg = BallPhysicsConfig::default();
    let pf = PlayfieldBounds::default_virtual();
    let paddle = Paddle::centered_in(&pf);

    // Upward-moving ball overlapping upper paddle separates cleanly above paddle top without
    // reversing vy downward or reporting a fresh top bounce (`is_top_bounce == false`).
    let upward_pos = Vec2::new(paddle.center_x(), paddle.bounds.top() - 4.0);
    let upward_vel = Vec2::new(100.0, -DEFAULT_BALL_SPEED);
    let (sep_pos, sep_vel, is_top_bounce) = resolve_ball_paddle_collision(
        upward_pos,
        upward_vel,
        DEFAULT_BALL_RADIUS,
        &paddle.bounds,
        &pf,
        &cfg,
    )
    .expect("overlapping ascending ball should depenetrate upward");
    assert!(!is_top_bounce, "ascending overlap must not trigger a double top bounce");
    assert!(sep_vel.y < 0.0, "upward velocity must stay upward");
    assert!((sep_pos.y - (paddle.bounds.top() - DEFAULT_BALL_RADIUS)).abs() < 1e-4);

    // Extreme left (-1.0) and right (+1.0) hits produce symmetric ±MAX_PADDLE_BOUNCE_ANGLE_DEG trajectories.
    let speed = 540.0;
    let left_vel = compute_paddle_bounce_velocity(-1.0, speed, &cfg);
    let right_vel = compute_paddle_bounce_velocity(1.0, speed, &cfg);
    assert!(left_vel.y < 0.0 && right_vel.y < 0.0);
    assert!((left_vel.x + right_vel.x).abs() < 1e-3, "left/right angles must be mirror symmetric");
    assert!((left_vel.y - right_vel.y).abs() < 1e-3);

    let max_rad = MAX_PADDLE_BOUNCE_ANGLE_DEG.to_radians();
    let expected_x = speed * max_rad.sin();
    let expected_y = -speed * max_rad.cos();
    assert!((right_vel.x - expected_x).abs() < 1e-2);
    assert!((right_vel.y - expected_y).abs() < 1e-2);

    // Center hit (0.0) launches straight upward with preserved speed.
    let center_vel = compute_paddle_bounce_velocity(0.0, speed, &cfg);
    assert!(center_vel.x.abs() < 1e-4);
    assert!((center_vel.y + speed).abs() < 1e-3);
}

#[test]
fn high_speed_substepped_ball_never_tunnels_through_wafer_thin_brick() {
    let cfg = BallPhysicsConfig {
        max_speed: 2000.0,
        ..BallPhysicsConfig::default()
    };
    let pf = PlayfieldBounds::default_virtual();
    let paddle = Paddle::centered_in(&pf);
    let radius = DEFAULT_BALL_RADIUS;

    // A wafer-thin 2-unit tall terracotta brick across the ball's vertical path.
    let thin_brick_y = pf.top() + 180.0;
    let mut bricks = vec![Brick::new(
        BrickKind::Terracotta,
        Rect::new(pf.left() + 80.0, thin_brick_y, 260.0, 2.0),
    )];

    // Ball starts 40 units below moving upward at 1800 u/s for a large 0.1s dt (180 units displacement!).
    let mut pos = Vec2::new(pf.left() + 210.0, thin_brick_y + 40.0);
    let mut vel = Vec2::new(120.0, -1800.0);
    let mut anti_stuck = BallAntiStuckState::default();

    let substeps = compute_ball_substeps(vel.length(), 0.1, radius);
    assert!(substeps > 10 && substeps <= MAX_BALL_SUBSTEPS);

    let events = step_ball_with_bricks(
        &mut pos,
        &mut vel,
        radius,
        &mut anti_stuck,
        0.1,
        &pf,
        &paddle.bounds,
        &mut bricks,
        &cfg,
    );

    assert_eq!(events.brick_hits.len(), 1, "ball must impact thin brick instead of tunneling");
    assert!(events.brick_hits[0].destroyed);
    assert!(!bricks[0].is_solid(), "destroyed brick immediately becomes non-solid");
    assert!(vel.y > 0.0, "ball must rebound downward after hitting brick bottom face");
    assert!(pos.y > thin_brick_y, "ball must remain below the thin brick after rebound");
}

#[test]
fn multi_brick_chain_and_non_solid_skip_in_single_step() {
    let cfg = BallPhysicsConfig::default();
    let pf = PlayfieldBounds::default_virtual();
    let paddle = Paddle::centered_in(&pf);
    let radius = 10.0;

    // Put a dead (0 HP) brick right in front of a live reinforced stone brick.
    let mut dead_brick = Brick::new(BrickKind::Terracotta, Rect::new(400.0, 260.0, 80.0, 30.0));
    dead_brick.hp = 0;
    let live_stone = Brick::new(BrickKind::ReinforcedStone, Rect::new(400.0, 220.0, 80.0, 30.0));
    let mut bricks = vec![dead_brick, live_stone];

    let mut pos = Vec2::new(440.0, 295.0);
    let mut vel = Vec2::new(40.0, -520.0);
    let mut anti_stuck = BallAntiStuckState::default();

    let events = step_ball_with_bricks(
        &mut pos,
        &mut vel,
        radius,
        &mut anti_stuck,
        0.12,
        &pf,
        &paddle.bounds,
        &mut bricks,
        &cfg,
    );

    assert_eq!(events.brick_hits.len(), 1);
    assert_eq!(events.brick_hits[0].brick_index, 1, "must pass straight through dead brick 0");
    assert!(!events.brick_hits[0].destroyed, "2-HP stone brick survives first hit");
    assert_eq!(bricks[1].hp, 1);
    assert!(vel.y > 0.0);
    assert_eq!(
        events.contact_sequence,
        vec![BallContactEvent::Brick {
            brick_index: 1,
            destroyed: false,
        }]
    );
}

#[test]
fn resolve_ball_brick_collision_prioritizes_deepest_penetration_and_guards_invalid_inputs() {
    let cfg = BallPhysicsConfig::default();
    let mut empty: Vec<Brick> = Vec::new();
    assert!(resolve_ball_brick_collision(Vec2::new(100.0, 100.0), Vec2::new(0.0, -400.0), 10.0, &mut empty, &cfg).is_none());

    // Two adjacent bricks with a vertical mortar seam at x = 300.
    // Ball overlaps left brick deeply on its bottom face and barely clips right brick's corner.
    let mut bricks = vec![
        Brick::new(BrickKind::Terracotta, Rect::new(220.0, 200.0, 80.0, 30.0)),
        Brick::new(BrickKind::Terracotta, Rect::new(300.0, 200.0, 80.0, 30.0)),
    ];

    let res = resolve_ball_brick_collision(
        Vec2::new(297.0, 236.0),
        Vec2::new(0.0, -480.0),
        10.0,
        &mut bricks,
        &cfg,
    )
    .expect("should hit primary brick");

    assert_eq!(res.event.brick_index, 0, "deepest overlapped brick must win");
    assert!(res.event.destroyed);
    assert!(!bricks[0].is_solid());
    assert!(bricks[1].is_solid(), "neighbor brick must not take double damage on seam hit");
    assert!(res.velocity.y > 0.0);

    // Invalid radius / NaN position returns None safely.
    assert!(
        resolve_ball_brick_collision(Vec2::new(f32::NAN, 236.0), Vec2::new(0.0, -480.0), 10.0, &mut bricks, &cfg)
            .is_none()
    );
    assert!(
        resolve_ball_brick_collision(Vec2::new(340.0, 236.0), Vec2::new(0.0, -480.0), 0.0, &mut bricks, &cfg)
            .is_none()
    );
}

#[test]
fn wall_corner_reflection_and_bottom_miss_zone_detection() {
    let cfg = BallPhysicsConfig::default();
    let pf = PlayfieldBounds::default_virtual();
    let radius = DEFAULT_BALL_RADIUS;

    // Simultaneous top-left corner penetration reflects both X and Y inward.
    let corner_pos = Vec2::new(pf.left() + 2.0, pf.top() + 2.0);
    let corner_vel = Vec2::new(-320.0, -360.0);
    let (clamped_pos, reflected_vel, contact, _adjusted) =
        reflect_off_playfield_walls(corner_pos, corner_vel, radius, &pf, &cfg);

    assert!(contact.hit_left.is_some());
    assert!(contact.hit_top.is_some());
    assert!(contact.hit_right.is_none());
    assert!(!contact.entered_miss_zone);
    assert!((clamped_pos.x - (pf.left() + radius)).abs() < 1e-4);
    assert!((clamped_pos.y - (pf.top() + radius)).abs() < 1e-4);
    assert!(reflected_vel.x > 0.0 && reflected_vel.y > 0.0);

    // Ball stepping below miss zone sets missed_bottom and halts further substeps.
    let paddle = Paddle::centered_in(&pf);
    let mut pos = Vec2::new(pf.left() + 80.0, pf.bottom() - 5.0);
    let mut vel = Vec2::new(0.0, 500.0);
    let mut anti_stuck = BallAntiStuckState::default();
    let ev = step_ball(
        &mut pos,
        &mut vel,
        radius,
        &mut anti_stuck,
        0.25,
        &pf,
        &paddle.bounds,
        &cfg,
    );
    assert!(ev.entered_miss_zone, "ball passing bottom miss line must register entered_miss_zone");
}

#[test]
fn speed_clamping_and_min_vertical_guard_handle_degenerate_and_extreme_velocities() {
    let cfg = BallPhysicsConfig::default();

    // Zero, NaN, and infinite velocities recover cleanly to finite valid speeds.
    for bad in [
        Vec2::ZERO,
        Vec2::new(f32::NAN, 100.0),
        Vec2::new(f32::INFINITY, -100.0),
    ] {
        let clamped = clamp_ball_speed(bad, &cfg);
        assert!(clamped.is_finite());
        assert!(clamped.length() >= MIN_BALL_SPEED - 1e-2);
        assert!(clamped.length() <= MAX_BALL_SPEED + 1e-2);
    }

    // Sub-minimum and super-maximum speeds clamp strictly into [MIN_BALL_SPEED, MAX_BALL_SPEED].
    let slow = clamp_ball_speed(Vec2::new(30.0, 40.0), &cfg);
    assert!((slow.length() - MIN_BALL_SPEED).abs() < 1e-2);

    let fast = clamp_ball_speed(Vec2::new(3000.0, -4000.0), &cfg);
    assert!((fast.length() - MAX_BALL_SPEED).abs() < 1e-2);

    // Purely horizontal velocity gets lifted vertically while keeping X sign.
    let (lifted, adjusted) = enforce_min_vertical_velocity(Vec2::new(-500.0, 0.0), &cfg);
    assert!(adjusted);
    assert!(lifted.x < 0.0);
    assert!(lifted.y.abs() / lifted.length() + 1e-4 >= cfg.min_vertical_ratio);
}

#[test]
fn laser_bolts_stop_on_steel_grates_damage_multi_hp_bricks_and_respect_playfield_ceiling() {
    let pf = PlayfieldBounds::default_virtual();

    // Place a SteelGrate below a Terracotta brick in the same column, plus a RivetedMetal brick in another column.
    let mut bricks = vec![
        Brick::new(BrickKind::SteelGrate, Rect::new(300.0, 260.0, 80.0, 24.0)),
        Brick::new(BrickKind::Terracotta, Rect::new(300.0, 200.0, 80.0, 24.0)),
        Brick::new(BrickKind::RivetedMetal, Rect::new(500.0, 260.0, 80.0, 24.0)),
    ];

    let mut lasers = vec![
        // Column 1: hits SteelGrate first — must be consumed and NOT penetrate to Terracotta behind it!
        LaserBolt {
            bounds: Rect::new(337.5, 311.0, 5.0, 18.0),
            velocity_y: -900.0,
        },
        // Column 2: hits 3-HP RivetedMetal — damages it to 2 HP and consumes bolt.
        LaserBolt {
            bounds: Rect::new(537.5, 311.0, 5.0, 18.0),
            velocity_y: -900.0,
        },
        // Column 3: flies straight past top wall and despawns cleanly.
        LaserBolt {
            bounds: Rect::new(737.5, pf.top() + 6.0, 5.0, 18.0),
            velocity_y: -900.0,
        },
    ];

    let events = step_lasers_with_bricks(&mut lasers, 0.15, &pf, &mut bricks);
    assert!(lasers.is_empty(), "all 3 bolts should be consumed by bricks or top ceiling");
    assert_eq!(events.wall_despawns, 1);
    assert_eq!(events.brick_hits.len(), 2);

    // SteelGrate deflected without damage and shielded the Terracotta brick behind it.
    assert!(bricks[0].is_alive());
    assert_eq!(bricks[1].hp, 1, "Terracotta shielded by SteelGrate must stay intact");
    assert_eq!(bricks[2].hp, 2, "RivetedMetal should take exactly 1 damage from laser bolt");
}

#[test]
fn falling_powerup_swept_collision_catches_high_speed_drop_across_thin_paddle() {
    let pf = PlayfieldBounds::default_virtual();
    let paddle = Paddle::centered_in(&pf);
    let drop_cfg = PowerUpDropConfig {
        fall_speed: 600.0,
        gravity: 0.0,
        max_fall_speed: 1200.0,
        ..PowerUpDropConfig::default()
    };

    // Power-up starts cleanly above paddle and travels far past paddle bottom in one step.
    let mut pickup = FallingPowerUp::new(
        PowerUpKind::OversizedBeam,
        Vec2::new(paddle.center_x(), paddle.bounds.top() - 30.0),
        Vec2::new(0.0, 1000.0),
        Vec2::new(28.0, 20.0),
    );

    let outcome = step_falling_powerup(&mut pickup, 0.12, &pf, &paddle.bounds, &drop_cfg);
    assert!(
        matches!(outcome, PowerUpStepOutcome::Collected(c) if c.kind == PowerUpKind::OversizedBeam),
        "swept AABB check must collect fast-falling pickup instead of tunneling past paddle"
    );

    // Power-up falling far away from paddle passes into bottom miss zone and despawns.
    let mut missed = FallingPowerUp::new(
        PowerUpKind::BonusScore,
        Vec2::new(pf.left() + 20.0, pf.bottom() - 5.0),
        Vec2::new(0.0, 400.0),
        Vec2::new(28.0, 20.0),
    );
    let miss_outcome = step_falling_powerup(&mut missed, 0.2, &pf, &paddle.bounds, &drop_cfg);
    assert_eq!(miss_outcome, PowerUpStepOutcome::Missed);
}

#[test]
fn game_state_collision_keeps_ball_in_playfield_over_long_headless_simulation() {
    let mut state = GameState::new();
    // Start game and launch ball.
    state.update(1.0 / 60.0, &InputState { launch_or_fire: true, ..InputState::default() });
    state.update(1.0 / 60.0, &InputState { launch_or_fire: true, ..InputState::default() });

    // Run 300 fixed steps tracking the primary ball with the paddle so it bounces around bricks/walls.
    for _ in 0..300 {
        let target_x = state.balls.first().map(|b| b.position.x);
        let input = InputState {
            pointer_x: target_x,
            launch_or_fire: state.phase == brickwall_game::game::GamePhase::Serving,
            ..InputState::default()
        };
        state.update(1.0 / 60.0, &input);

        for ball in &state.balls {
            assert!(ball.position.is_finite() && ball.velocity.is_finite());
            assert!(ball.position.x >= state.playfield.left() + ball.radius - 1e-2);
            assert!(ball.position.x <= state.playfield.right() - ball.radius + 1e-2);
            assert!(ball.position.y >= state.playfield.top() + ball.radius - 1e-2);
            if !ball.attached_to_paddle {
                let speed = ball.velocity.length();
                assert!((MIN_BALL_SPEED - 1.0..=MAX_BALL_SPEED + 1.0).contains(&speed));
            }
        }
    }
    assert!(
        state.score.score > 0,
        "headless simulation with paddle tracking should break bricks and score points"
    );
}

#[test]
fn rect_collider_trait_rejects_degenerate_and_non_finite_rects() {
    let valid = Rect::new(10.0, 20.0, 50.0, 25.0);
    assert!(valid.is_solid());
    assert_eq!(valid.collider_bounds(), valid);

    for bad in [
        Rect::new(0.0, 0.0, 0.0, 10.0),
        Rect::new(0.0, 0.0, 10.0, -1.0),
        Rect::new(f32::NAN, 0.0, 10.0, 10.0),
        Rect::new(0.0, f32::INFINITY, 10.0, 10.0),
    ] {
        assert!(!bad.is_solid());
    }
}
