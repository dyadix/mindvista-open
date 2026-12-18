//! Deterministic procedural arcade PCM sound effects & looping industrial background track.
//!
//! All audio assets are synthesized mathematically into 44.1 kHz `f32` PCM buffers at startup
//! so the compiled binary remains completely self-contained without external `.wav`/`.ogg` files.

use std::f32::consts::TAU;

use crate::audio::mixer::AUDIO_SAMPLE_RATE;

/// Pre-synthesized mono `f32` PCM sound clip in `[-1.0, 1.0]`.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundClip {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
}

impl SoundClip {
    pub fn duration_seconds(&self) -> f32 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.samples.len() as f32 / self.sample_rate as f32
        }
    }

    pub fn peak_amplitude(&self) -> f32 {
        self.samples
            .iter()
            .copied()
            .map(f32::abs)
            .fold(0.0_f32, f32::max)
    }

    /// Normalized RMS energy for testing audibility and relative loudness.
    pub fn rms(&self) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let sum_sq: f32 = self.samples.iter().map(|&s| s * s).sum();
        (sum_sq / self.samples.len() as f32).sqrt()
    }
}

/// Seamless looping stereo `f32` PCM background audio track (`[L0, R0, L1, R1, ...]`).
#[derive(Debug, Clone, PartialEq)]
pub struct BackgroundTrack {
    pub sample_rate: u32,
    /// Interleaved stereo samples (`len == frame_count * 2`).
    pub interleaved_stereo: Vec<f32>,
}

impl BackgroundTrack {
    pub fn frame_count(&self) -> usize {
        self.interleaved_stereo.len() / 2
    }

    pub fn duration_seconds(&self) -> f32 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.frame_count() as f32 / self.sample_rate as f32
        }
    }

    pub fn peak_amplitude(&self) -> f32 {
        self.interleaved_stereo
            .iter()
            .copied()
            .map(f32::abs)
            .fold(0.0_f32, f32::max)
    }
}

/// Complete bank of pre-synthesized arcade sound effects and optional background audio.
#[derive(Debug, Clone)]
pub struct SoundBank {
    pub wall_bounce: SoundClip,
    pub paddle_bounce: SoundClip,
    pub ball_launch: SoundClip,
    pub brick_crack_terracotta: SoundClip,
    pub brick_crack_stone: SoundClip,
    pub brick_crack_metal: SoundClip,
    pub brick_clang_steel_grate: SoundClip,
    pub brick_break_terracotta: SoundClip,
    pub brick_break_stone: SoundClip,
    pub brick_break_metal: SoundClip,
    pub laser_fire: SoundClip,
    pub pickup_oversized: SoundClip,
    pub pickup_laser: SoundClip,
    pub pickup_bonus: SoundClip,
    pub pickup_multiball: SoundClip,
    pub pickup_repair: SoundClip,
    pub ball_miss_soft: SoundClip,
    pub ball_miss_life_lost: SoundClip,
    pub sector_clear: SoundClip,
    pub game_over: SoundClip,
    pub ui_toggle: SoundClip,
    pub background_track: BackgroundTrack,
}

impl SoundBank {
    /// Generates all procedural arcade SFX and the looping background track deterministically.
    pub fn generate() -> Self {
        let sr = AUDIO_SAMPLE_RATE;
        Self {
            wall_bounce: synth_wall_bounce(sr),
            paddle_bounce: synth_paddle_bounce(sr),
            ball_launch: synth_ball_launch(sr),
            brick_crack_terracotta: synth_brick_crack_terracotta(sr),
            brick_crack_stone: synth_brick_crack_stone(sr),
            brick_crack_metal: synth_brick_crack_metal(sr),
            brick_clang_steel_grate: synth_brick_clang_steel_grate(sr),
            brick_break_terracotta: synth_brick_break_terracotta(sr),
            brick_break_stone: synth_brick_break_stone(sr),
            brick_break_metal: synth_brick_break_metal(sr),
            laser_fire: synth_laser_fire(sr),
            pickup_oversized: synth_pickup_arpeggio(sr, &[523.25, 659.25, 783.99], 0.068, false),
            pickup_laser: synth_pickup_arpeggio(sr, &[587.33, 880.00, 1174.66], 0.064, true),
            pickup_bonus: synth_pickup_arpeggio(sr, &[659.25, 987.77, 1318.51], 0.072, false),
            pickup_multiball: synth_pickup_arpeggio(
                sr,
                &[523.25, 659.25, 783.99, 1046.50],
                0.056,
                false,
            ),
            pickup_repair: synth_pickup_arpeggio(
                sr,
                &[349.23, 440.00, 523.25, 698.46],
                0.070,
                false,
            ),
            ball_miss_soft: synth_ball_miss(sr, false),
            ball_miss_life_lost: synth_ball_miss(sr, true),
            sector_clear: synth_sector_clear(sr),
            game_over: synth_game_over(sr),
            ui_toggle: synth_ui_toggle(sr),
            background_track: synth_industrial_background_track(sr),
        }
    }
}

