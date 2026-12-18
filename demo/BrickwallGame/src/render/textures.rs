//! Procedural high-resolution industrial sprites and textures for Brickwall Game.
//!
//! All textures are deterministically synthesized on the CPU into RGBA8 pixel buffers
//! (`RgbaSurface`) and uploaded once at startup to Macroquad `Texture2D` handles.
//! Keeping pixel synthesis pure Rust (with zero external image-file dependencies) ensures:
//! - Instant, zero-IO startup across Linux, Windows, and macOS
//! - Crisp 2x HiDPI detail for bricks, pipes, metallic framing, paddle, ball, pickups, and pilot badge
//! - Full headless unit-testability of every sprite buffer without an OpenGL context

use macroquad::prelude::*;

use crate::levels::{Brick, BrickDamageState, BrickKind};
use crate::powerups::PowerUpKind;

/// Pure CPU RGBA8 image buffer decoupled from GPU upload for headless unit testing.
#[derive(Debug, Clone)]
pub struct RgbaSurface {
    pub width: u16,
    pub height: u16,
    pub pixels: Vec<u8>,
}

impl RgbaSurface {
    pub fn new(width: u16, height: u16) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; width as usize * height as usize * 4],
        }
    }

    pub fn filled(width: u16, height: u16, r: f32, g: f32, b: f32, a: f32) -> Self {
        let mut s = Self::new(width, height);
        let rb = to_u8(r);
        let gb = to_u8(g);
        let bb = to_u8(b);
        let ab = to_u8(a);
        for chunk in s.pixels.as_chunks_mut::<4>().0 {
            chunk[0] = rb;
            chunk[1] = gb;
            chunk[2] = bb;
            chunk[3] = ab;
        }
        s
    }

    #[inline]
    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.width as i32 && y < self.height as i32
    }

    #[inline]
    pub fn set_pixel(&mut self, x: i32, y: i32, r: f32, g: f32, b: f32, a: f32) {
        if !self.in_bounds(x, y) {
            return;
        }
        let idx = (y as usize * self.width as usize + x as usize) * 4;
        self.pixels[idx] = to_u8(r);
        self.pixels[idx + 1] = to_u8(g);
        self.pixels[idx + 2] = to_u8(b);
        self.pixels[idx + 3] = to_u8(a);
    }

    #[inline]
    pub fn get_pixel(&self, x: i32, y: i32) -> [f32; 4] {
        if !self.in_bounds(x, y) {
            return [0.0; 4];
        }
        let idx = (y as usize * self.width as usize + x as usize) * 4;
        [
            self.pixels[idx] as f32 / 255.0,
            self.pixels[idx + 1] as f32 / 255.0,
            self.pixels[idx + 2] as f32 / 255.0,
            self.pixels[idx + 3] as f32 / 255.0,
        ]
    }

    /// Standard Porter-Duff source-over alpha blend at integer pixel `(x, y)`.
    #[inline]
    pub fn blend_pixel(&mut self, x: i32, y: i32, sr: f32, sg: f32, sb: f32, sa: f32) {
        if !self.in_bounds(x, y) || sa <= 0.0 {
            return;
        }
        let sa = sa.clamp(0.0, 1.0);
        let idx = (y as usize * self.width as usize + x as usize) * 4;
        let dr = self.pixels[idx] as f32 / 255.0;
        let dg = self.pixels[idx + 1] as f32 / 255.0;
        let db = self.pixels[idx + 2] as f32 / 255.0;
        let da = self.pixels[idx + 3] as f32 / 255.0;

        let out_a = sa + da * (1.0 - sa);
        if out_a <= 1e-6 {
            self.pixels[idx..idx + 4].copy_from_slice(&[0, 0, 0, 0]);
            return;
        }
        let out_r = (sr * sa + dr * da * (1.0 - sa)) / out_a;
        let out_g = (sg * sa + dg * da * (1.0 - sa)) / out_a;
        let out_b = (sb * sa + db * da * (1.0 - sa)) / out_a;

        self.pixels[idx] = to_u8(out_r);
        self.pixels[idx + 1] = to_u8(out_g);
        self.pixels[idx + 2] = to_u8(out_b);
        self.pixels[idx + 3] = to_u8(out_a);
    }

    pub fn fill_rect(&mut self, x0: i32, y0: i32, w: i32, h: i32, color: [f32; 4]) {
        let min_x = x0.max(0);
        let min_y = y0.max(0);
        let max_x = (x0 + w).min(self.width as i32);
        let max_y = (y0 + h).min(self.height as i32);
        for y in min_y..max_y {
            for x in min_x..max_x {
                self.blend_pixel(x, y, color[0], color[1], color[2], color[3]);
            }
        }
    }

    pub fn stroke_rect(&mut self, x0: i32, y0: i32, w: i32, h: i32, thickness: i32, color: [f32; 4]) {
        let t = thickness.max(1);
        self.fill_rect(x0, y0, w, t, color);
        self.fill_rect(x0, y0 + h - t, w, t, color);
        self.fill_rect(x0, y0 + t, t, (h - t * 2).max(0), color);
        self.fill_rect(x0 + w - t, y0 + t, t, (h - t * 2).max(0), color);
    }

    /// Anti-aliased filled circle using signed distance coverage.
    pub fn fill_circle_aa(&mut self, cx: f32, cy: f32, radius: f32, color: [f32; 4]) {
        let min_x = ((cx - radius - 1.5).floor() as i32).max(0);
        let max_x = ((cx + radius + 1.5).ceil() as i32).min(self.width as i32 - 1);
        let min_y = ((cy - radius - 1.5).floor() as i32).max(0);
        let max_y = ((cy + radius + 1.5).ceil() as i32).min(self.height as i32 - 1);
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let d = ((x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy)) - radius;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(x, y, color[0], color[1], color[2], color[3] * cov);
                }
            }
        }
    }

    /// Anti-aliased circular outline ring.
    pub fn stroke_circle_aa(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        thickness: f32,
        color: [f32; 4],
    ) {
        let half = (thickness * 0.5).max(0.45);
        let pad = radius + half + 1.5;
        let min_x = ((cx - pad).floor() as i32).max(0);
        let max_x = ((cx + pad).ceil() as i32).min(self.width as i32 - 1);
        let min_y = ((cy - pad).floor() as i32).max(0);
        let max_y = ((cy + pad).ceil() as i32).min(self.height as i32 - 1);
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let d = ((x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) - radius).abs() - half;
                let cov = (0.65 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(x, y, color[0], color[1], color[2], color[3] * cov);
                }
            }
        }
    }

    /// Anti-aliased line segment with rounded caps.
    pub fn draw_line_aa(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        thickness: f32,
        color: [f32; 4],
    ) {
        let half = (thickness * 0.5).max(0.45);
        let pad = half + 1.5;
        let min_x = (x0.min(x1) - pad).floor().max(0.0) as i32;
        let max_x = (x0.max(x1) + pad).ceil().min(self.width as f32 - 1.0) as i32;
        let min_y = (y0.min(y1) - pad).floor().max(0.0) as i32;
        let max_y = (y0.max(y1) + pad).ceil().min(self.height as f32 - 1.0) as i32;

        let dx = x1 - x0;
        let dy = y1 - y0;
        let len_sq = dx * dx + dy * dy;

        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let dist = if len_sq <= 1e-6 {
                    (px - x0).hypot(py - y0)
                } else {
                    let t = (((px - x0) * dx + (py - y0) * dy) / len_sq).clamp(0.0, 1.0);
                    (px - (x0 + dx * t)).hypot(py - (y0 + dy * t))
                };
                let cov = (0.65 - (dist - half)).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend_pixel(x, y, color[0], color[1], color[2], color[3] * cov);
                }
            }
        }
    }

    /// Anti-aliased polyline through a slice of `(x, y)` points.
    pub fn draw_polyline_aa(
        &mut self,
        pts: &[(f32, f32)],
        thickness: f32,
        color: [f32; 4],
        closed: bool,
    ) {
        if pts.len() < 2 {
            return;
        }
        for pair in pts.windows(2) {
            self.draw_line_aa(pair[0].0, pair[0].1, pair[1].0, pair[1].1, thickness, color);
        }
        if closed && pts.len() >= 3 {
            let last = pts[pts.len() - 1];
            let first = pts[0];
            self.draw_line_aa(last.0, last.1, first.0, first.1, thickness, color);
        }
    }

    /// Anti-aliased elliptical arc between `a0` and `a1` radians.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_ellipse_arc_aa(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        a0: f32,
        a1: f32,
        segments: usize,
        thickness: f32,
        color: [f32; 4],
    ) {
        let segs = segments.max(4);
        let mut pts = Vec::with_capacity(segs + 1);
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let a = a0 + (a1 - a0) * t;
            pts.push((cx + a.cos() * rx, cy + a.sin() * ry));
        }
        self.draw_polyline_aa(&pts, thickness, color, false);
    }

    /// Draws a 3D shaded industrial domed rivet/bolt at `(cx, cy)`.
    pub fn draw_rivet(&mut self, cx: f32, cy: f32, radius: f32, metal_tint: [f32; 3]) {
        // Dark socket rim
        self.fill_circle_aa(cx + 0.5, cy + 0.7, radius + 1.1, [0.05, 0.06, 0.08, 0.85]);
        self.fill_circle_aa(cx, cy, radius + 0.5, [0.10, 0.12, 0.14, 0.95]);
        // Shaded dome
        let min_x = ((cx - radius - 1.0).floor() as i32).max(0);
        let max_x = ((cx + radius + 1.0).ceil() as i32).min(self.width as i32 - 1);
        let min_y = ((cy - radius - 1.0).floor() as i32).max(0);
        let max_y = ((cy + radius + 1.0).ceil() as i32).min(self.height as i32 - 1);
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let nx = (x as f32 + 0.5 - cx) / radius;
                let ny = (y as f32 + 0.5 - cy) / radius;
                let r2 = nx * nx + ny * ny;
                if r2 > 1.0 {
                    continue;
                }
                let nz = (1.0 - r2).sqrt();
                let light = (nx * -0.55 + ny * -0.60 + nz * 0.58).clamp(0.0, 1.0);
                let spec = light.powf(7.0) * 0.55;
                let shade = 0.42 + light * 0.78;
                let cr = (metal_tint[0] * shade + spec).clamp(0.0, 1.0);
                let cg = (metal_tint[1] * shade + spec).clamp(0.0, 1.0);
                let cb = (metal_tint[2] * shade + spec).clamp(0.0, 1.0);
                let cov = ((1.0 - r2.sqrt()) * radius + 0.5).clamp(0.0, 1.0);
                self.blend_pixel(x, y, cr, cg, cb, cov);
            }
        }
    }

    /// Uploads this CPU RGBA8 surface into a GPU `Texture2D` with linear filtering.
    pub fn to_texture(&self, filter: FilterMode) -> Texture2D {
        let tex = Texture2D::from_rgba8(self.width, self.height, &self.pixels);
        tex.set_filter(filter);
        tex
    }

    /// Counts pixels with non-zero alpha (useful for headless sprite verification tests).
    pub fn opaque_pixel_count(&self) -> usize {
        self.pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 0)
            .count()
    }
}

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

#[inline]
fn hash2d(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut h = (ix as u32).wrapping_mul(0x27D4_EB2D)
        ^ (iy as u32).wrapping_mul(0x1656_67B1)
        ^ seed.wrapping_mul(0x9E37_79B9);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2_AE35);
    h ^= h >> 16;
    (h & 0x00FF_FFFF) as f32 / 16_777_215.0
}

