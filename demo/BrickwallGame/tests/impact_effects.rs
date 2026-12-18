//! Headless unit and integration tests for particle effects and impact feedback:
//! - Brick debris chunks, radial sparks, 4-point star sparkles, and impact flashes
//! - Ball glow trails (single ball, bounce vertices, multi-ball, and despawn fade-out)
//! - Floating score popups (`+200`, `+500`, `+1,500`), `IMPACT // CRUSH` banners, and module tags
//! - Subtle trauma-based screen shake bounds, decay, and pause/reset semantics
//!
//! Runs with `--no-default-features` completely decoupled from Macroquad.

use brickwall_game::game::{
    BALL_TRAIL_MAX_AGE, Ball, CRUSH_CALLOUT_COOLDOWN_SECONDS, CRUSH_COMBO_THRESHOLD,
    DEFAULT_SHAKE_MAX_OFFSET_X, DEFAULT_SHAKE_MAX_OFFSET_Y, FIXED_TIMESTEP_DT, GamePhase,
    GameState, ImpactEffects, InputState, MAX_DEBRIS_PARTICLES, MAX_FLOATING_POPUPS,
    MAX_IMPACT_FLASHES, MAX_SPARK_PARTICLES, PopupKind, ScoreAward, ScreenShake, SparkKind,
    clamp_popup_x, format_popup_points,
};
use brickwall_game::levels::{Brick, BrickKind};
use brickwall_game::physics::{PlayfieldBounds, Rect, Vec2};
use brickwall_game::powerups::PowerUpKind;

#[test]
fn format_popup_points_and_clamp_popup_x_handle_standard_and_edge_values() {
    assert_eq!(format_popup_points(100), "+100");
    assert_eq!(format_popup_points(200), "+200");
    assert_eq!(format_popup_points(500), "+500");
    assert_eq!(format_popup_points(1_250), "+1,250");
    assert_eq!(format_popup_points(12_000), "+12,000");

    let pf = PlayfieldBounds::default_virtual();
    assert!((clamp_popup_x(pf.left() - 200.0, &pf, 44.0) - (pf.left() + 44.0)).abs() < 1e-4);
    assert!((clamp_popup_x(pf.right() + 200.0, &pf, 44.0) - (pf.right() - 44.0)).abs() < 1e-4);
    assert!((clamp_popup_x(f32::NAN, &pf, 44.0) - pf.area.center().x).abs() < 1e-4);
}

