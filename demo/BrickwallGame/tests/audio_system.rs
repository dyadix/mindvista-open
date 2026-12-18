//! Headless integration tests for the procedural arcade sound effects,
//! looping background audio, stereo mixer, mute/BGM controls, and `GameState` audio events.

use std::sync::Arc;

use brickwall_game::audio::backend::is_audio_disabled_value;
use brickwall_game::audio::{
    AUDIO_SAMPLE_RATE, AudioBackendKind, AudioEngine, AudioEvent, AudioMixer, AudioSettings,
    MAX_MIXER_VOICES, SoundBank, SoundEffect, combo_pitch_multiplier, constant_power_pan_gains,
    encode_wav_pcm16_mono, encode_wav_pcm16_stereo, playfield_pan, soft_clip,
};
use brickwall_game::game::{Ball, FIXED_TIMESTEP_DT, GamePhase, GameState, InputState};
use brickwall_game::levels::{Brick, BrickKind};
use brickwall_game::physics::{Rect, Vec2};
use brickwall_game::powerups::PowerUpKind;

#[test]
fn sound_bank_synthesizes_valid_distinct_deterministic_arcade_sfx_and_bgm() {
    let bank = SoundBank::generate();

    let all_clips = [
        ("wall_bounce", &bank.wall_bounce),
        ("paddle_bounce", &bank.paddle_bounce),
        ("ball_launch", &bank.ball_launch),
        ("brick_crack_terracotta", &bank.brick_crack_terracotta),
        ("brick_crack_stone", &bank.brick_crack_stone),
        ("brick_crack_metal", &bank.brick_crack_metal),
        ("brick_clang_steel_grate", &bank.brick_clang_steel_grate),
        ("brick_break_terracotta", &bank.brick_break_terracotta),
        ("brick_break_stone", &bank.brick_break_stone),
        ("brick_break_metal", &bank.brick_break_metal),
        ("laser_fire", &bank.laser_fire),
        ("pickup_oversized", &bank.pickup_oversized),
        ("pickup_laser", &bank.pickup_laser),
        ("pickup_bonus", &bank.pickup_bonus),
        ("pickup_multiball", &bank.pickup_multiball),
        ("pickup_repair", &bank.pickup_repair),
        ("ball_miss_soft", &bank.ball_miss_soft),
        ("ball_miss_life_lost", &bank.ball_miss_life_lost),
        ("sector_clear", &bank.sector_clear),
        ("game_over", &bank.game_over),
        ("ui_toggle", &bank.ui_toggle),
    ];

    for (name, clip) in all_clips {
        assert_eq!(clip.sample_rate, AUDIO_SAMPLE_RATE, "{name} sample rate");
        assert!(
            clip.samples.len() > 500,
            "{name} should have meaningful sample duration"
        );
        assert!(
            clip.samples.iter().all(|s| s.is_finite() && s.abs() <= 1.0),
            "{name} samples must be finite and normalized to [-1, 1]"
        );
        assert!(
            clip.peak_amplitude() >= 0.45,
            "{name} peak should be clearly audible"
        );
        assert!(clip.rms() > 0.02, "{name} RMS energy should be non-trivial");
        assert_eq!(
            clip.samples[0], 0.0,
            "{name} should start at zero to avoid clicks"
        );
        assert_eq!(
            *clip.samples.last().unwrap(),
            0.0,
            "{name} should end at zero to avoid clicks"
        );
    }

    // Key material & pickup SFX must be distinctly synthesized.
    assert_ne!(bank.wall_bounce.samples, bank.paddle_bounce.samples);
    assert_ne!(
        bank.brick_crack_stone.samples,
        bank.brick_crack_metal.samples
    );
    assert_ne!(
        bank.brick_crack_metal.samples,
        bank.brick_clang_steel_grate.samples
    );
    assert_ne!(
        bank.brick_break_terracotta.samples,
        bank.brick_break_stone.samples
    );
    assert_ne!(bank.pickup_oversized.samples, bank.pickup_laser.samples);
    assert_ne!(bank.pickup_bonus.samples, bank.pickup_multiball.samples);
    assert_ne!(bank.pickup_multiball.samples, bank.pickup_repair.samples);

    // Background loop is an exact 8-second stereo loop with zero-tapered seamless boundaries.
    let bgm = &bank.background_track;
    assert_eq!(bgm.sample_rate, AUDIO_SAMPLE_RATE);
    assert_eq!(bgm.interleaved_stereo.len() % 2, 0);
    assert!((bgm.duration_seconds() - 8.0).abs() < 1e-3);
    assert!(bgm.peak_amplitude() > 0.25 && bgm.peak_amplitude() <= 1.0);
    assert!(bgm.interleaved_stereo.iter().all(|s| s.is_finite()));
    assert!(bgm.interleaved_stereo[0].abs() < 1e-4);
    assert!(bgm.interleaved_stereo[1].abs() < 1e-4);
    let last_l = bgm.interleaved_stereo[bgm.interleaved_stereo.len() - 2];
    let last_r = bgm.interleaved_stereo[bgm.interleaved_stereo.len() - 1];
    assert!(last_l.abs() < 1e-3 && last_r.abs() < 1e-3);

    // WAV PCM16 encoders produce valid RIFF/WAVE headers and exact payload sizes.
    let mono_wav = encode_wav_pcm16_mono(&bank.wall_bounce.samples, AUDIO_SAMPLE_RATE);
    assert_eq!(&mono_wav[0..4], b"RIFF");
    assert_eq!(&mono_wav[8..12], b"WAVE");
    assert_eq!(mono_wav.len(), 44 + bank.wall_bounce.samples.len() * 2);

    let stereo_wav =
        encode_wav_pcm16_stereo(&bgm.interleaved_stereo[..256], AUDIO_SAMPLE_RATE);
    assert_eq!(&stereo_wav[0..4], b"RIFF");
    assert_eq!(&stereo_wav[8..12], b"WAVE");
    assert_eq!(stereo_wav.len(), 44 + 256 * 2);

    // Deterministic regeneration matches bit-for-bit.
    let second = SoundBank::generate();
    assert_eq!(bank.laser_fire.samples, second.laser_fire.samples);
    assert_eq!(bank.sector_clear.samples, second.sector_clear.samples);
}

