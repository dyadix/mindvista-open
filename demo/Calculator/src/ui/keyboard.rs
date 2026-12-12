//! Keyboard shortcut and key-event mapping for the CALC-01 PRO desktop calculator.
//!
//! Translates Slint `FocusScope` key events into semantic [`KeyboardAction`] values:
//! - Digits (`0`–`9`), decimal point (`.`), arithmetic operators (`+`, `-`, `*`, `/`),
//!   percentage (`%`), evaluate (`Enter` / `Return` / `=`), clear entry (`Delete`),
//!   all clear (`Escape`), and character backspace (`Backspace`).
//! - Cross-platform clipboard copy (`Ctrl+C`, `Cmd+C`, `Ctrl+Insert`) and paste
//!   (`Ctrl+V`, `Cmd+V`, `Shift+Insert`).

use slint::platform::Key;

use crate::ui::keypad::KeypadKey;

/// Modifier flags reported alongside a keyboard event.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyModifiers {
    pub control: bool,
    pub meta: bool,
    pub alt: bool,
    pub shift: bool,
}

impl KeyModifiers {
    /// Creates modifier flags with all modifiers cleared.
    pub const fn none() -> Self {
        Self {
            control: false,
            meta: false,
            alt: false,
            shift: false,
        }
    }

    /// Creates modifier flags with `Ctrl` held (Windows/Linux primary shortcut modifier).
    pub const fn control() -> Self {
        Self {
            control: true,
            ..Self::none()
        }
    }

    /// Creates modifier flags with `Meta` / `Cmd` held (macOS primary shortcut modifier).
    pub const fn meta() -> Self {
        Self {
            meta: true,
            ..Self::none()
        }
    }

    /// Creates modifier flags with `Shift` held.
    pub const fn shift() -> Self {
        Self {
            shift: true,
            ..Self::none()
        }
    }

    /// Creates modifier flags with `Alt` held.
    pub const fn alt() -> Self {
        Self {
            alt: true,
            ..Self::none()
        }
    }

    /// Returns `true` if `Ctrl` or `Cmd`/`Meta` is held without `Alt`.
    pub const fn is_primary_shortcut(self) -> bool {
        (self.control || self.meta) && !self.alt
    }
}

/// Semantic calculator action triggered by a physical keyboard event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardAction {
    /// Press a logical button on the 4×5 CALC-01 PRO keypad.
    Keypad(KeypadKey),
    /// Delete the last entered character from the active operand (`Backspace`).
    Backspace,
    /// Copy the current calculator display value to the clipboard.
    Copy,
    /// Paste a numeric value from the clipboard into the calculator.
    Paste,
}

impl KeyboardAction {
    /// Returns the circular keypad button that should visually depress for this action, if any.
    pub const fn visual_keypad_key(self) -> Option<KeypadKey> {
        match self {
            KeyboardAction::Keypad(key) => Some(key),
            KeyboardAction::Backspace | KeyboardAction::Copy | KeyboardAction::Paste => None,
        }
    }
}

/// Returns `true` if `text` represents a pure modifier key in Slint's key encoding.
pub fn is_modifier_key_text(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(ch) = chars.next() else {
        return false;
    };
    if chars.next().is_some() {
        return false;
    }

    ch == char::from(Key::Shift)
        || ch == char::from(Key::ShiftR)
        || ch == char::from(Key::Control)
        || ch == char::from(Key::ControlR)
        || ch == char::from(Key::Alt)
        || ch == char::from(Key::AltGr)
        || ch == char::from(Key::Meta)
        || ch == char::from(Key::MetaR)
        || ch == char::from(Key::CapsLock)
}

