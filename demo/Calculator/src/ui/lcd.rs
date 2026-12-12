//! Recessed dot-matrix LCD presentation adapter and overflow scaling model.
//!
//! Converts engine [`DisplayState`] snapshots into structured LCD token groups
//! (supporting muted operators, error highlighting, and automatic two-line
//! expression + result fallback) and mirrors the font-scaling calculations used
//! by `ui/components/lcd_display.slint`.

use crate::engine::{DisplayState, DisplayToken, DisplayTokenKind, join_tokens};
use crate::theme::{
    LCD_FIT_SAFETY_MARGIN, LCD_FONT_SIZE_EXPR_PX, LCD_FONT_SIZE_INLINE_MIN_PX, LCD_FONT_SIZE_LG_PX,
    LCD_FONT_SIZE_MD_PX, LCD_FONT_SIZE_MIN_PX, LCD_TOKEN_SPACING_RATIO,
};

/// Advance widths (in em units) matching the bundled `Calc01DotMatrix.ttf` font metrics.
const EM_ADVANCE_STANDARD: f32 = 0.644;
const EM_ADVANCE_COMMA: f32 = 0.308;
const EM_ADVANCE_DOT: f32 = 0.196;
const EM_ADVANCE_SPACE: f32 = 0.340;

/// Structured LCD presentation derived from an engine [`DisplayState`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LcdPresentation {
    /// Complete inline token stream (e.g., `[1,248, ×, 4, =, 4,992]`).
    pub tokens: Vec<DisplayToken>,
    /// Expression prefix tokens shown on the top line when overflow triggers stacked mode
    /// (e.g., `[1,248, ×, 4, =]` or `[1,248, ×]`). Empty when no separate expression exists.
    pub expression_tokens: Vec<DisplayToken>,
    /// Plain-text expression prefix corresponding to `expression_tokens` (used for width measurement).
    pub expression_text: String,
    /// Primary value or error string (e.g., `"4,992"` or `"Error"`).
    pub value_text: String,
    /// Full single-line text representation (used for accessibility and plain-text views).
    pub full_text: String,
    /// True when displaying an error state (`Error`, `Overflow`).
    pub is_error: bool,
}

impl LcdPresentation {
    /// Builds an [`LcdPresentation`] from a calculator engine [`DisplayState`].
    pub fn from_display_state(state: &DisplayState) -> Self {
        if state.tokens.is_empty() {
            let fallback = if state.value.is_empty() {
                "0".to_string()
            } else {
                state.value.clone()
            };
            return Self {
                tokens: vec![DisplayToken::number(fallback.clone())],
                expression_tokens: Vec::new(),
                expression_text: String::new(),
                value_text: fallback.clone(),
                full_text: fallback,
                is_error: false,
            };
        }

        let is_error = state
            .tokens
            .iter()
            .any(|token| token.kind == DisplayTokenKind::Error);

        // When an expression contains an operator followed by a trailing numeric operand
        // or evaluated result (e.g. `lhs × rhs` or `lhs × rhs = result`), separate the
        // prefix tokens so the LCD can fall back to a two-line expression + result layout
        // on extreme overflow without sacrificing legibility.
        let expression_tokens = if !is_error
            && state.tokens.len() >= 3
            && matches!(
                state.tokens.last().map(|t| t.kind),
                Some(DisplayTokenKind::Number)
            ) {
            state.tokens[..state.tokens.len() - 1].to_vec()
        } else {
            Vec::new()
        };

        let value_text = if state.value.is_empty() {
            state
                .tokens
                .last()
                .map(|t| t.text.clone())
                .unwrap_or_else(|| "0".to_string())
        } else {
            state.value.clone()
        };

        let full_text = if state.line.is_empty() {
            value_text.clone()
        } else {
            state.line.clone()
        };

        let expression_text = join_tokens(&expression_tokens);

        Self {
            tokens: state.tokens.clone(),
            expression_tokens,
            expression_text,
            value_text,
            full_text,
            is_error,
        }
    }
}

