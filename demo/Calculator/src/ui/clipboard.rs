//! Cross-platform clipboard integration and numeric copy/paste formatting for CALC-01 PRO.
//!
//! Uses [`arboard`] for native system clipboard access on Linux, macOS, and Windows,
//! with a graceful in-memory fallback when no display server or OS clipboard is available
//! (such as headless CI environments).

use std::cell::RefCell;
use std::rc::Rc;

use crate::engine::{CalculatorEngine, Decimal};

/// Abstraction over platform clipboard text read/write operations.
pub trait ClipboardBackend {
    /// Reads plain UTF-8 text from the clipboard.
    fn get_text(&mut self) -> Result<String, String>;

    /// Writes plain UTF-8 text to the clipboard.
    fn set_text(&mut self, text: &str) -> Result<(), String>;
}

/// Cross-platform OS clipboard backed by [`arboard::Clipboard`].
///
/// The underlying `arboard::Clipboard` handle is initialized lazily and kept alive so
/// clipboard contents remain accessible to other applications on X11 while CALC-01 PRO
/// is running. If the host environment has no accessible clipboard (e.g., headless test
/// runners), operations transparently fall back to an in-process buffer without panicking.
pub struct SystemClipboard {
    native: Option<arboard::Clipboard>,
    fallback: Option<String>,
}

impl Default for SystemClipboard {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemClipboard {
    /// Creates a new lazily-initialized cross-platform system clipboard handle.
    pub fn new() -> Self {
        Self {
            native: None,
            fallback: None,
        }
    }

    fn ensure_native(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.native.is_none() {
            self.native = arboard::Clipboard::new().ok();
        }
        self.native.as_mut()
    }
}

impl ClipboardBackend for SystemClipboard {
    fn get_text(&mut self) -> Result<String, String> {
        if let Some(clipboard) = self.ensure_native() {
            match clipboard.get_text() {
                Ok(text) => return Ok(text),
                Err(err) => {
                    if let Some(cached) = &self.fallback {
                        return Ok(cached.clone());
                    }
                    return Err(err.to_string());
                }
            }
        }

        self.fallback
            .clone()
            .ok_or_else(|| "System clipboard unavailable".to_string())
    }

    fn set_text(&mut self, text: &str) -> Result<(), String> {
        self.fallback = Some(text.to_string());
        if let Some(clipboard) = self.ensure_native() {
            let _ = clipboard.set_text(text.to_string());
        }
        Ok(())
    }
}

/// Deterministic in-memory clipboard implementation for automated tests.
#[derive(Debug, Clone, Default)]
pub struct MemoryClipboard {
    contents: Rc<RefCell<Option<String>>>,
}

impl MemoryClipboard {
    /// Creates an empty in-memory clipboard.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an in-memory clipboard pre-populated with `text`.
    pub fn with_text(text: impl Into<String>) -> Self {
        Self {
            contents: Rc::new(RefCell::new(Some(text.into()))),
        }
    }

    /// Returns a snapshot of the current clipboard contents.
    pub fn contents(&self) -> Option<String> {
        self.contents.borrow().clone()
    }

    /// Replaces the clipboard contents directly.
    pub fn set_contents(&self, text: Option<String>) {
        *self.contents.borrow_mut() = text;
    }
}

impl ClipboardBackend for MemoryClipboard {
    fn get_text(&mut self) -> Result<String, String> {
        self.contents
            .borrow()
            .clone()
            .ok_or_else(|| "Clipboard is empty".to_string())
    }

    fn set_text(&mut self, text: &str) -> Result<(), String> {
        *self.contents.borrow_mut() = Some(text.to_string());
        Ok(())
    }
}

/// Extracts the plain, ungrouped numeric string suitable for copying to the OS clipboard.
///
/// Returns `None` when the calculator is in an error state so invalid labels such as
/// `"Error"` or `"Overflow"` do not overwrite the user's clipboard.
pub fn format_clipboard_value(engine: &CalculatorEngine) -> Option<String> {
    if engine.error().is_some() {
        return None;
    }
    Some(engine.current_value().to_display_string())
}

/// Parses clipboard text into an exact [`Decimal`] value suitable for pasting.
///
/// Supports:
/// - Leading/trailing whitespace and newlines
/// - Optional leading `+`, `-`, or Unicode minus (`−` U+2212, `–` U+2013)
/// - Grouped thousands separators (`,`, `_`, or spaces in `1,234,567` / `1 234 567` form)
/// - Integer, fractional (`.5`, `12.`), and scientific notation (`1.5e3`, `2.5E-2`)
///
/// Returns `None` for empty strings, non-numeric text, multi-token expressions,
/// malformed grouping (such as `"1,23"`), or out-of-range magnitudes.
pub fn parse_clipboard_decimal(text: &str) -> Option<Decimal> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Normalize optional leading sign (including Unicode minus/en-dash).
    let (negative, rest) = if let Some(s) = trimmed.strip_prefix('-') {
        (true, s)
    } else if let Some(s) = trimmed.strip_prefix('−') {
        (true, s)
    } else if let Some(s) = trimmed.strip_prefix('–') {
        (true, s)
    } else if let Some(s) = trimmed.strip_prefix('+') {
        (false, s)
    } else {
        (false, trimmed)
    };

