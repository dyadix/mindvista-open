//! Slint UI integration module.
//!
//! Bridges the compiled `.slint` interface with the Rust `engine` and `theme` modules.

pub mod clipboard;
pub mod controller;
pub mod keyboard;
pub mod keypad;
pub mod lcd;
pub mod linux_icon;
pub mod window;

use slint::{ModelRc, VecModel};

pub use crate::ui::clipboard::{
    ClipboardBackend, MemoryClipboard, SystemClipboard, format_clipboard_value,
    parse_clipboard_decimal,
};
pub use crate::ui::controller::{CalculatorController, dispatch_keypad_key};
pub use crate::ui::keyboard::{KeyModifiers, KeyboardAction, map_key_event};

use crate::engine::{DisplayState, DisplayToken, DisplayTokenKind};
use crate::ui::keypad::KeypadKey;
use crate::ui::lcd::LcdPresentation;
use crate::ui::window::{configure_window, default_window_config};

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

/// Converts a slice of engine [`DisplayToken`]s into a `Vec<LcdToken>` suitable for
/// updating a Slint [`VecModel<LcdToken>`] in place.
pub fn to_slint_token_vec(tokens: &[DisplayToken]) -> Vec<LcdToken> {
    tokens
        .iter()
        .map(|token| LcdToken {
            kind: to_slint_token_kind(token.kind),
            text: token.text.clone().into(),
        })
        .collect()
}

