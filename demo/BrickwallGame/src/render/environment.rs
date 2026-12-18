//! Industrial outer bulkhead, heavy riveted metallic playfield frame, overhead ceiling
//! girders, caution hazard stripes, glowing amber frame light strips, and copper/steel pipes.
//!
//! Pure geometry layout (`compute_industrial_frame_layout`) is separated from Macroquad draw
//! calls so containment within the 1280x720 virtual canvas, non-overlap with the playfield
//! interior, and frame strip symmetry can be unit-tested headlessly.

use macroquad::prelude::*;

use crate::game::{VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
use crate::physics::{PlayfieldBounds, Rect};
use crate::render::shaders::GlowShaderSet;
use crate::render::textures::IndustrialTextures;

/// Width of the heavy riveted outer metallic pillar columns flanking the playfield.
pub const FRAME_PILLAR_WIDTH: f32 = 38.0;
/// Height of the heavy horizontal metallic lintel bar above the playfield interior.
pub const FRAME_LINTEL_HEIGHT: f32 = 16.0;

/// Visual material family for an industrial pipe element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PipeStyle {
    Copper,
    Steel,
}

/// Straight cylindrical pipe run (vertical or horizontal).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PipeRun {
    pub rect: Rect,
    pub vertical: bool,
    pub style: PipeStyle,
}

/// 90-degree curved pipe elbow (rotation in radians around its center:
/// `0.0` connects bottom->right, `PI/2` connects left->bottom, `PI` connects top->left,
/// `3*PI/2` connects right->top).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PipeElbow {
    pub rect: Rect,
    pub rotation_rad: f32,
    pub style: PipeStyle,
}

/// Bolted pipe coupling collar/flange.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PipeFlange {
    pub rect: Rect,
    pub horizontal_collar: bool,
    pub style: PipeStyle,
}

/// Glowing vertical amber light strip recessed into the left and right metallic frame rails.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameGlowStrip {
    pub core_rect: Rect,
    pub bloom_rect: Rect,
}

/// Complete pure layout of industrial framing, girders, hazard bands, pipes, and light strips.
#[derive(Debug, Clone, PartialEq)]
pub struct IndustrialFrameLayout {
    pub left_pillar: Rect,
    pub right_pillar: Rect,
    pub top_lintel: Rect,
    pub ceiling_girders: Vec<Rect>,
    pub hazard_bands: Vec<Rect>,
    pub pipe_runs: Vec<PipeRun>,
    pub pipe_elbows: Vec<PipeElbow>,
    pub pipe_flanges: Vec<PipeFlange>,
    pub glow_strips: [FrameGlowStrip; 2],
}

