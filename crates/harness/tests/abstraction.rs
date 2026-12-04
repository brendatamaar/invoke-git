//! The abstraction tests of `docs/phases/F4-decision-invariants.md` §2: the
//! recorder's abstraction is not proven, so it is tested. Each test was
//! seen failing once on a bug planted in the recorder (see the phase's
//! Handoff notes for the bug and the failure).

use std::fs;
use std::time::{Duration, SystemTime};

use harness::app::Outside;
use harness::content::{Change, Eol};
use harness::gitdir::{RepoDir, Root};
use harness::record::{self, Enc, Interner, RawIndex, Recorder};
use harness::transition::{Pick, Transition};
use harness::world::World;
use invoke_core::{
    ConflictRefusal, ErrorClass, Failure, IndexEffect, Irreversible, OpOutcome, Refusal,
};
use proptest::prelude::*;

// ---- 1 ----------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig {
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    /// Equal bytes give equal numbers, different bytes different ones, and
    /// the order values arrive in does not change which are equal.
    #[test]
    fn interner_is_injective_and_stable(
        // A small alphabet, so equal and nearly equal values are common.
        values in prop::collection::vec(prop::collection::vec(0..3u8, 0..5), 1..24),
    ) {
        let mut forward = Interner::default();
        let mut backward = Interner::default();
        let ids: Vec<u64> = values.iter().map(|v| forward.value(v)).collect();
        let back: Vec<u64> = values.iter().rev().map(|v| backward.value(v)).collect();
        let back: Vec<u64> = back.into_iter().rev().collect();
        for (i, a) in values.iter().enumerate() {
            prop_assert_eq!(forward.value(a), ids[i], "stable on repeat");
            for (j, b) in values.iter().enumerate() {
                prop_assert_eq!(ids[i] == ids[j], a == b);
                prop_assert_eq!(back[i] == back[j], a == b);
            }
        }
    }
}

// ---- 2 ----------------------------------------------------------------------

fn fixture(root: &Root, name: &str, skip_hash: bool) -> RepoDir {
    let dir = RepoDir::init(&root.path, name);
    if skip_hash {
        assert!(dir.git(&["config", "index.skipHash", "true"]).ok);
    }
    dir.write("a.txt", "alpha\n");
    dir.write("b.txt", "bravo\n");
    assert!(dir.git(&["add", "-A"]).ok);
    assert!(dir.git(&["commit", "-q", "-m", "init"]).ok);
    // Settle racy stat data, so the refreshes below are the only change.
    assert!(dir.git(&["update-index", "-q", "--really-refresh"]).ok);
    dir
}

/// The recorder's identity of the index: the interned bytes before the
/// trailer, and the trailer-is-zero flag.
fn identity(dir: &RepoDir, interner: &mut Interner) -> Vec<u64> {
    let mut enc = Enc::new(0, interner);
    enc.index(&record::observe_index(dir));
    enc.ns
}

fn tree(dir: &RepoDir) -> String {
    dir.git(&["write-tree"]).text()
}

fn touch(dir: &RepoDir, path: &str) {
    let file = fs::File::options()
        .write(true)
        .open(dir.full(path))
        .unwrap();
    file.set_modified(SystemTime::now() + Duration::from_secs(7))
        .unwrap();
}

