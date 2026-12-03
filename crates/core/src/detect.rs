//! Repo-state detection rules (`docs/spec/core-design.md` → "Repo state
//! detection"), as pure functions over a description of what the shell found
//! in the git dir. The shell does the reading; the decisions live here.

use std::num::NonZeroU32;

use crate::state::{Conflicts, Phase, Sequence};

/// Which in-progress markers exist in the worktree's own git dir, with the
/// raw text of their counter files. A missing directory is `None`. Built
/// only by the shell, which reads and never decides.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Markers {
    pub rebase_merge: Option<RebaseFiles>,
    pub rebase_apply: Option<ApplyDir>,
    pub merge_head: bool,
    pub cherry_pick_head: bool,
    pub revert_head: bool,
    /// The raw text of `sequencer/todo`; `None` when it is missing or
    /// unreadable.
    pub sequencer_todo: Option<String>,
    /// `BISECT_START` or `BISECT_LOG` exists.
    pub bisect: bool,
}

/// The two counter files inside a rebase directory: `msgnum` and `end` for
/// `rebase-merge/`, `next` and `last` for `rebase-apply/`. Missing files are
/// `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RebaseFiles {
    pub step: Option<String>,
    pub total: Option<String>,
    pub edit: bool,
    /// `message` exists: git has a commit waiting for what is staged. Read
    /// for `rebase-merge/` only.
    pub message: bool,
    pub origin: Option<crate::RebaseOrigin>,
}

/// `rebase-apply/`, which both `git am` and `git rebase --apply` use.
/// `applying` is whether the file `rebase-apply/applying` exists: git's own
/// rule (`wt-status.c`) is that it marks `git am`, and its absence a rebase.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApplyDir {
    pub files: RebaseFiles,
    pub applying: bool,
}

/// The command of a `sequencer/todo` line that a cherry-pick or revert
/// writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SequenceVerb {
    Pick,
    Revert,
}

/// Parses a counter file: a decimal number, optionally surrounded by
/// whitespace (git writes a trailing newline). Anything else is `None`.
pub fn parse_counter(text: &str) -> Option<u32> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// Parses `sequencer/todo`. Lines are split on `\n` with a trailing `\r`
/// trimmed; blank lines and lines starting with `#` are skipped. Every other
/// line must start with a known verb (`pick` or `p`, `revert` or `r`)
/// followed by whitespace or the end of the line, or the whole file is not
/// trusted (`None`). No command at all is `None`. The verb is the first
/// command's; `remaining` counts the commands (saturating at `u32::MAX`).
pub fn parse_sequencer_todo(text: &str) -> Option<(SequenceVerb, Sequence)> {
    let mut first = None;
    let mut count: u32 = 0;
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let token_end = line
            .find(|c: char| c.is_ascii_whitespace())
            .unwrap_or(line.len());
        let verb = match &line[..token_end] {
            "pick" | "p" => SequenceVerb::Pick,
            "revert" | "r" => SequenceVerb::Revert,
            _ => return None,
        };
        first.get_or_insert(verb);
        count = count.saturating_add(1);
    }
    Some((
        first?,
        Sequence {
            remaining: NonZeroU32::new(count)?,
        },
    ))
}

