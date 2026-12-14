//! Pure rules for when a push must open the pre-push review screen first
//! instead of pushing directly.
//!
//! No IO lives here: the app collects the snapshot facts, settings, and open
//! to-do count from SQLite, then asks [`review_required`] whether a direct
//! push is allowed or must be routed through the Review screen with a reason.

/// Default maximum number of outgoing commits allowed for a direct push in
/// [`ReviewBeforePush::Smart`] mode.
pub const DEFAULT_DIRECT_PUSH_MAX_COMMITS: u32 = 5;

/// Default comma-separated protected branch patterns.
pub const DEFAULT_PROTECTED_BRANCHES: &str = "main";

/// User preference for when the pre-push review screen opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReviewBeforePush {
    /// Always open the Review screen before pushing from the header button.
    Always,
    /// Push directly for small, routine feature-branch pushes; open Review for
    /// risky pushes (force push, unresolved to-dos, protected branches, new
    /// branches, diverged branches, or more than `max_direct_commits` commits).
    #[default]
    Smart,
    /// Skip review for large or new feature branches too, while still
    /// enforcing review for force pushes, unresolved to-dos, and protected
    /// branches.
    OnlyWhenRequired,
}

/// Why a direct push was routed to the pre-push review screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewReason {
    /// The user's setting requires reviewing every push.
    PolicyAlways,
    /// Force push always goes through review (Law 10).
    ForcePush,
    /// The branch has unresolved to-do notes.
    UnresolvedTodos(usize),
    /// The notes store could not be read, so fail safe to review.
    NotesUnavailable,
    /// Target branch matches a configured protected branch pattern.
    ProtectedBranch(String),
    /// First push of a new branch (or remote branch was deleted).
    NewBranch,
    /// Remote has commits that are not in the local branch yet.
    Diverged { behind: u32 },
    /// Outgoing commit count exceeds the direct-push threshold.
    TooManyCommits { count: u32, max: u32 },
}

/// Inputs to [`review_required`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PushReviewContext<'a> {
    /// Remote target branch name (e.g. `"main"`, `"feat/login"`).
    pub target_branch: &'a str,
    /// Whether this is a force push (`--force-with-lease`).
    pub force_with_lease: bool,
    /// `true` when publishing a new branch or when the configured upstream is gone.
    pub publishes: bool,
    /// Outgoing commits ahead of upstream (`0` if unknown / publishing).
    pub ahead: u32,
    /// Commits on upstream that are not yet in the local branch.
    pub behind: u32,
    /// Count of unresolved to-do notes on the branch, or `None` if the notes
    /// store could not be read (fail safe -> require review).
    pub unresolved_todos: Option<usize>,
    /// Protected branch patterns (exact names or prefix wildcards like `release/*`).
    pub protected_branches: &'a [String],
    /// Maximum outgoing commits allowed for a direct push in `Smart` mode.
    pub max_direct_commits: u32,
}

