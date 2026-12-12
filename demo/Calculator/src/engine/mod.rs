//! Core calculator engine and state machine module.
//!
//! Arithmetic operations, input state transitions, expression history,
//! and display formatting are implemented in this module.

pub mod decimal;
pub mod format;
pub mod history;

pub use decimal::{CalcError, DISPLAY_SIGNIFICANT_DIGITS, Decimal, ParseDecimalError};
pub use format::{
    DisplayToken, DisplayTokenKind, format_completed_expression, format_completed_line,
    format_decimal, format_number_str, format_pending_expression, join_tokens,
    tokens_for_active_binary, tokens_for_completed, tokens_for_error, tokens_for_pending,
    tokens_for_value,
};
pub use history::{DEFAULT_HISTORY_CAPACITY, ExpressionHistory, HistoryEntry};

/// Maximum number of digits accepted while entering a single operand.
pub const MAX_INPUT_DIGITS: usize = 15;

/// Supported binary arithmetic operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Add,
    Subtract,
    Multiply,
    Divide,
}

impl Operation {
    /// Returns the display symbol for the operation (`+`, `-`, `×`, `÷`).
    pub const fn symbol(self) -> &'static str {
        match self {
            Operation::Add => "+",
            Operation::Subtract => "-",
            Operation::Multiply => "×",
            Operation::Divide => "÷",
        }
    }

    /// Evaluates `lhs <op> rhs` using exact decimal arithmetic.
    pub fn apply(self, lhs: Decimal, rhs: Decimal) -> Result<Decimal, CalcError> {
        match self {
            Operation::Add => lhs.checked_add(rhs),
            Operation::Subtract => lhs.checked_sub(rhs),
            Operation::Multiply => lhs.checked_mul(rhs),
            Operation::Divide => lhs.checked_div(rhs),
        }
    }
}

/// Evaluates a single binary arithmetic operation (`lhs <op> rhs`).
pub fn compute(lhs: Decimal, op: Operation, rhs: Decimal) -> Result<Decimal, CalcError> {
    op.apply(lhs, rhs)
}

/// Snapshot of text and styled tokens rendered on the calculator LCD display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayState {
    /// Formatted expression prefix (e.g., `"1,248 ×"` or `"1,248 × 4 ="`).
    pub expression: String,
    /// Formatted primary value or error label (e.g., `"4,992"` or `"Error"`).
    pub value: String,
    /// Complete single-line formatted LCD text (e.g., `"1,248 × 4 = 4,992"`).
    pub line: String,
    /// Structured tokens matching `line`, allowing operators to render muted.
    pub tokens: Vec<DisplayToken>,
}

impl Default for DisplayState {
    fn default() -> Self {
        let tokens = tokens_for_value("0");
        Self {
            expression: String::new(),
            value: "0".to_string(),
            line: join_tokens(&tokens),
            tokens,
        }
    }
}

/// Stateful calculator engine coordinating input, operations, history, and formatting.
#[derive(Debug, Clone)]
pub struct CalculatorEngine {
    display: DisplayState,
    history: ExpressionHistory,
    input_buffer: String,
    current_value: Decimal,
    accumulator: Option<Decimal>,
    pending_op: Option<Operation>,
    last_repeat: Option<(Operation, Decimal)>,
    awaiting_operand: bool,
    just_evaluated: bool,
    replace_input_on_digit: bool,
    error: Option<CalcError>,
}

impl Default for CalculatorEngine {
    fn default() -> Self {
        Self::with_history_capacity(DEFAULT_HISTORY_CAPACITY)
    }
}

impl CalculatorEngine {
    /// Creates a new calculator engine initialized to `0` with default history capacity.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a new calculator engine retaining at most `capacity` history entries.
    pub fn with_history_capacity(capacity: usize) -> Self {
        Self {
            display: DisplayState::default(),
            history: ExpressionHistory::with_capacity(capacity),
            input_buffer: "0".to_string(),
            current_value: Decimal::ZERO,
            accumulator: None,
            pending_op: None,
            last_repeat: None,
            awaiting_operand: false,
            just_evaluated: false,
            replace_input_on_digit: false,
            error: None,
        }
    }

    /// Returns the current display snapshot.
    pub fn display(&self) -> &DisplayState {
        &self.display
    }

    /// Returns the recorded expression history.
    pub fn history(&self) -> &ExpressionHistory {
        &self.history
    }

    /// Clears all entries from the expression history without affecting the active calculation.
    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    /// Recalls a history entry by chronological `index` (`0` is oldest).
    ///
    /// - If no binary operation is pending (or the engine is in an error state),
    ///   restores the full completed equation (`lhs op rhs = result`) and repeat memory.
    /// - If a binary operation is currently pending, loads the entry's `result` as the
    ///   active right-hand operand.
    ///
    /// Returns the recalled [`Decimal`] result, or `None` if `index` is out of bounds.
    pub fn recall_history(&mut self, index: usize) -> Option<Decimal> {
        let entry = self.history.get(index)?.clone();
        Some(self.apply_recalled_entry(entry))
    }

    /// Recalls a history entry by reverse `offset` (`0` is most recent).
    ///
    /// Follows the same state-transition rules as [`Self::recall_history`].
    pub fn recall_recent_history(&mut self, offset: usize) -> Option<Decimal> {
        let entry = self.history.get_recent(offset)?.clone();
        Some(self.apply_recalled_entry(entry))
    }

    /// Returns the unformatted raw input buffer (without thousands separators).
    pub fn raw_input(&self) -> &str {
        &self.input_buffer
    }

    /// Returns the active arithmetic error, if the engine is currently in an error state.
    pub fn error(&self) -> Option<CalcError> {
        self.error
    }

    /// Returns the current exact internal operand/result value.
    pub fn current_value(&self) -> Decimal {
        self.current_value
    }

    /// Returns the currently queued binary operation, if any.
    pub fn pending_operation(&self) -> Option<Operation> {
        self.pending_op
    }

    /// Returns the stored `(operation, rhs)` pair used for repeated `=`, if any.
    pub fn last_repeat(&self) -> Option<(Operation, Decimal)> {
        self.last_repeat
    }

    /// All Clear (`AC`): resets the active calculator state back to `0`,
    /// clearing any pending operation, expression, repeated `=` memory, and errors
    /// while preserving expression history.
    pub fn all_clear(&mut self) {
        self.display = DisplayState::default();
        self.input_buffer = "0".to_string();
        self.current_value = Decimal::ZERO;
        self.accumulator = None;
        self.pending_op = None;
        self.last_repeat = None;
        self.awaiting_operand = false;
        self.just_evaluated = false;
        self.replace_input_on_digit = false;
        self.error = None;
    }

    /// Alias for [`Self::all_clear`], resetting the active calculator state back to its initial values.
    pub fn reset(&mut self) {
        self.all_clear();
    }

