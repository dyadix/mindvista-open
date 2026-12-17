//! Headless unit tests for pure scoring, combo multiplier (`COMBO xN`), bonus multiplier
//! stacking, formatting, and cross-platform high-score persistence (decoupled from rendering).

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use brickwall_game::game::{
    DEFAULT_MAX_COMBO_MULTIPLIER, DesktopPlatform, HIGH_SCORE_FILENAME, HighScoreError,
    HighScoreStore, MIN_COMBO_MULTIPLIER, ScoreState, ScoringConfig, brick_hit_base_points,
    format_score, parse_high_score, resolve_high_score_path_for, serialize_high_score,
};
use brickwall_game::levels::{Brick, BrickHitOutcome, BrickKind};
use brickwall_game::physics::Rect;

#[test]
fn base_points_and_chip_points_match_every_brick_archetype() {
    assert_eq!(brick_hit_base_points(BrickKind::Terracotta, true), 100);
    assert_eq!(brick_hit_base_points(BrickKind::Terracotta, false), 0);

    assert_eq!(brick_hit_base_points(BrickKind::ReinforcedStone, true), 200);
    assert_eq!(brick_hit_base_points(BrickKind::ReinforcedStone, false), 25);

    assert_eq!(brick_hit_base_points(BrickKind::RivetedMetal, true), 500);
    assert_eq!(brick_hit_base_points(BrickKind::RivetedMetal, false), 50);

    assert_eq!(brick_hit_base_points(BrickKind::SteelGrate, true), 0);
    assert_eq!(brick_hit_base_points(BrickKind::SteelGrate, false), 0);
}

#[test]
fn combo_multiplier_progression_custom_step_and_config_sanitization() {
    // Zero-valued config fields sanitize safely to >= 1 without dividing by zero.
    let zero_cfg = ScoringConfig {
        max_combo_multiplier: 0,
        hits_per_combo_step: 0,
        reset_combo_on_paddle_hit: true,
        reset_combo_on_indestructible_hit: false,
    };
    assert_eq!(zero_cfg.effective_max_combo(), MIN_COMBO_MULTIPLIER);
    assert_eq!(zero_cfg.effective_hits_per_step(), 1);
    assert_eq!(zero_cfg.multiplier_for_streak(50), MIN_COMBO_MULTIPLIER);

    // Custom 2 hits per step, capped at x4:
    // streak 0..=2 -> x1, streak 3..=4 -> x2, streak 5..=6 -> x3, streak 7+ -> x4
    let custom_cfg = ScoringConfig {
        max_combo_multiplier: 4,
        hits_per_combo_step: 2,
        reset_combo_on_paddle_hit: true,
        reset_combo_on_indestructible_hit: true,
    };
    assert_eq!(custom_cfg.multiplier_for_streak(0), 1);
    assert_eq!(custom_cfg.multiplier_for_streak(1), 1);
    assert_eq!(custom_cfg.multiplier_for_streak(2), 1);
    assert_eq!(custom_cfg.multiplier_for_streak(3), 2);
    assert_eq!(custom_cfg.multiplier_for_streak(4), 2);
    assert_eq!(custom_cfg.multiplier_for_streak(5), 3);
    assert_eq!(custom_cfg.multiplier_for_streak(6), 3);
    assert_eq!(custom_cfg.multiplier_for_streak(7), 4);
    assert_eq!(custom_cfg.multiplier_for_streak(99), 4);

    // With reset_combo_on_indestructible_hit = true, SteelGrate breaks the streak.
    let mut score = ScoreState::with_config(custom_cfg, 0);
    for _ in 0..3 {
        score.record_brick_hit(BrickKind::Terracotta, true);
    }
    assert_eq!(score.combo_multiplier, 2);
    let grate_award = score.record_brick_hit(BrickKind::SteelGrate, false);
    assert_eq!(grate_award.awarded_points, 0);
    assert_eq!(score.combo_multiplier, 1);
    assert_eq!(score.consecutive_hits, 0);
}

