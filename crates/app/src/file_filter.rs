//! Pure file filters for the Changes list and the Pre-Push Review file list:
//! a case-insensitive path substring and the review's filter chips.

/// Whether `path` contains `needle`, ignoring case and surrounding blanks.
/// An empty needle matches everything.
pub fn path_matches(path: &str, needle: &str) -> bool {
    let needle = needle.trim();
    needle.is_empty() || path.to_lowercase().contains(&needle.to_lowercase())
}

/// The review file list's filter chips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewChip {
    All,
    Unviewed,
    HasTodo,
}

impl ReviewChip {
    pub const LABELS: [&'static str; 3] = ["All", "Unviewed", "Has To-Do"];

    pub fn index(self) -> usize {
        match self {
            Self::All => 0,
            Self::Unviewed => 1,
            Self::HasTodo => 2,
        }
    }

    pub fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Unviewed,
            2 => Self::HasTodo,
            _ => Self::All,
        }
    }
}

/// Whether a review file row shows under the chip and the text filter.
/// `has_open_todo` means an unresolved to-do note sits on this file.
pub fn review_row_visible(
    chip: ReviewChip,
    needle: &str,
    path: &str,
    viewed: bool,
    has_open_todo: bool,
) -> bool {
    path_matches(path, needle)
        && match chip {
            ReviewChip::All => true,
            ReviewChip::Unviewed => !viewed,
            ReviewChip::HasTodo => has_open_todo,
        }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn path_match_ignores_case_and_blanks() {
        assert!(path_matches("src/Main.rs", "  main "));
        assert!(path_matches("src/Main.rs", ""));
        assert!(!path_matches("src/Main.rs", "lib"));
    }

    #[test]
    fn chips_narrow_the_list() {
        let show = |chip, viewed, todo| review_row_visible(chip, "", "a.rs", viewed, todo);
        assert!(show(ReviewChip::All, true, false));
        assert!(!show(ReviewChip::Unviewed, true, false));
        assert!(show(ReviewChip::Unviewed, false, false));
        assert!(!show(ReviewChip::HasTodo, false, false));
        assert!(show(ReviewChip::HasTodo, true, true));
        assert!(!review_row_visible(
            ReviewChip::All,
            "zz",
            "a.rs",
            false,
            false
        ));
    }

    proptest! {
        /// A path always matches itself and any slice of itself.
        #[test]
        fn a_slice_of_the_path_matches(path in "[A-Za-z0-9_./-]{1,30}", a in 0usize..30, b in 0usize..30) {
            let (lo, hi) = (a.min(b).min(path.len()), a.max(b).min(path.len()));
            prop_assert!(path_matches(&path, &path[lo..hi]));
            prop_assert!(path_matches(&path.to_uppercase(), &path[lo..hi]));
        }

        #[test]
        fn chip_index_round_trips(index in 0usize..3) {
            prop_assert_eq!(ReviewChip::from_index(index).index(), index);
        }
    }
}
