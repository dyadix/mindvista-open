//! Reactive UI controller bridging Slint button events, keyboard shortcuts,
//! cross-platform clipboard actions, [`CalculatorEngine`], and the recessed dot-matrix LCD display.
//!
//! Owns the shared calculator state behind an `Rc<RefCell<...>>` and updates the
//! `MainWindow` LCD token models and scalar properties in place whenever an input
//! action changes the display presentation.

use std::cell::RefCell;
use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, VecModel, Weak};

use crate::engine::{CalculatorEngine, Operation};
use crate::ui::clipboard::{
    ClipboardBackend, SystemClipboard, format_clipboard_value, parse_clipboard_decimal,
};
use crate::ui::keyboard::{
    KeyModifiers, KeyboardAction, map_key_event, should_clear_active_key_on_release,
};
use crate::ui::keypad::KeypadKey;
use crate::ui::lcd::LcdPresentation;
use crate::ui::{CalcKey, LcdToken, MainWindow, from_slint_key, to_slint_key, to_slint_token_vec};

/// Dispatches a semantic [`KeypadKey`] button event to [`CalculatorEngine`].
///
/// Covers all 20 buttons of the 4×5 CALC-01 PRO circular keypad (`AC`, `±`, `%`,
/// `÷`, `×`, `−`, `+`, `0`-`9`, `.`, `C`, `=`). Arithmetic errors produced by `=`
/// (such as division by zero or overflow) are retained inside the engine's
/// [`DisplayState`](crate::engine::DisplayState) so the LCD renders them directly.
pub fn dispatch_keypad_key(engine: &mut CalculatorEngine, key: KeypadKey) {
    match key {
        KeypadKey::Digit0 => engine.input_digit(0),
        KeypadKey::Digit1 => engine.input_digit(1),
        KeypadKey::Digit2 => engine.input_digit(2),
        KeypadKey::Digit3 => engine.input_digit(3),
        KeypadKey::Digit4 => engine.input_digit(4),
        KeypadKey::Digit5 => engine.input_digit(5),
        KeypadKey::Digit6 => engine.input_digit(6),
        KeypadKey::Digit7 => engine.input_digit(7),
        KeypadKey::Digit8 => engine.input_digit(8),
        KeypadKey::Digit9 => engine.input_digit(9),
        KeypadKey::Decimal => engine.input_decimal_point(),
        KeypadKey::Add => engine.input_operation(Operation::Add),
        KeypadKey::Subtract => engine.input_operation(Operation::Subtract),
        KeypadKey::Multiply => engine.input_operation(Operation::Multiply),
        KeypadKey::Divide => engine.input_operation(Operation::Divide),
        KeypadKey::ToggleSign => engine.toggle_sign(),
        KeypadKey::Percent => engine.input_percent(),
        KeypadKey::ClearEntry => engine.clear_entry(),
        KeypadKey::AllClear => engine.all_clear(),
        KeypadKey::Equals => {
            let _ = engine.evaluate();
        }
    }
}

struct ControllerState {
    window: Weak<MainWindow>,
    engine: CalculatorEngine,
    clipboard: Box<dyn ClipboardBackend>,
    tokens_model: Rc<VecModel<LcdToken>>,
    expression_tokens_model: Rc<VecModel<LcdToken>>,
    last_presentation: Option<LcdPresentation>,
    active_keyboard_key: Option<KeypadKey>,
    update_count: usize,
}

impl ControllerState {
    fn sync_lcd(&mut self, force: bool) -> bool {
        let presentation = LcdPresentation::from_display_state(self.engine.display());
        if !force && self.last_presentation.as_ref() == Some(&presentation) {
            return false;
        }

        let Some(window) = self.window.upgrade() else {
            return false;
        };

        self.tokens_model
            .set_vec(to_slint_token_vec(&presentation.tokens));
        self.expression_tokens_model
            .set_vec(to_slint_token_vec(&presentation.expression_tokens));
        window.set_lcd_expression_text(presentation.expression_text.clone().into());
        window.set_lcd_value_text(presentation.value_text.clone().into());
        window.set_display_text(presentation.full_text.clone().into());
        window.set_lcd_is_error(presentation.is_error);

        self.last_presentation = Some(presentation);
        self.update_count += 1;
        true
    }