/// Deterministic xorshift64 noise generator for procedural percussion, debris crunch, and sparks.
struct NoiseGen {
    state: u64,
}

impl NoiseGen {
    const fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed },
        }
    }

    fn next_f32(&mut self) -> f32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        let unit = ((x >> 40) as u32) as f32 / ((1u32 << 24) as f32);
        unit * 2.0 - 1.0
    }
}

/// Smooth triangle wave in `[-1.0, 1.0]` for `phase` in radians.
#[inline]
fn triangle_wave(phase: f32) -> f32 {
    let p = (phase / TAU).rem_euclid(1.0);
    if p < 0.25 {
        p * 4.0
    } else if p < 0.75 {
        2.0 - p * 4.0
    } else {
        p * 4.0 - 4.0
    }
}

/// Soft-edged arcade pulse wave (band-limited feel via sine-blended tanh) in `[-1.0, 1.0]`.
#[inline]
fn soft_square(phase: f32, drive: f32) -> f32 {
    (phase.sin() * drive).tanh()
}

/// Band-softened sawtooth harmonic sum (first 4 harmonics) in roughly `[-1.0, 1.0]`.
#[inline]
fn warm_saw(phase: f32) -> f32 {
    (phase.sin()
        + 0.5 * (2.0 * phase).sin()
        + 0.33 * (3.0 * phase).sin()
        + 0.22 * (4.0 * phase).sin())
        * 0.58
}