#[inline]
fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn value_noise(x: f32, y: f32, seed: u32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = smoothstep(x - ix as f32);
    let fy = smoothstep(y - iy as f32);

    let v00 = hash2d(ix, iy, seed);
    let v10 = hash2d(ix + 1, iy, seed);
    let v01 = hash2d(ix, iy + 1, seed);
    let v11 = hash2d(ix + 1, iy + 1, seed);

    let top = v00 + (v10 - v00) * fx;
    let bot = v01 + (v11 - v01) * fx;
    top + (bot - top) * fy
}

fn fbm2(x: f32, y: f32, seed: u32, octaves: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    let mut norm = 0.0;
    for o in 0..octaves {
        sum += value_noise(x * freq, y * freq, seed.wrapping_add(o * 97)) * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2.05;
    }
    if norm > 0.0 { sum / norm } else { 0.5 }
}

/// Signed distance to a rounded rectangle centered at `(cx, cy)` with half-extents `(hx, hy)`.
#[inline]
fn sd_rounded_box(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hx - r);
    let qy = (py - cy).abs() - (hy - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

/// Pure CPU bundle of all procedural surfaces (can be generated and verified headlessly in tests).
#[derive(Debug, Clone)]
pub struct ProceduralSurfaceBundle {
    pub bulkhead_panel: RgbaSurface,
    pub playfield_tile: RgbaSurface,
    pub frame_rail_v: RgbaSurface,
    pub frame_rail_h: RgbaSurface,
    pub ceiling_girder: RgbaSurface,
    pub hazard_stripe: RgbaSurface,

    pub pipe_copper_v: RgbaSurface,
    pub pipe_copper_h: RgbaSurface,
    pub pipe_steel_v: RgbaSurface,
    pub pipe_steel_h: RgbaSurface,
    pub pipe_elbow_copper: RgbaSurface,
    pub pipe_elbow_steel: RgbaSurface,
    pub pipe_flange_copper_h: RgbaSurface,
    pub pipe_flange_copper_v: RgbaSurface,
    pub pipe_flange_steel_h: RgbaSurface,
    pub pipe_flange_steel_v: RgbaSurface,

    pub terracotta_full: [RgbaSurface; 3],
    pub terracotta_half: [RgbaSurface; 2],
    pub stone_full_intact: [RgbaSurface; 2],
    pub stone_full_cracked: RgbaSurface,
    pub stone_half_intact: RgbaSurface,
    pub stone_half_cracked: RgbaSurface,
    pub metal_full_intact: RgbaSurface,
    pub metal_full_cracked: RgbaSurface,
    pub metal_full_heavy: RgbaSurface,
    pub metal_half_intact: RgbaSurface,
    pub metal_half_cracked: RgbaSurface,
    pub metal_half_heavy: RgbaSurface,
    pub grate_full: RgbaSurface,
    pub grate_half: RgbaSurface,

    pub paddle_chassis: RgbaSurface,
    pub paddle_oversized_wing: RgbaSurface,
    pub paddle_turret: RgbaSurface,
    pub ball_sphere: RgbaSurface,

    pub pickup_oversized: RgbaSurface,
    pub pickup_laser: RgbaSurface,
    pub pickup_multiball: RgbaSurface,
    pub pickup_bonus_coin: RgbaSurface,
    pub pickup_repair: RgbaSurface,

    pub pilot_portrait: RgbaSurface,
}

impl ProceduralSurfaceBundle {
    /// Generates all procedural industrial sprites and textures deterministically on the CPU.
    pub fn generate() -> Self {
        Self {
            bulkhead_panel: generate_bulkhead_panel(128, 128),
            playfield_tile: generate_playfield_tile(168, 168),
            frame_rail_v: generate_frame_rail_vertical(44, 256),
            frame_rail_h: generate_frame_rail_horizontal(256, 28),
            ceiling_girder: generate_ceiling_girder(96, 56),
            hazard_stripe: generate_hazard_stripe(128, 24),

            pipe_copper_v: generate_pipe_straight(32, 64, true, PipeMaterial::Copper),
            pipe_copper_h: generate_pipe_straight(64, 32, false, PipeMaterial::Copper),
            pipe_steel_v: generate_pipe_straight(32, 64, true, PipeMaterial::Steel),
            pipe_steel_h: generate_pipe_straight(64, 32, false, PipeMaterial::Steel),
            pipe_elbow_copper: generate_pipe_elbow(64, PipeMaterial::Copper),
            pipe_elbow_steel: generate_pipe_elbow(64, PipeMaterial::Steel),
            pipe_flange_copper_h: generate_pipe_flange(42, 16, true, PipeMaterial::Copper),
            pipe_flange_copper_v: generate_pipe_flange(16, 42, false, PipeMaterial::Copper),
            pipe_flange_steel_h: generate_pipe_flange(42, 16, true, PipeMaterial::Steel),
            pipe_flange_steel_v: generate_pipe_flange(16, 42, false, PipeMaterial::Steel),

            terracotta_full: [
                generate_terracotta_brick(160, 68, 101),
                generate_terracotta_brick(160, 68, 202),
                generate_terracotta_brick(160, 68, 303),
            ],
            terracotta_half: [
                generate_terracotta_brick(76, 68, 404),
                generate_terracotta_brick(76, 68, 505),
            ],
            stone_full_intact: [
                generate_stone_brick(160, 68, 0, 601),
                generate_stone_brick(160, 68, 0, 702),
            ],
            stone_full_cracked: generate_stone_brick(160, 68, 1, 601),
            stone_half_intact: generate_stone_brick(76, 68, 0, 803),
            stone_half_cracked: generate_stone_brick(76, 68, 1, 803),
            metal_full_intact: generate_metal_brick(160, 68, 0, 901),
            metal_full_cracked: generate_metal_brick(160, 68, 1, 901),
            metal_full_heavy: generate_metal_brick(160, 68, 2, 901),
            metal_half_intact: generate_metal_brick(76, 68, 0, 955),
            metal_half_cracked: generate_metal_brick(76, 68, 1, 955),
            metal_half_heavy: generate_metal_brick(76, 68, 2, 955),
            grate_full: generate_steel_grate_brick(160, 68),
            grate_half: generate_steel_grate_brick(76, 68),

            paddle_chassis: generate_paddle_chassis(288, 48),
            paddle_oversized_wing: generate_paddle_oversized_wing(64, 40),
            paddle_turret: generate_paddle_turret(32, 36),
            ball_sphere: generate_metallic_ball(64),

            pickup_oversized: generate_pickup_token(64, PowerUpKind::OversizedBeam),
            pickup_laser: generate_pickup_token(64, PowerUpKind::LaserExt),
            pickup_multiball: generate_pickup_token(64, PowerUpKind::MultiBall),
            pickup_bonus_coin: generate_pickup_token(64, PowerUpKind::BonusScore),
            pickup_repair: generate_pickup_token(64, PowerUpKind::IntegrityRepair),

            pilot_portrait: generate_pilot_helmet_portrait(144),
        }
    }
}

/// GPU-resident industrial sprite & texture atlas uploaded from [`ProceduralSurfaceBundle`].
#[derive(Clone)]
pub struct IndustrialTextures {
    pub bulkhead_panel: Texture2D,
    pub playfield_tile: Texture2D,
    pub frame_rail_v: Texture2D,
    pub frame_rail_h: Texture2D,
    pub ceiling_girder: Texture2D,
    pub hazard_stripe: Texture2D,

    pub pipe_copper_v: Texture2D,
    pub pipe_copper_h: Texture2D,
    pub pipe_steel_v: Texture2D,
    pub pipe_steel_h: Texture2D,
    pub pipe_elbow_copper: Texture2D,
    pub pipe_elbow_steel: Texture2D,
    pub pipe_flange_copper_h: Texture2D,
    pub pipe_flange_copper_v: Texture2D,
    pub pipe_flange_steel_h: Texture2D,
    pub pipe_flange_steel_v: Texture2D,

    pub terracotta_full: [Texture2D; 3],
    pub terracotta_half: [Texture2D; 2],
    pub stone_full_intact: [Texture2D; 2],
    pub stone_full_cracked: Texture2D,
    pub stone_half_intact: Texture2D,
    pub stone_half_cracked: Texture2D,
    pub metal_full_intact: Texture2D,
    pub metal_full_cracked: Texture2D,
    pub metal_full_heavy: Texture2D,
    pub metal_half_intact: Texture2D,
    pub metal_half_cracked: Texture2D,
    pub metal_half_heavy: Texture2D,
    pub grate_full: Texture2D,
    pub grate_half: Texture2D,

    pub paddle_chassis: Texture2D,
    pub paddle_oversized_wing: Texture2D,
    pub paddle_turret: Texture2D,
    pub ball_sphere: Texture2D,

    pub pickup_oversized: Texture2D,
    pub pickup_laser: Texture2D,
    pub pickup_multiball: Texture2D,
    pub pickup_bonus_coin: Texture2D,
    pub pickup_repair: Texture2D,

    pub pilot_portrait: Texture2D,
}

impl IndustrialTextures {
    /// Generates all procedural industrial sprites and uploads them to Macroquad GPU textures.
    pub fn generate_and_upload() -> Self {
        let s = ProceduralSurfaceBundle::generate();
        Self {
            bulkhead_panel: s.bulkhead_panel.to_texture(FilterMode::Linear),
            playfield_tile: s.playfield_tile.to_texture(FilterMode::Linear),
            frame_rail_v: s.frame_rail_v.to_texture(FilterMode::Linear),
            frame_rail_h: s.frame_rail_h.to_texture(FilterMode::Linear),
            ceiling_girder: s.ceiling_girder.to_texture(FilterMode::Linear),
            hazard_stripe: s.hazard_stripe.to_texture(FilterMode::Linear),

            pipe_copper_v: s.pipe_copper_v.to_texture(FilterMode::Linear),
            pipe_copper_h: s.pipe_copper_h.to_texture(FilterMode::Linear),
            pipe_steel_v: s.pipe_steel_v.to_texture(FilterMode::Linear),
            pipe_steel_h: s.pipe_steel_h.to_texture(FilterMode::Linear),
            pipe_elbow_copper: s.pipe_elbow_copper.to_texture(FilterMode::Linear),
            pipe_elbow_steel: s.pipe_elbow_steel.to_texture(FilterMode::Linear),
            pipe_flange_copper_h: s.pipe_flange_copper_h.to_texture(FilterMode::Linear),
            pipe_flange_copper_v: s.pipe_flange_copper_v.to_texture(FilterMode::Linear),
            pipe_flange_steel_h: s.pipe_flange_steel_h.to_texture(FilterMode::Linear),
            pipe_flange_steel_v: s.pipe_flange_steel_v.to_texture(FilterMode::Linear),

            terracotta_full: [
                s.terracotta_full[0].to_texture(FilterMode::Linear),
                s.terracotta_full[1].to_texture(FilterMode::Linear),
                s.terracotta_full[2].to_texture(FilterMode::Linear),
            ],
            terracotta_half: [
                s.terracotta_half[0].to_texture(FilterMode::Linear),
                s.terracotta_half[1].to_texture(FilterMode::Linear),
            ],
            stone_full_intact: [
                s.stone_full_intact[0].to_texture(FilterMode::Linear),
                s.stone_full_intact[1].to_texture(FilterMode::Linear),
            ],
            stone_full_cracked: s.stone_full_cracked.to_texture(FilterMode::Linear),
            stone_half_intact: s.stone_half_intact.to_texture(FilterMode::Linear),
            stone_half_cracked: s.stone_half_cracked.to_texture(FilterMode::Linear),
            metal_full_intact: s.metal_full_intact.to_texture(FilterMode::Linear),
            metal_full_cracked: s.metal_full_cracked.to_texture(FilterMode::Linear),
            metal_full_heavy: s.metal_full_heavy.to_texture(FilterMode::Linear),
            metal_half_intact: s.metal_half_intact.to_texture(FilterMode::Linear),
            metal_half_cracked: s.metal_half_cracked.to_texture(FilterMode::Linear),
            metal_half_heavy: s.metal_half_heavy.to_texture(FilterMode::Linear),
            grate_full: s.grate_full.to_texture(FilterMode::Linear),
            grate_half: s.grate_half.to_texture(FilterMode::Linear),

            paddle_chassis: s.paddle_chassis.to_texture(FilterMode::Linear),
            paddle_oversized_wing: s.paddle_oversized_wing.to_texture(FilterMode::Linear),
            paddle_turret: s.paddle_turret.to_texture(FilterMode::Linear),
            ball_sphere: s.ball_sphere.to_texture(FilterMode::Linear),

            pickup_oversized: s.pickup_oversized.to_texture(FilterMode::Linear),
            pickup_laser: s.pickup_laser.to_texture(FilterMode::Linear),
            pickup_multiball: s.pickup_multiball.to_texture(FilterMode::Linear),
            pickup_bonus_coin: s.pickup_bonus_coin.to_texture(FilterMode::Linear),
            pickup_repair: s.pickup_repair.to_texture(FilterMode::Linear),

            pilot_portrait: s.pilot_portrait.to_texture(FilterMode::Linear),
        }
    }

    /// Selects the deterministic textured brick sprite matching `brick`'s archetype,
    /// aspect (full vs. half-width running-bond block), damage state, and position hash.
    pub fn brick_texture(&self, brick: &Brick) -> &Texture2D {
        let is_half = brick.bounds.width < brick.bounds.height * 1.65;
        let variant = brick_variant_index(brick);
        let state = brick.damage_state();

        match brick.kind {
            BrickKind::Terracotta => {
                if is_half {
                    &self.terracotta_half[variant % self.terracotta_half.len()]
                } else {
                    &self.terracotta_full[variant % self.terracotta_full.len()]
                }
            }
            BrickKind::ReinforcedStone => {
                let cracked = matches!(
                    state,
                    BrickDamageState::Cracked | BrickDamageState::HeavilyCracked
                );
                if is_half {
                    if cracked {
                        &self.stone_half_cracked
                    } else {
                        &self.stone_half_intact
                    }
                } else if cracked {
                    &self.stone_full_cracked
                } else {
                    &self.stone_full_intact[variant % self.stone_full_intact.len()]
                }
            }
            BrickKind::RivetedMetal => match (is_half, state) {
                (true, BrickDamageState::HeavilyCracked) => &self.metal_half_heavy,
                (true, BrickDamageState::Cracked) => &self.metal_half_cracked,
                (true, _) => &self.metal_half_intact,
                (false, BrickDamageState::HeavilyCracked) => &self.metal_full_heavy,
                (false, BrickDamageState::Cracked) => &self.metal_full_cracked,
                (false, _) => &self.metal_full_intact,
            },
            BrickKind::SteelGrate => {
                if is_half {
                    &self.grate_half
                } else {
                    &self.grate_full
                }
            }
        }
    }

    /// Returns the textured industrial pickup sprite for `kind`.
    pub fn pickup_texture(&self, kind: PowerUpKind) -> &Texture2D {
        match kind {
            PowerUpKind::OversizedBeam => &self.pickup_oversized,
            PowerUpKind::LaserExt => &self.pickup_laser,
            PowerUpKind::MultiBall => &self.pickup_multiball,
            PowerUpKind::BonusScore => &self.pickup_bonus_coin,
            PowerUpKind::IntegrityRepair => &self.pickup_repair,
        }
    }
}

/// Deterministic texture variant hash derived from a brick's canonical grid position.
pub fn brick_variant_index(brick: &Brick) -> usize {
    let gx = (brick.bounds.x * 0.1).round() as i32;
    let gy = (brick.bounds.y * 0.1).round() as i32;
    let h = (gx.wrapping_mul(73_856_093) ^ gy.wrapping_mul(19_349_663)) as u32;
    (h ^ (h >> 11)) as usize
}

// ---------------------------------------------------------------------------
// 1. Bulkhead, Playfield Backplate, Frame Rails, Girders & Hazard Stripes
// ---------------------------------------------------------------------------

fn generate_bulkhead_panel(w: u16, h: u16) -> RgbaSurface {
    let mut s = RgbaSurface::new(w, h);
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let fx = x as f32 / w as f32;
            let fy = y as f32 / h as f32;
            let grime = fbm2(fx * 5.0, fy * 5.0, 17, 3);
            let streak = value_noise(fx * 3.0, fy * 28.0, 31) * 0.03;
            let edge_vignette = ((fx - 0.5).abs().max((fy - 0.5).abs()) * 2.0).powf(2.2) * 0.045;

            let base = 0.155 + (grime - 0.5) * 0.055 + streak - edge_vignette;
            let r = base * 0.96;
            let g = base * 1.01;
            let b = base * 1.07;
            s.set_pixel(x, y, r, g, b, 1.0);
        }
    }

    // Recessed panel seam lines around tile perimeter
    s.fill_rect(0, 0, w as i32, 2, [0.07, 0.08, 0.09, 0.92]);
    s.fill_rect(0, 0, 2, h as i32, [0.07, 0.08, 0.09, 0.92]);
    s.fill_rect(2, 2, w as i32 - 3, 1, [0.27, 0.30, 0.34, 0.65]);
    s.fill_rect(2, 2, 1, h as i32 - 3, [0.25, 0.28, 0.32, 0.55]);
    s.fill_rect(0, h as i32 - 1, w as i32, 1, [0.05, 0.06, 0.07, 0.85]);
    s.fill_rect(w as i32 - 1, 0, 1, h as i32, [0.05, 0.06, 0.07, 0.85]);

    // Subtle mid-panel horizontal joint
    let mid_y = h as i32 / 2;
    s.fill_rect(2, mid_y, w as i32 - 4, 1, [0.08, 0.09, 0.11, 0.60]);
    s.fill_rect(2, mid_y + 1, w as i32 - 4, 1, [0.24, 0.27, 0.31, 0.38]);

    // Corner panel bolts
    let pad = 10.0;
    let wf = w as f32;
    let hf = h as f32;
    let rivet_tint = [0.38, 0.42, 0.47];
    for (rx, ry) in [
        (pad, pad),
        (wf - pad, pad),
        (pad, hf - pad),
        (wf - pad, hf - pad),
    ] {
        s.draw_rivet(rx, ry, 2.6, rivet_tint);
    }

    s
}