    fn set_active_keyboard_key(&mut self, key: Option<KeypadKey>) {
        if self.active_keyboard_key == key {
            return;
        }
        self.active_keyboard_key = key;
        if let Some(window) = self.window.upgrade() {
            let slint_key = key.map(to_slint_key).unwrap_or(CalcKey::None);
            window.set_active_keyboard_key(slint_key);
        }
    }

    fn copy_to_clipboard(&mut self) -> Option<String> {
        let value = format_clipboard_value(&self.engine)?;
        self.clipboard.set_text(&value).ok()?;
        Some(value)
    }

    fn paste_from_clipboard(&mut self) -> bool {
        let Ok(raw_text) = self.clipboard.get_text() else {
            return false;
        };
        let Some(decimal) = parse_clipboard_decimal(&raw_text) else {
            return false;
        };
        self.engine.input_value(decimal);
        self.sync_lcd(false)
    }

    fn execute_keyboard_action(&mut self, action: KeyboardAction) -> bool {
        match action {
            KeyboardAction::Keypad(key) => {
                dispatch_keypad_key(&mut self.engine, key);
                self.sync_lcd(false)
            }
            KeyboardAction::Backspace => {
                self.engine.backspace();
                self.sync_lcd(false)
            }
            KeyboardAction::Copy => self.copy_to_clipboard().is_some(),
            KeyboardAction::Paste => self.paste_from_clipboard(),
        }
    }
}

/// Reactive controller connecting [`MainWindow`] button callbacks, keyboard shortcuts,
/// and clipboard actions to [`CalculatorEngine`] and in-place Slint LCD updates.
///
/// Cloning a `CalculatorController` shares the same underlying engine, clipboard handle,
/// and reactive LCD binding. Holding only a [`Weak<MainWindow>`] prevents reference cycles
/// when the window registers callbacks that capture a clone of the controller.
#[derive(Clone)]
pub struct CalculatorController {
    state: Rc<RefCell<ControllerState>>,
}

impl CalculatorController {
    /// Creates a new controller with a fresh [`CalculatorEngine`] and system clipboard,
    /// and wires it to `window`.
    pub fn new(window: &MainWindow) -> Self {
        Self::with_engine(window, CalculatorEngine::new())
    }

    /// Wires an existing [`CalculatorEngine`] to `window` using the native cross-platform
    /// [`SystemClipboard`].
    pub fn with_engine(window: &MainWindow, engine: CalculatorEngine) -> Self {
        Self::with_engine_and_clipboard(window, engine, Box::new(SystemClipboard::new()))
    }

    /// Wires an existing [`CalculatorEngine`] and [`ClipboardBackend`] to `window`,
    /// installs persistent reactive LCD token models, synchronizes the initial display
    /// state, and connects keypad button and keyboard `FocusScope` callbacks.
    pub fn with_engine_and_clipboard(
        window: &MainWindow,
        engine: CalculatorEngine,
        clipboard: Box<dyn ClipboardBackend>,
    ) -> Self {
        let tokens_model = Rc::new(VecModel::default());
        let expression_tokens_model = Rc::new(VecModel::default());

        window.set_lcd_tokens(ModelRc::from(Rc::clone(&tokens_model)));
        window.set_lcd_expression_tokens(ModelRc::from(Rc::clone(&expression_tokens_model)));

        let controller = Self {
            state: Rc::new(RefCell::new(ControllerState {
                window: window.as_weak(),
                engine,
                clipboard,
                tokens_model,
                expression_tokens_model,
                last_presentation: None,
                active_keyboard_key: None,
                update_count: 0,
            })),
        };

        // Push the initial engine snapshot immediately onto the recessed LCD.
        controller.state.borrow_mut().sync_lcd(true);

        // Bind all 4x5 circular keypad button events to the engine + reactive LCD update loop.
        let button_controller = controller.clone();
        window.on_key_pressed(move |key| {
            button_controller.handle_slint_key(key);
        });

        // Bind root FocusScope keyboard press, release, and focus-loss events.
        let key_press_controller = controller.clone();
        window.on_keyboard_key_pressed(move |text, control, meta, alt, shift| {
            let modifiers = KeyModifiers {
                control,
                meta,
                alt,
                shift,
            };
            key_press_controller.handle_keyboard_press(text.as_str(), modifiers)
        });

        let key_release_controller = controller.clone();
        window.on_keyboard_key_released(move |text| {
            key_release_controller.handle_keyboard_release(text.as_str())
        });

        let focus_lost_controller = controller.clone();
        window.on_keyboard_focus_lost(move || {
            focus_lost_controller.handle_keyboard_focus_lost();
        });

        controller
    }