    if rest.is_empty() {
        return None;
    }

    // Split optional scientific exponent (`e` or `E`).
    let (mantissa_part, exponent): (&str, i32) =
        if let Some(exp_idx) = rest.find(['e', 'E']) {
            let (m, e_with_marker) = rest.split_at(exp_idx);
            let exp_str = &e_with_marker[1..];
            let exp_str_norm = exp_str
                .strip_prefix('−')
                .map(|s| format!("-{s}"))
                .unwrap_or_else(|| exp_str.to_string());
            if exp_str_norm.is_empty()
                || exp_str_norm == "+"
                || exp_str_norm == "-"
                || !exp_str_norm
                    .strip_prefix(['+', '-'])
                    .unwrap_or(&exp_str_norm)
                    .bytes()
                    .all(|b| b.is_ascii_digit())
            {
                return None;
            }
            let parsed_exp: i32 = exp_str_norm.parse().ok()?;
            // Guard against huge exponents before expanding.
            if !(-60..=60).contains(&parsed_exp) {
                return None;
            }
            (m, parsed_exp)
        } else {
            (rest, 0)
        };

    // Split integer and fractional parts on `.`.
    let mut dot_parts = mantissa_part.split('.');
    let raw_int = dot_parts.next().unwrap_or("");
    let raw_frac = dot_parts.next();
    if dot_parts.next().is_some() {
        return None;
    }

    let clean_int = strip_valid_thousands_separators(raw_int)?;
    let clean_frac = match raw_frac {
        Some(f) => {
            if !f.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            f
        }
        None => "",
    };

    if clean_int.is_empty() && clean_frac.is_empty() {
        return None;
    }

    // Reconstruct a plain decimal string (expanding scientific exponent if present).
    let plain = build_plain_decimal(negative, &clean_int, clean_frac, exponent)?;
    plain.parse::<Decimal>().ok()
}

/// Validates and strips thousands separators (`,`, `_`, or space/NBSP/thin-space) from
/// an integer digit sequence.
fn strip_valid_thousands_separators(raw_int: &str) -> Option<String> {
    if raw_int.is_empty() {
        return Some(String::new());
    }

    if raw_int.bytes().all(|b| b.is_ascii_digit()) {
        return Some(raw_int.to_string());
    }

    // Identify the separator kind used in the integer part (must be consistent).
    let mut sep_char: Option<char> = None;
    for ch in raw_int.chars() {
        if ch.is_ascii_digit() {
            continue;
        }
        if matches!(ch, ',' | '_' | ' ' | '\u{00a0}' | '\u{2009}') {
            if let Some(prev) = sep_char {
                if prev != ch {
                    return None;
                }
            } else {
                sep_char = Some(ch);
            }
        } else {
            return None;
        }
    }

    let sep = sep_char?;
    let groups: Vec<&str> = raw_int.split(sep).collect();
    if groups.len() < 2 {
        return None;
    }

    // Underscores are allowed in Rust-style digit grouping as long as no group is empty.
    if sep == '_' {
        if groups.iter().any(|g| g.is_empty()) {
            return None;
        }
        return Some(groups.concat());
    }

    // Commas and spaces must follow strict 1..=3 leading digits + 3-digit groups.
    let first = groups[0];
    if first.is_empty() || first.len() > 3 {
        return None;
    }
    if groups[1..].iter().any(|g| g.len() != 3) {
        return None;
    }

    Some(groups.concat())
}