fn generate_playfield_tile(w: u16, h: u16) -> RgbaSurface {
    let mut s = RgbaSurface::new(w, h);
    let cell = (w as i32 / 4).max(1); // 42px for 168x168

    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let fx = x as f32 / w as f32;
            let fy = y as f32 / h as f32;
            let grain = fbm2(fx * 9.0, fy * 9.0, 53, 3);
            let micro = hash2d(x, y, 71) * 0.014;

            let cx = x % cell;
            let cy = y % cell;
            let cell_edge = (cx.min(cell - 1 - cx).min(cy.min(cell - 1 - cy)) as f32 / 4.0).min(1.0);

            let base = 0.125 + (grain - 0.5) * 0.036 + micro - (1.0 - cell_edge) * 0.015;
            s.set_pixel(x, y, base * 0.96, base * 1.02, base * 1.06, 1.0);
        }
    }

    // Recessed grid grooves every 42px (minor and major lines matching PlayfieldGridConfig)
    for i in 0..4 {
        let pos = i * cell;
        let is_major = i == 0;
        let dark_alpha = if is_major { 0.72 } else { 0.46 };
        let hi_alpha = if is_major { 0.22 } else { 0.12 };

        // Vertical groove
        s.fill_rect(pos, 0, 1, h as i32, [0.04, 0.05, 0.06, dark_alpha]);
        s.fill_rect(pos + 1, 0, 1, h as i32, [0.30, 0.34, 0.39, hi_alpha]);
        // Horizontal groove
        s.fill_rect(0, pos, w as i32, 1, [0.04, 0.05, 0.06, dark_alpha]);
        s.fill_rect(0, pos + 1, w as i32, 1, [0.30, 0.34, 0.39, hi_alpha]);
    }

    // Crisp micro-crosshair node at the major (0, 0) intersection
    s.fill_rect(0, 0, 4, 4, [0.28, 0.32, 0.37, 0.45]);
    s
}

fn generate_frame_rail_vertical(w: u16, h: u16) -> RgbaSurface {
    let mut s = RgbaSurface::new(w, h);
    let wf = w as f32;
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let u = (x as f32 + 0.5) / wf;
            let brushed = (value_noise(x as f32 * 0.8, y as f32 * 0.06, 113) - 0.5) * 0.05;
            let grime = (fbm2(x as f32 * 0.08, y as f32 * 0.04, 127, 2) - 0.5) * 0.05;

            // Machined multi-step metallic profile across X
            let profile = if u < 0.12 {
                0.10 + u * 2.0
            } else if u < 0.26 {
                0.34 + (u - 0.12) * 0.8
            } else if u < 0.34 {
                0.15 // recessed outer channel
            } else if u < 0.68 {
                0.28 + ((u - 0.34) / 0.34 - 0.5).abs() * -0.10 + 0.06
            } else if u < 0.78 {
                0.13 // recessed inner bevel groove
            } else if u < 0.92 {
                0.42 - (u - 0.78) * 0.8
            } else {
                0.14
            };

            let v = (profile + brushed + grime).clamp(0.04, 0.85);
            s.set_pixel(x, y, v * 0.94, v * 1.00, v * 1.08, 1.0);
        }
    }

    // Horizontal segment plate seams + paired machined bolts every 64px
    let seg_h = 64;
    let mut sy = 0;
    while sy < h as i32 {
        s.fill_rect(0, sy, w as i32, 2, [0.06, 0.07, 0.08, 0.90]);
        s.fill_rect(2, sy + 2, w as i32 - 4, 1, [0.44, 0.48, 0.54, 0.52]);

        let bolt_y = sy as f32 + 11.0;
        let bolt_y2 = sy as f32 + seg_h as f32 - 11.0;
        for by in [bolt_y, bolt_y2] {
            if by < h as f32 - 3.0 {
                s.draw_rivet(wf * 0.42, by, 2.7, [0.46, 0.50, 0.56]);
                s.draw_rivet(wf * 0.60, by, 2.7, [0.46, 0.50, 0.56]);
            }
        }
        sy += seg_h;
    }

    // Crisp outer and inner border edge highlights
    s.fill_rect(0, 0, 1, h as i32, [0.05, 0.06, 0.07, 1.0]);
    s.fill_rect(w as i32 - 1, 0, 1, h as i32, [0.05, 0.06, 0.07, 1.0]);
    s.fill_rect(w as i32 - 3, 0, 1, h as i32, [0.56, 0.61, 0.68, 0.78]);
    s
}

