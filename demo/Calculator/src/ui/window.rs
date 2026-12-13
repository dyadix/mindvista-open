//! Cross-platform window sizing, rounded chassis framing, title, and app icon configuration
//! for CALC-01 PRO.
//!
//! Mirrors the window and `ChassisFrame` configuration declared in `ui/app.slint`,
//! `ui/components/chassis_frame.slint`, and `ui/theme.slint`.

use slint::{ComponentHandle, LogicalSize};

use crate::theme::{
    APP_ICON_SIZE_PX, CHASSIS_BORDER_RADIUS_PX, CHASSIS_HEIGHT_PX, CHASSIS_PADDING_TOP_PX,
    CHASSIS_PADDING_X_PX, CHASSIS_WIDTH_PX, LABEL_TO_KEYPAD_SPACING_PX, LCD_HEIGHT_PX,
    LCD_TO_LABEL_SPACING_PX, LINUX_APP_ID, LINUX_ICON_NAME, MODEL_LABEL, MODEL_LABEL_ROW_HEIGHT_PX,
    WINDOW_FRAME_MARGIN_PX, WINDOW_HEIGHT_PX, WINDOW_TITLE, WINDOW_WIDTH_PX,
};
use crate::ui::MainWindow;

/// Canonical cross-platform desktop window configuration for CALC-01 PRO.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowConfig {
    /// Window title displayed in the OS title bar, taskbar, and window switcher.
    pub title: &'static str,
    /// Model identifier badge displayed on the calculator face.
    pub model_label: &'static str,
    /// XDG Application ID used on Linux Wayland (`app_id`) and X11 (`WM_CLASS`).
    pub xdg_app_id: &'static str,
    /// Freedesktop icon theme name (`calc01-pro`) used on Linux desktop environments.
    pub icon_name: &'static str,
    /// Fixed logical width of the desktop window (in logical px).
    pub width_px: f32,
    /// Fixed logical height of the desktop window (in logical px).
    pub height_px: f32,
    /// Logical width of the rounded calculator chassis inside the window.
    pub chassis_width_px: f32,
    /// Logical height of the rounded calculator chassis inside the window.
    pub chassis_height_px: f32,
    /// Outer dark backdrop framing margin surrounding the rounded chassis.
    pub frame_margin_px: f32,
    /// Outer corner radius of the rounded calculator chassis.
    pub chassis_border_radius_px: f32,
    /// Intrinsic square size of the embedded PNG application icon.
    pub icon_size_px: u32,
    /// Whether the window should be user-resizable (fixed aspect hardware calculator => `false`).
    pub resizable: bool,
}

/// Returns the default CALC-01 PRO cross-platform window configuration.
pub const fn default_window_config() -> WindowConfig {
    WindowConfig {
        title: WINDOW_TITLE,
        model_label: MODEL_LABEL,
        xdg_app_id: LINUX_APP_ID,
        icon_name: LINUX_ICON_NAME,
        width_px: WINDOW_WIDTH_PX,
        height_px: WINDOW_HEIGHT_PX,
        chassis_width_px: CHASSIS_WIDTH_PX,
        chassis_height_px: CHASSIS_HEIGHT_PX,
        frame_margin_px: WINDOW_FRAME_MARGIN_PX,
        chassis_border_radius_px: CHASSIS_BORDER_RADIUS_PX,
        icon_size_px: APP_ICON_SIZE_PX,
        resizable: false,
    }
}

/// Returns the logical `(x, y)` top-left origin of the 4×5 keypad inside the framed window.
pub const fn keypad_origin_px() -> (f32, f32) {
    let x = WINDOW_FRAME_MARGIN_PX + CHASSIS_PADDING_X_PX;
    let y = WINDOW_FRAME_MARGIN_PX
        + CHASSIS_PADDING_TOP_PX
        + LCD_HEIGHT_PX
        + LCD_TO_LABEL_SPACING_PX
        + MODEL_LABEL_ROW_HEIGHT_PX
        + LABEL_TO_KEYPAD_SPACING_PX;
    (x, y)
}

