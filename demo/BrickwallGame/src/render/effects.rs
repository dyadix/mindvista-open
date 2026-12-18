//! Macroquad 2D primitive rendering for particle effects and impact feedback:
//! - Jagged tumbling brick debris polygons matched to each brick archetype's palette
//! - Glowing radial spark streaks, 4-point star sparkles, and trailing ember motes
//! - Short-lived radial impact flares and shockwave rings
//! - Multi-layered fiery ball glow trails and luminous falling pickup wakes
//! - Floating `+200` / `+500` score popups, stylized `IMPACT // CRUSH` callouts, and module tags
//!
//! Pure geometry helpers are separated from Macroquad draw calls so debris polygons, spark
//! streaks, star vertices, and tapered ball trail segments can be unit-tested headlessly.

use macroquad::prelude::*;

use crate::game::{
    BallTrail, DebrisParticle, FloatingPopup, ImpactEffects, ImpactFlash, PopupKind, SparkKind,
    SparkParticle,
};
use crate::levels::Rgba;
use crate::physics::{Rect, Vec2 as SimVec2};
use crate::powerups::FallingPowerUp;
use crate::render::shaders::GlowShaderSet;

/// Normalized 5-vertex irregular masonry shard silhouettes (clockwise around origin).
const DEBRIS_PROFILES: [[(f32, f32); 5]; 4] = [
    [
        (-0.95, -0.45),
        (0.25, -1.00),
        (1.00, -0.15),
        (0.55, 0.92),
        (-0.78, 0.72),
    ],
    [
        (-1.00, -0.20),
        (-0.15, -0.95),
        (0.92, -0.58),
        (0.75, 0.85),
        (-0.52, 0.95),
    ],
    [
        (-0.82, -0.80),
        (0.45, -0.90),
        (1.00, 0.18),
        (0.15, 0.98),
        (-0.92, 0.42),
    ],
    [
        (-0.90, -0.60),
        (0.10, -0.95),
        (0.95, -0.28),
        (0.68, 0.88),
        (-0.62, 0.82),
    ],
];

const TRAIL_OUTER_COLOR: Color = Color::new(0.98, 0.42, 0.10, 1.0);
const TRAIL_MID_COLOR: Color = Color::new(1.0, 0.72, 0.22, 1.0);
const TRAIL_CORE_COLOR: Color = Color::new(1.0, 0.96, 0.82, 1.0);
const POPUP_OUTLINE_COLOR: Color = Color::new(0.05, 0.06, 0.08, 1.0);

/// Pure tapered segment descriptor for rendering a ball's glowing comet trail.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrailSegmentVisual {
    pub start: SimVec2,
    pub end: SimVec2,
    pub outer_width: f32,
    pub mid_width: f32,
    pub core_width: f32,
    pub alpha: f32,
    pub heat: f32,
}

/// Computes the 5 world-space vertices of a tumbling angular brick debris chunk.
pub fn debris_chunk_polygon(chunk: &DebrisParticle) -> [SimVec2; 5] {
    let profile = DEBRIS_PROFILES[(chunk.shape_variant as usize) % DEBRIS_PROFILES.len()];
    let (sin_r, cos_r) = chunk.rotation.sin_cos();
    let shrink = (1.0 - chunk.progress() * 0.22).clamp(0.5, 1.0);
    let sx = chunk.size.x.max(1.0) * shrink;
    let sy = chunk.size.y.max(1.0) * shrink;

    let mut out = [SimVec2::ZERO; 5];
    for (idx, &(px, py)) in profile.iter().enumerate() {
        let lx = px * sx;
        let ly = py * sy;
        out[idx] = SimVec2::new(
            chunk.position.x + lx * cos_r - ly * sin_r,
            chunk.position.y + lx * sin_r + ly * cos_r,
        );
    }
    out
}

/// Computes `(tail, head)` endpoints for a glowing streak spark aligned along its motion vector.
pub fn spark_streak_segment(spark: &SparkParticle) -> (SimVec2, SimVec2) {
    let head = spark.position;
    let speed = spark.velocity.length();
    let streak_len = (speed * 0.052 + spark.size * 2.2)
        .clamp(4.0, 26.0)
        * (0.45 + 0.55 * (1.0 - spark.progress()));
    let dir = if speed > 1.0 {
        spark.velocity * (1.0 / speed)
    } else {
        let delta = head - spark.prev_position;
        if delta.length_squared() > f32::EPSILON {
            delta.normalized()
        } else {
            SimVec2::new(0.0, -1.0)
        }
    };
    let tail = head - dir * streak_len;
    (tail, head)
}