#[test]
fn consecutive_brick_hits_scale_combo_cap_at_default_and_stack_with_bonus_multiplier() {
    let mut score = ScoreState::with_high_score(1_000);
    assert!(!score.is_combo_active());
    assert!(!score.is_bonus_multiplier_active());
    assert_eq!(score.effective_multiplier(), 1);
    assert!(!score.has_unsaved_high_score());

    // Hit 1: Terracotta destroy -> x1 * 100 = 100
    let a1 = score.record_brick_hit(BrickKind::Terracotta, true);
    assert_eq!(a1.base_points, 100);
    assert_eq!(a1.multiplier, 1);
    assert_eq!(a1.awarded_points, 100);
    assert_eq!(a1.consecutive_hits, 1);
    assert!(!a1.new_high_score);
    assert!(!score.is_combo_active());

    // Hit 2: Stone chip -> x2 * 25 = 50 (total 150)
    let a2 = score.record_brick_hit(BrickKind::ReinforcedStone, false);
    assert_eq!(a2.multiplier, 2);
    assert_eq!(a2.awarded_points, 50);
    assert!(score.is_combo_active());
    assert_eq!(score.bricks_destroyed, 1);

    // Deflecting off SteelGrate by default preserves streak and awards 0 points.
    let deflect = score.record_brick_outcome(BrickKind::SteelGrate, BrickHitOutcome::Deflected);
    assert_eq!(deflect.awarded_points, 0);
    assert_eq!(score.consecutive_hits, 2);
    assert_eq!(score.combo_multiplier, 2);

    // Ignored hit (e.g. dead brick) neither awards points nor increments streak.
    let ignored = score.record_brick_outcome(BrickKind::Terracotta, BrickHitOutcome::Ignored);
    assert_eq!(ignored.awarded_points, 0);
    assert_eq!(score.consecutive_hits, 2);

    // Activate x3 timed bonus multiplier: effective multiplier becomes combo * bonus.
    score.set_bonus_multiplier(3);
    assert!(score.is_bonus_multiplier_active());

    // Hit 3: RivetedMetal destroy -> combo x3 * bonus x3 = x9 * 500 = 4,500 (total 4,650 > 1,000 high score!)
    let a3 = score.record_brick_hit(BrickKind::RivetedMetal, true);
    assert_eq!(a3.multiplier, 9);
    assert_eq!(a3.awarded_points, 4_500);
    assert!(a3.new_high_score);
    assert_eq!(score.score, 4_650);
    assert_eq!(score.high_score, 4_650);
    assert_eq!(score.bricks_destroyed, 2);
    assert!(score.has_unsaved_high_score());

    // Continue hitting past default max combo (10) to verify combo cap.
    score.set_bonus_multiplier(1);
    for _ in 0..15 {
        score.record_brick_hit(BrickKind::Terracotta, true);
    }
    assert_eq!(score.combo_multiplier, DEFAULT_MAX_COMBO_MULTIPLIER);
    assert_eq!(score.max_combo_reached, DEFAULT_MAX_COMBO_MULTIPLIER);

    // Paddle bounce resets active combo but preserves max_combo_reached, score, and high_score.
    let pre_reset_score = score.score;
    score.on_paddle_hit();
    assert_eq!(score.combo_multiplier, 1);
    assert_eq!(score.consecutive_hits, 0);
    assert_eq!(score.max_combo_reached, DEFAULT_MAX_COMBO_MULTIPLIER);
    assert_eq!(score.score, pre_reset_score);
}

#[test]
fn bonus_points_and_u32_saturation_never_overflow() {
    let mut score = ScoreState::new();
    // Build combo to x3 and bonus multiplier to x2 -> effective x6.
    score.record_brick_hit(BrickKind::Terracotta, true);
    score.record_brick_hit(BrickKind::Terracotta, true);
    score.record_brick_hit(BrickKind::Terracotta, true);
    score.set_bonus_multiplier(2);
    assert_eq!(score.effective_multiplier(), 6);

    // Unscaled bonus points ignore combo & bonus multiplier.
    let flat = score.award_bonus_points(250, false);
    assert_eq!(flat.multiplier, 1);
    assert_eq!(flat.awarded_points, 250);

    // Scaled bonus points use effective_multiplier (x6).
    let scaled = score.award_bonus_points(250, true);
    assert_eq!(scaled.multiplier, 6);
    assert_eq!(scaled.awarded_points, 1_500);

    // Saturating arithmetic near u32::MAX never wraps or panics.
    score.score = u32::MAX - 50;
    score.high_score = u32::MAX - 50;
    let sat = score.record_brick_hit(BrickKind::RivetedMetal, true);
    assert_eq!(score.score, u32::MAX);
    assert_eq!(score.high_score, u32::MAX);
    assert!(sat.new_high_score);

    // Further points at u32::MAX do not wrap and do not falsely report new_high_score.
    let capped = score.record_brick_hit(BrickKind::Terracotta, true);
    assert_eq!(score.score, u32::MAX);
    assert!(!capped.new_high_score);
}

#[test]
fn record_brick_outcome_integrates_directly_with_brick_hit_results() {
    let mut score = ScoreState::new();
    let mut stone = Brick::new(BrickKind::ReinforcedStone, Rect::new(0.0, 0.0, 80.0, 34.0));

    let out1 = stone.hit();
    let a1 = score.record_brick_outcome(stone.kind, out1);
    assert_eq!(a1.base_points, 25);
    assert_eq!(a1.multiplier, 1);
    assert_eq!(a1.awarded_points, 25);

    let out2 = stone.hit();
    let a2 = score.record_brick_outcome(stone.kind, out2);
    assert_eq!(a2.base_points, 200);
    assert_eq!(a2.multiplier, 2);
    assert_eq!(a2.awarded_points, 400);
    assert_eq!(score.score, 425);
    assert_eq!(score.bricks_destroyed, 1);

    // Hitting already-destroyed brick produces Ignored -> 0 points, streak unchanged.
    let out3 = stone.hit();
    let a3 = score.record_brick_outcome(stone.kind, out3);
    assert_eq!(a3.awarded_points, 0);
    assert_eq!(score.consecutive_hits, 2);
}