/// Parses a comma-separated list of protected branch patterns, trimming
/// whitespace and dropping empty entries.
pub fn parse_protected_branches(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Returns `true` if `branch` matches any pattern in `patterns`.
///
/// Patterns match exact branch names, or a trailing `*` matches a prefix
/// (for example `release/*` matches `release/1.0`).
pub fn is_protected_branch(branch: &str, patterns: &[String]) -> bool {
    patterns.iter().any(|pattern| {
        if let Some(prefix) = pattern.strip_suffix('*') {
            branch.starts_with(prefix)
        } else {
            branch == pattern
        }
    })
}

/// Decides whether a push must open the pre-push review screen first.
///
/// Hard safety checks (force push, unresolved to-dos / unreadable notes,
/// protected target branch) are enforced in **every** mode, even when
/// `mode == ReviewBeforePush::OnlyWhenRequired` or `explicit_direct == true`.
///
/// When `explicit_direct` is `true` (the user explicitly triggered "Push now"
/// via the dropdown or `Ctrl+Shift+P`), `ReviewBeforePush::Always` falls back
/// to the `Smart` safety checks so the shortcut remains useful without
/// bypassing safety guards.
pub fn review_required(
    mode: ReviewBeforePush,
    explicit_direct: bool,
    ctx: &PushReviewContext<'_>,
) -> Option<ReviewReason> {
    if ctx.force_with_lease {
        return Some(ReviewReason::ForcePush);
    }
    match ctx.unresolved_todos {
        None => return Some(ReviewReason::NotesUnavailable),
        Some(n) if n > 0 => return Some(ReviewReason::UnresolvedTodos(n)),
        Some(0) => {}
        Some(_) => unreachable!(),
    }
    if is_protected_branch(ctx.target_branch, ctx.protected_branches) {
        return Some(ReviewReason::ProtectedBranch(ctx.target_branch.to_owned()));
    }

    match mode {
        ReviewBeforePush::Always if !explicit_direct => Some(ReviewReason::PolicyAlways),
        ReviewBeforePush::Always | ReviewBeforePush::Smart => {
            if ctx.publishes {
                Some(ReviewReason::NewBranch)
            } else if ctx.behind > 0 {
                Some(ReviewReason::Diverged { behind: ctx.behind })
            } else if ctx.ahead > ctx.max_direct_commits {
                Some(ReviewReason::TooManyCommits {
                    count: ctx.ahead,
                    max: ctx.max_direct_commits,
                })
            } else {
                None
            }
        }
        ReviewBeforePush::OnlyWhenRequired => None,
    }
}

/// Human-readable banner text shown when Review was opened automatically.
pub fn review_reason_text(reason: &ReviewReason) -> String {
    match reason {
        ReviewReason::PolicyAlways => "Review before push is set to Always in Settings.".to_owned(),
        ReviewReason::ForcePush => "Opened review: force pushes always require review.".to_owned(),
        ReviewReason::UnresolvedTodos(1) => {
            "Opened review: 1 unresolved to-do note on this branch.".to_owned()
        }
        ReviewReason::UnresolvedTodos(n) => {
            format!("Opened review: {n} unresolved to-do notes on this branch.")
        }
        ReviewReason::NotesUnavailable => {
            "Opened review: could not check to-do notes before pushing.".to_owned()
        }
        ReviewReason::ProtectedBranch(branch) => {
            format!("Opened review: '{branch}' is a protected branch.")
        }
        ReviewReason::NewBranch => "Opened review: first push of a new branch.".to_owned(),
        ReviewReason::Diverged { behind: 1 } => {
            "Opened review: the remote branch is 1 commit ahead.".to_owned()
        }
        ReviewReason::Diverged { behind } => {
            format!("Opened review: the remote branch is {behind} commits ahead.")
        }
        ReviewReason::TooManyCommits { count, max } => {
            format!("Opened review: pushing {count} commits (direct push limit is {max}).")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn default_protected() -> Vec<String> {
        parse_protected_branches(DEFAULT_PROTECTED_BRANCHES)
    }

    fn safe_ctx<'a>(protected: &'a [String]) -> PushReviewContext<'a> {
        PushReviewContext {
            target_branch: "feat/quick-fix",
            force_with_lease: false,
            publishes: false,
            ahead: 1,
            behind: 0,
            unresolved_todos: Some(0),
            protected_branches: protected,
            max_direct_commits: DEFAULT_DIRECT_PUSH_MAX_COMMITS,
        }
    }

    #[test]
    fn parse_and_match_protected_branches() {
        let patterns = parse_protected_branches(" main , release/* , , master ");
        assert_eq!(patterns, vec!["main", "release/*", "master"]);
        assert!(is_protected_branch("main", &patterns));
        assert!(is_protected_branch("master", &patterns));
        assert!(is_protected_branch("release/v1.0", &patterns));
        assert!(!is_protected_branch("feat/main", &patterns));
        assert!(!is_protected_branch("main-dev", &patterns));
    }

    #[test]
    fn safe_small_feature_push_is_allowed_in_smart_and_only_when_required() {
        let protected = default_protected();
        let ctx = safe_ctx(&protected);
        assert_eq!(review_required(ReviewBeforePush::Smart, false, &ctx), None);
        assert_eq!(
            review_required(ReviewBeforePush::OnlyWhenRequired, false, &ctx),
            None
        );
        assert_eq!(
            review_required(ReviewBeforePush::Always, false, &ctx),
            Some(ReviewReason::PolicyAlways)
        );
        assert_eq!(review_required(ReviewBeforePush::Always, true, &ctx), None);
    }

    #[test]
    fn smart_redirects_new_branch_diverged_and_large_pushes() {
        let protected = default_protected();
        let mut ctx = safe_ctx(&protected);
        ctx.publishes = true;
        assert_eq!(
            review_required(ReviewBeforePush::Smart, true, &ctx),
            Some(ReviewReason::NewBranch)
        );
        assert_eq!(
            review_required(ReviewBeforePush::OnlyWhenRequired, true, &ctx),
            None
        );

        let mut ctx = safe_ctx(&protected);
        ctx.behind = 2;
        assert_eq!(
            review_required(ReviewBeforePush::Smart, true, &ctx),
            Some(ReviewReason::Diverged { behind: 2 })
        );

        let mut ctx = safe_ctx(&protected);
        ctx.ahead = 6;
        assert_eq!(
            review_required(ReviewBeforePush::Smart, true, &ctx),
            Some(ReviewReason::TooManyCommits { count: 6, max: 5 })
        );
        assert_eq!(
            review_required(ReviewBeforePush::OnlyWhenRequired, true, &ctx),
            None
        );
    }

    #[test]
    fn notes_unavailable_fails_safe_to_review() {
        let protected = default_protected();
        let mut ctx = safe_ctx(&protected);
        ctx.unresolved_todos = None;
        for mode in [
            ReviewBeforePush::Always,
            ReviewBeforePush::Smart,
            ReviewBeforePush::OnlyWhenRequired,
        ] {
            assert_eq!(
                review_required(mode, true, &ctx),
                Some(ReviewReason::NotesUnavailable)
            );
        }
    }

    fn any_mode() -> impl Strategy<Value = ReviewBeforePush> {
        prop_oneof![
            Just(ReviewBeforePush::Always),
            Just(ReviewBeforePush::Smart),
            Just(ReviewBeforePush::OnlyWhenRequired),
        ]
    }

    proptest! {
        #[test]
        fn force_push_never_skips_review(
            mode in any_mode(),
            explicit_direct in any::<bool>(),
            publishes in any::<bool>(),
            ahead in 0u32..50,
            behind in 0u32..50,
            todos in prop::option::of(0usize..10),
            branch in "[a-z0-9/_-]{1,20}",
        ) {
            let protected = default_protected();
            let ctx = PushReviewContext {
                target_branch: &branch,
                force_with_lease: true,
                publishes,
                ahead,
                behind,
                unresolved_todos: todos,
                protected_branches: &protected,
                max_direct_commits: DEFAULT_DIRECT_PUSH_MAX_COMMITS,
            };
            prop_assert_eq!(
                review_required(mode, explicit_direct, &ctx),
                Some(ReviewReason::ForcePush)
            );
        }

        #[test]
        fn unresolved_todos_never_skip_review(
            mode in any_mode(),
            explicit_direct in any::<bool>(),
            publishes in any::<bool>(),
            ahead in 0u32..50,
            behind in 0u32..50,
            todos in 1usize..100,
            branch in "[a-z0-9/_-]{1,20}",
        ) {
            let protected = default_protected();
            let ctx = PushReviewContext {
                target_branch: &branch,
                force_with_lease: false,
                publishes,
                ahead,
                behind,
                unresolved_todos: Some(todos),
                protected_branches: &protected,
                max_direct_commits: DEFAULT_DIRECT_PUSH_MAX_COMMITS,
            };
            prop_assert_eq!(
                review_required(mode, explicit_direct, &ctx),
                Some(ReviewReason::UnresolvedTodos(todos))
            );
        }

        #[test]
        fn protected_branch_never_skips_review(
            mode in any_mode(),
            explicit_direct in any::<bool>(),
            publishes in any::<bool>(),
            ahead in 0u32..50,
            behind in 0u32..50,
            branch in "[a-z0-9/_-]{1,20}",
        ) {
            let protected = vec![branch.clone()];
            let ctx = PushReviewContext {
                target_branch: &branch,
                force_with_lease: false,
                publishes,
                ahead,
                behind,
                unresolved_todos: Some(0),
                protected_branches: &protected,
                max_direct_commits: DEFAULT_DIRECT_PUSH_MAX_COMMITS,
            };
            prop_assert_eq!(
                review_required(mode, explicit_direct, &ctx),
                Some(ReviewReason::ProtectedBranch(branch))
            );
        }

        #[test]
        fn smart_mode_enforces_commit_limit(
            explicit_direct in any::<bool>(),
            ahead in 0u32..30,
            max_direct_commits in 0u32..15,
        ) {
            let protected = default_protected();
            let ctx = PushReviewContext {
                target_branch: "feat/work",
                force_with_lease: false,
                publishes: false,
                ahead,
                behind: 0,
                unresolved_todos: Some(0),
                protected_branches: &protected,
                max_direct_commits,
            };
            let result = review_required(ReviewBeforePush::Smart, explicit_direct, &ctx);
            if ahead > max_direct_commits {
                prop_assert_eq!(
                    result,
                    Some(ReviewReason::TooManyCommits {
                        count: ahead,
                        max: max_direct_commits,
                    })
                );
            } else {
                prop_assert_eq!(result, None);
            }
        }
    }
}
