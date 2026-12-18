//! Cross-platform Macroquad glow shaders (OpenGL GLSL `#version 100` & Apple Metal MSL).
//!
//! Provides three lightweight, zero-render-target procedural shaders that work across
//! desktop Linux, Windows, and macOS (both OpenGL and Metal backends) with graceful
//! fallback if a software driver declines custom shader compilation:
//! - `radial_glow`: Additive smooth exponential radial bloom (ball halo, paddle core,
//!   pickups, impact flashes, sparks, HUD integrity glow)
//! - `strip_glow`: Additive anisotropic glowing bar/strip shader (wall amber light strips,
//!   paddle plasma core, oversized beam rails, lasers, HUD progress bar glow)
//! - `holo_badge`: Tactical scanline & phosphor-bloom shader for the bottom-left
//!   pilot `SYS // ACTIVE` badge

use macroquad::miniquad::{
    Backend, BlendFactor, BlendState, BlendValue, Equation, PipelineParams, ShaderSource,
    UniformDesc, UniformType,
};
use macroquad::prelude::*;

/// Shared `#version 100` GLSL vertex shader matching Macroquad's default 2D vertex layout.
pub const GLSL_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;

varying lowp vec2 uv;
varying lowp vec4 color;

uniform mat4 Model;
uniform mat4 Projection;

void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    color = color0 / 255.0;
    uv = texcoord;
}
"#;

/// Additive exponential radial bloom fragment shader (`u_params = (falloff, core_boost, pulse_speed, pulse_amp)`).
pub const GLSL_RADIAL_GLOW_FRAGMENT: &str = r#"#version 100
precision mediump float;

varying lowp vec4 color;
varying lowp vec2 uv;

uniform vec4 _Time;
uniform vec4 u_params;

void main() {
    vec2 p = (uv - vec2(0.5, 0.5)) * 2.0;
    float r = length(p);
    float edge = clamp(1.0 - r, 0.0, 1.0);
    float falloff = max(u_params.x, 0.5);
    float core_boost = max(u_params.y, 0.0);
    float pulse = 1.0 + sin(_Time.x * u_params.z) * u_params.w;

    float aura = exp(-r * r * falloff) * edge * edge;
    float core = exp(-r * r * falloff * 3.6) * core_boost * edge;

    vec3 hot = vec3(1.0, 0.96, 0.86);
    vec3 rgb = mix(color.rgb, hot, clamp(core * 0.72, 0.0, 0.85));
    float alpha = clamp((aura + core) * pulse * color.a, 0.0, 1.0);
    gl_FragColor = vec4(rgb, alpha);
}
"#;

/// Additive anisotropic glowing light-strip fragment shader
/// (`u_params = (vertical_flag, sharpness, pulse_speed, pulse_amp)`).
pub const GLSL_STRIP_GLOW_FRAGMENT: &str = r#"#version 100
precision mediump float;

varying lowp vec4 color;
varying lowp vec2 uv;

uniform vec4 _Time;
uniform vec4 u_params;

void main() {
    float vertical = u_params.x;
    float sharpness = max(u_params.y, 1.0);
    float d_cross = vertical > 0.5 ? abs(uv.x - 0.5) * 2.0 : abs(uv.y - 0.5) * 2.0;
    float d_along = vertical > 0.5 ? abs(uv.y - 0.5) * 2.0 : abs(uv.x - 0.5) * 2.0;
    float along_coord = vertical > 0.5 ? uv.y : uv.x;

    float cross_edge = clamp(1.0 - d_cross, 0.0, 1.0);
    float end_taper = clamp((1.0 - d_along) / 0.22, 0.0, 1.0);
    end_taper = end_taper * end_taper * (3.0 - 2.0 * end_taper);

    float shimmer = 1.0 + sin(_Time.x * u_params.z + along_coord * 9.0) * u_params.w;
    float halo = exp(-d_cross * d_cross * sharpness) * cross_edge;
    float filament = exp(-d_cross * d_cross * sharpness * 6.5) * cross_edge;

    vec3 hot = vec3(1.0, 0.96, 0.84);
    vec3 rgb = mix(color.rgb, hot, clamp(filament * 0.85, 0.0, 0.92));
    float alpha = clamp((halo * 0.85 + filament * 0.75) * end_taper * shimmer * color.a, 0.0, 1.0);
    gl_FragColor = vec4(rgb, alpha);
}
"#;

/// Tactical scanline & phosphor-glow shader for the Pilot `SYS // ACTIVE` badge
/// (`u_tint = (glow_r, glow_g, glow_b, scanline_strength)`).
pub const GLSL_HOLO_BADGE_FRAGMENT: &str = r#"#version 100
precision mediump float;