fn generate_frame_rail_horizontal(w: u16, h: u16) -> RgbaSurface {
    let mut s = RgbaSurface::new(w, h);
    let hf = h as f32;
    for y in 0..h as i32 {
        let v_coord = (y as f32 + 0.5) / hf;
        let profile = if v_coord < 0.16 {
            0.14 + v_coord * 1.6
        } else if v_coord < 0.34 {
            0.40 - (v_coord - 0.16) * 0.45
        } else if v_coord < 0.72 {
            0.27
        } else if v_coord < 0.88 {
            0.19
        } else {
            0.44 // bright inner underside lip above playfield
        };

        for x in 0..w as i32 {
            let brushed = (value_noise(x as f32 * 0.06, y as f32 * 0.8, 139) - 0.5) * 0.05;
            let v = (profile + brushed).clamp(0.05, 0.82);
            s.set_pixel(x, y, v * 0.94, v * 1.00, v * 1.08, 1.0);
        }
    }

    // Periodic panel seams & rivets along horizontal lintel
    let seg_w = 64;
    let mut sx = 0;
    while sx < w as i32 {
        s.fill_rect(sx, 0, 2, h as i32, [0.06, 0.07, 0.08, 0.88]);
        s.fill_rect(sx + 2, 2, 1, h as i32 - 4, [0.42, 0.46, 0.52, 0.48]);
        s.draw_rivet(sx as f32 + 12.0, hf * 0.50, 2.5, [0.45, 0.49, 0.55]);
        s.draw_rivet(sx as f32 + seg_w as f32 - 12.0, hf * 0.50, 2.5, [0.45, 0.49, 0.55]);
        sx += seg_w;
    }

    s.fill_rect(0, 0, w as i32, 1, [0.05, 0.06, 0.07, 1.0]);
    s.fill_rect(0, h as i32 - 1, w as i32, 1, [0.05, 0.06, 0.07, 1.0]);
    s
}

fn generate_ceiling_girder(w: u16, h: u16) -> RgbaSurface {
    let mut s = RgbaSurface::new(w, h);
    let wf = w as f32;
    let hf = h as f32;
    for y in 0..h as i32 {
        let fy = y as f32 / hf;
        for x in 0..w as i32 {
            let fx = x as f32 / wf;
            // Tapered industrial overhead girder silhouette
            let margin = fy * 0.14;
            if fx < margin || fx > 1.0 - margin {
                continue;
            }
            let local_u = (fx - margin) / (1.0 - margin * 2.0);
            let bevel = if local_u < 0.14 || local_u > 0.86 {
                0.24
            } else {
                0.15
            };
            let grain = (fbm2(fx * 6.0, fy * 6.0, 163, 2) - 0.5) * 0.04;
            let shade = (bevel + (1.0 - fy) * 0.08 + grain).clamp(0.05, 0.55);
            s.set_pixel(x, y, shade * 0.94, shade * 1.00, shade * 1.08, 0.96);
        }
    }
    // Lower flange highlight and rivets
    s.fill_rect(12, h as i32 - 5, w as i32 - 24, 3, [0.30, 0.34, 0.40, 0.85]);
    s.fill_rect(12, h as i32 - 2, w as i32 - 24, 2, [0.05, 0.06, 0.08, 0.95]);
    for rx in [wf * 0.26, wf * 0.50, wf * 0.74] {
        s.draw_rivet(rx, hf * 0.42, 2.6, [0.38, 0.42, 0.48]);
    }
    s
}

fn generate_hazard_stripe(w: u16, h: u16) -> RgbaSurface {
    let mut s = RgbaSurface::new(w, h);
    let period = 24.0;
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let diag = (x as f32 + y as f32).rem_euclid(period) / period;
            let aa = 0.06;
            let stripe_mask = if diag < 0.5 {
                let d0 = (diag / aa).min(1.0);
                let d1 = ((0.5 - diag) / aa).min(1.0);
                d0.min(d1)
            } else {
                0.0
            };
            let wear = (fbm2(x as f32 * 0.08, y as f32 * 0.12, 191, 2) - 0.5) * 0.12;
            let r = (0.11 + stripe_mask * 0.76 + wear).clamp(0.04, 0.95);
            let g = (0.12 + stripe_mask * 0.54 + wear * 0.8).clamp(0.04, 0.80);
            let b = (0.14 + stripe_mask * 0.07 + wear * 0.4).clamp(0.04, 0.35);
            s.set_pixel(x, y, r, g, b, 1.0);
        }
    }
    s.fill_rect(0, 0, w as i32, 2, [0.05, 0.06, 0.07, 0.95]);
    s.fill_rect(0, h as i32 - 2, w as i32, 2, [0.05, 0.06, 0.07, 0.95]);
    s
}

// ---------------------------------------------------------------------------
// 2. Industrial Copper & Steel Pipes, Elbows & Bolted Flanges
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PipeMaterial {
    Copper,
    Steel,
}

impl PipeMaterial {
    fn palette(self) -> ([f32; 3], [f32; 3], [f32; 3]) {
        match self {
            Self::Copper => (
                [0.22, 0.12, 0.08], // shadow
                [0.58, 0.34, 0.21], // mid copper/bronze
                [0.92, 0.68, 0.48], // specular highlight
            ),
            Self::Steel => (
                [0.10, 0.12, 0.14], // shadow
                [0.34, 0.38, 0.43], // mid gunmetal
                [0.72, 0.78, 0.85], // specular highlight
            ),
        }
    }
}

fn shade_pipe_cylinder(u_norm: f32, noise: f32, mat: PipeMaterial) -> [f32; 3] {
    // u_norm in [-1, 1] across pipe radius; cylindrical normal (nx, nz)
    let nx = u_norm.clamp(-1.0, 1.0);
    let nz = (1.0 - nx * nx).max(0.0).sqrt();
    let (dark, mid, spec_col) = mat.palette();

    // Key light from top-left (-0.52, 0.85) plus subtle opposite bounce light
    let key = (nx * -0.52 + nz * 0.85).clamp(0.0, 1.0);
    let bounce = (nx * 0.65 + nz * 0.25).clamp(0.0, 1.0) * 0.22;
    let diffuse = (key * 0.88 + bounce).clamp(0.0, 1.0);
    let spec = key.powf(11.0) * 0.72;

    let grime = (noise - 0.5) * 0.08;
    let r = dark[0] + (mid[0] - dark[0]) * diffuse + spec_col[0] * spec + grime;
    let g = dark[1] + (mid[1] - dark[1]) * diffuse + spec_col[1] * spec + grime * 0.9;
    let b = dark[2] + (mid[2] - dark[2]) * diffuse + spec_col[2] * spec + grime * 0.8;

    // Crisp dark edge outline near silhouette |u| -> 1
    let edge = smoothstep((1.0 - u_norm.abs()) * 4.5);
    let edge_mul = 0.28 + 0.72 * edge;
    [
        (r * edge_mul).clamp(0.0, 1.0),
        (g * edge_mul).clamp(0.0, 1.0),
        (b * edge_mul).clamp(0.0, 1.0),
    ]
}

fn generate_pipe_straight(w: u16, h: u16, vertical: bool, mat: PipeMaterial) -> RgbaSurface {
    let mut s = RgbaSurface::new(w, h);
    let seed = if mat == PipeMaterial::Copper { 211 } else { 223 };
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let (radial, axial) = if vertical {
                ((x as f32 + 0.5) / w as f32 * 2.0 - 1.0, y as f32 / h as f32)
            } else {
                ((y as f32 + 0.5) / h as f32 * 2.0 - 1.0, x as f32 / w as f32)
            };
            let tube_r = 0.86;
            let abs_r = radial.abs();
            let cov = ((tube_r - abs_r) * 10.0 + 0.5).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let n = fbm2(radial * 2.5, axial * 6.0, seed, 2);
            let rgb = shade_pipe_cylinder(radial / tube_r, n, mat);
            s.set_pixel(x, y, rgb[0], rgb[1], rgb[2], cov);
        }
    }
    s
}

/// Generates a 90-degree curved pipe elbow inside a `size x size` square connecting the
/// **bottom edge** (`x = 0.5, y = 1.0`) to the **right edge** (`x = 1.0, y = 0.5`).
/// Rotate by 0°, 90°, 180°, or 270° in Macroquad to orient into any corner.
fn generate_pipe_elbow(size: u16, mat: PipeMaterial) -> RgbaSurface {
    let mut s = RgbaSurface::new(size, size);
    let sf = size as f32;
    // Bend center sits at bottom-right corner `(sf, sf)` with centerline radius `0.5 * sf`.
    let center_r = sf * 0.5;
    let half_tube = sf * 0.43 * 0.5; // matches straight pipe width when elbow = 2x pipe width
    let seed = if mat == PipeMaterial::Copper { 233 } else { 241 };

    for y in 0..size as i32 {
        for x in 0..size as i32 {
            let dx = (x as f32 + 0.5) - sf;
            let dy = (y as f32 + 0.5) - sf;
            let dist = dx.hypot(dy);
            let offset = dist - center_r;
            let u = offset / half_tube;
            let cov = ((1.0 - u.abs()) * half_tube * 0.85 + 0.5).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let angle = dy.atan2(dx);
            let n = fbm2(angle * 3.0, u * 2.0, seed, 2);
            let rgb = shade_pipe_cylinder(u, n, mat);
            s.set_pixel(x, y, rgb[0], rgb[1], rgb[2], cov);
        }
    }
    s
}

fn generate_pipe_flange(w: u16, h: u16, horizontal_collar: bool, mat: PipeMaterial) -> RgbaSurface {
    let mut s = RgbaSurface::new(w, h);
    let seed = if mat == PipeMaterial::Copper { 251 } else { 257 };
    let wf = w as f32;
    let hf = h as f32;
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let d = sd_rounded_box(
                x as f32 + 0.5,
                y as f32 + 0.5,
                wf * 0.5,
                hf * 0.5,
                wf * 0.46,
                hf * 0.44,
                3.0,
            );
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let (u, v) = if horizontal_collar {
                ((x as f32 + 0.5) / wf * 2.0 - 1.0, (y as f32 + 0.5) / hf)
            } else {
                ((y as f32 + 0.5) / hf * 2.0 - 1.0, (x as f32 + 0.5) / wf)
            };
            let n = fbm2(u * 2.0, v * 2.0, seed, 2);
            let mut rgb = shade_pipe_cylinder(u * 0.92, n, mat);
            // Collar ridge bevel along the short axis
            let ridge = 1.0 - ((v - 0.5).abs() * 2.0).powf(2.0) * 0.35;
            for c in &mut rgb {
                *c = (*c * ridge * 1.12).clamp(0.0, 1.0);
            }
            s.set_pixel(x, y, rgb[0], rgb[1], rgb[2], cov);
        }
    }

    // Small end bolts on the flange
    let tint = match mat {
        PipeMaterial::Copper => [0.70, 0.46, 0.30],
        PipeMaterial::Steel => [0.54, 0.58, 0.64],
    };
    if horizontal_collar {
        s.draw_rivet(5.5, hf * 0.5, 2.0, tint);
        s.draw_rivet(wf - 5.5, hf * 0.5, 2.0, tint);
    } else {
        s.draw_rivet(wf * 0.5, 5.5, 2.0, tint);
        s.draw_rivet(wf * 0.5, hf - 5.5, 2.0, tint);
    }
    s
}

