//! Slint UI integration module.
//!
//! Bridges the compiled `.slint` interface with the Rust `engine` and `theme` modules.

pub mod lcd;

use slint::{ModelRc, VecModel};

use crate::engine::{CalculatorEngine, DisplayState, DisplayToken, DisplayTokenKind};
use crate::theme::WINDOW_TITLE;
use crate::ui::lcd::LcdPresentation;

slint::include_modules!();

/// Converts an engine [`DisplayTokenKind`] into the Slint [`LcdTokenKind`] enum.
pub fn to_slint_token_kind(kind: DisplayTokenKind) -> LcdTokenKind {
    match kind {
        DisplayTokenKind::Number => LcdTokenKind::Number,
        DisplayTokenKind::Operator => LcdTokenKind::Operator,
        DisplayTokenKind::Error => LcdTokenKind::Error,
    }
}

/// Converts a slice of engine [`DisplayToken`]s into a Slint [`ModelRc<LcdToken>`].
pub fn to_slint_tokens(tokens: &[DisplayToken]) -> ModelRc<LcdToken> {
    let items: Vec<LcdToken> = tokens
        .iter()
        .map(|token| LcdToken {
            kind: to_slint_token_kind(token.kind),
            text: token.text.clone().into(),
        })
        .collect();
    ModelRc::new(VecModel::from(items))
}

/// Synchronizes the `MainWindow` recessed LCD display properties with an engine [`DisplayState`].
pub fn apply_display_state(window: &MainWindow, state: &DisplayState) {
    let presentation = LcdPresentation::from_display_state(state);
    window.set_lcd_tokens(to_slint_tokens(&presentation.tokens));
    window.set_lcd_expression_tokens(to_slint_tokens(&presentation.expression_tokens));
    window.set_lcd_expression_text(presentation.expression_text.into());
    window.set_lcd_value_text(presentation.value_text.into());
    window.set_display_text(presentation.full_text.into());
    window.set_lcd_is_error(presentation.is_error);
}

/// Initializes and runs the main calculator window.
pub fn run() -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    let engine = CalculatorEngine::new();

    window.set_window_title(WINDOW_TITLE.into());
    apply_display_state(&window, engine.display());

    window.run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Operation;
    use crate::theme::{LCD_FONT_SIZE_INLINE_MIN_PX, LCD_FONT_SIZE_LG_PX, LCD_FONT_SIZE_MIN_PX};
    use slint::Model;
    use slint::platform::{Platform, WindowAdapter};
    use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
    use std::rc::Rc;
    use std::sync::Once;

    struct HeadlessTestPlatform;

    impl Platform for HeadlessTestPlatform {
        fn create_window_adapter(
            &self,
        ) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
            let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
            window.set_size(slint::PhysicalSize::new(360, 540));
            Ok(window)
        }
    }

    fn init_headless_platform() {
        static INIT: Once = Once::new();
        INIT.call_once(|| {
            let _ = slint::platform::set_platform(Box::new(HeadlessTestPlatform));
        });
    }

    fn enter_digits(engine: &mut CalculatorEngine, digits: &str) {
        for ch in digits.chars() {
            let d = ch.to_digit(10).expect("ASCII digit") as u8;
            engine.input_digit(d);
        }
    }

    #[test]
    fn slint_lcd_display_updates_tokens_and_scales_on_overflow() {
        init_headless_platform();

        let window = MainWindow::new().expect("MainWindow should instantiate headlessly");
        let mut engine = CalculatorEngine::new();
        apply_display_state(&window, engine.display());

        // Initial "0" renders at full large LCD font size without stacking.
        assert_eq!(window.get_display_text().as_str(), "0");
        assert_eq!(window.get_lcd_value_text().as_str(), "0");
        assert!(!window.get_lcd_is_error());
        assert!(!window.get_lcd_is_stacked());
        assert_eq!(window.get_lcd_tokens().row_count(), 1);
        let initial_font = window.get_lcd_active_font_size();
        assert!(
            (initial_font - LCD_FONT_SIZE_LG_PX).abs() < 0.01,
            "expected initial LCD font size {LCD_FONT_SIZE_LG_PX}px, got {initial_font}px"
        );

        // Reference equation: 1,248 × 4 = 4,992.
        enter_digits(&mut engine, "1248");
        engine.input_operation(Operation::Multiply);
        enter_digits(&mut engine, "4");
        engine.evaluate().unwrap();
        apply_display_state(&window, engine.display());

        assert_eq!(window.get_display_text().as_str(), "1,248 × 4 = 4,992");
        assert_eq!(window.get_lcd_value_text().as_str(), "4,992");
        assert!(!window.get_lcd_is_error());
        assert!(!window.get_lcd_is_stacked());

        let tokens = window.get_lcd_tokens();
        assert_eq!(tokens.row_count(), 5);
        assert_eq!(tokens.row_data(0).unwrap().kind, LcdTokenKind::Number);
        assert_eq!(tokens.row_data(0).unwrap().text.as_str(), "1,248");
        assert_eq!(tokens.row_data(1).unwrap().kind, LcdTokenKind::Operator);
        assert_eq!(tokens.row_data(1).unwrap().text.as_str(), "×");
        assert_eq!(tokens.row_data(2).unwrap().kind, LcdTokenKind::Number);
        assert_eq!(tokens.row_data(2).unwrap().text.as_str(), "4");
        assert_eq!(tokens.row_data(3).unwrap().kind, LcdTokenKind::Operator);
        assert_eq!(tokens.row_data(3).unwrap().text.as_str(), "=");
        assert_eq!(tokens.row_data(4).unwrap().kind, LcdTokenKind::Number);
        assert_eq!(tokens.row_data(4).unwrap().text.as_str(), "4,992");

        let ref_font = window.get_lcd_active_font_size();
        assert!(
            ref_font < LCD_FONT_SIZE_LG_PX && ref_font >= LCD_FONT_SIZE_INLINE_MIN_PX,
            "reference equation should scale smoothly inline (got {ref_font}px)"
        );

        // Very long multiplication triggers two-line stacked expression + result layout.
        engine.all_clear();
        enter_digits(&mut engine, "123456789012");
        engine.input_operation(Operation::Multiply);
        enter_digits(&mut engine, "987654321");
        engine.evaluate().unwrap();
        apply_display_state(&window, engine.display());

        assert!(
            window.get_lcd_is_stacked(),
            "long equation '{}' should switch LCD to two-line stacked mode (inline font was {}px)",
            window.get_display_text(),
            window.get_lcd_inline_font_size()
        );
        assert_eq!(window.get_lcd_expression_tokens().row_count(), 4);
        assert!(window.get_lcd_stacked_value_font_size() >= LCD_FONT_SIZE_MIN_PX);
        assert!(window.get_lcd_stacked_expression_font_size() >= LCD_FONT_SIZE_MIN_PX);

        // Error state switches back to single-line error display.
        engine.all_clear();
        enter_digits(&mut engine, "8");
        engine.input_operation(Operation::Divide);
        enter_digits(&mut engine, "0");
        assert!(engine.evaluate().is_err());
        apply_display_state(&window, engine.display());

        assert!(window.get_lcd_is_error());
        assert!(!window.get_lcd_is_stacked());
        assert_eq!(window.get_display_text().as_str(), "Error");
        assert_eq!(
            window.get_lcd_tokens().row_data(0).unwrap().kind,
            LcdTokenKind::Error
        );
    }
}