varying lowp vec4 color;
varying lowp vec2 uv;

uniform sampler2D Texture;
uniform vec4 _Time;
uniform vec4 u_tint;

void main() {
    vec4 tex = texture2D(Texture, uv);
    float scan = 0.92 + 0.08 * sin(uv.y * 150.0 - _Time.x * 2.8);
    float sweep_pos = fract(_Time.x * 0.18);
    float sweep = exp(-pow((uv.y - sweep_pos) * 14.0, 2.0)) * 0.18 * u_tint.w;

    float luma = dot(tex.rgb, vec3(0.299, 0.587, 0.114));
    vec3 phosphor = tex.rgb * color.rgb * mix(1.0, scan, u_tint.w);
    phosphor += u_tint.rgb * (luma * 0.24 + sweep);

    // Subtle dark tactical glass corner vignette
    vec2 centered = (uv - vec2(0.5, 0.5)) * 2.0;
    float vig = 1.0 - dot(centered, centered) * 0.12;

    float out_a = clamp(tex.a * color.a + sweep * 0.35, 0.0, 1.0);
    gl_FragColor = vec4(phosphor * vig, out_a);
}
"#;

/// Apple Metal MSL equivalent for `radial_glow` (for macOS Metal backend compatibility).
pub const MSL_RADIAL_GLOW: &str = r#"
#include <metal_stdlib>
using namespace metal;

struct Uniforms {
    float4x4 Projection;
    float4x4 Model;
    float4 _Time;
    float4 u_params;
};

struct Vertex {
    float3 position [[attribute(0)]];
    float2 texcoord [[attribute(1)]];
    float4 color0   [[attribute(2)]];
};

struct RasterizerData {
    float4 position [[position]];
    float4 color    [[user(locn0)]];
    float2 uv       [[user(locn1)]];
};

vertex RasterizerData vertexShader(Vertex v [[stage_in]], constant Uniforms& u [[buffer(0)]]) {
    RasterizerData out;
    out.position = u.Projection * u.Model * float4(v.position, 1.0);
    out.color = v.color0 / 255.0;
    out.uv = v.texcoord;
    return out;
}

fragment float4 fragmentShader(RasterizerData in [[stage_in]], constant Uniforms& u [[buffer(0)]]) {
    float2 p = (in.uv - float2(0.5, 0.5)) * 2.0;
    float r = length(p);
    float edge = clamp(1.0 - r, 0.0, 1.0);
    float falloff = max(u.u_params.x, 0.5);
    float core_boost = max(u.u_params.y, 0.0);
    float pulse = 1.0 + sin(u._Time.x * u.u_params.z) * u.u_params.w;

    float aura = exp(-r * r * falloff) * edge * edge;
    float core = exp(-r * r * falloff * 3.6) * core_boost * edge;

    float3 hot = float3(1.0, 0.96, 0.86);
    float3 rgb = mix(in.color.rgb, hot, clamp(core * 0.72, 0.0, 0.85));
    float alpha = clamp((aura + core) * pulse * in.color.a, 0.0, 1.0);
    return float4(rgb, alpha);
}
"#;

/// Apple Metal MSL equivalent for `strip_glow`.
pub const MSL_STRIP_GLOW: &str = r#"
#include <metal_stdlib>
using namespace metal;

struct Uniforms {
    float4x4 Projection;
    float4x4 Model;
    float4 _Time;
    float4 u_params;
};

struct Vertex {
    float3 position [[attribute(0)]];
    float2 texcoord [[attribute(1)]];
    float4 color0   [[attribute(2)]];
};

struct RasterizerData {
    float4 position [[position]];
    float4 color    [[user(locn0)]];
    float2 uv       [[user(locn1)]];
};

vertex RasterizerData vertexShader(Vertex v [[stage_in]], constant Uniforms& u [[buffer(0)]]) {
    RasterizerData out;
    out.position = u.Projection * u.Model * float4(v.position, 1.0);
    out.color = v.color0 / 255.0;
    out.uv = v.texcoord;
    return out;
}

