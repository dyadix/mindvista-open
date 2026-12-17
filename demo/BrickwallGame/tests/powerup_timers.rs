//! Headless unit tests for power-up timers, stacking/duration capping, timed effect expiration,
//! and phase-aware timer freezing/clearing (decoupled from rendering / Macroquad).

use brickwall_game::game::{FIXED_TIMESTEP_DT, GamePhase, GameState, InputState};
use brickwall_game::physics::PlayfieldBounds;
use brickwall_game::powerups::{
    ActiveModule, ActiveModules, DEFAULT_LASER_BASE_COOLDOWN, DEFAULT_LASER_DURATION,
    DEFAULT_LASER_MAX_DURATION, DEFAULT_LASER_MAX_STACKS, DEFAULT_LASER_MIN_COOLDOWN,
    DEFAULT_OVERSIZED_DURATION, DEFAULT_OVERSIZED_MAX_DURATION, DEFAULT_OVERSIZED_MAX_STACKS,
    DEFAULT_SCORE_BOOST_DURATION, DEFAULT_SCORE_BOOST_MAX_DURATION,
    DEFAULT_SCORE_BOOST_MAX_STACKS, ModuleEffectsConfig, PowerUpKind,
    compute_effective_paddle_width,
};

#[test]
fn active_module_sanitizes_invalid_durations_and_computes_remaining_ratio() {
    // Non-positive or non-finite durations create an inactive stack-0 module safely.
    for bad in [0.0, -5.0, f32::NAN, f32::INFINITY] {
        let m = ActiveModule::new(PowerUpKind::OversizedBeam, bad);
        assert!(!m.is_active());
        assert_eq!(m.stacks, 0);
        assert_eq!(m.remaining_seconds, 0.0);
        assert_eq!(m.remaining_ratio(), 0.0);
    }

    let mut m = ActiveModule::new(PowerUpKind::LaserExt, 10.0);
    assert!(m.is_active());
    assert_eq!(m.stacks, 1);
    assert!((m.remaining_ratio() - 1.0).abs() < 1e-6);
    assert_eq!(m.hud_label().as_deref(), Some("LASER [EXT]"));

    m.remaining_seconds = 2.5;
    assert!((m.remaining_ratio() - 0.25).abs() < 1e-6);

    // Instant-only power-ups have no timed HUD module label.
    assert!(!PowerUpKind::MultiBall.is_timed_module());
    assert!(!PowerUpKind::IntegrityRepair.is_timed_module());
    assert_eq!(ActiveModule::new(PowerUpKind::MultiBall, 5.0).hud_label(), None);
    assert_eq!(ActiveModule::new(PowerUpKind::IntegrityRepair, 5.0).hud_label(), None);
}

#[test]
fn active_modules_activate_refresh_stack_cap_and_handle_invalid_dt() {
    let mut mods = ActiveModules::default();

    // activate_or_refresh extends remaining time without increasing stacks.
    mods.activate_or_refresh(PowerUpKind::OversizedBeam, 8.0);
    assert_eq!(mods.stacks(PowerUpKind::OversizedBeam), 1);
    assert!((mods.remaining_seconds(PowerUpKind::OversizedBeam) - 8.0).abs() < 1e-5);

    mods.tick(3.0);
    assert!((mods.remaining_seconds(PowerUpKind::OversizedBeam) - 5.0).abs() < 1e-5);

    // Refreshing with a shorter duration never shortens remaining time.
    mods.activate_or_refresh(PowerUpKind::OversizedBeam, 2.0);
    assert!((mods.remaining_seconds(PowerUpKind::OversizedBeam) - 5.0).abs() < 1e-5);
    assert_eq!(mods.stacks(PowerUpKind::OversizedBeam), 1);

    // Refreshing with a larger duration extends remaining time and max_duration.
    mods.activate_or_refresh(PowerUpKind::OversizedBeam, 10.0);
    assert!((mods.remaining_seconds(PowerUpKind::OversizedBeam) - 10.0).abs() < 1e-5);
    assert_eq!(mods.stacks(PowerUpKind::OversizedBeam), 1);

    // Zero, negative, and NaN dt are no-ops and return no expirations.
    for bad_dt in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let expired = mods.tick_and_collect_expired(bad_dt);
        assert!(expired.is_empty());
        assert!((mods.remaining_seconds(PowerUpKind::OversizedBeam) - 10.0).abs() < 1e-5);
    }

    // Stacking extends duration, increments stacks up to cap, and caps remaining time at max_duration.
    let mut stacked = ActiveModules::default();
    let s1 = stacked.activate_or_stack(PowerUpKind::LaserExt, 10.0, 5.0, 18.0, 3);
    assert_eq!(s1.stacks, 1);
    assert!((s1.remaining_seconds - 10.0).abs() < 1e-5);

    let s2 = stacked.activate_or_stack(PowerUpKind::LaserExt, 10.0, 5.0, 18.0, 3);
    assert_eq!(s2.stacks, 2);
    assert!((s2.remaining_seconds - 15.0).abs() < 1e-5);
    assert_eq!(s2.hud_label().as_deref(), Some("LASER [EXT] x2"));

    // Third stack adds 5s -> 20s, clamped to max_duration = 18s.
    let s3 = stacked.activate_or_stack(PowerUpKind::LaserExt, 10.0, 5.0, 18.0, 3);
    assert_eq!(s3.stacks, 3);
    assert!((s3.remaining_seconds - 18.0).abs() < 1e-5);

    // Fourth pickup keeps stack cap (3) and duration cap (18s).
    let s4 = stacked.activate_or_stack(PowerUpKind::LaserExt, 10.0, 5.0, 18.0, 3);
    assert_eq!(s4.stacks, 3);
    assert!((s4.remaining_seconds - 18.0).abs() < 1e-5);

    // After nearly expiring (0.5s left), stacking refreshes at least up to base_duration (10s).
    stacked.tick(17.5);
    assert!((stacked.remaining_seconds(PowerUpKind::LaserExt) - 0.5).abs() < 1e-4);
    let refreshed = stacked.activate_or_stack(PowerUpKind::LaserExt, 10.0, 5.0, 18.0, 3);
    assert!(
        (refreshed.remaining_seconds - 10.0).abs() < 1e-4,
        "stacking near expiry should grant at least base_duration"
    );
}