#[test]
fn brick_destruction_emits_debris_sparks_stars_flash_score_popup_and_crush_callout() {
    let pf = PlayfieldBounds::default_virtual();
    let mut fx = ImpactEffects::new();
    let brick_rect = Rect::new(400.0, 220.0, 84.0, 28.0);

    // Destroying a ReinforcedStone brick (200 pts) at combo x1 emits debris, starburst sparks,
    // 4-point star sparkles, a "+200" popup, and subtle screen shake without IMPACT // CRUSH yet.
    fx.on_brick_impact(
        BrickKind::ReinforcedStone,
        brick_rect,
        Vec2::new(442.0, 248.0),
        Vec2::new(0.0, 1.0),
        true,
        ScoreAward {
            base_points: 200,
            multiplier: 1,
            awarded_points: 200,
            consecutive_hits: 1,
            new_high_score: false,
        },
        1,
        &pf,
        false,
        false,
    );

    assert_eq!(fx.debris.len(), 10);
    assert!(fx.sparks.iter().any(|s| s.kind == SparkKind::Streak));
    assert!(fx.sparks.iter().any(|s| s.kind == SparkKind::Star));
    assert!(fx.sparks.iter().any(|s| s.kind == SparkKind::Ember));
    assert_eq!(fx.flashes.len(), 1);
    assert_eq!(fx.popups.len(), 1);
    assert_eq!(fx.popups[0].kind, PopupKind::Score);
    assert_eq!(fx.popups[0].primary_text, "+200");
    assert!(fx.shake.is_active());

    // Destroying a RivetedMetal brick (or breaking at COMBO x3+) emits both score and IMPACT // CRUSH.
    fx.on_brick_impact(
        BrickKind::RivetedMetal,
        Rect::new(500.0, 220.0, 84.0, 28.0),
        Vec2::new(542.0, 248.0),
        Vec2::new(0.0, 1.0),
        true,
        ScoreAward {
            base_points: 500,
            multiplier: CRUSH_COMBO_THRESHOLD,
            awarded_points: 1_500,
            consecutive_hits: CRUSH_COMBO_THRESHOLD,
            new_high_score: false,
        },
        CRUSH_COMBO_THRESHOLD,
        &pf,
        false,
        false,
    );

    assert!(fx
        .popups
        .iter()
        .any(|p| p.kind == PopupKind::Score && p.primary_text == "+1,500"));
    let crush = fx
        .popups
        .iter()
        .find(|p| p.kind == PopupKind::ImpactCrush)
        .expect("RivetedMetal / combo break should trigger IMPACT // CRUSH");
    assert_eq!(crush.primary_text, "IMPACT //");
    assert_eq!(crush.secondary_text.as_deref(), Some("CRUSH"));
    assert!(crush.position.x >= pf.left() && crush.position.x <= pf.right());

    // Immediate consecutive heavy break respects the IMPACT // CRUSH cooldown so banners never spam.
    let crush_count_before = fx
        .popups
        .iter()
        .filter(|p| p.kind == PopupKind::ImpactCrush)
        .count();
    fx.on_brick_impact(
        BrickKind::RivetedMetal,
        brick_rect,
        brick_rect.center(),
        Vec2::new(0.0, 1.0),
        true,
        ScoreAward {
            base_points: 500,
            multiplier: 4,
            awarded_points: 2_000,
            consecutive_hits: 4,
            new_high_score: false,
        },
        4,
        &pf,
        false,
        false,
    );
    let crush_count_during_cooldown = fx
        .popups
        .iter()
        .filter(|p| p.kind == PopupKind::ImpactCrush)
        .count();
    assert_eq!(crush_count_during_cooldown, crush_count_before);

    // Once cooldown elapses, IMPACT // CRUSH can trigger again.
    fx.tick(CRUSH_CALLOUT_COOLDOWN_SECONDS + 0.05);
    fx.on_brick_impact(
        BrickKind::Terracotta,
        brick_rect,
        brick_rect.center(),
        Vec2::new(0.0, 1.0),
        true,
        ScoreAward {
            base_points: 100,
            multiplier: CRUSH_COMBO_THRESHOLD,
            awarded_points: 300,
            consecutive_hits: CRUSH_COMBO_THRESHOLD,
            new_high_score: false,
        },
        CRUSH_COMBO_THRESHOLD,
        &pf,
        false,
        false,
    );
    let crush_count_after = fx
        .popups
        .iter()
        .filter(|p| p.kind == PopupKind::ImpactCrush)
        .count();
    assert_eq!(crush_count_after, crush_count_before + 1);
}

#[test]
fn non_lethal_brick_damage_and_steel_grate_clang_differ_from_destruction() {
    let pf = PlayfieldBounds::default_virtual();
    let mut fx = ImpactEffects::new();
    let rect = Rect::new(360.0, 180.0, 84.0, 28.0);

    // Chipping a multi-HP brick emits a few small chips + sparks, but no score popup.
    fx.on_brick_impact(
        BrickKind::ReinforcedStone,
        rect,
        Vec2::new(402.0, 208.0),
        Vec2::new(0.0, 1.0),
        false,
        ScoreAward {
            base_points: 25,
            multiplier: 1,
            awarded_points: 25,
            consecutive_hits: 1,
            new_high_score: false,
        },
        1,
        &pf,
        false,
        false,
    );
    assert_eq!(fx.debris.len(), 3);
    assert!(!fx.sparks.is_empty());
    assert!(fx.popups.is_empty());

    // Deflecting off an indestructible SteelGrate emits metallic sparks and ring flash, zero debris/popups.
    fx.clear_all();
    fx.on_brick_impact(
        BrickKind::SteelGrate,
        rect,
        Vec2::new(402.0, 208.0),
        Vec2::new(0.0, 1.0),
        false,
        ScoreAward::default(),
        1,
        &pf,
        false,
        false,
    );
    assert!(fx.debris.is_empty());
    assert!(!fx.sparks.is_empty());
    assert_eq!(fx.flashes.len(), 1);
    assert!(fx.flashes[0].ring_only);
    assert!(fx.popups.is_empty());
    assert!(fx.shake.is_active());
}