/// Computes the 8 alternating outer-tip and inner-valley vertices of a crisp 4-point star sparkle.
pub fn star_sparkle_vertices(center: SimVec2, radius: f32, rotation: f32) -> [SimVec2; 8] {
    let outer = radius.max(0.5);
    let inner = outer * 0.30;
    let mut verts = [SimVec2::ZERO; 8];
    for (idx, vert) in verts.iter_mut().enumerate() {
        let angle = rotation + idx as f32 * std::f32::consts::FRAC_PI_4;
        let r = if idx % 2 == 0 { outer } else { inner };
        *vert = SimVec2::new(center.x + angle.cos() * r, center.y + angle.sin() * r);
    }
    verts
}

/// Converts a [`BallTrail`] into tapered glow segments ordered oldest -> newest.
pub fn ball_trail_ribbon_segments(trail: &BallTrail) -> Vec<TrailSegmentVisual> {
    if trail.samples.len() < 2 {
        return Vec::new();
    }
    let count = trail.samples.len();
    let mut segments = Vec::with_capacity(count - 1);
    for idx in 0..(count - 1) {
        let a = trail.samples[idx];
        let b = trail.samples[idx + 1];
        if (b.position - a.position).length_squared() <= 0.25 {
            continue;
        }
        let order_t = (idx + 1) as f32 / (count - 1) as f32;
        let life = (a.life_ratio() * 0.45 + b.life_ratio() * 0.55).clamp(0.0, 1.0);
        let taper = (order_t * life).clamp(0.0, 1.0);
        if taper <= 0.01 {
            continue;
        }
        let heat = b.heat.clamp(1.0, 1.85);
        let base_r = b.radius.max(3.0);
        let heat_scale = 0.85 + (heat - 1.0) * 0.35;
        segments.push(TrailSegmentVisual {
            start: a.position,
            end: b.position,
            outer_width: (base_r * 1.95 * taper * heat_scale).max(1.5),
            mid_width: (base_r * 1.15 * taper * heat_scale).max(1.0),
            core_width: (base_r * 0.50 * taper * heat_scale).max(0.6),
            alpha: (taper * (0.72 + (heat - 1.0) * 0.28)).clamp(0.0, 1.0),
            heat,
        });
    }
    segments
}

/// Computes the vertical luminous wake rectangle trailing above a falling power-up pickup.
pub fn pickup_trail_rect(pickup: &FallingPowerUp) -> Option<Rect> {
    let b = pickup.bounds();
    if b.width <= 0.0
        || b.height <= 0.0
        || !pickup.velocity.y.is_finite()
        || pickup.velocity.y <= 5.0
    {
        return None;
    }
    let trail_h = (pickup.velocity.y * 0.22).clamp(18.0, 44.0);
    let trail_w = (b.width * 0.52).clamp(8.0, b.width);
    Some(Rect::new(
        b.center().x - trail_w * 0.5,
        b.top() - trail_h,
        trail_w,
        trail_h + 4.0,
    ))
}

/// Renders luminous downward-motion wakes behind falling power-up pickups.
pub fn render_pickup_trails(pickups: &[FallingPowerUp]) {
    render_pickup_trails_with_shaders(pickups, None);
}

/// Renders luminous downward-motion wakes behind falling power-up pickups, enhanced with
/// additive strip-glow shader bloom when `shaders` is provided.
pub fn render_pickup_trails_with_shaders(
    pickups: &[FallingPowerUp],
    shaders: Option<&GlowShaderSet>,
) {
    for pickup in pickups {
        let Some(trail) = pickup_trail_rect(pickup) else {
            continue;
        };
        let accent = to_mq_color(pickup.kind.visual().highlight);
        if let Some(sh) = shaders {
            sh.draw_strip_glow(
                trail.x - 4.0,
                trail.y - 4.0,
                trail.width + 8.0,
                trail.height + 6.0,
                Color::new(0.99, 0.66, 0.22, 0.50),
                true,
                3.6,
                4.5,
                0.10,
            );
            sh.draw_strip_glow(
                trail.x + trail.width * 0.18,
                trail.y,
                trail.width * 0.64,
                trail.height + 2.0,
                Color::new(accent.r, accent.g, accent.b, 0.58),
                true,
                5.4,
                5.0,
                0.08,
            );
            continue;
        }
        let cx = trail.center().x;
        let slices = 4;
        let slice_h = trail.height / slices as f32;
        for i in 0..slices {
            let t = (i + 1) as f32 / slices as f32;
            let w = trail.width * (0.35 + 0.65 * t);
            let y = trail.top() + i as f32 * slice_h;
            let outer_a = 0.07 * t * t;
            let core_a = 0.22 * t * t;
            draw_rectangle(
                cx - w * 0.5,
                y,
                w,
                slice_h + 0.5,
                Color::new(0.99, 0.66, 0.20, outer_a),
            );
            draw_rectangle(
                cx - w * 0.18,
                y,
                w * 0.36,
                slice_h + 0.5,
                Color::new(accent.r, accent.g, accent.b, core_a),
            );
        }
    }
}