/// Applies the ordered rules; the first match decides (`docs/spec/core-design.md`
/// → "Repo state detection"). `conflicts` is what the index says (stages
/// 1-3) and is carried untouched by every phase that can have them.
///
/// 1. `rebase-merge/` → `Rebasing`.
/// 2. `rebase-apply/` with `applying` → `Applying` (`git am`).
/// 3. `rebase-apply/` without it → `Rebasing` (`git rebase --apply`, or the
///    moment git created the directory).
/// 4. `MERGE_HEAD` → `Merging`.
/// 5. `CHERRY_PICK_HEAD` → `CherryPicking`, with the todo's sequence.
/// 6. `REVERT_HEAD` → `Reverting`, with the todo's sequence.
/// 7. a todo whose first verb is `pick` → `CherryPicking` (the resolution
///    was committed; `--continue` is still pending, as `git status` says).
/// 8. a todo whose first verb is `revert` → `Reverting`.
/// 9. bisect markers → `Bisecting`.
/// 10. otherwise `Clean`.
///
/// A rebase or am directory whose counters are missing or unreadable (git
/// creates the directory a moment before it writes them) reports step and
/// total 0.
pub fn detect_phase(markers: &Markers, conflicts: Conflicts) -> Phase {
    let sequence = markers
        .sequencer_todo
        .as_deref()
        .and_then(parse_sequencer_todo);
    if let Some(files) = &markers.rebase_merge {
        return rebasing(files, conflicts, !files.message);
    }
    if let Some(dir) = &markers.rebase_apply {
        if dir.applying {
            return Phase::Applying {
                step: counter(dir.files.step.as_deref()),
                total: counter(dir.files.total.as_deref()),
                conflicts,
            };
        }
        return rebasing(&dir.files, conflicts, false);
    }
    if markers.merge_head {
        return Phase::Merging { conflicts };
    }
    if markers.cherry_pick_head {
        return Phase::CherryPicking {
            conflicts,
            sequence: sequence.map(|(_, sequence)| sequence),
        };
    }
    if markers.revert_head {
        return Phase::Reverting {
            conflicts,
            sequence: sequence.map(|(_, sequence)| sequence),
        };
    }
    match sequence {
        Some((SequenceVerb::Pick, sequence)) => Phase::CherryPicking {
            conflicts,
            sequence: Some(sequence),
        },
        Some((SequenceVerb::Revert, sequence)) => Phase::Reverting {
            conflicts,
            sequence: Some(sequence),
        },
        None if markers.bisect => Phase::Bisecting,
        None => Phase::Clean,
    }
}

fn counter(text: Option<&str>) -> u32 {
    text.and_then(parse_counter).unwrap_or(0)
}

