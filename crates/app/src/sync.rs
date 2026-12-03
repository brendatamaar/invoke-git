//! What fetch, pull and push should be asked to do for the repo on screen,
//! and the words for an operation in progress. Pure: state in, requests and
//! text out. The buttons and the strip that draw them are in `sync_view`.
//!
//! The remote branch comes from the branch's upstream. A branch without one
//! is published to the remote it would most likely belong to (`origin`, else
//! the remote already in use), under its own name, and the push sets the
//! upstream so the next one needs no question. A branch without one whose
//! name already exists on that remote (a branch created locally, then
//! fetched) pulls from there, and the pull sets the upstream first.

use invoke_core::{
    BranchName, Event, Head, LockRemoval, LockState, Phase, Progress, PullMode, RefName,
    RefsSnapshot, RemoteBranch, RepoState, RunningOp, Snapshot, Tracking, WriteRequest,
};

/// What the buttons act on, worked out from one snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// The checked-out branch; none when HEAD is detached or unborn.
    pub local: Option<BranchName>,
    /// The remote that fetch asks and that a first push publishes to.
    pub remote: String,
    pub upstream: Option<RemoteBranch>,
    pub tracking: Option<Tracking>,
    /// No upstream is configured, but the remote has a branch of the same
    /// name: the one a pull adopts as the upstream.
    pub adoptable: Option<RemoteBranch>,
    clean: bool,
    allows_local_writes: bool,
}

/// `refs/remotes/origin/feature/x` is the branch `feature/x` on `origin`: a
/// remote name never holds a slash in practice, so the first one splits.
pub fn split_tracking_ref(name: &RefName) -> Option<RemoteBranch> {
    let rest = name.0.strip_prefix("refs/remotes/")?;
    let (remote, branch) = rest.split_once('/')?;
    if remote.is_empty() || branch.is_empty() || branch == "HEAD" {
        return None;
    }
    Some(RemoteBranch {
        remote: remote.to_owned(),
        branch: BranchName(branch.to_owned()),
    })
}

/// The remote to ask when the branch has no upstream: `origin` if we know
/// it or know no other, else the first one we have refs of, else `origin`
/// (a remote that was added but never fetched leaves no refs behind).
fn default_remote(refs: &RefsSnapshot) -> String {
    let mut remotes: Vec<String> = refs
        .refs
        .keys()
        .filter_map(split_tracking_ref)
        .map(|branch| branch.remote)
        .collect();
    remotes.sort();
    remotes.dedup();
    if remotes.is_empty() || remotes.iter().any(|remote| remote == "origin") {
        "origin".into()
    } else {
        remotes.swap_remove(0)
    }
}

/// `None` until the repo has been read.
pub fn plan(state: &RepoState) -> Option<Plan> {
    let Snapshot::Read { disk, .. } = &state.snapshot else {
        return None;
    };
    let local = match &disk.head {
        Head::Branch { name, .. } => Some(name.clone()),
        Head::Detached(_) | Head::Unborn(_) => None,
    };
    let configured = match &disk.head {
        Head::Branch { name, .. } | Head::Unborn(name) => disk.refs.upstreams.get(name),
        Head::Detached(_) => None,
    };
    let upstream = configured.and_then(|upstream| split_tracking_ref(&upstream.name));
    let remote = upstream
        .as_ref()
        .map(|upstream| upstream.remote.clone())
        .unwrap_or_else(|| default_remote(&disk.refs));
    // Only when nothing is configured: an upstream the user set (even one we
    // cannot read as a remote branch) is never replaced behind their back.
    let adoptable = match (configured, &local) {
        (None, Some(local)) => Some(RemoteBranch {
            remote: remote.clone(),
            branch: local.clone(),
        })
        .filter(|candidate| disk.refs.refs.contains_key(&candidate.tracking_ref())),
        _ => None,
    };
    Some(Plan {
        local,
        remote,
        upstream,
        tracking: configured.map(|upstream| upstream.tracking),
        adoptable,
        clean: matches!(disk.phase, Phase::Clean),
        allows_local_writes: disk.phase.allows_local_writes(),
    })
}

impl Plan {
    pub fn ahead(&self) -> u32 {
        match self.tracking {
            Some(Tracking::Apart { ahead, .. }) => ahead,
            _ => 0,
        }
    }