    /// Clear Entry (`C`): clears only the current entry to `0` while preserving
    /// any pending operation and accumulator.
    ///
    /// - If the engine is in an error state, clears the error and resets to `0`.
    /// - If a binary operation is pending, resets the active operand to `0` and
    ///   keeps the accumulator and expression intact so a replacement operand can be entered.
    /// - Otherwise, clears the current entry (and any completed evaluation expression)
    ///   back to `0`.
    pub fn clear_entry(&mut self) {
        if self.error.is_some() {
            self.all_clear();
            return;
        }

        self.current_value = Decimal::ZERO;
        self.input_buffer = "0".to_string();
        self.replace_input_on_digit = false;

        if self.pending_op.is_some() {
            self.awaiting_operand = true;
        } else {
            self.just_evaluated = false;
            self.last_repeat = None;
        }

        self.sync_entry_display();
    }

    /// Deletes the last entered character (`Backspace`) from the active operand.
    ///
    /// - If the engine is in an error state, clears the error and resets to `0`.
    /// - If awaiting a new operand (immediately after an operator), immediately after `=`,
    ///   or displaying a computed replacement value (e.g., after `%`), this is a no-op so
    ///   the pending accumulator or evaluated result is not corrupted.
    /// - Otherwise removes the trailing character from the active input buffer, falling
    ///   back to `"0"` when no digits remain (never leaving a bare `"-"` or `"-0"`).
    pub fn backspace(&mut self) {
        if self.error.is_some() {
            self.all_clear();
            return;
        }

        if self.awaiting_operand || self.just_evaluated || self.replace_input_on_digit {
            return;
        }

        if self.input_buffer == "0" {
            return;
        }

        self.input_buffer.pop();

        if self.input_buffer.is_empty() || self.input_buffer == "-" || self.input_buffer == "-0" {
            self.input_buffer = "0".to_string();
        } else if self.input_buffer == "-0." {
            self.input_buffer = "0.".to_string();
        }

        if let Ok(parsed) = self.input_buffer.parse::<Decimal>() {
            self.current_value = parsed;
            self.sync_entry_display();
        }
    }

    /// Appends a decimal digit (`0..=9`) to the active entry.
    ///
    /// If the engine is in an error state or has just finished evaluating `=`,
    /// entering a digit automatically begins a fresh calculation.
    pub fn input_digit(&mut self, digit: u8) {
        if digit > 9 {
            return;
        }

        if self.error.is_some() || self.just_evaluated {
            self.all_clear();
        }

        let ch = char::from(b'0' + digit);

        if self.awaiting_operand || self.replace_input_on_digit {
            self.input_buffer.clear();
            self.input_buffer.push(ch);
            self.awaiting_operand = false;
            self.replace_input_on_digit = false;
        } else if self.input_buffer == "0" {
            if digit != 0 {
                self.input_buffer.clear();
                self.input_buffer.push(ch);
            }
        } else if self.input_buffer == "-0" {
            if digit != 0 {
                self.input_buffer.clear();
                self.input_buffer.push('-');
                self.input_buffer.push(ch);
            }
        } else {
            let digit_count = self
                .input_buffer
                .bytes()
                .filter(|b| b.is_ascii_digit())
                .count();
            if digit_count >= MAX_INPUT_DIGITS {
                return;
            }
            self.input_buffer.push(ch);
        }

        if let Ok(parsed) = self.input_buffer.parse::<Decimal>() {
            self.current_value = parsed;
            self.sync_entry_display();
        }
    }

    /// Appends a decimal point (`.`) to the active entry.
    ///
    /// - Duplicate decimal points in the same operand are ignored.
    /// - Pressing `.` while awaiting a new operand, after `%`, after `=`, or in an
    ///   error state begins a fresh fractional entry starting with `"0."`.
    pub fn input_decimal_point(&mut self) {
        if self.error.is_some() || self.just_evaluated {
            self.all_clear();
        }

        if self.awaiting_operand || self.replace_input_on_digit {
            self.input_buffer = "0.".to_string();
            self.current_value = Decimal::ZERO;
            self.awaiting_operand = false;
            self.replace_input_on_digit = false;
            self.sync_entry_display();
            return;
        }

        if self.input_buffer.contains('.') {
            return;
        }

        let digit_count = self
            .input_buffer
            .bytes()
            .filter(|b| b.is_ascii_digit())
            .count();
        if digit_count >= MAX_INPUT_DIGITS {
            return;
        }

        self.input_buffer.push('.');
        self.sync_entry_display();
    }

    /// Toggles the sign (`±`) of the currently displayed value.
    ///
    /// - Ignored while in an error state or when the current value is zero (never displays `-0`).
    /// - Preserves in-progress decimal formatting (such as `"1,248."` → `"-1,248."` or `"1.50"` → `"-1.50"`).
    /// - If pressed immediately after an operator (`awaiting_operand`), negates the displayed
    ///   value as the second operand.
    /// - If pressed after `=`, negates the evaluated result and clears the stale expression line.
    pub fn toggle_sign(&mut self) {
        if self.error.is_some() || self.current_value.is_zero() {
            return;
        }

        self.current_value = self.current_value.negate();

        if self.awaiting_operand {
            self.awaiting_operand = false;
            self.replace_input_on_digit = true;
            self.input_buffer = self.current_value.to_display_string();
        } else if self.just_evaluated {
            self.input_buffer = self.current_value.to_display_string();
        } else if let Some(stripped) = self.input_buffer.strip_prefix('-') {
            self.input_buffer = stripped.to_string();
        } else {
            self.input_buffer.insert(0, '-');
        }

        self.sync_entry_display();
    }

    /// Converts the active entry as a percentage (`%`).
    ///
    /// Follows standard desktop calculator semantics:
    /// - With a pending `+` or `-` operation (`lhs ± rhs%`), computes `lhs × (rhs ÷ 100)`
    ///   (e.g., `200 + 10 % =` evaluates `200 + 20 = 220`).
    /// - With a pending `×` or `÷` operation, or with no pending operation, computes `rhs ÷ 100`
    ///   (e.g., `200 × 10 % =` evaluates `200 × 0.1 = 20`; standalone `50 %` evaluates `0.5`).
    /// - Ignored while in an error state.
    pub fn input_percent(&mut self) {
        if self.error.is_some() {
            return;
        }

        let hundred = Decimal::from(100_i64);
        let result = match (self.accumulator, self.pending_op) {
            (Some(lhs), Some(Operation::Add | Operation::Subtract)) => lhs
                .checked_mul(self.current_value)
                .and_then(|prod| prod.checked_div(hundred))
                .or_else(|_| {
                    self.current_value
                        .checked_div(hundred)
                        .and_then(|pct| lhs.checked_mul(pct))
                }),
            _ => self.current_value.checked_div(hundred),
        };

        match result {
            Ok(value) => {
                self.current_value = value;
                self.input_buffer = value.to_display_string();
                self.awaiting_operand = false;
                self.replace_input_on_digit = true;

                if self.pending_op.is_none() {
                    self.just_evaluated = false;
                    self.last_repeat = None;
                }

                self.sync_entry_display();
            }
            Err(err) => {
                let expr = match (self.accumulator, self.pending_op) {
                    (Some(lhs), Some(op)) => format!(
                        "{} {} {}%",
                        format_decimal(lhs),
                        op.symbol(),
                        format_decimal(self.current_value)
                    ),
                    _ => format!("{}%", format_decimal(self.current_value)),
                };
                self.enter_error(err, expr);
            }
        }
    }

