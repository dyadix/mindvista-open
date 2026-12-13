//! Visual theme definitions, bundled font metadata, and circular button state tokens
//! for CALC-01 PRO.
//!
//! These constants mirror the Slint design tokens in `ui/theme.slint` so Rust code and
//! automated tests can inspect and validate palette, font, and button state invariants.

/// Application model label displayed beneath the calculator LCD.
pub const MODEL_LABEL: &str = "CALC-01 PRO";

/// Application window title.
pub const WINDOW_TITLE: &str = "CALC-01 PRO";

/// Family name embedded inside the bundled dot-matrix TrueType font (`assets/fonts/Calc01DotMatrix.ttf`).
pub const LCD_FONT_FAMILY: &str = "Calc01 Dot Matrix";

/// Repository-relative path to the bundled dot-matrix TrueType font asset.
pub const LCD_FONT_ASSET_PATH: &str = "assets/fonts/Calc01DotMatrix.ttf";

/// Repository-relative path to the bundled cross-platform PNG app icon embedded in Slint.
pub const APP_ICON_PNG_PATH: &str = "assets/icons/calc01-pro.png";

/// Repository-relative path to the multi-resolution Windows `.ico` app icon asset.
pub const APP_ICON_ICO_PATH: &str = "assets/icons/calc01-pro.ico";

/// Repository-relative path to the scalable vector app icon asset.
pub const APP_ICON_SVG_PATH: &str = "assets/icons/calc01-pro.svg";

/// Intrinsic square pixel dimension of the bundled PNG app icon.
pub const APP_ICON_SIZE_PX: u32 = 256;

/// Freedesktop / XDG application identifier used on Linux Wayland (`xdg_toplevel.set_app_id`),
/// X11 (`WM_CLASS`), and `.desktop` entry matching (`calc01-pro.desktop`).
pub const LINUX_APP_ID: &str = "calc01-pro";

/// Freedesktop icon theme name installed under `icons/hicolor/*/apps/calc01-pro.{svg,png}`
/// and referenced by `assets/linux/calc01-pro.desktop`.
pub const LINUX_ICON_NAME: &str = "calc01-pro";

/// Repository-relative path to the Freedesktop `.desktop` entry for Linux integration.
pub const LINUX_DESKTOP_ENTRY_PATH: &str = "assets/linux/calc01-pro.desktop";

/// Hex color constants matching the CALC-01 PRO visual specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub window_backdrop: &'static str,
    pub chassis: &'static str,
    pub chassis_top: &'static str,
    pub chassis_bottom: &'static str,
    pub chassis_border_outer: &'static str,
    pub chassis_border_outer_top: &'static str,
    pub chassis_border_outer_bottom: &'static str,
    pub chassis_border_outer_edge: &'static str,
    pub chassis_border_inner: &'static str,
    pub chassis_inner_highlight: &'static str,
    pub chassis_drop_shadow: &'static str,
    pub model_label_color: &'static str,
    pub lcd_background: &'static str,
    pub lcd_background_top: &'static str,
    pub lcd_background_bottom: &'static str,
    pub lcd_border: &'static str,
    pub lcd_bevel_top: &'static str,
    pub lcd_bevel_bottom: &'static str,
    pub lcd_recess_shadow: &'static str,
    pub lcd_inner_highlight: &'static str,
    pub lcd_digits: &'static str,
    pub lcd_expression_digits: &'static str,
    pub lcd_operator: &'static str,
    pub lcd_error: &'static str,
    pub accent_orange: &'static str,
    pub operator_teal: &'static str,
    pub function_slate: &'static str,
    pub digit_surface: &'static str,
    pub digit_text: &'static str,
    pub light_text: &'static str,
}

