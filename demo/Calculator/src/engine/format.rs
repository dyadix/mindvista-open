//! Display formatting and LCD token utilities.
//!
//! Formats numeric operands and expressions with thousands separators
//! (e.g., `1,248 × 4 = 4,992`) while preserving in-progress decimal entry
//! formatting (trailing decimal points and fractional zeros) and producing
//! structured tokens so the UI can style operators differently from numbers.

use super::{Decimal, Operation};

/// Visual category of a token rendered on the calculator LCD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayTokenKind {
    /// Numeric operand or evaluated result (rendered in bright cyan).
    Number,
    /// Arithmetic or equals operator such as `+`, `-`, `×`, `÷`, `=` (rendered muted).
    Operator,
    /// Error label such as `Error` or `Overflow`.
    Error,
}

/// A single styled token in a formatted calculator LCD line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayToken {
    pub kind: DisplayTokenKind,
    pub text: String,
}

impl DisplayToken {
    /// Creates a numeric LCD token.
    pub fn number(text: impl Into<String>) -> Self {
        Self {
            kind: DisplayTokenKind::Number,
            text: text.into(),
        }
    }

    /// Creates an operator LCD token (`+`, `-`, `×`, `÷`, `=`).
    pub fn operator(text: impl Into<String>) -> Self {
        Self {
            kind: DisplayTokenKind::Operator,
            text: text.into(),
        }
    }

    /// Creates an error LCD token (`Error`, `Overflow`).
    pub fn error(text: impl Into<String>) -> Self {
        Self {
            kind: DisplayTokenKind::Error,
            text: text.into(),
        }
    }
}

/// Inserts ASCII comma thousands separators into the integer part of a numeric string.
///
/// - Preserves leading sign (`-` or `+`), trailing decimal point (`"1248."` -> `"1,248."`),
///   and fractional digits without adding commas after the decimal point
///   (`"1248.5000"` -> `"1,248.5000"`).
/// - Leaves non-numeric strings (such as `"Error"`, `"Overflow"`, or already-grouped
///   strings) unchanged.
pub fn format_number_str(raw: &str) -> String {
    if raw.is_empty() {
        return String::new();
    }

    let (sign, unsigned) = if let Some(rest) = raw.strip_prefix('-') {
        ("-", rest)
    } else if let Some(rest) = raw.strip_prefix('+') {
        ("+", rest)
    } else {
        ("", raw)
    };

    let (int_part, frac_with_dot) = match unsigned.find('.') {
        Some(idx) => (&unsigned[..idx], &unsigned[idx..]),
        None => (unsigned, ""),
    };

    let frac_digits = frac_with_dot.strip_prefix('.').unwrap_or("");
    if (int_part.is_empty() && frac_digits.is_empty())
        || !int_part.bytes().all(|b| b.is_ascii_digit())
        || !frac_digits.bytes().all(|b| b.is_ascii_digit())
    {
        return raw.to_string();
    }

    if int_part.len() <= 3 {
        return raw.to_string();
    }

    let comma_count = (int_part.len() - 1) / 3;
    let mut out = String::with_capacity(raw.len() + comma_count);
    out.push_str(sign);

    let rem = int_part.len() % 3;
    let first_group = if rem == 0 { 3 } else { rem };
    out.push_str(&int_part[..first_group]);

    let mut pos = first_group;
    while pos < int_part.len() {
        out.push(',');
        out.push_str(&int_part[pos..pos + 3]);
        pos += 3;
    }

    out.push_str(frac_with_dot);
    out
}

/// Formats a [`Decimal`] for calculator display with display rounding and
/// thousands separators (e.g., `1248` -> `"1,248"`).
pub fn format_decimal(value: Decimal) -> String {
    format_number_str(&value.to_display_string())
}

/// Formats a pending binary expression prefix (e.g., `"1,248 ×"`).
pub fn format_pending_expression(lhs: Decimal, op: Operation) -> String {
    format!("{} {}", format_decimal(lhs), op.symbol())
}

/// Formats a completed binary expression prefix (e.g., `"1,248 × 4 ="`).
pub fn format_completed_expression(lhs: Decimal, op: Operation, rhs: Decimal) -> String {
    format!(
        "{} {} {} =",
        format_decimal(lhs),
        op.symbol(),
        format_decimal(rhs)
    )
}

/// Formats a full inline calculation line (e.g., `"1,248 × 4 = 4,992"`).
pub fn format_completed_line(
    lhs: Decimal,
    op: Operation,
    rhs: Decimal,
    result: Decimal,
) -> String {
    format!(
        "{} {} {} = {}",
        format_decimal(lhs),
        op.symbol(),
        format_decimal(rhs),
        format_decimal(result)
    )
}

/// Builds LCD tokens for a standalone formatted value (e.g., `"1,248"`).
pub fn tokens_for_value(formatted_value: &str) -> Vec<DisplayToken> {
    vec![DisplayToken::number(formatted_value)]
}

/// Builds LCD tokens for a pending binary expression awaiting its second operand
/// (e.g., `1,248 ×`).
pub fn tokens_for_pending(lhs: Decimal, op: Operation) -> Vec<DisplayToken> {
    vec![
        DisplayToken::number(format_decimal(lhs)),
        DisplayToken::operator(op.symbol()),
    ]
}