/// Computed overflow scaling metrics for a given LCD content width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LcdLayoutMetrics {
    /// Whether the display switched from single-line inline mode to two-line stacked mode.
    pub is_stacked: bool,
    /// Font size (px) used for single-line inline rendering.
    pub inline_font_size_px: f32,
    /// Font size (px) used for the top expression row in stacked mode.
    pub stacked_expression_font_size_px: f32,
    /// Font size (px) used for the bottom result/value row in stacked mode.
    pub stacked_value_font_size_px: f32,
    /// Effective primary font size (px) currently displayed.
    pub active_font_size_px: f32,
}

/// Returns the glyph advance width (in em units) for `ch` in `Calc01DotMatrix.ttf`.
pub fn glyph_advance_em(ch: char) -> f32 {
    match ch {
        ',' => EM_ADVANCE_COMMA,
        '.' => EM_ADVANCE_DOT,
        ' ' => EM_ADVANCE_SPACE,
        _ => EM_ADVANCE_STANDARD,
    }
}

/// Estimates the rendered pixel width of a plain string at `font_size_px`
/// using `Calc01DotMatrix.ttf` glyph advances.
pub fn estimate_text_width_px(text: &str, font_size_px: f32) -> f32 {
    let total_em: f32 = text.chars().map(glyph_advance_em).sum();
    total_em * font_size_px
}

/// Estimates the rendered pixel width of a token row with inter-token spacing
/// at `font_size_px`, matching `LcdDisplay`'s `HorizontalLayout` probes.
pub fn estimate_tokens_width_px(tokens: &[DisplayToken], font_size_px: f32) -> f32 {
    if tokens.is_empty() {
        return 0.0;
    }
    let text_width: f32 = tokens
        .iter()
        .map(|token| estimate_text_width_px(&token.text, font_size_px))
        .sum();
    let gaps = (tokens.len().saturating_sub(1)) as f32 * font_size_px * LCD_TOKEN_SPACING_RATIO;
    text_width + gaps
}

/// Mirrors `LcdDisplay.raw-fit-font-size` in `ui/components/lcd_display.slint`.
pub fn raw_fit_font_size_px(
    base_size_px: f32,
    measured_width_px: f32,
    available_width_px: f32,
) -> f32 {
    if measured_width_px <= 0.0 || available_width_px <= 0.0 {
        return base_size_px;
    }
    let target_width = available_width_px * LCD_FIT_SAFETY_MARGIN;
    if measured_width_px <= target_width {
        return base_size_px;
    }
    base_size_px * (target_width / measured_width_px)
}