fragment float4 fragmentShader(RasterizerData in [[stage_in]], constant Uniforms& u [[buffer(0)]]) {
    float vertical = u.u_params.x;
    float sharpness = max(u.u_params.y, 1.0);
    float d_cross = vertical > 0.5 ? fabs(in.uv.x - 0.5) * 2.0 : fabs(in.uv.y - 0.5) * 2.0;
    float d_along = vertical > 0.5 ? fabs(in.uv.y - 0.5) * 2.0 : fabs(in.uv.x - 0.5) * 2.0;
    float along_coord = vertical > 0.5 ? in.uv.y : in.uv.x;

    float cross_edge = clamp(1.0 - d_cross, 0.0, 1.0);
    float end_taper = clamp((1.0 - d_along) / 0.22, 0.0, 1.0);
    end_taper = end_taper * end_taper * (3.0 - 2.0 * end_taper);

    float shimmer = 1.0 + sin(u._Time.x * u.u_params.z + along_coord * 9.0) * u.u_params.w;
    float halo = exp(-d_cross * d_cross * sharpness) * cross_edge;
    float filament = exp(-d_cross * d_cross * sharpness * 6.5) * cross_edge;

    float3 hot = float3(1.0, 0.96, 0.84);
    float3 rgb = mix(in.color.rgb, hot, clamp(filament * 0.85, 0.0, 0.92));
    float alpha = clamp((halo * 0.85 + filament * 0.75) * end_taper * shimmer * in.color.a, 0.0, 1.0);
    return float4(rgb, alpha);
}
"#;

/// Apple Metal MSL equivalent for `holo_badge`.
pub const MSL_HOLO_BADGE: &str = r#"
#include <metal_stdlib>
using namespace metal;

struct Uniforms {
    float4x4 Projection;
    float4x4 Model;
    float4 _Time;
    float4 u_tint;
};

struct Vertex {
    float3 position [[attribute(0)]];
    float2 texcoord [[attribute(1)]];
    float4 color0   [[attribute(2)]];
};

struct RasterizerData {
    float4 position [[position]];
    float4 color    [[user(locn0)]];
    float2 uv       [[user(locn1)]];
};

vertex RasterizerData vertexShader(Vertex v [[stage_in]], constant Uniforms& u [[buffer(0)]]) {
    RasterizerData out;
    out.position = u.Projection * u.Model * float4(v.position, 1.0);
    out.color = v.color0 / 255.0;
    out.uv = v.texcoord;
    return out;
}

fragment float4 fragmentShader(
    RasterizerData in [[stage_in]],
    constant Uniforms& u [[buffer(0)]],
    texture2d<float> Texture [[texture(0)]],
    sampler TextureSmplr [[sampler(0)]]
) {
    float4 tex = Texture.sample(TextureSmplr, in.uv);
    float scan = 0.92 + 0.08 * sin(in.uv.y * 150.0 - u._Time.x * 2.8);
    float sweep_pos = fract(u._Time.x * 0.18);
    float sweep = exp(-pow((in.uv.y - sweep_pos) * 14.0, 2.0)) * 0.18 * u.u_tint.w;

    float luma = dot(tex.rgb, float3(0.299, 0.587, 0.114));
    float3 phosphor = tex.rgb * in.color.rgb * mix(1.0, scan, u.u_tint.w);
    phosphor += u.u_tint.rgb * (luma * 0.24 + sweep);

    float2 centered = (in.uv - float2(0.5, 0.5)) * 2.0;
    float vig = 1.0 - dot(centered, centered) * 0.12;

    float out_a = clamp(tex.a * in.color.a + sweep * 0.35, 0.0, 1.0);
    return float4(phosphor * vig, out_a);
}
"#;

/// Compiled GPU glow shader materials with graceful fallback if compilation is unavailable.
#[derive(Debug, Clone, Default)]
pub struct GlowShaderSet {
    pub radial_glow: Option<Material>,
    pub strip_glow: Option<Material>,
    pub holo_badge: Option<Material>,
}