/// Renders fiery multi-layered glow comet trails behind all free balls.
pub fn render_ball_trails(effects: &ImpactEffects) {
    render_ball_trails_with_shaders(effects, None);
}

/// Renders fiery multi-layered glow comet trails behind all free balls, with additive GPU
/// radial glow blooms along the active comet head when `shaders` is provided.
pub fn render_ball_trails_with_shaders(effects: &ImpactEffects, shaders: Option<&GlowShaderSet>) {
    for trail in &effects.ball_trails {
        let segments = ball_trail_ribbon_segments(trail);
        if segments.is_empty() {
            continue;
        }

        // Pass 1: Soft outer amber-orange flame envelope.
        for seg in &segments {
            let color = Color::new(
                TRAIL_OUTER_COLOR.r,
                TRAIL_OUTER_COLOR.g,
                TRAIL_OUTER_COLOR.b,
                0.24 * seg.alpha,
            );
            draw_line(
                seg.start.x,
                seg.start.y,
                seg.end.x,
                seg.end.y,
                seg.outer_width,
                color,
            );
            draw_circle(seg.end.x, seg.end.y, seg.outer_width * 0.5, color);
        }

        // Pass 2: Bright golden-amber mid flame ribbon.
        for seg in &segments {
            let color = Color::new(
                TRAIL_MID_COLOR.r,
                TRAIL_MID_COLOR.g,
                TRAIL_MID_COLOR.b,
                0.48 * seg.alpha,
            );
            draw_line(
                seg.start.x,
                seg.start.y,
                seg.end.x,
                seg.end.y,
                seg.mid_width,
                color,
            );
            draw_circle(seg.end.x, seg.end.y, seg.mid_width * 0.48, color);
        }

        // Pass 3: White-hot inner core filament near the ball.
        for seg in &segments {
            let color = Color::new(
                TRAIL_CORE_COLOR.r,
                TRAIL_CORE_COLOR.g,
                TRAIL_CORE_COLOR.b,
                0.68 * seg.alpha * seg.alpha,
            );
            draw_line(
                seg.start.x,
                seg.start.y,
                seg.end.x,
                seg.end.y,
                seg.core_width,
                color,
            );
        }

        // Warm incandescent glow halo right around the active ball head & tail nodes.
        if let Some(sh) = shaders {
            // Subtle additive flame bloom puffs along the newest half of the comet tail
            let start_idx = segments.len().saturating_sub(6);
            for seg in &segments[start_idx..] {
                sh.draw_radial_glow(
                    seg.end.x,
                    seg.end.y,
                    seg.outer_width * 1.15,
                    Color::new(1.0, 0.54, 0.14, 0.36 * seg.alpha),
                    2.8,
                    0.45,
                    6.0,
                    0.06,
                );
            }
            if let Some(head) = trail.samples.last() {
                let life = head.life_ratio();
                if life > 0.20 {
                    let halo_r = head.radius * (2.5 + (head.heat - 1.0) * 0.6);
                    sh.draw_radial_glow(
                        head.position.x,
                        head.position.y,
                        halo_r,
                        Color::new(1.0, 0.62, 0.16, 0.55 * life),
                        2.5,
                        0.60,
                        5.5,
                        0.08,
                    );
                }
            }
        } else if let Some(head) = trail.samples.last() {
            let life = head.life_ratio();
            if life > 0.25 {
                let halo_r = head.radius * (1.45 + (head.heat - 1.0) * 0.35);
                draw_circle(
                    head.position.x,
                    head.position.y,
                    halo_r,
                    Color::new(1.0, 0.62, 0.16, 0.18 * life),
                );
            }
        }
    }
}

/// Renders short-lived radial impact flares and shockwave rings.
pub fn render_impact_flashes(effects: &ImpactEffects) {
    render_impact_flashes_with_shaders(effects, None);
}

/// Renders short-lived radial impact flares and shockwave rings using additive glow shaders
/// when available.
pub fn render_impact_flashes_with_shaders(
    effects: &ImpactEffects,
    shaders: Option<&GlowShaderSet>,
) {
    for flash in &effects.flashes {
        draw_impact_flash(flash, shaders);
    }
}

