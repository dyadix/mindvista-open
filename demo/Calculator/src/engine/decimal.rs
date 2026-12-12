//! Exact base-10 fixed-precision decimal arithmetic.
//!
//! Avoids binary IEEE-754 floating-point inaccuracies (such as `0.1 + 0.2 != 0.3`)
//! while providing up to 28 significant decimal digits of internal precision,
//! half-up rounding, and explicit division-by-zero and overflow reporting.

use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

/// Maximum number of significant decimal digits stored internally.
pub const MAX_DIGITS: u32 = 28;

/// Maximum number of fractional digits stored internally.
pub const MAX_SCALE: u32 = 28;

/// Default maximum significant digits shown on the calculator display when
/// rounding non-terminating fractional results (e.g., `1 ÷ 3`).
pub const DISPLAY_SIGNIFICANT_DIGITS: u32 = 15;

/// Largest representable unsigned mantissa (`10^28 - 1`).
const MAX_MANTISSA: u128 = 9_999_999_999_999_999_999_999_999_999;

/// Arithmetic errors produced by calculator operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalcError {
    /// Attempted to divide by zero.
    DivisionByZero,
    /// Result exceeded the representable numeric range.
    Overflow,
}

impl CalcError {
    /// Short label suitable for display on the calculator LCD.
    pub fn display_text(self) -> &'static str {
        match self {
            CalcError::DivisionByZero => "Error",
            CalcError::Overflow => "Overflow",
        }
    }
}

impl fmt::Display for CalcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CalcError::DivisionByZero => f.write_str("Cannot divide by zero"),
            CalcError::Overflow => f.write_str("Numeric overflow"),
        }
    }
}

impl std::error::Error for CalcError {}

/// Errors produced when parsing a string into a [`Decimal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseDecimalError {
    /// Input string was empty or syntactically invalid.
    InvalidFormat,
    /// Input number exceeded the representable precision or magnitude.
    OutOfRange,
}

impl fmt::Display for ParseDecimalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseDecimalError::InvalidFormat => f.write_str("Invalid decimal format"),
            ParseDecimalError::OutOfRange => f.write_str("Decimal value out of range"),
        }
    }
}

impl std::error::Error for ParseDecimalError {}

/// Exact base-10 decimal value stored in normalized form: `mantissa * 10^(-scale)`.
///
/// Invariants:
/// - `mantissa.unsigned_abs() <= MAX_MANTISSA` (at most 28 decimal digits)
/// - `scale <= MAX_SCALE`
/// - If `mantissa == 0`, then `scale == 0`
/// - If `scale > 0`, then `mantissa % 10 != 0` (no trailing fractional zeros)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Decimal {
    mantissa: i128,
    scale: u32,
}

impl Default for Decimal {
    fn default() -> Self {
        Self::ZERO
    }
}

impl Decimal {
    /// The additive identity `0`.
    pub const ZERO: Self = Self {
        mantissa: 0,
        scale: 0,
    };

    /// The multiplicative identity `1`.
    pub const ONE: Self = Self {
        mantissa: 1,
        scale: 0,
    };

    /// Creates a normalized [`Decimal`] from a signed mantissa and decimal scale.
    pub fn from_parts(mantissa: i128, scale: u32) -> Result<Self, CalcError> {
        if mantissa == 0 {
            return Ok(Self::ZERO);
        }
        let negative = mantissa < 0;
        let abs = mantissa.unsigned_abs();
        from_u256_scaled(negative, (0, abs), scale)
    }

    /// Returns the signed normalized mantissa.
    pub const fn mantissa(self) -> i128 {
        self.mantissa
    }

    /// Returns the normalized fractional scale.
    pub const fn scale(self) -> u32 {
        self.scale
    }

    /// Returns `true` if this value equals zero.
    pub const fn is_zero(self) -> bool {
        self.mantissa == 0
    }

    /// Returns `true` if this value is strictly negative.
    pub const fn is_negative(self) -> bool {
        self.mantissa < 0
    }