/// (a) a stat-only refresh, (b) a same-size restage, (c) an intent-to-add
/// entry change the identity; a `write-tree` identity is blind to (a) and
/// (c). (d) with `index.skipHash` the identity follows the content: the
/// same body with a real trailer is the same identity, and `index_id`
/// agrees.
#[test]
fn index_identity_sees_every_byte() {
    let root = Root::new();
    let dir = fixture(&root, "bytes", false);
    let mut interner = Interner::default();

    let start = (identity(&dir, &mut interner), tree(&dir));
    touch(&dir, "a.txt");
    assert!(dir.git(&["update-index", "-q", "--refresh"]).ok);
    let refreshed = (identity(&dir, &mut interner), tree(&dir));
    assert_ne!(refreshed.0, start.0, "(a) a refresh rewrites stat data");
    assert_eq!(refreshed.1, start.1, "(a) write-tree cannot see it");

    dir.write("a.txt", "alphA\n");
    assert!(dir.git(&["add", "a.txt"]).ok);
    let restaged = identity(&dir, &mut interner);
    assert_ne!(restaged, refreshed.0, "(b) same size, other bytes");

    let before_ita = (restaged, tree(&dir));
    dir.write("new.txt", "new\n");
    assert!(dir.git(&["add", "-N", "new.txt"]).ok);
    let ita = (identity(&dir, &mut interner), tree(&dir));
    assert_ne!(ita.0, before_ita.0, "(c) intent-to-add changes the file");
    assert_eq!(ita.1, before_ita.1, "(c) write-tree cannot see it");

    // (d)
    let skip = fixture(&root, "skip", true);
    let bytes = fs::read(skip.paths.git_dir.join("index")).unwrap();
    let (body, zero) = RawIndex::File(bytes.clone())
        .body()
        .map(|(b, z)| (b.to_vec(), z))
        .unwrap();
    assert!(zero, "(d) index.skipHash writes an all-zero trailer");
    // The same body with the checksum git writes without skipHash.
    let mut hashed = body.clone();
    hashed.extend(sha1_of(&skip, &body));
    // git itself accepts the hashed copy (it verifies the checksum).
    fs::write(skip.paths.git_dir.join("index"), &hashed).unwrap();
    assert!(
        skip.git(&["-c", "index.skipHash=false", "ls-files"]).ok,
        "(d) the checksum is git's"
    );
    let a = identity_of(&RawIndex::File(bytes.clone()), &mut interner);
    let b = identity_of(&RawIndex::File(hashed.clone()), &mut interner);
    assert_eq!(a[1..3], b[1..3], "(d) the same body is the same identity");
    let scratch = root.path.join("scratch");
    fs::create_dir_all(&scratch).unwrap();
    assert_eq!(
        record::app_index_id(&scratch, &bytes),
        record::app_index_id(&scratch, &hashed),
        "(d) index_id agrees"
    );
}

fn identity_of(index: &RawIndex, interner: &mut Interner) -> Vec<u64> {
    let mut enc = Enc::new(0, interner);
    enc.index(index);
    enc.ns
}

/// SHA-1 of the body: the shell's digest of a zero-trailer file (the
/// checksum git writes without skipHash), so the "hashed" copy below is
/// git's own non-skipHash form of the same body. `git ls-files` must
/// accept it as a valid index.
fn sha1_of(dir: &RepoDir, body: &[u8]) -> Vec<u8> {
    let scratch = dir.paths.workdir.join("..").join("sha-scratch");
    fs::create_dir_all(&scratch).unwrap();
    let mut zero = body.to_vec();
    zero.extend([0u8; record::HASH_LEN]);
    match record::app_index_id(&scratch, &zero) {
        invoke_core::IndexId::Checksum(oid) => (0..record::HASH_LEN)
            .map(|i| u8::from_str_radix(&oid.as_hex()[2 * i..2 * i + 2], 16).unwrap())
            .collect(),
        other => panic!("no checksum: {other:?}"),
    }
}

// ---- 3 ----------------------------------------------------------------------

/// `R02` at sequence level: the recorder pairs every new index file with
/// earlier ones, the app's answer (`index_id` equal) next to the
/// identities. Bend judges these cases; here the same partition is checked
/// so the test also runs without Bend.
#[test]
fn rust_index_id_partitions_like_bytes() {
    let root = Root::new();
    let scratch = root.path.join("scratch");
    fs::create_dir_all(&scratch).unwrap();
    let mut recorder = Recorder::default();
    for skip_hash in [false, true] {
        let dir = fixture(&root, if skip_hash { "skip3" } else { "plain3" }, skip_hash);
        let see = |recorder: &mut Recorder| {
            recorder.saw_index(&record::observe_index(&dir), &scratch);
        };
        see(&mut recorder);
        touch(&dir, "a.txt");
        assert!(dir.git(&["update-index", "-q", "--refresh"]).ok);
        see(&mut recorder);
        dir.write("a.txt", "alphA\n");
        assert!(dir.git(&["add", "a.txt"]).ok);
        see(&mut recorder);
        dir.write("a.txt", "alpha\n");
        assert!(dir.git(&["add", "a.txt"]).ok);
        see(&mut recorder);
        dir.write("n.txt", "n\n");
        assert!(dir.git(&["add", "-N", "n.txt"]).ok);
        see(&mut recorder);
    }
    let pairs: Vec<&Vec<u64>> = recorder
        .cases
        .iter()
        .map(|case| &case.ns)
        .filter(|ns| ns[0] == 1)
        .collect();
    assert!(pairs.len() >= 10, "too few pairs: {}", pairs.len());
    if cfg!(target_os = "linux") && harness::bend::bend_available().is_some() {
        let run = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../specs/bend/decisions/RUN.bend");
        let cases: Vec<Vec<u64>> = recorder.cases.iter().map(|c| c.ns.clone()).collect();
        let input = record::frame(record::MODE_DECISIONS, &cases);
        let verdicts = harness::bend::run(&run, &input, cases.len());
        for (i, verdict) in verdicts.iter().enumerate() {
            assert_eq!(
                *verdict,
                harness::bend::Verdict::Ok,
                "decision R02 failed at case {i}: {verdict:?}"
            );
        }
    }
    for ns in pairs {
        // 1, (1 body skip), (1 body skip), same
        assert_eq!(ns.len(), 8, "{ns:?}");
        let same_body = ns[2] == ns[5];
        let app_same = ns[7] == 1;
        assert_eq!(
            same_body, app_same,
            "index_id and the byte identity disagree: {ns:?}"
        );
    }
}