/// Applies the canonical cross-platform window title, model label, XDG application ID,
/// Linux Wayland toplevel icon hook, and logical size to a [`MainWindow`] instance.
///
/// The embedded PNG app icon (`assets/icons/calc01-pro.png`) is bound declaratively via
/// `MainWindow.window-icon` -> `Window.icon` in `ui/app.slint` (covering Windows, macOS,
/// and Linux X11 `_NET_WM_ICON`). On Linux, `slint::set_xdg_app_id` additionally binds
/// Wayland `app_id` / X11 `WM_CLASS` to `calc01-pro` for `.desktop` & icon-theme lookup,
/// and `install_wayland_toplevel_icon` publishes the embedded icon over
/// `xdg-toplevel-icon-v1` so Wayland compositors display it even before installation.
pub fn configure_window(window: &MainWindow, config: &WindowConfig) {
    let _ = slint::set_xdg_app_id(config.xdg_app_id);
    window.set_window_title(config.title.into());
    window.set_model_label(config.model_label.into());
    window
        .window()
        .set_size(LogicalSize::new(config.width_px, config.height_px));
    crate::ui::linux_icon::install_wayland_toplevel_icon(window, config.icon_name);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{
        APP_ICON_ICO_PATH, APP_ICON_PNG_PATH, APP_ICON_SVG_PATH, CHASSIS_BEZEL_INSET_PX,
        CHASSIS_GROOVE_RADIUS_PX, CHASSIS_GROOVE_WIDTH_PX, CHASSIS_INNER_RADIUS_PX,
        CHASSIS_OUTER_RIM_WIDTH_PX, CHASSIS_PADDING_BOTTOM_PX,
    };
    use std::fs;
    use std::path::Path;

    fn read_u16_le(data: &[u8], offset: usize) -> u16 {
        u16::from_le_bytes([data[offset], data[offset + 1]])
    }

    fn read_u32_be(data: &[u8], offset: usize) -> u32 {
        u32::from_be_bytes([
            data[offset],
            data[offset + 1],
            data[offset + 2],
            data[offset + 3],
        ])
    }

    #[test]
    fn default_window_config_has_expected_dimensions_aspect_ratio_and_concentric_radii() {
        let cfg = default_window_config();

        assert_eq!(cfg.title, "CALC-01 PRO");
        assert_eq!(cfg.model_label, "CALC-01 PRO");
        assert_eq!(cfg.xdg_app_id, LINUX_APP_ID);
        assert_eq!(cfg.icon_name, LINUX_ICON_NAME);
        assert!(!cfg.resizable);
        assert_eq!(cfg.icon_size_px, 256);

        assert!((cfg.chassis_width_px - 360.0).abs() < 0.01);
        assert!((cfg.chassis_height_px - 580.0).abs() < 0.01);
        assert!((cfg.frame_margin_px - 12.0).abs() < 0.01);
        assert!((cfg.width_px - 384.0).abs() < 0.01);
        assert!((cfg.height_px - 604.0).abs() < 0.01);

        // Chassis aspect ratio closely matches the hardware reference in UI.png (~0.620).
        let aspect = cfg.chassis_width_px / cfg.chassis_height_px;
        assert!(
            (aspect - 0.62).abs() < 0.01,
            "unexpected chassis aspect ratio {aspect:.4}"
        );

        // Layered rounded framing radii must remain strictly concentric and positive,
        // and the outer bezel must fit strictly inside chassis padding on all four edges.
        const {
            assert!(CHASSIS_BEZEL_INSET_PX == CHASSIS_OUTER_RIM_WIDTH_PX + CHASSIS_GROOVE_WIDTH_PX);
            assert!(CHASSIS_BORDER_RADIUS_PX > CHASSIS_GROOVE_RADIUS_PX);
            assert!(CHASSIS_GROOVE_RADIUS_PX > CHASSIS_INNER_RADIUS_PX);
            assert!(CHASSIS_INNER_RADIUS_PX > 0.0);
            assert!(CHASSIS_BEZEL_INSET_PX < CHASSIS_PADDING_X_PX);
            assert!(CHASSIS_BEZEL_INSET_PX < CHASSIS_PADDING_TOP_PX);
            assert!(CHASSIS_BEZEL_INSET_PX < CHASSIS_PADDING_BOTTOM_PX);
        }
    }

    #[test]
    fn bundled_png_ico_and_svg_app_icons_are_valid_cross_platform_assets() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));

        // 1. Validate 256x256 RGBA8 PNG icon embedded in Slint Window.icon.
        let png_bytes =
            fs::read(manifest_dir.join(APP_ICON_PNG_PATH)).expect("PNG app icon must exist");
        assert!(png_bytes.len() > 33, "PNG file unexpectedly small");
        assert_eq!(
            &png_bytes[0..8],
            b"\x89PNG\r\n\x1a\n",
            "invalid PNG file signature"
        );
        assert_eq!(&png_bytes[12..16], b"IHDR", "PNG missing IHDR chunk");
        let png_w = read_u32_be(&png_bytes, 16);
        let png_h = read_u32_be(&png_bytes, 20);
        let bit_depth = png_bytes[24];
        let color_type = png_bytes[25];
        assert_eq!(png_w, APP_ICON_SIZE_PX);
        assert_eq!(png_h, APP_ICON_SIZE_PX);
        assert_eq!(bit_depth, 8, "expected 8-bit PNG channels");
        assert_eq!(color_type, 6, "expected RGBA PNG with transparent corners");

        // 2. Validate multi-resolution Windows ICO icon (16, 32, 48, 256).
        let ico_bytes =
            fs::read(manifest_dir.join(APP_ICON_ICO_PATH)).expect("ICO app icon must exist");
        assert!(ico_bytes.len() > 6 + 4 * 16, "ICO file unexpectedly small");
        assert_eq!(read_u16_le(&ico_bytes, 0), 0, "ICO reserved header must be 0");
        assert_eq!(read_u16_le(&ico_bytes, 2), 1, "ICO type must be 1 (icon)");
        let icon_count = read_u16_le(&ico_bytes, 4) as usize;
        assert!(
            icon_count >= 4,
            "expected multi-resolution ICO with >= 4 sizes, found {icon_count}"
        );
        let mut sizes: Vec<u16> = Vec::with_capacity(icon_count);
        for i in 0..icon_count {
            let entry = 6 + i * 16;
            let w = if ico_bytes[entry] == 0 {
                256
            } else {
                u16::from(ico_bytes[entry])
            };
            let h = if ico_bytes[entry + 1] == 0 {
                256
            } else {
                u16::from(ico_bytes[entry + 1])
            };
            assert_eq!(w, h, "ICO entry {i} should be square");
            sizes.push(w);
        }
        for required_size in [16u16, 32, 48, 256] {
            assert!(
                sizes.contains(&required_size),
                "ICO missing {required_size}x{required_size} frame (found {sizes:?})"
            );
        }

        // 3. Validate scalable SVG icon asset for Linux desktop integration / tooling.
        let svg_text =
            fs::read_to_string(manifest_dir.join(APP_ICON_SVG_PATH)).expect("SVG icon must exist");
        assert!(svg_text.contains("<svg"));
        assert!(svg_text.contains("viewBox=\"0 0 256 256\""));
        assert!(svg_text.contains("#F57C1F"));
        assert!(svg_text.contains("#16B5C0"));
        assert!(svg_text.contains("#9EE7F5"));
    }

    #[test]
    fn slint_window_and_chassis_files_configure_framing_size_title_and_icon() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));

        let app_slint =
            fs::read_to_string(manifest_dir.join("ui/app.slint")).expect("ui/app.slint");
        assert!(app_slint.contains("ChassisFrame"));
        assert!(app_slint.contains("title: root.window-title;"));
        assert!(app_slint.contains("icon: root.window-icon;"));
        assert!(app_slint.contains("@image-url(\"../assets/icons/calc01-pro.png\")"));
        assert!(app_slint.contains("min-width: Theme.window-width;"));
        assert!(app_slint.contains("max-width: Theme.window-width;"));
        assert!(app_slint.contains("min-height: Theme.window-height;"));
        assert!(app_slint.contains("max-height: Theme.window-height;"));
        assert!(app_slint.contains("background: Theme.window-backdrop;"));

        let chassis_slint =
            fs::read_to_string(manifest_dir.join("ui/components/chassis_frame.slint"))
                .expect("ui/components/chassis_frame.slint");
        assert!(chassis_slint.contains("export component ChassisFrame"));
        assert!(chassis_slint.contains("Theme.chassis-border-radius"));
        assert!(chassis_slint.contains("Theme.chassis-border-inner"));
        assert!(chassis_slint.contains("Theme.chassis-drop-shadow"));
        assert!(chassis_slint.contains("clip: true;"));
    }
}