    /// Returns the additive inverse (`-self`).
    pub const fn negate(self) -> Self {
        Self {
            mantissa: -self.mantissa,
            scale: self.scale,
        }
    }

    /// Returns the absolute value (`|self|`).
    pub const fn abs(self) -> Self {
        Self {
            mantissa: self.mantissa.abs(),
            scale: self.scale,
        }
    }

    /// Exact decimal addition (`self + rhs`) with half-up rounding when
    /// intermediate precision exceeds [`MAX_DIGITS`].
    pub fn checked_add(self, rhs: Self) -> Result<Self, CalcError> {
        if self.is_zero() {
            return Ok(rhs);
        }
        if rhs.is_zero() {
            return Ok(self);
        }

        let target_scale = self.scale.max(rhs.scale);
        let lhs_scaled = scale_u128_to_u256(self.mantissa.unsigned_abs(), target_scale - self.scale);
        let rhs_scaled = scale_u128_to_u256(rhs.mantissa.unsigned_abs(), target_scale - rhs.scale);

        let lhs_neg = self.is_negative();
        let rhs_neg = rhs.is_negative();

        let (result_neg, result_mag) = if lhs_neg == rhs_neg {
            (lhs_neg, add_u256(lhs_scaled, rhs_scaled))
        } else {
            match cmp_u256(lhs_scaled, rhs_scaled) {
                Ordering::Equal => return Ok(Self::ZERO),
                Ordering::Greater => (lhs_neg, sub_u256(lhs_scaled, rhs_scaled)),
                Ordering::Less => (rhs_neg, sub_u256(rhs_scaled, lhs_scaled)),
            }
        };

        from_u256_scaled(result_neg, result_mag, target_scale)
    }

    /// Exact decimal subtraction (`self - rhs`).
    pub fn checked_sub(self, rhs: Self) -> Result<Self, CalcError> {
        self.checked_add(rhs.negate())
    }

    /// Exact decimal multiplication (`self × rhs`) using 256-bit intermediates.
    pub fn checked_mul(self, rhs: Self) -> Result<Self, CalcError> {
        if self.is_zero() || rhs.is_zero() {
            return Ok(Self::ZERO);
        }

        let negative = self.is_negative() ^ rhs.is_negative();
        let product = mul_u128_wide(self.mantissa.unsigned_abs(), rhs.mantissa.unsigned_abs());
        let scale = self.scale + rhs.scale;

        from_u256_scaled(negative, product, scale)
    }

    /// Exact decimal division (`self ÷ rhs`) with division-by-zero checking,
    /// full internal precision up to [`MAX_DIGITS`] / [`MAX_SCALE`], and
    /// half-up rounding.
    pub fn checked_div(self, rhs: Self) -> Result<Self, CalcError> {
        if rhs.is_zero() {
            return Err(CalcError::DivisionByZero);
        }
        if self.is_zero() {
            return Ok(Self::ZERO);
        }

        let negative = self.is_negative() ^ rhs.is_negative();
        let num = self.mantissa.unsigned_abs();
        let den = rhs.mantissa.unsigned_abs();

        // True value is (num / den) * 10^(rhs.scale - self.scale).
        // We track `scale = self.scale - rhs.scale` so represented value is
        // `quotient * 10^(-scale) + (rem / den) * 10^(-scale)`.
        let mut quotient = num / den;
        let mut rem = num % den;
        let mut scale: i32 = (self.scale as i32) - (rhs.scale as i32);

        // Shift left until we reach the decimal point (scale == 0).
        while scale < 0 {
            let next_rem = rem * 10;
            let digit = next_rem / den;
            rem = next_rem % den;

            quotient = quotient
                .checked_mul(10)
                .and_then(|v| v.checked_add(digit))
                .filter(|&v| v <= MAX_MANTISSA)
                .ok_or(CalcError::Overflow)?;
            scale += 1;
        }

        // Compute fractional digits up to MAX_SCALE and MAX_MANTISSA.
        while rem != 0 && scale < MAX_SCALE as i32 {
            let next_rem = rem * 10;
            let digit = next_rem / den;
            let new_rem = next_rem % den;

            match quotient
                .checked_mul(10)
                .and_then(|v| v.checked_add(digit))
                .filter(|&v| v <= MAX_MANTISSA)
            {
                Some(next_q) => {
                    quotient = next_q;
                    rem = new_rem;
                    scale += 1;
                }
                None => break,
            }
        }

        // Round half-up using exact remainder comparison (2 * rem >= den).
        if rem != 0 && rem * 2 >= den {
            quotient += 1;
            if quotient > MAX_MANTISSA {
                if scale > 0 {
                    quotient /= 10;
                    scale -= 1;
                } else {
                    return Err(CalcError::Overflow);
                }
            }
        }

        let final_scale = normalize_u128(&mut quotient, scale as u32);
        if quotient == 0 {
            return Ok(Self::ZERO);
        }

        let signed = if negative {
            -(quotient as i128)
        } else {
            quotient as i128
        };

        Ok(Self {
            mantissa: signed,
            scale: final_scale,
        })
    }