    pub fn behind(&self) -> u32 {
        match self.tracking {
            Some(Tracking::Apart { behind, .. }) => behind,
            _ => 0,
        }
    }

    pub fn can_fetch(&self) -> bool {
        self.allows_local_writes
    }

    pub fn fetch(&self) -> Option<Event> {
        self.can_fetch().then(|| Event::FetchRequested {
            remote: self.remote.clone(),
        })
    }

    /// Where a pull comes from: the upstream while it still exists, else the
    /// same-named remote branch the pull will adopt.
    pub fn pull_source(&self) -> Option<&RemoteBranch> {
        match self.tracking {
            Some(Tracking::Apart { .. }) => self.upstream.as_ref(),
            Some(Tracking::Gone) => None,
            None => self.adoptable.as_ref(),
        }
    }

    /// Only with a remote branch to pull from and with nothing in progress
    /// that a pull would run into (the core refuses it too).
    pub fn can_pull(&self) -> bool {
        self.clean && self.local.is_some() && self.pull_source().is_some()
    }

    /// The pull, preceded by setting the upstream when it adopts one, so the
    /// branch tracks it from then on. Empty when a pull is not possible.
    pub fn pull(&self, mode: PullMode) -> Vec<Event> {
        let Some(from) = self.pull_source().filter(|_| self.can_pull()) else {
            return Vec::new();
        };
        let mut events = Vec::with_capacity(2);
        if self.upstream.is_none() {
            events.push(Event::SetUpstreamRequested {
                upstream: from.clone(),
            });
        }
        events.push(Event::PullRequested {
            from: from.clone(),
            mode,
        });
        events
    }

    /// A branch without an upstream is published; one that has commits the
    /// remote lacks is pushed; one that is level has nothing to push.
    pub fn can_push(&self) -> bool {
        self.allows_local_writes
            && self.local.is_some()
            && match self.tracking {
                None | Some(Tracking::Gone) => true,
                Some(Tracking::Apart { ahead, .. }) => ahead > 0,
            }
    }

    /// The first push of a branch, which also sets its upstream.
    pub fn publishes(&self) -> bool {
        self.upstream.is_none()
    }

    /// Where a push goes: the upstream, or the same name on the default
    /// remote.
    pub fn push_target(&self) -> Option<RemoteBranch> {
        self.upstream.clone().or_else(|| {
            Some(RemoteBranch {
                remote: self.remote.clone(),
                branch: self.local.clone()?,
            })
        })
    }

    /// `force` leases against the remote value in the snapshot (the core
    /// takes it, and refuses when there is none).
    pub fn push(&self, force: bool) -> Option<Event> {
        if !self.can_push() {
            return None;
        }
        Some(Event::PushRequested {
            to: self.push_target()?,
            force_with_lease: force,
            set_upstream: self.publishes(),
        })
    }
}

/// Another process holds `index.lock` on the fresh snapshot while none of
/// our operations runs or waits and no removal is already out: it may be a
/// leftover that the user can choose to remove. These are exactly the
/// conditions the core re-checks on `RemoveStaleLockRequested` (P15a, F1
/// `A6`; policy in `docs/DECISIONS.md` 2026-12-03), so the offer is never
/// shown for a request the core would refuse.
pub fn lock_to_offer(state: &RepoState) -> bool {
    state
        .fresh_disk()
        .is_some_and(|disk| disk.lock == LockState::HeldByOther)
        && state.ops.running.is_none()
        && state.ops.queued.is_empty()
        && state.ops.lock_removal == LockRemoval::Idle
}

/// `origin/main`, for sentences.
pub fn remote_text(target: &RemoteBranch) -> String {
    format!("{}/{}", target.remote, target.branch.0)
}