/// Default CALC-01 PRO color palette.
pub const DEFAULT_PALETTE: Palette = Palette {
    window_backdrop: "#1B1D20",
    chassis: "#24272B",
    chassis_top: "#272B30",
    chassis_bottom: "#212428",
    chassis_border_outer: "#50565D",
    chassis_border_outer_top: "#5A6169",
    chassis_border_outer_bottom: "#444A51",
    chassis_border_outer_edge: "#68707A55",
    chassis_border_inner: "#1A1D20",
    chassis_inner_highlight: "#373D42",
    chassis_drop_shadow: "#00000080",
    model_label_color: "#8A929A",
    lcd_background: "#103542",
    lcd_background_top: "#143E4D",
    lcd_background_bottom: "#0D2D39",
    lcd_border: "#091D25",
    lcd_bevel_top: "#14171A",
    lcd_bevel_bottom: "#383D44",
    lcd_recess_shadow: "#051217B8",
    lcd_inner_highlight: "#1B4E5F",
    lcd_digits: "#9EE7F5",
    lcd_expression_digits: "#78C8DA",
    lcd_operator: "#4D8796",
    lcd_error: "#FF9F5A",
    accent_orange: "#F57C1F",
    operator_teal: "#16B5C0",
    function_slate: "#676F78",
    digit_surface: "#ECEEF0",
    digit_text: "#23272C",
    light_text: "#FFFFFF",
};

/// Visual role of a circular CALC-01 PRO button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ButtonVariant {
    /// Off-white circular buttons (`0`–`9`, `.`).
    Digit,
    /// Slate gray circular buttons (`±`, `%`, `C`).
    Function,
    /// Teal circular buttons (`÷`, `×`, `-`, `+`).
    Operator,
    /// Orange accent circular buttons (`AC`, `=`).
    Accent,
}

/// Interactive visual state of a circular calculator button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ButtonVisualState {
    Normal,
    Hover,
    Pressed,
}

/// Color specification for one interactive state of a circular button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonStateColors {
    pub background: &'static str,
    pub border: &'static str,
    pub foreground: &'static str,
    pub shadow: &'static str,
}

/// Complete state palette (`normal`, `hover`, `pressed`) for a circular button variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonVariantTheme {
    pub normal: ButtonStateColors,
    pub hover: ButtonStateColors,
    pub pressed: ButtonStateColors,
}

impl ButtonVariantTheme {
    /// Returns the colors corresponding to the requested interactive state.
    pub const fn for_state(&self, state: ButtonVisualState) -> ButtonStateColors {
        match state {
            ButtonVisualState::Normal => self.normal,
            ButtonVisualState::Hover => self.hover,
            ButtonVisualState::Pressed => self.pressed,
        }
    }
}

/// Tactile shadow and vertical press travel metrics for a button state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ButtonStateMetrics {
    pub shadow_blur_px: f32,
    pub shadow_offset_y_px: f32,
    pub press_offset_y_px: f32,
}

/// Recessed LCD geometry & dot-matrix overflow scaling metrics shared between Rust and Slint.
pub const LCD_HEIGHT_PX: f32 = 88.0;
pub const LCD_BORDER_RADIUS_PX: f32 = 10.0;
pub const LCD_PADDING_X_PX: f32 = 16.0;
pub const LCD_PADDING_Y_PX: f32 = 10.0;
pub const LCD_FONT_SIZE_LG_PX: f32 = 34.0;
pub const LCD_FONT_SIZE_MD_PX: f32 = 26.0;
pub const LCD_FONT_SIZE_SM_PX: f32 = 20.0;
pub const LCD_FONT_SIZE_INLINE_MIN_PX: f32 = 17.0;
pub const LCD_FONT_SIZE_EXPR_PX: f32 = 16.0;
pub const LCD_FONT_SIZE_MIN_PX: f32 = 12.0;
pub const LCD_TOKEN_SPACING_RATIO: f32 = 0.34;
pub const LCD_FIT_SAFETY_MARGIN: f32 = 0.98;