    /// Rounds fractional digits (never altering integer digits) so that
    /// non-terminating results like `1 ÷ 3` or `(1 ÷ 3) × 3` render cleanly on
    /// the calculator LCD without trailing guard-digit noise.
    pub fn rounded_for_display(self, max_significant_digits: u32) -> Self {
        if self.is_zero() || self.scale == 0 || max_significant_digits == 0 {
            return self;
        }

        let abs = self.mantissa.unsigned_abs();
        let sig_digits = count_digits_u128(abs);
        if sig_digits <= max_significant_digits {
            return self;
        }

        let drop = (sig_digits - max_significant_digits).min(self.scale);
        if drop == 0 {
            return self;
        }

        let divisor = 10_u128.pow(drop);
        let mut q = abs / divisor;
        let rem = abs % divisor;
        if rem * 2 >= divisor {
            q += 1;
        }

        let new_scale = normalize_u128(&mut q, self.scale - drop);
        if q == 0 {
            return Self::ZERO;
        }

        let signed = if self.is_negative() {
            -(q as i128)
        } else {
            q as i128
        };

        Self {
            mantissa: signed,
            scale: new_scale,
        }
    }

    /// Formats this decimal for calculator display using [`DISPLAY_SIGNIFICANT_DIGITS`].
    pub fn to_display_string(self) -> String {
        self.rounded_for_display(DISPLAY_SIGNIFICANT_DIGITS)
            .to_string()
    }
}

impl From<i64> for Decimal {
    fn from(value: i64) -> Self {
        Self {
            mantissa: value as i128,
            scale: 0,
        }
    }
}

impl TryFrom<i128> for Decimal {
    type Error = CalcError;

    fn try_from(value: i128) -> Result<Self, Self::Error> {
        Self::from_parts(value, 0)
    }
}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.is_negative(), other.is_negative()) {
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            _ => {}
        }

        let target_scale = self.scale.max(other.scale);
        let lhs = scale_u128_to_u256(self.mantissa.unsigned_abs(), target_scale - self.scale);
        let rhs = scale_u128_to_u256(other.mantissa.unsigned_abs(), target_scale - other.scale);
        let mag_ord = cmp_u256(lhs, rhs);

        if self.is_negative() {
            mag_ord.reverse()
        } else {
            mag_ord
        }
    }
}