fn draw_impact_flash(flash: &ImpactFlash, shaders: Option<&GlowShaderSet>) {
    let alpha = flash.alpha();
    if alpha <= 0.01 {
        return;
    }
    let radius = flash.current_radius();
    let base = to_mq_color(flash.color);
    let cx = flash.position.x;
    let cy = flash.position.y;

    if !flash.ring_only {
        if let Some(sh) = shaders {
            sh.draw_radial_glow(
                cx,
                cy,
                radius * 1.45,
                Color::new(base.r, base.g, base.b, 0.85 * alpha),
                2.6,
                0.95,
                0.0,
                0.0,
            );
        } else {
            draw_circle(cx, cy, radius, Color::new(base.r, base.g, base.b, 0.24 * alpha));
            draw_circle(
                cx,
                cy,
                radius * 0.48,
                Color::new(1.0, 0.96, 0.82, 0.55 * alpha),
            );
        }
    }
    draw_circle_lines(
        cx,
        cy,
        radius,
        (2.4 * alpha).max(1.0),
        Color::new(base.r, base.g, base.b, 0.68 * alpha),
    );
}

/// Renders tumbling angular masonry/metal brick debris chunks with dark border and top bevel highlight.
pub fn render_debris(effects: &ImpactEffects) {
    for chunk in &effects.debris {
        let alpha = chunk.alpha();
        if alpha <= 0.01 {
            continue;
        }
        let verts = debris_chunk_polygon(chunk);
        let fill = with_alpha(chunk.fill, alpha);
        let highlight = with_alpha(chunk.highlight, 0.85 * alpha);
        let border = with_alpha(chunk.border, 0.92 * alpha);

        // Fan-triangulate the convex 5-gon around vertex 0.
        let v0 = vec2(verts[0].x, verts[0].y);
        for i in 1..4 {
            let va = vec2(verts[i].x, verts[i].y);
            let vb = vec2(verts[i + 1].x, verts[i + 1].y);
            draw_triangle(v0, va, vb, fill);
        }

        // Bright upper-facet highlight edge for crisp 3D rock/brick readability.
        draw_line(verts[0].x, verts[0].y, verts[1].x, verts[1].y, 1.4, highlight);
        draw_line(verts[1].x, verts[1].y, verts[2].x, verts[2].y, 1.2, highlight);

        // Dark outer outline so chunks pop cleanly against the playfield grid and bright sparks.
        for i in 0..5 {
            let a = verts[i];
            let b = verts[(i + 1) % 5];
            draw_line(a.x, a.y, b.x, b.y, 1.2, border);
        }
    }
}

/// Renders radial streak sparks, crisp 4-point star sparkles, and floating glowing embers.
pub fn render_sparks(effects: &ImpactEffects) {
    render_sparks_with_shaders(effects, None);
}

/// Renders radial streak sparks, crisp 4-point star sparkles, and floating glowing embers,
/// enhanced with additive GPU radial bloom halos when `shaders` is provided.
pub fn render_sparks_with_shaders(effects: &ImpactEffects, shaders: Option<&GlowShaderSet>) {
    for spark in &effects.sparks {
        let alpha = spark.alpha();
        if alpha <= 0.01 {
            continue;
        }
        let core = with_alpha(spark.core_color, alpha);
        let glow = with_alpha(spark.glow_color, 0.52 * alpha);

        match spark.kind {
            SparkKind::Streak => {
                let (tail, head) = spark_streak_segment(spark);
                let outer_w = (spark.size * 2.1 * (0.4 + 0.6 * alpha)).max(1.2);
                let inner_w = (spark.size * 0.95 * (0.4 + 0.6 * alpha)).max(0.8);
                if let Some(sh) = shaders {
                    sh.draw_radial_glow(
                        head.x,
                        head.y,
                        (spark.size * 4.5).clamp(5.0, 14.0),
                        with_alpha(spark.glow_color, 0.55 * alpha),
                        3.2,
                        0.6,
                        0.0,
                        0.0,
                    );
                }
                draw_line(tail.x, tail.y, head.x, head.y, outer_w, glow);
                draw_line(tail.x, tail.y, head.x, head.y, inner_w, core);
                draw_circle(head.x, head.y, inner_w * 0.65, core);
            }
            SparkKind::Star => {
                let radius = spark.size * (0.65 + 0.45 * (1.0 - spark.progress()));
                let verts = star_sparkle_vertices(spark.position, radius, spark.rotation);
                let center = vec2(spark.position.x, spark.position.y);
                if let Some(sh) = shaders {
                    sh.draw_radial_glow(
                        center.x,
                        center.y,
                        radius * 1.9,
                        with_alpha(spark.glow_color, 0.62 * alpha),
                        2.8,
                        0.75,
                        0.0,
                        0.0,
                    );
                } else {
                    draw_circle(
                        center.x,
                        center.y,
                        radius * 0.72,
                        with_alpha(spark.glow_color, 0.25 * alpha),
                    );
                }
                for i in 0..8 {
                    let a = vec2(verts[i].x, verts[i].y);
                    let b = vec2(verts[(i + 1) % 8].x, verts[(i + 1) % 8].y);
                    draw_triangle(center, a, b, core);
                }
            }
            SparkKind::Ember => {
                let r = spark.size * (0.55 + 0.45 * (1.0 - spark.progress()));
                if let Some(sh) = shaders {
                    sh.draw_radial_glow(
                        spark.position.x,
                        spark.position.y,
                        r * 3.4,
                        with_alpha(spark.glow_color, 0.58 * alpha),
                        2.8,
                        0.55,
                        0.0,
                        0.0,
                    );
                } else {
                    draw_circle(
                        spark.position.x,
                        spark.position.y,
                        r * 2.0,
                        with_alpha(spark.glow_color, 0.30 * alpha),
                    );
                }
                draw_circle(spark.position.x, spark.position.y, r, core);
            }
        }
    }
}