// ---------------------------------------------------------------------------
// 3. Textured Industrial Bricks (Terracotta, Stone, Riveted Metal, Steel Grate)
// ---------------------------------------------------------------------------

fn apply_brick_bevel_and_frame(
    s: &mut RgbaSurface,
    top_hi: [f32; 3],
    bot_shadow: [f32; 3],
    border: [f32; 3],
) {
    let w = s.width as i32;
    let h = s.height as i32;
    let wf = w as f32;
    let hf = h as f32;

    // Soft outer rounded corner darkening + directional 3D masonry bevel
    for y in 0..h {
        for x in 0..w {
            let d = sd_rounded_box(
                x as f32 + 0.5,
                y as f32 + 0.5,
                wf * 0.5,
                hf * 0.5,
                wf * 0.5 - 1.0,
                hf * 0.5 - 1.0,
                5.0,
            );
            if d > 0.8 {
                s.set_pixel(x, y, 0.0, 0.0, 0.0, 0.0);
                continue;
            }
            let alpha = (0.8 - d).clamp(0.0, 1.0);
            let mut p = s.get_pixel(x, y);

            // Top & left illuminated chamfer
            let top_w = ((6.0 - y as f32) / 6.0).clamp(0.0, 1.0);
            let left_w = ((6.0 - x as f32) / 6.0).clamp(0.0, 1.0);
            let hi = (top_w * 0.80 + left_w * 0.55).min(1.0) * 0.36;

            // Bottom & right deep shadow chamfer
            let bot_w = ((6.0 - (h - 1 - y) as f32) / 6.0).clamp(0.0, 1.0);
            let right_w = ((6.0 - (w - 1 - x) as f32) / 6.0).clamp(0.0, 1.0);
            let sh = (bot_w * 0.85 + right_w * 0.65).min(1.0) * 0.50;

            p[0] = (p[0] * (1.0 - sh) + bot_shadow[0] * sh + top_hi[0] * hi).clamp(0.0, 1.0);
            p[1] = (p[1] * (1.0 - sh) + bot_shadow[1] * sh + top_hi[1] * hi).clamp(0.0, 1.0);
            p[2] = (p[2] * (1.0 - sh) + bot_shadow[2] * sh + top_hi[2] * hi).clamp(0.0, 1.0);

            // Crisp dark mortar outline near edge
            if d > -2.4 {
                let border_t = smoothstep((d + 2.4) / 2.2);
                p[0] = p[0] * (1.0 - border_t) + border[0] * border_t;
                p[1] = p[1] * (1.0 - border_t) + border[1] * border_t;
                p[2] = p[2] * (1.0 - border_t) + border[2] * border_t;
            }

            s.set_pixel(x, y, p[0], p[1], p[2], alpha);
        }
    }
}

fn draw_brick_crack_overlay(s: &mut RgbaSurface, crack_level: u8, hot_glow: bool) {
    if crack_level == 0 {
        return;
    }
    let wf = s.width as f32;
    let hf = s.height as f32;

    let primary: &[(f32, f32)] = &[
        (0.62 * wf, 0.04 * hf),
        (0.57 * wf, 0.25 * hf),
        (0.52 * wf, 0.44 * hf),
        (0.61 * wf, 0.64 * hf),
        (0.55 * wf, 0.96 * hf),
    ];
    let branch_a: &[(f32, f32)] = &[
        (0.52 * wf, 0.44 * hf),
        (0.68 * wf, 0.48 * hf),
        (0.81 * wf, 0.56 * hf),
    ];
    let branch_b: &[(f32, f32)] = &[
        (0.61 * wf, 0.64 * hf),
        (0.72 * wf, 0.78 * hf),
    ];

    let draw_fissure = |surf: &mut RgbaSurface, pts: &[(f32, f32)], w_core: f32| {
        // Optional subtle orange heat glow on critical metal stress cracks
        if hot_glow {
            surf.draw_polyline_aa(pts, w_core + 4.5, [0.98, 0.50, 0.14, 0.30], false);
        }
        // Chipped bright edge offset down-right
        let shifted: Vec<(f32, f32)> = pts.iter().map(|&(x, y)| (x + 1.8, y + 1.4)).collect();
        surf.draw_polyline_aa(&shifted, w_core * 0.85, [0.92, 0.90, 0.86, 0.34], false);
        // Deep dark crevice
        surf.draw_polyline_aa(pts, w_core, [0.06, 0.05, 0.05, 0.94], false);
        if hot_glow {
            surf.draw_polyline_aa(pts, (w_core * 0.42).max(1.0), [1.0, 0.68, 0.24, 0.62], false);
        }
    };

    draw_fissure(s, primary, 3.0);
    draw_fissure(s, branch_a, 2.2);
    draw_fissure(s, branch_b, 1.8);

    if crack_level >= 2 {
        let secondary: &[(f32, f32)] = &[
            (0.24 * wf, 0.05 * hf),
            (0.31 * wf, 0.32 * hf),
            (0.36 * wf, 0.52 * hf),
            (0.27 * wf, 0.74 * hf),
            (0.21 * wf, 0.95 * hf),
        ];
        let bridge: &[(f32, f32)] = &[
            (0.36 * wf, 0.52 * hf),
            (0.45 * wf, 0.48 * hf),
            (0.52 * wf, 0.44 * hf),
        ];
        draw_fissure(s, secondary, 2.8);
        draw_fissure(s, bridge, 2.1);
    }
}

fn generate_terracotta_brick(w: u16, h: u16, seed: u32) -> RgbaSurface {
    let mut s = RgbaSurface::new(w, h);
    let wf = w as f32;
    let hf = h as f32;
    // Slight kiln-fired color variation between variants
    let warm_shift = ((seed % 3) as f32 - 1.0) * 0.045;

    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let fx = x as f32 / wf;
            let fy = y as f32 / hf;
            let mottle = fbm2(fx * 5.2, fy * 3.8, seed, 3);
            let grain = fbm2(fx * 18.0, fy * 12.0, seed + 17, 2);
            let pit = if hash2d(x / 2, y / 2, seed + 41) > 0.975 {
                -0.14
            } else {
                0.0
            };
            // Subtle darker weathering toward the bottom and edges
            let wear = (fy * 0.08) + ((fx - 0.5).abs() * 0.06);

            let r = (0.76 + warm_shift + (mottle - 0.5) * 0.22 + (grain - 0.5) * 0.08 + pit - wear)
                .clamp(0.18, 0.94);
            let g = (0.37 + warm_shift * 0.55 + (mottle - 0.5) * 0.14 + (grain - 0.5) * 0.06
                + pit * 0.7
                - wear * 0.7)
                .clamp(0.10, 0.65);
            let b = (0.23 + (mottle - 0.5) * 0.09 + (grain - 0.5) * 0.04 + pit * 0.5 - wear * 0.5)
                .clamp(0.06, 0.45);
            s.set_pixel(x, y, r, g, b, 1.0);
        }
    }

    apply_brick_bevel_and_frame(
        &mut s,
        [0.95, 0.62, 0.42],
        [0.22, 0.09, 0.06],
        [0.12, 0.08, 0.07],
    );
    s
}

fn generate_stone_brick(w: u16, h: u16, crack_level: u8, seed: u32) -> RgbaSurface {
    let mut s = RgbaSurface::new(w, h);
    let wf = w as f32;
    let hf = h as f32;
    let damage_dim = if crack_level > 0 { 0.87 } else { 1.0 };

    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let fx = x as f32 / wf;
            let fy = y as f32 / hf;
            let mineral = fbm2(fx * 6.5, fy * 4.5, seed, 3);
            let speckle = (hash2d(x, y, seed + 29) - 0.5) * 0.075;
            let soot = if fy > 0.65 { (fy - 0.65) * 0.16 } else { 0.0 };

            let base = (0.68 + (mineral - 0.5) * 0.16 + speckle - soot) * damage_dim;
            let r = (base * 1.01).clamp(0.16, 0.92);
            let g = (base * 0.99).clamp(0.16, 0.90);
            let b = (base * 0.94).clamp(0.15, 0.86);
            s.set_pixel(x, y, r, g, b, 1.0);
        }
    }

    // Recessed inner masonry slab bevel matching Screenshot.jpeg's grey concrete blocks
    let inset = 8;
    if w as i32 > inset * 2 + 8 && h as i32 > inset * 2 + 8 {
        s.stroke_rect(
            inset,
            inset,
            w as i32 - inset * 2,
            h as i32 - inset * 2,
            1,
            [0.36, 0.36, 0.34, 0.45],
        );
    }

    // Subtle recessed anchor dimples near corners (like the light stone blocks in Screenshot.jpeg)
    let px = (wf * 0.09).clamp(7.0, 12.0);
    let py = (hf * 0.22).clamp(7.0, 13.0);
    for (rx, ry) in [(px, py), (wf - px, py), (px, hf - py), (wf - px, hf - py)] {
        s.draw_rivet(rx, ry, 2.1, [0.56, 0.56, 0.53]);
    }

    draw_brick_crack_overlay(&mut s, crack_level, false);
    apply_brick_bevel_and_frame(
        &mut s,
        [0.92, 0.91, 0.87],
        [0.24, 0.24, 0.23],
        [0.14, 0.15, 0.16],
    );
    s
}

fn generate_metal_brick(w: u16, h: u16, crack_level: u8, seed: u32) -> RgbaSurface {
    let mut s = RgbaSurface::new(w, h);
    let wf = w as f32;
    let hf = h as f32;
    let damage_dim = match crack_level {
        0 => 1.0,
        1 => 0.90,
        _ => 0.82,
    };

    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let fx = x as f32 / wf;
            let fy = y as f32 / hf;
            // Brushed horizontal steel grain + metallic diagonal sheen
            let brush = (value_noise(fx * 3.5, fy * 34.0, seed) - 0.5) * 0.08;
            let sheen = ((fx * 0.75 + fy * 0.35 - 0.45).abs() * -0.18 + 0.09).max(-0.06);
            let rust_map = fbm2(fx * 4.5, fy * 3.2, seed + 53, 3);
            // Subtle warm copper-rust patina around corners/edges (matching Screenshot.jpeg)
            let corner_prox = ((fx - 0.5).abs() * 1.4 + (fy - 0.5).abs() * 0.9).clamp(0.0, 1.0);
            let rust = smoothstep((rust_map * 0.65 + corner_prox * 0.50 - 0.68) * 3.2) * 0.52;

            let steel = (0.45 + brush + sheen) * damage_dim;
            let sr = steel * 0.93;
            let sg = steel * 1.00;
            let sb = steel * 1.09;

            let r = (sr * (1.0 - rust) + 0.56 * rust).clamp(0.10, 0.86);
            let g = (sg * (1.0 - rust) + 0.30 * rust).clamp(0.10, 0.82);
            let b = (sb * (1.0 - rust) + 0.17 * rust).clamp(0.10, 0.88);
            s.set_pixel(x, y, r, g, b, 1.0);
        }
    }

    // Recessed armor plate seam
    let inset = 8;
    if w as i32 > inset * 2 + 8 && h as i32 > inset * 2 + 8 {
        s.stroke_rect(
            inset,
            inset,
            w as i32 - inset * 2,
            h as i32 - inset * 2,
            2,
            [0.12, 0.14, 0.17, 0.80],
        );
        s.stroke_rect(
            inset + 2,
            inset + 2,
            w as i32 - inset * 2 - 4,
            h as i32 - inset * 2 - 4,
            1,
            [0.64, 0.70, 0.76, 0.36],
        );
    }

    // 4 heavy domed industrial corner rivets
    let rx_off = (wf * 0.10).clamp(8.0, 14.0);
    let ry_off = (hf * 0.24).clamp(9.0, 15.0);
    for (rx, ry) in [
        (rx_off, ry_off),
        (wf - rx_off, ry_off),
        (rx_off, hf - ry_off),
        (wf - rx_off, hf - ry_off),
    ] {
        s.draw_rivet(rx, ry, 3.6, [0.58, 0.63, 0.70]);
    }

    draw_brick_crack_overlay(&mut s, crack_level, crack_level >= 2);
    apply_brick_bevel_and_frame(
        &mut s,
        [0.78, 0.84, 0.90],
        [0.12, 0.14, 0.17],
        [0.10, 0.12, 0.14],
    );
    s
}