impl FromStr for Decimal {
    type Err = ParseDecimalError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return Err(ParseDecimalError::InvalidFormat);
        }

        let (negative, unsigned) = if let Some(rest) = trimmed.strip_prefix('-') {
            (true, rest)
        } else if let Some(rest) = trimmed.strip_prefix('+') {
            (false, rest)
        } else {
            (false, trimmed)
        };

        let mut parts = unsigned.split('.');
        let int_part = parts.next().unwrap_or("");
        let frac_part = parts.next();
        if parts.next().is_some() {
            return Err(ParseDecimalError::InvalidFormat);
        }

        let frac_raw = frac_part.unwrap_or("");
        if int_part.is_empty() && frac_raw.is_empty() {
            return Err(ParseDecimalError::InvalidFormat);
        }

        if !int_part.bytes().all(|b| b.is_ascii_digit())
            || !frac_raw.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(ParseDecimalError::InvalidFormat);
        }

        let int_trimmed = int_part.trim_start_matches('0');
        let frac_trimmed = frac_raw.trim_end_matches('0');

        if int_trimmed.is_empty() && frac_trimmed.is_empty() {
            return Ok(Self::ZERO);
        }

        let scale = u32::try_from(frac_trimmed.len()).map_err(|_| ParseDecimalError::OutOfRange)?;
        if scale > MAX_SCALE {
            return Err(ParseDecimalError::OutOfRange);
        }

        let mut mantissa: u128 = 0;
        for byte in int_trimmed.bytes().chain(frac_trimmed.bytes()) {
            let digit = (byte - b'0') as u128;
            mantissa = mantissa
                .checked_mul(10)
                .and_then(|v| v.checked_add(digit))
                .filter(|&v| v <= MAX_MANTISSA)
                .ok_or(ParseDecimalError::OutOfRange)?;
        }

        let final_scale = normalize_u128(&mut mantissa, scale);
        if mantissa == 0 {
            return Ok(Self::ZERO);
        }

        let signed = if negative {
            -(mantissa as i128)
        } else {
            mantissa as i128
        };

        Ok(Self {
            mantissa: signed,
            scale: final_scale,
        })
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.mantissa == 0 {
            return f.write_str("0");
        }

        if self.mantissa < 0 {
            f.write_str("-")?;
        }

        let digits = self.mantissa.unsigned_abs().to_string();
        if self.scale == 0 {
            return f.write_str(&digits);
        }

        let scale = self.scale as usize;
        if digits.len() <= scale {
            f.write_str("0.")?;
            for _ in 0..(scale - digits.len()) {
                f.write_str("0")?;
            }
            f.write_str(&digits)
        } else {
            let split = digits.len() - scale;
            f.write_str(&digits[..split])?;
            f.write_str(".")?;
            f.write_str(&digits[split..])
        }
    }
}

/// Removes trailing fractional zeros from `(mantissa, scale)` and returns the normalized scale.
fn normalize_u128(mantissa: &mut u128, mut scale: u32) -> u32 {
    if *mantissa == 0 {
        return 0;
    }
    while scale > 0 && *mantissa % 10 == 0 {
        *mantissa /= 10;
        scale -= 1;
    }
    scale
}

/// Counts base-10 digits of a non-zero `u128` (returns 1 for 0).
fn count_digits_u128(mut value: u128) -> u32 {
    if value == 0 {
        return 1;
    }
    let mut digits = 0;
    while value > 0 {
        value /= 10;
        digits += 1;
    }
    digits
}

/// Multiplies two `u128` values into a 256-bit `(hi, lo)` pair.
fn mul_u128_wide(a: u128, b: u128) -> (u128, u128) {
    let a_lo = a as u64 as u128;
    let a_hi = a >> 64;
    let b_lo = b as u64 as u128;
    let b_hi = b >> 64;

    let lo_lo = a_lo * b_lo;
    let hi_lo = a_hi * b_lo;
    let lo_hi = a_lo * b_hi;
    let hi_hi = a_hi * b_hi;

    let (mid, carry1) = hi_lo.overflowing_add(lo_hi);
    let (lo, carry2) = lo_lo.overflowing_add(mid << 64);
    let hi = hi_hi + (mid >> 64) + ((carry1 as u128) << 64) + (carry2 as u128);
    (hi, lo)
}

/// Scales `value` by `10^power` into a 256-bit `(hi, lo)` pair.
/// Caller guarantees `power <= MAX_SCALE` (28), so `10^power` fits in `u128`.
fn scale_u128_to_u256(value: u128, power: u32) -> (u128, u128) {
    if power == 0 {
        return (0, value);
    }
    mul_u128_wide(value, 10_u128.pow(power))
}