/// Maps a Slint key-pressed `(text, modifiers)` pair to a semantic [`KeyboardAction`].
///
/// Unmapped keys and non-clipboard modifier combinations (such as `Alt+F4` or `Ctrl+Q`)
/// return `None` so the host windowing system can handle them normally.
pub fn map_key_event(text: &str, modifiers: KeyModifiers) -> Option<KeyboardAction> {
    let mut chars = text.chars();
    let ch = chars.next()?;
    if chars.next().is_some() {
        return None;
    }

    // Cross-platform Copy / Paste shortcuts.
    if modifiers.is_primary_shortcut() {
        match ch {
            'c' | 'C' => return Some(KeyboardAction::Copy),
            'v' | 'V' => return Some(KeyboardAction::Paste),
            _ => {}
        }
    }

    if ch == char::from(Key::Insert) {
        if modifiers.control && !modifiers.alt && !modifiers.meta && !modifiers.shift {
            return Some(KeyboardAction::Copy);
        }
        if modifiers.shift && !modifiers.control && !modifiers.meta && !modifiers.alt {
            return Some(KeyboardAction::Paste);
        }
        return None;
    }

    // Do not hijack system or window-manager shortcuts using Ctrl, Meta/Cmd, or Alt.
    if modifiers.control || modifiers.meta || modifiers.alt {
        return None;
    }

    if ch == char::from(Key::Backspace) {
        return Some(KeyboardAction::Backspace);
    }
    if ch == char::from(Key::Escape) {
        return Some(KeyboardAction::Keypad(KeypadKey::AllClear));
    }
    if ch == char::from(Key::Delete) {
        return Some(KeyboardAction::Keypad(KeypadKey::ClearEntry));
    }
    if ch == char::from(Key::Return) || ch == '\r' || ch == '=' {
        return Some(KeyboardAction::Keypad(KeypadKey::Equals));
    }

    let keypad_key = match ch {
        '0' => KeypadKey::Digit0,
        '1' => KeypadKey::Digit1,
        '2' => KeypadKey::Digit2,
        '3' => KeypadKey::Digit3,
        '4' => KeypadKey::Digit4,
        '5' => KeypadKey::Digit5,
        '6' => KeypadKey::Digit6,
        '7' => KeypadKey::Digit7,
        '8' => KeypadKey::Digit8,
        '9' => KeypadKey::Digit9,
        '.' => KeypadKey::Decimal,
        '+' => KeypadKey::Add,
        '-' | '−' => KeypadKey::Subtract,
        '*' | '×' | 'x' | 'X' => KeypadKey::Multiply,
        '/' | '÷' => KeypadKey::Divide,
        '%' => KeypadKey::Percent,
        _ => return None,
    };

    Some(KeyboardAction::Keypad(keypad_key))
}

