//! Pure back/forward history for one repo tab (B3). No IO: the repo view
//! records where it went and asks where to go back to.

use crate::file_insights::FileMode;

/// Entries kept per tab; the oldest is dropped past this.
pub const CAPACITY: usize = 64;

/// A destination inside a repo tab, with the little state needed to return.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavTarget {
    Changes,
    History,
    FileInsights {
        path: String,
        revision: Option<String>,
        mode: FileMode,
    },
    Review,
    PullRequests {
        creating: bool,
    },
    Reflog,
    Rebase,
    Conflicts,
}

/// Bounded linear history with a cursor. Visiting while not at the end
/// drops the forward entries.
#[derive(Clone, Debug)]
pub struct NavHistory<T> {
    entries: Vec<T>,
    /// Index of the current entry; meaningless while `entries` is empty.
    cursor: usize,
}

impl<T: PartialEq> NavHistory<T> {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            cursor: 0,
        }
    }

    pub fn current(&self) -> Option<&T> {
        self.entries.get(self.cursor)
    }

    pub fn can_back(&self) -> bool {
        self.cursor > 0
    }

    pub fn can_forward(&self) -> bool {
        self.cursor + 1 < self.entries.len()
    }

    /// Records arriving at `target`. A repeat of the current entry is ignored.
    pub fn visit(&mut self, target: T) {
        if self.current() == Some(&target) {
            return;
        }
        if !self.entries.is_empty() {
            self.entries.truncate(self.cursor + 1);
        }
        self.entries.push(target);
        if self.entries.len() > CAPACITY {
            self.entries.remove(0);
        }
        self.cursor = self.entries.len() - 1;
    }

    /// Moves one step back and returns the entry now current.
    pub fn back(&mut self) -> Option<&T> {
        if !self.can_back() {
            return None;
        }
        self.cursor -= 1;
        self.current()
    }

    pub fn forward(&mut self) -> Option<&T> {
        if !self.can_forward() {
            return None;
        }
        self.cursor += 1;
        self.current()
    }
}

impl<T: PartialEq> Default for NavHistory<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn visit_back_forward() {
        let mut h = NavHistory::new();
        assert!(!h.can_back() && !h.can_forward());
        h.visit(1);
        h.visit(2);
        h.visit(3);
        assert_eq!(h.back(), Some(&2));
        assert_eq!(h.back(), Some(&1));
        assert_eq!(h.back(), None);
        assert_eq!(h.forward(), Some(&2));
        assert!(h.can_forward());
    }

    #[test]
    fn consecutive_duplicates_are_ignored() {
        let mut h = NavHistory::new();
        h.visit(1);
        h.visit(1);
        assert!(!h.can_back());
        h.visit(2);
        h.visit(1);
        assert!(h.can_back());
    }

    #[test]
    fn new_visit_truncates_forward() {
        let mut h = NavHistory::new();
        for n in 1..=3 {
            h.visit(n);
        }
        h.back();
        h.back();
        h.visit(9);
        assert!(!h.can_forward());
        assert_eq!(h.back(), Some(&1));
    }

    proptest! {
        #[test]
        fn capacity_and_dedup(visits in proptest::collection::vec(0u8..4, 0..300)) {
            let mut h = NavHistory::new();
            for v in &visits {
                h.visit(*v);
                prop_assert!(h.entries.len() <= CAPACITY);
                prop_assert_eq!(h.current(), Some(v));
            }
            prop_assert!(h.entries.windows(2).all(|w| w[0] != w[1]));
        }

        #[test]
        fn back_forward_symmetry(visits in proptest::collection::vec(0u8..8, 1..100), steps in 0usize..80) {
            let mut h = NavHistory::new();
            for v in visits { h.visit(v); }
            let start = h.current().copied();
            let mut moved = 0;
            for _ in 0..steps {
                if h.back().is_some() { moved += 1; }
            }
            for _ in 0..moved {
                prop_assert!(h.forward().is_some());
            }
            prop_assert_eq!(h.current().copied(), start);
        }

        #[test]
        fn visit_after_back_truncates(visits in proptest::collection::vec(0u8..8, 2..100), steps in 1usize..10, extra in 100u8..110) {
            let mut h = NavHistory::new();
            for v in visits { h.visit(v); }
            for _ in 0..steps { h.back(); }
            h.visit(extra);
            prop_assert!(!h.can_forward());
            prop_assert_eq!(h.current(), Some(&extra));
        }
    }
}