impl GlowShaderSet {
    /// Compiles all industrial glow shaders for the active miniquad rendering backend
    /// (OpenGL GLSL `#version 100` or Apple Metal MSL).
    pub fn load() -> Self {
        let backend = unsafe { get_internal_gl().quad_context.info().backend };

        let additive_pipeline = PipelineParams {
            color_blend: Some(BlendState::new(
                Equation::Add,
                BlendFactor::Value(BlendValue::SourceAlpha),
                BlendFactor::One,
            )),
            ..Default::default()
        };

        let alpha_pipeline = PipelineParams {
            color_blend: Some(BlendState::new(
                Equation::Add,
                BlendFactor::Value(BlendValue::SourceAlpha),
                BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
            )),
            ..Default::default()
        };

        let radial_src = match backend {
            Backend::OpenGl => ShaderSource::Glsl {
                vertex: GLSL_VERTEX,
                fragment: GLSL_RADIAL_GLOW_FRAGMENT,
            },
            Backend::Metal => ShaderSource::Msl {
                program: MSL_RADIAL_GLOW,
            },
        };
        let radial_glow = load_material(
            radial_src,
            MaterialParams {
                pipeline_params: additive_pipeline,
                uniforms: vec![UniformDesc::new("u_params", UniformType::Float4)],
                textures: vec![],
            },
        )
        .inspect_err(|err| eprintln!("brickwall_game: radial_glow shader compile failed: {err:?}"))
        .ok();

        let strip_src = match backend {
            Backend::OpenGl => ShaderSource::Glsl {
                vertex: GLSL_VERTEX,
                fragment: GLSL_STRIP_GLOW_FRAGMENT,
            },
            Backend::Metal => ShaderSource::Msl {
                program: MSL_STRIP_GLOW,
            },
        };
        let strip_glow = load_material(
            strip_src,
            MaterialParams {
                pipeline_params: additive_pipeline,
                uniforms: vec![UniformDesc::new("u_params", UniformType::Float4)],
                textures: vec![],
            },
        )
        .inspect_err(|err| eprintln!("brickwall_game: strip_glow shader compile failed: {err:?}"))
        .ok();

        let holo_src = match backend {
            Backend::OpenGl => ShaderSource::Glsl {
                vertex: GLSL_VERTEX,
                fragment: GLSL_HOLO_BADGE_FRAGMENT,
            },
            Backend::Metal => ShaderSource::Msl {
                program: MSL_HOLO_BADGE,
            },
        };
        let holo_badge = load_material(
            holo_src,
            MaterialParams {
                pipeline_params: alpha_pipeline,
                uniforms: vec![UniformDesc::new("u_tint", UniformType::Float4)],
                textures: vec![],
            },
        )
        .inspect_err(|err| eprintln!("brickwall_game: holo_badge shader compile failed: {err:?}"))
        .ok();

        Self {
            radial_glow,
            strip_glow,
            holo_badge,
        }
    }

    /// Returns `true` when all three GPU glow shaders compiled cleanly.
    pub fn all_loaded(&self) -> bool {
        self.radial_glow.is_some() && self.strip_glow.is_some() && self.holo_badge.is_some()
    }

    /// Draws an additive radial bloom halo centered at `(cx, cy)` with radius `radius`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_radial_glow(
        &self,
        cx: f32,
        cy: f32,
        radius: f32,
        color: Color,
        falloff: f32,
        core_boost: f32,
        pulse_speed: f32,
        pulse_amp: f32,
    ) {
        if radius <= 0.5 || color.a <= 0.005 {
            return;
        }
        if let Some(ref mat) = self.radial_glow {
            mat.set_uniform("u_params", (falloff, core_boost, pulse_speed, pulse_amp));
            gl_use_material(mat);
            draw_rectangle(cx - radius, cy - radius, radius * 2.0, radius * 2.0, color);
            gl_use_default_material();
        } else {
            // Smooth layered fallback if custom shader is unavailable.
            draw_circle(cx, cy, radius, Color::new(color.r, color.g, color.b, color.a * 0.22));
            draw_circle(
                cx,
                cy,
                radius * 0.52,
                Color::new(color.r, color.g, color.b, color.a * 0.38),
            );
        }
    }

    /// Draws an additive glowing light strip over `rect` (`vertical = true` for side frame strips,
    /// `vertical = false` for horizontal paddle/progress/beam glow bars).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_strip_glow(
        &self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        color: Color,
        vertical: bool,
        sharpness: f32,
        pulse_speed: f32,
        pulse_amp: f32,
    ) {
        if width <= 0.5 || height <= 0.5 || color.a <= 0.005 {
            return;
        }
        if let Some(ref mat) = self.strip_glow {
            let v_flag = if vertical { 1.0_f32 } else { 0.0_f32 };
            mat.set_uniform("u_params", (v_flag, sharpness, pulse_speed, pulse_amp));
            gl_use_material(mat);
            draw_rectangle(x, y, width, height, color);
            gl_use_default_material();
        } else {
            draw_rectangle(
                x,
                y,
                width,
                height,
                Color::new(color.r, color.g, color.b, color.a * 0.35),
            );
        }
    }

    /// Draws a texture with the tactical scanline & phosphor-bloom shader.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_holo_texture(
        &self,
        texture: &Texture2D,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        tint: Color,
        glow_rgb: [f32; 3],
        scanline_strength: f32,
    ) {
        let params = DrawTextureParams {
            dest_size: Some(vec2(width, height)),
            ..Default::default()
        };
        if let Some(ref mat) = self.holo_badge {
            mat.set_uniform(
                "u_tint",
                (glow_rgb[0], glow_rgb[1], glow_rgb[2], scanline_strength),
            );
            gl_use_material(mat);
            draw_texture_ex(texture, x, y, tint, params);
            gl_use_default_material();
        } else {
            draw_texture_ex(texture, x, y, tint, params);
        }
    }
}
