//! Pure-Rust real-time polyphonic stereo audio mixer.
//!
//! Renders overlapping arcade SFX voices (with linear-interpolated pitch scaling and
//! constant-power stereo panning) plus the optional seamless looping background audio track
//! with click-free gain smoothing and soft-clip limiting.

use std::sync::Arc;

use crate::audio::synth::{SoundBank, SoundClip};
use crate::audio::{AudioEvent, AudioSettings, SoundEffect};
use crate::game::GamePhase;
use crate::levels::BrickKind;
use crate::powerups::PowerUpKind;

/// Canonical audio synthesis & output sample rate in Hz.
pub const AUDIO_SAMPLE_RATE: u32 = 44_100;
/// Stereo output channel count (left, right).
pub const AUDIO_CHANNELS: u16 = 2;
/// Maximum simultaneous active SFX voices before oldest-voice stealing engages.
pub const MAX_MIXER_VOICES: usize = 32;

/// Gain smoothing coefficient per sample (~8 ms convergence at 44.1 kHz) to prevent clicks/pops.
const GAIN_SMOOTH_ALPHA: f32 = 0.008;

/// Maps an active brick-break combo multiplier (`1..=8`) to a musical ascending pitch ratio.
pub fn combo_pitch_multiplier(combo: u32) -> f32 {
    let steps = combo.saturating_sub(1).min(7) as f32;
    // Climb cleanly up a perfect fifth across a 1x..8x combo streak (~1 semitone per step, capped at ~1.50x).
    2.0_f32.powf(steps / 12.0).clamp(1.0, 1.55)
}

/// Computes constant-power stereo pan gains `(left, right)` for `pan` in `[-1.0, 1.0]`.
pub fn constant_power_pan_gains(pan: f32) -> (f32, f32) {
    let p = if pan.is_finite() {
        pan.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let angle = (p + 1.0) * 0.25 * std::f32::consts::PI;
    (angle.cos(), angle.sin())
}

/// Smooth soft-clipping limiter preventing harsh digital distortion during multi-ball bursts.
#[inline]
pub fn soft_clip(sample: f32) -> f32 {
    if !sample.is_finite() {
        return 0.0;
    }
    if sample.abs() <= 0.85 {
        sample
    } else {
        sample.tanh()
    }
}

/// Identifier indexing one clip in [`SoundBank`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipId {
    WallBounce,
    PaddleBounce,
    BallLaunch,
    BrickCrackTerracotta,
    BrickCrackStone,
    BrickCrackMetal,
    BrickClangSteelGrate,
    BrickBreakTerracotta,
    BrickBreakStone,
    BrickBreakMetal,
    LaserFire,
    PickupOversized,
    PickupLaser,
    PickupBonus,
    PickupMultiBall,
    PickupRepair,
    BallMissSoft,
    BallMissLifeLost,
    SectorClear,
    GameOver,
    UiToggle,
}

impl SoundBank {
    pub fn clip(&self, id: ClipId) -> &SoundClip {
        match id {
            ClipId::WallBounce => &self.wall_bounce,
            ClipId::PaddleBounce => &self.paddle_bounce,
            ClipId::BallLaunch => &self.ball_launch,
            ClipId::BrickCrackTerracotta => &self.brick_crack_terracotta,
            ClipId::BrickCrackStone => &self.brick_crack_stone,
            ClipId::BrickCrackMetal => &self.brick_crack_metal,
            ClipId::BrickClangSteelGrate => &self.brick_clang_steel_grate,
            ClipId::BrickBreakTerracotta => &self.brick_break_terracotta,
            ClipId::BrickBreakStone => &self.brick_break_stone,
            ClipId::BrickBreakMetal => &self.brick_break_metal,
            ClipId::LaserFire => &self.laser_fire,
            ClipId::PickupOversized => &self.pickup_oversized,
            ClipId::PickupLaser => &self.pickup_laser,
            ClipId::PickupBonus => &self.pickup_bonus,
            ClipId::PickupMultiBall => &self.pickup_multiball,
            ClipId::PickupRepair => &self.pickup_repair,
            ClipId::BallMissSoft => &self.ball_miss_soft,
            ClipId::BallMissLifeLost => &self.ball_miss_life_lost,
            ClipId::SectorClear => &self.sector_clear,
            ClipId::GameOver => &self.game_over,
            ClipId::UiToggle => &self.ui_toggle,
        }
    }
}

/// Active polyphonic SFX playback voice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Voice {
    pub clip_id: ClipId,
    pub position: f32,
    pub pitch_rate: f32,
    pub gain: f32,
    pub pan_left: f32,
    pub pan_right: f32,
    pub age_order: u64,
}