#[test]
fn staggered_concurrent_timers_expire_independently_and_at_exact_zero_boundary() {
    let mut mods = ActiveModules::default();
    mods.activate_or_refresh(PowerUpKind::OversizedBeam, 4.0);
    mods.activate_or_refresh(PowerUpKind::LaserExt, 2.0);
    mods.activate_or_refresh(PowerUpKind::BonusScore, 6.0);

    // Exact boundary tick (dt == 2.0) expires LaserExt immediately while preserving the other two.
    let exp1 = mods.tick_and_collect_expired(2.0);
    assert_eq!(exp1, vec![PowerUpKind::LaserExt]);
    assert!(!mods.is_active(PowerUpKind::LaserExt));
    assert!((mods.remaining_seconds(PowerUpKind::OversizedBeam) - 2.0).abs() < 1e-5);
    assert!((mods.remaining_seconds(PowerUpKind::BonusScore) - 4.0).abs() < 1e-5);

    // Overshoot tick (dt == 2.5) expires OversizedBeam while leaving BonusScore at 1.5s.
    let exp2 = mods.tick_and_collect_expired(2.5);
    assert_eq!(exp2, vec![PowerUpKind::OversizedBeam]);
    assert!(!mods.is_active(PowerUpKind::OversizedBeam));
    assert!((mods.remaining_seconds(PowerUpKind::BonusScore) - 1.5).abs() < 1e-5);

    // Final tick clears the last module cleanly.
    let exp3 = mods.tick_and_collect_expired(1.5);
    assert_eq!(exp3, vec![PowerUpKind::BonusScore]);
    assert!(mods.modules.is_empty());
}

