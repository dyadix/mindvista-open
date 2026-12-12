//! Slint UI integration module.
//!
//! Bridges the compiled `.slint` interface with the Rust `engine` and `theme` modules.

use crate::engine::CalculatorEngine;
use crate::theme::WINDOW_TITLE;

slint::include_modules!();

/// Initializes and runs the main calculator window.
pub fn run() -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    let engine = CalculatorEngine::new();

    window.set_window_title(WINDOW_TITLE.into());
    window.set_display_text(engine.display().value.clone().into());

    window.run()
}
