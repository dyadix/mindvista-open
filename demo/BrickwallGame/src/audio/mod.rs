//! Cross-platform arcade audio subsystem: sound events, settings/mute toggles,
//! deterministic procedural PCM synthesis, real-time polyphonic stereo mixing,
//! and native desktop playback backends (Linux PulseAudio/ALSA, Windows winmm,
//! macOS AudioToolbox).
//!
//! Pure audio simulation state (`AudioSettings`, `SoundEffect`, `AudioEventQueue`),
//! synthesis (`SoundBank`, `BackgroundTrack`), and mixing (`AudioMixer`) have zero
//! OS/GPU dependencies and are compiled and tested under both default and
//! `--no-default-features` builds.

pub mod backend;
pub mod mixer;
pub mod synth;

pub use backend::{AUDIO_DISABLE_ENV, AudioBackendKind, AudioEngine};
pub use mixer::{
    AUDIO_CHANNELS, AUDIO_SAMPLE_RATE, AudioMixer, MAX_MIXER_VOICES, Voice, combo_pitch_multiplier,
    constant_power_pan_gains, soft_clip,
};
pub use synth::{
    BackgroundTrack, SoundBank, SoundClip, encode_wav_pcm16_mono, encode_wav_pcm16_stereo,
};

use std::collections::VecDeque;

use crate::game::GamePhase;
use crate::levels::BrickKind;
use crate::physics::PlayfieldBounds;
use crate::powerups::PowerUpKind;

/// Maximum number of queued audio events retained between simulation drains.
pub const MAX_PENDING_AUDIO_EVENTS: usize = 64;
/// Default master audio gain (`[0.0, 1.0]`).
pub const DEFAULT_MASTER_VOLUME: f32 = 0.82;
/// Default arcade sound-effects bus gain (`[0.0, 1.0]`).
pub const DEFAULT_SFX_VOLUME: f32 = 0.92;
/// Default optional background audio bus gain (`[0.0, 1.0]`).
pub const DEFAULT_MUSIC_VOLUME: f32 = 0.34;
/// Subtle stereo panning spread for playfield-located sounds (`[-0.55, +0.55]`).
pub const PLAYFIELD_STEREO_PAN_RANGE: f32 = 0.55;

/// User-configurable audio preferences including master mute and optional background audio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioSettings {
    /// Master mute toggle (`M` key) silencing both SFX and background audio.
    pub muted: bool,
    /// Optional looping background audio toggle (`B` key).
    pub music_enabled: bool,
    /// Master output volume multiplier in `[0.0, 1.0]`.
    pub master_volume: f32,
    /// Sound effects bus gain in `[0.0, 1.0]`.
    pub sfx_volume: f32,
    /// Background audio bus gain in `[0.0, 1.0]`.
    pub music_volume: f32,
}

impl AudioSettings {
    /// Creates default desktop audio settings (unmuted, optional background audio enabled).
    pub const fn new() -> Self {
        Self {
            muted: false,
            music_enabled: true,
            master_volume: DEFAULT_MASTER_VOLUME,
            sfx_volume: DEFAULT_SFX_VOLUME,
            music_volume: DEFAULT_MUSIC_VOLUME,
        }
    }

    /// Toggles master mute and returns the new `muted` state.
    pub fn toggle_mute(&mut self) -> bool {
        self.muted = !self.muted;
        self.muted
    }

    /// Toggles optional background audio and returns the new `music_enabled` state.
    pub fn toggle_music(&mut self) -> bool {
        self.music_enabled = !self.music_enabled;
        self.music_enabled
    }

    /// Returns a sanitized copy with finite gains clamped into `[0.0, 1.0]`.
    pub fn sanitized(self) -> Self {
        let clamp01 = |v: f32, fallback: f32| -> f32 {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                fallback
            }
        };
        Self {
            muted: self.muted,
            music_enabled: self.music_enabled,
            master_volume: clamp01(self.master_volume, DEFAULT_MASTER_VOLUME),
            sfx_volume: clamp01(self.sfx_volume, DEFAULT_SFX_VOLUME),
            music_volume: clamp01(self.music_volume, DEFAULT_MUSIC_VOLUME),
        }
    }

    /// Effective SFX bus gain after applying master volume and mute state.
    pub fn effective_sfx_gain(self) -> f32 {
        let s = self.sanitized();
        if s.muted {
            0.0
        } else {
            s.master_volume * s.sfx_volume
        }
    }

    /// Effective background audio gain after applying mute, `music_enabled`, and phase ducking.
    pub fn effective_music_gain(self, phase: GamePhase) -> f32 {
        let s = self.sanitized();
        if s.muted || !s.music_enabled {
            return 0.0;
        }
        let phase_duck = match phase {
            GamePhase::Playing => 1.0,
            GamePhase::Serving => 0.85,
            GamePhase::SectorClear => 0.65,
            GamePhase::Title => 0.55,
            GamePhase::Paused => 0.30,
            GamePhase::GameOver => 0.25,
        };
        s.master_volume * s.music_volume * phase_duck
    }

    /// Short uppercase status badge for the industrial HUD.
    pub const fn hud_status_label(self) -> &'static str {
        if self.muted {
            "MUTED"
        } else if self.music_enabled {
            "ON"
        } else {
            "SFX ONLY"
        }
    }

    /// Short uppercase background audio status label for HUD/overlays.
    pub const fn music_status_label(self) -> &'static str {
        if self.muted || !self.music_enabled {
            "OFF"
        } else {
            "ON"
        }
    }
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self::new()
    }
}