fn add_u256(a: (u128, u128), b: (u128, u128)) -> (u128, u128) {
    let (lo, carry) = a.1.overflowing_add(b.1);
    let hi = a.0 + b.0 + (carry as u128);
    (hi, lo)
}

fn sub_u256(a: (u128, u128), b: (u128, u128)) -> (u128, u128) {
    let (lo, borrow) = a.1.overflowing_sub(b.1);
    let hi = a.0 - b.0 - (borrow as u128);
    (hi, lo)
}

fn cmp_u256(a: (u128, u128), b: (u128, u128)) -> Ordering {
    a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1))
}

/// Divides a 256-bit `(hi, lo)` value by a non-zero `u64`, returning `(quotient, remainder)`.
fn div_rem_u256_by_u64((hi, lo): (u128, u128), d: u64) -> ((u128, u128), u64) {
    let d128 = d as u128;
    let q_hi = hi / d128;
    let r_hi = hi % d128;

    let lo_hi = lo >> 64;
    let lo_lo = lo as u64 as u128;

    let mid = (r_hi << 64) | lo_hi;
    let q_lo_hi = mid / d128;
    let r_mid = mid % d128;

    let low = (r_mid << 64) | lo_lo;
    let q_lo_lo = low / d128;
    let rem = (low % d128) as u64;

    ((q_hi, (q_lo_hi << 64) | q_lo_lo), rem)
}