fn generate_steel_grate_brick(w: u16, h: u16) -> RgbaSurface {
    let mut s = RgbaSurface::new(w, h);
    let wf = w as f32;
    let hf = h as f32;

    // Outer machined steel housing
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let fx = x as f32 / wf;
            let fy = y as f32 / hf;
            let brush = (value_noise(fx * 4.0, fy * 28.0, 311) - 0.5) * 0.06;
            let v = (0.37 + brush + (0.5 - fy) * 0.08).clamp(0.12, 0.75);
            s.set_pixel(x, y, v * 0.95, v * 1.00, v * 1.06, 1.0);
        }
    }

    // Deep recessed vent cavity with 3D-shaded vertical grille bars
    let pad_x = (wf * 0.13).round() as i32;
    let pad_y = (hf * 0.19).round() as i32;
    let inner_w = (w as i32 - pad_x * 2).max(10);
    let inner_h = (h as i32 - pad_y * 2).max(10);

    // Dark shaft backing
    s.fill_rect(pad_x, pad_y, inner_w, inner_h, [0.06, 0.07, 0.09, 1.0]);

    let bar_count = ((inner_w as f32 / 14.0).round() as i32).clamp(3, 9);
    let pitch = inner_w as f32 / bar_count as f32;
    let bar_w = (pitch * 0.56).max(3.0);

    for i in 0..bar_count {
        let bx_center = pad_x as f32 + (i as f32 + 0.5) * pitch;
        let bx0 = (bx_center - bar_w * 0.5).floor() as i32;
        let bx1 = (bx_center + bar_w * 0.5).ceil() as i32;
        for y in (pad_y + 2)..(pad_y + inner_h - 2) {
            let fy = (y - pad_y) as f32 / inner_h as f32;
            let v_shade = 0.82 + (1.0 - (fy - 0.45).abs() * 1.2).clamp(0.0, 1.0) * 0.25;
            for x in bx0..=bx1 {
                if x < pad_x + 1 || x >= pad_x + inner_w - 1 {
                    continue;
                }
                let u = ((x as f32 + 0.5) - bx_center) / (bar_w * 0.5);
                if u.abs() > 1.0 {
                    continue;
                }
                let nz = (1.0 - u * u).max(0.0).sqrt();
                let light = (u * -0.5 + nz * 0.86).clamp(0.0, 1.0);
                let spec = light.powf(6.0) * 0.38;
                let v = (0.20 + light * 0.42 + spec) * v_shade;
                s.set_pixel(x, y, v * 0.94, v * 1.00, v * 1.08, 1.0);
            }
        }
    }

    // Inner bevel frame around vent opening
    s.stroke_rect(pad_x, pad_y, inner_w, inner_h, 2, [0.10, 0.12, 0.15, 0.95]);
    s.fill_rect(pad_x + 1, pad_y + inner_h - 1, inner_w - 2, 1, [0.64, 0.70, 0.76, 0.75]);

    // 4 heavy corner bolts
    let rx_off = (pad_x as f32 * 0.52).clamp(6.0, 12.0);
    let ry_off = (pad_y as f32 * 0.65).clamp(7.0, 12.0);
    for (rx, ry) in [
        (rx_off, ry_off),
        (wf - rx_off, ry_off),
        (rx_off, hf - ry_off),
        (wf - rx_off, hf - ry_off),
    ] {
        s.draw_rivet(rx, ry, 3.0, [0.60, 0.65, 0.72]);
    }

    apply_brick_bevel_and_frame(
        &mut s,
        [0.74, 0.80, 0.86],
        [0.10, 0.12, 0.15],
        [0.08, 0.09, 0.11],
    );
    s
}

// ---------------------------------------------------------------------------
// 4. Industrial Paddle Chassis, Extensions, Turrets & Metallic Ball
// ---------------------------------------------------------------------------

fn generate_paddle_chassis(w: u16, h: u16) -> RgbaSurface {
    let mut s = RgbaSurface::new(w, h);
    let wf = w as f32;
    let hf = h as f32;

    // Step 1: Armored brushed steel outer chassis with rounded industrial profile
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let d = sd_rounded_box(fx, fy, wf * 0.5, hf * 0.5, wf * 0.5 - 2.0, hf * 0.5 - 2.0, 10.0);
            if d > 0.8 {
                continue;
            }
            let cov = (0.8 - d).clamp(0.0, 1.0);
            let ny = (fy / hf) * 2.0 - 1.0;
            let brush = (value_noise(fx * 0.05, fy * 0.7, 401) - 0.5) * 0.05;
            // Metallic cylinder-like vertical shading (bright upper shoulder, darker underbelly)
            let v_grad = 0.78 - ny * 0.24 - ny * ny * 0.18 + brush;
            let r = (v_grad * 0.94).clamp(0.14, 0.96);
            let g = (v_grad * 0.99).clamp(0.16, 0.97);
            let b = (v_grad * 1.05).clamp(0.18, 1.00);
            s.set_pixel(x, y, r, g, b, cov);
        }
    }

    // Step 2: Upper-left and upper-right yellow/black diagonal hazard stripe shoulders
    // (echoing the signature industrial bumper shoulders in Screenshot.jpeg)
    let shoulder_y0 = 4;
    let shoulder_h = 9;
    let left_sh_x0 = (wf * 0.11) as i32;
    let left_sh_w = (wf * 0.21) as i32;
    let right_sh_x0 = (wf * 0.68) as i32;
    let right_sh_w = (wf * 0.21) as i32;

    for (sx0, sw) in [(left_sh_x0, left_sh_w), (right_sh_x0, right_sh_w)] {
        for y in shoulder_y0..(shoulder_y0 + shoulder_h) {
            for x in sx0..(sx0 + sw) {
                let phase = ((x + y) as f32).rem_euclid(14.0) / 14.0;
                let is_amber = phase < 0.52;
                let col = if is_amber {
                    [0.92, 0.66, 0.18, 0.96]
                } else {
                    [0.10, 0.11, 0.13, 0.98]
                };
                s.blend_pixel(x, y, col[0], col[1], col[2], col[3]);
            }
        }
        s.stroke_rect(sx0, shoulder_y0, sw, shoulder_h, 1, [0.08, 0.09, 0.11, 0.95]);
    }

    // Step 3: Recessed dark left & right copper coil bays with 3D wound springs
    let bay_y = 16;
    let bay_h = 18;
    let left_bay_x = (wf * 0.105) as i32;
    let bay_w = (wf * 0.215) as i32;
    let right_bay_x = (wf * 0.68) as i32;

    for bx in [left_bay_x, right_bay_x] {
        s.fill_rect(bx, bay_y, bay_w, bay_h, [0.07, 0.08, 0.10, 1.0]);
        let coils = 6;
        let pitch = bay_w as f32 / coils as f32;
        let coil_w = (pitch * 0.56).max(3.0);
        for c in 0..coils {
            let cx = bx as f32 + (c as f32 + 0.5) * pitch;
            for y in (bay_y + 2)..(bay_y + bay_h - 2) {
                let vy = ((y - bay_y) as f32 / bay_h as f32) * 2.0 - 1.0;
                let v_light = (1.0 - vy * vy * 0.45) * (0.95 - vy * 0.25);
                for x in ((cx - coil_w * 0.5).floor() as i32)..=((cx + coil_w * 0.5).ceil() as i32) {
                    let u = ((x as f32 + 0.5) - cx) / (coil_w * 0.5);
                    if u.abs() > 1.0 {
                        continue;
                    }
                    let rgb = shade_pipe_cylinder(u, 0.5, PipeMaterial::Copper);
                    s.set_pixel(
                        x,
                        y,
                        (rgb[0] * v_light * 1.15).clamp(0.0, 1.0),
                        (rgb[1] * v_light * 1.12).clamp(0.0, 1.0),
                        (rgb[2] * v_light * 1.05).clamp(0.0, 1.0),
                        1.0,
                    );
                }
            }
        }
        s.stroke_rect(bx, bay_y, bay_w, bay_h, 2, [0.16, 0.18, 0.22, 0.95]);
    }

    // Step 4: Central heavy steel housing & glowing amber plasma core bar
    let core_x = (wf * 0.355) as i32;
    let core_w = (wf * 0.29) as i32;
    let core_y = 19;
    let core_h = 11;
    s.fill_rect(core_x - 4, core_y - 3, core_w + 8, core_h + 6, [0.12, 0.13, 0.16, 1.0]);
    for y in core_y..(core_y + core_h) {
        let vy = ((y - core_y) as f32 + 0.5) / core_h as f32;
        let center_heat = 1.0 - ((vy - 0.5).abs() * 2.0).powf(1.4);
        for x in core_x..(core_x + core_w) {
            let vx = ((x - core_x) as f32 + 0.5) / core_w as f32;
            let end_fade = 1.0 - ((vx - 0.5).abs() * 2.0).powf(4.0) * 0.35;
            let h_val = (center_heat * end_fade).clamp(0.0, 1.0);
            let r = (0.94 + 0.06 * h_val).clamp(0.0, 1.0);
            let g = (0.48 + 0.46 * h_val).clamp(0.0, 1.0);
            let b = (0.10 + 0.72 * h_val * h_val).clamp(0.0, 1.0);
            s.set_pixel(x, y, r, g, b, 1.0);
        }
    }
    s.stroke_rect(core_x - 3, core_y - 2, core_w + 6, core_h + 4, 1, [0.36, 0.40, 0.46, 0.90]);

    // Step 5: Heavy armored left & right end-caps with glowing amber side emitters + rivets
    let cap_w = (wf * 0.088) as i32;
    for (cx0, is_left) in [(3, true), (w as i32 - 3 - cap_w, false)] {
        for y in 4..(h as i32 - 4) {
            let ny = (y as f32 / hf) * 2.0 - 1.0;
            let shade = 0.44 - ny * 0.14 - ny * ny * 0.12;
            for x in cx0..(cx0 + cap_w) {
                if s.get_pixel(x, y)[3] > 0.5 {
                    s.blend_pixel(x, y, shade * 0.94, shade * 1.00, shade * 1.08, 0.85);
                }
            }
        }
        // Glowing side amber bumper lamp
        let lamp_x = if is_left { cx0 + 2 } else { cx0 + cap_w - 7 };
        s.fill_rect(lamp_x, 15, 5, 18, [0.98, 0.64, 0.18, 1.0]);
        s.fill_rect(lamp_x + 1, 18, 3, 12, [1.0, 0.94, 0.74, 1.0]);
    }

    // Structural panel bolts across chassis brackets
    let bolt_tint = [0.64, 0.69, 0.76];
    for &(rx, ry) in &[
        (wf * 0.085, 10.0),
        (wf * 0.085, hf - 10.0),
        (wf * 0.915, 10.0),
        (wf * 0.915, hf - 10.0),
        (wf * 0.34, 10.0),
        (wf * 0.66, 10.0),
        (wf * 0.34, hf - 10.0),
        (wf * 0.66, hf - 10.0),
    ] {
        s.draw_rivet(rx, ry, 2.4, bolt_tint);
    }

    // Crisp outer dark contour rim around chassis silhouette
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let d = sd_rounded_box(
                x as f32 + 0.5,
                y as f32 + 0.5,
                wf * 0.5,
                hf * 0.5,
                wf * 0.5 - 2.0,
                hf * 0.5 - 2.0,
                10.0,
            );
            if d > -2.5 && d <= 0.6 {
                let rim = smoothstep((d + 2.5) / 2.2);
                s.blend_pixel(x, y, 0.07, 0.08, 0.10, rim * 0.95);
            }
        }
    }

    s
}