#[test]
fn screen_shake_stays_subtle_bounded_and_decays_cleanly_to_exact_zero() {
    let mut shake = ScreenShake::default();
    assert!(!shake.is_active());
    assert_eq!(shake.offset, Vec2::ZERO);

    // Even stacked maximum trauma stays strictly within configured subtle bounds.
    shake.add_trauma(0.4);
    shake.add_trauma(0.9);
    assert!((shake.trauma - 1.0).abs() < 1e-6);
    assert!(shake.offset.x.abs() <= DEFAULT_SHAKE_MAX_OFFSET_X + 1e-5);
    assert!(shake.offset.y.abs() <= DEFAULT_SHAKE_MAX_OFFSET_Y + 1e-5);

    // Invalid trauma/dt inputs never introduce NaN.
    shake.add_trauma(f32::NAN);
    shake.add_trauma(-0.5);
    shake.tick(f32::NAN);
    shake.tick(-0.1);
    assert!(shake.offset.is_finite());

    // After sufficient ticks, trauma and offset return to exact zero.
    for _ in 0..40 {
        shake.tick(FIXED_TIMESTEP_DT);
        assert!(shake.offset.x.abs() <= DEFAULT_SHAKE_MAX_OFFSET_X + 1e-5);
        assert!(shake.offset.y.abs() <= DEFAULT_SHAKE_MAX_OFFSET_Y + 1e-5);
    }
    assert!(!shake.is_active());
    assert_eq!(shake.trauma, 0.0);
    assert_eq!(shake.offset, Vec2::ZERO);
}

#[test]
fn ball_glow_trail_tracks_multiple_balls_records_bounce_vertices_and_fades_out() {
    let mut fx = ImpactEffects::new();

    // Two simultaneous balls traveling along distinct trajectories maintain separate trails.
    let mut pos_a = Vec2::new(300.0, 500.0);
    let mut pos_b = Vec2::new(800.0, 500.0);
    for _ in 0..6 {
        fx.tick(FIXED_TIMESTEP_DT);
        let next_a = pos_a + Vec2::new(6.0, -10.0);
        let next_b = pos_b + Vec2::new(-6.0, -10.0);
        fx.record_ball_motion(pos_a, next_a, 11.0, FIXED_TIMESTEP_DT, &[], false);
        fx.record_ball_motion(pos_b, next_b, 11.0, FIXED_TIMESTEP_DT, &[], false);
        pos_a = next_a;
        pos_b = next_b;
    }

    assert_eq!(fx.ball_trails.len(), 2);
    assert!(fx.ball_trails[0].samples.len() >= 5);
    assert!(fx.ball_trails[1].samples.len() >= 5);

    // Recording a bounce vertex inserts that exact corner and boosts trail heat.
    let bounce_corner = pos_a + Vec2::new(4.0, -6.0);
    let post_bounce = bounce_corner + Vec2::new(8.0, 8.0);
    fx.tick(FIXED_TIMESTEP_DT);
    fx.record_ball_motion(
        pos_a,
        post_bounce,
        11.0,
        FIXED_TIMESTEP_DT,
        &[bounce_corner],
        true,
    );
    assert!(fx.ball_trails[0].heat > 1.2);
    assert!(fx
        .ball_trails[0]
        .samples
        .iter()
        .any(|s| (s.position - bounce_corner).length() < 1e-3));

    // When balls stop updating (e.g. despawned), all trails expire and prune cleanly.
    let steps_to_expire = ((BALL_TRAIL_MAX_AGE / FIXED_TIMESTEP_DT).ceil() as usize) + 3;
    for _ in 0..steps_to_expire {
        fx.tick(FIXED_TIMESTEP_DT);
    }
    assert!(fx.ball_trails.is_empty());
}