/// What a network operation is doing, in words; `None` for the writes that
/// are quick enough not to need a strip.
pub fn what(request: &WriteRequest) -> Option<String> {
    match request {
        WriteRequest::Fetch { remote } => Some(format!("Fetching {remote}")),
        WriteRequest::Pull { from, mode, .. } => Some(match mode {
            PullMode::Merge => format!("Pulling {}", remote_text(from)),
            PullMode::FastForwardOnly => {
                format!("Pulling {} (fast-forward only)", remote_text(from))
            }
            PullMode::Rebase => format!("Pulling {} with rebase", remote_text(from)),
        }),
        WriteRequest::Push { to, lease, .. } => Some(if lease.is_some() {
            format!("Force pushing to {}", remote_text(to))
        } else {
            format!("Pushing to {}", remote_text(to))
        }),
        WriteRequest::WorktreeAdd { path, .. } => Some(format!("Adding worktree {path}")),
        WriteRequest::WorktreeRemove { path, .. } => Some(format!("Removing worktree {path}")),
        WriteRequest::Submodule { op, path } => {
            let verb = match op {
                invoke_core::SubmoduleOp::Init => "Initializing",
                invoke_core::SubmoduleOp::UpdateInitRecursive => "Updating",
                invoke_core::SubmoduleOp::SyncRecursive => "Syncing",
            };
            Some(match path {
                Some(path) => format!("{verb} submodule {}", path.0),
                None => format!("{verb} submodules"),
            })
        }
        WriteRequest::LfsPull { path } => Some(match path {
            Some(path) => format!("Pulling LFS object {}", path.0),
            None => "Pulling Git LFS objects".to_owned(),
        }),
        WriteRequest::CheckoutPr { local_branch, .. } => {
            Some(format!("Checking out {}", local_branch.0))
        }
        _ => None,
    }
}

/// The words for a network operation that finished, for the banner that
/// says so; `None` where `what` has none.
pub fn done(request: &WriteRequest) -> Option<String> {
    match request {
        WriteRequest::Fetch { remote } => Some(format!("Fetched {remote}")),
        WriteRequest::Pull { from, .. } => Some(format!("Pulled {}", remote_text(from))),
        WriteRequest::Push { to, lease, .. } => Some(if lease.is_some() {
            format!("Force pushed to {}", remote_text(to))
        } else {
            format!("Pushed to {}", remote_text(to))
        }),
        WriteRequest::WorktreeAdd { path, .. } => Some(format!("Added worktree {path}")),
        WriteRequest::WorktreeRemove { path, .. } => Some(format!("Removed worktree {path}")),
        WriteRequest::Submodule { op, path } => {
            let verb = match op {
                invoke_core::SubmoduleOp::Init => "Initialized",
                invoke_core::SubmoduleOp::UpdateInitRecursive => "Updated",
                invoke_core::SubmoduleOp::SyncRecursive => "Synced",
            };
            Some(match path {
                Some(path) => format!("{verb} submodule {}", path.0),
                None => format!("{verb} submodules"),
            })
        }
        WriteRequest::LfsPull { path } => Some(match path {
            Some(path) => format!("Pulled LFS object {}", path.0),
            None => "Pulled Git LFS objects".to_owned(),
        }),
        WriteRequest::CheckoutPr { local_branch, .. } => {
            Some(format!("Checked out {}", local_branch.0))
        }
        _ => None,
    }
}

/// The button that shows a network operation while it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Fetch,
    Pull,
    Push,
    /// Started from a menu (worktree, submodule, LFS, PR checkout): it gets
    /// a button of its own in the header for as long as it runs.
    Other,
}

/// A network operation on screen as a busy button.
#[derive(Clone, Debug, PartialEq)]
pub struct Busy {
    pub op: invoke_core::OpId,
    pub slot: Slot,
    /// The button's label while it runs ("Pulling…").
    pub label: String,
    /// The tooltip: what it is doing and how far it is.
    pub detail: String,
    /// How far, when git said a total.
    pub fraction: Option<f32>,
    /// A cancel was asked for: the button no longer offers one.
    pub cancelling: bool,
}

/// The running network operation, if any, as its button shows it.
pub fn busy(state: &RepoState) -> Option<Busy> {
    let running = state.ops.running.as_ref()?;
    let what = what(&running.request)?;
    let (slot, label) = match &running.request {
        WriteRequest::Fetch { .. } => (Slot::Fetch, "Fetching…".to_owned()),
        WriteRequest::Pull { .. } => (Slot::Pull, "Pulling…".to_owned()),
        WriteRequest::Push { lease, .. } => (
            Slot::Push,
            if lease.is_some() {
                "Force pushing…".to_owned()
            } else {
                "Pushing…".to_owned()
            },
        ),
        _ => (Slot::Other, format!("{what}…")),
    };
    let cancelling = matches!(running.phase, invoke_core::OpPhase::Cancelling);
    let (detail, fraction) = match &running.phase {
        invoke_core::OpPhase::AwaitingAuth(_) => {
            (format!("{what}: waiting for you to sign in"), None)
        }
        invoke_core::OpPhase::Cancelling => (format!("{what}: cancelling"), None),
        invoke_core::OpPhase::Running { .. } => {
            let (stage, fraction) = progress(running);
            let detail = match fraction {
                Some(fraction) => format!("{what}: {stage} {:.0}%", fraction * 100.0),
                None => format!("{what}: {stage}"),
            };
            (detail, fraction)
        }
    };
    Some(Busy {
        op: running.id,
        slot,
        label: if cancelling {
            "Cancelling…".to_owned()
        } else {
            label
        },
        detail,
        fraction,
        cancelling,
    })
}