// ---- 4 and 5 ------------------------------------------------------------------

fn edit(text: &str) -> Transition {
    Transition::WriteFile {
        file: 0,
        change: Change::Whole {
            lines: vec![text.into()],
            eol: Eol::Lf,
            final_newline: true,
        },
    }
}

/// Every command's expectation matches what the harness observed before
/// the window (checked inline at each command: `abstraction:` panics).
/// Writes with a disturbance in their window are the interesting part.
#[test]
fn observed_expect_matches_command_expect() {
    let mut world = World::new();
    world.step(edit("one"));
    for outside in [
        Outside::RestageSameSize,
        Outside::Refresh,
        Outside::IntentToAdd,
        Outside::OutsideCommit,
        Outside::HoldLock,
    ] {
        world.step(edit(&format!("{outside:?}")));
        world.step(Transition::InWindow {
            write: Box::new(Transition::Stage {
                file: 0,
                pick: Pick::Hunk(0),
            }),
            outside,
            before_snapshot: false,
        });
        world.step(Transition::InWindow {
            write: Box::new(Transition::Commit {
                message: "c".into(),
                amend: false,
            }),
            outside,
            before_snapshot: true,
        });
    }
    let kinds: Vec<u64> = world
        .app
        .recorder
        .cases
        .iter()
        .map(|case| case.ns[0])
        .collect();
    assert!(kinds.contains(&2), "R01 cases recorded: {kinds:?}");
    assert!(kinds.contains(&3), "SNAP cases recorded: {kinds:?}");
}

/// Every undo entry the core records is what the harness observed around
/// the operation (checked inline at each new entry: `abstraction:`
/// panics), including the top entry re-based after an undo.
#[test]
fn recorded_entry_matches_observation() {
    let mut world = World::new();
    world.step(edit("one"));
    world.step(Transition::Stage {
        file: 0,
        pick: Pick::File,
    });
    world.step(Transition::Commit {
        message: "first".into(),
        amend: false,
    });
    world.step(Transition::CreateBranch {
        name: 1,
        switch: true,
        start_back: false,
    });
    world.step(edit("two"));
    world.step(Transition::Stage {
        file: 0,
        pick: Pick::Hunk(0),
    });
    world.step(Transition::Undo);
    world.step(Transition::Undo);
    world.step(Transition::Undo);
    let recorded = world
        .app
        .recorder
        .ops
        .values()
        .filter(|seen| seen.after.is_some())
        .count();
    assert!(recorded >= 3, "entries observed: {recorded}");
    let kinds: Vec<u64> = world
        .app
        .recorder
        .cases
        .iter()
        .map(|case| case.ns[0])
        .collect();
    for kind in [4, 5, 6, 7] {
        assert!(kinds.contains(&kind), "kind {kind} recorded: {kinds:?}");
    }
}

// ---- 6 ----------------------------------------------------------------------

fn distinct(codes: &[Vec<u64>]) {
    for (i, a) in codes.iter().enumerate() {
        for b in &codes[i + 1..] {
            assert_ne!(a, b, "two decisions map to the same wire value");
        }
    }
}