/// Real-time stereo mixer rendering SFX voices and looping background audio.
#[derive(Debug, Clone)]
pub struct AudioMixer {
    bank: Arc<SoundBank>,
    voices: Vec<Voice>,
    next_voice_order: u64,
    music_frame_cursor: usize,
    settings: AudioSettings,
    phase: GamePhase,
    current_sfx_gain: f32,
    current_music_gain: f32,
}

impl AudioMixer {
    pub fn new(bank: Arc<SoundBank>, settings: AudioSettings, phase: GamePhase) -> Self {
        let sfx_gain = settings.effective_sfx_gain();
        let music_gain = settings.effective_music_gain(phase);
        Self {
            bank,
            voices: Vec::with_capacity(MAX_MIXER_VOICES),
            next_voice_order: 0,
            music_frame_cursor: 0,
            settings,
            phase,
            current_sfx_gain: sfx_gain,
            current_music_gain: music_gain,
        }
    }

    pub fn settings(&self) -> AudioSettings {
        self.settings
    }

    pub fn phase(&self) -> GamePhase {
        self.phase
    }

    pub fn active_voice_count(&self) -> usize {
        self.voices.len()
    }

    pub fn music_frame_cursor(&self) -> usize {
        self.music_frame_cursor
    }

    pub fn bank(&self) -> &SoundBank {
        &self.bank
    }

    /// Updates target mute/volume/music preferences and active game phase.
    pub fn update_settings(&mut self, settings: AudioSettings, phase: GamePhase) {
        self.settings = settings.sanitized();
        self.phase = phase;
    }

    /// Immediately snaps smoothed gains to target levels (useful for deterministic tests or reset).
    pub fn snap_gains(&mut self) {
        self.current_sfx_gain = self.settings.effective_sfx_gain();
        self.current_music_gain = self.settings.effective_music_gain(self.phase);
    }

    /// Triggers a spatialized [`AudioEvent`] on a polyphonic voice.
    pub fn trigger_event(&mut self, event: AudioEvent) {
        let (clip_id, pitch_rate, base_gain) = resolve_effect_voice(event.effect);
        let (pan_left, pan_right) = constant_power_pan_gains(event.pan);

        let voice = Voice {
            clip_id,
            position: 0.0,
            pitch_rate: pitch_rate.clamp(0.5, 2.0),
            gain: base_gain,
            pan_left,
            pan_right,
            age_order: self.next_voice_order,
        };
        self.next_voice_order = self.next_voice_order.saturating_add(1);

        if self.voices.len() >= MAX_MIXER_VOICES {
            // Steal oldest active voice so rapid multi-ball/laser action never drops fresh impacts.
            if let Some((oldest_idx, _)) = self
                .voices
                .iter()
                .enumerate()
                .min_by_key(|(_, v)| v.age_order)
            {
                self.voices[oldest_idx] = voice;
            }
        } else {
            self.voices.push(voice);
        }
    }

    /// Renders interleaved stereo `f32` PCM frames into `out` (`out.len()` must be even).
    pub fn render_stereo_f32(&mut self, out: &mut [f32]) {
        let frames = out.len() / 2;
        let target_sfx = self.settings.effective_sfx_gain();
        let target_music = self.settings.effective_music_gain(self.phase);
        let music_frames = self.bank.background_track.frame_count();
        let music_buf = &self.bank.background_track.interleaved_stereo;

        for frame_idx in 0..frames {
            // Smooth gain changes to eliminate clicks when muting/unmuting or pausing.
            self.current_sfx_gain += (target_sfx - self.current_sfx_gain) * GAIN_SMOOTH_ALPHA;
            self.current_music_gain += (target_music - self.current_music_gain) * GAIN_SMOOTH_ALPHA;
            if target_sfx == 0.0 && self.current_sfx_gain < 1e-5 {
                self.current_sfx_gain = 0.0;
            }
            if target_music == 0.0 && self.current_music_gain < 1e-5 {
                self.current_music_gain = 0.0;
            }

            let mut mix_l = 0.0_f32;
            let mut mix_r = 0.0_f32;

            // Optional looping background audio
            if music_frames > 0 {
                if self.current_music_gain > 0.0 {
                    let base = self.music_frame_cursor * 2;
                    mix_l += music_buf[base] * self.current_music_gain;
                    mix_r += music_buf[base + 1] * self.current_music_gain;
                }
                // Advance loop cursor continuously while music is enabled and not paused.
                if self.settings.music_enabled && !self.settings.muted && self.phase != GamePhase::Paused {
                    self.music_frame_cursor = (self.music_frame_cursor + 1) % music_frames;
                }
            }

            // Active polyphonic SFX voices (always advance positions even if muted so cues expire naturally).
            let mut i = 0;
            while i < self.voices.len() {
                let voice = &mut self.voices[i];
                let clip = self.bank.clip(voice.clip_id);
                let idx = voice.position as usize;
                if idx >= clip.samples.len() {
                    self.voices.swap_remove(i);
                    continue;
                }

                if self.current_sfx_gain > 0.0 {
                    let frac = voice.position - idx as f32;
                    let s0 = clip.samples[idx];
                    let s1 = clip.samples.get(idx + 1).copied().unwrap_or(0.0);
                    let sample = (s0 + (s1 - s0) * frac) * voice.gain * self.current_sfx_gain;
                    mix_l += sample * voice.pan_left;
                    mix_r += sample * voice.pan_right;
                }

                voice.position += voice.pitch_rate;
                if voice.position as usize >= clip.samples.len() {
                    self.voices.swap_remove(i);
                } else {
                    i += 1;
                }
            }

            out[frame_idx * 2] = soft_clip(mix_l);
            out[frame_idx * 2 + 1] = soft_clip(mix_r);
        }
    }