fn generate_paddle_oversized_wing(w: u16, h: u16) -> RgbaSurface {
    let mut s = RgbaSurface::new(w, h);
    let wf = w as f32;
    let hf = h as f32;
    for y in 0..h as i32 {
        let vy = (y as f32 + 0.5) / hf;
        let rail = 1.0 - ((vy - 0.5).abs() * 2.0).powf(1.6);
        for x in 0..w as i32 {
            let d = sd_rounded_box(
                x as f32 + 0.5,
                y as f32 + 0.5,
                wf * 0.5,
                hf * 0.5,
                wf * 0.5 - 1.5,
                hf * 0.5 - 1.5,
                4.0,
            );
            let cov = (0.6 - d).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let r = (0.14 + rail * 0.38).clamp(0.0, 1.0);
            let g = (0.48 + rail * 0.44).clamp(0.0, 1.0);
            let b = (0.68 + rail * 0.32).clamp(0.0, 1.0);
            s.set_pixel(x, y, r, g, b, cov);
        }
    }
    // Bright energy rail bars top & bottom
    s.fill_rect(4, 5, w as i32 - 8, 3, [0.76, 0.96, 1.0, 0.96]);
    s.fill_rect(4, h as i32 - 8, w as i32 - 8, 3, [0.76, 0.96, 1.0, 0.96]);
    s.stroke_rect(1, 1, w as i32 - 2, h as i32 - 2, 2, [0.08, 0.12, 0.16, 0.92]);
    s
}

fn generate_paddle_turret(w: u16, h: u16) -> RgbaSurface {
    let mut s = RgbaSurface::new(w, h);
    let wf = w as f32;
    let cx = wf * 0.5;

    // Lower mount collar
    for y in (h as i32 - 12)..h as i32 {
        for x in 2..(w as i32 - 2) {
            let u = ((x as f32 + 0.5) - cx) / (wf * 0.44);
            let rgb = shade_pipe_cylinder(u.clamp(-1.0, 1.0), 0.5, PipeMaterial::Steel);
            s.set_pixel(x, y, rgb[0], rgb[1], rgb[2], 1.0);
        }
    }
    // Barrel shaft
    for y in 6..(h as i32 - 10) {
        for x in 7..(w as i32 - 7) {
            let u = ((x as f32 + 0.5) - cx) / (wf * 0.28);
            let mut rgb = shade_pipe_cylinder(u.clamp(-1.0, 1.0), 0.5, PipeMaterial::Copper);
            // Warm crimson-amber industrial blaster tint
            rgb[0] = (rgb[0] * 1.25).clamp(0.0, 1.0);
            rgb[1] = (rgb[1] * 0.80).clamp(0.0, 1.0);
            rgb[2] = (rgb[2] * 0.65).clamp(0.0, 1.0);
            s.set_pixel(x, y, rgb[0], rgb[1], rgb[2], 1.0);
        }
    }
    // Glowing emitter muzzle tip
    s.fill_circle_aa(cx, 6.0, 4.2, [1.0, 0.66, 0.24, 0.95]);
    s.fill_circle_aa(cx, 5.5, 2.2, [1.0, 0.96, 0.84, 1.0]);
    s
}

fn generate_metallic_ball(size: u16) -> RgbaSurface {
    let mut s = RgbaSurface::new(size, size);
    let sf = size as f32;
    let cx = sf * 0.5;
    let cy = sf * 0.5;
    let radius = sf * 0.46;

    for y in 0..size as i32 {
        for x in 0..size as i32 {
            let dx = (x as f32 + 0.5) - cx;
            let dy = (y as f32 + 0.5) - cy;
            let dist = dx.hypot(dy);
            let cov = (radius - dist + 0.6).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let nx = (dx / radius).clamp(-1.0, 1.0);
            let ny = (dy / radius).clamp(-1.0, 1.0);
            let nz = (1.0 - (nx * nx + ny * ny).min(1.0)).sqrt();

            // Studio key light (top-left) + warm amber bounce light (bottom-left/trail) + cool rim
            let key = (nx * -0.48 + ny * -0.58 + nz * 0.66).clamp(0.0, 1.0);
            let spec = key.powf(14.0) * 0.92;
            let soft_spec = key.powf(3.5) * 0.26;
            let warm_bounce = (nx * -0.25 + ny * 0.78 + nz * 0.30).clamp(0.0, 1.0) * 0.24;
            let fresnel = (1.0 - nz).powf(2.6) * 0.30;

            let mut base = 0.24 + key * 0.58 + soft_spec + fresnel * 0.55;

            // Subtle curved industrial panel seam lines matching the steel sphere in Screenshot.jpeg
            let seam_a = ((nx + ny * 0.35 - 0.12).abs() - 0.018).abs();
            let seam_b = ((ny - nx * 0.45 + 0.24).abs() - 0.018).abs();
            if seam_a < 0.028 || seam_b < 0.028 {
                let s_t = 1.0 - (seam_a.min(seam_b) / 0.028);
                base *= 1.0 - s_t * 0.36;
            }

            let mut r = base * 0.95 + spec + warm_bounce * 0.95;
            let mut g = base * 0.99 + spec + warm_bounce * 0.58;
            let mut b = base * 1.06 + spec + warm_bounce * 0.22;

            // Dark crisp outer rim outline
            let rim = smoothstep((dist - (radius - 2.4)) / 2.2);
            r = r * (1.0 - rim * 0.78) + 0.08 * rim;
            g = g * (1.0 - rim * 0.78) + 0.09 * rim;
            b = b * (1.0 - rim * 0.78) + 0.11 * rim;

            s.set_pixel(x, y, r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0), cov);
        }
    }

    // Subtle micro-rivets on the metallic sphere shell
    s.draw_rivet(cx - radius * 0.26, cy - radius * 0.18, 1.9, [0.70, 0.74, 0.80]);
    s.draw_rivet(cx + radius * 0.32, cy + radius * 0.20, 1.9, [0.52, 0.56, 0.62]);
    s
}

// ---------------------------------------------------------------------------
// 5. Industrial Power-Up Pickup Sprites (All 5 Standard Arcade Power-Ups)
// ---------------------------------------------------------------------------

fn draw_metallic_medallion_base(
    s: &mut RgbaSurface,
    rim_rgb: [f32; 3],
    well_rgb: [f32; 3],
) {
    let sf = s.width as f32;
    let cx = sf * 0.5;
    let cy = sf * 0.5;
    let outer_r = sf * 0.44;
    let inner_r = sf * 0.34;

    for y in 0..s.height as i32 {
        for x in 0..s.width as i32 {
            let dx = (x as f32 + 0.5) - cx;
            let dy = (y as f32 + 0.5) - cy;
            let dist = dx.hypot(dy);
            let cov = (outer_r - dist + 0.6).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let nx = dx / outer_r;
            let ny = dy / outer_r;
            let light = (-nx * 0.5 - ny * 0.6 + 0.7).clamp(0.15, 1.3);

            let (r, g, b) = if dist > inner_r {
                let bevel = 0.55 + light * 0.55;
                (
                    (rim_rgb[0] * bevel).clamp(0.0, 1.0),
                    (rim_rgb[1] * bevel).clamp(0.0, 1.0),
                    (rim_rgb[2] * bevel).clamp(0.0, 1.0),
                )
            } else {
                let dish = 0.78 + (nx * 0.25 + ny * 0.30) * 0.35;
                (
                    (well_rgb[0] * dish).clamp(0.0, 1.0),
                    (well_rgb[1] * dish).clamp(0.0, 1.0),
                    (well_rgb[2] * dish).clamp(0.0, 1.0),
                )
            };

            let outline = smoothstep((dist - (outer_r - 2.4)) / 2.2);
            s.set_pixel(
                x,
                y,
                r * (1.0 - outline * 0.80),
                g * (1.0 - outline * 0.80),
                b * (1.0 - outline * 0.80),
                cov,
            );
        }
    }
    s.stroke_circle_aa(cx, cy, inner_r, 1.8, [0.06, 0.07, 0.09, 0.85]);
}