    /// Handles a Slint [`CalcKey`] event from `MainWindow::key-pressed`.
    ///
    /// Returns `true` if the LCD display presentation changed and was pushed to the window.
    pub fn handle_slint_key(&self, key: CalcKey) -> bool {
        match from_slint_key(key) {
            Some(keypad_key) => self.handle_key(keypad_key),
            None => false,
        }
    }

    /// Dispatches a semantic [`KeypadKey`] to the calculator engine and reactively updates
    /// the LCD display if the presentation changed.
    ///
    /// Returns `true` if the LCD was updated, or `false` if the key was a no-op or the
    /// window has been dropped.
    pub fn handle_key(&self, key: KeypadKey) -> bool {
        let mut state = self.state.borrow_mut();
        dispatch_keypad_key(&mut state.engine, key);
        state.sync_lcd(false)
    }

    /// Deletes the last entered character from the active operand (`Backspace`) and
    /// reactively synchronizes the LCD display.
    pub fn handle_backspace(&self) -> bool {
        let mut state = self.state.borrow_mut();
        state.engine.backspace();
        state.sync_lcd(false)
    }

    /// Copies the current calculator value (ungrouped plain decimal string) to the clipboard.
    ///
    /// Returns `Some(copied_text)` on success, or `None` if the calculator is in an error
    /// state or the clipboard write failed.
    pub fn copy_to_clipboard(&self) -> Option<String> {
        self.state.borrow_mut().copy_to_clipboard()
    }

    /// Reads plain text from the clipboard, parses it as a decimal number if valid,
    /// loads it into the calculator engine, and reactively updates the LCD display.
    ///
    /// Returns `true` if a valid number was pasted and updated the LCD display.
    pub fn paste_from_clipboard(&self) -> bool {
        self.state.borrow_mut().paste_from_clipboard()
    }

    /// Executes a mapped [`KeyboardAction`] directly against the engine/clipboard and
    /// reactively updates the LCD display.
    pub fn handle_keyboard_action(&self, action: KeyboardAction) -> bool {
        self.state.borrow_mut().execute_keyboard_action(action)
    }

    /// Handles a raw key-pressed event from `MainWindow::keyboard-key-pressed`.
    ///
    /// Returns `true` when the key matched a calculator mapping or copy/paste shortcut
    /// (so Slint accepts the event), or `false` when unmapped (so the OS handles it).
    pub fn handle_keyboard_press(&self, text: &str, modifiers: KeyModifiers) -> bool {
        let Some(action) = map_key_event(text, modifiers) else {
            return false;
        };

        let mut state = self.state.borrow_mut();
        state.set_active_keyboard_key(action.visual_keypad_key());
        state.execute_keyboard_action(action);
        true
    }

    /// Handles a raw key-released event from `MainWindow::keyboard-key-released`.
    ///
    /// Clears synchronized circular button depression when the active key is released.
    pub fn handle_keyboard_release(&self, text: &str) -> bool {
        let mut state = self.state.borrow_mut();
        let Some(active_key) = state.active_keyboard_key else {
            return false;
        };
        if should_clear_active_key_on_release(active_key, text) {
            state.set_active_keyboard_key(None);
            true
        } else {
            false
        }
    }

    /// Clears any visually depressed keyboard key when the calculator window loses focus.
    pub fn handle_keyboard_focus_lost(&self) {
        self.state.borrow_mut().set_active_keyboard_key(None);
    }

    /// Runs a custom mutation against the underlying [`CalculatorEngine`] and reactively
    /// synchronizes the LCD display afterward.
    pub fn update_engine<R>(&self, f: impl FnOnce(&mut CalculatorEngine) -> R) -> R {
        let mut state = self.state.borrow_mut();
        let output = f(&mut state.engine);
        state.sync_lcd(false);
        output
    }

    /// Provides read-only access to the underlying [`CalculatorEngine`].
    pub fn read_engine<R>(&self, f: impl FnOnce(&CalculatorEngine) -> R) -> R {
        let state = self.state.borrow();
        f(&state.engine)
    }

    /// Synchronizes the LCD display with the current engine state if it differs from the
    /// last pushed presentation.
    pub fn sync_lcd(&self) -> bool {
        self.state.borrow_mut().sync_lcd(false)
    }