    /// Sets the current operand directly to an exact [`Decimal`] value.
    ///
    /// Useful for programmatic inputs (e.g., pasted numbers or decimal operands).
    pub fn input_value(&mut self, value: Decimal) {
        if self.error.is_some() || self.just_evaluated {
            self.all_clear();
        }

        self.awaiting_operand = false;
        self.replace_input_on_digit = false;
        self.current_value = value;
        self.input_buffer = value.to_display_string();
        self.sync_entry_display();
    }

    /// Queues a binary arithmetic operation (`+`, `-`, `×`, `÷`).
    ///
    /// - If another operation is already pending and a second operand has been
    ///   entered, the pending operation is evaluated immediately (chaining) and
    ///   recorded in expression history.
    /// - If an operator is pressed immediately after another operator, the
    ///   pending operator is replaced without evaluating.
    /// - Ignored while in an error state until the calculator is reset or a new
    ///   number is entered.
    pub fn input_operation(&mut self, op: Operation) {
        if self.error.is_some() {
            return;
        }

        self.just_evaluated = false;
        self.replace_input_on_digit = false;
        self.last_repeat = None;

        if let (Some(lhs), Some(prev_op)) = (self.accumulator, self.pending_op) {
            if !self.awaiting_operand {
                let rhs = self.current_value;
                match prev_op.apply(lhs, rhs) {
                    Ok(result) => {
                        self.history
                            .push(HistoryEntry::new(lhs, prev_op, rhs, result));
                        self.accumulator = Some(result);
                        self.current_value = result;
                        self.input_buffer = result.to_display_string();
                        self.pending_op = Some(op);
                        self.awaiting_operand = true;
                        self.sync_entry_display();
                    }
                    Err(err) => {
                        let expr = format!(
                            "{} {} {}",
                            format_decimal(lhs),
                            prev_op.symbol(),
                            format_decimal(rhs)
                        );
                        self.enter_error(err, expr);
                    }
                }
                return;
            }

            // Replace pending operator before the second operand is entered.
            self.pending_op = Some(op);
            self.sync_entry_display();
            return;
        }

        self.input_buffer = self.current_value.to_display_string();
        self.accumulator = Some(self.current_value);
        self.pending_op = Some(op);
        self.awaiting_operand = true;
        self.sync_entry_display();
    }

    /// Evaluates the pending binary operation (`=`), records the result in
    /// expression history, and updates the display.
    ///
    /// Pressing `=` repeatedly after an evaluation re-applies the last operation
    /// and right-hand operand to the current result (e.g., `10 + 5 = =` yields `15`, then `20`).
    ///
    /// Returns the exact computed [`Decimal`] on success, or the [`CalcError`]
    /// (such as [`CalcError::DivisionByZero`]) if evaluation fails.
    pub fn evaluate(&mut self) -> Result<Decimal, CalcError> {
        if let Some(err) = self.error {
            return Err(err);
        }

        let (lhs, op, rhs) = if let (Some(lhs), Some(op)) = (self.accumulator, self.pending_op) {
            (lhs, op, self.current_value)
        } else if let Some((op, rhs)) = self.last_repeat {
            (self.current_value, op, rhs)
        } else {
            self.input_buffer = self.current_value.to_display_string();
            self.just_evaluated = true;
            self.replace_input_on_digit = false;
            self.sync_entry_display();
            return Ok(self.current_value);
        };

        match op.apply(lhs, rhs) {
            Ok(result) => {
                self.history.push(HistoryEntry::new(lhs, op, rhs, result));
                self.current_value = result;
                self.input_buffer = result.to_display_string();
                self.accumulator = None;
                self.pending_op = None;
                self.last_repeat = Some((op, rhs));
                self.awaiting_operand = false;
                self.just_evaluated = true;
                self.replace_input_on_digit = false;
                self.set_completed_display(lhs, op, rhs, result);
                Ok(result)
            }
            Err(err) => {
                self.enter_error(err, format_completed_expression(lhs, op, rhs));
                Err(err)
            }
        }
    }

    fn apply_recalled_entry(&mut self, entry: HistoryEntry) -> Decimal {
        if self.error.is_none() && self.pending_op.is_some() {
            self.current_value = entry.result;
            self.input_buffer = entry.result.to_display_string();
            self.awaiting_operand = false;
            self.replace_input_on_digit = true;
            self.sync_entry_display();
        } else {
            self.error = None;
            self.accumulator = None;
            self.pending_op = None;
            self.current_value = entry.result;
            self.input_buffer = entry.result.to_display_string();
            self.last_repeat = Some((entry.operation, entry.rhs));
            self.awaiting_operand = false;
            self.just_evaluated = true;
            self.replace_input_on_digit = false;
            self.set_completed_display(entry.lhs, entry.operation, entry.rhs, entry.result);
        }
        entry.result
    }

    fn sync_entry_display(&mut self) {
        let formatted_value = format_number_str(&self.input_buffer);
        let (expression, tokens) =
            if let (Some(lhs), Some(op)) = (self.accumulator, self.pending_op) {
                let expr = format_pending_expression(lhs, op);
                let toks = if self.awaiting_operand {
                    tokens_for_pending(lhs, op)
                } else {
                    tokens_for_active_binary(lhs, op, &formatted_value)
                };
                (expr, toks)
            } else {
                (String::new(), tokens_for_value(&formatted_value))
            };

        self.display = DisplayState {
            expression,
            value: formatted_value,
            line: join_tokens(&tokens),
            tokens,
        };
    }

    fn set_completed_display(
        &mut self,
        lhs: Decimal,
        op: Operation,
        rhs: Decimal,
        result: Decimal,
    ) {
        let tokens = tokens_for_completed(lhs, op, rhs, result);
        self.display = DisplayState {
            expression: format_completed_expression(lhs, op, rhs),
            value: format_decimal(result),
            line: join_tokens(&tokens),
            tokens,
        };
    }

