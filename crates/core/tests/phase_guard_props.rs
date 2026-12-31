//! F7: the guard matrix of `docs/spec/core-design.md` → "Phase FSM". Every
//! phase (including `Bisecting`, `Applying` and the sequence-only
//! cherry-pick and revert) is crossed with every kind of request, and the
//! outcome matches an independent statement of the matrix.

use std::num::NonZeroU32;

use invoke_core::*;
use proptest::prelude::*;

fn hex(c: char) -> Oid {
    Oid::from_hex(&c.to_string().repeat(40)).unwrap()
}

fn main_branch() -> BranchName {
    BranchName("main".into())
}

fn index() -> IndexId {
    IndexId::Checksum(hex('b'))
}

fn disk(phase: Phase) -> DiskState {
    DiskState {
        head: Head::Branch {
            name: main_branch(),
            oid: hex('a'),
        },
        phase,
        index: index(),
        // One staged file, so a plain commit has something to commit.
        status: StatusSnapshot::from_entries([StatusEntry {
            path: RepoPath("s.txt".into()),
            staged: Some(FileChange::Modified),
            unstaged: None,
        }]),
        refs: RefsSnapshot {
            refs: [
                (RefName("refs/heads/main".into()), hex('a')),
                (RefName("refs/heads/dev".into()), hex('c')),
                (RefName("refs/remotes/origin/main".into()), hex('a')),
            ]
            .into(),
            ..RefsSnapshot::default()
        },
        stashes: Vec::new(),
        lock: LockState::Free,
        advanced: Default::default(),
    }
}