    /// Renders interleaved stereo signed 16-bit PCM frames into `out` (`out.len()` must be even).
    pub fn render_stereo_i16(&mut self, out: &mut [i16]) {
        let mut scratch = vec![0.0_f32; out.len()];
        self.render_stereo_f32(&mut scratch);
        for (dst, &src) in out.iter_mut().zip(scratch.iter()) {
            *dst = (src.clamp(-1.0, 1.0) * 32767.0).round().clamp(-32768.0, 32767.0) as i16;
        }
    }
}

fn resolve_effect_voice(effect: SoundEffect) -> (ClipId, f32, f32) {
    match effect {
        SoundEffect::WallBounce => (ClipId::WallBounce, 1.0, 0.56),
        SoundEffect::PaddleBounce { hit_offset } => {
            let offset = if hit_offset.is_finite() {
                hit_offset.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            // Edge hits bounce slightly brighter than dead-center paddle returns.
            let pitch = 0.96 + offset.abs() * 0.14;
            (ClipId::PaddleBounce, pitch, 0.72)
        }
        SoundEffect::BallLaunch => (ClipId::BallLaunch, 1.0, 0.68),
        SoundEffect::BrickCrack { kind } => match kind {
            BrickKind::Terracotta => (ClipId::BrickCrackTerracotta, 1.0, 0.64),
            BrickKind::ReinforcedStone => (ClipId::BrickCrackStone, 1.0, 0.70),
            BrickKind::RivetedMetal => (ClipId::BrickCrackMetal, 1.0, 0.70),
            BrickKind::SteelGrate => (ClipId::BrickClangSteelGrate, 1.0, 0.54),
        },
        SoundEffect::BrickBreak { kind, combo } => {
            let pitch = combo_pitch_multiplier(combo);
            match kind {
                BrickKind::Terracotta => (ClipId::BrickBreakTerracotta, pitch, 0.72),
                BrickKind::ReinforcedStone => (ClipId::BrickBreakStone, pitch * 0.96, 0.78),
                BrickKind::RivetedMetal => (ClipId::BrickBreakMetal, pitch * 0.94, 0.80),
                BrickKind::SteelGrate => (ClipId::BrickClangSteelGrate, pitch, 0.56),
            }
        }
        SoundEffect::LaserFire { volley_size } => {
            // Slight lower harmonic weight on wider stacked laser volleys.
            let pitch = match volley_size {
                0..=1 => 1.06,
                2 => 1.00,
                _ => 0.94,
            };
            (ClipId::LaserFire, pitch, 0.52)
        }
        SoundEffect::PowerUpPickup { kind } => {
            let clip = match kind {
                PowerUpKind::OversizedBeam => ClipId::PickupOversized,
                PowerUpKind::LaserExt => ClipId::PickupLaser,
                PowerUpKind::BonusScore => ClipId::PickupBonus,
                PowerUpKind::MultiBall => ClipId::PickupMultiBall,
                PowerUpKind::IntegrityRepair => ClipId::PickupRepair,
            };
            (clip, 1.0, 0.78)
        }
        SoundEffect::BallMiss { life_lost } => {
            if life_lost {
                (ClipId::BallMissLifeLost, 1.0, 0.76)
            } else {
                (ClipId::BallMissSoft, 1.0, 0.54)
            }
        }
        SoundEffect::SectorClear => (ClipId::SectorClear, 1.0, 0.84),
        SoundEffect::GameOver => (ClipId::GameOver, 1.0, 0.82),
        SoundEffect::UiToggle => (ClipId::UiToggle, 1.0, 0.44),
    }
}