#[test]
fn mixer_respects_mute_bgm_toggle_phase_ducking_stereo_pan_combo_pitch_and_voice_cap() {
    let bank = Arc::new(SoundBank::generate());

    // 1. Master mute silences both SFX and background audio completely while still aging voices.
    let mut muted_settings = AudioSettings::new();
    muted_settings.muted = true;
    let mut mixer = AudioMixer::new(Arc::clone(&bank), muted_settings, GamePhase::Playing);
    mixer.snap_gains();
    mixer.trigger_event(AudioEvent::centered(SoundEffect::LaserFire {
        volley_size: 2,
    }));
    assert_eq!(mixer.active_voice_count(), 1);
    let mut pcm = vec![0i16; 2048];
    mixer.render_stereo_i16(&mut pcm);
    assert!(
        pcm.iter().all(|&s| s == 0),
        "muted mixer must output complete silence"
    );
    // Render long enough for the ~108ms laser clip to expire naturally even while muted.
    let mut drain_buf = vec![0.0_f32; 16_000];
    mixer.render_stereo_f32(&mut drain_buf);
    assert_eq!(
        mixer.active_voice_count(),
        0,
        "muted SFX voices must finish naturally rather than queuing up until unmute"
    );

    // 2. Disabling background audio silences music while keeping SFX audible.
    let mut sfx_only = AudioSettings::new();
    sfx_only.music_enabled = false;
    let mut mixer = AudioMixer::new(Arc::clone(&bank), sfx_only, GamePhase::Playing);
    mixer.snap_gains();
    let mut idle_buf = vec![0.0_f32; 2048];
    mixer.render_stereo_f32(&mut idle_buf);
    assert!(
        idle_buf.iter().all(|&s| s == 0.0),
        "with BGM off and no active SFX, mixer must stay silent"
    );

    mixer.trigger_event(AudioEvent::panned(SoundEffect::WallBounce, -0.8));
    let mut left_buf = vec![0.0_f32; 2048];
    mixer.render_stereo_f32(&mut left_buf);
    let left_energy: f32 = left_buf.iter().step_by(2).map(|s| s * s).sum();
    let right_energy: f32 = left_buf.iter().skip(1).step_by(2).map(|s| s * s).sum();
    assert!(
        left_energy > right_energy * 2.0,
        "left-panned bounce should carry more energy in the left channel"
    );

    // 3. Background audio plays when enabled and ducks/freezes cursor cleanly when paused.
    let mut bgm_mixer = AudioMixer::new(Arc::clone(&bank), AudioSettings::new(), GamePhase::Playing);
    bgm_mixer.snap_gains();
    let mut bgm_play = vec![0.0_f32; 4096];
    bgm_mixer.render_stereo_f32(&mut bgm_play);
    let play_energy: f32 = bgm_play.iter().map(|s| s * s).sum();
    assert!(play_energy > 0.05, "enabled BGM should render audible audio");
    let cursor_after_play = bgm_mixer.music_frame_cursor();
    assert!(cursor_after_play > 0);

    bgm_mixer.update_settings(AudioSettings::new(), GamePhase::Paused);
    bgm_mixer.snap_gains();
    let mut bgm_paused = vec![0.0_f32; 1024];
    bgm_mixer.render_stereo_f32(&mut bgm_paused);
    assert_eq!(
        bgm_mixer.music_frame_cursor(),
        cursor_after_play,
        "music cursor should hold position while paused"
    );
    assert!(
        AudioSettings::new().effective_music_gain(GamePhase::Paused)
            < AudioSettings::new().effective_music_gain(GamePhase::Playing)
    );

    // 4. Higher combo scales BrickBreak pitch upward monotonically.
    assert!(combo_pitch_multiplier(1) < combo_pitch_multiplier(4));
    assert!(combo_pitch_multiplier(4) < combo_pitch_multiplier(8));
    assert!((combo_pitch_multiplier(8) - combo_pitch_multiplier(20)).abs() < 1e-5);

    // 5. Voice cap & soft-clipping prevent runaway polyphony or clipping overflow.
    let mut stress_mixer = AudioMixer::new(Arc::clone(&bank), sfx_only, GamePhase::Playing);
    stress_mixer.snap_gains();
    for i in 0..(MAX_MIXER_VOICES + 12) {
        stress_mixer.trigger_event(AudioEvent::centered(SoundEffect::BrickBreak {
            kind: BrickKind::RivetedMetal,
            combo: (i as u32 % 8) + 1,
        }));
    }
    assert_eq!(stress_mixer.active_voice_count(), MAX_MIXER_VOICES);
    let mut burst = vec![0.0_f32; 2048];
    stress_mixer.render_stereo_f32(&mut burst);
    assert!(burst.iter().all(|s| s.is_finite() && s.abs() <= 1.0));

    // Utility sanity checks.
    let (cl, cr) = constant_power_pan_gains(0.0);
    assert!((cl - cr).abs() < 1e-5);
    assert!(soft_clip(10.0) <= 1.0 && soft_clip(-10.0) >= -1.0);
    assert_eq!(soft_clip(f32::NAN), 0.0);
}

