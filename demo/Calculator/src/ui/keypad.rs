//! Canonical 4×5 circular keypad layout model for CALC-01 PRO.
//!
//! Mirrors `ui/components/keypad.slint` so Rust code and automated tests can
//! inspect button positions, labels, variants, and geometry invariants.

use crate::theme::{
    BUTTON_DIAMETER_PX, BUTTON_SPACING_PX, ButtonVariant, KEYPAD_COLUMNS, KEYPAD_ROWS,
};

/// Total number of circular buttons in the 4×5 CALC-01 PRO keypad.
pub const KEYPAD_BUTTON_COUNT: usize = KEYPAD_COLUMNS * KEYPAD_ROWS;

/// Logical identifier for each button in the 4×5 circular keypad grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeypadKey {
    AllClear,
    ToggleSign,
    Percent,
    Divide,
    Digit7,
    Digit8,
    Digit9,
    Multiply,
    Digit4,
    Digit5,
    Digit6,
    Subtract,
    Digit1,
    Digit2,
    Digit3,
    Add,
    Digit0,
    Decimal,
    ClearEntry,
    Equals,
}

/// Static specification of a single circular button in the 4×5 keypad grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeypadButtonSpec {
    pub key: KeypadKey,
    pub row: usize,
    pub col: usize,
    pub label: &'static str,
    pub accessible_name: &'static str,
    pub variant: ButtonVariant,
}

/// Canonical 4×5 CALC-01 PRO keypad layout matching `UI.png` and `ui/components/keypad.slint`.
pub const KEYPAD_LAYOUT: [[KeypadButtonSpec; KEYPAD_COLUMNS]; KEYPAD_ROWS] = [
    // Row 0: AC, ±, %, ÷
    [
        KeypadButtonSpec {
            key: KeypadKey::AllClear,
            row: 0,
            col: 0,
            label: "AC",
            accessible_name: "All Clear",
            variant: ButtonVariant::Accent,
        },
        KeypadButtonSpec {
            key: KeypadKey::ToggleSign,
            row: 0,
            col: 1,
            label: "±",
            accessible_name: "Toggle Sign",
            variant: ButtonVariant::Function,
        },
        KeypadButtonSpec {
            key: KeypadKey::Percent,
            row: 0,
            col: 2,
            label: "%",
            accessible_name: "Percent",
            variant: ButtonVariant::Function,
        },
        KeypadButtonSpec {
            key: KeypadKey::Divide,
            row: 0,
            col: 3,
            label: "÷",
            accessible_name: "Divide",
            variant: ButtonVariant::Operator,
        },
    ],
    // Row 1: 7, 8, 9, ×
    [
        KeypadButtonSpec {
            key: KeypadKey::Digit7,
            row: 1,
            col: 0,
            label: "7",
            accessible_name: "7",
            variant: ButtonVariant::Digit,
        },
        KeypadButtonSpec {
            key: KeypadKey::Digit8,
            row: 1,
            col: 1,
            label: "8",
            accessible_name: "8",
            variant: ButtonVariant::Digit,
        },
        KeypadButtonSpec {
            key: KeypadKey::Digit9,
            row: 1,
            col: 2,
            label: "9",
            accessible_name: "9",
            variant: ButtonVariant::Digit,
        },
        KeypadButtonSpec {
            key: KeypadKey::Multiply,
            row: 1,
            col: 3,
            label: "×",
            accessible_name: "Multiply",
            variant: ButtonVariant::Operator,
        },
    ],
    // Row 2: 4, 5, 6, −
    [
        KeypadButtonSpec {
            key: KeypadKey::Digit4,
            row: 2,
            col: 0,
            label: "4",
            accessible_name: "4",
            variant: ButtonVariant::Digit,
        },
        KeypadButtonSpec {
            key: KeypadKey::Digit5,
            row: 2,
            col: 1,
            label: "5",
            accessible_name: "5",
            variant: ButtonVariant::Digit,
        },
        KeypadButtonSpec {
            key: KeypadKey::Digit6,
            row: 2,
            col: 2,
            label: "6",
            accessible_name: "6",
            variant: ButtonVariant::Digit,
        },
        KeypadButtonSpec {
            key: KeypadKey::Subtract,
            row: 2,
            col: 3,
            label: "−",
            accessible_name: "Subtract",
            variant: ButtonVariant::Operator,
        },
    ],
    // Row 3: 1, 2, 3, +
    [
        KeypadButtonSpec {
            key: KeypadKey::Digit1,
            row: 3,
            col: 0,
            label: "1",
            accessible_name: "1",
            variant: ButtonVariant::Digit,
        },
        KeypadButtonSpec {
            key: KeypadKey::Digit2,
            row: 3,
            col: 1,
            label: "2",
            accessible_name: "2",
            variant: ButtonVariant::Digit,
        },
        KeypadButtonSpec {
            key: KeypadKey::Digit3,
            row: 3,
            col: 2,
            label: "3",
            accessible_name: "3",
            variant: ButtonVariant::Digit,
        },
        KeypadButtonSpec {
            key: KeypadKey::Add,
            row: 3,
            col: 3,
            label: "+",
            accessible_name: "Add",
            variant: ButtonVariant::Operator,
        },
    ],
    // Row 4: 0, ., C, =
    [
        KeypadButtonSpec {
            key: KeypadKey::Digit0,
            row: 4,
            col: 0,
            label: "0",
            accessible_name: "0",
            variant: ButtonVariant::Digit,
        },
        KeypadButtonSpec {
            key: KeypadKey::Decimal,
            row: 4,
            col: 1,
            label: ".",
            accessible_name: "Decimal Point",
            variant: ButtonVariant::Digit,
        },
        KeypadButtonSpec {
            key: KeypadKey::ClearEntry,
            row: 4,
            col: 2,
            label: "C",
            accessible_name: "Clear Entry",
            variant: ButtonVariant::Function,
        },
        KeypadButtonSpec {
            key: KeypadKey::Equals,
            row: 4,
            col: 3,
            label: "=",
            accessible_name: "Equals",
            variant: ButtonVariant::Accent,
        },
    ],
];