/// Computes the deterministic industrial environment geometry around `playfield` inside the
/// canonical 1280x720 virtual canvas, ensuring decorative pipes and framing never overlap
/// the active playfield interior (`playfield.area`).
pub fn compute_industrial_frame_layout(playfield: &PlayfieldBounds) -> IndustrialFrameLayout {
    let area = playfield.area;

    let left_pillar_w = FRAME_PILLAR_WIDTH.min(area.left().max(0.0));
    let right_pillar_w = FRAME_PILLAR_WIDTH.min((VIRTUAL_WIDTH - area.right()).max(0.0));
    let top_lintel_h = FRAME_LINTEL_HEIGHT.min(area.top().max(0.0));

    let pillar_top = (area.top() - top_lintel_h).max(0.0);
    let pillar_h = (VIRTUAL_HEIGHT - pillar_top).max(0.0);

    let left_pillar = Rect::new(area.left() - left_pillar_w, pillar_top, left_pillar_w, pillar_h);
    let right_pillar = Rect::new(area.right(), pillar_top, right_pillar_w, pillar_h);
    let top_lintel = Rect::new(
        left_pillar.left(),
        pillar_top,
        (right_pillar.right() - left_pillar.left()).max(0.0),
        top_lintel_h,
    );

    // Overhead structural steel roof girders framing the top HUD sector title.
    let girder_w = 72.0;
    let girder_h = 44.0;
    let ceiling_girders = vec![
        Rect::new((area.left() + 140.0).min(VIRTUAL_WIDTH - girder_w), 0.0, girder_w, girder_h),
        Rect::new((area.right() - 140.0 - girder_w).max(0.0), 0.0, girder_w, girder_h),
    ];

    // Caution hazard stripe on lower-left bulkhead wall above the pilot badge (matching Screenshot.jpeg).
    let left_gutter_w = left_pillar.left().max(0.0);
    let mut hazard_bands = Vec::new();
    if left_gutter_w >= 40.0 {
        hazard_bands.push(Rect::new(0.0, 548.0, left_gutter_w, 18.0));
    }

    let mut pipe_runs = Vec::new();
    let mut pipe_elbows = Vec::new();
    let mut pipe_flanges = Vec::new();

    // --- Left bulkhead pipes (strictly within x in [0 .. left_pillar.left()]) ---
    if left_gutter_w >= 90.0 {
        let p_w = 18.0;
        let elbow_s = p_w * 2.0;

        // 1) Upper-left copper vertical feeder + elbow exiting left edge (Screenshot.jpeg top-left)
        let cu_x = (left_gutter_w - 54.0).max(28.0);
        let cu_top = 84.0;
        let cu_elbow_y = 224.0;
        pipe_runs.push(PipeRun {
            rect: Rect::new(cu_x, cu_top, p_w, cu_elbow_y - cu_top),
            vertical: true,
            style: PipeStyle::Copper,
        });
        // Parallel thinner dark steel conduit beside upper-left copper pipe
        pipe_runs.push(PipeRun {
            rect: Rect::new(cu_x - 22.0, cu_top, 12.0, 146.0),
            vertical: true,
            style: PipeStyle::Steel,
        });
        // Elbow turning top -> left (rotation = PI)
        pipe_elbows.push(PipeElbow {
            rect: Rect::new(cu_x - p_w, cu_elbow_y, elbow_s, elbow_s),
            rotation_rad: std::f32::consts::PI,
            style: PipeStyle::Copper,
        });
        // Horizontal tail to left edge
        if cu_x - p_w > 0.0 {
            pipe_runs.push(PipeRun {
                rect: Rect::new(0.0, cu_elbow_y + p_w, cu_x - p_w, p_w),
                vertical: false,
                style: PipeStyle::Copper,
            });
        }
        pipe_flanges.push(PipeFlange {
            rect: Rect::new(cu_x - 5.0, cu_top + 34.0, p_w + 10.0, 10.0),
            horizontal_collar: true,
            style: PipeStyle::Copper,
        });
        pipe_flanges.push(PipeFlange {
            rect: Rect::new(cu_x - 5.0, cu_elbow_y - 8.0, p_w + 10.0, 10.0),
            horizontal_collar: true,
            style: PipeStyle::Copper,
        });

        // 2) Mid-left heavy steel pipe emerging from left edge and elbowing down into wall plate
        let st_y = 418.0;
        let st_elbow_x = (left_gutter_w - 58.0).max(24.0);
        let st_w = 20.0;
        let st_elbow = st_w * 2.0;
        pipe_runs.push(PipeRun {
            rect: Rect::new(0.0, st_y, st_elbow_x, st_w),
            vertical: false,
            style: PipeStyle::Steel,
        });
        // Elbow turning left -> bottom (rotation = FRAC_PI_2)
        pipe_elbows.push(PipeElbow {
            rect: Rect::new(st_elbow_x, st_y, st_elbow, st_elbow),
            rotation_rad: std::f32::consts::FRAC_PI_2,
            style: PipeStyle::Steel,
        });
        pipe_runs.push(PipeRun {
            rect: Rect::new(st_elbow_x + st_w, st_y + st_elbow, st_w, 86.0),
            vertical: true,
            style: PipeStyle::Steel,
        });
        pipe_flanges.push(PipeFlange {
            rect: Rect::new(st_elbow_x - 8.0, st_y - 5.0, 10.0, st_w + 10.0),
            horizontal_collar: false,
            style: PipeStyle::Steel,
        });
        pipe_flanges.push(PipeFlange {
            rect: Rect::new(st_elbow_x + st_w - 5.0, st_y + st_elbow + 26.0, st_w + 10.0, 10.0),
            horizontal_collar: true,
            style: PipeStyle::Steel,
        });
    }

    // --- Right bulkhead pipes (strictly within x in [right_pillar.right() .. VIRTUAL_WIDTH]) ---
    let right_gutter_x = right_pillar.right();
    let right_gutter_w = (VIRTUAL_WIDTH - right_gutter_x).max(0.0);
    if right_gutter_w >= 80.0 {
        // 1) Upper-right copper feed pipe below the Combo/Boost HUD area
        let up_y = 224.0;
        let up_w = 14.0;
        let up_elbow = up_w * 2.0;
        let bend_x = right_gutter_x + 28.0;
        if bend_x + up_elbow <= VIRTUAL_WIDTH {
            pipe_runs.push(PipeRun {
                rect: Rect::new(bend_x + up_elbow, up_y + up_w, VIRTUAL_WIDTH - (bend_x + up_elbow), up_w),
                vertical: false,
                style: PipeStyle::Copper,
            });
            // Elbow connecting top -> right (rotation = 3*PI/2)
            pipe_elbows.push(PipeElbow {
                rect: Rect::new(bend_x, up_y, up_elbow, up_elbow),
                rotation_rad: 3.0 * std::f32::consts::FRAC_PI_2,
                style: PipeStyle::Copper,
            });
            pipe_runs.push(PipeRun {
                rect: Rect::new(bend_x, up_y - 24.0, up_w, 24.0),
                vertical: true,
                style: PipeStyle::Copper,
            });
            pipe_flanges.push(PipeFlange {
                rect: Rect::new(bend_x + up_elbow + 12.0, up_y + up_w - 4.0, 9.0, up_w + 8.0),
                horizontal_collar: false,
                style: PipeStyle::Copper,
            });
        }

        // 2) Lower-right prominent copper & steel industrial pipe assembly (Screenshot.jpeg bottom-right)
        let lr_w = 22.0;
        let lr_elbow = lr_w * 2.0;
        let lr_x = (right_gutter_x + 24.0).min(VIRTUAL_WIDTH - lr_elbow - 6.0);
        let lr_y = 472.0;

        // Vertical copper trunk rising to a 90-degree elbow exiting right edge
        pipe_runs.push(PipeRun {
            rect: Rect::new(lr_x, lr_y + lr_elbow, lr_w, (VIRTUAL_HEIGHT - (lr_y + lr_elbow)).max(0.0)),
            vertical: true,
            style: PipeStyle::Copper,
        });
        // Elbow connecting bottom -> right (rotation = 0.0)
        pipe_elbows.push(PipeElbow {
            rect: Rect::new(lr_x, lr_y, lr_elbow, lr_elbow),
            rotation_rad: 0.0,
            style: PipeStyle::Copper,
        });
        if lr_x + lr_elbow < VIRTUAL_WIDTH {
            pipe_runs.push(PipeRun {
                rect: Rect::new(lr_x + lr_elbow, lr_y, VIRTUAL_WIDTH - (lr_x + lr_elbow), lr_w),
                vertical: false,
                style: PipeStyle::Copper,
            });
        }
        pipe_flanges.push(PipeFlange {
            rect: Rect::new(lr_x - 5.0, lr_y + lr_elbow + 26.0, lr_w + 10.0, 12.0),
            horizontal_collar: true,
            style: PipeStyle::Copper,
        });
        pipe_flanges.push(PipeFlange {
            rect: Rect::new(lr_x - 5.0, lr_y + lr_elbow + 116.0, lr_w + 10.0, 12.0),
            horizontal_collar: true,
            style: PipeStyle::Copper,
        });
        pipe_flanges.push(PipeFlange {
            rect: Rect::new(lr_x + lr_elbow + 10.0, lr_y - 5.0, 12.0, lr_w + 10.0),
            horizontal_collar: false,
            style: PipeStyle::Copper,
        });

        // Secondary steel conduit nested beneath the copper elbow
        let st_x = lr_x + 34.0;
        let st_y = lr_y + 52.0;
        let st_w = 14.0;
        let st_elbow = st_w * 2.0;
        if st_x + st_elbow < VIRTUAL_WIDTH {
            pipe_runs.push(PipeRun {
                rect: Rect::new(st_x, st_y + st_elbow, st_w, (VIRTUAL_HEIGHT - (st_y + st_elbow)).max(0.0)),
                vertical: true,
                style: PipeStyle::Steel,
            });
            pipe_elbows.push(PipeElbow {
                rect: Rect::new(st_x, st_y, st_elbow, st_elbow),
                rotation_rad: 0.0,
                style: PipeStyle::Steel,
            });
            pipe_runs.push(PipeRun {
                rect: Rect::new(st_x + st_elbow, st_y, VIRTUAL_WIDTH - (st_x + st_elbow), st_w),
                vertical: false,
                style: PipeStyle::Steel,
            });
            pipe_flanges.push(PipeFlange {
                rect: Rect::new(st_x - 4.0, st_y + st_elbow + 44.0, st_w + 8.0, 9.0),
                horizontal_collar: true,
                style: PipeStyle::Steel,
            });
        }
    }

    // Glowing vertical amber light strips recessed into the lower left & right metallic frame pillars
    let strip_h = (area.height * 0.25).clamp(72.0, 154.0);
    let strip_y = (area.bottom() - strip_h - 52.0).max(area.top() + 36.0);
    let core_w = 4.0;
    let bloom_w = 34.0;
    let bloom_pad_y = 20.0;

    let left_strip_cx = area.left() - (left_pillar_w * 0.24).clamp(4.0, 11.0);
    let right_strip_cx = area.right() + (right_pillar_w * 0.24).clamp(4.0, 11.0);

    let glow_strips = [
        FrameGlowStrip {
            core_rect: Rect::new(left_strip_cx - core_w * 0.5, strip_y, core_w, strip_h),
            bloom_rect: Rect::new(
                left_strip_cx - bloom_w * 0.5,
                strip_y - bloom_pad_y,
                bloom_w,
                strip_h + bloom_pad_y * 2.0,
            ),
        },
        FrameGlowStrip {
            core_rect: Rect::new(right_strip_cx - core_w * 0.5, strip_y, core_w, strip_h),
            bloom_rect: Rect::new(
                right_strip_cx - bloom_w * 0.5,
                strip_y - bloom_pad_y,
                bloom_w,
                strip_h + bloom_pad_y * 2.0,
            ),
        },
    ];

    IndustrialFrameLayout {
        left_pillar,
        right_pillar,
        top_lintel,
        ceiling_girders,
        hazard_bands,
        pipe_runs,
        pipe_elbows,
        pipe_flanges,
        glow_strips,
    }
}