/// Converts a slice of engine [`DisplayToken`]s into a Slint [`ModelRc<LcdToken>`].
pub fn to_slint_tokens(tokens: &[DisplayToken]) -> ModelRc<LcdToken> {
    ModelRc::new(VecModel::from(to_slint_token_vec(tokens)))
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

/// Configures `window` and attaches a reactive [`CalculatorController`] that connects
/// all keypad button events to [`crate::engine::CalculatorEngine`] and live LCD updates.
pub fn attach_calculator(window: &MainWindow) -> CalculatorController {
    configure_window(window, &default_window_config());
    CalculatorController::new(window)
}

/// Initializes and runs the main calculator window.
pub fn run() -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    let _controller = attach_calculator(&window);

    window.run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{CalcError, CalculatorEngine, Operation};
    use crate::theme::{
        APP_ICON_SIZE_PX, CHASSIS_BORDER_RADIUS_PX, CHASSIS_HEIGHT_PX, CHASSIS_WIDTH_PX,
        LCD_FONT_SIZE_INLINE_MIN_PX, LCD_FONT_SIZE_LG_PX, LCD_FONT_SIZE_MIN_PX, MODEL_LABEL,
        WINDOW_HEIGHT_PX, WINDOW_TITLE, WINDOW_WIDTH_PX,
    };
    use slint::Model;
    use slint::platform::{Platform, WindowAdapter};
    use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
    use std::cell::RefCell;
    use std::rc::Rc;

    thread_local! {
        static LAST_SOFTWARE_WINDOW: RefCell<Option<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(None) };
    }

    struct HeadlessTestPlatform;

    impl Platform for HeadlessTestPlatform {
        fn create_window_adapter(
            &self,
        ) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
            let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
            window.set_size(slint::PhysicalSize::new(
                WINDOW_WIDTH_PX as u32,
                WINDOW_HEIGHT_PX as u32,
            ));
            LAST_SOFTWARE_WINDOW.with(|slot| {
                *slot.borrow_mut() = Some(Rc::clone(&window));
            });
            Ok(window)
        }
    }

    fn init_headless_platform() {
        // Slint's platform context is thread-local; register the headless software
        // platform on each test thread (no-op if already registered on this thread).
        let _ = slint::platform::set_platform(Box::new(HeadlessTestPlatform));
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
        use crate::theme::{BUTTON_DIAMETER_PX, BUTTON_SPACING_PX};
        use crate::ui::window::keypad_origin_px;
        use slint::platform::{PointerEventButton, WindowEvent};
        use slint::{ComponentHandle, LogicalPosition};

        received.borrow_mut().clear();
        window.show().expect("headless window show should succeed");

        let (keypad_origin_x, keypad_origin_y) = keypad_origin_px();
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

    #[test]
    fn slint_window_size_rounded_framing_title_and_embedded_icon() {
        use slint::ComponentHandle;

        init_headless_platform();

        let window = MainWindow::new().expect("MainWindow should instantiate headlessly");
        let config = default_window_config();
        configure_window(&window, &config);

        assert_eq!(window.get_window_title().as_str(), WINDOW_TITLE);
        assert_eq!(window.get_model_label().as_str(), MODEL_LABEL);

        // Verify configured cross-platform window and rounded chassis dimensions.
        assert!((window.get_configured_window_width() - WINDOW_WIDTH_PX).abs() < 0.01);
        assert!((window.get_configured_window_height() - WINDOW_HEIGHT_PX).abs() < 0.01);
        assert!((window.get_chassis_width() - CHASSIS_WIDTH_PX).abs() < 0.01);
        assert!((window.get_chassis_height() - CHASSIS_HEIGHT_PX).abs() < 0.01);
        assert!((window.get_chassis_border_radius() - CHASSIS_BORDER_RADIUS_PX).abs() < 0.01);

        let actual_size = window.window().size();
        assert_eq!(actual_size.width, WINDOW_WIDTH_PX as u32);
        assert_eq!(actual_size.height, WINDOW_HEIGHT_PX as u32);

        // Verify embedded app icon is non-empty, 256x256, with transparent corners and opaque core.
        let icon = window.get_window_icon();
        assert_eq!(
            (icon.size().width, icon.size().height),
            (APP_ICON_SIZE_PX, APP_ICON_SIZE_PX),
            "embedded window icon should be {APP_ICON_SIZE_PX}x{APP_ICON_SIZE_PX}"
        );
        let rgba = icon
            .to_rgba8()
            .expect("embedded PNG window icon should decode to RGBA8 pixels");
        assert_eq!(rgba.width(), APP_ICON_SIZE_PX);
        assert_eq!(rgba.height(), APP_ICON_SIZE_PX);
        let corner = rgba.as_slice()[0];
        assert_eq!(
            corner.a, 0,
            "rounded app icon corner pixel should be transparent"
        );
        let center = rgba.as_slice()[(128 * APP_ICON_SIZE_PX + 128) as usize];
        assert_eq!(center.a, 255, "app icon interior pixel should be opaque");

        // Render a frame headlessly and verify the layered rounded framing pixels:
        // dark backdrop in the window corner -> metallic outer rim -> recessed groove -> matte chassis.
        use crate::theme::{CHASSIS_OUTER_RIM_WIDTH_PX, WINDOW_FRAME_MARGIN_PX};
        use slint::platform::software_renderer::Rgb565Pixel;

        window.show().expect("headless window show should succeed");
        let sw_window = LAST_SOFTWARE_WINDOW
            .with(|slot| slot.borrow().clone())
            .expect("software window should be captured");

        let w = WINDOW_WIDTH_PX as usize;
        let h = WINDOW_HEIGHT_PX as usize;
        let mut fb = vec![Rgb565Pixel(0); w * h];
        sw_window.draw_if_needed(|renderer| {
            renderer.render(&mut fb, w);
        });

        let px_luma = |x: usize, y: usize| -> u32 {
            let p = fb[y * w + x].0;
            let r = u32::from((p >> 11) & 0x1F) * 255 / 31;
            let g = u32::from((p >> 5) & 0x3F) * 255 / 63;
            let b = u32::from(p & 0x1F) * 255 / 31;
            (2126 * r + 7152 * g + 722 * b) / 10000
        };

        let mid_x = w / 2;
        let corner_luma = px_luma(2, 2);
        let rounded_corner_outer_luma = px_luma(WINDOW_FRAME_MARGIN_PX as usize + 2, WINDOW_FRAME_MARGIN_PX as usize + 2);
        let rim_luma = px_luma(mid_x, WINDOW_FRAME_MARGIN_PX as usize + 2);
        let groove_luma = px_luma(
            mid_x,
            (WINDOW_FRAME_MARGIN_PX + CHASSIS_OUTER_RIM_WIDTH_PX) as usize + 1,
        );
        let face_luma = px_luma(mid_x, WINDOW_FRAME_MARGIN_PX as usize + 18);

        // Window corner and rounded-off chassis corner sit on the dark backdrop (darker than metallic rim).
        assert!(
            rim_luma > corner_luma + 25,
            "metallic outer rim (luma={rim_luma}) should be visibly lighter than dark backdrop (luma={corner_luma})"
        );
        assert!(
            rounded_corner_outer_luma < rim_luma - 15,
            "chassis top-left corner should be rounded off (luma={rounded_corner_outer_luma} vs rim={rim_luma})"
        );
        assert!(
            groove_luma < rim_luma - 20,
            "recessed dark groove (luma={groove_luma}) should be darker than metallic rim (luma={rim_luma})"
        );
        assert!(
            face_luma > groove_luma && face_luma < rim_luma,
            "matte charcoal faceplate (luma={face_luma}) should sit between dark groove ({groove_luma}) and metallic rim ({rim_luma})"
        );
    }

    fn click_keypad_button(window: &MainWindow, key: KeypadKey) {
        use crate::theme::{BUTTON_DIAMETER_PX, BUTTON_SPACING_PX};
        use crate::ui::keypad::button_for_key;
        use crate::ui::window::keypad_origin_px;
        use slint::platform::{PointerEventButton, WindowEvent};
        use slint::{ComponentHandle, LogicalPosition};

        let spec = button_for_key(key);
        let (keypad_origin_x, keypad_origin_y) = keypad_origin_px();
        let cell_pitch = BUTTON_DIAMETER_PX + BUTTON_SPACING_PX;
        let pos = LogicalPosition::new(
            keypad_origin_x + spec.col as f32 * cell_pitch + BUTTON_DIAMETER_PX / 2.0,
            keypad_origin_y + spec.row as f32 * cell_pitch + BUTTON_DIAMETER_PX / 2.0,
        );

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

    #[test]
    fn pointer_button_clicks_drive_engine_and_reactively_update_lcd_and_pixels() {
        use slint::ComponentHandle;
        use slint::platform::software_renderer::Rgb565Pixel;

        init_headless_platform();

        let window = MainWindow::new().expect("MainWindow should instantiate headlessly");
        let controller = attach_calculator(&window);
        window.show().expect("headless window show should succeed");

        let sw_window = LAST_SOFTWARE_WINDOW
            .with(|slot| slot.borrow().clone())
            .expect("software window should be captured");

        let w = WINDOW_WIDTH_PX as usize;
        let h = WINDOW_HEIGHT_PX as usize;
        let mut initial_fb = vec![Rgb565Pixel(0); w * h];
        assert!(sw_window.draw_if_needed(|renderer| {
            renderer.render(&mut initial_fb, w);
        }));

        // Initial LCD state pushed immediately upon attach.
        assert_eq!(controller.update_count(), 1);
        assert_eq!(window.get_display_text().as_str(), "0");
        assert_eq!(window.get_lcd_value_text().as_str(), "0");
        assert_eq!(window.get_lcd_tokens().row_count(), 1);
        assert!(!window.get_lcd_is_error());
        assert!(!window.get_lcd_is_stacked());

        // Execute 1,248 × 4 = 4,992 purely via pointer clicks on circular buttons.
        let steps: &[(KeypadKey, &str, &str)] = &[
            (KeypadKey::Digit1, "1", "1"),
            (KeypadKey::Digit2, "12", "12"),
            (KeypadKey::Digit4, "124", "124"),
            (KeypadKey::Digit8, "1,248", "1,248"),
            (KeypadKey::Multiply, "1,248 ×", "1,248"),
            (KeypadKey::Digit4, "1,248 × 4", "4"),
            (KeypadKey::Equals, "1,248 × 4 = 4,992", "4,992"),
        ];

        for &(key, expected_line, expected_value) in steps {
            click_keypad_button(&window, key);
            assert_eq!(window.get_display_text().as_str(), expected_line);
            assert_eq!(window.get_lcd_value_text().as_str(), expected_value);
        }

        // Verify styled token stream and inline scaling after reactive update.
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
        assert!(!window.get_lcd_is_stacked());
        assert!(window.get_lcd_active_font_size() < LCD_FONT_SIZE_LG_PX);
        assert!(window.get_lcd_active_font_size() >= LCD_FONT_SIZE_INLINE_MIN_PX);

        // Verify the reactive LCD update triggered a real Slint repaint with changed LCD pixels.
        let mut updated_fb = vec![Rgb565Pixel(0); w * h];
        assert!(
            sw_window.draw_if_needed(|renderer| {
                renderer.render(&mut updated_fb, w);
            }),
            "reactive LCD updates should mark the Slint window dirty for repaint"
        );
        assert_ne!(
            initial_fb, updated_fb,
            "rendered framebuffer should reflect the updated LCD equation `1,248 × 4 = 4,992`"
        );
    }

    #[test]
    fn wired_buttons_handle_all_operations_functions_errors_and_stacked_overflow_reactively() {
        use slint::ComponentHandle;

        init_headless_platform();

        let window = MainWindow::new().expect("MainWindow should instantiate headlessly");
        let controller = attach_calculator(&window);
        window.show().expect("headless window show should succeed");

        // Chained arithmetic and operator replacement: 10 + -> - 4 = 6, then repeated = -> 2
        for key in [
            KeypadKey::Digit1,
            KeypadKey::Digit0,
            KeypadKey::Add,
            KeypadKey::Subtract,
            KeypadKey::Digit4,
            KeypadKey::Equals,
        ] {
            click_keypad_button(&window, key);
        }
        assert_eq!(window.get_display_text().as_str(), "10 - 4 = 6");
        assert_eq!(window.get_lcd_value_text().as_str(), "6");

        click_keypad_button(&window, KeypadKey::Equals);
        assert_eq!(window.get_display_text().as_str(), "6 - 4 = 2");

        // Decimal, duplicate decimal no-op, sign toggle, percent, Clear Entry vs All Clear.
        click_keypad_button(&window, KeypadKey::AllClear);
        assert_eq!(window.get_display_text().as_str(), "0");

        let count_before_noop = controller.update_count();
        click_keypad_button(&window, KeypadKey::ToggleSign); // ± on 0 is a no-op
        window.invoke_key_pressed(CalcKey::None); // CalcKey::None is a no-op
        assert_eq!(
            controller.update_count(),
            count_before_noop,
            "no-op button events should not push redundant LCD updates"
        );

        click_keypad_button(&window, KeypadKey::Digit3);
        click_keypad_button(&window, KeypadKey::Decimal);
        let count_after_dot = controller.update_count();
        click_keypad_button(&window, KeypadKey::Decimal); // duplicate decimal is a no-op
        assert_eq!(controller.update_count(), count_after_dot);
        click_keypad_button(&window, KeypadKey::Digit5);
        click_keypad_button(&window, KeypadKey::ToggleSign);
        assert_eq!(window.get_display_text().as_str(), "-3.5");

        // 200 + 10 % = 220
        for key in [
            KeypadKey::AllClear,
            KeypadKey::Digit2,
            KeypadKey::Digit0,
            KeypadKey::Digit0,
            KeypadKey::Add,
            KeypadKey::Digit1,
            KeypadKey::Digit0,
            KeypadKey::Percent,
        ] {
            click_keypad_button(&window, key);
        }
        assert_eq!(window.get_display_text().as_str(), "200 + 20");
        click_keypad_button(&window, KeypadKey::Equals);
        assert_eq!(window.get_display_text().as_str(), "200 + 20 = 220");

        // Clear Entry preserves pending operation: 12 + 99 C 5 = 17
        for key in [
            KeypadKey::AllClear,
            KeypadKey::Digit1,
            KeypadKey::Digit2,
            KeypadKey::Add,
            KeypadKey::Digit9,
            KeypadKey::Digit9,
            KeypadKey::ClearEntry,
            KeypadKey::Digit5,
            KeypadKey::Equals,
        ] {
            click_keypad_button(&window, key);
        }
        assert_eq!(window.get_display_text().as_str(), "12 + 5 = 17");

        // Division by zero reactively switches LCD into error state; operators are ignored; digit recovers.
        for key in [
            KeypadKey::AllClear,
            KeypadKey::Digit8,
            KeypadKey::Divide,
            KeypadKey::Digit0,
            KeypadKey::Equals,
        ] {
            click_keypad_button(&window, key);
        }
        assert!(window.get_lcd_is_error());
        assert!(!window.get_lcd_is_stacked());
        assert_eq!(window.get_display_text().as_str(), "Error");
        assert_eq!(
            window.get_lcd_tokens().row_data(0).unwrap().kind,
            LcdTokenKind::Error
        );
        assert_eq!(
            controller.read_engine(|e| e.error()),
            Some(CalcError::DivisionByZero)
        );

        let error_update_count = controller.update_count();
        click_keypad_button(&window, KeypadKey::Add);
        assert_eq!(controller.update_count(), error_update_count);

        click_keypad_button(&window, KeypadKey::Digit7);
        assert!(!window.get_lcd_is_error());
        assert_eq!(window.get_display_text().as_str(), "7");

        // Long multiplication reactively enters two-line stacked mode via button clicks,
        // and AC reactively returns to unstacked full-size "0".
        click_keypad_button(&window, KeypadKey::AllClear);
        for key in [
            KeypadKey::Digit1,
            KeypadKey::Digit2,
            KeypadKey::Digit3,
            KeypadKey::Digit4,
            KeypadKey::Digit5,
            KeypadKey::Digit6,
            KeypadKey::Digit7,
            KeypadKey::Digit8,
            KeypadKey::Digit9,
            KeypadKey::Digit0,
            KeypadKey::Digit1,
            KeypadKey::Digit2,
            KeypadKey::Multiply,
            KeypadKey::Digit9,
            KeypadKey::Digit8,
            KeypadKey::Digit7,
            KeypadKey::Digit6,
            KeypadKey::Digit5,
            KeypadKey::Digit4,
            KeypadKey::Digit3,
            KeypadKey::Digit2,
            KeypadKey::Digit1,
            KeypadKey::Equals,
        ] {
            click_keypad_button(&window, key);
        }
        assert!(
            window.get_lcd_is_stacked(),
            "very long button-entered equation should reactively stack on two LCD lines"
        );
        assert_eq!(window.get_lcd_expression_tokens().row_count(), 4);
        assert!(window.get_lcd_stacked_value_font_size() >= LCD_FONT_SIZE_MIN_PX);

        click_keypad_button(&window, KeypadKey::AllClear);
        assert!(!window.get_lcd_is_stacked());
        assert_eq!(window.get_display_text().as_str(), "0");
        assert!((window.get_lcd_active_font_size() - LCD_FONT_SIZE_LG_PX).abs() < 0.01);
    }

    #[test]
    fn controller_update_engine_syncs_lcd_and_handles_dropped_window_gracefully() {
        init_headless_platform();

        let window = MainWindow::new().expect("MainWindow should instantiate headlessly");
        let controller = attach_calculator(&window);

        controller.update_engine(|engine| {
            engine.input_value("1234.5".parse().expect("valid decimal"));
        });
        assert_eq!(window.get_display_text().as_str(), "1,234.5");
        assert_eq!(window.get_lcd_value_text().as_str(), "1,234.5");

        // Dropping the window leaves the controller's weak handle safely inert.
        drop(window);
        assert!(!controller.handle_key(KeypadKey::Digit9));
        assert!(!controller.sync_lcd());
    }

    fn press_window_key(
        window: &MainWindow,
        text: impl Into<slint::SharedString>,
    ) -> slint::platform::WindowEventDispatchResult {
        use slint::ComponentHandle;
        use slint::platform::WindowEvent;

        window
            .window()
            .dispatch_event_with_result(WindowEvent::KeyPressed { text: text.into() })
            .expect("headless KeyPressed dispatch should succeed")
    }

    fn release_window_key(
        window: &MainWindow,
        text: impl Into<slint::SharedString>,
    ) -> slint::platform::WindowEventDispatchResult {
        use slint::ComponentHandle;
        use slint::platform::WindowEvent;

        window
            .window()
            .dispatch_event_with_result(WindowEvent::KeyReleased { text: text.into() })
            .expect("headless KeyReleased dispatch should succeed")
    }

    fn tap_window_key(
        window: &MainWindow,
        text: impl Into<slint::SharedString>,
    ) -> slint::platform::WindowEventDispatchResult {
        let s: slint::SharedString = text.into();
        let res = press_window_key(window, s.clone());
        release_window_key(window, s);
        res
    }

    #[test]
    fn keyboard_mappings_drive_full_arithmetic_backspace_escape_delete_and_visual_feedback() {
        use slint::ComponentHandle;
        use slint::platform::{Key, WindowEvent, WindowEventDispatchResult};

        init_headless_platform();

        let window = MainWindow::new().expect("MainWindow should instantiate headlessly");
        let _controller = attach_calculator(&window);
        window.show().expect("headless window show should succeed");
        window
            .window()
            .dispatch_event(WindowEvent::WindowActiveChanged(true));

        assert!(
            window.get_keyboard_has_focus(),
            "MainWindow root FocusScope should hold keyboard focus on startup"
        );

        // Reference equation `1,248 × 4 = 4,992` entered purely via keyboard events,
        // verifying synchronized circular button depression on press and release.
        for &(ch, expected_active, expected_display) in &[
            ("1", CalcKey::Digit1, "1"),
            ("2", CalcKey::Digit2, "12"),
            ("4", CalcKey::Digit4, "124"),
            ("8", CalcKey::Digit8, "1,248"),
            ("*", CalcKey::Multiply, "1,248 ×"),
            ("4", CalcKey::Digit4, "1,248 × 4"),
        ] {
            assert_eq!(
                press_window_key(&window, ch),
                WindowEventDispatchResult::Accepted
            );
            assert_eq!(window.get_active_keyboard_key(), expected_active);
            assert_eq!(window.get_display_text().as_str(), expected_display);
            assert_eq!(
                release_window_key(&window, ch),
                WindowEventDispatchResult::Accepted
            );
            assert_eq!(window.get_active_keyboard_key(), CalcKey::None);
        }

        // Enter (Key::Return) evaluates and depresses `=`.
        assert_eq!(
            press_window_key(&window, Key::Return),
            WindowEventDispatchResult::Accepted
        );
        assert_eq!(window.get_active_keyboard_key(), CalcKey::Equals);
        assert_eq!(window.get_display_text().as_str(), "1,248 × 4 = 4,992");
        assert_eq!(window.get_lcd_value_text().as_str(), "4,992");
        release_window_key(&window, Key::Return);
        assert_eq!(window.get_active_keyboard_key(), CalcKey::None);

        // Escape triggers All Clear (AC) and depresses the AC button.
        assert_eq!(
            press_window_key(&window, Key::Escape),
            WindowEventDispatchResult::Accepted
        );
        assert_eq!(window.get_active_keyboard_key(), CalcKey::AllClear);
        assert_eq!(window.get_display_text().as_str(), "0");
        release_window_key(&window, Key::Escape);
        assert_eq!(window.get_active_keyboard_key(), CalcKey::None);

        // All remaining digits (0, 3, 5, 6, 7, 9), decimal (.), +, -, /, %, =, Backspace, Delete.
        for key in ["3", ".", "5", "9", "+", "6", "7", "0"] {
            tap_window_key(&window, key);
        }
        assert_eq!(window.get_display_text().as_str(), "3.59 + 670");

        // Backspace removes last digit of active operand without depressing any keypad button.
        assert_eq!(
            press_window_key(&window, Key::Backspace),
            WindowEventDispatchResult::Accepted
        );
        assert_eq!(window.get_active_keyboard_key(), CalcKey::None);
        assert_eq!(window.get_display_text().as_str(), "3.59 + 67");
        release_window_key(&window, Key::Backspace);

        // Delete clears only the current entry (C), keeping `3.59 +`.
        assert_eq!(
            press_window_key(&window, Key::Delete),
            WindowEventDispatchResult::Accepted
        );
        assert_eq!(window.get_active_keyboard_key(), CalcKey::ClearEntry);
        assert_eq!(window.get_display_text().as_str(), "3.59 +");
        release_window_key(&window, Key::Delete);

        // Finish with `=`, then `-`, `/`, `%`.
        for key in ["0", ".", "4", "1", "="] {
            tap_window_key(&window, key);
        }
        assert_eq!(window.get_display_text().as_str(), "3.59 + 0.41 = 4");

        for key in ["-", "1", "="] {
            tap_window_key(&window, key);
        }
        assert_eq!(window.get_display_text().as_str(), "4 - 1 = 3");

        for key in ["/", "6", "="] {
            tap_window_key(&window, key);
        }
        assert_eq!(window.get_display_text().as_str(), "3 ÷ 6 = 0.5");

        // Percent via keyboard: 200 + 10 % Enter -> 220.
        tap_window_key(&window, Key::Escape);
        for key in ["2", "0", "0", "+", "1", "0", "%"] {
            tap_window_key(&window, key);
        }
        assert_eq!(window.get_display_text().as_str(), "200 + 20");
        tap_window_key(&window, Key::Return);
        assert_eq!(window.get_display_text().as_str(), "200 + 20 = 220");

        // Key rollover: holding 7, pressing 8, releasing 7 keeps 8 visually depressed.
        press_window_key(&window, "7");
        assert_eq!(window.get_active_keyboard_key(), CalcKey::Digit7);
        press_window_key(&window, "8");
        assert_eq!(window.get_active_keyboard_key(), CalcKey::Digit8);
        release_window_key(&window, "7");
        assert_eq!(window.get_active_keyboard_key(), CalcKey::Digit8);
        release_window_key(&window, "8");
        assert_eq!(window.get_active_keyboard_key(), CalcKey::None);

        // Shifted symbol release: Shift+8 -> `*`, release Shift first, then release `8`.
        press_window_key(&window, Key::Shift);
        press_window_key(&window, "*");
        assert_eq!(window.get_active_keyboard_key(), CalcKey::Multiply);
        release_window_key(&window, Key::Shift);
        assert_eq!(window.get_active_keyboard_key(), CalcKey::Multiply);
        release_window_key(&window, "8");
        assert_eq!(window.get_active_keyboard_key(), CalcKey::None);

        // Focus loss clears any held visual button state, and clicking a button preserves
        // keyboard focus for subsequent typing.
        press_window_key(&window, "5");
        assert_eq!(window.get_active_keyboard_key(), CalcKey::Digit5);
        window
            .window()
            .dispatch_event(WindowEvent::WindowActiveChanged(false));
        assert_eq!(window.get_active_keyboard_key(), CalcKey::None);
        window
            .window()
            .dispatch_event(WindowEvent::WindowActiveChanged(true));

        click_keypad_button(&window, KeypadKey::AllClear);
        click_keypad_button(&window, KeypadKey::Digit9);
        tap_window_key(&window, "+");
        tap_window_key(&window, "1");
        tap_window_key(&window, Key::Return);
        assert_eq!(window.get_display_text().as_str(), "9 + 1 = 10");

        // Unmapped keys and unrelated modifier combinations are rejected, not swallowed.
        assert_eq!(
            tap_window_key(&window, "a"),
            WindowEventDispatchResult::Rejected
        );
        press_window_key(&window, Key::Control);
        assert_eq!(
            tap_window_key(&window, "q"),
            WindowEventDispatchResult::Rejected
        );
        assert_eq!(
            tap_window_key(&window, "7"),
            WindowEventDispatchResult::Rejected
        );
        release_window_key(&window, Key::Control);

        press_window_key(&window, Key::Alt);
        assert_eq!(
            tap_window_key(&window, "c"),
            WindowEventDispatchResult::Rejected
        );
        release_window_key(&window, Key::Alt);
    }

    #[test]
    fn cross_platform_copy_and_paste_shortcuts_work_via_focus_scope() {
        use slint::ComponentHandle;
        use slint::platform::{Key, WindowEvent, WindowEventDispatchResult};

        init_headless_platform();

        let window = MainWindow::new().expect("MainWindow should instantiate headlessly");
        configure_window(&window, &default_window_config());
        let clipboard = MemoryClipboard::new();
        let _controller = CalculatorController::with_engine_and_clipboard(
            &window,
            CalculatorEngine::new(),
            Box::new(clipboard.clone()),
        );
        window.show().expect("headless window show should succeed");
        window
            .window()
            .dispatch_event(WindowEvent::WindowActiveChanged(true));

        // Compute 1,248 × 4 = 4,992 via keyboard, then copy with Ctrl+C (Linux/Windows).
        for key in ["1", "2", "4", "8", "*", "4"] {
            tap_window_key(&window, key);
        }
        tap_window_key(&window, Key::Return);
        assert_eq!(window.get_display_text().as_str(), "1,248 × 4 = 4,992");

        press_window_key(&window, Key::Control);
        assert_eq!(
            tap_window_key(&window, "c"),
            WindowEventDispatchResult::Accepted
        );
        release_window_key(&window, Key::Control);
        assert_eq!(clipboard.contents().as_deref(), Some("4992"));

        // Clear, enter `8 +`, and paste `4992` with Ctrl+V -> `8 + 4,992 = 5,000`.
        tap_window_key(&window, Key::Escape);
        tap_window_key(&window, "8");
        tap_window_key(&window, "+");

        press_window_key(&window, Key::Control);
        assert_eq!(
            tap_window_key(&window, "v"),
            WindowEventDispatchResult::Accepted
        );
        release_window_key(&window, Key::Control);
        assert_eq!(window.get_display_text().as_str(), "8 + 4,992");

        tap_window_key(&window, Key::Return);
        assert_eq!(window.get_display_text().as_str(), "8 + 4,992 = 5,000");

        // macOS Cmd+C / Cmd+V (Meta modifier).
        press_window_key(&window, Key::Meta);
        assert_eq!(
            tap_window_key(&window, "c"),
            WindowEventDispatchResult::Accepted
        );
        release_window_key(&window, Key::Meta);
        assert_eq!(clipboard.contents().as_deref(), Some("5000"));

        // Paste a formatted negative decimal with Unicode minus via Meta+V.
        clipboard.set_contents(Some("  −1,234.50 \n".to_string()));
        press_window_key(&window, Key::Meta);
        assert_eq!(
            tap_window_key(&window, "v"),
            WindowEventDispatchResult::Accepted
        );
        release_window_key(&window, Key::Meta);
        assert_eq!(window.get_display_text().as_str(), "-1,234.5");
        assert_eq!(window.get_lcd_value_text().as_str(), "-1,234.5");

        // Invalid clipboard text is ignored gracefully without altering LCD or entering error.
        clipboard.set_contents(Some("not a number".to_string()));
        press_window_key(&window, Key::Control);
        assert_eq!(
            tap_window_key(&window, "v"),
            WindowEventDispatchResult::Accepted
        );
        release_window_key(&window, Key::Control);
        assert_eq!(window.get_display_text().as_str(), "-1,234.5");
        assert!(!window.get_lcd_is_error());

        // Copying in Error state does not overwrite the user's clipboard,
        // and pasting a valid number recovers cleanly from Error state.
        clipboard.set_contents(Some("2.5e3".to_string()));
        tap_window_key(&window, Key::Escape);
        for key in ["8", "/", "0"] {
            tap_window_key(&window, key);
        }
        tap_window_key(&window, Key::Return);
        assert!(window.get_lcd_is_error());

        press_window_key(&window, Key::Control);
        tap_window_key(&window, "c");
        release_window_key(&window, Key::Control);
        assert_eq!(
            clipboard.contents().as_deref(),
            Some("2.5e3"),
            "copying while in Error state should not clobber clipboard"
        );

        // Shift+Insert pastes `2.5e3` -> `2,500` and recovers from Error state.
        press_window_key(&window, Key::Shift);
        assert_eq!(
            tap_window_key(&window, Key::Insert),
            WindowEventDispatchResult::Accepted
        );
        release_window_key(&window, Key::Shift);
        assert!(!window.get_lcd_is_error());
        assert_eq!(window.get_display_text().as_str(), "2,500");

        // Ctrl+Insert copies `2500`.
        press_window_key(&window, Key::Control);
        assert_eq!(
            tap_window_key(&window, Key::Insert),
            WindowEventDispatchResult::Accepted
        );
        release_window_key(&window, Key::Control);
        assert_eq!(clipboard.contents().as_deref(), Some("2500"));
    }
}
