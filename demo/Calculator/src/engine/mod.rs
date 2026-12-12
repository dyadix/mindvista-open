//! Core calculator engine and state machine module.
//!
//! Arithmetic operations, input state transitions, expression history,
//! and display formatting are implemented in this module.

pub mod decimal;

pub use decimal::{CalcError, DISPLAY_SIGNIFICANT_DIGITS, Decimal, ParseDecimalError};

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

/// Snapshot of text rendered on the calculator LCD display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayState {
    pub expression: String,
    pub value: String,
}

impl Default for DisplayState {
    fn default() -> Self {
        Self {
            expression: String::new(),
            value: "0".to_string(),
        }
    }
}

/// Stateful calculator engine coordinating input, operations, and formatting.
#[derive(Debug, Clone)]
pub struct CalculatorEngine {
    display: DisplayState,
    input_buffer: String,
    current_value: Decimal,
    accumulator: Option<Decimal>,
    pending_op: Option<Operation>,
    awaiting_operand: bool,
    just_evaluated: bool,
    error: Option<CalcError>,
}

impl Default for CalculatorEngine {
    fn default() -> Self {
        Self {
            display: DisplayState::default(),
            input_buffer: "0".to_string(),
            current_value: Decimal::ZERO,
            accumulator: None,
            pending_op: None,
            awaiting_operand: false,
            just_evaluated: false,
            error: None,
        }
    }
}

impl CalculatorEngine {
    /// Creates a new calculator engine initialized to `0`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the current display snapshot.
    pub fn display(&self) -> &DisplayState {
        &self.display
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

    /// Resets the calculator state back to its initial values.
    pub fn reset(&mut self) {
        *self = Self::default();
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
            self.reset();
        }

        let ch = char::from(b'0' + digit);

        if self.awaiting_operand {
            self.input_buffer.clear();
            self.input_buffer.push(ch);
            self.awaiting_operand = false;
        } else if self.input_buffer == "0" {
            if digit != 0 {
                self.input_buffer.clear();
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
            self.display.value = self.input_buffer.clone();
        }
    }

    /// Sets the current operand directly to an exact [`Decimal`] value.
    ///
    /// Useful for programmatic inputs (e.g., pasted numbers or decimal operands).
    pub fn input_value(&mut self, value: Decimal) {
        if self.error.is_some() || self.just_evaluated {
            self.reset();
        }

        self.awaiting_operand = false;
        self.current_value = value;
        self.input_buffer = value.to_display_string();
        self.display.value = self.input_buffer.clone();
    }

    /// Queues a binary arithmetic operation (`+`, `-`, `×`, `÷`).
    ///
    /// - If another operation is already pending and a second operand has been
    ///   entered, the pending operation is evaluated immediately (chaining).
    /// - If an operator is pressed immediately after another operator, the
    ///   pending operator is replaced without evaluating.
    /// - Ignored while in an error state until the calculator is reset or a new
    ///   number is entered.
    pub fn input_operation(&mut self, op: Operation) {
        if self.error.is_some() {
            return;
        }

        self.just_evaluated = false;

        if let (Some(lhs), Some(prev_op)) = (self.accumulator, self.pending_op) {
            if !self.awaiting_operand {
                match prev_op.apply(lhs, self.current_value) {
                    Ok(result) => {
                        self.accumulator = Some(result);
                        self.current_value = result;
                        self.input_buffer = result.to_display_string();
                        self.pending_op = Some(op);
                        self.awaiting_operand = true;
                        self.display.value = self.input_buffer.clone();
                        self.display.expression =
                            format!("{} {}", result.to_display_string(), op.symbol());
                    }
                    Err(err) => {
                        let expr = format!(
                            "{} {} {}",
                            lhs.to_display_string(),
                            prev_op.symbol(),
                            self.current_value.to_display_string()
                        );
                        self.enter_error(err, expr);
                    }
                }
                return;
            }

            // Replace pending operator before the second operand is entered.
            self.pending_op = Some(op);
            self.display.expression = format!("{} {}", lhs.to_display_string(), op.symbol());
            return;
        }

        self.accumulator = Some(self.current_value);
        self.pending_op = Some(op);
        self.awaiting_operand = true;
        self.display.expression =
            format!("{} {}", self.current_value.to_display_string(), op.symbol());
    }

    /// Evaluates the pending binary operation (`=`) and updates the display.
    ///
    /// Returns the exact computed [`Decimal`] on success, or the [`CalcError`]
    /// (such as [`CalcError::DivisionByZero`]) if evaluation fails.
    pub fn evaluate(&mut self) -> Result<Decimal, CalcError> {
        if let Some(err) = self.error {
            return Err(err);
        }

        let (Some(lhs), Some(op)) = (self.accumulator, self.pending_op) else {
            return Ok(self.current_value);
        };

        let rhs = self.current_value;
        let expr = format!(
            "{} {} {} =",
            lhs.to_display_string(),
            op.symbol(),
            rhs.to_display_string()
        );

        match op.apply(lhs, rhs) {
            Ok(result) => {
                self.current_value = result;
                self.input_buffer = result.to_display_string();
                self.accumulator = None;
                self.pending_op = None;
                self.awaiting_operand = false;
                self.just_evaluated = true;
                self.display.expression = expr;
                self.display.value = self.input_buffer.clone();
                Ok(result)
            }
            Err(err) => {
                self.enter_error(err, expr);
                Err(err)
            }
        }
    }

    fn enter_error(&mut self, err: CalcError, expression: String) {
        self.error = Some(err);
        self.accumulator = None;
        self.pending_op = None;
        self.awaiting_operand = false;
        self.just_evaluated = false;
        self.current_value = Decimal::ZERO;
        self.input_buffer = "0".to_string();
        self.display.expression = expression;
        self.display.value = err.display_text().to_string();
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

        // Multiplication: 1248 × 4 = 4992
        enter_digits(&mut engine, "1248");
        engine.input_operation(Operation::Multiply);
        enter_digits(&mut engine, "4");
        assert_eq!(engine.evaluate(), Ok(dec("4992")));
        assert_eq!(engine.display().value, "4992");
        assert_eq!(engine.display().expression, "1248 × 4 =");

        // Division: 4992 ÷ 4 = 1248
        engine.input_operation(Operation::Divide);
        enter_digits(&mut engine, "4");
        assert_eq!(engine.evaluate(), Ok(dec("1248")));
        assert_eq!(engine.display().value, "1248");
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
}