#[test]
fn module_effects_config_sanitization_and_derived_parameters() {
    let broken = ModuleEffectsConfig {
        oversized_duration: -10.0,
        oversized_stack_extension: f32::NAN,
        oversized_max_duration: 1.0, // smaller than default duration -> clamped up
        oversized_max_stacks: 0,
        oversized_base_width_multiplier: 0.5, // < 1.0 -> falls back to default
        oversized_per_stack_width_bonus: -1.0,
        max_paddle_playfield_ratio: 2.5, // clamped to 0.95
        laser_duration: f32::INFINITY,
        laser_min_cooldown: 0.0,
        laser_base_cooldown: 0.01,
        laser_max_stacks: 0,
        score_boost_duration: 0.0,
        score_boost_max_stacks: 0,
        max_active_balls: 0,
        multiball_spread_angle_deg: -5.0,
        ..ModuleEffectsConfig::default()
    };

    let clean = broken.sanitized();
    assert_eq!(clean.oversized_duration, DEFAULT_OVERSIZED_DURATION);
    assert!(clean.oversized_max_duration >= clean.oversized_duration);
    assert_eq!(clean.oversized_max_stacks, 1);
    assert!(clean.oversized_base_width_multiplier >= 1.0);
    assert!((clean.max_paddle_playfield_ratio - 0.95).abs() < 1e-5);
    assert_eq!(clean.laser_duration, DEFAULT_LASER_DURATION);
    assert!(clean.laser_base_cooldown >= clean.laser_min_cooldown);
    assert_eq!(clean.score_boost_duration, DEFAULT_SCORE_BOOST_DURATION);
    assert_eq!(clean.max_active_balls, 1);

    // Verify default timed_module_params and cooldown/multiplier formulas.
    let def = ModuleEffectsConfig::default();
    assert_eq!(
        def.timed_module_params(PowerUpKind::OversizedBeam),
        Some((
            DEFAULT_OVERSIZED_DURATION,
            def.oversized_stack_extension,
            DEFAULT_OVERSIZED_MAX_DURATION,
            DEFAULT_OVERSIZED_MAX_STACKS,
        ))
    );
    assert_eq!(
        def.timed_module_params(PowerUpKind::LaserExt),
        Some((
            DEFAULT_LASER_DURATION,
            def.laser_stack_extension,
            DEFAULT_LASER_MAX_DURATION,
            DEFAULT_LASER_MAX_STACKS,
        ))
    );
    assert_eq!(
        def.timed_module_params(PowerUpKind::BonusScore),
        Some((
            DEFAULT_SCORE_BOOST_DURATION,
            def.score_boost_stack_extension,
            DEFAULT_SCORE_BOOST_MAX_DURATION,
            DEFAULT_SCORE_BOOST_MAX_STACKS,
        ))
    );
    assert_eq!(def.timed_module_params(PowerUpKind::MultiBall), None);
    assert_eq!(def.timed_module_params(PowerUpKind::IntegrityRepair), None);

    // Cooldown decreases with laser stacks down to laser_min_cooldown.
    let c1 = def.laser_cooldown_for_stacks(1);
    let c2 = def.laser_cooldown_for_stacks(2);
    let c3 = def.laser_cooldown_for_stacks(3);
    assert!((c1 - DEFAULT_LASER_BASE_COOLDOWN).abs() < 1e-5);
    assert!(c2 < c1 && c3 <= c2);
    assert!(c3 >= DEFAULT_LASER_MIN_COOLDOWN - 1e-5);

    // Bonus multiplier scales 1 -> 2 -> 3 -> 4 (capped at max_stacks + 1).
    assert_eq!(def.score_bonus_multiplier_for_stacks(0), 1);
    assert_eq!(def.score_bonus_multiplier_for_stacks(1), 2);
    assert_eq!(def.score_bonus_multiplier_for_stacks(2), 3);
    assert_eq!(def.score_bonus_multiplier_for_stacks(3), 4);
    assert_eq!(def.score_bonus_multiplier_for_stacks(99), 4);

    // Effective paddle width widens with stacks and never exceeds playfield ratio ceiling.
    let pf = PlayfieldBounds::default_virtual();
    let w0 = compute_effective_paddle_width(160.0, 0, &pf, &def);
    let w1 = compute_effective_paddle_width(160.0, 1, &pf, &def);
    let w2 = compute_effective_paddle_width(160.0, 2, &pf, &def);
    let w3 = compute_effective_paddle_width(160.0, 3, &pf, &def);
    assert!((w0 - 160.0).abs() < 1e-5);
    assert!(w1 > w0 && w2 > w1 && w3 > w2);
    assert!(w3 <= pf.area.width * def.max_paddle_playfield_ratio + 1e-4);
}

