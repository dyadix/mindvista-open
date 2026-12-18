//! Macroquad 2D industrial rendering with procedural sprites/textures, metallic framing,
//! pipes, Pilot `SYS // ACTIVE` HUD badge, glow shaders, impact effects, and screen overlays.

pub mod effects;
pub mod environment;
pub mod hud;
pub mod overlays;
pub mod playfield;
pub mod shaders;
pub mod textures;

pub use effects::{
    TrailSegmentVisual, ball_trail_ribbon_segments, debris_chunk_polygon, pickup_trail_rect,
    render_ball_trails, render_ball_trails_with_shaders, render_debris, render_floating_popups,
    render_impact_flashes, render_impact_flashes_with_shaders, render_pickup_trails,
    render_pickup_trails_with_shaders, render_sparks, render_sparks_with_shaders,
    spark_streak_segment, star_sparkle_vertices,
};
pub use environment::{
    FRAME_LINTEL_HEIGHT, FRAME_PILLAR_WIDTH, FrameGlowStrip, IndustrialFrameLayout, PipeElbow,
    PipeFlange, PipeRun, PipeStyle, compute_industrial_frame_layout,
    render_industrial_backdrop_and_pipes, render_metallic_playfield_frame,
};

pub use hud::{
    ActiveModulesHudData, AudioHudData, BoostBadgeLayout, ComboHudLayout, HUD_COMBO_BOX_HEIGHT,
    HUD_COMBO_BOX_WIDTH, HUD_COMBO_CHAMFER_SIZE, HUD_INTEGRITY_ICON_GAP,
    HUD_INTEGRITY_ICON_HEIGHT, HUD_INTEGRITY_ICON_WIDTH, HUD_MARGIN_X, HUD_MODULE_LOW_TIME_SECONDS,
    HUD_MODULES_BAR_HEIGHT, HUD_PILOT_BADGE_HEIGHT, HUD_PILOT_BADGE_WIDTH,
    HUD_PILOT_FOOTER_HEIGHT, HUD_PROGRESS_BAR_HEIGHT, HUD_PROGRESS_BAR_WIDTH, HUD_TOP_BAND_HEIGHT,
    HUD_TOP_ROW_HEIGHT, HudLayout, HudModuleEntry, IntegrityHudLayout, IntegritySlotLayout,
    PilotBadgeHudLayout, ScoreHudData, SectorProgressHudLayout, collect_active_module_entries,
    compute_hud_layout, render_hud, render_hud_with_assets,
};
pub use overlays::{
    OVERLAY_CHAMFER_SIZE, OVERLAY_FOOTER_BAND_HEIGHT, OVERLAY_GAME_OVER_PANEL_HEIGHT,
    OVERLAY_GAME_OVER_PANEL_WIDTH, OVERLAY_HEADER_BAND_HEIGHT, OVERLAY_PANEL_MARGIN,
    OVERLAY_PAUSE_PANEL_HEIGHT, OVERLAY_PAUSE_PANEL_WIDTH, OVERLAY_PROGRESS_BAR_HEIGHT,
    OVERLAY_PROGRESS_BAR_WIDTH, OVERLAY_SECTOR_CLEAR_COMPACT_HEIGHT,
    OVERLAY_SECTOR_CLEAR_PANEL_HEIGHT, OVERLAY_SECTOR_CLEAR_PANEL_WIDTH,
    OVERLAY_TITLE_PANEL_HEIGHT, OVERLAY_TITLE_PANEL_WIDTH, OverlayKind, OverlayLayout, OverlayLine,
    OverlayLineRole, OverlayProgressBar, OverlayTone, SERVING_PROMPT_HEIGHT, SERVING_PROMPT_WIDTH,
    ServingPromptLayout, compute_overlay_layout, compute_serving_prompt_layout, render_overlay,
};
pub use playfield::{
    BrickDamagePips, DEFAULT_GRID_CELL_HEIGHT, DEFAULT_GRID_CELL_WIDTH,
    DEFAULT_GRID_MAJOR_INTERVAL, GridLine, LaserVisualLayout, PaddleTurretVisual,
    PaddleVisualLayout, PickupIconKind, PlayfieldGridConfig, PlayfieldGridLines,
    brick_crack_segments, brick_damage_pips, compute_laser_visual_layout,
    compute_paddle_visual_layout, compute_playfield_grid, compute_serve_aim_dots,
    pickup_icon_well, render_playfield_scene, render_playfield_scene_with_assets,
};
pub use shaders::{
    GLSL_HOLO_BADGE_FRAGMENT, GLSL_RADIAL_GLOW_FRAGMENT, GLSL_STRIP_GLOW_FRAGMENT, GLSL_VERTEX,
    GlowShaderSet, MSL_HOLO_BADGE, MSL_RADIAL_GLOW, MSL_STRIP_GLOW,
};
pub use textures::{
    IndustrialTextures, ProceduralSurfaceBundle, RgbaSurface, brick_variant_index,
};

