//! Reactive UI controller bridging Slint button events, [`CalculatorEngine`],
//! and the recessed dot-matrix LCD display.
//!
//! Owns the shared calculator state behind an `Rc<RefCell<...>>` and updates the
//! `MainWindow` LCD token models and scalar properties in place whenever an input
//! action changes the display presentation.

use std::cell::RefCell;
use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, VecModel, Weak};

use crate::engine::{CalculatorEngine, Operation};
use crate::ui::keypad::KeypadKey;
use crate::ui::lcd::LcdPresentation;
use crate::ui::{CalcKey, LcdToken, MainWindow, from_slint_key, to_slint_token_vec};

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
    tokens_model: Rc<VecModel<LcdToken>>,
    expression_tokens_model: Rc<VecModel<LcdToken>>,
    last_presentation: Option<LcdPresentation>,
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
}

/// Reactive controller connecting [`MainWindow`] button callbacks to [`CalculatorEngine`]
/// and in-place Slint LCD updates.
///
/// Cloning a `CalculatorController` shares the same underlying engine and reactive LCD
/// binding. Holding only a [`Weak<MainWindow>`] prevents reference cycles when the
/// window registers callbacks that capture a clone of the controller.
#[derive(Clone)]
pub struct CalculatorController {
    state: Rc<RefCell<ControllerState>>,
}

impl CalculatorController {
    /// Creates a new controller with a fresh [`CalculatorEngine`] and wires it to `window`.
    pub fn new(window: &MainWindow) -> Self {
        Self::with_engine(window, CalculatorEngine::new())
    }

    /// Wires an existing [`CalculatorEngine`] to `window`, installs persistent reactive
    /// LCD token models, synchronizes the initial display state, and connects
    /// `MainWindow::on_key_pressed`.
    pub fn with_engine(window: &MainWindow, engine: CalculatorEngine) -> Self {
        let tokens_model = Rc::new(VecModel::default());
        let expression_tokens_model = Rc::new(VecModel::default());

        window.set_lcd_tokens(ModelRc::from(Rc::clone(&tokens_model)));
        window.set_lcd_expression_tokens(ModelRc::from(Rc::clone(&expression_tokens_model)));

        let controller = Self {
            state: Rc::new(RefCell::new(ControllerState {
                window: window.as_weak(),
                engine,
                tokens_model,
                expression_tokens_model,
                last_presentation: None,
                update_count: 0,
            })),
        };

        // Push the initial engine snapshot immediately onto the recessed LCD.
        controller.state.borrow_mut().sync_lcd(true);

        // Bind all 4x5 circular keypad button events to the engine + reactive LCD update loop.
        let handler_controller = controller.clone();
        window.on_key_pressed(move |key| {
            handler_controller.handle_slint_key(key);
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
