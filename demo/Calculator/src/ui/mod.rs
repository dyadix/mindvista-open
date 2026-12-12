//! Slint UI integration module.
//!
//! Bridges the compiled `.slint` interface with the Rust `engine` and `theme` modules.

pub mod keypad;
pub mod lcd;

use slint::{ModelRc, VecModel};

use crate::engine::{CalculatorEngine, DisplayState, DisplayToken, DisplayTokenKind};
use crate::theme::{MODEL_LABEL, WINDOW_TITLE};
use crate::ui::keypad::KeypadKey;
use crate::ui::lcd::LcdPresentation;

slint::include_modules!();

/// Converts a Slint [`CalcKey`] event value into a Rust [`KeypadKey`].
pub fn from_slint_key(key: CalcKey) -> Option<KeypadKey> {
    match key {
        CalcKey::None => None,
        CalcKey::AllClear => Some(KeypadKey::AllClear),
        CalcKey::ToggleSign => Some(KeypadKey::ToggleSign),
        CalcKey::Percent => Some(KeypadKey::Percent),
        CalcKey::Divide => Some(KeypadKey::Divide),
        CalcKey::Digit7 => Some(KeypadKey::Digit7),
        CalcKey::Digit8 => Some(KeypadKey::Digit8),
        CalcKey::Digit9 => Some(KeypadKey::Digit9),
        CalcKey::Multiply => Some(KeypadKey::Multiply),
        CalcKey::Digit4 => Some(KeypadKey::Digit4),
        CalcKey::Digit5 => Some(KeypadKey::Digit5),
        CalcKey::Digit6 => Some(KeypadKey::Digit6),
        CalcKey::Subtract => Some(KeypadKey::Subtract),
        CalcKey::Digit1 => Some(KeypadKey::Digit1),
        CalcKey::Digit2 => Some(KeypadKey::Digit2),
        CalcKey::Digit3 => Some(KeypadKey::Digit3),
        CalcKey::Add => Some(KeypadKey::Add),
        CalcKey::Digit0 => Some(KeypadKey::Digit0),
        CalcKey::Decimal => Some(KeypadKey::Decimal),
        CalcKey::ClearEntry => Some(KeypadKey::ClearEntry),
        CalcKey::Equals => Some(KeypadKey::Equals),
    }
}