fn rebasing(files: &RebaseFiles, conflicts: Conflicts, no_commit: bool) -> Phase {
    Phase::Rebasing {
        step: counter(files.step.as_deref()),
        total: counter(files.total.as_deref()),
        pause: if !conflicts.all_resolved() {
            crate::RebasePause::Conflict
        } else if files.edit {
            crate::RebasePause::Edit
        } else if no_commit {
            crate::RebasePause::NoCommit
        } else if !conflicts.files().is_empty() {
            crate::RebasePause::Conflict
        } else {
            crate::RebasePause::Other
        },
        origin: files.origin.clone(),
        conflicts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::RepoPath;
    use proptest::prelude::*;

    fn files() -> impl Strategy<Value = RebaseFiles> {
        let text = proptest::option::of("\\PC{0,6}");
        (text.clone(), text, any::<bool>(), any::<bool>()).prop_map(
            |(step, total, edit, message)| RebaseFiles {
                step,
                total,
                edit,
                message,
                origin: None,
            },
        )
    }

    /// One command line of a todo, as git or a user may write it.
    fn command(verb: SequenceVerb) -> impl Strategy<Value = String> {
        let token = match verb {
            SequenceVerb::Pick => prop_oneof![Just("pick"), Just("p")].boxed(),
            SequenceVerb::Revert => prop_oneof![Just("revert"), Just("r")].boxed(),
        };
        (
            token,
            prop_oneof![Just(" "), Just("\t"), Just("  ")],
            "[0-9a-f]{7,40}",
            "\\PC{0,16}",
        )
            .prop_map(|(token, gap, oid, subject)| format!("{token}{gap}{oid} {subject}"))
    }

    /// A line git skips: blank, only whitespace, or a comment.
    fn noise() -> impl Strategy<Value = String> {
        prop_oneof![
            Just(String::new()),
            Just("   ".to_owned()),
            Just("\t".to_owned()),
            "#\\PC{0,12}",
        ]
    }

    fn verb() -> impl Strategy<Value = SequenceVerb> {
        prop_oneof![Just(SequenceVerb::Pick), Just(SequenceVerb::Revert)]
    }

    /// A todo model: the commands' verbs in order, and the rendered text
    /// with noise lines between them, `\n` or `\r\n` endings, and an
    /// optional final newline.
    fn todo() -> impl Strategy<Value = (Vec<SequenceVerb>, String)> {
        proptest::collection::vec(verb(), 1..6)
            .prop_flat_map(|verbs| {
                let lines: Vec<_> = verbs
                    .iter()
                    .map(|verb| (proptest::collection::vec(noise(), 0..2), command(*verb)))
                    .collect();
                (
                    Just(verbs),
                    lines,
                    proptest::collection::vec(noise(), 0..2),
                    prop_oneof![Just("\n"), Just("\r\n")],
                    any::<bool>(),
                )
            })
            .prop_map(|(verbs, lines, tail, eol, final_newline)| {
                let mut all = Vec::new();
                for (before, command) in lines {
                    all.extend(before);
                    all.push(command);
                }
                all.extend(tail);
                let mut text = all.join(eol);
                if final_newline {
                    text.push_str(eol);
                }
                (verbs, text)
            })
    }

    /// What the oracle knows about `sequencer/todo`: missing, a valid todo
    /// whose first command has this verb, or garbage (must not be trusted).
    #[derive(Clone, Debug)]
    enum TodoModel {
        Missing,
        Valid(SequenceVerb),
        Garbage,
    }

    fn todo_marker() -> impl Strategy<Value = (TodoModel, Option<String>)> {
        prop_oneof![
            2 => Just((TodoModel::Missing, None)),
            3 => todo().prop_map(|(verbs, text)| (TodoModel::Valid(verbs[0]), Some(text))),
            1 => prop_oneof![
                Just(String::new()),
                Just("# only a comment\n".to_owned()),
                Just("edit abc\n".to_owned()),
                Just("pickx abc\n".to_owned()),
                Just("pick a\nexec make\n".to_owned()),
            ]
            .prop_map(|text| (TodoModel::Garbage, Some(text))),
        ]
    }

    fn markers() -> impl Strategy<Value = (Markers, TodoModel)> {
        (
            proptest::option::of(files()),
            proptest::option::of(
                (files(), any::<bool>()).prop_map(|(files, applying)| ApplyDir { files, applying }),
            ),
            any::<bool>(),
            any::<bool>(),
            any::<bool>(),
            todo_marker(),
            any::<bool>(),
        )
            .prop_map(
                |(
                    rebase_merge,
                    rebase_apply,
                    merge_head,
                    cherry_pick_head,
                    revert_head,
                    (model, sequencer_todo),
                    bisect,
                )| {
                    (
                        Markers {
                            rebase_merge,
                            rebase_apply,
                            merge_head,
                            cherry_pick_head,
                            revert_head,
                            sequencer_todo,
                            bisect,
                        },
                        model,
                    )
                },
            )
    }

    fn conflicts() -> impl Strategy<Value = Conflicts> {
        (
            proptest::collection::vec("[a-z/]{1,8}", 0..4),
            proptest::collection::vec("[a-z/]{1,8}", 0..3),
        )
            .prop_map(|(unresolved, resolved)| {
                Conflicts::from_parts(
                    unresolved
                        .into_iter()
                        .map(|path| (RepoPath(path), crate::conflict::ConflictKind::BothModified)),
                    resolved.into_iter().map(RepoPath),
                )
            })
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Kind {
        Clean,
        Bisecting,
        Merging,
        Rebasing,
        Applying,
        CherryPicking,
        Reverting,
    }

    fn kind(phase: &Phase) -> Kind {
        match phase {
            Phase::Clean => Kind::Clean,
            Phase::Bisecting => Kind::Bisecting,
            Phase::Merging { .. } => Kind::Merging,
            Phase::Rebasing { .. } => Kind::Rebasing,
            Phase::Applying { .. } => Kind::Applying,
            Phase::CherryPicking { .. } => Kind::CherryPicking,
            Phase::Reverting { .. } => Kind::Reverting,
        }
    }

    fn carried(phase: &Phase) -> Option<&Conflicts> {
        match phase {
            Phase::Clean | Phase::Bisecting => None,
            Phase::Merging { conflicts }
            | Phase::CherryPicking { conflicts, .. }
            | Phase::Reverting { conflicts, .. }
            | Phase::Rebasing { conflicts, .. }
            | Phase::Applying { conflicts, .. } => Some(conflicts),
        }
    }

    type Guard = fn(&Markers, &TodoModel) -> bool;

    /// The precedence table of `docs/spec/core-design.md`, written out as
    /// data. The oracle reads the todo from the model it was generated
    /// from, never through `parse_sequencer_todo`.
    const TABLE: [(Guard, Kind); 10] = [
        (|m, _| m.rebase_merge.is_some(), Kind::Rebasing),
        (
            |m, _| m.rebase_apply.as_ref().is_some_and(|d| d.applying),
            Kind::Applying,
        ),
        (
            |m, _| m.rebase_apply.as_ref().is_some_and(|d| !d.applying),
            Kind::Rebasing,
        ),
        (|m, _| m.merge_head, Kind::Merging),
        (|m, _| m.cherry_pick_head, Kind::CherryPicking),
        (|m, _| m.revert_head, Kind::Reverting),
        (
            |_, t| matches!(t, TodoModel::Valid(SequenceVerb::Pick)),
            Kind::CherryPicking,
        ),
        (
            |_, t| matches!(t, TodoModel::Valid(SequenceVerb::Revert)),
            Kind::Reverting,
        ),
        (|m, _| m.bisect, Kind::Bisecting),
        (|_, _| true, Kind::Clean),
    ];

    fn oracle(markers: &Markers, todo: &TodoModel) -> Kind {
        TABLE
            .iter()
            .find(|(guard, _)| guard(markers, todo))
            .map(|(_, kind)| *kind)
            .expect("the last row always matches")
    }

    proptest! {
        #[test]
        fn counters_round_trip_with_git_whitespace(
            number in any::<u32>(),
            tail in prop_oneof![Just(""), Just("\n"), Just("\r\n"), Just(" \n")],
        ) {
            prop_assert_eq!(parse_counter(&format!("{number}{tail}")), Some(number));
        }

        #[test]
        fn counters_only_accept_plain_decimals(text in "\\PC{0,12}") {
            let trimmed = text.trim();
            let expected = !trimmed.is_empty()
                && trimmed.bytes().all(|byte| byte.is_ascii_digit())
                && trimmed.parse::<u32>().is_ok();
            prop_assert_eq!(parse_counter(&text).is_some(), expected);
        }

        /// F1: total (no panic for any markers, including arbitrary todo
        /// text) and deterministic.
        #[test]
        fn detection_is_total_and_deterministic(
            (mut markers, _) in markers(),
            raw in proptest::option::of("(\\PC|\r|\n){0,40}"),
            use_raw in any::<bool>(),
            conflicts in conflicts(),
        ) {
            if use_raw {
                markers.sequencer_todo = raw;
            }
            let first = detect_phase(&markers, conflicts.clone());
            let second = detect_phase(&markers.clone(), conflicts);
            prop_assert_eq!(first, second);
        }

        /// F2 + F3: the first matching row of the table decides the kind,
        /// a sequence is present exactly when the todo is trusted, and
        /// conflicts are carried untouched (`Clean` and `Bisecting` none).
        #[test]
        fn first_matching_rule_wins((markers, todo) in markers(), conflicts in conflicts()) {
            let phase = detect_phase(&markers, conflicts.clone());
            prop_assert_eq!(kind(&phase), oracle(&markers, &todo));
            match &phase {
                Phase::CherryPicking { sequence, .. } | Phase::Reverting { sequence, .. } => {
                    prop_assert_eq!(sequence.is_some(), matches!(todo, TodoModel::Valid(_)));
                }
                Phase::Clean
                | Phase::Bisecting
                | Phase::Merging { .. }
                | Phase::Rebasing { .. }
                | Phase::Applying { .. } => {}
            }
            match carried(&phase) {
                Some(found) => prop_assert_eq!(found, &conflicts),
                None => prop_assert!(matches!(kind(&phase), Kind::Clean | Kind::Bisecting)),
            }
        }

        /// F4: `git am` is never mistaken for a rebase, whatever else exists
        /// below it in the table.
        #[test]
        fn am_is_never_a_rebase(
            (mut markers, _) in markers(),
            files in files(),
            conflicts in conflicts(),
        ) {
            markers.rebase_merge = None;
            markers.rebase_apply = Some(ApplyDir { files, applying: true });
            let phase = detect_phase(&markers, conflicts);
            prop_assert!(matches!(phase, Phase::Applying { .. }), "{:?}", phase);
        }

        /// F5: a bisect with nothing above it in the table is never `Clean`.
        #[test]
        fn bisect_is_never_clean((mut markers, todo) in markers(), conflicts in conflicts()) {
            // Switch off rules 1-8, keep everything else as generated
            // (counter files, a garbage or missing todo).
            markers.bisect = true;
            markers.rebase_merge = None;
            markers.rebase_apply = None;
            markers.merge_head = false;
            markers.cherry_pick_head = false;
            markers.revert_head = false;
            if matches!(todo, TodoModel::Valid(_)) {
                markers.sequencer_todo = None;
            }
            prop_assert_eq!(detect_phase(&markers, conflicts), Phase::Bisecting);
        }

        /// F6: a rendered todo parses back to its first verb and its command
        /// count, whatever comments, blank lines and line endings surround
        /// the commands.
        #[test]
        fn todo_round_trips_to_its_command_count((verbs, text) in todo()) {
            let (verb, sequence) = parse_sequencer_todo(&text).expect("a valid todo");
            prop_assert_eq!(verb, verbs[0]);
            prop_assert_eq!(sequence.remaining.get() as usize, verbs.len());
        }

        /// F6: one line with an unknown verb makes the whole todo untrusted.
        #[test]
        fn todo_with_an_unknown_verb_is_not_trusted(
            (_, text) in todo(),
            bad in "[a-z]{1,8}".prop_filter("not a known verb", |token| {
                !["pick", "p", "revert", "r"].contains(&token.as_str())
            }),
            at in any::<prop::sample::Index>(),
        ) {
            let mut lines: Vec<&str> = text.split('\n').collect();
            let line = format!("{bad} 0123abc subject");
            lines.insert(at.index(lines.len() + 1), &line);
            prop_assert_eq!(parse_sequencer_todo(&lines.join("\n")), None);
        }

        /// F6: no command at all is no sequence.
        #[test]
        fn todo_without_commands_is_none(lines in proptest::collection::vec(noise(), 0..5)) {
            prop_assert_eq!(parse_sequencer_todo(&lines.join("\n")), None);
        }

        #[test]
        fn rebase_step_and_total_come_from_the_matching_directory(
            step in any::<u32>(),
            total in any::<u32>(),
            use_apply in any::<bool>(),
        ) {
            let files = RebaseFiles {
                step: Some(format!("{step}\n")),
                total: Some(format!("{total}\n")),
                message: true,
                ..RebaseFiles::default()
            };
            let markers = if use_apply {
                Markers { rebase_apply: Some(ApplyDir { files, applying: false }), ..Markers::default() }
            } else {
                Markers { rebase_merge: Some(files), ..Markers::default() }
            };
            prop_assert_eq!(
                detect_phase(&markers, Conflicts::default()),
                Phase::Rebasing { step, total, conflicts: Conflicts::default(), pause: Default::default(), origin: None }
            );
        }

        #[test]
        fn am_step_and_total_come_from_next_and_last(step in any::<u32>(), total in any::<u32>()) {
            let markers = Markers {
                rebase_apply: Some(ApplyDir {
                    files: RebaseFiles {
                        step: Some(format!("{step}\n")),
                        total: Some(format!("{total}\n")),
                        ..RebaseFiles::default()
                    },
                    applying: true,
                }),
                ..Markers::default()
            };
            prop_assert_eq!(
                detect_phase(&markers, Conflicts::default()),
                Phase::Applying { step, total, conflicts: Conflicts::default() }
            );
        }

        #[test]
        fn rebase_merge_wins_over_rebase_apply(
            step in any::<u32>(),
            other in any::<u32>(),
            applying in any::<bool>(),
        ) {
            let markers = Markers {
                rebase_merge: Some(RebaseFiles { step: Some(step.to_string()), total: None, ..RebaseFiles::default() }),
                rebase_apply: Some(ApplyDir {
                    files: RebaseFiles { step: Some(other.to_string()), total: None, ..RebaseFiles::default() },
                    applying,
                }),
                ..Markers::default()
            };
            let Phase::Rebasing { step: found, .. } = detect_phase(&markers, Conflicts::default())
            else {
                panic!("not rebasing");
            };
            prop_assert_eq!(found, step);
        }
    }

    proptest! {
        /// `R22`: "no commit waiting" is the merge backend without its
        /// `message` file, once nothing is unresolved and it is no edit stop.
        #[test]
        fn no_commit_is_a_merge_backend_stop_without_a_message(
            files in files(),
            merge in any::<bool>(),
        ) {
            let expected = merge && !files.message && !files.edit;
            let markers = if merge {
                Markers { rebase_merge: Some(files), ..Markers::default() }
            } else {
                Markers {
                    rebase_apply: Some(ApplyDir { files, applying: false }),
                    ..Markers::default()
                }
            };
            let Phase::Rebasing { pause, .. } = detect_phase(&markers, Conflicts::default()) else {
                panic!("not rebasing");
            };
            prop_assert_eq!(pause == crate::RebasePause::NoCommit, expected);
        }
    }

    #[test]
    fn missing_counters_read_as_zero() {
        let markers = Markers {
            rebase_merge: Some(RebaseFiles::default()),
            ..Markers::default()
        };
        assert_eq!(
            detect_phase(&markers, Conflicts::default()),
            Phase::Rebasing {
                step: 0,
                total: 0,
                conflicts: Conflicts::default(),
                pause: crate::RebasePause::NoCommit,
                origin: None
            }
        );
        let markers = Markers {
            rebase_apply: Some(ApplyDir {
                files: RebaseFiles::default(),
                applying: true,
            }),
            ..Markers::default()
        };
        assert_eq!(
            detect_phase(&markers, Conflicts::default()),
            Phase::Applying {
                step: 0,
                total: 0,
                conflicts: Conflicts::default()
            }
        );
    }

    #[test]
    fn todo_as_git_writes_it() {
        let text = "pick 1a2b3c4 Second\npick 5d6e7f8 Third\n";
        assert_eq!(
            parse_sequencer_todo(text),
            Some((
                SequenceVerb::Pick,
                Sequence {
                    remaining: NonZeroU32::new(2).unwrap()
                }
            ))
        );
        assert_eq!(
            parse_sequencer_todo("revert 1a2b3c4 Revert me\r\n"),
            Some((
                SequenceVerb::Revert,
                Sequence {
                    remaining: NonZeroU32::MIN
                }
            ))
        );
        // A verb must be followed by whitespace or the end of the line.
        assert_eq!(parse_sequencer_todo("p"), parse_sequencer_todo("p\n"));
        assert_eq!(parse_sequencer_todo("picking abc"), None);
    }

    #[test]
    fn a_committed_resolution_keeps_the_sequence_phase() {
        // Rule 7/8: CHERRY_PICK_HEAD is gone (the user committed), the todo
        // is still there.
        let pick = Markers {
            sequencer_todo: Some("pick 1a2b3c4 Second\npick 5d6e7f8 Third\n".into()),
            bisect: true,
            ..Markers::default()
        };
        assert!(matches!(
            detect_phase(&pick, Conflicts::default()),
            Phase::CherryPicking {
                sequence: Some(Sequence { remaining }),
                ..
            } if remaining.get() == 2
        ));
        let revert = Markers {
            sequencer_todo: Some("revert 1a2b3c4 x\n".into()),
            ..Markers::default()
        };
        assert!(matches!(
            detect_phase(&revert, Conflicts::default()),
            Phase::Reverting {
                sequence: Some(_),
                ..
            }
        ));
    }
}
