//! Core calculator engine and state machine module.
//!
//! Arithmetic operations, input state transitions, expression history,
//! and display formatting are implemented in this module.

/// Supported binary arithmetic operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Add,
    Subtract,
    Multiply,
    Divide,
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
#[derive(Debug, Default, Clone)]
pub struct CalculatorEngine {
    display: DisplayState,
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

    /// Resets the calculator state back to its initial values.
    pub fn reset(&mut self) {
        self.display = DisplayState::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initializes_to_zero() {
        let engine = CalculatorEngine::new();
        assert_eq!(engine.display().value, "0");
        assert!(engine.display().expression.is_empty());
    }
}