/// Converts a Rust [`KeypadKey`] into the Slint [`CalcKey`] enum.
pub fn to_slint_key(key: KeypadKey) -> CalcKey {
    match key {
        KeypadKey::AllClear => CalcKey::AllClear,
        KeypadKey::ToggleSign => CalcKey::ToggleSign,
        KeypadKey::Percent => CalcKey::Percent,
        KeypadKey::Divide => CalcKey::Divide,
        KeypadKey::Digit7 => CalcKey::Digit7,
        KeypadKey::Digit8 => CalcKey::Digit8,
        KeypadKey::Digit9 => CalcKey::Digit9,
        KeypadKey::Multiply => CalcKey::Multiply,
        KeypadKey::Digit4 => CalcKey::Digit4,
        KeypadKey::Digit5 => CalcKey::Digit5,
        KeypadKey::Digit6 => CalcKey::Digit6,
        KeypadKey::Subtract => CalcKey::Subtract,
        KeypadKey::Digit1 => CalcKey::Digit1,
        KeypadKey::Digit2 => CalcKey::Digit2,
        KeypadKey::Digit3 => CalcKey::Digit3,
        KeypadKey::Add => CalcKey::Add,
        KeypadKey::Digit0 => CalcKey::Digit0,
        KeypadKey::Decimal => CalcKey::Decimal,
        KeypadKey::ClearEntry => CalcKey::ClearEntry,
        KeypadKey::Equals => CalcKey::Equals,
    }
}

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
    window.set_model_label(MODEL_LABEL.into());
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
            window.set_size(slint::PhysicalSize::new(360, 580));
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

    #[test]
    fn slint_4x5_keypad_grid_and_model_label_layout_and_key_callbacks() {
        use crate::ui::keypad::{
            KEYPAD_BUTTON_COUNT, all_buttons, keypad_grid_height_px, keypad_grid_width_px,
        };
        use std::cell::RefCell;

        init_headless_platform();

        let window = MainWindow::new().expect("MainWindow should instantiate headlessly");

        // Verify CALC-01 PRO badge and 4x5 keypad geometry.
        assert_eq!(window.get_model_label().as_str(), MODEL_LABEL);
        assert_eq!(window.get_keypad_columns(), 4);
        assert_eq!(window.get_keypad_rows(), 5);
        assert_eq!(window.get_keypad_button_count(), KEYPAD_BUTTON_COUNT as i32);
        assert!(
            (window.get_keypad_width() - keypad_grid_width_px()).abs() < 0.01,
            "expected keypad width {}px, got {}px",
            keypad_grid_width_px(),
            window.get_keypad_width()
        );
        assert!(
            (window.get_keypad_height() - keypad_grid_height_px()).abs() < 0.01,
            "expected keypad height {}px, got {}px",
            keypad_grid_height_px(),
            window.get_keypad_height()
        );
        assert!(
            (window.get_lcd_width() - window.get_keypad_width()).abs() < 0.01,
            "LCD width ({}px) should align flush with 4x5 keypad width ({}px)",
            window.get_lcd_width(),
            window.get_keypad_width()
        );

        // Verify CalcKey <-> KeypadKey conversion and key-pressed callback delivery.
        assert_eq!(from_slint_key(CalcKey::None), None);

        let received = Rc::new(RefCell::new(Vec::new()));
        let received_clone = Rc::clone(&received);
        window.on_key_pressed(move |key| {
            received_clone.borrow_mut().push(key);
        });

        for spec in all_buttons() {
            let slint_key = to_slint_key(spec.key);
            assert_eq!(from_slint_key(slint_key), Some(spec.key));
            window.set_active_keyboard_key(slint_key);
            assert_eq!(window.get_active_keyboard_key(), slint_key);
            window.invoke_key_pressed(slint_key);
        }
        window.set_active_keyboard_key(CalcKey::None);
        assert_eq!(window.get_active_keyboard_key(), CalcKey::None);

        assert_eq!(received.borrow().len(), KEYPAD_BUTTON_COUNT);
        assert_eq!(received.borrow()[0], CalcKey::AllClear);
        assert_eq!(received.borrow()[19], CalcKey::Equals);

        // Verify real pointer hit-testing across every cell of the rendered 4x5 button grid.
        use crate::theme::{
            BUTTON_DIAMETER_PX, BUTTON_SPACING_PX, CHASSIS_PADDING_TOP_PX, CHASSIS_PADDING_X_PX,
            LABEL_TO_KEYPAD_SPACING_PX, LCD_HEIGHT_PX, LCD_TO_LABEL_SPACING_PX,
            MODEL_LABEL_ROW_HEIGHT_PX,
        };
        use slint::platform::{PointerEventButton, WindowEvent};
        use slint::{ComponentHandle, LogicalPosition};

        received.borrow_mut().clear();
        window.show().expect("headless window show should succeed");

        let keypad_origin_x = CHASSIS_PADDING_X_PX;
        let keypad_origin_y = CHASSIS_PADDING_TOP_PX
            + LCD_HEIGHT_PX
            + LCD_TO_LABEL_SPACING_PX
            + MODEL_LABEL_ROW_HEIGHT_PX
            + LABEL_TO_KEYPAD_SPACING_PX;
        let cell_pitch = BUTTON_DIAMETER_PX + BUTTON_SPACING_PX;

        for spec in all_buttons() {
            let cx = keypad_origin_x + spec.col as f32 * cell_pitch + BUTTON_DIAMETER_PX / 2.0;
            let cy = keypad_origin_y + spec.row as f32 * cell_pitch + BUTTON_DIAMETER_PX / 2.0;
            let pos = LogicalPosition::new(cx, cy);
            window.window().dispatch_event(WindowEvent::PointerMoved { position: pos });
            window.window().dispatch_event(WindowEvent::PointerPressed {
                position: pos,
                button: PointerEventButton::Left,
            });
            window.window().dispatch_event(WindowEvent::PointerReleased {
                position: pos,
                button: PointerEventButton::Left,
            });
        }

        let clicked_keys: Vec<KeypadKey> = received
            .borrow()
            .iter()
            .copied()
            .map(|k| from_slint_key(k).expect("button click should emit a concrete CalcKey"))
            .collect();
        let expected_keys: Vec<KeypadKey> = all_buttons().map(|spec| spec.key).collect();
        assert_eq!(
            clicked_keys, expected_keys,
            "pointer clicks at every 4x5 circular button center should emit matching keys in order"
        );
    }
}