fn opened(disk: DiskState) -> RepoState {
    let (state, commands) = open(RepoId {
        root_commit: None,
        remote_url: None,
    });
    let Command::ReadState { read, .. } = commands[0].clone() else {
        panic!("{commands:?}");
    };
    step(state, Event::StateRead { read, disk }).0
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

fn sequence() -> impl Strategy<Value = Option<Sequence>> {
    proptest::option::of((1..5u32).prop_map(|n| Sequence {
        remaining: NonZeroU32::new(n).unwrap(),
    }))
}

/// Every phase, with no conflicted files (so Continue is ready whenever
/// something is paused).
fn phase() -> impl Strategy<Value = (Kind, Phase)> {
    let none = Conflicts::default;
    prop_oneof![
        Just((Kind::Clean, Phase::Clean)),
        Just((Kind::Bisecting, Phase::Bisecting)),
        Just((Kind::Merging, Phase::Merging { conflicts: none() })),
        (1..4u32, 1..4u32).prop_map(move |(step, total)| (
            Kind::Rebasing,
            Phase::Rebasing {
                step,
                total,
                conflicts: none(),
                pause: RebasePause::Other,
                origin: None,
            }
        )),
        (1..4u32, 1..4u32).prop_map(move |(step, total)| (
            Kind::Applying,
            Phase::Applying {
                step,
                total,
                conflicts: none(),
            }
        )),
        sequence().prop_map(move |sequence| (
            Kind::CherryPicking,
            Phase::CherryPicking {
                conflicts: none(),
                sequence,
            }
        )),
        sequence().prop_map(move |sequence| (
            Kind::Reverting,
            Phase::Reverting {
                conflicts: none(),
                sequence,
            }
        )),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Request {
    Stage,
    Discard,
    Commit,
    Amend,
    Fetch,
    Push,
    Pull,
    CreateBranch,
    SwitchBranch,
    CreateTag,
    StashSave,
    CherryPick,
    Revert,
    Reset,
    EditRebasePlan,
    CheckoutPr,
    Continue,
    Skip,
    Abort,
}

const REQUESTS: [Request; 19] = [
    Request::Stage,
    Request::Discard,
    Request::Commit,
    Request::Amend,
    Request::Fetch,
    Request::Push,
    Request::Pull,
    Request::CreateBranch,
    Request::SwitchBranch,
    Request::CreateTag,
    Request::StashSave,
    Request::CherryPick,
    Request::Revert,
    Request::Reset,
    Request::EditRebasePlan,
    Request::CheckoutPr,
    Request::Continue,
    Request::Skip,
    Request::Abort,
];

fn event(request: Request) -> Event {
    let origin_main = RemoteBranch {
        remote: "origin".into(),
        branch: main_branch(),
    };
    match request {
        Request::Stage => Event::StageRequested(StageRequest {
            selection: Selection::File(RepoPath("u.txt".into())),
            patch: Patch("diff --git a/u.txt b/u.txt\n".into()),
            based_on: Expect {
                head: disk(Phase::Clean).head,
                index: index(),
            },
        }),
        Request::Discard => Event::DiscardRequested(DiscardRequest {
            selection: Selection::Lines {
                path: RepoPath("u.txt".into()),
                hunk: 0,
                lines: vec![1],
            },
            patch: Patch("diff --git a/u.txt b/u.txt\n".into()),
            based_on: index(),
            expect_file: Some(hex('e')),
        }),
        Request::Commit => Event::CommitRequested {
            message: "x".into(),
            amend: false,
        },
        Request::Amend => Event::CommitRequested {
            message: "x".into(),
            amend: true,
        },
        Request::Fetch => Event::FetchRequested {
            remote: "origin".into(),
        },
        Request::Push => Event::PushRequested {
            to: origin_main,
            force_with_lease: false,
            set_upstream: false,
        },
        Request::Pull => Event::PullRequested {
            from: origin_main,
            mode: PullMode::Merge,
        },
        Request::CreateBranch => Event::BranchCreateRequested {
            name: "new".into(),
            at: BranchStart::Head,
            switch: false,
        },
        Request::SwitchBranch => Event::BranchSwitchRequested(BranchName("dev".into())),
        Request::CreateTag => Event::TagCreateRequested {
            name: "v9".into(),
            at: BranchStart::Head,
            message: None,
        },
        Request::StashSave => Event::StashSaveRequested {
            message: "wip".into(),
            include_untracked: false,
        },
        Request::CherryPick => Event::CherryPickRequested(hex('c')),
        Request::Revert => Event::RevertRequested(hex('c')),
        Request::Reset => Event::ResetRequested {
            target: hex('c'),
            mode: ResetMode::Mixed,
        },
        Request::EditRebasePlan => Event::RebasePlanEdited(
            RebasePlan::new(hex('c'), vec![(hex('a'), RebaseAction::Pick)]).unwrap(),
        ),
        Request::CheckoutPr => Event::CheckoutPrRequested {
            remote: "origin".into(),
            remote_ref: RefName("refs/pull/1/head".into()),
            local_branch: "pr-1".into(),
        },
        Request::Continue => Event::ContinueRequested,
        Request::Skip => Event::SkipRequested,
        Request::Abort => Event::AbortRequested,
    }
}

/// What the matrix says happens.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Expected {
    /// A write is dispatched and nothing is refused.
    Runs,
    /// Refused for exactly this reason.
    Refused(Refusal),
    /// Not refused as busy; whether it then runs depends on things other
    /// than the phase (an unrelated refusal is fine).
    NotBusy,
}

/// The guard matrix, stated independently of `Phase::allows_local_writes`.
fn matrix(kind: Kind, request: Request) -> Expected {
    use Expected::{NotBusy, Refused, Runs};
    use Kind as K;
    use Request as R;
    let busy = Refused(Refusal::RepoBusy);
    let conflict = |reason| Refused(Refusal::Conflict(reason));
    let session = matches!(kind, K::Clean | K::Bisecting);
    match request {
        R::Stage => Runs,
        R::Discard | R::Fetch | R::Push => {
            if session {
                Runs
            } else {
                busy
            }
        }
        R::Commit => match kind {
            K::Clean | K::Bisecting | K::Merging => Runs,
            K::Rebasing | K::Applying | K::CherryPicking | K::Reverting => busy,
        },
        R::Amend => match kind {
            K::Clean | K::Bisecting => Runs,
            K::Merging => Refused(Refusal::Commit(CommitRefusal::AmendDuringMerge)),
            K::Rebasing | K::Applying | K::CherryPicking | K::Reverting => busy,
        },
        R::Pull
        | R::CreateBranch
        | R::SwitchBranch
        | R::CreateTag
        | R::StashSave
        | R::CherryPick
        | R::Revert
        | R::Reset
        | R::EditRebasePlan
        | R::CheckoutPr => {
            if kind == K::Clean {
                NotBusy
            } else {
                busy
            }
        }
        R::Continue | R::Abort => {
            if session {
                conflict(ConflictRefusal::NotInProgress)
            } else {
                Runs
            }
        }
        R::Skip => match kind {
            K::Clean | K::Bisecting => conflict(ConflictRefusal::NotInProgress),
            K::Rebasing | K::Applying => Runs,
            K::Merging | K::CherryPicking | K::Reverting => {
                conflict(ConflictRefusal::SkipNotAvailable)
            }
        },
    }
}

fn refusal(state: &RepoState) -> Option<&Refusal> {
    match &state.notice {
        Some(Notice::Refused { reason, .. }) => Some(reason),
        _ => None,
    }
}

proptest! {
    // 7 phase kinds x 19 requests: enough cases to hit every cell many times.
    #![proptest_config(ProptestConfig::with_cases(2048))]

    #[test]
    fn every_request_obeys_the_guard_matrix(
        (kind, phase) in phase(),
        request in proptest::sample::select(REQUESTS.to_vec()),
    ) {
        let state = opened(disk(phase.clone()));
        let (after, commands) = step(state, event(request));
        let wrote = commands.iter().any(Command::is_write);
        match matrix(kind, request) {
            Expected::Runs => {
                prop_assert_eq!(refusal(&after), None, "{:?} {:?}", phase, request);
                prop_assert!(wrote, "{:?} {:?}: {:?}", phase, request, commands);
            }
            Expected::Refused(reason) => {
                prop_assert_eq!(refusal(&after), Some(&reason), "{:?} {:?}", phase, request);
                prop_assert!(!wrote, "{:?} {:?}: {:?}", phase, request, commands);
            }
            Expected::NotBusy => {
                prop_assert_ne!(refusal(&after), Some(&Refusal::RepoBusy), "{:?} {:?}", phase, request);
            }
        }
    }

    /// The predicate itself: exactly `Clean` and `Bisecting` allow local
    /// writes.
    #[test]
    fn only_clean_and_bisecting_allow_local_writes((kind, phase) in phase()) {
        prop_assert_eq!(
            phase.allows_local_writes(),
            matches!(kind, Kind::Clean | Kind::Bisecting)
        );
    }
}

/// `git am` continues, skips and aborts the patch the user saw: a request
/// for patch 2 never lands on patch 3.
#[test]
fn am_requests_carry_the_patch_number() {
    let at = |step| Phase::Applying {
        step,
        total: 3,
        conflicts: Conflicts::default(),
    };
    let state = opened(disk(at(2)));
    let (_, commands) = step(state, Event::SkipRequested);
    assert!(
        commands.iter().any(|command| matches!(
            command,
            Command::RunGit {
                args: GitArgs::Skip {
                    operation: Operation::Apply { step: 2, total: 3 }
                },
                ..
            }
        )),
        "{commands:?}"
    );
    assert_eq!(
        at(2).operation(),
        Some(Operation::Apply { step: 2, total: 3 })
    );
    assert_ne!(at(2).operation(), at(3).operation());
    assert_eq!(Phase::Bisecting.operation(), None);
    assert_eq!(Phase::Bisecting.conflicts(), None);
    assert!(Operation::Apply { step: 1, total: 1 }.can_skip());
}
