//! Which running writes a cancel may kill (R10, law 13; `B-C1`, `B-C4`).

use invoke_core::*;
use proptest::prelude::*;

fn oid(c: char) -> Oid {
    Oid::from_hex(&c.to_string().repeat(40)).unwrap()
}

fn branch(name: &str) -> BranchName {
    BranchName(name.into())
}

/// A repo on `main` with one commit, a staged file and a second branch `dev`.
fn opened() -> RepoState {
    let mut refs = RefsSnapshot::default();
    for name in ["main", "dev"] {
        refs.refs.insert(branch(name).to_ref(), oid('a'));
    }
    let disk = DiskState {
        head: Head::Branch {
            name: branch("main"),
            oid: oid('a'),
        },
        phase: Phase::Clean,
        index: IndexId::Absent,
        status: StatusSnapshot::from_entries(vec![StatusEntry {
            path: RepoPath("a.txt".into()),
            staged: Some(FileChange::Modified),
            unstaged: None,
        }]),
        refs,
        stashes: Vec::new(),
        lock: LockState::Free,
        advanced: Default::default(),
    };
    let (state, commands) = open(RepoId {
        root_commit: None,
        remote_url: None,
    });
    let Command::ReadState { read, .. } = commands[0] else {
        panic!("expected ReadState");
    };
    step(state, Event::StateRead { read, disk }).0
}

/// The state with `event`'s write running, and the git run it asked for.
fn running(event: Event) -> (RepoState, OpId, GitArgs) {
    let (state, commands) = step(opened(), event);
    let (op, args) = commands
        .into_iter()
        .find_map(|command| match command {
            Command::RunGit { op, args, .. } => Some((op, args)),
            _ => None,
        })
        .expect("the write runs");
    (state, op, args)
}

fn pull(mode: PullMode) -> Event {
    Event::PullRequested {
        from: RemoteBranch {
            remote: "origin".into(),
            branch: branch("main"),
        },
        mode,
    }
}

/// Local writes that take more than one step.
fn uncancellable() -> impl Strategy<Value = Event> {
    prop_oneof![
        Just(pull(PullMode::Merge)),
        Just(pull(PullMode::FastForwardOnly)),
        Just(pull(PullMode::Rebase)),
        Just(Event::BranchSwitchRequested(branch("dev"))),
        Just(Event::BranchCreateRequested {
            name: "topic".into(),
            at: BranchStart::Head,
            switch: true,
        }),
        Just(Event::BranchRenameRequested {
            from: branch("dev"),
            to: "topic".into(),
        }),
        Just(Event::BranchDeleteRequested {
            name: branch("dev"),
            force: true,
        }),
    ]
}

fn cancellable() -> impl Strategy<Value = Event> {
    prop_oneof![
        Just(Event::CommitRequested {
            message: "m".into(),
            amend: false,
        }),
        Just(Event::FetchRequested {
            remote: "origin".into(),
        }),
        Just(Event::BranchCreateRequested {
            name: "topic".into(),
            at: BranchStart::Head,
            switch: false,
        }),
    ]
}

proptest! {
    /// `B-C1`, `B-C4`: cancelling one of these changes nothing and sends
    /// nothing, and the shell is told the same (`GitArgs::may_kill`).
    #[test]
    fn a_multi_step_write_is_never_killed(event in uncancellable()) {
        let (state, op, args) = running(event);
        prop_assert!(!args.may_kill(), "{args:?}");
        let (after, commands) = step(state.clone(), Event::OpCancelRequested(op));
        prop_assert_eq!(commands, vec![]);
        prop_assert_eq!(after.ops.running, state.ops.running);
    }

    #[test]
    fn an_atomic_write_is_killed(event in cancellable()) {
        let (state, op, args) = running(event);
        prop_assert!(args.may_kill(), "{args:?}");
        let (_, commands) = step(state, Event::OpCancelRequested(op));
        prop_assert_eq!(commands, vec![Command::CancelOp(op)]);
    }
}

/// A pull asking for a password is still fetching: the user can turn the
/// prompt down. The shell refuses it without killing git.
#[test]
fn a_pulls_credential_prompt_can_be_turned_down() {
    let (state, op, _) = running(pull(PullMode::Merge));
    let prompt = AuthPrompt {
        kind: AuthKind::Password,
        text: "Password:".into(),
    };
    let (state, _) = step(state, Event::AuthNeeded(op, prompt));
    let (state, commands) = step(state, Event::OpCancelRequested(op));
    assert_eq!(commands, vec![Command::CancelOp(op)]);
    assert_eq!(state.ops.running.unwrap().phase, OpPhase::Cancelling);
}