/// Semantic arcade sound effects emitted by gameplay simulation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SoundEffect {
    /// Ball ricochet off the left, right, or top metallic playfield wall.
    WallBounce,
    /// Ball bounce off the player paddle with normalized hit offset in `[-1.0, 1.0]`.
    PaddleBounce { hit_offset: f32 },
    /// Ball launched/served upward from the paddle.
    BallLaunch,
    /// Non-destroying brick hit (cracked multi-HP stone/metal or indestructible steel grate clang).
    BrickCrack { kind: BrickKind },
    /// Brick destroyed/shattered with active combo multiplier for harmonic pitch climb.
    BrickBreak { kind: BrickKind, combo: u32 },
    /// Paddle-mounted `LASER [EXT]` volley fired (`volley_size` is bolts in the volley).
    LaserFire { volley_size: u8 },
    /// Falling arcade power-up collected by the paddle.
    PowerUpPickup { kind: PowerUpKind },
    /// Ball exited through the bottom miss zone (`life_lost` true when final ball lost).
    BallMiss { life_lost: bool },
    /// All destructible bricks in the active sector cleared.
    SectorClear,
    /// System Integrity depleted (Game Over).
    GameOver,
    /// Subtle crisp tactile click for UI/pause/mute feedback.
    UiToggle,
}

/// Spatialized audio cue queued by pure game logic for playback by the audio engine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioEvent {
    pub effect: SoundEffect,
    /// Stereo pan in `[-1.0, 1.0]` (`-1.0` = hard left, `0.0` = center, `1.0` = hard right).
    pub pan: f32,
}

impl AudioEvent {
    pub fn centered(effect: SoundEffect) -> Self {
        Self { effect, pan: 0.0 }
    }

    pub fn panned(effect: SoundEffect, pan: f32) -> Self {
        let clamped = if pan.is_finite() {
            pan.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        Self {
            effect,
            pan: clamped,
        }
    }
}

/// Maps a virtual X coordinate inside `playfield` into a comfortable stereo pan value.
pub fn playfield_pan(x: f32, playfield: &PlayfieldBounds) -> f32 {
    if !x.is_finite() || !playfield.area.width.is_finite() || playfield.area.width <= f32::EPSILON {
        return 0.0;
    }
    let normalized = ((x - playfield.area.center().x) / (playfield.area.width * 0.5)).clamp(-1.0, 1.0);
    normalized * PLAYFIELD_STEREO_PAN_RANGE
}

/// Bounded queue of audio events emitted during fixed-timestep simulation steps.
#[derive(Debug, Clone, Default)]
pub struct AudioEventQueue {
    pending: VecDeque<AudioEvent>,
    total_emitted: u64,
}

impl AudioEventQueue {
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends an audio event, evicting the oldest entry if the queue is at capacity.
    pub fn push(&mut self, event: AudioEvent) {
        if self.pending.len() >= MAX_PENDING_AUDIO_EVENTS {
            self.pending.pop_front();
        }
        self.pending.push_back(event);
        self.total_emitted = self.total_emitted.saturating_add(1);
    }

    /// Convenience helper pushing a centered (pan = 0.0) sound effect.
    pub fn push_centered(&mut self, effect: SoundEffect) {
        self.push(AudioEvent::centered(effect));
    }

    /// Convenience helper pushing a sound effect panned according to playfield X position.
    pub fn push_at_x(&mut self, effect: SoundEffect, x: f32, playfield: &PlayfieldBounds) {
        self.push(AudioEvent::panned(effect, playfield_pan(x, playfield)));
    }

    /// Drains and returns all pending audio events in FIFO order.
    pub fn drain(&mut self) -> Vec<AudioEvent> {
        self.pending.drain(..).collect()
    }

    /// Inspects queued events without consuming them (useful for headless assertions).
    pub fn pending(&self) -> &VecDeque<AudioEvent> {
        &self.pending
    }

    /// Number of unconsumed events currently queued.
    pub fn len(&self) -> usize {
        self.pending.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Cumulative count of audio events emitted since creation.
    pub const fn total_emitted(&self) -> u64 {
        self.total_emitted
    }

    /// Discards all unconsumed pending events.
    pub fn clear(&mut self) {
        self.pending.clear();
    }
}