#[test]
fn particle_pools_respect_hard_memory_caps_under_extreme_stress() {
    let pf = PlayfieldBounds::default_virtual();
    let mut fx = ImpactEffects::new();
    let rect = Rect::new(400.0, 200.0, 84.0, 28.0);

    for i in 0..80 {
        fx.on_brick_impact(
            BrickKind::RivetedMetal,
            rect,
            rect.center(),
            Vec2::new(0.0, 1.0),
            true,
            ScoreAward {
                base_points: 500,
                multiplier: 5,
                awarded_points: 2_500,
                consecutive_hits: i + 1,
                new_high_score: false,
            },
            5,
            &pf,
            false,
            true,
        );
    }

    assert!(fx.debris.len() <= MAX_DEBRIS_PARTICLES);
    assert!(fx.sparks.len() <= MAX_SPARK_PARTICLES);
    assert!(fx.flashes.len() <= MAX_IMPACT_FLASHES);
    assert!(fx.popups.len() <= MAX_FLOATING_POPUPS);

    // Every spawned particle eventually expires cleanly.
    for _ in 0..120 {
        fx.tick(FIXED_TIMESTEP_DT);
    }
    assert_eq!(fx.total_active_count(), 0);
    assert!(!fx.shake.is_active());
}

#[test]
fn game_state_emits_impact_feedback_freezes_on_pause_and_resets_cleanly() {
    let mut state = GameState::new();
    state.start_game();
    assert_eq!(state.phase, GamePhase::Serving);

    // Launching ball spawns launch sparks and transitions to Playing.
    state.update(
        FIXED_TIMESTEP_DT,
        &InputState {
            launch_or_fire: true,
            ..InputState::default()
        },
    );
    assert_eq!(state.phase, GamePhase::Playing);
    assert!(!state.effects.sparks.is_empty());

    // Place a single Terracotta brick directly above the ball so the next steps shatter it.
    let target_rect = Rect::new(598.0, 300.0, 84.0, 28.0);
    state.bricks = vec![
        Brick::new(BrickKind::Terracotta, target_rect),
        Brick::new(BrickKind::Terracotta, Rect::new(200.0, 160.0, 84.0, 28.0)),
    ];
    state.balls = vec![Ball::free(
        Vec2::new(640.0, 344.0),
        Vec2::new(0.0, -520.0),
    )];

    for _ in 0..3 {
        state.update(FIXED_TIMESTEP_DT, &InputState::default());
    }

    assert!(!state.bricks[0].is_alive(), "target brick should be destroyed");
    assert!(!state.effects.debris.is_empty(), "brick break should spawn debris");
    assert!(!state.effects.sparks.is_empty(), "brick break should spawn sparks");
    assert!(
        !state.effects.ball_trails.is_empty(),
        "free ball motion should build a glow trail"
    );
    assert!(
        state
            .effects
            .popups
            .iter()
            .any(|p| p.kind == PopupKind::Score && p.primary_text == "+100"),
        "brick break should spawn floating +100 popup"
    );
    assert!(state.effects.shake.is_active(), "brick break should trigger subtle shake");

    // Pausing freezes all particle positions, ages, popups, and screen shake identically.
    assert!(state.pause());
    assert_eq!(state.phase, GamePhase::Paused);
    let debris_snapshot = state.effects.debris.clone();
    let popups_snapshot = state.effects.popups.clone();
    let shake_snapshot = state.effects.shake;

    for _ in 0..10 {
        state.update(FIXED_TIMESTEP_DT, &InputState::default());
    }
    assert_eq!(state.effects.debris, debris_snapshot);
    assert_eq!(state.effects.popups, popups_snapshot);
    assert_eq!(state.effects.shake, shake_snapshot);

    // Resuming and collecting a power-up emits a module callout popup and colored sparks.
    assert!(state.resume());
    let paddle_center = state.paddle.bounds.center();
    state.spawn_powerup(PowerUpKind::LaserExt, Vec2::new(paddle_center.x, paddle_center.y - 2.0));
    state.update(FIXED_TIMESTEP_DT, &InputState::default());
    assert!(
        state
            .effects
            .popups
            .iter()
            .any(|p| p.kind == PopupKind::ModuleTag && p.primary_text.contains("LASER")),
        "collecting LASER [EXT] should spawn a floating module tag popup"
    );

    // Restarting clears all residual effects cleanly.
    state.restart_game();
    assert_eq!(state.effects.total_active_count(), 0);
    assert!(!state.effects.shake.is_active());
}