    /// Returns the total number of reactive LCD updates pushed to the window (including
    /// the initial synchronization performed during attachment).
    pub fn update_count(&self) -> usize {
        self.state.borrow().update_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::CalcError;

    fn press_sequence(engine: &mut CalculatorEngine, keys: &[KeypadKey]) {
        for &key in keys {
            dispatch_keypad_key(engine, key);
        }
    }

    #[test]
    fn dispatch_keypad_key_covers_all_digits_operations_and_reference_equation() {
        let mut engine = CalculatorEngine::new();

        // 1,248 × 4 = 4,992
        press_sequence(
            &mut engine,
            &[
                KeypadKey::Digit1,
                KeypadKey::Digit2,
                KeypadKey::Digit4,
                KeypadKey::Digit8,
                KeypadKey::Multiply,
                KeypadKey::Digit4,
                KeypadKey::Equals,
            ],
        );
        assert_eq!(engine.display().line, "1,248 × 4 = 4,992");
        assert_eq!(engine.display().value, "4,992");

        // All remaining digits (0, 3, 5, 6, 7, 9) and +, -, ÷
        press_sequence(
            &mut engine,
            &[
                KeypadKey::Digit9,
                KeypadKey::Digit7,
                KeypadKey::Digit6,
                KeypadKey::Digit5,
                KeypadKey::Digit3,
                KeypadKey::Digit0,
            ],
        );
        assert_eq!(engine.display().value, "976,530");

        press_sequence(
            &mut engine,
            &[
                KeypadKey::AllClear,
                KeypadKey::Digit1,
                KeypadKey::Digit5,
                KeypadKey::Add,
                KeypadKey::Digit2,
                KeypadKey::Digit7,
                KeypadKey::Equals,
            ],
        );
        assert_eq!(engine.display().value, "42");

        press_sequence(
            &mut engine,
            &[
                KeypadKey::Subtract,
                KeypadKey::Digit1,
                KeypadKey::Digit2,
                KeypadKey::Equals,
            ],
        );
        assert_eq!(engine.display().value, "30");

        press_sequence(
            &mut engine,
            &[KeypadKey::Divide, KeypadKey::Digit6, KeypadKey::Equals],
        );
        assert_eq!(engine.display().value, "5");
    }

    #[test]
    fn dispatch_keypad_key_handles_functions_decimals_and_errors() {
        let mut engine = CalculatorEngine::new();

        // Decimal + ToggleSign: 3.5 -> -3.5
        press_sequence(
            &mut engine,
            &[
                KeypadKey::Digit3,
                KeypadKey::Decimal,
                KeypadKey::Digit5,
                KeypadKey::ToggleSign,
            ],
        );
        assert_eq!(engine.display().value, "-3.5");

        // Percent with pending addition: 200 + 10 % = 220
        press_sequence(
            &mut engine,
            &[
                KeypadKey::AllClear,
                KeypadKey::Digit2,
                KeypadKey::Digit0,
                KeypadKey::Digit0,
                KeypadKey::Add,
                KeypadKey::Digit1,
                KeypadKey::Digit0,
                KeypadKey::Percent,
                KeypadKey::Equals,
            ],
        );
        assert_eq!(engine.display().value, "220");

        // ClearEntry preserves pending operation: 12 + 34 C 5 = 17
        press_sequence(
            &mut engine,
            &[
                KeypadKey::AllClear,
                KeypadKey::Digit1,
                KeypadKey::Digit2,
                KeypadKey::Add,
                KeypadKey::Digit3,
                KeypadKey::Digit4,
                KeypadKey::ClearEntry,
                KeypadKey::Digit5,
                KeypadKey::Equals,
            ],
        );
        assert_eq!(engine.display().value, "17");

        // Division by zero enters Error state cleanly via Equals dispatch.
        press_sequence(
            &mut engine,
            &[
                KeypadKey::AllClear,
                KeypadKey::Digit8,
                KeypadKey::Divide,
                KeypadKey::Digit0,
                KeypadKey::Equals,
            ],
        );
        assert_eq!(engine.error(), Some(CalcError::DivisionByZero));
        assert_eq!(engine.display().value, "Error");

        // AllClear recovers cleanly.
        dispatch_keypad_key(&mut engine, KeypadKey::AllClear);
        assert_eq!(engine.error(), None);
        assert_eq!(engine.display().value, "0");
    }
}