#[test]
fn high_score_dirty_tracking_format_score_and_persistence_round_trip() {
    // Score formatting with zero-padded 6+ digits and thousands commas across magnitude boundaries.
    assert_eq!(format_score(0), "000,000");
    assert_eq!(format_score(999), "000,999");
    assert_eq!(format_score(1_000), "001,000");
    assert_eq!(format_score(12_450), "012,450");
    assert_eq!(format_score(150_000), "150,000");
    assert_eq!(format_score(1_000_000), "1,000,000");

    // apply_loaded_high_score keeps the maximum and only clears dirty flag when loaded >= current.
    let mut score = ScoreState::new();
    score.award_bonus_points(500, false);
    assert!(score.has_unsaved_high_score());

    // Loading a lower persisted score keeps our higher session high score AND keeps dirty flag set!
    score.apply_loaded_high_score(200);
    assert_eq!(score.high_score, 500);
    assert!(score.has_unsaved_high_score());

    // Loading a higher persisted score adopts it and clears dirty flag.
    score.apply_loaded_high_score(2_500);
    assert_eq!(score.high_score, 2_500);
    assert!(!score.has_unsaved_high_score());
    assert_eq!(score.take_unsaved_high_score(), None);

    // Beat the loaded score -> dirty becomes true, take_unsaved_high_score consumes it once.
    score.award_bonus_points(3_000, false);
    assert_eq!(score.take_unsaved_high_score(), Some(3_500));
    assert!(!score.has_unsaved_high_score());

    // Serialization / parsing supports versioned format, comments, BOM, bare integer, and rejects garbage.
    let serialized = serialize_high_score(42_950);
    assert_eq!(parse_high_score(&serialized).unwrap(), 42_950);
    assert_eq!(parse_high_score("\u{feff}# header\nversion=1\nfuture_key=abc\nhigh_score=777\n").unwrap(), 777);
    assert_eq!(parse_high_score("  98765  \n").unwrap(), 98_765);
    assert!(matches!(parse_high_score(""), Err(HighScoreError::Parse(_))));
    assert!(matches!(parse_high_score("high_score=not_a_number"), Err(HighScoreError::Parse(_))));
    assert!(matches!(parse_high_score("version=1\n"), Err(HighScoreError::Parse(_))));

    // Disk persistence with HighScoreStore in an isolated temp path.
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("brickwall_scoring_test_{unique}"));
    let path = dir.join(HIGH_SCORE_FILENAME);
    let store = HighScoreStore::at_path(&path);

    // Missing file returns 0 cleanly.
    assert_eq!(store.load().unwrap(), 0);

    // Save 3,500, reload, and verify lower saves never regress persisted high score.
    store.save(3_500).unwrap();
    assert_eq!(store.load().unwrap(), 3_500);

    let mut lower_state = ScoreState::with_high_score(1_000);
    lower_state.award_bonus_points(1_200, false);
    let _wrote = store.sync_score(&mut lower_state).unwrap();
    assert_eq!(
        lower_state.high_score, 3_500,
        "sync must adopt higher on-disk high score without overwriting it with a lower one"
    );
    assert_eq!(store.load().unwrap(), 3_500);
    assert!(!lower_state.has_unsaved_high_score());

    // Cleanup temporary test directory.
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn high_score_path_resolution_handles_missing_and_relative_env_vars_cross_platform() {
    // Linux ignores relative XDG_DATA_HOME and falls back to $HOME/.local/share.
    let linux_fallback = resolve_high_score_path_for(DesktopPlatform::Linux, |k| match k {
        "XDG_DATA_HOME" => Some(OsString::from("relative/path")),
        "HOME" => Some(OsString::from("/home/player")),
        _ => None,
    })
    .expect("linux fallback path");
    assert_eq!(
        linux_fallback,
        PathBuf::from("/home/player/.local/share/brickwall-game/high_score.dat")
    );

    // macOS returns None if HOME is unset or empty.
    assert_eq!(
        resolve_high_score_path_for(DesktopPlatform::MacOs, |_| Some(OsString::from(""))),
        None
    );

    // Windows falls back from LOCALAPPDATA -> APPDATA -> USERPROFILE.
    let win_profile = resolve_high_score_path_for(DesktopPlatform::Windows, |k| match k {
        "USERPROFILE" => Some(OsString::from("C:/Users/Pilot")),
        _ => None,
    })
    .expect("windows USERPROFILE fallback");
    assert_eq!(
        win_profile,
        PathBuf::from("C:/Users/Pilot/AppData/Local/BrickwallGame/high_score.dat")
    );
}
