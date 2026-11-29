//! The last texts copied on any machine, newest first. Kept in memory only.

use std::collections::VecDeque;

pub const LIMIT: usize = 25;

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub text: String,
    /// Machine it was copied on.
    pub from: String,
    /// "HH:MM".
    pub when: String,
}

#[derive(Debug, Default, Clone)]
pub struct ClipHistory {
    entries: VecDeque<Entry>,
}

impl ClipHistory {
    /// Adds a text; a text already in the list moves to the top. Returns
    /// false when nothing changed (empty, or already the newest).
    pub fn push(&mut self, text: &str, from: &str, when: &str) -> bool {
        if text.trim().is_empty() || text.len() > crate::protocol::MAX_CLIPBOARD_BYTES {
            return false;
        }
        if self.entries.front().is_some_and(|e| e.text == text) {
            return false;
        }
        self.entries.retain(|e| e.text != text);
        self.entries.push_front(Entry {
            text: text.to_string(),
            from: from.to_string(),
            when: when.to_string(),
        });
        self.entries.truncate(LIMIT);
        true
    }

    /// Entries containing `query` (any case), newest first.
    pub fn search(&self, query: &str) -> Vec<&Entry> {
        let q = query.to_lowercase();
        self.entries
            .iter()
            .filter(|e| q.is_empty() || e.text.to_lowercase().contains(&q))
            .collect()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_without_duplicates() {
        let mut h = ClipHistory::default();
        assert!(h.push("a", "PC", "09:00"));
        assert!(h.push("b", "LAPTOP", "09:01"));
        assert!(!h.push("b", "PC", "09:02"), "same as the newest");
        assert!(h.push("a", "PC", "09:03"), "moves to the top");
        let texts: Vec<&str> = h.search("").iter().map(|e| e.text.as_str()).collect();
        assert_eq!(texts, ["a", "b"]);
        assert!(!h.push("   ", "PC", "09:04"));
    }

    #[test]
    fn keeps_the_last_25_and_searches_any_case() {
        let mut h = ClipHistory::default();
        for i in 0..30 {
            h.push(&format!("item {i}"), "PC", "10:00");
        }
        assert_eq!(h.len(), LIMIT);
        assert_eq!(h.search("ITEM 29").len(), 1);
        assert!(h.search("item 0").is_empty(), "the oldest fell off");
        h.clear();
        assert_eq!(h.len(), 0);
    }
}