/// Renders floating `+200` / `+500` score rewards, `IMPACT // CRUSH` banners, and module tags.
pub fn render_floating_popups(effects: &ImpactEffects) {
    for popup in &effects.popups {
        draw_floating_popup(popup);
    }
}

fn draw_floating_popup(popup: &FloatingPopup) {
    let alpha = popup.alpha();
    if alpha <= 0.01 {
        return;
    }

    let font_size = (popup.base_font_size * popup.scale()).clamp(12.0, 42.0);
    let color = with_alpha(popup.color, alpha);
    let glow = with_alpha(popup.accent_color, 0.36 * alpha);
    let outline = Color::new(
        POPUP_OUTLINE_COLOR.r,
        POPUP_OUTLINE_COLOR.g,
        POPUP_OUTLINE_COLOR.b,
        0.92 * alpha,
    );

    match popup.kind {
        PopupKind::ImpactCrush => {
            // Two-line industrial stamp matching Screenshot.jpeg ("IMPACT //" over "CRUSH").
            let line1_size = font_size;
            let line2_size = (font_size * 1.12).clamp(14.0, 44.0);
            let tilt_offset_x = popup.tilt_rad.sin() * 10.0;
            draw_outlined_centered_text(
                &popup.primary_text,
                popup.position.x,
                popup.position.y - line1_size * 0.25,
                line1_size,
                color,
                glow,
                outline,
            );
            if let Some(ref second) = popup.secondary_text {
                draw_outlined_centered_text(
                    second,
                    popup.position.x + tilt_offset_x,
                    popup.position.y + line2_size * 0.72,
                    line2_size,
                    Color::new(1.0, 0.92, 0.68, alpha),
                    glow,
                    outline,
                );
            }
        }
        PopupKind::Score | PopupKind::ModuleTag => {
            draw_outlined_centered_text(
                &popup.primary_text,
                popup.position.x,
                popup.position.y,
                font_size,
                color,
                glow,
                outline,
            );
        }
    }
}

fn draw_outlined_centered_text(
    text: &str,
    center_x: f32,
    baseline_y: f32,
    font_size: f32,
    color: Color,
    glow: Color,
    outline: Color,
) {
    let dims = measure_text(text, None, font_size as u16, 1.0);
    let x = center_x - dims.width * 0.5;
    let y = baseline_y + dims.offset_y * 0.35;

    // Soft warm glow halo behind the text.
    for (ox, oy) in [(-2.0, 0.0), (2.0, 0.0), (0.0, -2.0), (0.0, 2.0)] {
        draw_text(text, x + ox, y + oy, font_size, glow);
    }
    // Crisp dark outline + drop shadow for legibility over bright explosions and masonry.
    for (ox, oy) in [
        (-1.2, -1.2),
        (1.2, -1.2),
        (-1.2, 1.2),
        (1.2, 1.2),
        (1.5, 2.0),
    ] {
        draw_text(text, x + ox, y + oy, font_size, outline);
    }
    draw_text(text, x, y, font_size, color);
}

fn to_mq_color(rgba: Rgba) -> Color {
    Color::new(rgba.r, rgba.g, rgba.b, rgba.a)
}

fn with_alpha(rgba: Rgba, alpha: f32) -> Color {
    Color::new(rgba.r, rgba.g, rgba.b, (rgba.a * alpha).clamp(0.0, 1.0))
}