/// Circular button & 4x5 keypad layout geometry metrics shared between Rust and Slint.
pub const KEYPAD_COLUMNS: usize = 4;
pub const KEYPAD_ROWS: usize = 5;
pub const BUTTON_DIAMETER_PX: f32 = 64.0;
pub const BUTTON_SPACING_PX: f32 = 14.0;
pub const BUTTON_FONT_SIZE_PX: f32 = 24.0;
pub const BUTTON_FONT_SIZE_COMPACT_PX: f32 = 21.0;
pub const BUTTON_FONT_SIZE_OPERATOR_PX: f32 = 28.0;
pub const MODEL_LABEL_FONT_SIZE_PX: f32 = 11.0;
pub const MODEL_LABEL_LETTER_SPACING_PX: f32 = 0.8;
pub const MODEL_LABEL_ROW_HEIGHT_PX: f32 = 16.0;
pub const CHASSIS_PADDING_X_PX: f32 = 31.0;
pub const CHASSIS_PADDING_TOP_PX: f32 = 40.0;
pub const CHASSIS_PADDING_BOTTOM_PX: f32 = 36.0;
pub const LCD_TO_LABEL_SPACING_PX: f32 = 8.0;
pub const LABEL_TO_KEYPAD_SPACING_PX: f32 = 16.0;
pub const BUTTON_TRANSITION_MS: u32 = 90;

/// Cross-platform window & rounded chassis framing geometry metrics shared between Rust and Slint.
pub const WINDOW_FRAME_MARGIN_PX: f32 = 12.0;
pub const CHASSIS_OUTER_RIM_WIDTH_PX: f32 = 5.0;
pub const CHASSIS_GROOVE_WIDTH_PX: f32 = 2.0;
pub const CHASSIS_BEZEL_INSET_PX: f32 = CHASSIS_OUTER_RIM_WIDTH_PX + CHASSIS_GROOVE_WIDTH_PX;
pub const CHASSIS_INNER_BORDER_WIDTH_PX: f32 = 1.0;
pub const CHASSIS_BORDER_RADIUS_PX: f32 = 28.0;
pub const CHASSIS_GROOVE_RADIUS_PX: f32 = CHASSIS_BORDER_RADIUS_PX - CHASSIS_OUTER_RIM_WIDTH_PX;
pub const CHASSIS_INNER_RADIUS_PX: f32 = CHASSIS_GROOVE_RADIUS_PX - CHASSIS_GROOVE_WIDTH_PX;
pub const CHASSIS_DROP_SHADOW_BLUR_PX: f32 = 16.0;
pub const CHASSIS_DROP_SHADOW_Y_PX: f32 = 5.0;
pub const CHASSIS_WIDTH_PX: f32 = KEYPAD_COLUMNS as f32 * BUTTON_DIAMETER_PX
    + (KEYPAD_COLUMNS - 1) as f32 * BUTTON_SPACING_PX
    + 2.0 * CHASSIS_PADDING_X_PX;
pub const CHASSIS_HEIGHT_PX: f32 = CHASSIS_PADDING_TOP_PX
    + LCD_HEIGHT_PX
    + LCD_TO_LABEL_SPACING_PX
    + MODEL_LABEL_ROW_HEIGHT_PX
    + LABEL_TO_KEYPAD_SPACING_PX
    + KEYPAD_ROWS as f32 * BUTTON_DIAMETER_PX
    + (KEYPAD_ROWS - 1) as f32 * BUTTON_SPACING_PX
    + CHASSIS_PADDING_BOTTOM_PX;
pub const WINDOW_WIDTH_PX: f32 = CHASSIS_WIDTH_PX + 2.0 * WINDOW_FRAME_MARGIN_PX;
pub const WINDOW_HEIGHT_PX: f32 = CHASSIS_HEIGHT_PX + 2.0 * WINDOW_FRAME_MARGIN_PX;

/// Returns tactile elevation/offset metrics for a given button visual state.
pub const fn button_state_metrics(state: ButtonVisualState) -> ButtonStateMetrics {
    match state {
        ButtonVisualState::Normal => ButtonStateMetrics {
            shadow_blur_px: 6.0,
            shadow_offset_y_px: 3.0,
            press_offset_y_px: 0.0,
        },
        ButtonVisualState::Hover => ButtonStateMetrics {
            shadow_blur_px: 8.0,
            shadow_offset_y_px: 4.0,
            press_offset_y_px: 0.0,
        },
        ButtonVisualState::Pressed => ButtonStateMetrics {
            shadow_blur_px: 2.0,
            shadow_offset_y_px: 1.0,
            press_offset_y_px: 1.5,
        },
    }
}