/// Fast attack + exponential decay envelope with clean fade-out to zero at the clip tail.
#[inline]
fn ad_envelope(t: f32, duration: f32, attack: f32, decay_rate: f32) -> f32 {
    let atk = if attack > 0.0 {
        (t / attack).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let tail_fade = ((duration - t) / 0.008).clamp(0.0, 1.0);
    atk * (-t * decay_rate).exp() * tail_fade
}

fn finalize_clip(sample_rate: u32, mut samples: Vec<f32>, target_peak: f32) -> SoundClip {
    let peak = samples
        .iter()
        .copied()
        .map(f32::abs)
        .fold(0.0_f32, f32::max);
    if peak > 1e-5 {
        let scale = target_peak / peak;
        for s in &mut samples {
            *s = (*s * scale).clamp(-1.0, 1.0);
        }
    }
    // Guarantee zero-crossed endpoints to eliminate click artifacts.
    if let Some(first) = samples.first_mut() {
        *first = 0.0;
    }
    if let Some(last) = samples.last_mut() {
        *last = 0.0;
    }
    SoundClip {
        sample_rate,
        samples,
    }
}

fn synth_wall_bounce(sr: u32) -> SoundClip {
    let duration = 0.062_f32;
    let count = (duration * sr as f32) as usize;
    let dt = 1.0 / sr as f32;
    let mut samples = Vec::with_capacity(count);
    let mut phase = 0.0_f32;
    let mut overtone_phase = 0.0_f32;

    for i in 0..count {
        let t = i as f32 * dt;
        let u = t / duration;
        let freq = 690.0 - 250.0 * u.powf(0.65);
        phase += TAU * freq * dt;
        overtone_phase += TAU * (freq * 2.18) * dt;

        let body = phase.sin() * 0.72 + triangle_wave(phase) * 0.28;
        let metallic = overtone_phase.sin() * 0.24 * (-t * 72.0).exp();
        let env = ad_envelope(t, duration, 0.002, 46.0);
        samples.push((body + metallic) * env);
    }
    finalize_clip(sr, samples, 0.78)
}

fn synth_paddle_bounce(sr: u32) -> SoundClip {
    let duration = 0.092_f32;
    let count = (duration * sr as f32) as usize;
    let dt = 1.0 / sr as f32;
    let mut samples = Vec::with_capacity(count);
    let mut phase = 0.0_f32;
    let mut sub_phase = 0.0_f32;
    let mut noise = NoiseGen::new(0x50AD_D1E1);

    for i in 0..count {
        let t = i as f32 * dt;
        // Quick energetic rise then settle gives the unmistakable arcade paddle thump-boing.
        let freq = 220.0 + 195.0 * (-t * 28.0).exp() * (1.0 - (-t * 140.0).exp()) + 80.0 * (-t * 20.0).exp();
        phase += TAU * freq * dt;
        sub_phase += TAU * (freq * 0.5) * dt;

        let click = noise.next_f32() * 0.22 * (-t * 180.0).exp();
        let tone = triangle_wave(phase) * 0.58 + phase.sin() * 0.35 + sub_phase.sin() * 0.28;
        let env = ad_envelope(t, duration, 0.002, 30.0);
        samples.push((tone + click) * env);
    }
    finalize_clip(sr, samples, 0.88)
}

fn synth_ball_launch(sr: u32) -> SoundClip {
    let duration = 0.145_f32;
    let count = (duration * sr as f32) as usize;
    let dt = 1.0 / sr as f32;
    let mut samples = Vec::with_capacity(count);
    let mut phase = 0.0_f32;
    let mut noise = NoiseGen::new(0x1A04_C401);
    let mut lp = 0.0_f32;

    for i in 0..count {
        let t = i as f32 * dt;
        let u = t / duration;
        let freq = 250.0 + 580.0 * u * u;
        phase += TAU * freq * dt;

        let raw_n = noise.next_f32();
        lp += 0.18 * (raw_n - lp);
        let whoosh = lp * 0.25 * (1.0 - u);
        let chirp = (phase.sin() * 0.65 + triangle_wave(phase) * 0.35) * 0.85;
        let env = ad_envelope(t, duration, 0.005, 16.0);
        samples.push((chirp + whoosh) * env);
    }
    finalize_clip(sr, samples, 0.84)
}

fn synth_brick_crack_terracotta(sr: u32) -> SoundClip {
    let duration = 0.072_f32;
    let count = (duration * sr as f32) as usize;
    let dt = 1.0 / sr as f32;
    let mut samples = Vec::with_capacity(count);
    let mut phase = 0.0_f32;
    let mut noise = NoiseGen::new(0x7E44_A001);
    let mut lp = 0.0_f32;

    for i in 0..count {
        let t = i as f32 * dt;
        let u = t / duration;
        let freq = 510.0 - 220.0 * u;
        phase += TAU * freq * dt;

        let n = noise.next_f32();
        lp += 0.32 * (n - lp);
        let crackle = (n - lp * 0.45) * 0.55 * (-t * 62.0).exp();
        let knock = triangle_wave(phase) * 0.65 * (-t * 48.0).exp();
        let env = ad_envelope(t, duration, 0.0015, 22.0);
        samples.push((knock + crackle) * env);
    }
    finalize_clip(sr, samples, 0.82)
}

fn synth_brick_crack_stone(sr: u32) -> SoundClip {
    let duration = 0.095_f32;
    let count = (duration * sr as f32) as usize;
    let dt = 1.0 / sr as f32;
    let mut samples = Vec::with_capacity(count);
    let mut phase = 0.0_f32;
    let mut noise = NoiseGen::new(0x570E_C4AC);
    let mut lp = 0.0_f32;

    for i in 0..count {
        let t = i as f32 * dt;
        let u = t / duration;
        let freq = 295.0 - 155.0 * u.powf(0.7);
        phase += TAU * freq * dt;

        let n = noise.next_f32();
        lp += 0.24 * (n - lp);
        let grit = lp * 0.68 * (-t * 44.0).exp();
        let thud = (phase.sin() * 0.7 + soft_square(phase, 1.4) * 0.3) * (-t * 34.0).exp();
        let env = ad_envelope(t, duration, 0.002, 18.0);
        samples.push((thud + grit) * env);
    }
    finalize_clip(sr, samples, 0.86)
}

fn synth_brick_crack_metal(sr: u32) -> SoundClip {
    let duration = 0.120_f32;
    let count = (duration * sr as f32) as usize;
    let dt = 1.0 / sr as f32;
    let mut samples = Vec::with_capacity(count);
    let mut p1 = 0.0_f32;
    let mut p2 = 0.0_f32;
    let mut p3 = 0.0_f32;
    let mut noise = NoiseGen::new(0x0E7A_1C01);

    for i in 0..count {
        let t = i as f32 * dt;
        p1 += TAU * 540.0 * dt;
        p2 += TAU * 1315.0 * dt;
        p3 += TAU * 2140.0 * dt;

        let fm = (p2.sin() * 1.4 * (-t * 35.0).exp()).sin();
        let ring = p1.sin() * 0.55 + fm * 0.45 + p3.sin() * 0.25 * (-t * 48.0).exp();
        let strike = noise.next_f32() * 0.35 * (-t * 140.0).exp();
        let env = ad_envelope(t, duration, 0.001, 24.0);
        samples.push((ring + strike) * env);
    }
    finalize_clip(sr, samples, 0.84)
}

fn synth_brick_clang_steel_grate(sr: u32) -> SoundClip {
    let duration = 0.110_f32;
    let count = (duration * sr as f32) as usize;
    let dt = 1.0 / sr as f32;
    let mut samples = Vec::with_capacity(count);
    let mut p1 = 0.0_f32;
    let mut p2 = 0.0_f32;
    let mut p3 = 0.0_f32;

    for i in 0..count {
        let t = i as f32 * dt;
        p1 += TAU * 1040.0 * dt;
        p2 += TAU * 2410.0 * dt;
        p3 += TAU * 3690.0 * dt;

        let bell = p1.sin() * 0.52
            + p2.sin() * 0.38 * (-t * 28.0).exp()
            + p3.sin() * 0.22 * (-t * 46.0).exp();
        let env = ad_envelope(t, duration, 0.001, 27.0);
        samples.push(bell * env);
    }
    finalize_clip(sr, samples, 0.74)
}

fn synth_brick_break_terracotta(sr: u32) -> SoundClip {
    let duration = 0.135_f32;
    let count = (duration * sr as f32) as usize;
    let dt = 1.0 / sr as f32;
    let mut samples = Vec::with_capacity(count);
    let mut phase = 0.0_f32;
    let mut pop_phase = 0.0_f32;
    let mut noise = NoiseGen::new(0xB4EA_F001);
    let mut lp = 0.0_f32;

    for i in 0..count {
        let t = i as f32 * dt;
        let u = t / duration;
        let freq = 410.0 + 360.0 * (1.0 - (-t * 42.0).exp()) - 180.0 * u;
        phase += TAU * freq * dt;
        pop_phase += TAU * (freq * 1.5) * dt;

        let n = noise.next_f32();
        lp += 0.36 * (n - lp);
        let shatter = (n - lp * 0.35) * 0.52 * (-t * 30.0).exp();
        let pop = (triangle_wave(phase) * 0.65 + pop_phase.sin() * 0.35) * (-t * 24.0).exp();
        let env = ad_envelope(t, duration, 0.0015, 16.0);
        samples.push((pop + shatter) * env);
    }
    finalize_clip(sr, samples, 0.90)
}

fn synth_brick_break_stone(sr: u32) -> SoundClip {
    let duration = 0.175_f32;
    let count = (duration * sr as f32) as usize;
    let dt = 1.0 / sr as f32;
    let mut samples = Vec::with_capacity(count);
    let mut bass_phase = 0.0_f32;
    let mut mid_phase = 0.0_f32;
    let mut noise = NoiseGen::new(0x570E_B4EA);
    let mut lp = 0.0_f32;

    for i in 0..count {
        let t = i as f32 * dt;
        let u = t / duration;
        let bass_f = 190.0 - 115.0 * u.powf(0.6);
        let mid_f = 360.0 + 180.0 * (-t * 36.0).exp();
        bass_phase += TAU * bass_f * dt;
        mid_phase += TAU * mid_f * dt;

        let n = noise.next_f32();
        lp += 0.22 * (n - lp);
        let rubble = (lp * 0.65 + (n - lp) * 0.35) * 0.72 * (-t * 19.0).exp();
        let punch = bass_phase.sin() * 0.62 * (-t * 20.0).exp()
            + triangle_wave(mid_phase) * 0.38 * (-t * 26.0).exp();
        let env = ad_envelope(t, duration, 0.002, 13.0);
        samples.push((punch + rubble) * env);
    }
    finalize_clip(sr, samples, 0.94)
}

fn synth_brick_break_metal(sr: u32) -> SoundClip {
    let duration = 0.205_f32;
    let count = (duration * sr as f32) as usize;
    let dt = 1.0 / sr as f32;
    let mut samples = Vec::with_capacity(count);
    let mut bass_phase = 0.0_f32;
    let mut p1 = 0.0_f32;
    let mut p2 = 0.0_f32;
    let mut noise = NoiseGen::new(0xAE7A_1B4E);
    let mut hp_prev = 0.0_f32;

    for i in 0..count {
        let t = i as f32 * dt;
        let u = t / duration;
        bass_phase += TAU * (210.0 - 120.0 * u) * dt;
        p1 += TAU * (590.0 + 210.0 * (-t * 24.0).exp()) * dt;
        p2 += TAU * 1510.0 * dt;

        let n = noise.next_f32();
        let sparks = (n - hp_prev) * 0.35 * (-t * 26.0).exp();
        hp_prev = n;

        let clang = p1.sin() * 0.48 + (p2.sin() * 1.6 * (-t * 22.0).exp()).sin() * 0.42;
        let impact = bass_phase.sin() * 0.56 * (-t * 18.0).exp();
        let env = ad_envelope(t, duration, 0.0015, 13.5);
        samples.push((impact + clang + sparks) * env);
    }
    finalize_clip(sr, samples, 0.95)
}

fn synth_laser_fire(sr: u32) -> SoundClip {
    let duration = 0.108_f32;
    let count = (duration * sr as f32) as usize;
    let dt = 1.0 / sr as f32;
    let mut samples = Vec::with_capacity(count);
    let mut phase = 0.0_f32;
    let mut sub_phase = 0.0_f32;

    for i in 0..count {
        let t = i as f32 * dt;
        // Classic crisp arcade blaster sweep: fast exponential drop from 1720 Hz -> 240 Hz.
        let freq = 240.0 + 1480.0 * (-t * 36.0).exp();
        phase += TAU * freq * dt;
        sub_phase += TAU * (freq * 0.5) * dt;

        let zap = warm_saw(phase) * 0.62 + soft_square(phase, 2.0) * 0.28 + sub_phase.sin() * 0.22;
        let env = ad_envelope(t, duration, 0.0015, 24.0);
        samples.push(zap * env);
    }
    finalize_clip(sr, samples, 0.80)
}

fn synth_pickup_arpeggio(sr: u32, notes_hz: &[f32], step_seconds: f32, edgy: bool) -> SoundClip {
    let tail_seconds = 0.11_f32;
    let duration = notes_hz.len() as f32 * step_seconds + tail_seconds;
    let count = (duration * sr as f32) as usize;
    let dt = 1.0 / sr as f32;
    let mut samples = vec![0.0_f32; count];

    for (idx, &freq) in notes_hz.iter().enumerate() {
        let start = (idx as f32 * step_seconds * sr as f32) as usize;
        let note_dur = step_seconds + tail_seconds;
        let note_len = ((note_dur * sr as f32) as usize).min(count.saturating_sub(start));
        let mut p1 = 0.0_f32;
        let mut p2 = 0.0_f32;
        for j in 0..note_len {
            let t = j as f32 * dt;
            p1 += TAU * freq * dt;
            p2 += TAU * (freq * 2.0) * dt;

            let wave = if edgy {
                warm_saw(p1) * 0.55 + p2.sin() * 0.35 + triangle_wave(p1) * 0.25
            } else {
                triangle_wave(p1) * 0.58 + p1.sin() * 0.32 + p2.sin() * 0.24
            };
            let env = ad_envelope(t, note_dur, 0.004, 15.5);
            samples[start + j] += wave * env * 0.72;
        }
    }

    finalize_clip(sr, samples, 0.88)
}

fn synth_ball_miss(sr: u32, life_lost: bool) -> SoundClip {
    let duration = if life_lost { 0.30_f32 } else { 0.145_f32 };
    let count = (duration * sr as f32) as usize;
    let dt = 1.0 / sr as f32;
    let mut samples = Vec::with_capacity(count);
    let mut p1 = 0.0_f32;
    let mut p2 = 0.0_f32;

    for i in 0..count {
        let t = i as f32 * dt;
        let u = t / duration;
        let (f_start, f_end): (f32, f32) = if life_lost { (340.0, 92.0) } else { (310.0, 145.0) };
        let freq = f_start * (f_end / f_start).powf(u);
        p1 += TAU * freq * dt;
        p2 += TAU * (freq * 1.015) * dt;

        let wave = if life_lost {
            warm_saw(p1) * 0.52 + triangle_wave(p2) * 0.48
        } else {
            triangle_wave(p1) * 0.75 + p1.sin() * 0.25
        };
        let env = ad_envelope(t, duration, 0.005, if life_lost { 6.5 } else { 15.0 });
        samples.push(wave * env);
    }
    finalize_clip(sr, samples, if life_lost { 0.86 } else { 0.68 })
}

fn synth_sector_clear(sr: u32) -> SoundClip {
    // Celebratory industrial-arcade ascending fanfare (C5 - E5 - G5 - B5 - C6).
    let notes = [523.25_f32, 659.25, 783.99, 987.77, 1046.50];
    let step = 0.088_f32;
    let duration = 0.68_f32;
    let count = (duration * sr as f32) as usize;
    let dt = 1.0 / sr as f32;
    let mut samples = vec![0.0_f32; count];

    for (idx, &freq) in notes.iter().enumerate() {
        let start = (idx as f32 * step * sr as f32) as usize;
        let note_dur = if idx + 1 == notes.len() { 0.32 } else { 0.19 };
        let note_len = ((note_dur * sr as f32) as usize).min(count.saturating_sub(start));
        let mut p1 = 0.0_f32;
        let mut p2 = 0.0_f32;
        let mut p_sub = 0.0_f32;
        for j in 0..note_len {
            let t = j as f32 * dt;
            p1 += TAU * freq * dt;
            p2 += TAU * (freq * 2.0) * dt;
            p_sub += TAU * (freq * 0.5) * dt;

            let wave = triangle_wave(p1) * 0.50 + warm_saw(p1) * 0.25 + p2.sin() * 0.18 + p_sub.sin() * 0.22;
            let env = ad_envelope(t, note_dur, 0.006, if idx + 1 == notes.len() { 7.2 } else { 13.0 });
            samples[start + j] += wave * env * 0.65;
        }
    }

    finalize_clip(sr, samples, 0.90)
}

fn synth_game_over(sr: u32) -> SoundClip {
    // Dramatic descending minor synth power-down cadence (A4 - F4 - D4 - A3).
    let notes = [440.0_f32, 349.23, 293.66, 220.0];
    let step = 0.145_f32;
    let duration = 0.78_f32;
    let count = (duration * sr as f32) as usize;
    let dt = 1.0 / sr as f32;
    let mut samples = vec![0.0_f32; count];

    for (idx, &freq) in notes.iter().enumerate() {
        let start = (idx as f32 * step * sr as f32) as usize;
        let note_dur = if idx + 1 == notes.len() { 0.34 } else { 0.21 };
        let note_len = ((note_dur * sr as f32) as usize).min(count.saturating_sub(start));
        let mut p1 = 0.0_f32;
        let mut p2 = 0.0_f32;
        for j in 0..note_len {
            let t = j as f32 * dt;
            // Subtle power-down pitch sag on the final note.
            let sag = if idx + 1 == notes.len() {
                1.0 - 0.14 * (t / note_dur)
            } else {
                1.0
            };
            p1 += TAU * (freq * sag) * dt;
            p2 += TAU * (freq * sag * 0.5) * dt;

            let wave = warm_saw(p1) * 0.45 + triangle_wave(p1) * 0.35 + p2.sin() * 0.30;
            let env = ad_envelope(t, note_dur, 0.008, if idx + 1 == notes.len() { 6.0 } else { 10.5 });
            samples[start + j] += wave * env * 0.62;
        }
    }

    finalize_clip(sr, samples, 0.88)
}

fn synth_ui_toggle(sr: u32) -> SoundClip {
    let duration = 0.036_f32;
    let count = (duration * sr as f32) as usize;
    let dt = 1.0 / sr as f32;
    let mut samples = Vec::with_capacity(count);
    let mut phase = 0.0_f32;

    for i in 0..count {
        let t = i as f32 * dt;
        let u = t / duration;
        let freq = 820.0 + 320.0 * u;
        phase += TAU * freq * dt;
        let env = ad_envelope(t, duration, 0.002, 72.0);
        samples.push((phase.sin() * 0.7 + triangle_wave(phase) * 0.3) * env);
    }
    finalize_clip(sr, samples, 0.62)
}

/// Synthesizes a seamless 8-second (4-bar @ 120 BPM) industrial-arcade synth background loop.
///
/// The loop is low-pass voiced so it stays warm, rhythmic, and unobtrusive underneath SFX,
/// with phase-aligned loop boundaries and zero wrap-around click.
fn synth_industrial_background_track(sr: u32) -> BackgroundTrack {
    const BEATS_PER_LOOP: usize = 16; // 4 bars of 4/4 at 120 BPM = 8.0 seconds exact
    const SIXTEENTHS_PER_LOOP: usize = BEATS_PER_LOOP * 4;
    let seconds_per_beat = 0.5_f32;
    let loop_seconds = BEATS_PER_LOOP as f32 * seconds_per_beat;
    let frames = (loop_seconds * sr as f32).round() as usize;
    let dt = 1.0 / sr as f32;
    let sixteenth_sec = seconds_per_beat * 0.25;

    // D minor / industrial Dorian bass progression across 4 bars (4 quarter-note roots per bar)
    // D2=73.42, F2=87.31, G2=98.00, A2=110.00, C2=65.41, Bb1=58.27
    let bar_roots_hz: [f32; 4] = [73.42, 65.41, 58.27, 82.41];
    // Subtle industrial pulse melody (D4, F4, A4, G4, E4, C4, D4, A3)
    let arp_pattern_hz: [f32; 16] = [
        293.66, 0.0, 349.23, 0.0, 440.00, 392.00, 0.0, 349.23,
        261.63, 0.0, 329.63, 0.0, 392.00, 349.23, 0.0, 293.66,
    ];

    let mut stereo = Vec::with_capacity(frames * 2);
    let mut bass_phase = 0.0_f32;
    let mut sub_phase = 0.0_f32;
    let mut arp_phase = 0.0_f32;
    let mut kick_phase = 0.0_f32;
    let mut noise = NoiseGen::new(0xB6A0_1009);
    let mut bass_lp = 0.0_f32;
    let mut hat_prev = 0.0_f32;
    let mut last_step = usize::MAX;

    // Integer-cycle pad frequencies so the harmonic drone wraps with zero phase jump at loop end!
    let pad_f1 = (146.83 * loop_seconds).round() / loop_seconds; // ~D3
    let pad_f2 = (220.00 * loop_seconds).round() / loop_seconds; // ~A3
    let pad_f3 = (349.23 * loop_seconds).round() / loop_seconds; // ~F4

    for i in 0..frames {
        let t = i as f32 * dt;
        let step_idx = ((t / sixteenth_sec) as usize).min(SIXTEENTHS_PER_LOOP - 1);
        let step_t = t - step_idx as f32 * sixteenth_sec;
        let bar_idx = (step_idx / 16).min(3);
        let in_bar_step = step_idx % 16;

        if step_idx != last_step {
            if in_bar_step % 4 == 0 {
                kick_phase = 0.0;
            }
            last_step = step_idx;
        }

        // 1. Driving muted 16th-note industrial bassline (accent on 0, 3, 6, 8, 10, 14)
        let root = bar_roots_hz[bar_idx];
        let bass_freq = match in_bar_step {
            6 | 14 => root * 1.5, // fifth push
            12 => root * 2.0,     // octave pulse
            _ => root,
        };
        let bass_accent = match in_bar_step {
            0 | 8 => 1.0,
            3 | 6 | 10 | 14 => 0.78,
            _ => 0.45,
        };
        bass_phase = (bass_phase + TAU * bass_freq * dt).rem_euclid(TAU);
        sub_phase = (sub_phase + TAU * (bass_freq * 0.5) * dt).rem_euclid(TAU);
        let bass_env = (step_t / 0.006).clamp(0.0, 1.0) * (-step_t * 16.5).exp();
        let raw_bass = (warm_saw(bass_phase) * 0.55 + sub_phase.sin() * 0.45) * bass_env * bass_accent;
        // Smooth single-pole low-pass keeps bass deep and warm without harsh buzz.
        bass_lp += 0.14 * (raw_bass - bass_lp);

        // 2. Subtle steady kick pulse on quarter notes
        let beat_t = t - (step_idx / 4) as f32 * seconds_per_beat;
        let kick_freq = 48.0 + 78.0 * (-beat_t * 34.0).exp();
        kick_phase = (kick_phase + TAU * kick_freq * dt).rem_euclid(TAU);
        let kick = kick_phase.sin() * (-beat_t * 18.0).exp() * 0.34;

        // 3. Soft mechanical off-beat metallic tick
        let n = noise.next_f32();
        let hp = n - hat_prev;
        hat_prev = n;
        let hat_accent = if in_bar_step % 4 == 2 { 0.10 } else if in_bar_step % 2 == 1 { 0.04 } else { 0.0 };
        let hat = hp * hat_accent * (-step_t * 68.0).exp();

        // 4. Sparse dark-arcade pulse arpeggio (panned slightly alternating L/R for width)
        let arp_freq = arp_pattern_hz[step_idx % arp_pattern_hz.len()];
        let (arp_l, arp_r) = if arp_freq > 0.0 {
            arp_phase = (arp_phase + TAU * arp_freq * dt).rem_euclid(TAU);
            let arp_env = (step_t / 0.008).clamp(0.0, 1.0) * (-step_t * 11.0).exp();
            let sig = (triangle_wave(arp_phase) * 0.65 + arp_phase.sin() * 0.35) * arp_env * 0.22;
            if (step_idx / 2) % 2 == 0 {
                (sig * 0.72, sig * 0.55)
            } else {
                (sig * 0.55, sig * 0.72)
            }
        } else {
            (0.0, 0.0)
        };

        // 5. Phase-exact atmospheric industrial synth pad
        let pad_lfo = 0.75 + 0.25 * (TAU * (t / loop_seconds) * 2.0).sin();
        let pad_l = ((TAU * pad_f1 * t).sin() * 0.45
            + (TAU * pad_f2 * t).sin() * 0.35
            + (TAU * pad_f3 * t).sin() * 0.20)
            * 0.14
            * pad_lfo;
        let pad_r = ((TAU * pad_f1 * t + 0.4).sin() * 0.45
            + (TAU * pad_f2 * t - 0.3).sin() * 0.35
            + (TAU * pad_f3 * t + 0.6).sin() * 0.20)
            * 0.14
            * pad_lfo;

        let mono_core = bass_lp * 0.62 + kick;
        let left = (mono_core + pad_l + arp_l + hat * 0.85).clamp(-0.92, 0.92);
        let right = (mono_core + pad_r + arp_r + hat * 1.05).clamp(-0.92, 0.92);
        stereo.push(left);
        stereo.push(right);
    }

    // Apply a tiny 4ms edge cross-taper at loop boundaries so wrap-around is guaranteed click-free.
    let fade_frames = ((0.004 * sr as f32) as usize).min(frames / 8);
    for f in 0..fade_frames {
        let g = f as f32 / fade_frames.max(1) as f32;
        stereo[f * 2] *= g;
        stereo[f * 2 + 1] *= g;
        let tail = frames - 1 - f;
        stereo[tail * 2] *= g;
        stereo[tail * 2 + 1] *= g;
    }

    BackgroundTrack {
        sample_rate: sr,
        interleaved_stereo: stereo,
    }
}

/// Encodes mono `f32` PCM samples in `[-1.0, 1.0]` into a standard 16-bit PCM RIFF/WAVE byte buffer.
pub fn encode_wav_pcm16_mono(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    encode_wav_pcm16_impl(samples, sample_rate, 1)
}

/// Encodes interleaved stereo `f32` PCM samples into a standard 16-bit PCM RIFF/WAVE byte buffer.
pub fn encode_wav_pcm16_stereo(interleaved_samples: &[f32], sample_rate: u32) -> Vec<u8> {
    encode_wav_pcm16_impl(interleaved_samples, sample_rate, 2)
}

fn encode_wav_pcm16_impl(samples: &[f32], sample_rate: u32, channels: u16) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);
    let byte_rate = sample_rate
        .saturating_mul(channels as u32)
        .saturating_mul(2);
    let block_align = channels.saturating_mul(2);

    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format tag
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());

    for &s in samples {
        let clamped = if s.is_finite() { s.clamp(-1.0, 1.0) } else { 0.0 };
        let pcm = (clamped * 32767.0).round().clamp(-32768.0, 32767.0) as i16;
        out.extend_from_slice(&pcm.to_le_bytes());
    }
    out
}