/// Builds LCD tokens for an in-progress binary expression with an active second operand
/// (e.g., `1,248 × 4`).
pub fn tokens_for_active_binary(
    lhs: Decimal,
    op: Operation,
    formatted_rhs: &str,
) -> Vec<DisplayToken> {
    vec![
        DisplayToken::number(format_decimal(lhs)),
        DisplayToken::operator(op.symbol()),
        DisplayToken::number(formatted_rhs),
    ]
}

/// Builds LCD tokens for a completed calculation (e.g., `1,248 × 4 = 4,992`).
pub fn tokens_for_completed(
    lhs: Decimal,
    op: Operation,
    rhs: Decimal,
    result: Decimal,
) -> Vec<DisplayToken> {
    vec![
        DisplayToken::number(format_decimal(lhs)),
        DisplayToken::operator(op.symbol()),
        DisplayToken::number(format_decimal(rhs)),
        DisplayToken::operator("="),
        DisplayToken::number(format_decimal(result)),
    ]
}

/// Builds LCD tokens for an error state (e.g., `"Error"` or `"Overflow"`).
pub fn tokens_for_error(error_text: &str) -> Vec<DisplayToken> {
    vec![DisplayToken::error(error_text)]
}

/// Joins LCD tokens with single spaces to produce the rendered inline LCD string.
pub fn join_tokens(tokens: &[DisplayToken]) -> String {
    let mut out = String::new();
    for (idx, token) in tokens.iter().enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        out.push_str(&token.text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dec(s: &str) -> Decimal {
        s.parse().expect("valid decimal")
    }

    #[test]
    fn formats_integers_with_thousands_separators() {
        assert_eq!(format_number_str("0"), "0");
        assert_eq!(format_number_str("4"), "4");
        assert_eq!(format_number_str("42"), "42");
        assert_eq!(format_number_str("999"), "999");
        assert_eq!(format_number_str("1000"), "1,000");
        assert_eq!(format_number_str("1248"), "1,248");
        assert_eq!(format_number_str("4992"), "4,992");
        assert_eq!(format_number_str("123456"), "123,456");
        assert_eq!(format_number_str("1234567"), "1,234,567");
        assert_eq!(format_number_str("123456789012345"), "123,456,789,012,345");
    }

    #[test]
    fn formats_negative_and_decimal_numbers_without_grouping_fraction() {
        assert_eq!(format_number_str("-1"), "-1");
        assert_eq!(format_number_str("-999"), "-999");
        assert_eq!(format_number_str("-1000"), "-1,000");
        assert_eq!(format_number_str("-1248"), "-1,248");
        assert_eq!(format_number_str("-123456"), "-123,456");
        assert_eq!(format_number_str("-1234567"), "-1,234,567");

        assert_eq!(format_number_str("0."), "0.");
        assert_eq!(format_number_str("1248."), "1,248.");
        assert_eq!(format_number_str("-1248."), "-1,248.");
        assert_eq!(format_number_str("1248.50"), "1,248.50");
        assert_eq!(format_number_str("-1248.0050"), "-1,248.0050");
        assert_eq!(format_number_str("0.123456789"), "0.123456789");
        assert_eq!(format_number_str("1234567.890123"), "1,234,567.890123");
    }

    #[test]
    fn leaves_non_numeric_and_already_grouped_strings_unchanged() {
        assert_eq!(format_number_str(""), "");
        assert_eq!(format_number_str("Error"), "Error");
        assert_eq!(format_number_str("Overflow"), "Overflow");
        assert_eq!(format_number_str("1,248"), "1,248");
        assert_eq!(format_number_str("."), ".");
        assert_eq!(format_number_str("1.2.3"), "1.2.3");
    }

    #[test]
    fn formats_decimals_and_completed_expressions() {
        assert_eq!(format_decimal(dec("1248")), "1,248");
        assert_eq!(format_decimal(dec("4992")), "4,992");
        assert_eq!(format_decimal(dec("-1000000.25")), "-1,000,000.25");

        let one_third = dec("1").checked_div(dec("3")).unwrap();
        assert_eq!(format_decimal(one_third), "0.333333333333333");

        assert_eq!(
            format_pending_expression(dec("1248"), Operation::Multiply),
            "1,248 ×"
        );
        assert_eq!(
            format_completed_expression(dec("1248"), Operation::Multiply, dec("4")),
            "1,248 × 4 ="
        );
        assert_eq!(
            format_completed_line(dec("1248"), Operation::Multiply, dec("4"), dec("4992")),
            "1,248 × 4 = 4,992"
        );

        let tokens = tokens_for_completed(dec("1248"), Operation::Multiply, dec("4"), dec("4992"));
        assert_eq!(
            tokens,
            vec![
                DisplayToken::number("1,248"),
                DisplayToken::operator("×"),
                DisplayToken::number("4"),
                DisplayToken::operator("="),
                DisplayToken::number("4,992"),
            ]
        );
        assert_eq!(join_tokens(&tokens), "1,248 × 4 = 4,992");
    }
}