/// Off-white digit button states (`0`–`9`, `.`).
pub const DIGIT_BUTTON_THEME: ButtonVariantTheme = ButtonVariantTheme {
    normal: ButtonStateColors {
        background: "#ECEEF0",
        border: "#FFFFFF66",
        foreground: "#23272C",
        shadow: "#00000059",
    },
    hover: ButtonStateColors {
        background: "#F6F7F9",
        border: "#FFFFFFA6",
        foreground: "#1A1D21",
        shadow: "#0000006E",
    },
    pressed: ButtonStateColors {
        background: "#D3D7DC",
        border: "#B4BBC366",
        foreground: "#1A1D21",
        shadow: "#00000033",
    },
};

/// Slate function button states (`±`, `%`, `C`).
pub const FUNCTION_BUTTON_THEME: ButtonVariantTheme = ButtonVariantTheme {
    normal: ButtonStateColors {
        background: "#676F78",
        border: "#9099A366",
        foreground: "#FFFFFF",
        shadow: "#00000059",
    },
    hover: ButtonStateColors {
        background: "#77808A",
        border: "#A5AEB88C",
        foreground: "#FFFFFF",
        shadow: "#0000006E",
    },
    pressed: ButtonStateColors {
        background: "#545B63",
        border: "#464C5380",
        foreground: "#E6E9EC",
        shadow: "#00000033",
    },
};

/// Teal arithmetic operator button states (`÷`, `×`, `-`, `+`).
pub const OPERATOR_BUTTON_THEME: ButtonVariantTheme = ButtonVariantTheme {
    normal: ButtonStateColors {
        background: "#16B5C0",
        border: "#63DCE566",
        foreground: "#FFFFFF",
        shadow: "#00000059",
    },
    hover: ButtonStateColors {
        background: "#1ECAD6",
        border: "#85E8EF99",
        foreground: "#FFFFFF",
        shadow: "#0000006E",
    },
    pressed: ButtonStateColors {
        background: "#10939C",
        border: "#0D777F80",
        foreground: "#E8FAFB",
        shadow: "#00000033",
    },
};

/// Orange accent button states (`AC`, `=`).
pub const ACCENT_BUTTON_THEME: ButtonVariantTheme = ButtonVariantTheme {
    normal: ButtonStateColors {
        background: "#F57C1F",
        border: "#FFAF6E66",
        foreground: "#FFFFFF",
        shadow: "#00000059",
    },
    hover: ButtonStateColors {
        background: "#FF8E36",
        border: "#FFC28F99",
        foreground: "#FFFFFF",
        shadow: "#0000006E",
    },
    pressed: ButtonStateColors {
        background: "#D46412",
        border: "#A84E0D80",
        foreground: "#FFF1E6",
        shadow: "#00000033",
    },
};