/// Renders the outer weathered industrial bulkhead panels, overhead ceiling girders,
/// caution hazard bands, and copper/steel pipe runs in the canvas margins.
pub fn render_industrial_backdrop_and_pipes(
    playfield: &PlayfieldBounds,
    textures: &IndustrialTextures,
) {
    let layout = compute_industrial_frame_layout(playfield);

    // 1. Tile weathered industrial steel bulkhead panels across the full 1280x720 backdrop
    let tile_s = 128.0;
    let mut ty = 0.0;
    while ty < VIRTUAL_HEIGHT {
        let mut tx = 0.0;
        while tx < VIRTUAL_WIDTH {
            draw_texture_ex(
                &textures.bulkhead_panel,
                tx,
                ty,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(tile_s, tile_s)),
                    ..Default::default()
                },
            );
            tx += tile_s;
        }
        ty += tile_s;
    }

    // Subtle dark outer ambient vignette framing the left & right margins
    draw_rectangle(0.0, 0.0, 26.0, VIRTUAL_HEIGHT, Color::new(0.02, 0.03, 0.04, 0.42));
    draw_rectangle(
        VIRTUAL_WIDTH - 26.0,
        0.0,
        26.0,
        VIRTUAL_HEIGHT,
        Color::new(0.02, 0.03, 0.04, 0.42),
    );

    // 2. Overhead ceiling support girders behind the top HUD bar
    for girder in &layout.ceiling_girders {
        draw_texture_ex(
            &textures.ceiling_girder,
            girder.x,
            girder.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(girder.width, girder.height)),
                ..Default::default()
            },
        );
    }

    // 3. Lower-left industrial hazard caution stripe band
    for band in &layout.hazard_bands {
        draw_texture_ex(
            &textures.hazard_stripe,
            band.x,
            band.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(band.width, band.height)),
                ..Default::default()
            },
        );
    }

    // 4. Industrial pipe drop shadows (offset slightly down-right for grounded depth)
    let shadow_col = Color::new(0.02, 0.02, 0.03, 0.52);
    for run in &layout.pipe_runs {
        draw_rectangle(
            run.rect.x + 4.0,
            run.rect.y + 5.0,
            run.rect.width,
            run.rect.height,
            shadow_col,
        );
    }
    for elbow in &layout.pipe_elbows {
        draw_texture_ex(
            match elbow.style {
                PipeStyle::Copper => &textures.pipe_elbow_copper,
                PipeStyle::Steel => &textures.pipe_elbow_steel,
            },
            elbow.rect.x + 4.0,
            elbow.rect.y + 5.0,
            Color::new(0.0, 0.0, 0.0, 0.48),
            DrawTextureParams {
                dest_size: Some(vec2(elbow.rect.width, elbow.rect.height)),
                rotation: elbow.rotation_rad,
                ..Default::default()
            },
        );
    }

    // 5. Textured cylindrical pipe runs, elbows & bolted coupling flanges
    for run in &layout.pipe_runs {
        let tex = match (run.style, run.vertical) {
            (PipeStyle::Copper, true) => &textures.pipe_copper_v,
            (PipeStyle::Copper, false) => &textures.pipe_copper_h,
            (PipeStyle::Steel, true) => &textures.pipe_steel_v,
            (PipeStyle::Steel, false) => &textures.pipe_steel_h,
        };
        draw_texture_ex(
            tex,
            run.rect.x,
            run.rect.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(run.rect.width, run.rect.height)),
                ..Default::default()
            },
        );
    }

    for elbow in &layout.pipe_elbows {
        let tex = match elbow.style {
            PipeStyle::Copper => &textures.pipe_elbow_copper,
            PipeStyle::Steel => &textures.pipe_elbow_steel,
        };
        draw_texture_ex(
            tex,
            elbow.rect.x,
            elbow.rect.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(elbow.rect.width, elbow.rect.height)),
                rotation: elbow.rotation_rad,
                ..Default::default()
            },
        );
    }

    for flange in &layout.pipe_flanges {
        let tex = match (flange.style, flange.horizontal_collar) {
            (PipeStyle::Copper, true) => &textures.pipe_flange_copper_h,
            (PipeStyle::Copper, false) => &textures.pipe_flange_copper_v,
            (PipeStyle::Steel, true) => &textures.pipe_flange_steel_h,
            (PipeStyle::Steel, false) => &textures.pipe_flange_steel_v,
        };
        draw_texture_ex(
            tex,
            flange.rect.x,
            flange.rect.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(flange.rect.width, flange.rect.height)),
                ..Default::default()
            },
        );
    }
}