fn generate_pickup_token(size: u16, kind: PowerUpKind) -> RgbaSurface {
    let mut s = RgbaSurface::new(size, size);
    let sf = size as f32;
    let cx = sf * 0.5;
    let cy = sf * 0.5;

    match kind {
        PowerUpKind::OversizedBeam => {
            // Cyan-trimmed industrial expansion module medallion
            draw_metallic_medallion_base(&mut s, [0.24, 0.74, 0.92], [0.09, 0.16, 0.22]);
            // Central steel paddle bar
            s.fill_rect(
                (cx - 10.0) as i32,
                (cy - 4.0) as i32,
                20,
                8,
                [0.82, 0.95, 1.0, 1.0],
            );
            s.stroke_rect(
                (cx - 10.0) as i32,
                (cy - 4.0) as i32,
                20,
                8,
                1,
                [0.10, 0.22, 0.30, 1.0],
            );
            // Left and right outward chevron arrows
            s.draw_polyline_aa(
                &[(cx - 12.0, cy - 8.0), (cx - 19.0, cy), (cx - 12.0, cy + 8.0)],
                3.2,
                [0.52, 0.92, 1.0, 1.0],
                false,
            );
            s.draw_polyline_aa(
                &[(cx + 12.0, cy - 8.0), (cx + 19.0, cy), (cx + 12.0, cy + 8.0)],
                3.2,
                [0.52, 0.92, 1.0, 1.0],
                false,
            );
        }
        PowerUpKind::LaserExt => {
            // Industrial crimson-copper battery/blaster core capsule (echoing the battery cell aesthetic)
            draw_metallic_medallion_base(&mut s, [0.88, 0.34, 0.20], [0.16, 0.08, 0.08]);
            // Compact turret base
            s.fill_rect(
                (cx - 14.0) as i32,
                (cy + 8.0) as i32,
                28,
                6,
                [0.72, 0.76, 0.82, 1.0],
            );
            // Twin luminous upward blaster beams
            for bx in [cx - 7.5, cx + 7.5] {
                s.draw_line_aa(bx, cy + 8.0, bx, cy - 13.0, 5.2, [1.0, 0.44, 0.16, 0.85]);
                s.draw_line_aa(bx, cy + 6.0, bx, cy - 14.5, 2.4, [1.0, 0.95, 0.78, 1.0]);
            }
        }
        PowerUpKind::MultiBall => {
            // Toothed industrial steel gear rim (echoing Screenshot.jpeg) enclosing a triad of chrome balls
            let teeth = 8;
            for i in 0..teeth {
                let a = i as f32 * std::f32::consts::TAU / teeth as f32;
                let tx = cx + a.cos() * (sf * 0.42);
                let ty = cy + a.sin() * (sf * 0.42);
                s.fill_circle_aa(tx, ty, 5.4, [0.10, 0.12, 0.14, 1.0]);
                s.fill_circle_aa(tx, ty, 4.1, [0.64, 0.70, 0.78, 1.0]);
            }
            draw_metallic_medallion_base(&mut s, [0.72, 0.77, 0.84], [0.12, 0.15, 0.19]);
            // Triad of glossy metallic spheres
            for (bx, by) in [(cx, cy - 8.5), (cx - 8.5, cy + 6.5), (cx + 8.5, cy + 6.5)] {
                s.fill_circle_aa(bx, by, 5.8, [0.06, 0.08, 0.10, 0.95]);
                s.fill_circle_aa(bx, by, 4.9, [0.80, 0.86, 0.94, 1.0]);
                s.fill_circle_aa(bx - 1.5, by - 1.5, 1.9, [1.0, 1.0, 1.0, 0.95]);
            }
        }
        PowerUpKind::BonusScore => {
            // Embossed metallic Star Coin medallion matching Screenshot.jpeg
            draw_metallic_medallion_base(&mut s, [0.88, 0.74, 0.36], [0.42, 0.36, 0.24]);
            s.stroke_circle_aa(cx, cy, sf * 0.29, 2.0, [0.98, 0.88, 0.56, 0.85]);

            // Crisp 5-point embossed star
            let mut star = Vec::with_capacity(10);
            for i in 0..10 {
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / 10.0;
                let r = if i % 2 == 0 { sf * 0.23 } else { sf * 0.10 };
                star.push((cx + a.cos() * r, cy + a.sin() * r));
            }
            // Fill star via scanline point-in-polygon
            for y in 8..(size as i32 - 8) {
                for x in 8..(size as i32 - 8) {
                    let px = x as f32 + 0.5;
                    let py = y as f32 + 0.5;
                    if point_in_polygon(px, py, &star) {
                        let shine = (0.78 - (py - cy) / (sf * 0.4)).clamp(0.55, 1.0);
                        s.blend_pixel(x, y, 1.0 * shine, 0.90 * shine, 0.52 * shine, 1.0);
                    }
                }
            }
            s.draw_polyline_aa(&star, 1.8, [0.18, 0.14, 0.08, 0.90], true);
        }
        PowerUpKind::IntegrityRepair => {
            // Emerald-amber armored triangular integrity shield + crisp repair cross
            draw_metallic_medallion_base(&mut s, [0.28, 0.82, 0.48], [0.09, 0.18, 0.14]);
            let tri = [
                (cx, cy - 15.5),
                (cx - 15.5, cy + 12.5),
                (cx + 15.5, cy + 12.5),
            ];
            s.draw_polyline_aa(&tri, 2.4, [0.58, 0.98, 0.72, 0.95], true);
            // Centered glowing repair cross
            let cross_y = cy + 3.0;
            s.fill_rect(
                (cx - 8.0) as i32,
                (cross_y - 2.5) as i32,
                16,
                5,
                [0.92, 1.0, 0.95, 1.0],
            );
            s.fill_rect(
                (cx - 2.5) as i32,
                (cross_y - 8.0) as i32,
                5,
                16,
                [0.92, 1.0, 0.95, 1.0],
            );
        }
    }

    s
}

fn point_in_polygon(px: f32, py: f32, poly: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        let intersects = ((yi > py) != (yj > py))
            && (px < (xj - xi) * (py - yi) / ((yj - yi) + 1e-6) + xi);
        if intersects {
            inside = !inside;
        }
        j = i;
    }
    inside
}

// ---------------------------------------------------------------------------
// 6. Pilot `SYS // ACTIVE` Technical Line-Art Portrait (`Screenshot.jpeg`)
// ---------------------------------------------------------------------------

fn generate_pilot_helmet_portrait(size: u16) -> RgbaSurface {
    let mut s = RgbaSurface::new(size, size);
    let sf = size as f32;
    let cx = sf * 0.5;
    let cy = sf * 0.52;

    // Fine tactical blueprint grid lines inside portrait viewport
    let grid_step = (size as i32 / 8).max(8);
    let grid_col = [0.46, 0.52, 0.60, 0.14];
    for i in 1..8 {
        let p = i * grid_step;
        s.fill_rect(p, 0, 1, size as i32, grid_col);
        s.fill_rect(0, p, size as i32, 1, grid_col);
    }

    let line = [0.92, 0.95, 0.98, 0.96];
    let dim_line = [0.72, 0.78, 0.85, 0.78];
    let fill_dark = [0.10, 0.12, 0.15, 0.85];
    let fill_visor = [0.16, 0.20, 0.25, 0.88];

    // Subtle dark helmet silhouette fill so line art stays crisp against any background
    s.fill_circle_aa(cx, cy - sf * 0.04, sf * 0.30, fill_dark);
    // Ear cup base fills
    s.fill_circle_aa(cx - sf * 0.29, cy + sf * 0.04, sf * 0.09, fill_dark);
    s.fill_circle_aa(cx + sf * 0.29, cy + sf * 0.04, sf * 0.09, fill_dark);

    // Outer aviator helmet crown & sides
    s.draw_ellipse_arc_aa(
        cx,
        cy - sf * 0.04,
        sf * 0.30,
        sf * 0.32,
        std::f32::consts::PI * 0.92,
        std::f32::consts::PI * 2.08,
        36,
        2.5,
        line,
    );

    // Raised helmet center crest ridge
    s.draw_ellipse_arc_aa(
        cx,
        cy - sf * 0.05,
        sf * 0.11,
        sf * 0.31,
        std::f32::consts::PI * 1.24,
        std::f32::consts::PI * 1.76,
        18,
        1.8,
        dim_line,
    );

    // Ear cups / comms housings on left & right
    s.draw_ellipse_arc_aa(
        cx - sf * 0.28,
        cy + sf * 0.05,
        sf * 0.085,
        sf * 0.13,
        std::f32::consts::PI * 0.45,
        std::f32::consts::PI * 1.55,
        20,
        2.2,
        line,
    );
    s.draw_ellipse_arc_aa(
        cx + sf * 0.28,
        cy + sf * 0.05,
        sf * 0.085,
        sf * 0.13,
        -std::f32::consts::PI * 0.55,
        std::f32::consts::PI * 0.55,
        20,
        2.2,
        line,
    );
    // Inner ear cup mechanical ring
    s.stroke_circle_aa(cx - sf * 0.30, cy + sf * 0.05, sf * 0.036, 1.5, dim_line);
    s.stroke_circle_aa(cx + sf * 0.30, cy + sf * 0.05, sf * 0.036, 1.5, dim_line);

    // Raised twin aviator goggles resting on forehead (signature detail in Screenshot.jpeg)
    let goggle_y = cy - sf * 0.15;
    let goggle_off_x = sf * 0.135;
    let goggle_rx = sf * 0.11;
    let goggle_ry = sf * 0.078;

    // Goggle strap segments
    s.draw_line_aa(
        cx - sf * 0.29,
        goggle_y + sf * 0.01,
        cx - goggle_off_x - goggle_rx,
        goggle_y + sf * 0.01,
        2.0,
        dim_line,
    );
    s.draw_line_aa(
        cx + sf * 0.29,
        goggle_y + sf * 0.01,
        cx + goggle_off_x + goggle_rx,
        goggle_y + sf * 0.01,
        2.0,
        dim_line,
    );
    // Center nose bridge connecting left and right goggle lenses
    s.draw_line_aa(
        cx - sf * 0.03,
        goggle_y - sf * 0.01,
        cx + sf * 0.03,
        goggle_y - sf * 0.01,
        2.4,
        line,
    );
    s.draw_line_aa(
        cx - sf * 0.025,
        goggle_y + sf * 0.02,
        cx + sf * 0.025,
        goggle_y + sf * 0.02,
        1.6,
        dim_line,
    );

    for side in [-1.0_f32, 1.0_f32] {
        let gx = cx + side * goggle_off_x;
        // Dark lens well
        s.fill_circle_aa(gx, goggle_y, goggle_ry * 0.95, fill_visor);
        // Outer goggle bezel
        s.draw_ellipse_arc_aa(
            gx,
            goggle_y,
            goggle_rx,
            goggle_ry,
            0.0,
            std::f32::consts::TAU,
            28,
            2.4,
            line,
        );
        // Inner lens rim
        s.draw_ellipse_arc_aa(
            gx,
            goggle_y,
            goggle_rx * 0.72,
            goggle_ry * 0.68,
            0.0,
            std::f32::consts::TAU,
            24,
            1.4,
            dim_line,
        );
        // Diagonal lens reflection glint
        s.draw_line_aa(
            gx - goggle_rx * 0.42,
            goggle_y - goggle_ry * 0.22,
            gx - goggle_rx * 0.10,
            goggle_y - goggle_ry * 0.44,
            1.5,
            line,
        );
    }

    // Wrap-around industrial flight visor / eye-shield contour below goggles
    let visor_top: &[(f32, f32)] = &[
        (cx - sf * 0.23, cy - sf * 0.01),
        (cx - sf * 0.12, cy - sf * 0.04),
        (cx, cy - sf * 0.03),
        (cx + sf * 0.12, cy - sf * 0.04),
        (cx + sf * 0.23, cy - sf * 0.01),
    ];
    let visor_bot: &[(f32, f32)] = &[
        (cx - sf * 0.23, cy - sf * 0.01),
        (cx - sf * 0.20, cy + sf * 0.12),
        (cx - sf * 0.09, cy + sf * 0.15),
        (cx, cy + sf * 0.10),
        (cx + sf * 0.09, cy + sf * 0.15),
        (cx + sf * 0.20, cy + sf * 0.12),
        (cx + sf * 0.23, cy - sf * 0.01),
    ];
    s.draw_polyline_aa(visor_top, 2.2, line, false);
    s.draw_polyline_aa(visor_bot, 2.2, line, false);

    // Respirator / chin-guard mask & jawline contour
    let jaw: &[(f32, f32)] = &[
        (cx - sf * 0.24, cy + sf * 0.14),
        (cx - sf * 0.17, cy + sf * 0.28),
        (cx - sf * 0.07, cy + sf * 0.34),
        (cx + sf * 0.07, cy + sf * 0.34),
        (cx + sf * 0.17, cy + sf * 0.28),
        (cx + sf * 0.24, cy + sf * 0.14),
    ];
    s.draw_polyline_aa(jaw, 2.3, line, false);

    // Respirator vent grille lines on chin guard
    for row in 0..3 {
        let vy = cy + sf * (0.21 + row as f32 * 0.038);
        let half_w = sf * (0.09 - row as f32 * 0.015);
        s.draw_line_aa(cx - half_w, vy, cx + half_w, vy, 1.5, dim_line);
    }

    // Cheek strap buckles connecting ear cups to respirator
    s.draw_line_aa(
        cx - sf * 0.25,
        cy + sf * 0.14,
        cx - sf * 0.12,
        cy + sf * 0.20,
        1.7,
        dim_line,
    );
    s.draw_line_aa(
        cx + sf * 0.25,
        cy + sf * 0.14,
        cx + sf * 0.12,
        cy + sf * 0.20,
        1.7,
        dim_line,
    );

    s
}