#[test]
fn game_state_timers_freeze_during_pause_and_restore_all_modifiers_on_expiry() {
    let mut state = GameState::new();
    // Title -> Serving -> Playing
    state.update(FIXED_TIMESTEP_DT, &InputState { launch_or_fire: true, ..InputState::default() });
    state.update(FIXED_TIMESTEP_DT, &InputState { launch_or_fire: true, ..InputState::default() });
    assert_eq!(state.phase, GamePhase::Playing);

    // Short custom durations so expiry is fast and deterministic.
    state.module_effects.oversized_duration = 1.0;
    state.module_effects.laser_duration = 1.5;
    state.module_effects.score_boost_duration = 2.0;

    state.apply_powerup(PowerUpKind::OversizedBeam);
    state.apply_powerup(PowerUpKind::LaserExt);
    state.apply_powerup(PowerUpKind::BonusScore);

    let widened_width = state.paddle.bounds.width;
    assert!(widened_width > state.paddle.base_width);
    assert_eq!(state.score.bonus_multiplier, 2);
    assert!(state.active_modules.is_active(PowerUpKind::LaserExt));

    // Pause the game and advance 5 full seconds: NO timer should tick down while paused!
    state.update(FIXED_TIMESTEP_DT, &InputState { pause_pressed: true, ..InputState::default() });
    assert_eq!(state.phase, GamePhase::Paused);
    for _ in 0..300 {
        state.update(FIXED_TIMESTEP_DT, &InputState::default());
    }
    assert!((state.active_modules.remaining_seconds(PowerUpKind::OversizedBeam) - 1.0).abs() < 1e-4);
    assert!((state.active_modules.remaining_seconds(PowerUpKind::LaserExt) - 1.5).abs() < 1e-4);
    assert!((state.active_modules.remaining_seconds(PowerUpKind::BonusScore) - 2.0).abs() < 1e-4);

    // Resume Playing. Keep ball safely hovering in center so it doesn't miss during timer test.
    state.update(FIXED_TIMESTEP_DT, &InputState { pause_pressed: true, ..InputState::default() });
    assert_eq!(state.phase, GamePhase::Playing);

    // Advance 1.1s: OversizedBeam expires -> paddle width reverts to base_width; LaserExt & BonusScore stay active.
    for _ in 0..66 {
        state.balls[0].position = state.playfield.area.center();
        state.balls[0].velocity = brickwall_game::physics::Vec2::new(0.0, -400.0);
        state.update(FIXED_TIMESTEP_DT, &InputState { fire_held: true, ..InputState::default() });
    }
    assert!(!state.active_modules.is_active(PowerUpKind::OversizedBeam));
    assert!((state.paddle.bounds.width - state.paddle.base_width).abs() < 1e-4);
    assert!(state.active_modules.is_active(PowerUpKind::LaserExt));
    assert!(state.lasers_fired > 0, "LASER [EXT] should fire while active");
    assert_eq!(state.score.bonus_multiplier, 2);

    // Advance another 0.5s (total ~1.6s): LaserExt expires -> firing stops and laser_cooldown resets.
    for _ in 0..30 {
        state.balls[0].position = state.playfield.area.center();
        state.balls[0].velocity = brickwall_game::physics::Vec2::new(0.0, -400.0);
        state.update(FIXED_TIMESTEP_DT, &InputState { fire_held: true, ..InputState::default() });
    }
    assert!(!state.active_modules.is_active(PowerUpKind::LaserExt));
    assert_eq!(state.laser_cooldown, 0.0);
    let fired_after_expiry = state.lasers_fired;

    // Advance another 0.6s (total ~2.2s): BonusScore expires -> bonus_multiplier reverts to 1, no new lasers fired.
    for _ in 0..36 {
        state.balls[0].position = state.playfield.area.center();
        state.balls[0].velocity = brickwall_game::physics::Vec2::new(0.0, -400.0);
        state.update(FIXED_TIMESTEP_DT, &InputState { fire_held: true, ..InputState::default() });
    }
    assert!(!state.active_modules.is_active(PowerUpKind::BonusScore));
    assert_eq!(state.score.bonus_multiplier, 1);
    assert_eq!(state.lasers_fired, fired_after_expiry);
    assert!(state.active_modules.modules.is_empty());
}

#[test]
fn ball_loss_and_sector_transition_clear_active_module_timers_and_modifiers() {
    let mut state = GameState::new();
    state.update(FIXED_TIMESTEP_DT, &InputState { launch_or_fire: true, ..InputState::default() });
    state.update(FIXED_TIMESTEP_DT, &InputState { launch_or_fire: true, ..InputState::default() });

    state.apply_powerup(PowerUpKind::OversizedBeam);
    state.apply_powerup(PowerUpKind::LaserExt);
    state.apply_powerup(PowerUpKind::BonusScore);
    assert_eq!(state.active_modules.modules.len(), 3);

    // Losing a ball clears all active timers, restores base paddle width, and resets bonus multiplier.
    state.handle_ball_loss();
    assert!(state.active_modules.modules.is_empty());
    assert!((state.paddle.bounds.width - state.paddle.base_width).abs() < 1e-4);
    assert_eq!(state.score.bonus_multiplier, 1);
    assert_eq!(state.laser_cooldown, 0.0);

    // Re-apply modules and advance to next sector -> timers must also clear cleanly.
    state.apply_powerup(PowerUpKind::OversizedBeam);
    state.apply_powerup(PowerUpKind::BonusScore);
    assert_eq!(state.active_modules.modules.len(), 2);

    assert!(state.advance_to_next_sector());
    assert!(state.active_modules.modules.is_empty());
    assert!((state.paddle.bounds.width - state.paddle.base_width).abs() < 1e-4);
    assert_eq!(state.score.bonus_multiplier, 1);
}