use macroquad::prelude::*;

use crate::game::{GameState, VirtualViewport};
use crate::physics::Vec2 as SimVec2;

const LETTERBOX_COLOR: Color = Color::new(0.02, 0.02, 0.03, 1.0);
const BG_COLOR: Color = Color::new(0.08, 0.09, 0.11, 1.0);

/// GPU-resident industrial textures and glow shader materials initialized once at startup.
#[derive(Clone)]
pub struct RenderAssets {
    pub textures: IndustrialTextures,
    pub shaders: GlowShaderSet,
}

impl RenderAssets {
    /// Generates all procedural industrial sprites/textures and compiles cross-platform
    /// glow shaders for the active Macroquad rendering backend.
    pub fn load() -> Self {
        Self {
            textures: IndustrialTextures::generate_and_upload(),
            shaders: GlowShaderSet::load(),
        }
    }
}

/// Builds a Macroquad `Camera2D` projecting the canonical 16:9 virtual canvas
/// (`0..virtual_width`, `0..virtual_height`, top-left origin) centered inside the window.
///
/// Uses full-window projection (`viewport: None`) so HiDPI scaling across Linux,
/// Windows, and macOS matches Macroquad's logical coordinate system identically.
pub fn create_virtual_camera(viewport: &VirtualViewport) -> Camera2D {
    create_virtual_camera_with_offset(viewport, SimVec2::ZERO)
}

/// Builds a virtual 16:9 `Camera2D` shifted by `shake_offset` (in canonical virtual units)
/// for subtle damped screen shake on the playfield without distorting aspect ratio or HiDPI scale.
pub fn create_virtual_camera_with_offset(
    viewport: &VirtualViewport,
    shake_offset: SimVec2,
) -> Camera2D {
    if !viewport.is_valid() {
        return Camera2D::default();
    }

    let offset_x = if shake_offset.x.is_finite() {
        shake_offset.x
    } else {
        0.0
    };
    let offset_y = if shake_offset.y.is_finite() {
        shake_offset.y
    } else {
        0.0
    };

    Camera2D {
        target: vec2(
            viewport.virtual_width * 0.5 - offset_x,
            viewport.virtual_height * 0.5 - offset_y,
        ),
        zoom: vec2(
            2.0 * viewport.scale / viewport.window_width,
            2.0 * viewport.scale / viewport.window_height,
        ),
        offset: vec2(0.0, 0.0),
        rotation: 0.0,
        render_target: None,
        viewport: None,
    }
}

/// Renders one frame of the game using the simplified 2D primitive fallback path.
pub fn render_frame(state: &GameState, viewport: &VirtualViewport) {
    render_frame_inner(state, viewport, None);
}

/// Renders one frame of the game with full industrial sprites/textures (bulkhead, metallic
/// frame, pipes, textured bricks, paddle, ball, pickups, pilot `SYS // ACTIVE` badge) and
/// cross-platform glow shaders inside the aspect-ratio letterboxed 16:9 virtual viewport.
pub fn render_frame_with_assets(
    state: &GameState,
    viewport: &VirtualViewport,
    assets: &RenderAssets,
) {
    render_frame_inner(state, viewport, Some(assets));
}