#[test]
fn game_state_emits_arcade_audio_events_for_gameplay_and_handles_mute_bgm_toggles_in_all_phases() {
    let mut state = GameState::new();
    assert!(!state.audio_settings.muted);
    assert!(state.audio_settings.music_enabled);

    // 1. Mute (M) and BGM (B) toggles work in Title, Serving, Playing, Paused, SectorClear, GameOver
    //    and survive restart/sector transitions.
    for phase in [
        GamePhase::Title,
        GamePhase::Serving,
        GamePhase::Playing,
        GamePhase::Paused,
        GamePhase::SectorClear,
        GamePhase::GameOver,
    ] {
        state.phase = phase;
        let prev_muted = state.audio_settings.muted;
        let prev_music = state.audio_settings.music_enabled;
        state.update(
            FIXED_TIMESTEP_DT,
            &InputState {
                mute_toggle_pressed: true,
                music_toggle_pressed: true,
                ..InputState::default()
            },
        );
        assert_eq!(
            state.audio_settings.muted, !prev_muted,
            "mute toggle should work in {phase:?}"
        );
        assert_eq!(
            state.audio_settings.music_enabled, !prev_music,
            "music toggle should work in {phase:?}"
        );
    }

    // Ensure settings persist across restart_game().
    state.audio_settings.muted = true;
    state.audio_settings.music_enabled = false;
    state.restart_game();
    assert!(state.audio_settings.muted);
    assert!(!state.audio_settings.music_enabled);
    state.audio_settings = AudioSettings::new();
    state.audio.clear();

    // 2. Ball launch emits BallLaunch.
    state.phase = GamePhase::Serving;
    state.update(
        FIXED_TIMESTEP_DT,
        &InputState {
            launch_or_fire: true,
            ..InputState::default()
        },
    );
    let launched_events = state.audio.drain();
    assert!(
        launched_events
            .iter()
            .any(|e| matches!(e.effect, SoundEffect::BallLaunch)),
        "serving ball should emit BallLaunch"
    );

    // 3. Left wall bounce emits left-panned WallBounce.
    state.bricks.clear();
    state.bricks.push(Brick::new(
        BrickKind::SteelGrate,
        Rect::new(state.playfield.right() - 80.0, state.playfield.top() + 20.0, 60.0, 24.0),
    ));
    state.bricks.push(Brick::new(
        BrickKind::Terracotta,
        Rect::new(state.playfield.right() - 80.0, state.playfield.top() + 60.0, 60.0, 24.0),
    ));
    state.balls = vec![Ball::free(
        Vec2::new(state.playfield.left() + 14.0, 320.0),
        Vec2::new(-480.0, -120.0),
    )];
    state.update(FIXED_TIMESTEP_DT, &InputState::default());
    let wall_events = state.audio.drain();
    let wall_ev = wall_events
        .iter()
        .find(|e| matches!(e.effect, SoundEffect::WallBounce))
        .expect("left wall hit should emit WallBounce");
    assert!(wall_ev.pan < 0.0, "left wall bounce should pan left");

    // 4. Paddle bounce emits PaddleBounce.
    state.balls = vec![Ball::free(
        Vec2::new(state.paddle.center_x() + 20.0, state.paddle.bounds.top() - 14.0),
        Vec2::new(0.0, 480.0),
    )];
    state.update(FIXED_TIMESTEP_DT, &InputState::default());
    let paddle_events = state.audio.drain();
    assert!(
        paddle_events
            .iter()
            .any(|e| matches!(e.effect, SoundEffect::PaddleBounce { .. })),
        "paddle bounce should emit PaddleBounce"
    );

    // 5. Multi-HP brick crack vs break + steel grate clang.
    let stone_rect = Rect::new(560.0, 260.0, 80.0, 28.0);
    let metal_rect = Rect::new(720.0, 260.0, 80.0, 28.0);
    state.bricks = vec![
        Brick::new(BrickKind::ReinforcedStone, stone_rect), // 2 HP
        Brick::new(BrickKind::SteelGrate, metal_rect),      // indestructible
    ];
    // First hit on 2-HP stone -> BrickCrack.
    state.balls = vec![Ball::free(
        Vec2::new(stone_rect.center().x, stone_rect.bottom() + 14.0),
        Vec2::new(0.0, -520.0),
    )];
    state.update(FIXED_TIMESTEP_DT, &InputState::default());
    let crack_events = state.audio.drain();
    assert!(
        crack_events.iter().any(|e| matches!(
            e.effect,
            SoundEffect::BrickCrack {
                kind: BrickKind::ReinforcedStone
            }
        )),
        "damaging multi-HP stone brick should emit BrickCrack"
    );

    // Second hit destroys the final destructible brick -> BrickBreak + SectorClear!
    state.balls = vec![Ball::free(
        Vec2::new(stone_rect.center().x, stone_rect.bottom() + 14.0),
        Vec2::new(0.0, -520.0),
    )];
    state.update(FIXED_TIMESTEP_DT, &InputState::default());
    let break_events = state.audio.drain();
    assert!(
        break_events.iter().any(|e| matches!(
            e.effect,
            SoundEffect::BrickBreak {
                kind: BrickKind::ReinforcedStone,
                ..
            }
        )),
        "destroying stone brick should emit BrickBreak"
    );
    assert!(
        break_events
            .iter()
            .any(|e| matches!(e.effect, SoundEffect::SectorClear)),
        "clearing last destructible brick should emit SectorClear"
    );

    // 6. Power-up pickup & Laser fire events.
    state.restart_game();
    state.phase = GamePhase::Playing;
    state.balls = vec![Ball::free(Vec2::new(640.0, 420.0), Vec2::new(100.0, -320.0))];
    state.audio.clear();
    let pickup_pos = Vec2::new(state.paddle.center_x(), state.paddle.bounds.top() - 4.0);
    state.spawn_powerup(PowerUpKind::LaserExt, pickup_pos);
    state.update(FIXED_TIMESTEP_DT, &InputState::default());
    let pickup_events = state.audio.drain();
    assert!(
        pickup_events.iter().any(|e| matches!(
            e.effect,
            SoundEffect::PowerUpPickup {
                kind: PowerUpKind::LaserExt
            }
        )),
        "collecting falling power-up should emit PowerUpPickup"
    );

    state.update(
        FIXED_TIMESTEP_DT,
        &InputState {
            launch_or_fire: true,
            ..InputState::default()
        },
    );
    let laser_events = state.audio.drain();
    assert!(
        laser_events
            .iter()
            .any(|e| matches!(e.effect, SoundEffect::LaserFire { volley_size } if volley_size >= 2)),
        "firing active LASER [EXT] should emit LaserFire"
    );

    // 7. Final life miss emits BallMiss { life_lost: true } + GameOver.
    state.integrity = 1;
    state.balls = vec![Ball::free(
        Vec2::new(640.0, state.playfield.miss_line_y() + 8.0),
        Vec2::new(0.0, 420.0),
    )];
    state.audio.clear();
    state.update(FIXED_TIMESTEP_DT, &InputState::default());
    let over_events = state.audio.drain();
    assert!(
        over_events
            .iter()
            .any(|e| matches!(e.effect, SoundEffect::BallMiss { life_lost: true })),
        "losing final ball should emit BallMiss(life_lost: true)"
    );
    assert!(
        over_events
            .iter()
            .any(|e| matches!(e.effect, SoundEffect::GameOver)),
        "depleting System Integrity should emit GameOver"
    );

    // Pan helper maps left edge negative, center zero, right edge positive.
    assert!(playfield_pan(state.playfield.left(), &state.playfield) < 0.0);
    assert!(playfield_pan(state.playfield.area.center().x, &state.playfield).abs() < 1e-5);
    assert!(playfield_pan(state.playfield.right(), &state.playfield) > 0.0);
}

#[test]
fn silent_audio_engine_and_disable_env_parser_behave_safely() {
    assert!(is_audio_disabled_value(Some("1")));
    assert!(is_audio_disabled_value(Some("true")));
    assert!(is_audio_disabled_value(Some(" YES ")));
    assert!(is_audio_disabled_value(Some("on")));
    assert!(!is_audio_disabled_value(Some("0")));
    assert!(!is_audio_disabled_value(Some("false")));
    assert!(!is_audio_disabled_value(Some("")));
    assert!(!is_audio_disabled_value(None));

    let engine = AudioEngine::start_silent();
    assert_eq!(engine.backend_kind(), AudioBackendKind::Silent);
    assert_eq!(engine.backend_name(), "silent");
    assert!(!engine.is_hardware_active());
    engine.push_event(AudioEvent::centered(SoundEffect::WallBounce));
    engine.push_events([
        AudioEvent::centered(SoundEffect::LaserFire { volley_size: 2 }),
        AudioEvent::centered(SoundEffect::SectorClear),
    ]);
    engine.sync_settings(AudioSettings::new(), GamePhase::Playing);
    drop(engine);
}
