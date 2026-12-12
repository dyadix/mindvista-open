//! Visual theme definitions and design tokens for CALC-01 PRO.
//!
//! Color palette, typography, and component sizing constants are organized here
//! alongside the corresponding Slint theme tokens in `ui/theme.slint`.

/// Application model label displayed beneath the calculator LCD.
pub const MODEL_LABEL: &str = "CALC-01 PRO";

/// Application window title.
pub const WINDOW_TITLE: &str = "CALC-01 PRO";

/// Hex color constants matching the CALC-01 PRO visual specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub chassis: &'static str,
    pub lcd_background: &'static str,
    pub lcd_digits: &'static str,
    pub accent_orange: &'static str,
    pub operator_teal: &'static str,
    pub function_slate: &'static str,
    pub digit_surface: &'static str,
}

/// Default CALC-01 PRO color palette.
pub const DEFAULT_PALETTE: Palette = Palette {
    chassis: "#24272B",
    lcd_background: "#103542",
    lcd_digits: "#9EE7F5",
    accent_orange: "#F57C1F",
    operator_teal: "#16B5C0",
    function_slate: "#676F78",
    digit_surface: "#ECEEF0",
};