/// Renders the heavy riveted metallic playfield frame pillars, top lintel beam, inner cast
/// shadow bevel, and shader-illuminated amber vertical wall strips.
pub fn render_metallic_playfield_frame(
    playfield: &PlayfieldBounds,
    textures: &IndustrialTextures,
    shaders: &GlowShaderSet,
) {
    let layout = compute_industrial_frame_layout(playfield);
    let area = playfield.area;

    // Cast soft ambient shadow along the top, left, and right edges inside the recessed playfield
    let shadow_depth = 14.0;
    for step in 0..4 {
        let t = 1.0 - step as f32 / 4.0;
        let a = 0.24 * t * t;
        let d = (step as f32 + 1.0) * (shadow_depth / 4.0);
        let c = Color::new(0.01, 0.02, 0.03, a);
        draw_rectangle(area.left(), area.top(), d, area.height, c);
        draw_rectangle(area.right() - d, area.top(), d, area.height, c);
        draw_rectangle(area.left(), area.top(), area.width, d, c);
    }

    // Tile heavy riveted vertical metallic frame rail textures along left & right pillars
    draw_tiled_vertical_rail(&textures.frame_rail_v, layout.left_pillar, false);
    draw_tiled_vertical_rail(&textures.frame_rail_v, layout.right_pillar, true);

    // Tile heavy horizontal metallic lintel across the top wall
    draw_tiled_horizontal_rail(&textures.frame_rail_h, layout.top_lintel);

    // Corner armored bracket caps where top lintel meets left & right pillars
    let cap_h = layout.top_lintel.height + 6.0;
    for cap_x in [layout.left_pillar.left(), layout.right_pillar.left()] {
        let cap_w = if cap_x == layout.left_pillar.left() {
            layout.left_pillar.width
        } else {
            layout.right_pillar.width
        };
        draw_rectangle(
            cap_x,
            layout.top_lintel.top(),
            cap_w,
            cap_h,
            Color::new(0.22, 0.25, 0.30, 0.92),
        );
        draw_rectangle_lines(
            cap_x,
            layout.top_lintel.top(),
            cap_w,
            cap_h,
            1.5,
            Color::new(0.08, 0.09, 0.11, 0.95),
        );
        draw_line(
            cap_x + 2.0,
            layout.top_lintel.top() + 2.0,
            cap_x + cap_w - 2.0,
            layout.top_lintel.top() + 2.0,
            1.5,
            Color::new(0.54, 0.59, 0.66, 0.72),
        );
    }

    // Crisp metallic inner playfield rim edge (left, top, right — bottom remains open)
    let inner_rim = Color::new(0.56, 0.61, 0.68, 0.88);
    draw_line(area.left(), area.top(), area.left(), area.bottom(), 2.0, inner_rim);
    draw_line(area.right(), area.top(), area.right(), area.bottom(), 2.0, inner_rim);
    draw_line(area.left(), area.top(), area.right(), area.top(), 2.0, inner_rim);

    // Recessed glowing vertical amber side light strips with additive strip-glow shader bloom
    for strip in &layout.glow_strips {
        let c = strip.core_rect;
        let b = strip.bloom_rect;

        // Recessed dark emitter slot
        draw_rectangle(
            c.x - 1.5,
            c.y - 2.0,
            c.width + 3.0,
            c.height + 4.0,
            Color::new(0.08, 0.06, 0.05, 0.95),
        );
        // Solid glowing amber emitter tube core
        draw_rectangle(c.x, c.y, c.width, c.height, Color::new(1.0, 0.72, 0.26, 0.95));
        draw_rectangle(
            c.x + c.width * 0.25,
            c.y + 4.0,
            c.width * 0.5,
            (c.height - 8.0).max(2.0),
            Color::new(1.0, 0.95, 0.78, 0.95),
        );

        // Additive GPU glow shader bloom spilling warm amber light onto the steel rails & playfield
        shaders.draw_strip_glow(
            b.x,
            b.y,
            b.width,
            b.height,
            Color::new(1.0, 0.60, 0.16, 0.92),
            true,
            5.2,
            2.2,
            0.09,
        );
    }
}

fn draw_tiled_vertical_rail(texture: &Texture2D, rect: Rect, flip_x: bool) {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let seg_h: f32 = 220.0;
    let mut y = rect.top();
    while y < rect.bottom() {
        let h = seg_h.min(rect.bottom() - y);
        let src_h = texture.height() * (h / seg_h);
        draw_texture_ex(
            texture,
            rect.x,
            y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(rect.width, h)),
                source: Some(macroquad::math::Rect::new(0.0, 0.0, texture.width(), src_h)),
                flip_x,
                ..Default::default()
            },
        );
        y += seg_h;
    }
}

fn draw_tiled_horizontal_rail(texture: &Texture2D, rect: Rect) {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let seg_w: f32 = 240.0;
    let mut x = rect.left();
    while x < rect.right() {
        let w = seg_w.min(rect.right() - x);
        let src_w = texture.width() * (w / seg_w);
        draw_texture_ex(
            texture,
            x,
            rect.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(w, rect.height)),
                source: Some(macroquad::math::Rect::new(0.0, 0.0, src_w, texture.height())),
                ..Default::default()
            },
        );
        x += seg_w;
    }
}