fn render_frame_inner(
    state: &GameState,
    viewport: &VirtualViewport,
    assets: Option<&RenderAssets>,
) {
    set_default_camera();
    clear_background(LETTERBOX_COLOR);

    if !viewport.is_valid() {
        return;
    }

    let steady_camera = create_virtual_camera(viewport);
    set_camera(&steady_camera);

    // Fill the active 16:9 virtual canvas background cleanly before playfield shake.
    draw_rectangle(0.0, 0.0, viewport.virtual_width, viewport.virtual_height, BG_COLOR);

    // Apply subtle screen shake to the industrial environment & playfield scene while
    // keeping HUD elements and modal overlays razor-sharp.
    let shake_offset = state.effects.camera_shake_offset();
    if shake_offset.length_squared() > f32::EPSILON {
        let shaken_camera = create_virtual_camera_with_offset(viewport, shake_offset);
        set_camera(&shaken_camera);
        if let Some(a) = assets {
            environment::render_industrial_backdrop_and_pipes(&state.playfield, &a.textures);
        }
        playfield::render_playfield_scene_with_assets(state, assets);
        set_camera(&steady_camera);
    } else {
        if let Some(a) = assets {
            environment::render_industrial_backdrop_and_pipes(&state.playfield, &a.textures);
        }
        playfield::render_playfield_scene_with_assets(state, assets);
    }

    hud::render_hud_with_assets(state, assets);
    overlays::render_overlay(state);

    // Restore default screen-space camera and mask letterbox/pillarbox margins.
    set_default_camera();
    for bar in viewport.letterbox_bars() {
        if bar.width > 0.0 && bar.height > 0.0 {
            draw_rectangle(bar.x, bar.y, bar.width, bar.height, LETTERBOX_COLOR);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{VIRTUAL_HEIGHT, VIRTUAL_WIDTH};
    use crate::physics::Vec2 as SimVec2;

    fn project_virtual_to_screen(camera: &Camera2D, viewport: &VirtualViewport, pos: SimVec2) -> SimVec2 {
        let ndc = camera.matrix().transform_point3(vec3(pos.x, pos.y, 0.0));
        SimVec2::new(
            (ndc.x * 0.5 + 0.5) * viewport.window_width,
            (0.5 - ndc.y * 0.5) * viewport.window_height,
        )
    }

    #[test]
    fn virtual_camera_projection_matches_viewport_across_resized_aspect_ratios() {
        // Test exact 16:9, HiDPI-like 2x 16:9, ultrawide pillarbox, 4:3 letterbox,
        // portrait letterbox, and compact resized windows.
        let sizes = [
            (1280.0_f32, 720.0_f32),
            (2560.0, 1440.0),
            (1920.0, 720.0),
            (3440.0, 1440.0),
            (1024.0, 768.0),
            (800.0, 600.0),
            (600.0, 900.0),
            (320.0, 180.0),
        ];

        for (win_w, win_h) in sizes {
            let vp = VirtualViewport::fit(win_w, win_h);
            assert!(vp.is_valid(), "viewport {win_w}x{win_h} should be valid");

            let camera = create_virtual_camera(&vp);
            assert!(
                camera.viewport.is_none(),
                "full-window projection keeps HiDPI coordinates consistent across OSes"
            );

            // Top-left (0, 0), center, and bottom-right (1280, 720) must project to
            // the exact destination rectangle without Y-flip or aspect distortion.
            let probes = [
                SimVec2::new(0.0, 0.0),
                SimVec2::new(VIRTUAL_WIDTH * 0.5, VIRTUAL_HEIGHT * 0.5),
                SimVec2::new(VIRTUAL_WIDTH, VIRTUAL_HEIGHT),
                SimVec2::new(245.5, 610.25),
            ];

            for probe in probes {
                let projected = project_virtual_to_screen(&camera, &vp, probe);
                let expected = vp.virtual_to_screen(probe);
                assert!(
                    (projected.x - expected.x).abs() < 1e-3
                        && (projected.y - expected.y).abs() < 1e-3,
                    "mismatch at {win_w}x{win_h} for virtual ({}, {}): projected=({}, {}), expected=({}, {})",
                    probe.x,
                    probe.y,
                    projected.x,
                    projected.y,
                    expected.x,
                    expected.y
                );
            }

            // Letterbox bars + active canvas destination must tile the entire window without gaps.
            let bars = vp.letterbox_bars();
            let active_area = vp.destination.width * vp.destination.height;
            let bar_area: f32 = bars.iter().map(|b| b.width * b.height).sum();
            assert!(
                ((active_area + bar_area) - (win_w * win_h)).abs() < 1.0,
                "active canvas + letterbox bars must cover full {win_w}x{win_h} window"
            );
        }
    }

    #[test]
    fn virtual_camera_handles_minimized_degenerate_viewport_without_nan() {
        let minimized = VirtualViewport::fit(0.0, 0.0);
        assert!(!minimized.is_valid());
        let camera = create_virtual_camera(&minimized);
        assert!(camera.zoom.x.is_finite() && camera.zoom.y.is_finite());
        assert!(camera.target.x.is_finite() && camera.target.y.is_finite());
    }

    #[test]
    fn shaken_virtual_camera_shifts_projection_precisely_and_sanitizes_nan() {
        let vp = VirtualViewport::fit(1600.0, 1200.0);
        let probe = SimVec2::new(640.0, 360.0);
        let shake = SimVec2::new(4.0, -3.0);

        let steady_cam = create_virtual_camera(&vp);
        let shaken_cam = create_virtual_camera_with_offset(&vp, shake);
        let steady_screen = project_virtual_to_screen(&steady_cam, &vp, probe);
        let shaken_screen = project_virtual_to_screen(&shaken_cam, &vp, probe);

        assert!((shaken_screen.x - (steady_screen.x + shake.x * vp.scale)).abs() < 1e-3);
        assert!((shaken_screen.y - (steady_screen.y + shake.y * vp.scale)).abs() < 1e-3);

        let nan_cam = create_virtual_camera_with_offset(&vp, SimVec2::new(f32::NAN, f32::INFINITY));
        assert_eq!(nan_cam.target, steady_cam.target);
    }

    #[test]
    fn effects_render_geometry_helpers_produce_valid_finite_shapes() {
        use crate::game::{DebrisParticle, ImpactEffects, SparkKind, SparkParticle};
        use crate::levels::Rgba;
        use crate::powerups::{FallingPowerUp, PowerUpKind};

        let chunk = DebrisParticle {
            position: SimVec2::new(420.0, 260.0),
            velocity: SimVec2::new(80.0, -60.0),
            gravity: 500.0,
            rotation: 0.75,
            angular_velocity: 4.0,
            size: SimVec2::new(7.0, 5.0),
            shape_variant: 2,
            fill: Rgba::rgb(0.75, 0.37, 0.23),
            highlight: Rgba::rgb(0.86, 0.50, 0.34),
            border: Rgba::rgb(0.14, 0.11, 0.10),
            age: 0.1,
            lifetime: 0.8,
        };
        let poly = debris_chunk_polygon(&chunk);
        for v in poly {
            assert!(v.is_finite());
            assert!((v - chunk.position).length() <= 14.0);
        }

        let spark = SparkParticle {
            kind: SparkKind::Streak,
            position: SimVec2::new(500.0, 300.0),
            prev_position: SimVec2::new(495.0, 304.0),
            velocity: SimVec2::new(240.0, -180.0),
            drag: 3.0,
            gravity: 160.0,
            size: 2.2,
            rotation: 0.0,
            core_color: Rgba::rgb(1.0, 0.96, 0.80),
            glow_color: Rgba::rgb(0.99, 0.64, 0.18),
            age: 0.05,
            lifetime: 0.30,
        };
        let (tail, head) = spark_streak_segment(&spark);
        assert!(tail.is_finite() && head.is_finite());
        assert_eq!(head, spark.position);
        assert!((head - tail).length() >= 4.0);

        let star = star_sparkle_vertices(SimVec2::new(300.0, 200.0), 5.0, 0.3);
        for (i, v) in star.iter().enumerate() {
            let d = (*v - SimVec2::new(300.0, 200.0)).length();
            if i % 2 == 0 {
                assert!((d - 5.0).abs() < 1e-4);
            } else {
                assert!((d - 1.5).abs() < 1e-4);
            }
        }

        let mut fx = ImpactEffects::new();
        let mut p = SimVec2::new(400.0, 500.0);
        for _ in 0..5 {
            fx.tick(1.0 / 60.0);
            let next = p + SimVec2::new(8.0, -12.0);
            fx.record_ball_motion(p, next, 11.0, 1.0 / 60.0, &[], false);
            p = next;
        }
        let segments = ball_trail_ribbon_segments(&fx.ball_trails[0]);
        assert!(segments.len() >= 4);
        assert!(segments.last().unwrap().outer_width >= segments.first().unwrap().outer_width);

        let pickup = FallingPowerUp::new(
            PowerUpKind::BonusScore,
            SimVec2::new(450.0, 320.0),
            SimVec2::new(0.0, 145.0),
            SimVec2::new(28.0, 28.0),
        );
        let wake = pickup_trail_rect(&pickup).expect("falling pickup should emit a vertical wake");
        assert!(wake.bottom() >= pickup.bounds().top());
        assert!(wake.top() < pickup.bounds().top());
    }

    #[test]
    fn procedural_industrial_surfaces_generate_valid_distinct_and_deterministic_sprites() {
        let bundle = ProceduralSurfaceBundle::generate();
        let all_surfaces: &[(&str, &RgbaSurface)] = &[
            ("bulkhead_panel", &bundle.bulkhead_panel),
            ("playfield_tile", &bundle.playfield_tile),
            ("frame_rail_v", &bundle.frame_rail_v),
            ("frame_rail_h", &bundle.frame_rail_h),
            ("ceiling_girder", &bundle.ceiling_girder),
            ("hazard_stripe", &bundle.hazard_stripe),
            ("pipe_copper_v", &bundle.pipe_copper_v),
            ("pipe_copper_h", &bundle.pipe_copper_h),
            ("pipe_steel_v", &bundle.pipe_steel_v),
            ("pipe_steel_h", &bundle.pipe_steel_h),
            ("pipe_elbow_copper", &bundle.pipe_elbow_copper),
            ("pipe_elbow_steel", &bundle.pipe_elbow_steel),
            ("pipe_flange_copper_h", &bundle.pipe_flange_copper_h),
            ("pipe_flange_copper_v", &bundle.pipe_flange_copper_v),
            ("pipe_flange_steel_h", &bundle.pipe_flange_steel_h),
            ("pipe_flange_steel_v", &bundle.pipe_flange_steel_v),
            ("terracotta_full_0", &bundle.terracotta_full[0]),
            ("terracotta_full_1", &bundle.terracotta_full[1]),
            ("terracotta_full_2", &bundle.terracotta_full[2]),
            ("terracotta_half_0", &bundle.terracotta_half[0]),
            ("terracotta_half_1", &bundle.terracotta_half[1]),
            ("stone_full_intact_0", &bundle.stone_full_intact[0]),
            ("stone_full_intact_1", &bundle.stone_full_intact[1]),
            ("stone_full_cracked", &bundle.stone_full_cracked),
            ("stone_half_intact", &bundle.stone_half_intact),
            ("stone_half_cracked", &bundle.stone_half_cracked),
            ("metal_full_intact", &bundle.metal_full_intact),
            ("metal_full_cracked", &bundle.metal_full_cracked),
            ("metal_full_heavy", &bundle.metal_full_heavy),
            ("metal_half_intact", &bundle.metal_half_intact),
            ("metal_half_cracked", &bundle.metal_half_cracked),
            ("metal_half_heavy", &bundle.metal_half_heavy),
            ("grate_full", &bundle.grate_full),
            ("grate_half", &bundle.grate_half),
            ("paddle_chassis", &bundle.paddle_chassis),
            ("paddle_oversized_wing", &bundle.paddle_oversized_wing),
            ("paddle_turret", &bundle.paddle_turret),
            ("ball_sphere", &bundle.ball_sphere),
            ("pickup_oversized", &bundle.pickup_oversized),
            ("pickup_laser", &bundle.pickup_laser),
            ("pickup_multiball", &bundle.pickup_multiball),
            ("pickup_bonus_coin", &bundle.pickup_bonus_coin),
            ("pickup_repair", &bundle.pickup_repair),
            ("pilot_portrait", &bundle.pilot_portrait),
        ];

        for &(name, surf) in all_surfaces {
            assert!(surf.width > 0 && surf.height > 0, "{name} must have non-zero dimensions");
            assert_eq!(
                surf.pixels.len(),
                surf.width as usize * surf.height as usize * 4,
                "{name} RGBA byte count must match width*height*4"
            );
            assert!(
                surf.opaque_pixel_count() > 0,
                "{name} must contain visible drawn pixels"
            );
        }

        // Brick variants & damage tiers must visually differ.
        assert_ne!(bundle.terracotta_full[0].pixels, bundle.terracotta_full[1].pixels);
        assert_ne!(bundle.stone_full_intact[0].pixels, bundle.stone_full_cracked.pixels);
        assert_ne!(bundle.metal_full_intact.pixels, bundle.metal_full_cracked.pixels);
        assert_ne!(bundle.metal_full_cracked.pixels, bundle.metal_full_heavy.pixels);

        // All 5 standard arcade pickup sprites must be visually distinct.
        let pickups = [
            &bundle.pickup_oversized.pixels,
            &bundle.pickup_laser.pixels,
            &bundle.pickup_multiball.pixels,
            &bundle.pickup_bonus_coin.pixels,
            &bundle.pickup_repair.pixels,
        ];
        for i in 0..pickups.len() {
            for j in (i + 1)..pickups.len() {
                assert_ne!(pickups[i], pickups[j], "pickup sprites {i} and {j} must differ");
            }
        }

        // Circular sprites must preserve transparent corners for clean compositing.
        assert_eq!(bundle.ball_sphere.get_pixel(0, 0)[3], 0.0);
        assert!(bundle.ball_sphere.get_pixel(32, 32)[3] > 0.99);
        assert_eq!(bundle.pickup_bonus_coin.get_pixel(0, 0)[3], 0.0);
        assert!(bundle.pickup_bonus_coin.get_pixel(32, 32)[3] > 0.99);
        assert_eq!(bundle.pipe_elbow_copper.get_pixel(0, 0)[3], 0.0);

        // Deterministic regeneration produces bit-exact results.
        let second = ProceduralSurfaceBundle::generate();
        assert_eq!(bundle.pilot_portrait.pixels, second.pilot_portrait.pixels);
        assert_eq!(bundle.paddle_chassis.pixels, second.paddle_chassis.pixels);
    }

    #[test]
    fn industrial_frame_pipes_and_pilot_badge_stay_outside_playfield_and_symmetric() {
        use crate::game::{GamePhase, IntegrityStatus};
        use crate::physics::{PlayfieldBounds, Rect};

        let pf = PlayfieldBounds::default_virtual();
        let area = pf.area;
        let frame = compute_industrial_frame_layout(&pf);

        // Metallic frame pillars and top lintel flank the playfield cleanly without encroaching inside.
        assert!((frame.left_pillar.right() - area.left()).abs() < 1e-4);
        assert!((frame.right_pillar.left() - area.right()).abs() < 1e-4);
        assert!((frame.top_lintel.bottom() - area.top()).abs() < 1e-4);
        assert!(frame.left_pillar.left() >= 0.0);
        assert!(frame.right_pillar.right() <= VIRTUAL_WIDTH);
        assert!(frame.top_lintel.top() >= 0.0);

        // Decorative pipes, elbows, flanges, hazard bands, and girders never intrude into playfield.area.
        let rects_overlap = |a: Rect, b: Rect| -> bool {
            a.left() < b.right() - 0.5
                && a.right() > b.left() + 0.5
                && a.top() < b.bottom() - 0.5
                && a.bottom() > b.top() + 0.5
        };

        assert!(!frame.pipe_runs.is_empty());
        assert!(!frame.pipe_elbows.is_empty());
        assert!(!frame.pipe_flanges.is_empty());
        assert!(!frame.ceiling_girders.is_empty());
        assert!(!frame.hazard_bands.is_empty());

        for run in &frame.pipe_runs {
            assert!(!rects_overlap(run.rect, area), "pipe run must stay outside playfield");
            assert!(run.rect.left() >= 0.0 && run.rect.right() <= VIRTUAL_WIDTH + 0.1);
            assert!(run.rect.top() >= 0.0 && run.rect.bottom() <= VIRTUAL_HEIGHT + 0.1);
        }
        for elbow in &frame.pipe_elbows {
            assert!(!rects_overlap(elbow.rect, area), "pipe elbow must stay outside playfield");
        }
        for band in &frame.hazard_bands {
            assert!(!rects_overlap(*band, area), "hazard band must stay outside playfield");
        }

        // Left and right glowing amber frame strips are symmetric around playfield center X.
        let [left_strip, right_strip] = frame.glow_strips;
        let center_x = area.center().x;
        let dl = (center_x - left_strip.core_rect.center().x).abs();
        let dr = (right_strip.core_rect.center().x - center_x).abs();
        assert!((dl - dr).abs() < 1e-3);
        assert!((left_strip.core_rect.y - right_strip.core_rect.y).abs() < 1e-3);
        assert!(left_strip.core_rect.right() <= area.left());
        assert!(right_strip.core_rect.left() >= area.right());

        // Pilot SYS // ACTIVE badge sits cleanly in the bottom-left margin and tracks state.
        let mut state = GameState::new();
        let hud_title = compute_hud_layout(&state);
        let badge = &hud_title.pilot_badge;
        assert_eq!(badge.status_text, "SYS // ACTIVE");
        assert!(badge.is_active);
        assert!(badge.box_rect.left() >= 0.0);
        assert!(badge.box_rect.right() <= frame.left_pillar.left());
        assert!(badge.box_rect.bottom() <= VIRTUAL_HEIGHT);
        assert!(!rects_overlap(badge.box_rect, area));
        assert!(badge.portrait_rect.bottom() <= badge.footer_rect.top());

        state.start_game();
        state.phase = GamePhase::Paused;
        assert_eq!(compute_hud_layout(&state).pilot_badge.status_text, "SYS // STANDBY");

        state.phase = GamePhase::GameOver;
        state.integrity = 0;
        let hud_over = compute_hud_layout(&state);
        assert_eq!(hud_over.pilot_badge.status_text, "SYS // OFFLINE");
        assert!(!hud_over.pilot_badge.is_active);
        assert_eq!(hud_over.pilot_badge.status, IntegrityStatus::Depleted);
    }

    #[test]
    fn glow_shader_sources_maintain_cross_platform_glsl_and_msl_contracts() {
        for glsl in [
            GLSL_VERTEX,
            GLSL_RADIAL_GLOW_FRAGMENT,
            GLSL_STRIP_GLOW_FRAGMENT,
            GLSL_HOLO_BADGE_FRAGMENT,
        ] {
            assert!(glsl.contains("#version 100"));
        }
        assert!(GLSL_VERTEX.contains("Projection * Model"));
        assert!(GLSL_RADIAL_GLOW_FRAGMENT.contains("u_params"));
        assert!(GLSL_STRIP_GLOW_FRAGMENT.contains("u_params"));
        assert!(GLSL_HOLO_BADGE_FRAGMENT.contains("u_tint"));
        assert!(GLSL_HOLO_BADGE_FRAGMENT.contains("Texture"));

        for msl in [MSL_RADIAL_GLOW, MSL_STRIP_GLOW, MSL_HOLO_BADGE] {
            assert!(msl.contains("vertexShader"));
            assert!(msl.contains("fragmentShader"));
            assert!(msl.contains("float4x4 Projection;"));
            assert!(msl.contains("float4x4 Model;"));
            assert!(msl.contains("float4 _Time;"));
        }
        assert!(MSL_RADIAL_GLOW.contains("u_params"));
        assert!(MSL_STRIP_GLOW.contains("u_params"));
        assert!(MSL_HOLO_BADGE.contains("u_tint"));
    }

    #[test]
    fn hud_audio_status_pill_fits_top_band_without_overlapping_progress_or_playfield() {
        let mut state = GameState::new();
        let hud_on = compute_hud_layout(&state);
        assert!(!hud_on.audio.muted);
        assert!(hud_on.audio.music_enabled);
        assert!(hud_on.audio.full_text.contains("AUDIO // ON [M]"));
        assert!(hud_on.audio.full_text.contains("BGM: ON [B]"));
        assert!(hud_on.audio.bounds.top() >= hud_on.header_divider_y);
        assert!(hud_on.audio.bounds.bottom() <= hud_on.top_band.bottom());
        assert!(hud_on.audio.bounds.bottom() <= state.playfield.top_wall().top());
        assert!(hud_on.audio.bounds.left() > hud_on.sector.track_rect.right() + 48.0);
        assert!(hud_on.audio.bounds.right() <= VIRTUAL_WIDTH);

        state.toggle_music();
        let hud_sfx = compute_hud_layout(&state);
        assert!(hud_sfx.audio.full_text.contains("SFX ONLY"));
        assert!(hud_sfx.audio.full_text.contains("BGM: OFF [B]"));

        state.toggle_mute();
        let hud_muted = compute_hud_layout(&state);
        assert!(hud_muted.audio.muted);
        assert_eq!(hud_muted.audio.full_text, "AUDIO // MUTED [M]");
    }
}