/// Iterates over all 20 buttons in row-major order.
pub fn all_buttons() -> impl Iterator<Item = &'static KeypadButtonSpec> {
    KEYPAD_LAYOUT.iter().flat_map(|row| row.iter())
}

/// Returns the button specification at `(row, col)` if within the 4×5 grid bounds.
pub const fn button_at(row: usize, col: usize) -> Option<&'static KeypadButtonSpec> {
    if row < KEYPAD_ROWS && col < KEYPAD_COLUMNS {
        Some(&KEYPAD_LAYOUT[row][col])
    } else {
        None
    }
}

/// Looks up the static button specification for a given [`KeypadKey`].
pub fn button_for_key(key: KeypadKey) -> &'static KeypadButtonSpec {
    all_buttons()
        .find(|spec| spec.key == key)
        .expect("every KeypadKey exists in KEYPAD_LAYOUT")
}

/// Total rendered width (in logical px) of the 4-column circular button grid.
pub const fn keypad_grid_width_px() -> f32 {
    KEYPAD_COLUMNS as f32 * BUTTON_DIAMETER_PX
        + (KEYPAD_COLUMNS - 1) as f32 * BUTTON_SPACING_PX
}

/// Total rendered height (in logical px) of the 5-row circular button grid.
pub const fn keypad_grid_height_px() -> f32 {
    KEYPAD_ROWS as f32 * BUTTON_DIAMETER_PX + (KEYPAD_ROWS - 1) as f32 * BUTTON_SPACING_PX
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::MODEL_LABEL;
    use std::collections::HashSet;
    use std::fs;
    use std::path::Path;

    #[test]
    fn keypad_layout_is_4x5_with_unique_keys_and_expected_labels() {
        assert_eq!(KEYPAD_COLUMNS, 4);
        assert_eq!(KEYPAD_ROWS, 5);
        assert_eq!(KEYPAD_BUTTON_COUNT, 20);

        let expected_rows: [[&str; 4]; 5] = [
            ["AC", "±", "%", "÷"],
            ["7", "8", "9", "×"],
            ["4", "5", "6", "−"],
            ["1", "2", "3", "+"],
            ["0", ".", "C", "="],
        ];

        let mut seen_keys = HashSet::new();
        for (r, expected_row) in expected_rows.iter().enumerate() {
            for (c, expected_label) in expected_row.iter().enumerate() {
                let spec = button_at(r, c).expect("grid cell should exist");
                assert_eq!(spec.row, r);
                assert_eq!(spec.col, c);
                assert_eq!(spec.label, *expected_label);
                assert!(!spec.accessible_name.is_empty());
                assert!(
                    seen_keys.insert(spec.key),
                    "duplicate key {:?} at ({r}, {c})",
                    spec.key
                );
                assert_eq!(button_for_key(spec.key), spec);
            }
        }

        assert_eq!(seen_keys.len(), KEYPAD_BUTTON_COUNT);
        assert!(button_at(5, 0).is_none());
        assert!(button_at(0, 4).is_none());
    }

    #[test]
    fn keypad_button_variants_match_calc01_pro_palette_roles() {
        // Orange accents: AC (0,0) and = (4,3)
        assert_eq!(button_at(0, 0).unwrap().variant, ButtonVariant::Accent);
        assert_eq!(button_at(4, 3).unwrap().variant, ButtonVariant::Accent);

        // Teal operators: ÷ (0,3), × (1,3), − (2,3), + (3,3)
        for row in 0..4 {
            assert_eq!(button_at(row, 3).unwrap().variant, ButtonVariant::Operator);
        }

        // Slate functions: ± (0,1), % (0,2), C (4,2)
        assert_eq!(button_at(0, 1).unwrap().variant, ButtonVariant::Function);
        assert_eq!(button_at(0, 2).unwrap().variant, ButtonVariant::Function);
        assert_eq!(button_at(4, 2).unwrap().variant, ButtonVariant::Function);

        // Off-white digits: 7-9, 4-6, 1-3, 0, .
        for row in 1..4 {
            for col in 0..3 {
                assert_eq!(button_at(row, col).unwrap().variant, ButtonVariant::Digit);
            }
        }
        assert_eq!(button_at(4, 0).unwrap().variant, ButtonVariant::Digit);
        assert_eq!(button_at(4, 1).unwrap().variant, ButtonVariant::Digit);
    }

    #[test]
    fn keypad_grid_geometry_matches_button_metrics() {
        assert!((keypad_grid_width_px() - 298.0).abs() < 0.01);
        assert!((keypad_grid_height_px() - 376.0).abs() < 0.01);
    }

    #[test]
    fn slint_keypad_and_app_define_all_20_buttons_in_order_and_model_label() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let keypad_slint = fs::read_to_string(manifest_dir.join("ui/components/keypad.slint"))
            .expect("ui/components/keypad.slint");

        let mut search_from = 0usize;
        for spec in all_buttons() {
            let needle = format!("label: \"{}\";", spec.label);
            let rel_pos = keypad_slint[search_from..].find(&needle).unwrap_or_else(|| {
                panic!(
                    "expected `{needle}` at row {}, col {} in ui/components/keypad.slint",
                    spec.row, spec.col
                )
            });
            search_from += rel_pos + needle.len();
        }

        let app_slint =
            fs::read_to_string(manifest_dir.join("ui/app.slint")).expect("ui/app.slint");
        assert!(app_slint.contains("KeypadGrid"));
        assert!(app_slint.contains("model-label"));

        let theme_slint =
            fs::read_to_string(manifest_dir.join("ui/theme.slint")).expect("ui/theme.slint");
        assert!(theme_slint.contains(MODEL_LABEL));
    }
}