/// Determines whether a key-release event with `text` should clear `active_key`'s visual press state.
///
/// Preserves key-rollover behavior (releasing `'7'` after pressing `'8'` keeps `'8'` depressed)
/// while still clearing shifted symbol keys (`+`, `*`, `%`) even if `Shift` was released before
/// the underlying key.
pub fn should_clear_active_key_on_release(active_key: KeypadKey, text: &str) -> bool {
    if is_modifier_key_text(text) {
        return false;
    }

    if let Some(KeyboardAction::Keypad(released_key)) = map_key_event(text, KeyModifiers::none()) {
        if released_key == active_key {
            return true;
        }
        // Handle Shift released before a shifted symbol key (e.g., Shift+`=` -> `+`,
        // Shift+`8` -> `*`, Shift+`5` -> `%`) so the button never stays visually stuck.
        return matches!(
            active_key,
            KeypadKey::Add | KeypadKey::Multiply | KeypadKey::Percent
        );
    }

    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_digits_decimal_operators_percent_enter_backspace_escape_and_delete() {
        let none = KeyModifiers::none();

        let expected_digits = [
            ("0", KeypadKey::Digit0),
            ("1", KeypadKey::Digit1),
            ("2", KeypadKey::Digit2),
            ("3", KeypadKey::Digit3),
            ("4", KeypadKey::Digit4),
            ("5", KeypadKey::Digit5),
            ("6", KeypadKey::Digit6),
            ("7", KeypadKey::Digit7),
            ("8", KeypadKey::Digit8),
            ("9", KeypadKey::Digit9),
        ];
        for (text, key) in expected_digits {
            assert_eq!(map_key_event(text, none), Some(KeyboardAction::Keypad(key)));
        }

        assert_eq!(
            map_key_event(".", none),
            Some(KeyboardAction::Keypad(KeypadKey::Decimal))
        );
        assert_eq!(
            map_key_event("+", KeyModifiers::shift()),
            Some(KeyboardAction::Keypad(KeypadKey::Add))
        );
        assert_eq!(
            map_key_event("-", none),
            Some(KeyboardAction::Keypad(KeypadKey::Subtract))
        );
        assert_eq!(
            map_key_event("−", none),
            Some(KeyboardAction::Keypad(KeypadKey::Subtract))
        );
        for mul in ["*", "×", "x", "X"] {
            assert_eq!(
                map_key_event(mul, none),
                Some(KeyboardAction::Keypad(KeypadKey::Multiply))
            );
        }
        for div in ["/", "÷"] {
            assert_eq!(
                map_key_event(div, none),
                Some(KeyboardAction::Keypad(KeypadKey::Divide))
            );
        }
        assert_eq!(
            map_key_event("%", KeyModifiers::shift()),
            Some(KeyboardAction::Keypad(KeypadKey::Percent))
        );

        let ret = char::from(Key::Return).to_string();
        let bs = char::from(Key::Backspace).to_string();
        let esc = char::from(Key::Escape).to_string();
        let del = char::from(Key::Delete).to_string();

        assert_eq!(
            map_key_event(&ret, none),
            Some(KeyboardAction::Keypad(KeypadKey::Equals))
        );
        assert_eq!(
            map_key_event("\r", none),
            Some(KeyboardAction::Keypad(KeypadKey::Equals))
        );
        assert_eq!(
            map_key_event("=", none),
            Some(KeyboardAction::Keypad(KeypadKey::Equals))
        );
        assert_eq!(map_key_event(&bs, none), Some(KeyboardAction::Backspace));
        assert_eq!(
            map_key_event(&esc, none),
            Some(KeyboardAction::Keypad(KeypadKey::AllClear))
        );
        assert_eq!(
            map_key_event(&del, none),
            Some(KeyboardAction::Keypad(KeypadKey::ClearEntry))
        );
    }

    #[test]
    fn maps_cross_platform_copy_and_paste_and_ignores_unrelated_shortcuts() {
        // Ctrl+C / Ctrl+V (Linux & Windows), case-insensitive
        assert_eq!(
            map_key_event("c", KeyModifiers::control()),
            Some(KeyboardAction::Copy)
        );
        assert_eq!(
            map_key_event("C", KeyModifiers::control()),
            Some(KeyboardAction::Copy)
        );
        assert_eq!(
            map_key_event("v", KeyModifiers::control()),
            Some(KeyboardAction::Paste)
        );
        assert_eq!(
            map_key_event("V", KeyModifiers::control()),
            Some(KeyboardAction::Paste)
        );

        // Cmd+C / Cmd+V (macOS Meta modifier)
        assert_eq!(
            map_key_event("c", KeyModifiers::meta()),
            Some(KeyboardAction::Copy)
        );
        assert_eq!(
            map_key_event("v", KeyModifiers::meta()),
            Some(KeyboardAction::Paste)
        );

        // Classic Ctrl+Insert / Shift+Insert
        let ins = char::from(Key::Insert).to_string();
        assert_eq!(
            map_key_event(&ins, KeyModifiers::control()),
            Some(KeyboardAction::Copy)
        );
        assert_eq!(
            map_key_event(&ins, KeyModifiers::shift()),
            Some(KeyboardAction::Paste)
        );

        // Plain 'c' / 'v' and unrelated system shortcuts must not be hijacked.
        assert_eq!(map_key_event("c", KeyModifiers::none()), None);
        assert_eq!(map_key_event("v", KeyModifiers::none()), None);
        assert_eq!(map_key_event("q", KeyModifiers::control()), None);
        assert_eq!(map_key_event("7", KeyModifiers::control()), None);
        assert_eq!(map_key_event("c", KeyModifiers::alt()), None);
        assert_eq!(
            map_key_event(
                "c",
                KeyModifiers {
                    control: true,
                    alt: true,
                    ..KeyModifiers::none()
                }
            ),
            None
        );
        assert_eq!(map_key_event("", KeyModifiers::none()), None);
    }

    #[test]
    fn release_handling_supports_key_rollover_and_shifted_symbol_keys() {
        let shift = char::from(Key::Shift).to_string();
        assert!(is_modifier_key_text(&shift));
        assert!(!should_clear_active_key_on_release(KeypadKey::Add, &shift));

        // Rollover: holding 7, pressing 8, releasing 7 keeps 8 depressed.
        assert!(!should_clear_active_key_on_release(KeypadKey::Digit8, "7"));
        assert!(should_clear_active_key_on_release(KeypadKey::Digit8, "8"));

        // Shifted symbol key: releasing underlying key after Shift was released still clears it.
        assert!(should_clear_active_key_on_release(KeypadKey::Multiply, "8"));
        assert!(should_clear_active_key_on_release(KeypadKey::Percent, "5"));
        assert!(should_clear_active_key_on_release(KeypadKey::Add, "="));
    }
}