/// Applies a decimal exponent `10^exponent` to `int_digits.frac_digits` and produces
/// a plain ASCII decimal string parseable by [`Decimal::from_str`].
fn build_plain_decimal(
    negative: bool,
    int_digits: &str,
    frac_digits: &str,
    exponent: i32,
) -> Option<String> {
    let mut digits = String::with_capacity(int_digits.len() + frac_digits.len());
    digits.push_str(int_digits);
    digits.push_str(frac_digits);

    let decimal_pos = int_digits.len() as i32 + exponent;

    if digits.bytes().all(|b| b == b'0') {
        return Some("0".to_string());
    }

    let mut out = String::new();
    if negative {
        out.push('-');
    }

    if decimal_pos <= 0 {
        let leading_zeros = (-decimal_pos) as usize;
        if leading_zeros > 40 {
            return None;
        }
        out.push_str("0.");
        for _ in 0..leading_zeros {
            out.push('0');
        }
        out.push_str(&digits);
    } else if (decimal_pos as usize) >= digits.len() {
        let trailing_zeros = (decimal_pos as usize) - digits.len();
        if trailing_zeros > 40 {
            return None;
        }
        out.push_str(&digits);
        for _ in 0..trailing_zeros {
            out.push('0');
        }
    } else {
        let split = decimal_pos as usize;
        out.push_str(&digits[..split]);
        out.push('.');
        out.push_str(&digits[split..]);
    }

    // Guard total length before passing to Decimal::from_str.
    if out.len() > 80 {
        return None;
    }

    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Operation;

    fn dec(s: &str) -> Decimal {
        s.parse().expect("valid decimal")
    }

    #[test]
    fn parses_plain_grouped_unicode_minus_and_scientific_clipboard_numbers() {
        assert_eq!(parse_clipboard_decimal("42"), Some(dec("42")));
        assert_eq!(parse_clipboard_decimal("  -3.5 \n"), Some(dec("-3.5")));
        assert_eq!(parse_clipboard_decimal("+12.75"), Some(dec("12.75")));
        assert_eq!(parse_clipboard_decimal(".5"), Some(dec("0.5")));
        assert_eq!(parse_clipboard_decimal("12."), Some(dec("12")));
        assert_eq!(parse_clipboard_decimal("−4,992"), Some(dec("-4992")));
        assert_eq!(parse_clipboard_decimal("–1,248.25"), Some(dec("-1248.25")));
        assert_eq!(
            parse_clipboard_decimal("1,234,567.89"),
            Some(dec("1234567.89"))
        );
        assert_eq!(parse_clipboard_decimal("1 248.5"), Some(dec("1248.5")));
        assert_eq!(parse_clipboard_decimal("1\u{00a0}000"), Some(dec("1000")));
        assert_eq!(parse_clipboard_decimal("1_000_000"), Some(dec("1000000")));
        assert_eq!(parse_clipboard_decimal("1.5e3"), Some(dec("1500")));
        assert_eq!(parse_clipboard_decimal("2.5E-2"), Some(dec("0.025")));
        assert_eq!(parse_clipboard_decimal("-0e5"), Some(Decimal::ZERO));
    }

    #[test]
    fn rejects_invalid_or_out_of_range_clipboard_text() {
        for bad in [
            "",
            "   ",
            "-",
            ".",
            "hello",
            "12 + 34",
            "1,23",
            "12,34,567",
            "1,234 567",
            "12 34",
            "1..2",
            "1e",
            "1e+",
            "1e999",
            "NaN",
            "Infinity",
        ] {
            assert_eq!(
                parse_clipboard_decimal(bad),
                None,
                "expected `{bad}` to be rejected"
            );
        }
    }

    #[test]
    fn formats_engine_value_for_clipboard_and_skips_errors() {
        let mut engine = CalculatorEngine::new();
        assert_eq!(format_clipboard_value(&engine).as_deref(), Some("0"));

        engine.input_value(dec("1248"));
        engine.input_operation(Operation::Multiply);
        engine.input_value(dec("4"));
        engine.evaluate().unwrap();
        assert_eq!(format_clipboard_value(&engine).as_deref(), Some("4992"));

        // Division by zero enters Error state -> copy returns None.
        engine.all_clear();
        engine.input_value(dec("8"));
        engine.input_operation(Operation::Divide);
        engine.input_value(Decimal::ZERO);
        assert!(engine.evaluate().is_err());
        assert_eq!(format_clipboard_value(&engine), None);
    }

    #[test]
    fn memory_clipboard_round_trips_text() {
        let mut clip = MemoryClipboard::new();
        assert!(clip.get_text().is_err());
        clip.set_text("4992").unwrap();
        assert_eq!(clip.get_text().unwrap(), "4992");
        assert_eq!(clip.contents().as_deref(), Some("4992"));
    }
}