/// Computes overflow scaling and single-line vs. stacked layout selection for `presentation`
/// inside an LCD viewport of width `available_width_px`.
pub fn compute_lcd_layout(
    presentation: &LcdPresentation,
    available_width_px: f32,
) -> LcdLayoutMetrics {
    let inline_width = estimate_tokens_width_px(&presentation.tokens, LCD_FONT_SIZE_LG_PX);
    let raw_inline = raw_fit_font_size_px(LCD_FONT_SIZE_LG_PX, inline_width, available_width_px);
    let inline_font_size_px = raw_inline.clamp(LCD_FONT_SIZE_MIN_PX, LCD_FONT_SIZE_LG_PX);

    let is_stacked = !presentation.expression_tokens.is_empty()
        && !presentation.is_error
        && raw_inline < LCD_FONT_SIZE_INLINE_MIN_PX;

    let expr_width =
        estimate_tokens_width_px(&presentation.expression_tokens, LCD_FONT_SIZE_EXPR_PX);
    let stacked_expression_font_size_px =
        raw_fit_font_size_px(LCD_FONT_SIZE_EXPR_PX, expr_width, available_width_px)
            .clamp(LCD_FONT_SIZE_MIN_PX, LCD_FONT_SIZE_EXPR_PX);

    let value_width = estimate_text_width_px(&presentation.value_text, LCD_FONT_SIZE_MD_PX);
    let stacked_value_font_size_px =
        raw_fit_font_size_px(LCD_FONT_SIZE_MD_PX, value_width, available_width_px)
            .clamp(LCD_FONT_SIZE_MIN_PX, LCD_FONT_SIZE_MD_PX);

    let active_font_size_px = if is_stacked {
        stacked_value_font_size_px
    } else {
        inline_font_size_px
    };

    LcdLayoutMetrics {
        is_stacked,
        inline_font_size_px,
        stacked_expression_font_size_px,
        stacked_value_font_size_px,
        active_font_size_px,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{CalculatorEngine, Operation};
    use crate::theme::{LCD_FONT_SIZE_LG_PX, LCD_PADDING_X_PX};

    /// Standard inner LCD viewport width for the 360px window (`360 - 40 chassis padding - 2 bezel - 32 LCD padding`).
    const DEFAULT_LCD_CONTENT_WIDTH_PX: f32 = 360.0 - 40.0 - 2.0 - 2.0 * LCD_PADDING_X_PX;

    fn enter_digits(engine: &mut CalculatorEngine, digits: &str) {
        for ch in digits.chars() {
            let d = ch.to_digit(10).expect("ASCII digit") as u8;
            engine.input_digit(d);
        }
    }

    #[test]
    fn presentation_maps_initial_and_single_number_states() {
        let engine = CalculatorEngine::new();
        let pres = LcdPresentation::from_display_state(engine.display());

        assert_eq!(pres.tokens, vec![DisplayToken::number("0")]);
        assert!(pres.expression_tokens.is_empty());
        assert_eq!(pres.value_text, "0");
        assert_eq!(pres.full_text, "0");
        assert!(!pres.is_error);

        let metrics = compute_lcd_layout(&pres, DEFAULT_LCD_CONTENT_WIDTH_PX);
        assert!(!metrics.is_stacked);
        assert_eq!(metrics.inline_font_size_px, LCD_FONT_SIZE_LG_PX);
        assert_eq!(metrics.active_font_size_px, LCD_FONT_SIZE_LG_PX);
    }

    #[test]
    fn presentation_marks_operators_muted_and_scales_reference_equation_inline() {
        let mut engine = CalculatorEngine::new();
        enter_digits(&mut engine, "1248");
        engine.input_operation(Operation::Multiply);

        let pending = LcdPresentation::from_display_state(engine.display());
        assert_eq!(
            pending.tokens,
            vec![DisplayToken::number("1,248"), DisplayToken::operator("×")]
        );
        assert!(pending.expression_tokens.is_empty());

        enter_digits(&mut engine, "4");
        let active = LcdPresentation::from_display_state(engine.display());
        assert_eq!(
            active.tokens,
            vec![
                DisplayToken::number("1,248"),
                DisplayToken::operator("×"),
                DisplayToken::number("4"),
            ]
        );
        assert_eq!(
            active.expression_tokens,
            vec![DisplayToken::number("1,248"), DisplayToken::operator("×")]
        );
        assert_eq!(active.value_text, "4");

        engine.evaluate().unwrap();
        let completed = LcdPresentation::from_display_state(engine.display());
        assert_eq!(completed.full_text, "1,248 × 4 = 4,992");
        assert_eq!(
            completed.tokens,
            vec![
                DisplayToken::number("1,248"),
                DisplayToken::operator("×"),
                DisplayToken::number("4"),
                DisplayToken::operator("="),
                DisplayToken::number("4,992"),
            ]
        );
        assert_eq!(
            completed.expression_tokens,
            vec![
                DisplayToken::number("1,248"),
                DisplayToken::operator("×"),
                DisplayToken::number("4"),
                DisplayToken::operator("="),
            ]
        );
        assert_eq!(completed.value_text, "4,992");
        assert!(!completed.is_error);

        // Reference equation scales smoothly on a single line without clipping.
        let metrics = compute_lcd_layout(&completed, DEFAULT_LCD_CONTENT_WIDTH_PX);
        assert!(!metrics.is_stacked);
        assert!(metrics.inline_font_size_px < LCD_FONT_SIZE_LG_PX);
        assert!(metrics.inline_font_size_px >= LCD_FONT_SIZE_INLINE_MIN_PX);
        let rendered_width =
            estimate_tokens_width_px(&completed.tokens, metrics.inline_font_size_px);
        assert!(
            rendered_width <= DEFAULT_LCD_CONTENT_WIDTH_PX,
            "scaled inline width {rendered_width} should fit inside {DEFAULT_LCD_CONTENT_WIDTH_PX}"
        );
    }

    #[test]
    fn extreme_expression_overflow_switches_to_stacked_two_line_layout() {
        let mut engine = CalculatorEngine::new();
        enter_digits(&mut engine, "123456789012");
        engine.input_operation(Operation::Multiply);
        enter_digits(&mut engine, "987654321");
        engine.evaluate().unwrap();

        let pres = LcdPresentation::from_display_state(engine.display());
        assert!(!pres.expression_tokens.is_empty());
        assert!(!pres.is_error);

        let metrics = compute_lcd_layout(&pres, DEFAULT_LCD_CONTENT_WIDTH_PX);
        assert!(
            metrics.is_stacked,
            "very long equation '{}' should stack into expression + result rows",
            pres.full_text
        );
        assert!(metrics.stacked_expression_font_size_px >= LCD_FONT_SIZE_MIN_PX);
        assert!(metrics.stacked_expression_font_size_px <= LCD_FONT_SIZE_EXPR_PX);
        assert!(metrics.stacked_value_font_size_px >= LCD_FONT_SIZE_MIN_PX);
        assert!(metrics.stacked_value_font_size_px <= LCD_FONT_SIZE_MD_PX);
        assert_eq!(
            metrics.active_font_size_px,
            metrics.stacked_value_font_size_px
        );
        // Stacked value should render larger and more legibly than forcing the whole equation inline.
        assert!(metrics.stacked_value_font_size_px > metrics.inline_font_size_px);
    }

    #[test]
    fn long_single_operand_scales_inline_without_stacking() {
        let mut engine = CalculatorEngine::new();
        enter_digits(&mut engine, "123456789012345");

        let pres = LcdPresentation::from_display_state(engine.display());
        assert_eq!(pres.full_text, "123,456,789,012,345");
        assert!(pres.expression_tokens.is_empty());

        let metrics = compute_lcd_layout(&pres, DEFAULT_LCD_CONTENT_WIDTH_PX);
        assert!(!metrics.is_stacked);
        assert!(metrics.inline_font_size_px < LCD_FONT_SIZE_LG_PX);
        assert!(metrics.inline_font_size_px >= LCD_FONT_SIZE_MIN_PX);
        let rendered_width =
            estimate_tokens_width_px(&pres.tokens, metrics.inline_font_size_px);
        assert!(rendered_width <= DEFAULT_LCD_CONTENT_WIDTH_PX);
    }

    #[test]
    fn error_state_sets_error_flag_and_stays_single_line() {
        let mut engine = CalculatorEngine::new();
        enter_digits(&mut engine, "10");
        engine.input_operation(Operation::Divide);
        enter_digits(&mut engine, "0");
        assert!(engine.evaluate().is_err());

        let pres = LcdPresentation::from_display_state(engine.display());
        assert!(pres.is_error);
        assert!(pres.expression_tokens.is_empty());
        assert_eq!(pres.tokens, vec![DisplayToken::error("Error")]);
        assert_eq!(pres.value_text, "Error");
        assert_eq!(pres.full_text, "Error");

        let metrics = compute_lcd_layout(&pres, DEFAULT_LCD_CONTENT_WIDTH_PX);
        assert!(!metrics.is_stacked);
        assert_eq!(metrics.inline_font_size_px, LCD_FONT_SIZE_LG_PX);
    }

    #[test]
    fn empty_display_state_falls_back_cleanly_to_zero() {
        let empty = DisplayState {
            expression: String::new(),
            value: String::new(),
            line: String::new(),
            tokens: Vec::new(),
        };
        let pres = LcdPresentation::from_display_state(&empty);
        assert_eq!(pres.tokens, vec![DisplayToken::number("0")]);
        assert_eq!(pres.value_text, "0");
        assert_eq!(pres.full_text, "0");
        assert!(!pres.is_error);
    }
}