/// Converts a 256-bit scaled unsigned magnitude into a normalized [`Decimal`],
/// applying a single half-up rounding step if scale reduction is needed.
fn from_u256_scaled(
    negative: bool,
    mut val: (u128, u128),
    mut scale: u32,
) -> Result<Decimal, CalcError> {
    if val == (0, 0) {
        return Ok(Decimal::ZERO);
    }

    let mut last_rem: u64 = 0;
    let mut rounded = false;

    while val.0 > 0 || val.1 > MAX_MANTISSA || scale > MAX_SCALE {
        if scale == 0 {
            return Err(CalcError::Overflow);
        }
        let (q, rem) = div_rem_u256_by_u64(val, 10);
        val = q;
        last_rem = rem;
        rounded = true;
        scale -= 1;
    }

    let mut mantissa = val.1;
    if rounded && last_rem >= 5 {
        mantissa += 1;
        if mantissa > MAX_MANTISSA {
            if scale > 0 {
                mantissa /= 10;
                scale -= 1;
            } else {
                return Err(CalcError::Overflow);
            }
        }
    }

    let final_scale = normalize_u128(&mut mantissa, scale);
    if mantissa == 0 {
        return Ok(Decimal::ZERO);
    }

    let signed = if negative {
        -(mantissa as i128)
    } else {
        mantissa as i128
    };

    Ok(Decimal {
        mantissa: signed,
        scale: final_scale,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dec(s: &str) -> Decimal {
        s.parse().expect("valid test decimal")
    }

    #[test]
    fn exact_decimal_addition_avoids_float_artifacts() {
        assert_eq!(dec("0.1").checked_add(dec("0.2")), Ok(dec("0.3")));
        assert_eq!(dec("0.1").checked_add(dec("0.2")).unwrap().to_string(), "0.3");
        assert_eq!(dec("1.25").checked_add(dec("2.75")), Ok(dec("4")));
        assert_eq!(dec("-5.5").checked_add(dec("2.25")), Ok(dec("-3.25")));
        assert_eq!(dec("5.5").checked_add(dec("-5.5")), Ok(Decimal::ZERO));
    }

    #[test]
    fn exact_decimal_subtraction_avoids_float_artifacts() {
        assert_eq!(dec("0.3").checked_sub(dec("0.1")), Ok(dec("0.2")));
        assert_eq!(dec("1.0").checked_sub(dec("0.9")), Ok(dec("0.1")));
        assert_eq!(dec("10").checked_sub(dec("25.5")), Ok(dec("-15.5")));
    }

    #[test]
    fn exact_decimal_multiplication() {
        assert_eq!(dec("1248").checked_mul(dec("4")), Ok(dec("4992")));
        assert_eq!(dec("1.1").checked_mul(dec("3")), Ok(dec("3.3")));
        assert_eq!(dec("-2.5").checked_mul(dec("-4")), Ok(dec("10")));
        assert_eq!(dec("-2.5").checked_mul(dec("4")), Ok(dec("-10")));
        assert_eq!(dec("0").checked_mul(dec("999999.999")), Ok(Decimal::ZERO));
        assert_eq!(
            dec("0.000000001").checked_mul(dec("0.000000001")),
            Ok(dec("0.000000000000000001"))
        );
    }

    #[test]
    fn exact_and_repeating_decimal_division() {
        assert_eq!(dec("1").checked_div(dec("8")), Ok(dec("0.125")));
        assert_eq!(dec("4992").checked_div(dec("4")), Ok(dec("1248")));
        assert_eq!(dec("-9").checked_div(dec("4")), Ok(dec("-2.25")));
        assert_eq!(dec("1").checked_div(dec("0.001")), Ok(dec("1000")));
        assert_eq!(dec("0").checked_div(dec("42")), Ok(Decimal::ZERO));

        // Repeating decimals maintain high internal precision and display cleanly.
        let one_third = dec("1").checked_div(dec("3")).unwrap();
        assert_eq!(one_third.to_display_string(), "0.333333333333333");
        let two_thirds = dec("2").checked_div(dec("3")).unwrap();
        assert_eq!(two_thirds.to_display_string(), "0.666666666666667");

        // Guard digits preserve round-trip identities like (1 / 3) * 3 == 1 on display.
        let round_trip_3 = one_third.checked_mul(dec("3")).unwrap();
        assert_eq!(round_trip_3.to_display_string(), "1");

        let one_seventh = dec("1").checked_div(dec("7")).unwrap();
        let round_trip_7 = one_seventh.checked_mul(dec("7")).unwrap();
        assert_eq!(round_trip_7.to_display_string(), "1");
    }

    #[test]
    fn division_by_zero_returns_error() {
        assert_eq!(dec("5").checked_div(Decimal::ZERO), Err(CalcError::DivisionByZero));
        assert_eq!(Decimal::ZERO.checked_div(Decimal::ZERO), Err(CalcError::DivisionByZero));
        assert_eq!(dec("-12.34").checked_div(dec("0.000")), Err(CalcError::DivisionByZero));
    }

    #[test]
    fn overflow_is_reported_cleanly() {
        let max = dec("9999999999999999999999999999");
        assert_eq!(max.checked_add(Decimal::ONE), Err(CalcError::Overflow));
        assert_eq!(max.checked_mul(dec("10")), Err(CalcError::Overflow));
        assert_eq!(max.checked_div(dec("0.1")), Err(CalcError::Overflow));
    }

    #[test]
    fn extreme_scale_addition_does_not_spuriously_overflow() {
        assert_eq!(
            dec("100000000000000000000").checked_add(dec("0.0000001")),
            Ok(dec("100000000000000000000.0000001"))
        );
        assert_eq!(
            dec("100000000000000000000").checked_add(dec("0.00000000000000000001")),
            Ok(dec("100000000000000000000"))
        );
    }

    #[test]
    fn parsing_and_formatting_round_trip() {
        assert_eq!(dec("0").to_string(), "0");
        assert_eq!(dec("-0.00").to_string(), "0");
        assert_eq!(dec("000123.4500").to_string(), "123.45");
        assert_eq!(dec(".5").to_string(), "0.5");
        assert_eq!(dec("42.").to_string(), "42");
        assert_eq!(dec("-0.005").to_string(), "-0.005");
        assert!("".parse::<Decimal>().is_err());
        assert!(".".parse::<Decimal>().is_err());
        assert!("1.2.3".parse::<Decimal>().is_err());
        assert!("12a".parse::<Decimal>().is_err());
    }
}