/// Every app decision maps to a wire value (the `match`es in `record.rs`
/// have no `_`, so a new variant does not compile until it is mapped), and
/// different decisions map to different values.
#[test]
fn decision_mapping_is_total() {
    let failed = |class| {
        OpOutcome::Failed(Failure {
            class,
            details: String::new(),
        })
    };
    assert_eq!(record::app_class(&OpOutcome::Succeeded, false, false), 2);
    assert_eq!(record::app_class(&OpOutcome::Cancelled, false, false), 2);
    assert_eq!(
        record::app_class(&failed(ErrorClass::PreconditionChanged), false, false),
        0
    );
    assert_eq!(
        record::app_class(&failed(ErrorClass::Expected), false, true),
        1
    );
    for class in [
        ErrorClass::Expected,
        ErrorClass::Auth,
        ErrorClass::Environment,
        ErrorClass::Network,
        ErrorClass::Rejected,
        ErrorClass::Bug,
    ] {
        assert_eq!(record::app_class(&failed(class), false, false), 2);
    }
    let changed = std::panic::catch_unwind(|| {
        record::app_class(&failed(ErrorClass::PreconditionChanged), true, false)
    });
    assert!(
        changed.is_err(),
        "a refusal after the disk changed is not a precheck"
    );

    let reports: Vec<Vec<u64>> = [
        OpOutcome::Succeeded,
        OpOutcome::Cancelled,
        failed(ErrorClass::Bug),
    ]
    .iter()
    .map(|outcome| vec![record::report(outcome)])
    .collect();
    distinct(&reports);
    let whys: Vec<Vec<u64>> = [
        Irreversible::Push,
        Irreversible::StashRewroteFiles,
        Irreversible::StashNotOnTop,
        Irreversible::Pull,
        Irreversible::MergeConcluded,
        Irreversible::Continued,
    ]
    .into_iter()
    .map(|why| vec![record::why(why)])
    .collect();
    distinct(&whys);
    let effects: Vec<Vec<u64>> = [
        IndexEffect::Rewrites,
        IndexEffect::RestoreBytes,
        IndexEffect::Untouched,
        IndexEffect::RewritesTree,
    ]
    .into_iter()
    .map(|effect| vec![record::effect(effect)])
    .collect();
    distinct(&effects);

    let mut interner = Interner::default();
    let undo: Vec<Vec<u64>> = [
        Refusal::NothingToUndo,
        Refusal::NotUndoable(Irreversible::Push),
        Refusal::Changed(invoke_core::UndoMoved::Ref(invoke_core::RefName(
            "refs/heads/x".into(),
        ))),
        Refusal::Changed(invoke_core::UndoMoved::Head),
        Refusal::Changed(invoke_core::UndoMoved::Index),
        Refusal::RepoBusy,
    ]
    .iter()
    .map(|reason| {
        let mut enc = Enc::new(0, &mut interner);
        record::undo_reason(&mut enc, reason);
        enc.ns
    })
    .collect();
    distinct(&undo);
    let conflict: Vec<Vec<u64>> = [
        ConflictRefusal::NotInProgress,
        ConflictRefusal::PhaseChanged,
        ConflictRefusal::Unresolved { remaining: 1 },
        ConflictRefusal::StagedChanges,
        ConflictRefusal::SkipNotAvailable,
    ]
    .iter()
    .map(|reason| {
        let mut enc = Enc::new(0, &mut interner);
        record::conflict_reason(&mut enc, reason);
        enc.ns
    })
    .collect();
    distinct(&conflict);
    let push: Vec<Vec<u64>> = [
        Refusal::NotRead,
        Refusal::NoBranch,
        Refusal::NoRemoteValue(invoke_core::RefName("refs/remotes/origin/main".into())),
    ]
    .iter()
    .map(|reason| vec![record::push_request_reason(reason).expect("a request refusal")])
    .collect();
    distinct(&push);
    let dispatch: Vec<Vec<u64>> = [Refusal::BranchChanged, Refusal::RepoBusy]
        .iter()
        .map(|reason| vec![record::push_dispatch_reason(reason).expect("a dispatch refusal")])
        .collect();
    distinct(&dispatch);
    // A refusal that is not the decision's own is a recorder bug, never a
    // default value.
    assert!(std::panic::catch_unwind(|| record::push_request_reason(&Refusal::StaleDiff)).is_err());
}