/// The stage git printed, and how far it is when it said a total.
pub fn progress(running: &RunningOp) -> (String, Option<f32>) {
    match &running.phase {
        invoke_core::OpPhase::Running {
            progress: Some(Progress { stage, done, total }),
        } => (
            stage.clone(),
            total
                .filter(|total| *total > 0)
                .map(|total| (*done as f32 / total as f32).clamp(0.0, 1.0)),
        ),
        _ => ("Connecting".into(), None),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use invoke_core::{DiskState, IndexId, Lease, Oid, ReadId, RepoId, Upstream};
    use proptest::prelude::*;

    use super::*;

    fn branch(name: &str) -> BranchName {
        BranchName(name.into())
    }

    fn plan_with(
        local: Option<&str>,
        upstream: Option<(&str, Tracking)>,
        extra_refs: &[&str],
        phase: Phase,
    ) -> Plan {
        let mut refs = RefsSnapshot::default();
        let oid = Oid::from_hex(&"a".repeat(40)).unwrap();
        for name in extra_refs {
            refs.refs.insert(RefName((*name).into()), oid.clone());
        }
        let mut upstreams = BTreeMap::new();
        if let (Some(local), Some((name, tracking))) = (local, upstream) {
            upstreams.insert(
                branch(local),
                Upstream {
                    name: RefName(name.into()),
                    tracking,
                },
            );
        }
        refs.upstreams = upstreams;
        let mut state = RepoState::new(RepoId {
            root_commit: None,
            remote_url: None,
        });
        state.snapshot = Snapshot::Read {
            read: ReadId(1),
            disk: DiskState {
                head: match local {
                    Some(local) => Head::Branch {
                        name: branch(local),
                        oid,
                    },
                    None => Head::Detached(oid),
                },
                phase,
                index: IndexId::Absent,
                status: Default::default(),
                refs,
                stashes: Vec::new(),
                lock: LockState::Free,
                advanced: Default::default(),
            },
        };
        plan(&state).unwrap()
    }

    fn apart(ahead: u32, behind: u32) -> Tracking {
        Tracking::Apart { ahead, behind }
    }

    #[test]
    fn a_tracking_ref_names_its_remote_and_branch() {
        let name = |text: &str| split_tracking_ref(&RefName(text.into()));
        assert_eq!(
            name("refs/remotes/origin/main"),
            Some(RemoteBranch {
                remote: "origin".into(),
                branch: branch("main")
            })
        );
        assert_eq!(
            name("refs/remotes/up/feature/x").unwrap().branch,
            branch("feature/x")
        );
        assert_eq!(name("refs/remotes/origin/HEAD"), None);
        assert_eq!(name("refs/heads/main"), None);
        assert_eq!(name("refs/remotes/origin"), None);
    }

    #[test]
    fn a_branch_with_an_upstream_pushes_and_pulls_there() {
        let plan = plan_with(
            Some("main"),
            Some(("refs/remotes/upstream/main", apart(2, 1))),
            &[],
            Phase::Clean,
        );
        assert_eq!(plan.remote, "upstream");
        assert_eq!((plan.ahead(), plan.behind()), (2, 1));
        let Some(Event::PushRequested {
            to,
            force_with_lease,
            set_upstream,
        }) = plan.push(false)
        else {
            panic!("push expected");
        };
        assert_eq!(remote_text(&to), "upstream/main");
        assert!(!force_with_lease && !set_upstream);
        let pull = plan.pull(PullMode::Rebase);
        let [Event::PullRequested { from, mode }] = pull.as_slice() else {
            panic!("pull alone expected");
        };
        assert_eq!(remote_text(from), "upstream/main");
        assert_eq!(*mode, PullMode::Rebase);
    }

    #[test]
    fn a_branch_without_an_upstream_pulls_its_namesake_and_adopts_it() {
        let plan = plan_with(
            Some("development"),
            None,
            &["refs/remotes/origin/development"],
            Phase::Clean,
        );
        assert!(plan.can_pull());
        let pull = plan.pull(PullMode::FastForwardOnly);
        let [
            Event::SetUpstreamRequested { upstream },
            Event::PullRequested { from, mode },
        ] = pull.as_slice()
        else {
            panic!("set upstream then pull expected");
        };
        assert_eq!(remote_text(upstream), "origin/development");
        assert_eq!(from, upstream);
        assert_eq!(*mode, PullMode::FastForwardOnly);
    }

    #[test]
    fn a_configured_upstream_is_never_adopted_over() {
        // A configured upstream that is gone stays the user's choice: no
        // namesake is adopted in its place, so nothing is pulled.
        let gone = plan_with(
            Some("main"),
            Some(("refs/remotes/origin/main", Tracking::Gone)),
            &["refs/remotes/origin/main"],
            Phase::Clean,
        );
        assert_eq!(gone.adoptable, None);
        assert!(gone.pull(PullMode::Merge).is_empty());
    }

    #[test]
    fn a_branch_without_an_upstream_is_published_and_gets_one() {
        let plan = plan_with(
            Some("topic"),
            None,
            &["refs/remotes/origin/main"],
            Phase::Clean,
        );
        assert!(plan.publishes());
        let Some(Event::PushRequested {
            to, set_upstream, ..
        }) = plan.push(false)
        else {
            panic!("push expected");
        };
        assert_eq!(remote_text(&to), "origin/topic");
        assert!(set_upstream);
        // origin has no `topic` yet: nothing to pull from.
        assert!(!plan.can_pull() && plan.pull(PullMode::Merge).is_empty());
    }

    #[test]
    fn the_default_remote_is_origin_or_the_one_in_use() {
        let refs = |names: &[&str]| plan_with(Some("t"), None, names, Phase::Clean).remote;
        assert_eq!(refs(&[]), "origin");
        assert_eq!(refs(&["refs/remotes/fork/main"]), "fork");
        assert_eq!(
            refs(&["refs/remotes/fork/main", "refs/remotes/origin/main"]),
            "origin"
        );
    }

    #[test]
    fn nothing_is_pushed_when_there_is_nothing_ahead() {
        let level = plan_with(
            Some("main"),
            Some(("refs/remotes/origin/main", apart(0, 3))),
            &[],
            Phase::Clean,
        );
        assert!(!level.can_push());
        assert!(level.push(false).is_none());
        assert!(level.can_pull());
    }

    #[test]
    fn a_gone_upstream_can_be_pushed_again_but_not_pulled() {
        let gone = plan_with(
            Some("main"),
            Some(("refs/remotes/origin/main", Tracking::Gone)),
            &[],
            Phase::Clean,
        );
        assert!(gone.can_push() && !gone.can_pull());
        let Some(Event::PushRequested { set_upstream, .. }) = gone.push(false) else {
            panic!("push expected");
        };
        assert!(!set_upstream);
    }

    #[test]
    fn a_detached_head_can_only_fetch() {
        let plan = plan_with(None, None, &[], Phase::Clean);
        assert!(!plan.can_push() && !plan.can_pull());
        assert!(plan.push(false).is_none() && plan.pull(PullMode::Merge).is_empty());
        assert!(matches!(plan.fetch(), Some(Event::FetchRequested { .. })));
    }

    #[test]
    fn a_bisect_allows_fetch_and_push_but_blocks_pull() {
        let plan = plan_with(
            Some("main"),
            Some(("refs/remotes/origin/main", apart(1, 1))),
            &[],
            Phase::Bisecting,
        );
        assert!(plan.fetch().is_some() && plan.push(false).is_some());
        assert!(plan.pull(PullMode::Merge).is_empty());
    }

    #[test]
    fn a_paused_operation_blocks_fetch_push_and_pull() {
        let plan = plan_with(
            Some("main"),
            Some(("refs/remotes/origin/main", apart(1, 1))),
            &[],
            Phase::Applying {
                step: 1,
                total: 1,
                conflicts: Default::default(),
            },
        );
        assert!(plan.fetch().is_none() && plan.push(false).is_none());
        assert!(plan.pull(PullMode::Merge).is_empty());
    }

    #[test]
    fn the_words_follow_the_request() {
        let to = RemoteBranch {
            remote: "origin".into(),
            branch: branch("main"),
        };
        let push = |lease| WriteRequest::Push {
            local: branch("main"),
            to: to.clone(),
            lease,
            set_upstream: false,
        };
        assert_eq!(what(&push(None)).unwrap(), "Pushing to origin/main");
        let lease = Lease {
            remote_ref: RefName("refs/heads/main".into()),
            expected: Oid::from_hex(&"b".repeat(40)).unwrap(),
        };
        assert_eq!(
            what(&push(Some(lease))).unwrap(),
            "Force pushing to origin/main"
        );
        assert_eq!(
            what(&WriteRequest::Fetch {
                remote: "origin".into()
            })
            .unwrap(),
            "Fetching origin"
        );
        assert!(what(&WriteRequest::Undo).is_none());
    }

    fn running(request: WriteRequest, phase: invoke_core::OpPhase) -> RepoState {
        let mut state = RepoState::new(RepoId {
            root_commit: None,
            remote_url: None,
        });
        state.ops.running = Some(RunningOp {
            id: invoke_core::OpId(7),
            request,
            phase,
        });
        state
    }

    fn origin_main() -> RemoteBranch {
        RemoteBranch {
            remote: "origin".into(),
            branch: branch("main"),
        }
    }

    #[test]
    fn each_network_operation_spins_its_own_button() {
        let idle = invoke_core::OpPhase::Running { progress: None };
        let fetch = busy(&running(
            WriteRequest::Fetch {
                remote: "origin".into(),
            },
            idle.clone(),
        ))
        .unwrap();
        assert_eq!(
            (fetch.slot, fetch.label.as_str()),
            (Slot::Fetch, "Fetching…")
        );
        assert_eq!(fetch.detail, "Fetching origin: Connecting");
        assert!(!fetch.cancelling && fetch.fraction.is_none());

        let pull = busy(&running(
            WriteRequest::Pull {
                local: branch("main"),
                from: origin_main(),
                mode: PullMode::Rebase,
            },
            idle.clone(),
        ))
        .unwrap();
        assert_eq!((pull.slot, pull.label.as_str()), (Slot::Pull, "Pulling…"));

        let push = busy(&running(
            WriteRequest::Push {
                local: branch("main"),
                to: origin_main(),
                lease: None,
                set_upstream: false,
            },
            invoke_core::OpPhase::Cancelling,
        ))
        .unwrap();
        assert_eq!(push.slot, Slot::Push);
        assert_eq!(push.label, "Cancelling…");
        assert!(push.cancelling);

        let lfs = busy(&running(WriteRequest::LfsPull { path: None }, idle.clone())).unwrap();
        assert_eq!(lfs.slot, Slot::Other);
        assert_eq!(lfs.label, "Pulling Git LFS objects…");

        // Quick local writes have no button to spin.
        assert!(busy(&running(WriteRequest::Undo, idle)).is_none());
    }

    #[test]
    fn a_finished_operation_is_said_in_the_past() {
        assert_eq!(
            done(&WriteRequest::Fetch {
                remote: "origin".into()
            })
            .unwrap(),
            "Fetched origin"
        );
        assert_eq!(
            done(&WriteRequest::Push {
                local: branch("main"),
                to: origin_main(),
                lease: None,
                set_upstream: true,
            })
            .unwrap(),
            "Pushed to origin/main"
        );
        assert!(done(&WriteRequest::Undo).is_none());
    }

    proptest! {
        // Whatever git reports, the busy button's fraction is drawable and
        // the tooltip names the stage; a percentage only with a total.
        #[test]
        fn busy_progress_is_always_drawable(
            done in prop_oneof![Just(0u64), 0u64..10_000],
            // git says a total of 0 for an empty stage: sample it often.
            total in proptest::option::of(prop_oneof![Just(0u64), 1u64..10_000]),
        ) {
            let state = running(
                WriteRequest::Fetch { remote: "origin".into() },
                invoke_core::OpPhase::Running {
                    progress: Some(Progress { stage: "Receiving objects".into(), done, total }),
                },
            );
            let busy = busy(&state).unwrap();
            prop_assert!(busy.detail.contains("Receiving objects"));
            match busy.fraction {
                Some(fraction) => {
                    prop_assert!((0.0..=1.0).contains(&fraction));
                    prop_assert!(total.is_some_and(|total| total > 0));
                    prop_assert!(busy.detail.ends_with('%'));
                }
                None => prop_assert!(total.is_none_or(|total| total == 0)),
            }
        }
    }

    #[test]
    fn a_lock_is_offered_only_for_someone_elses_while_we_are_idle() {
        let id = RepoId {
            root_commit: None,
            remote_url: None,
        };
        let with = |lock| {
            let mut state = RepoState::new(id.clone());
            state.snapshot = Snapshot::Read {
                read: invoke_core::ReadId(1),
                disk: invoke_core::DiskState {
                    head: Head::Unborn(branch("main")),
                    phase: Phase::Clean,
                    index: invoke_core::IndexId::Absent,
                    status: invoke_core::StatusSnapshot::default(),
                    refs: RefsSnapshot::default(),
                    stashes: Vec::new(),
                    lock,
                    advanced: Default::default(),
                },
            };
            state
        };
        assert!(lock_to_offer(&with(LockState::HeldByOther)));
        assert!(!lock_to_offer(&with(LockState::Free)));
        assert!(!lock_to_offer(&with(LockState::HeldByUs)));
        assert!(!lock_to_offer(&RepoState::new(id.clone())));
        // One of our own operations running means the lock may be its own.
        let mut busy = with(LockState::HeldByOther);
        busy.ops.queued.push_back(invoke_core::QueuedOp {
            id: invoke_core::OpId(1),
            request: WriteRequest::Undo,
        });
        assert!(!lock_to_offer(&busy));
        // P15a: not while an earlier removal is out, nor on a snapshot that
        // is no longer fresh (the lock may have changed hands since).
        let mut removing = with(LockState::HeldByOther);
        removing.ops.lock_removal = LockRemoval::Removing;
        assert!(!lock_to_offer(&removing));
        let mut pending = with(LockState::HeldByOther);
        pending.reads.freshness = invoke_core::Freshness::Pending {
            latest: invoke_core::ReadId(2),
        };
        assert!(!lock_to_offer(&pending));
    }

    #[test]
    fn a_fresh_state_has_no_plan() {
        let state = RepoState::new(RepoId {
            root_commit: None,
            remote_url: None,
        });
        assert!(plan(&state).is_none());
    }

    proptest! {
        // However the tracking looks, a push or pull is never built without
        // the remote branch it names, and a force is only a flag on a push
        // the core still has to lease.
        #[test]
        fn requests_always_name_a_remote_branch(
            ahead in 0u32..5, behind in 0u32..5, gone: bool, clean: bool, has_upstream: bool,
            namesake_on_remote: bool,
        ) {
            let tracking = if gone { Tracking::Gone } else { apart(ahead, behind) };
            let refs: &[&str] = if namesake_on_remote { &["refs/remotes/origin/main"] } else { &[] };
            let plan = plan_with(
                Some("main"),
                has_upstream.then_some(("refs/remotes/origin/main", tracking)),
                refs,
                if clean { Phase::Clean } else { Phase::Bisecting },
            );
            if let Some(Event::PushRequested { to, set_upstream, .. }) = plan.push(true) {
                prop_assert!(!to.remote.is_empty() && !to.branch.0.is_empty());
                prop_assert_eq!(set_upstream, !has_upstream);
            }
            let pull = plan.pull(PullMode::Merge);
            if let Some(Event::PullRequested { from, .. }) = pull.last() {
                prop_assert!(clean && !(has_upstream && gone));
                prop_assert!(has_upstream || namesake_on_remote);
                prop_assert!(!from.remote.is_empty());
                // The upstream is set first exactly when the pull adopts it,
                // and it is the branch the pull comes from.
                match pull.as_slice() {
                    [Event::SetUpstreamRequested { upstream }, _] => {
                        prop_assert!(!has_upstream);
                        prop_assert_eq!(upstream, from);
                    }
                    [_] => prop_assert!(has_upstream),
                    _ => prop_assert!(false, "unexpected pull events: {pull:?}"),
                }
            } else {
                prop_assert!(pull.is_empty());
            }
            prop_assert_eq!(plan.can_pull(), !plan.pull(PullMode::Rebase).is_empty());
            prop_assert_eq!(plan.can_push(), plan.push(false).is_some());
        }
    }
}
