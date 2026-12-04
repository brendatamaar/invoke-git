//! Sequence-level decision conformance (F4) for Law 15: partial staging
//! changes only the selected lines.
//!
//! Each case is a short sequence of edits, hunk and line stages and
//! unstages on the real core and shell; every partial stage or unstage the
//! app applied is recorded in the F3 diff `Case7` layout (kind 15) and the
//! whole sequence goes to `specs/bend/decisions/RUN.bend` once, where
//! `specs/bend/diff/REF.bend` `expected` judges it. The twin compares the
//! repos after every step, as in `model_based.rs`.
//!
//! `INVOKE_BEND` (`required` | unset | `off`) and `INVOKE_BEND_TIMEOUT` as
//! in F3; `INVOKE_HARNESS_CASES` sets the number of sequences (default 32
//! here). On Windows and macOS the decision check is skipped with a message.

use harness::content::change;
use harness::transition::{Pick, Transition};
use harness::world::World;
use proptest::prelude::*;
use proptest::test_runner::Config;

fn pick() -> impl Strategy<Value = Pick> {
    prop_oneof![
        1 => (0..8usize).prop_map(Pick::Hunk),
        2 => (0..8usize, any::<u32>()).prop_map(|(hunk, mask)| Pick::Lines { hunk, mask }),
    ]
}

fn step() -> impl Strategy<Value = Transition> {
    let file = 0..3usize;
    prop_oneof![
        3 => (file.clone(), change()).prop_map(|(file, change)| Transition::WriteFile { file, change }),
        4 => (file.clone(), pick()).prop_map(|(file, pick)| Transition::Stage { file, pick }),
        2 => (file, pick()).prop_map(|(file, pick)| Transition::Unstage { file, pick }),
    ]
}

fn cases() -> u32 {
    std::env::var("INVOKE_HARNESS_CASES")
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(32)
}

proptest! {
    #![proptest_config(Config {
        cases: cases(),
        failure_persistence: None,
        max_shrink_iters: 200,
        ..Config::default()
    })]

    /// Law 15 (owner): every partial stage or unstage the app applied in a
    /// sequence matches the Bend diff reference for the repo's own texts.
    #[test]
    fn law_15_partial_staging_changes_only_selected_lines(
        steps in prop::collection::vec(step(), 1..14),
        skip_hash in prop::bool::weighted(0.25),
    ) {
        let mut world = World::with_options(None, skip_hash);
        for transition in steps {
            world.step(transition);
        }
        world.check_decisions();
    }
}

/// The sequences do reach the law: a hunk stage after an edit records one
/// kind-15 case (so the owner above never passes on zero cases).
#[test]
fn law_15_cases_are_recorded() {
    use harness::content::{Change, Eol};
    let mut world = World::new();
    world.step(Transition::WriteFile {
        file: 0,
        change: Change::Whole {
            lines: vec!["one".into(), "two".into()],
            eol: Eol::Lf,
            final_newline: true,
        },
    });
    world.step(Transition::Stage {
        file: 0,
        pick: Pick::Lines { hunk: 0, mask: 1 },
    });
    let l15 = world
        .app
        .recorder
        .cases
        .iter()
        .filter(|case| case.ns.first() == Some(&15))
        .count();
    assert_eq!(l15, 1, "one partial stage, one law 15 case");
}

/// The check can fail: Bend answers `fail` for a known-bad law 15 case.
#[test]
fn law_15_canary_is_refused() {
    if !cfg!(target_os = "linux") || harness::bend::bend_available().is_none() {
        return;
    }
    let run = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../specs/bend/decisions/RUN.bend");
    let input = harness::record::frame(harness::record::MODE_DECISIONS, &[harness::l15::canary()]);
    let verdicts = harness::bend::run(&run, &input, 1);
    assert!(
        matches!(verdicts[0], harness::bend::Verdict::Fail(_)),
        "the law 15 canary got {:?}, not fail",
        verdicts[0]
    );
}