    fn enter_error(&mut self, err: CalcError, expression: String) {
        let error_text = err.display_text();
        let tokens = tokens_for_error(error_text);
        self.error = Some(err);
        self.accumulator = None;
        self.pending_op = None;
        self.last_repeat = None;
        self.awaiting_operand = false;
        self.just_evaluated = false;
        self.replace_input_on_digit = false;
        self.current_value = Decimal::ZERO;
        self.input_buffer = "0".to_string();
        self.display = DisplayState {
            expression,
            value: error_text.to_string(),
            line: join_tokens(&tokens),
            tokens,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dec(s: &str) -> Decimal {
        s.parse().expect("valid test decimal")
    }

    fn enter_digits(engine: &mut CalculatorEngine, digits: &str) {
        for ch in digits.chars() {
            let d = ch.to_digit(10).expect("ASCII digit") as u8;
            engine.input_digit(d);
        }
    }

    #[test]
    fn initializes_to_zero() {
        let engine = CalculatorEngine::new();
        assert_eq!(engine.display().value, "0");
        assert!(engine.display().expression.is_empty());
        assert_eq!(engine.error(), None);
    }

    #[test]
    fn basic_four_operations_via_engine() {
        let mut engine = CalculatorEngine::new();

        // Addition: 15 + 27 = 42
        enter_digits(&mut engine, "15");
        engine.input_operation(Operation::Add);
        enter_digits(&mut engine, "27");
        assert_eq!(engine.evaluate(), Ok(dec("42")));
        assert_eq!(engine.display().value, "42");
        assert_eq!(engine.display().expression, "15 + 27 =");

        // Subtraction starting fresh after =: 100 - 37 = 63
        enter_digits(&mut engine, "100");
        engine.input_operation(Operation::Subtract);
        enter_digits(&mut engine, "37");
        assert_eq!(engine.evaluate(), Ok(dec("63")));
        assert_eq!(engine.display().value, "63");

        // Multiplication: 1,248 × 4 = 4,992
        enter_digits(&mut engine, "1248");
        engine.input_operation(Operation::Multiply);
        enter_digits(&mut engine, "4");
        assert_eq!(engine.evaluate(), Ok(dec("4992")));
        assert_eq!(engine.display().value, "4,992");
        assert_eq!(engine.display().expression, "1,248 × 4 =");
        assert_eq!(engine.display().line, "1,248 × 4 = 4,992");

        // Division: 4,992 ÷ 4 = 1,248
        engine.input_operation(Operation::Divide);
        enter_digits(&mut engine, "4");
        assert_eq!(engine.evaluate(), Ok(dec("1248")));
        assert_eq!(engine.display().value, "1,248");
        assert_eq!(engine.display().expression, "4,992 ÷ 4 =");
        assert_eq!(engine.display().line, "4,992 ÷ 4 = 1,248");
    }

    #[test]
    fn decimal_precision_operations_via_engine() {
        let mut engine = CalculatorEngine::new();

        // 0.1 + 0.2 == 0.3 exactly
        engine.input_value(dec("0.1"));
        engine.input_operation(Operation::Add);
        engine.input_value(dec("0.2"));
        assert_eq!(engine.evaluate(), Ok(dec("0.3")));
        assert_eq!(engine.display().value, "0.3");

        // 0.3 - 0.1 == 0.2 exactly
        engine.input_operation(Operation::Subtract);
        engine.input_value(dec("0.1"));
        assert_eq!(engine.evaluate(), Ok(dec("0.2")));
        assert_eq!(engine.display().value, "0.2");

        // 1 ÷ 3 × 3 == 1 on display thanks to internal guard precision
        engine.reset();
        engine.input_digit(1);
        engine.input_operation(Operation::Divide);
        engine.input_digit(3);
        engine.input_operation(Operation::Multiply);
        engine.input_digit(3);
        let result = engine.evaluate().unwrap();
        assert_eq!(result.to_display_string(), "1");
        assert_eq!(engine.display().value, "1");
    }

    #[test]
    fn chained_operations_and_operator_replacement() {
        let mut engine = CalculatorEngine::new();

        // 2 + 3 × 4 = 20 (immediate execution chaining)
        engine.input_digit(2);
        engine.input_operation(Operation::Add);
        engine.input_digit(3);
        engine.input_operation(Operation::Multiply);
        assert_eq!(engine.display().value, "5");
        assert_eq!(engine.display().expression, "5 ×");
        engine.input_digit(4);
        assert_eq!(engine.evaluate(), Ok(dec("20")));
        assert_eq!(engine.display().value, "20");

        // Operator replacement before entering second operand: 10 + -> - 4 = 6
        engine.reset();
        enter_digits(&mut engine, "10");
        engine.input_operation(Operation::Add);
        engine.input_operation(Operation::Subtract);
        assert_eq!(engine.pending_operation(), Some(Operation::Subtract));
        assert_eq!(engine.display().expression, "10 -");
        engine.input_digit(4);
        assert_eq!(engine.evaluate(), Ok(dec("6")));
    }

    #[test]
    fn division_by_zero_enters_error_state_and_recovers() {
        let mut engine = CalculatorEngine::new();

        engine.input_digit(8);
        engine.input_operation(Operation::Divide);
        engine.input_digit(0);
        assert_eq!(engine.evaluate(), Err(CalcError::DivisionByZero));
        assert_eq!(engine.error(), Some(CalcError::DivisionByZero));
        assert_eq!(engine.display().value, "Error");
        assert_eq!(engine.display().expression, "8 ÷ 0 =");

        // Operators are ignored while in error state.
        engine.input_operation(Operation::Add);
        assert_eq!(engine.error(), Some(CalcError::DivisionByZero));
        assert_eq!(engine.evaluate(), Err(CalcError::DivisionByZero));

        // Entering a digit recovers cleanly into a new calculation.
        engine.input_digit(7);
        assert_eq!(engine.error(), None);
        assert_eq!(engine.display().value, "7");
        assert!(engine.display().expression.is_empty());

        // Chained division by zero also enters error state cleanly.
        engine.input_operation(Operation::Divide);
        engine.input_digit(0);
        engine.input_operation(Operation::Add);
        assert_eq!(engine.error(), Some(CalcError::DivisionByZero));
        assert_eq!(engine.display().value, "Error");

        // Reset clears error state.
        engine.reset();
        assert_eq!(engine.error(), None);
        assert_eq!(engine.display().value, "0");
    }

    #[test]
    fn stateless_compute_helper() {
        assert_eq!(compute(dec("6"), Operation::Add, dec("7")), Ok(dec("13")));
        assert_eq!(compute(dec("6"), Operation::Subtract, dec("7")), Ok(dec("-1")));
        assert_eq!(compute(dec("6"), Operation::Multiply, dec("7")), Ok(dec("42")));
        assert_eq!(compute(dec("42"), Operation::Divide, dec("7")), Ok(dec("6")));
        assert_eq!(
            compute(dec("42"), Operation::Divide, Decimal::ZERO),
            Err(CalcError::DivisionByZero)
        );
    }

    #[test]
    fn overflow_and_implicit_second_operand_handling() {
        let mut engine = CalculatorEngine::new();

        // Pressing = immediately after an operator applies the operand to itself (5 + = -> 10).
        engine.input_digit(5);
        engine.input_operation(Operation::Add);
        assert_eq!(engine.evaluate(), Ok(dec("10")));
        assert_eq!(engine.display().value, "10");

        // Overflow enters error state and displays "Overflow".
        engine.reset();
        engine.input_value(dec("9999999999999999999999999999"));
        engine.input_operation(Operation::Multiply);
        enter_digits(&mut engine, "10");
        assert_eq!(engine.evaluate(), Err(CalcError::Overflow));
        assert_eq!(engine.error(), Some(CalcError::Overflow));
        assert_eq!(engine.display().value, "Overflow");

        // Leading zeros collapse cleanly and invalid digits are ignored.
        engine.reset();
        engine.input_digit(0);
        engine.input_digit(0);
        engine.input_digit(12);
        assert_eq!(engine.display().value, "0");
    }

    #[test]
    fn decimal_point_entry_and_edge_cases() {
        let mut engine = CalculatorEngine::new();

        // Leading decimal point produces "0." and ignores duplicate dots.
        engine.input_decimal_point();
        assert_eq!(engine.display().value, "0.");
        assert_eq!(engine.current_value(), Decimal::ZERO);
        engine.input_decimal_point();
        assert_eq!(engine.display().value, "0.");

        // Fractional zeros remain visible during entry.
        engine.input_digit(0);
        assert_eq!(engine.display().value, "0.0");
        engine.input_digit(5);
        assert_eq!(engine.display().value, "0.05");
        assert_eq!(engine.current_value(), dec("0.05"));

        // Duplicate decimal point mid-number is ignored.
        engine.input_decimal_point();
        engine.input_digit(2);
        assert_eq!(engine.display().value, "0.052");

        // Decimal point after operator starts second operand with "0.".
        engine.all_clear();
        engine.input_digit(5);
        engine.input_decimal_point();
        assert_eq!(engine.display().value, "5.");
        engine.input_operation(Operation::Add);
        assert_eq!(engine.display().value, "5");
        assert_eq!(engine.display().expression, "5 +");
        engine.input_decimal_point();
        assert_eq!(engine.display().value, "0.");
        engine.input_digit(5);
        assert_eq!(engine.evaluate(), Ok(dec("5.5")));
        assert_eq!(engine.display().value, "5.5");
        assert_eq!(engine.display().expression, "5 + 0.5 =");

        // Decimal point after `=` begins a fresh calculation.
        engine.input_decimal_point();
        assert_eq!(engine.display().value, "0.");
        assert!(engine.display().expression.is_empty());
        engine.input_digit(2);
        assert_eq!(engine.display().value, "0.2");

        // Decimal point recovers from error state cleanly.
        engine.input_operation(Operation::Divide);
        engine.input_digit(0);
        assert_eq!(engine.evaluate(), Err(CalcError::DivisionByZero));
        engine.input_decimal_point();
        assert_eq!(engine.error(), None);
        assert_eq!(engine.display().value, "0.");
        assert!(engine.display().expression.is_empty());

        // Decimal point is ignored once MAX_INPUT_DIGITS digits are entered.
        engine.all_clear();
        enter_digits(&mut engine, "123456789012345");
        engine.input_decimal_point();
        assert_eq!(engine.display().value, "123,456,789,012,345");
        assert_eq!(engine.raw_input(), "123456789012345");
    }

    #[test]
    fn toggle_sign_behavior_across_states() {
        let mut engine = CalculatorEngine::new();

        // Zero never becomes -0.
        engine.toggle_sign();
        assert_eq!(engine.display().value, "0");
        assert_eq!(engine.current_value(), Decimal::ZERO);

        // Toggle sign on integer and back.
        enter_digits(&mut engine, "42");
        engine.toggle_sign();
        assert_eq!(engine.display().value, "-42");
        assert_eq!(engine.current_value(), dec("-42"));
        engine.toggle_sign();
        assert_eq!(engine.display().value, "42");
        assert_eq!(engine.current_value(), dec("42"));

        // Preserves in-progress trailing decimal point and fractional zeros.
        engine.all_clear();
        enter_digits(&mut engine, "12");
        engine.input_decimal_point();
        engine.toggle_sign();
        assert_eq!(engine.display().value, "-12.");
        engine.input_digit(5);
        engine.input_digit(0);
        assert_eq!(engine.display().value, "-12.50");
        engine.toggle_sign();
        assert_eq!(engine.display().value, "12.50");

        // Negating second operand: 10 + 5 ± = 5.
        engine.all_clear();
        enter_digits(&mut engine, "10");
        engine.input_operation(Operation::Add);
        engine.input_digit(5);
        engine.toggle_sign();
        assert_eq!(engine.display().value, "-5");
        assert_eq!(engine.evaluate(), Ok(dec("5")));
        assert_eq!(engine.display().expression, "10 + -5 =");

        // Negating immediately after operator: 10 + ± = 0.
        engine.all_clear();
        enter_digits(&mut engine, "10");
        engine.input_operation(Operation::Add);
        engine.toggle_sign();
        assert_eq!(engine.display().value, "-10");
        assert_eq!(engine.evaluate(), Ok(Decimal::ZERO));
        assert_eq!(engine.display().expression, "10 + -10 =");

        // Negating immediately after operator then typing a new operand replaces it: 10 + ± 5 = 15.
        engine.all_clear();
        enter_digits(&mut engine, "10");
        engine.input_operation(Operation::Add);
        engine.toggle_sign();
        engine.input_digit(5);
        assert_eq!(engine.evaluate(), Ok(dec("15")));

        // Negating after `=` clears stale expression and still allows follow-up ops or fresh entry.
        engine.toggle_sign();
        assert_eq!(engine.display().value, "-15");
        assert!(engine.display().expression.is_empty());
        engine.input_operation(Operation::Add);
        engine.input_digit(5);
        assert_eq!(engine.evaluate(), Ok(dec("-10")));

        // Ignored while in error state.
        engine.input_operation(Operation::Divide);
        engine.input_digit(0);
        assert_eq!(engine.evaluate(), Err(CalcError::DivisionByZero));
        engine.toggle_sign();
        assert_eq!(engine.error(), Some(CalcError::DivisionByZero));
        assert_eq!(engine.display().value, "Error");
    }

    #[test]
    fn percentage_standalone_and_with_all_operations() {
        let mut engine = CalculatorEngine::new();

        // Standalone percentage: 50 % -> 0.5, repeated % -> 0.005.
        enter_digits(&mut engine, "50");
        engine.input_percent();
        assert_eq!(engine.display().value, "0.5");
        assert_eq!(engine.current_value(), dec("0.5"));
        engine.input_percent();
        assert_eq!(engine.display().value, "0.005");

        // Typing a digit after % starts a fresh entry instead of appending.
        engine.input_digit(8);
        assert_eq!(engine.display().value, "8");

        // Addition with percentage: 200 + 10 % = 220.
        engine.all_clear();
        enter_digits(&mut engine, "200");
        engine.input_operation(Operation::Add);
        enter_digits(&mut engine, "10");
        engine.input_percent();
        assert_eq!(engine.display().value, "20");
        assert_eq!(engine.display().expression, "200 +");
        assert_eq!(engine.evaluate(), Ok(dec("220")));
        assert_eq!(engine.display().expression, "200 + 20 =");

        // Subtraction with percentage: 200 - 15 % = 170.
        engine.all_clear();
        enter_digits(&mut engine, "200");
        engine.input_operation(Operation::Subtract);
        enter_digits(&mut engine, "15");
        engine.input_percent();
        assert_eq!(engine.display().value, "30");
        assert_eq!(engine.evaluate(), Ok(dec("170")));

        // Multiplication with percentage: 200 × 10 % = 20.
        engine.all_clear();
        enter_digits(&mut engine, "200");
        engine.input_operation(Operation::Multiply);
        enter_digits(&mut engine, "10");
        engine.input_percent();
        assert_eq!(engine.display().value, "0.1");
        assert_eq!(engine.evaluate(), Ok(dec("20")));

        // Division with percentage: 200 ÷ 50 % = 400.
        engine.all_clear();
        enter_digits(&mut engine, "200");
        engine.input_operation(Operation::Divide);
        enter_digits(&mut engine, "50");
        engine.input_percent();
        assert_eq!(engine.display().value, "0.5");
        assert_eq!(engine.evaluate(), Ok(dec("400")));

        // Chaining directly after %: 200 + 10 % × 2 = 440.
        engine.all_clear();
        enter_digits(&mut engine, "200");
        engine.input_operation(Operation::Add);
        enter_digits(&mut engine, "10");
        engine.input_percent();
        engine.input_operation(Operation::Multiply);
        assert_eq!(engine.display().value, "220");
        assert_eq!(engine.display().expression, "220 ×");
        engine.input_digit(2);
        assert_eq!(engine.evaluate(), Ok(dec("440")));

        // Percentage after `=` divides result by 100 and clears stale expression.
        engine.input_percent();
        assert_eq!(engine.display().value, "4.4");
        assert!(engine.display().expression.is_empty());
        assert_eq!(engine.last_repeat(), None);

        // Percentage overflow enters error state cleanly.
        engine.all_clear();
        engine.input_value(dec("9999999999999999999999999999"));
        engine.input_operation(Operation::Add);
        enter_digits(&mut engine, "1000");
        engine.input_percent();
        assert_eq!(engine.error(), Some(CalcError::Overflow));
        assert_eq!(engine.display().value, "Overflow");

        // Ignored while in error state.
        engine.input_percent();
        assert_eq!(engine.error(), Some(CalcError::Overflow));
    }

    #[test]
    fn clear_entry_vs_all_clear() {
        let mut engine = CalculatorEngine::new();

        // C on first operand clears only current entry.
        enter_digits(&mut engine, "123");
        engine.clear_entry();
        assert_eq!(engine.display().value, "0");
        assert_eq!(engine.current_value(), Decimal::ZERO);

        // C on second operand preserves accumulator, pending op, and expression: 10 + 55 C 5 = 15.
        enter_digits(&mut engine, "10");
        engine.input_operation(Operation::Add);
        enter_digits(&mut engine, "55");
        engine.clear_entry();
        assert_eq!(engine.display().value, "0");
        assert_eq!(engine.display().expression, "10 +");
        assert_eq!(engine.pending_operation(), Some(Operation::Add));
        engine.input_digit(5);
        assert_eq!(engine.evaluate(), Ok(dec("15")));

        // C after `=` clears displayed result, expression, and repeat memory.
        engine.clear_entry();
        assert_eq!(engine.display().value, "0");
        assert!(engine.display().expression.is_empty());
        assert_eq!(engine.last_repeat(), None);
        assert_eq!(engine.evaluate(), Ok(Decimal::ZERO));

        // C mid-division allows replacing operator without triggering division by zero.
        enter_digits(&mut engine, "10");
        engine.input_operation(Operation::Divide);
        enter_digits(&mut engine, "55");
        engine.clear_entry();
        engine.input_operation(Operation::Add);
        assert_eq!(engine.error(), None);
        assert_eq!(engine.display().expression, "10 +");
        engine.input_digit(4);
        assert_eq!(engine.evaluate(), Ok(dec("14")));

        // C recovers from error state cleanly.
        engine.input_operation(Operation::Divide);
        engine.input_digit(0);
        assert_eq!(engine.evaluate(), Err(CalcError::DivisionByZero));
        engine.clear_entry();
        assert_eq!(engine.error(), None);
        assert_eq!(engine.display().value, "0");
        assert!(engine.display().expression.is_empty());

        // AC clears accumulator, pending operation, expression, and repeat memory completely.
        enter_digits(&mut engine, "10");
        engine.input_operation(Operation::Multiply);
        engine.input_digit(3);
        assert_eq!(engine.evaluate(), Ok(dec("30")));
        engine.input_operation(Operation::Add);
        engine.input_digit(7);
        engine.all_clear();
        assert_eq!(engine.display().value, "0");
        assert!(engine.display().expression.is_empty());
        assert_eq!(engine.pending_operation(), None);
        assert_eq!(engine.last_repeat(), None);
        assert_eq!(engine.error(), None);
    }

    #[test]
    fn repeated_equals_across_operations_and_transitions() {
        let mut engine = CalculatorEngine::new();

        // Repeated addition: 10 + 5 = 15, = 20, = 25.
        enter_digits(&mut engine, "10");
        engine.input_operation(Operation::Add);
        engine.input_digit(5);
        assert_eq!(engine.evaluate(), Ok(dec("15")));
        assert_eq!(engine.display().expression, "10 + 5 =");
        assert_eq!(engine.evaluate(), Ok(dec("20")));
        assert_eq!(engine.display().value, "20");
        assert_eq!(engine.display().expression, "15 + 5 =");
        assert_eq!(engine.evaluate(), Ok(dec("25")));
        assert_eq!(engine.display().value, "25");
        assert_eq!(engine.display().expression, "20 + 5 =");

        // Repeated subtraction into negative numbers: 10 - 3 = 7, = 4, = 1, = -2.
        engine.all_clear();
        enter_digits(&mut engine, "10");
        engine.input_operation(Operation::Subtract);
        engine.input_digit(3);
        assert_eq!(engine.evaluate(), Ok(dec("7")));
        assert_eq!(engine.evaluate(), Ok(dec("4")));
        assert_eq!(engine.evaluate(), Ok(dec("1")));
        assert_eq!(engine.evaluate(), Ok(dec("-2")));

        // Repeated multiplication: 2 × 3 = 6, = 18, = 54.
        engine.all_clear();
        engine.input_digit(2);
        engine.input_operation(Operation::Multiply);
        engine.input_digit(3);
        assert_eq!(engine.evaluate(), Ok(dec("6")));
        assert_eq!(engine.evaluate(), Ok(dec("18")));
        assert_eq!(engine.evaluate(), Ok(dec("54")));

        // Repeated division: 80 ÷ 2 = 40, = 20, = 10, = 5.
        engine.all_clear();
        enter_digits(&mut engine, "80");
        engine.input_operation(Operation::Divide);
        engine.input_digit(2);
        assert_eq!(engine.evaluate(), Ok(dec("40")));
        assert_eq!(engine.evaluate(), Ok(dec("20")));
        assert_eq!(engine.evaluate(), Ok(dec("10")));
        assert_eq!(engine.evaluate(), Ok(dec("5")));

        // Implicit second operand then repeated =: 3 × = 9, = 27.
        engine.all_clear();
        engine.input_digit(3);
        engine.input_operation(Operation::Multiply);
        assert_eq!(engine.evaluate(), Ok(dec("9")));
        assert_eq!(engine.display().expression, "3 × 3 =");
        assert_eq!(engine.evaluate(), Ok(dec("27")));
        assert_eq!(engine.display().expression, "9 × 3 =");

        // Chained operation then repeated = repeats only the final operation: 2 + 3 × 4 = 20, = 80.
        engine.all_clear();
        engine.input_digit(2);
        engine.input_operation(Operation::Add);
        engine.input_digit(3);
        engine.input_operation(Operation::Multiply);
        engine.input_digit(4);
        assert_eq!(engine.evaluate(), Ok(dec("20")));
        assert_eq!(engine.evaluate(), Ok(dec("80")));
        assert_eq!(engine.display().expression, "20 × 4 =");

        // Repeated = after toggle_sign applies stored op+rhs to negated value: 10 + 5 = 15, ± -> -15, = -> -10.
        engine.all_clear();
        enter_digits(&mut engine, "10");
        engine.input_operation(Operation::Add);
        engine.input_digit(5);
        assert_eq!(engine.evaluate(), Ok(dec("15")));
        engine.toggle_sign();
        assert_eq!(engine.evaluate(), Ok(dec("-10")));
        assert_eq!(engine.display().expression, "-15 + 5 =");

        // Entering a new digit clears repeat memory; pressing = alone keeps the entered number.
        engine.input_digit(7);
        assert_eq!(engine.last_repeat(), None);
        assert_eq!(engine.evaluate(), Ok(dec("7")));
        assert_eq!(engine.display().value, "7");

        // Standalone = normalizes trailing decimal point.
        engine.all_clear();
        engine.input_digit(5);
        engine.input_decimal_point();
        assert_eq!(engine.evaluate(), Ok(dec("5")));
        assert_eq!(engine.display().value, "5");

        // Repeated = triggering overflow enters error state and clears repeat memory.
        engine.all_clear();
        enter_digits(&mut engine, "10000000000");
        engine.input_operation(Operation::Multiply);
        enter_digits(&mut engine, "10000000000");
        assert_eq!(engine.evaluate(), Ok(dec("100000000000000000000")));
        assert_eq!(engine.evaluate(), Err(CalcError::Overflow));
        assert_eq!(engine.error(), Some(CalcError::Overflow));
        assert_eq!(engine.last_repeat(), None);
    }

    #[test]
    fn thousands_separated_display_progression_for_reference_equation() {
        let mut engine = CalculatorEngine::new();

        // Typing 1,248 inserts comma dynamically as the 4th digit arrives.
        engine.input_digit(1);
        assert_eq!(engine.display().value, "1");
        assert_eq!(engine.display().line, "1");
        engine.input_digit(2);
        assert_eq!(engine.display().value, "12");
        engine.input_digit(4);
        assert_eq!(engine.display().value, "124");
        engine.input_digit(8);
        assert_eq!(engine.display().value, "1,248");
        assert_eq!(engine.display().line, "1,248");
        assert_eq!(engine.display().tokens, vec![DisplayToken::number("1,248")]);

        // Pressing × shows pending expression with muted operator token.
        engine.input_operation(Operation::Multiply);
        assert_eq!(engine.display().expression, "1,248 ×");
        assert_eq!(engine.display().value, "1,248");
        assert_eq!(engine.display().line, "1,248 ×");
        assert_eq!(
            engine.display().tokens,
            vec![DisplayToken::number("1,248"), DisplayToken::operator("×")]
        );

        // Entering second operand 4 shows full in-progress expression.
        engine.input_digit(4);
        assert_eq!(engine.display().expression, "1,248 ×");
        assert_eq!(engine.display().value, "4");
        assert_eq!(engine.display().line, "1,248 × 4");
        assert_eq!(
            engine.display().tokens,
            vec![
                DisplayToken::number("1,248"),
                DisplayToken::operator("×"),
                DisplayToken::number("4"),
            ]
        );

        // Evaluating = produces `1,248 × 4 = 4,992` with muted × and = tokens.
        assert_eq!(engine.evaluate(), Ok(dec("4992")));
        assert_eq!(engine.display().expression, "1,248 × 4 =");
        assert_eq!(engine.display().value, "4,992");
        assert_eq!(engine.display().line, "1,248 × 4 = 4,992");
        assert_eq!(
            engine.display().tokens,
            vec![
                DisplayToken::number("1,248"),
                DisplayToken::operator("×"),
                DisplayToken::number("4"),
                DisplayToken::operator("="),
                DisplayToken::number("4,992"),
            ]
        );

        // Repeated = formats large results cleanly: 4,992 × 4 = 19,968.
        assert_eq!(engine.evaluate(), Ok(dec("19968")));
        assert_eq!(engine.display().expression, "4,992 × 4 =");
        assert_eq!(engine.display().value, "19,968");
        assert_eq!(engine.display().line, "4,992 × 4 = 19,968");
    }

    #[test]
    fn thousands_formatting_with_negatives_decimals_and_clear_entry() {
        let mut engine = CalculatorEngine::new();

        // Decimal entry with thousands separator preserves trailing dot and zeros.
        enter_digits(&mut engine, "1248");
        engine.input_decimal_point();
        assert_eq!(engine.display().value, "1,248.");
        assert_eq!(engine.display().line, "1,248.");
        engine.toggle_sign();
        assert_eq!(engine.display().value, "-1,248.");
        assert_eq!(engine.display().line, "-1,248.");
        engine.input_digit(5);
        engine.input_digit(0);
        assert_eq!(engine.display().value, "-1,248.50");
        assert_eq!(engine.display().line, "-1,248.50");

        // Adding a large second operand formats both sides; C drops only the second operand.
        engine.input_operation(Operation::Add);
        assert_eq!(engine.display().expression, "-1,248.5 +");
        assert_eq!(engine.display().line, "-1,248.5 +");
        enter_digits(&mut engine, "10000");
        assert_eq!(engine.display().value, "10,000");
        assert_eq!(engine.display().line, "-1,248.5 + 10,000");
        engine.clear_entry();
        assert_eq!(engine.display().value, "0");
        assert_eq!(engine.display().expression, "-1,248.5 +");
        assert_eq!(engine.display().line, "-1,248.5 +");
        enter_digits(&mut engine, "2248");
        engine.input_decimal_point();
        engine.input_digit(5);
        assert_eq!(engine.evaluate(), Ok(dec("1000")));
        assert_eq!(engine.display().line, "-1,248.5 + 2,248.5 = 1,000");
    }

    #[test]
    fn expression_history_records_evaluations_chains_and_preserves_across_ac() {
        let mut engine = CalculatorEngine::with_history_capacity(3);
        assert!(engine.history().is_empty());

        // Standalone = does not record a history entry.
        enter_digits(&mut engine, "42");
        assert_eq!(engine.evaluate(), Ok(dec("42")));
        assert!(engine.history().is_empty());

        // Evaluate 1,248 × 4 = 4,992.
        enter_digits(&mut engine, "1248");
        engine.input_operation(Operation::Multiply);
        enter_digits(&mut engine, "4");
        assert_eq!(engine.evaluate(), Ok(dec("4992")));
        assert_eq!(engine.history().len(), 1);
        assert_eq!(
            engine.history().latest().unwrap().formatted_line(),
            "1,248 × 4 = 4,992"
        );

        // AC clears active state but preserves expression history.
        engine.all_clear();
        assert_eq!(engine.display().line, "0");
        assert_eq!(engine.history().len(), 1);

        // Chained operation records both intermediate and final evaluations:
        // 1,000 + 250 × 2 = 2,500 -> history gets `1,000 + 250 = 1,250` and `1,250 × 2 = 2,500`.
        enter_digits(&mut engine, "1000");
        engine.input_operation(Operation::Add);
        enter_digits(&mut engine, "250");
        engine.input_operation(Operation::Multiply);
        enter_digits(&mut engine, "2");
        assert_eq!(engine.evaluate(), Ok(dec("2500")));
        assert_eq!(engine.history().len(), 3);
        let lines: Vec<String> = engine
            .history()
            .entries()
            .iter()
            .map(HistoryEntry::formatted_line)
            .collect();
        assert_eq!(
            lines,
            vec![
                "1,248 × 4 = 4,992",
                "1,000 + 250 = 1,250",
                "1,250 × 2 = 2,500",
            ]
        );

        // Errors are not added to expression history.
        engine.input_operation(Operation::Divide);
        engine.input_digit(0);
        assert_eq!(engine.evaluate(), Err(CalcError::DivisionByZero));
        assert_eq!(engine.display().line, "Error");
        assert_eq!(engine.display().expression, "2,500 ÷ 0 =");
        assert_eq!(engine.history().len(), 3);

        // Next successful calculation evicts the oldest entry (capacity = 3).
        enter_digits(&mut engine, "5000");
        engine.input_operation(Operation::Subtract);
        enter_digits(&mut engine, "1000");
        assert_eq!(engine.evaluate(), Ok(dec("4000")));
        assert_eq!(engine.history().len(), 3);
        let recent_lines: Vec<String> = engine
            .history()
            .recent()
            .map(HistoryEntry::formatted_line)
            .collect();
        assert_eq!(
            recent_lines,
            vec![
                "5,000 - 1,000 = 4,000",
                "1,250 × 2 = 2,500",
                "1,000 + 250 = 1,250",
            ]
        );

        // clear_history clears history without disturbing the active display.
        engine.clear_history();
        assert!(engine.history().is_empty());
        assert_eq!(engine.display().line, "5,000 - 1,000 = 4,000");
    }

    #[test]
    fn recalling_history_entries_when_idle_or_mid_expression() {
        let mut engine = CalculatorEngine::new();

        // Populate two entries.
        enter_digits(&mut engine, "1248");
        engine.input_operation(Operation::Multiply);
        enter_digits(&mut engine, "4");
        assert_eq!(engine.evaluate(), Ok(dec("4992")));

        enter_digits(&mut engine, "100");
        engine.input_operation(Operation::Add);
        enter_digits(&mut engine, "25");
        assert_eq!(engine.evaluate(), Ok(dec("125")));

        // Out-of-bounds recall returns None without mutating state.
        assert_eq!(engine.recall_history(99), None);
        assert_eq!(engine.display().line, "100 + 25 = 125");

        // Recall oldest entry while idle restores full equation and repeat memory.
        assert_eq!(engine.recall_history(0), Some(dec("4992")));
        assert_eq!(engine.display().expression, "1,248 × 4 =");
        assert_eq!(engine.display().value, "4,992");
        assert_eq!(engine.display().line, "1,248 × 4 = 4,992");
        assert_eq!(engine.last_repeat(), Some((Operation::Multiply, dec("4"))));

        // Pressing = repeats the recalled operation: 4,992 × 4 = 19,968.
        assert_eq!(engine.evaluate(), Ok(dec("19968")));
        assert_eq!(engine.display().line, "4,992 × 4 = 19,968");

        // Recall mid-expression loads the recalled result as the second operand.
        engine.all_clear();
        enter_digits(&mut engine, "1000");
        engine.input_operation(Operation::Add);
        assert_eq!(engine.recall_recent_history(1), Some(dec("125")));
        assert_eq!(engine.display().expression, "1,000 +");
        assert_eq!(engine.display().value, "125");
        assert_eq!(engine.display().line, "1,000 + 125");
        assert_eq!(engine.evaluate(), Ok(dec("1125")));
        assert_eq!(engine.display().line, "1,000 + 125 = 1,125");
    }

    #[test]
    fn backspace_edits_active_entry_and_respects_state_boundaries() {
        let mut engine = CalculatorEngine::new();

        // Backspace on initial 0 is a no-op.
        engine.backspace();
        assert_eq!(engine.display().value, "0");

        // Multi-digit integer deletion updates thousands separators and falls back to 0.
        enter_digits(&mut engine, "1248");
        assert_eq!(engine.display().value, "1,248");
        engine.backspace();
        assert_eq!(engine.display().value, "124");
        assert_eq!(engine.current_value(), dec("124"));
        engine.backspace();
        assert_eq!(engine.display().value, "12");
        engine.backspace();
        assert_eq!(engine.display().value, "1");
        engine.backspace();
        assert_eq!(engine.display().value, "0");
        assert_eq!(engine.current_value(), Decimal::ZERO);

        // Decimal point and fractional digits delete cleanly.
        enter_digits(&mut engine, "12");
        engine.input_decimal_point();
        enter_digits(&mut engine, "5");
        assert_eq!(engine.display().value, "12.5");
        engine.backspace();
        assert_eq!(engine.display().value, "12.");
        assert_eq!(engine.current_value(), dec("12"));
        engine.backspace();
        assert_eq!(engine.display().value, "12");

        // Negative single-digit and -0.x values never leave bare "-" or "-0".
        engine.all_clear();
        enter_digits(&mut engine, "7");
        engine.toggle_sign();
        assert_eq!(engine.display().value, "-7");
        engine.backspace();
        assert_eq!(engine.display().value, "0");
        assert_eq!(engine.raw_input(), "0");

        engine.all_clear();
        engine.input_decimal_point();
        enter_digits(&mut engine, "5");
        engine.toggle_sign();
        assert_eq!(engine.display().value, "-0.5");
        engine.backspace();
        assert_eq!(engine.display().value, "0.");
        assert_eq!(engine.raw_input(), "0.");
        engine.backspace();
        assert_eq!(engine.display().value, "0");

        // Mid-expression: no-op immediately after operator, edits second operand once typed.
        engine.all_clear();
        enter_digits(&mut engine, "50");
        engine.input_operation(Operation::Add);
        engine.backspace();
        assert_eq!(engine.display().line, "50 +");

        enter_digits(&mut engine, "25");
        engine.backspace();
        assert_eq!(engine.display().line, "50 + 2");
        assert_eq!(engine.evaluate(), Ok(dec("52")));

        // After evaluation (=), backspace does not mutate the evaluated result.
        engine.backspace();
        assert_eq!(engine.display().line, "50 + 2 = 52");
        assert_eq!(engine.current_value(), dec("52"));

        // After error (division by zero), backspace clears the error back to 0.
        engine.all_clear();
        enter_digits(&mut engine, "8");
        engine.input_operation(Operation::Divide);
        enter_digits(&mut engine, "0");
        assert_eq!(engine.evaluate(), Err(CalcError::DivisionByZero));
        engine.backspace();
        assert_eq!(engine.error(), None);
        assert_eq!(engine.display().value, "0");
    }
}
