//! Bounded expression history storage for completed calculator evaluations.

use std::fmt;

use super::format::{
    DisplayToken, format_completed_expression, format_completed_line, format_decimal,
    tokens_for_completed,
};
use super::{Decimal, Operation};

/// Default maximum number of completed expressions retained in history.
pub const DEFAULT_HISTORY_CAPACITY: usize = 100;

/// A single completed binary calculation recorded in expression history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    /// Left-hand operand.
    pub lhs: Decimal,
    /// Binary operation applied.
    pub operation: Operation,
    /// Right-hand operand.
    pub rhs: Decimal,
    /// Exact computed result.
    pub result: Decimal,
}

impl HistoryEntry {
    /// Creates a new history entry for `lhs <operation> rhs = result`.
    pub const fn new(lhs: Decimal, operation: Operation, rhs: Decimal, result: Decimal) -> Self {
        Self {
            lhs,
            operation,
            rhs,
            result,
        }
    }

    /// Formats the expression prefix with thousands separators (e.g., `"1,248 × 4 ="`).
    pub fn formatted_expression(&self) -> String {
        format_completed_expression(self.lhs, self.operation, self.rhs)
    }

    /// Formats the result with thousands separators (e.g., `"4,992"`).
    pub fn formatted_result(&self) -> String {
        format_decimal(self.result)
    }

    /// Formats the full inline equation (e.g., `"1,248 × 4 = 4,992"`).
    pub fn formatted_line(&self) -> String {
        format_completed_line(self.lhs, self.operation, self.rhs, self.result)
    }

    /// Returns styled LCD tokens for this entry so operators can be rendered muted.
    pub fn tokens(&self) -> Vec<DisplayToken> {
        tokens_for_completed(self.lhs, self.operation, self.rhs, self.result)
    }
}

impl fmt::Display for HistoryEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.formatted_line())
    }
}

/// Chronological, bounded history of completed calculator expressions.
///
/// Entries are ordered from oldest (`index 0`) to newest (`index len - 1`).
/// When capacity is exceeded, the oldest entry is evicted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpressionHistory {
    entries: Vec<HistoryEntry>,
    capacity: usize,
}

impl Default for ExpressionHistory {
    fn default() -> Self {
        Self::with_capacity(DEFAULT_HISTORY_CAPACITY)
    }
}

impl ExpressionHistory {
    /// Creates an empty expression history with [`DEFAULT_HISTORY_CAPACITY`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an empty expression history retaining at most `capacity` entries.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            entries: Vec::with_capacity(capacity.min(DEFAULT_HISTORY_CAPACITY)),
            capacity,
        }
    }

    /// Records a completed entry, evicting the oldest entry if at capacity.
    pub fn push(&mut self, entry: HistoryEntry) {
        if self.capacity == 0 {
            return;
        }
        if self.entries.len() == self.capacity {
            self.entries.remove(0);
        }
        self.entries.push(entry);
    }

    /// Returns all retained entries in chronological order (oldest first).
    pub fn entries(&self) -> &[HistoryEntry] {
        &self.entries
    }

    /// Iterates over retained entries from most recent to oldest.
    pub fn recent(&self) -> impl DoubleEndedIterator<Item = &HistoryEntry> {
        self.entries.iter().rev()
    }

    /// Returns the most recently recorded entry, if any.
    pub fn latest(&self) -> Option<&HistoryEntry> {
        self.entries.last()
    }

    /// Returns the entry at chronological `index` (`0` is oldest).
    pub fn get(&self, index: usize) -> Option<&HistoryEntry> {
        self.entries.get(index)
    }

    /// Returns the entry at reverse `offset` (`0` is most recent).
    pub fn get_recent(&self, offset: usize) -> Option<&HistoryEntry> {
        self.entries.len().checked_sub(1 + offset).and_then(|i| self.entries.get(i))
    }

    /// Returns the number of stored history entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if no entries have been recorded.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns the maximum number of entries retained before evicting oldest ones.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Removes all entries from the history.
    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dec(s: &str) -> Decimal {
        s.parse().expect("valid decimal")
    }

    #[test]
    fn entry_formats_with_thousands_separators_and_tokens() {
        let entry = HistoryEntry::new(dec("1248"), Operation::Multiply, dec("4"), dec("4992"));
        assert_eq!(entry.formatted_expression(), "1,248 × 4 =");
        assert_eq!(entry.formatted_result(), "4,992");
        assert_eq!(entry.formatted_line(), "1,248 × 4 = 4,992");
        assert_eq!(entry.to_string(), "1,248 × 4 = 4,992");
        assert_eq!(
            entry.tokens(),
            vec![
                DisplayToken::number("1,248"),
                DisplayToken::operator("×"),
                DisplayToken::number("4"),
                DisplayToken::operator("="),
                DisplayToken::number("4,992"),
            ]
        );
    }

    #[test]
    fn bounded_history_evicts_oldest_entries() {
        let mut history = ExpressionHistory::with_capacity(2);
        assert!(history.is_empty());
        assert_eq!(history.capacity(), 2);

        let e1 = HistoryEntry::new(dec("1"), Operation::Add, dec("2"), dec("3"));
        let e2 = HistoryEntry::new(dec("10"), Operation::Subtract, dec("4"), dec("6"));
        let e3 = HistoryEntry::new(dec("1248"), Operation::Multiply, dec("4"), dec("4992"));

        history.push(e1.clone());
        history.push(e2.clone());
        assert_eq!(history.len(), 2);
        assert_eq!(history.get(0), Some(&e1));
        assert_eq!(history.get(1), Some(&e2));
        assert_eq!(history.latest(), Some(&e2));
        assert_eq!(history.get_recent(0), Some(&e2));
        assert_eq!(history.get_recent(1), Some(&e1));
        assert_eq!(history.get_recent(2), None);

        history.push(e3.clone());
        assert_eq!(history.len(), 2);
        assert_eq!(history.entries(), &[e2.clone(), e3.clone()]);
        assert_eq!(history.recent().collect::<Vec<_>>(), vec![&e3, &e2]);

        history.clear();
        assert!(history.is_empty());
        assert_eq!(history.latest(), None);
    }

    #[test]
    fn zero_capacity_history_discards_silently() {
        let mut history = ExpressionHistory::with_capacity(0);
        history.push(HistoryEntry::new(dec("1"), Operation::Add, dec("1"), dec("2")));
        assert!(history.is_empty());
        assert_eq!(history.len(), 0);
    }
}