/// Resolves the state color theme for the given circular button variant.
pub const fn button_theme(variant: ButtonVariant) -> &'static ButtonVariantTheme {
    match variant {
        ButtonVariant::Digit => &DIGIT_BUTTON_THEME,
        ButtonVariant::Function => &FUNCTION_BUTTON_THEME,
        ButtonVariant::Operator => &OPERATOR_BUTTON_THEME,
        ButtonVariant::Accent => &ACCENT_BUTTON_THEME,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::fs;
    use std::path::Path;

    const ALL_VARIANTS: [ButtonVariant; 4] = [
        ButtonVariant::Digit,
        ButtonVariant::Function,
        ButtonVariant::Operator,
        ButtonVariant::Accent,
    ];

    const ALL_STATES: [ButtonVisualState; 3] = [
        ButtonVisualState::Normal,
        ButtonVisualState::Hover,
        ButtonVisualState::Pressed,
    ];

    fn parse_hex_rgb(hex: &str) -> (u8, u8, u8) {
        assert!(hex.starts_with('#'), "color must start with '#': {hex}");
        let digits = &hex[1..];
        assert!(
            digits.len() == 6 || digits.len() == 8,
            "color must be #RRGGBB or #RRGGBBAA: {hex}"
        );
        assert!(
            digits.bytes().all(|b| b.is_ascii_hexdigit()),
            "color contains non-hex characters: {hex}"
        );
        let r = u8::from_str_radix(&digits[0..2], 16).unwrap();
        let g = u8::from_str_radix(&digits[2..4], 16).unwrap();
        let b = u8::from_str_radix(&digits[4..6], 16).unwrap();
        (r, g, b)
    }

    fn luminance(hex: &str) -> f64 {
        let (r, g, b) = parse_hex_rgb(hex);
        0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b)
    }

    fn read_u16_be(data: &[u8], offset: usize) -> u16 {
        u16::from_be_bytes([data[offset], data[offset + 1]])
    }

    fn read_u32_be(data: &[u8], offset: usize) -> u32 {
        u32::from_be_bytes([
            data[offset],
            data[offset + 1],
            data[offset + 2],
            data[offset + 3],
        ])
    }

    fn cmap_format4_contains(cmap: &[u8], codepoint: u16) -> bool {
        let num_tables = read_u16_be(cmap, 2) as usize;
        let mut subtable_offset = None;
        for i in 0..num_tables {
            let rec = 4 + i * 8;
            let platform_id = read_u16_be(cmap, rec);
            let encoding_id = read_u16_be(cmap, rec + 2);
            if (platform_id == 3 && encoding_id == 1) || (platform_id == 0 && encoding_id == 3) {
                subtable_offset = Some(read_u32_be(cmap, rec + 4) as usize);
                break;
            }
        }
        let sub = &cmap[subtable_offset.expect("Unicode BMP cmap subtable missing")..];
        assert_eq!(read_u16_be(sub, 0), 4, "expected cmap format 4");
        let seg_count = (read_u16_be(sub, 6) / 2) as usize;
        let end_codes_off = 14;
        let start_codes_off = end_codes_off + seg_count * 2 + 2;
        let id_delta_off = start_codes_off + seg_count * 2;
        let id_range_off = id_delta_off + seg_count * 2;

        for seg in 0..seg_count {
            let end_code = read_u16_be(sub, end_codes_off + seg * 2);
            let start_code = read_u16_be(sub, start_codes_off + seg * 2);
            if codepoint >= start_code && codepoint <= end_code {
                let range_offset = read_u16_be(sub, id_range_off + seg * 2);
                assert_eq!(range_offset, 0);
                let delta = read_u16_be(sub, id_delta_off + seg * 2);
                let gid = codepoint.wrapping_add(delta);
                return gid != 0;
            }
        }
        false
    }

    #[test]
    fn palette_hex_colors_are_valid_and_aligned_with_button_normal_states() {
        for hex in [
            DEFAULT_PALETTE.window_backdrop,
            DEFAULT_PALETTE.chassis,
            DEFAULT_PALETTE.chassis_top,
            DEFAULT_PALETTE.chassis_bottom,
            DEFAULT_PALETTE.chassis_border_outer,
            DEFAULT_PALETTE.chassis_border_outer_top,
            DEFAULT_PALETTE.chassis_border_outer_bottom,
            DEFAULT_PALETTE.chassis_border_outer_edge,
            DEFAULT_PALETTE.chassis_border_inner,
            DEFAULT_PALETTE.chassis_inner_highlight,
            DEFAULT_PALETTE.chassis_drop_shadow,
            DEFAULT_PALETTE.model_label_color,
            DEFAULT_PALETTE.lcd_background,
            DEFAULT_PALETTE.lcd_background_top,
            DEFAULT_PALETTE.lcd_background_bottom,
            DEFAULT_PALETTE.lcd_border,
            DEFAULT_PALETTE.lcd_bevel_top,
            DEFAULT_PALETTE.lcd_bevel_bottom,
            DEFAULT_PALETTE.lcd_recess_shadow,
            DEFAULT_PALETTE.lcd_inner_highlight,
            DEFAULT_PALETTE.lcd_digits,
            DEFAULT_PALETTE.lcd_expression_digits,
            DEFAULT_PALETTE.lcd_operator,
            DEFAULT_PALETTE.lcd_error,
            DEFAULT_PALETTE.accent_orange,
            DEFAULT_PALETTE.operator_teal,
            DEFAULT_PALETTE.function_slate,
            DEFAULT_PALETTE.digit_surface,
            DEFAULT_PALETTE.digit_text,
            DEFAULT_PALETTE.light_text,
        ] {
            let _ = parse_hex_rgb(hex);
        }

        assert_eq!(
            button_theme(ButtonVariant::Digit).normal.background,
            DEFAULT_PALETTE.digit_surface
        );
        assert_eq!(
            button_theme(ButtonVariant::Function).normal.background,
            DEFAULT_PALETTE.function_slate
        );
        assert_eq!(
            button_theme(ButtonVariant::Operator).normal.background,
            DEFAULT_PALETTE.operator_teal
        );
        assert_eq!(
            button_theme(ButtonVariant::Accent).normal.background,
            DEFAULT_PALETTE.accent_orange
        );

        // Muted operators should be noticeably dimmer than active cyan LCD digits,
        // with secondary expression digits sitting cleanly in between.
        assert!(luminance(DEFAULT_PALETTE.lcd_operator) < luminance(DEFAULT_PALETTE.lcd_expression_digits));
        assert!(luminance(DEFAULT_PALETTE.lcd_expression_digits) < luminance(DEFAULT_PALETTE.lcd_digits));
    }

    #[test]
    fn circular_button_states_have_distinct_hover_and_pressed_feedback() {
        for variant in ALL_VARIANTS {
            let theme = button_theme(variant);
            for state in ALL_STATES {
                let colors = theme.for_state(state);
                let _ = parse_hex_rgb(colors.background);
                let _ = parse_hex_rgb(colors.border);
                let _ = parse_hex_rgb(colors.foreground);
                let _ = parse_hex_rgb(colors.shadow);
            }

            assert_ne!(theme.normal.background, theme.hover.background);
            assert_ne!(theme.normal.background, theme.pressed.background);
            assert_ne!(theme.hover.background, theme.pressed.background);

            // Hover brightens the button surface; pressed darkens it for tactile feedback.
            assert!(
                luminance(theme.hover.background) > luminance(theme.normal.background),
                "{variant:?} hover should be brighter than normal"
            );
            assert!(
                luminance(theme.pressed.background) < luminance(theme.normal.background),
                "{variant:?} pressed should be darker than normal"
            );
        }

        let normal = button_state_metrics(ButtonVisualState::Normal);
        let hover = button_state_metrics(ButtonVisualState::Hover);
        let pressed = button_state_metrics(ButtonVisualState::Pressed);

        assert!(hover.shadow_blur_px > normal.shadow_blur_px);
        assert!(normal.shadow_blur_px > pressed.shadow_blur_px);
        assert!(hover.shadow_offset_y_px >= normal.shadow_offset_y_px);
        assert!(normal.shadow_offset_y_px > pressed.shadow_offset_y_px);
        assert_eq!(normal.press_offset_y_px, 0.0);
        assert_eq!(hover.press_offset_y_px, 0.0);
        assert!(pressed.press_offset_y_px > 0.0);
    }

    #[test]
    fn bundled_dot_matrix_font_is_valid_truetype_with_required_glyphs() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let font_path = manifest_dir.join(LCD_FONT_ASSET_PATH);
        let bytes = fs::read(&font_path).expect("bundled dot-matrix TTF font must exist");

        assert!(bytes.len() > 1024, "font binary unexpectedly small");
        assert_eq!(
            read_u32_be(&bytes, 0),
            0x0001_0000,
            "expected TrueType SFNT signature"
        );

        // Verify whole-font SFNT checksum equals 0xB1B0AFBA.
        let mut total_sum = 0u32;
        for chunk in bytes.chunks(4) {
            let mut buf = [0u8; 4];
            buf[..chunk.len()].copy_from_slice(chunk);
            total_sum = total_sum.wrapping_add(u32::from_be_bytes(buf));
        }
        assert_eq!(
            total_sum, 0xB1B0_AFBA,
            "TrueType file checksum adjustment must match OpenType magic sum"
        );

        let num_tables = read_u16_be(&bytes, 4) as usize;
        let mut tables: HashMap<[u8; 4], (usize, usize)> = HashMap::new();
        for i in 0..num_tables {
            let entry = 12 + i * 16;
            let tag: [u8; 4] = bytes[entry..entry + 4].try_into().unwrap();
            let offset = read_u32_be(&bytes, entry + 8) as usize;
            let length = read_u32_be(&bytes, entry + 12) as usize;
            assert!(offset + length <= bytes.len());
            tables.insert(tag, (offset, length));
        }

        for required in [
            *b"OS/2", *b"cmap", *b"glyf", *b"head", *b"hhea", *b"hmtx", *b"loca", *b"maxp",
            *b"name", *b"post",
        ] {
            assert!(
                tables.contains_key(&required),
                "missing required TrueType table {:?}",
                std::str::from_utf8(&required)
            );
        }

        // Verify head table magic number.
        let (head_off, _) = tables[b"head"];
        assert_eq!(read_u32_be(&bytes, head_off + 12), 0x5F0F_3CF5);

        // Verify font family name is embedded inside the `name` table.
        let (name_off, name_len) = tables[b"name"];
        let name_bytes = &bytes[name_off..name_off + name_len];
        assert!(
            name_bytes
                .windows(LCD_FONT_FAMILY.len())
                .any(|w| w == LCD_FONT_FAMILY.as_bytes()),
            "expected font family '{LCD_FONT_FAMILY}' in TrueType name table"
        );

        // Verify every character needed by CALC-01 PRO LCD display is mapped in cmap.
        let (cmap_off, cmap_len) = tables[b"cmap"];
        let cmap_bytes = &bytes[cmap_off..cmap_off + cmap_len];
        for ch in "0123456789, .+-−×÷=%±ErrorOverflowCALC-01 PRO".chars() {
            assert!(
                cmap_format4_contains(cmap_bytes, ch as u16),
                "missing glyph for character {:?} (U+{:04X}) in bundled dot-matrix font",
                ch,
                ch as u32
            );
        }
    }

    #[test]
    fn slint_theme_and_button_files_reference_bundled_font_and_states() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let theme_slint =
            fs::read_to_string(manifest_dir.join("ui/theme.slint")).expect("ui/theme.slint");
        assert!(theme_slint.contains("Calc01DotMatrix.ttf"));
        assert!(theme_slint.contains(LCD_FONT_FAMILY));

        let button_slint = fs::read_to_string(manifest_dir.join("ui/components/calc_button.slint"))
            .expect("ui/components/calc_button.slint");
        assert!(button_slint.contains("pressed when"));
        assert!(button_slint.contains("hover when"));

        let lcd_slint = fs::read_to_string(manifest_dir.join("ui/components/lcd_display.slint"))
            .expect("ui/components/lcd_display.slint");
        assert!(lcd_slint.contains("Theme.lcd-font-family"));
        assert!(lcd_slint.contains("Theme.lcd-token-color"));
        assert!(lcd_slint.contains("Theme.lcd-recess-shadow"));
        assert!(lcd_slint.contains("raw-fit-font-size"));

        let keypad_slint = fs::read_to_string(manifest_dir.join("ui/components/keypad.slint"))
            .expect("ui/components/keypad.slint");
        assert!(keypad_slint.contains("KeypadGrid"));
        assert!(keypad_slint.contains("Theme.keypad-width"));
        assert!(keypad_slint.contains("Theme.keypad-height"));
        assert!(keypad_slint.contains("key-pressed"));
    }
}
