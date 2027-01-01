//! Repo state. Everything under [`DiskState`] is derived from `.git` on disk
//! and only ever replaced wholesale by a fresh read (law 11).

use std::collections::{BTreeMap, VecDeque};
use std::num::NonZeroU32;

use crate::advanced::{AdvancedSnapshot, LfsRefusal, SubmoduleRefusal, WorktreeRefusal};
use crate::conflict::ConflictRefusal;
use crate::event::Expect;
use crate::ids::{
    BranchName, IndexId, NameProblem, Oid, OpId, ReadId, RefName, RepoId, RepoPath, TagName,
};
use crate::message::MessageProblem;
use crate::ops::{AuthPrompt, Failure, OpOutcome, Progress, PullMode, RemoteBranch, WriteRequest};
use crate::stash::StashEntry;
use crate::undo::{Irreversible, UndoStack};

/// Multi-step auto-stash pull flow (`StashSave -> Pull -> StashPop`).
///
/// Only runs when Pull is requested on a clean repo with local changes. Each
/// step runs as a normal guarded `WriteRequest` on a fresh disk snapshot. If
/// Pull fails, conflicts, or is cancelled, the stash is left intact in the
/// stash list and never popped.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum AutoStashPull {
    #[default]
    Idle,
    /// Waiting for our auto-stash save op to finish.
    Stashing {
        op: OpId,
        local: BranchName,
        from: RemoteBranch,
        mode: PullMode,
        prev_top: Option<Oid>,
    },
    /// Waiting for the fresh disk read after `StashSave` succeeded so we can
    /// identify the new stash OID and enqueue `Pull`.
    AwaitingStashRead {
        local: BranchName,
        from: RemoteBranch,
        mode: PullMode,
        prev_top: Option<Oid>,
    },
    /// Waiting for `Pull` to finish while holding the exact `stash` OID we created.
    Pulling { op: OpId, stash: Oid },
    /// Waiting for the fresh disk read after `Pull` succeeded before popping `stash`.
    AwaitingPullRead { stash: Oid },
}

/// The state of one open repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoState {
    pub id: RepoId,
    /// The last snapshot read from disk, and whether it is still current.
    pub snapshot: Snapshot,
    pub reads: Reads,
    pub ops: OpQueue,
    pub undo: UndoStack,
    pub rebase: crate::RebaseState,
    pub auto_stash_pull: AutoStashPull,
    /// The newest thing the user should be told; replaced by the next one.
    pub notice: Option<Notice>,
}

/// What is known about the disk.
// One value per open repo, almost always `Read`: boxing the snapshot would
// only add an indirection to every access.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Snapshot {
    /// Nothing read yet (the repo was just opened).
    NotRead,
    Read {
        disk: DiskState,
        read: ReadId,
    },
}

impl Snapshot {
    pub fn disk(&self) -> Option<&DiskState> {
        match self {
            Snapshot::NotRead => None,
            Snapshot::Read { disk, .. } => Some(disk),
        }
    }
}

/// Read bookkeeping: ids are handed out in request order, and the snapshot
/// is current only when the newest requested read has landed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reads {
    pub next: ReadId,
    pub freshness: Freshness,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Freshness {
    /// The snapshot reflects the newest read requested.
    Fresh,
    /// A newer read was requested and has not landed yet.
    Pending { latest: ReadId },
    /// The newest read failed; the snapshot may be out of date.
    Failed { read: ReadId },
}

/// Everything read from `.git` and the worktree in one go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiskState {
    pub head: Head,
    pub phase: Phase,
    pub index: IndexId,
    pub status: StatusSnapshot,
    pub refs: RefsSnapshot,
    /// The stash list, newest first (`stash@{0}` is first). Task 20.
    pub stashes: Vec<StashEntry>,
    pub lock: LockState,
    /// P10: worktrees, submodules, and Git LFS state read from disk.
    pub advanced: AdvancedSnapshot,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Head {
    /// `HEAD` holds `ref: refs/heads/<name>` and the branch exists.
    Branch { name: BranchName, oid: Oid },
    /// `HEAD` holds a bare object id.
    Detached(Oid),
    /// `HEAD` names a branch that has no commits yet.
    Unborn(BranchName),
}

/// What git itself is in the middle of (first matching rule wins, see
/// `docs/spec/core-design.md` → "Repo state detection" and "Phase FSM").
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Clean,
    /// A `git bisect` session (`BISECT_START` or `BISECT_LOG`). Bisect never
    /// pauses on a conflict, so it carries none; it is a session rather
    /// than a paused write, and local writes stay allowed
    /// ([`Phase::allows_local_writes`]).
    Bisecting,
    Merging {
        conflicts: Conflicts,
    },
    Rebasing {
        step: u32,
        total: u32,
        conflicts: Conflicts,
        pause: crate::RebasePause,
        origin: Option<crate::RebaseOrigin>,
    },
    /// `git am` applying a mailbox (`rebase-apply/applying` exists). Step and
    /// total come from `rebase-apply/next` and `last` (0 when unreadable).
    Applying {
        step: u32,
        total: u32,
        conflicts: Conflicts,
    },
    CherryPicking {
        conflicts: Conflicts,
        /// `Some` when a multi-commit cherry-pick is in progress
        /// (`sequencer/todo`); `None` for a single commit.
        sequence: Option<Sequence>,
    },
    Reverting {
        conflicts: Conflicts,
        /// `Some` when a multi-commit revert is in progress.
        sequence: Option<Sequence>,
    },
}

/// A multi-commit cherry-pick or revert. `remaining` counts the commands
/// left in `sequencer/todo`, including the one git is paused on (git keeps
/// the current command at the top of the todo for cherry-pick and revert).
/// git records no total for a sequence, so none is shown; a sequence with
/// nothing left is unrepresentable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sequence {
    pub remaining: NonZeroU32,
}

impl Phase {
    /// Whether the local writes a clean repo allows (discard, commit,
    /// amend, fetch, push) may run. True for [`Phase::Clean`] and
    /// [`Phase::Bisecting`] only; every other guard in `step` keeps
    /// refusing anything that is not `Clean` (see the guard matrix in
    /// `docs/spec/core-design.md` → "Phase FSM").
    pub fn allows_local_writes(&self) -> bool {
        match self {
            Phase::Clean | Phase::Bisecting => true,
            Phase::Merging { .. }
            | Phase::Rebasing { .. }
            | Phase::Applying { .. }
            | Phase::CherryPicking { .. }
            | Phase::Reverting { .. } => false,
        }
    }
}

// Task 23: the conflicted files, each Unresolved or Resolved.
pub use crate::conflict::Conflicts;

/// Index and worktree changes, one entry per path.
///
/// `entries` is sorted by path (byte order), so the files under one
/// directory are always a contiguous run and a tree view can be built in a
/// single pass. Build one with [`StatusSnapshot::from_entries`]; the shell
/// reads it fresh with every `StateRead` (law 11).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusSnapshot {
    pub entries: Vec<StatusEntry>,
}

impl StatusSnapshot {
    /// Sorts by path and merges entries of one path (staged and unstaged
    /// halves arrive separately from git). Entries without any change are
    /// dropped.
    pub fn from_entries(entries: impl IntoIterator<Item = StatusEntry>) -> Self {
        let mut merged: BTreeMap<RepoPath, (Option<FileChange>, Option<FileChange>)> =
            BTreeMap::new();
        for entry in entries {
            let slot = merged.entry(entry.path).or_default();
            slot.0 = slot.0.take().or(entry.staged);
            slot.1 = slot.1.take().or(entry.unstaged);
        }
        Self {
            entries: merged
                .into_iter()
                .filter(|(_, (staged, unstaged))| staged.is_some() || unstaged.is_some())
                .map(|(path, (staged, unstaged))| StatusEntry {
                    path,
                    staged,
                    unstaged,
                })
                .collect(),
        }
    }

    /// Paths with a change in the index, in tree order.
    pub fn staged(&self) -> impl Iterator<Item = (&RepoPath, &FileChange)> {
        self.entries
            .iter()
            .filter_map(|e| e.staged.as_ref().map(|c| (&e.path, c)))
    }

    /// Paths with a change in the worktree (untracked files included), in
    /// tree order.
    pub fn unstaged(&self) -> impl Iterator<Item = (&RepoPath, &FileChange)> {
        self.entries
            .iter()
            .filter_map(|e| e.unstaged.as_ref().map(|c| (&e.path, c)))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusEntry {
    pub path: RepoPath,
    /// Index vs HEAD.
    pub staged: Option<FileChange>,
    /// Worktree vs index.
    pub unstaged: Option<FileChange>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileChange {
    Added,
    Modified,
    Deleted,
    Renamed { from: RepoPath },
    TypeChanged,
    Untracked,
}

/// Every ref and the object it points at, and each local branch's upstream
/// with how far apart they are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RefsSnapshot {
    pub refs: BTreeMap<RefName, Oid>,
    /// Only branches that have an upstream configured (task 15).
    pub upstreams: BTreeMap<BranchName, Upstream>,
    /// P3: for each annotated tag, the object it finally names (the commit
    /// a badge belongs on). Lightweight tags are not listed: their ref
    /// already names the commit.
    pub peeled_tags: BTreeMap<TagName, Oid>,
}

/// One tag as the sidebar and the graph show it (P3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagInfo {
    pub name: TagName,
    /// What the tag ref holds: the commit, or the tag object when annotated.
    pub tip: Oid,
    /// The commit the tag is on.
    pub target: Oid,
    pub annotated: bool,
}

impl RefsSnapshot {
    /// Every tag, by name. Derived from the refs read from disk, so it can
    /// never disagree with them.
    pub fn tags(&self) -> Vec<TagInfo> {
        self.refs
            .iter()
            .filter_map(|(full, tip)| {
                let short = full.0.strip_prefix("refs/tags/")?;
                let name = TagName(short.to_owned());
                let peeled = self.peeled_tags.get(&name);
                Some(TagInfo {
                    target: peeled.unwrap_or(tip).clone(),
                    annotated: peeled.is_some(),
                    tip: tip.clone(),
                    name,
                })
            })
            .collect()
    }
}

/// The branch a local branch tracks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Upstream {
    /// For example `refs/remotes/origin/main`.
    pub name: RefName,
    pub tracking: Tracking,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tracking {
    /// The upstream is configured but its ref does not exist (deleted on
    /// the remote and pruned, or never fetched).
    Gone,
    /// Commits only on the branch, and only on the upstream.
    Apart { ahead: u32, behind: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockState {
    Free,
    /// `index.lock` exists and one of our own git processes created it.
    HeldByUs,
    /// `index.lock` exists and someone else holds it: all writes wait.
    HeldByOther,
}

/// One write at a time per repo; the rest wait in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpQueue {
    pub next: OpId,
    pub running: Option<RunningOp>,
    pub queued: VecDeque<QueuedOp>,
    /// A whole-file stage or unstage that ran into another git process (an
    /// editor's `git status` refreshing the index) and was queued once more.
    /// It runs against the index the next fresh read finds, and is not
    /// retried a second time.
    pub retry: Option<OpId>,
    /// A `RemoveStaleLock` the shell has not answered yet. While it is out
    /// no write starts, so a delayed removal can never delete the
    /// `index.lock` one of our own writes holds (F1 `A6`, `A7`).
    pub lock_removal: LockRemoval,
}

/// Whether a `Command::RemoveStaleLock` is out (P15a). It is serialized
/// against writes like an operation of its own: it is sent only when nothing
/// runs or waits, and `dispatch` starts nothing until the shell answers with
/// `Event::StaleLockRemoved`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LockRemoval {
    #[default]
    Idle,
    Removing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueuedOp {
    pub id: OpId,
    pub request: WriteRequest,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningOp {
    pub id: OpId,
    pub request: WriteRequest,
    pub phase: OpPhase,
}

/// The lifecycle of a running operation (PRD → "State machines"). Finished
/// operations leave the queue; their outcome becomes a [`Notice`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpPhase {
    Running {
        progress: Option<Progress>,
    },
    /// Waiting for the user to answer a credential prompt.
    AwaitingAuth(AuthPrompt),
    /// Cancel was sent; waiting for the shell to report the end.
    Cancelling,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Refused {
        action: Action,
        reason: Refusal,
    },
    OpEnded {
        op: OpId,
        outcome: OpOutcome,
    },
    ReadFailed {
        read: ReadId,
        failure: Failure,
    },
    /// A push the remote turned down (non-fast-forward, or a lease that no
    /// longer held). An expected outcome, not an error: the UI offers
    /// `FetchRequested` and then `PullRequested` with `PullMode::Rebase`.
    PushRejected {
        op: OpId,
        failure: Failure,
    },
}

/// A user request, named for notices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Stage,
    Unstage,
    // Task 13.
    Discard,
    Commit,
    Push,
    Undo,
    // Task 15.
    CreateBranch,
    SwitchBranch,
    RenameBranch,
    DeleteBranch,
    // P3.
    CreateTag,
    DeleteTag,
    PushTag,
    DeleteRemoteTag,
    // Task 20.
    StashSave,
    StashApply,
    StashPop,
    StashDrop,
    // Task 17.
    Fetch,
    Pull,
    SetUpstream,
    // Task 23.
    ResolveFile,
    Continue,
    Skip,
    Abort,
    // P2.
    CherryPick,
    Revert,
    InteractiveRebase,
    // P7.
    Reset,
    // P10.
    WorktreeAdd,
    WorktreeRemove,
    Submodule,
    LfsPull,
    // P9.
    CheckoutPr,
    // Task 17: the user asked to remove a leftover `index.lock`.
    RemoveLock,
}

/// Why a request was turned down. Every refusal states one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The skeleton does not handle this yet; the named backlog task adds it.
    NotYetSupported {
        task: u8,
    },
    NothingToUndo,
    /// Task 11: the diff the patch was built from is older than the index
    /// (or, to stage or unstage a part of a file, `HEAD`) on disk. Refresh the diff and select again.
    StaleDiff,
    /// Task 11: the selection produced no change to apply.
    NothingSelected,
    /// The newest operation cannot be undone (for example a push).
    NotUndoable(Irreversible),
    /// Something else moved what the operation left; undo never overwrites
    /// someone else's change.
    Changed(UndoMoved),
    /// A merge, rebase, `git am`, cherry-pick, revert or bisect is in
    /// progress.
    RepoBusy,
    /// Task 17: there is no lock left by someone else to remove, or an
    /// operation of ours is still running (its lock is not stale).
    NoStaleLock,
    /// Task 20: the stash is no longer in the stash list (dropped, popped or
    /// saved over by someone else). Stashes are addressed by commit id, so
    /// a request never lands on a different entry that took its place.
    StashGone(Oid),
    /// A branch request that cannot run on the snapshot it was checked
    /// against (task 15).
    Branch(BranchRefusal),
    /// A tag request that cannot run on the snapshot it was checked
    /// against (P3).
    Tag(TagRefusal),
    // Task 17.
    /// Nothing has been read from disk yet, so there is nothing to act on.
    NotRead,
    /// The request needs a checked-out branch; `HEAD` is detached or unborn.
    NoBranch,
    /// A force push needs the remote value the user reviewed; there is no
    /// remote-tracking ref for the target, so it is refused (law 10).
    NoRemoteValue(RefName),
    /// The branch checked out is not the one the request was made for.
    BranchChanged,
    /// A commit or amend that cannot run (task 14).
    Commit(CommitRefusal),
    /// Task 23: a conflict request that cannot run on the paused operation.
    Conflict(ConflictRefusal),
    /// P2: a cherry-pick or revert needs every tracked file unchanged (staged
    /// or not). git would start with some unstaged edits in place, but an
    /// abort then rewrites the files it touched and loses those edits.
    UncommittedChanges,
    /// P10: a worktree request that cannot run on the snapshot it was checked
    /// against.
    Worktree(WorktreeRefusal),
    /// P10: a submodule request that cannot run on the snapshot.
    Submodule(SubmoduleRefusal),
    /// P10: a Git LFS request on a repo with no LFS detected.
    Lfs(LfsRefusal),
    /// P9: a PR/MR checkout request that cannot run on the snapshot.
    PrCheckout(PrCheckoutRefusal),
}

impl StatusSnapshot {
    /// Whether any tracked file has a staged or unstaged change (untracked
    /// files do not count).
    pub fn has_tracked_changes(&self) -> bool {
        self.entries.iter().any(|entry| {
            entry.staged.is_some()
                || entry
                    .unstaged
                    .as_ref()
                    .is_some_and(|change| *change != FileChange::Untracked)
        })
    }
}

/// Why a commit request was turned down (task 14). These are expected
/// outcomes: nothing was written, and each says what to change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommitRefusal {
    /// The message cannot be committed (empty, only whitespace, NUL).
    Message(MessageProblem),
    /// Nothing is staged, and an amend can still reword, so only a plain
    /// commit is refused. Not asked of a merge in progress.
    NothingStaged,
    /// `HEAD` names a branch with no commits: there is nothing to amend.
    AmendUnborn,
    /// A merge is in progress: git concludes it with a new commit and does
    /// not amend one.
    AmendDuringMerge,
    /// A merge is in progress and files are still conflicted.
    UnresolvedConflicts,
}

/// Why a branch request was turned down (task 15).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BranchRefusal {
    InvalidName(NameProblem),
    /// `HEAD` names a branch with no commits: nothing to start from, switch
    /// to or rename.
    NoCommitsYet,
    AlreadyExists(BranchName),
    /// A branch whose name is a folder of the new one or the other way
    /// round (`a` and `a/b` cannot both exist).
    NameConflict(BranchName),
    NoSuchBranch(BranchName),
    /// Switching to, or deleting, the branch that is checked out.
    IsCurrent(BranchName),
    /// Renaming a branch to its own name.
    SameName,
}

/// Why a tag request was turned down (P3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TagRefusal {
    InvalidName(NameProblem),
    /// The message of an annotated tag cannot be used (empty, only
    /// whitespace, NUL).
    Message(MessageProblem),
    /// `HEAD` names a branch with no commits: nothing to tag.
    NoCommitsYet,
    AlreadyExists(TagName),
    /// A tag whose name is a folder of the new one or the other way round.
    NameConflict(TagName),
    NoSuchTag(TagName),
    /// No remote was named.
    NoRemote,
}

/// Why a PR/MR checkout request was turned down (P9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrCheckoutRefusal {
    InvalidRemote,
    InvalidRef,
    InvalidBranch(NameProblem),
    /// Uncommitted or untracked changes exist in the working tree or index.
    DirtyWorktree,
    /// The target local branch already exists; refuse to move or overwrite it (law 9).
    BranchAlreadyExists(BranchName),
    /// A branch whose name is a folder prefix/child of the target name exists.
    BranchNameConflict(BranchName),
}

/// What moved since the operation, as found when an undo was planned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UndoMoved {
    /// `HEAD` now points somewhere else (another branch, or detached).
    Head,
    Ref(RefName),
    Index,
}

impl RepoState {
    /// Freshly opened: nothing read yet, no operations.
    pub fn new(id: RepoId) -> Self {
        Self {
            id,
            snapshot: Snapshot::NotRead,
            reads: Reads {
                next: ReadId(0),
                freshness: Freshness::Fresh,
            },
            ops: OpQueue {
                next: OpId(0),
                running: None,
                queued: VecDeque::new(),
                retry: None,
                lock_removal: LockRemoval::Idle,
            },
            undo: UndoStack::default(),
            rebase: crate::RebaseState::Idle,
            auto_stash_pull: AutoStashPull::Idle,
            notice: None,
        }
    }

    /// The fresh snapshot, if the newest requested read has landed.
    pub fn fresh_disk(&self) -> Option<&DiskState> {
        match self.reads.freshness {
            Freshness::Fresh => self.snapshot.disk(),
            Freshness::Pending { .. } | Freshness::Failed { .. } => None,
        }
    }

    /// F1 `A4`: whether a discard request built from a diff read under
    /// `based_on` would run on that same index (`HEAD` is no side of that
    /// diff). To stage or unstage, ask [`Self::patch_is_current`]. Nothing of ours
    /// is running or waiting (each may rewrite the index first), the newest
    /// read has landed, and its index is `based_on`.
    ///
    /// The core cannot tell its own index writes from another process's,
    /// so a request made from a diff that is older than our last write is
    /// refused as [`crate::Refusal::StaleDiff`] at dispatch. The app asks
    /// this before it builds such a request from the diff on screen and
    /// waits for the diff to be read again instead.
    pub fn diff_is_current(&self, based_on: &IndexId) -> bool {
        self.ops.running.is_none()
            && self.ops.queued.is_empty()
            && self
                .fresh_disk()
                .is_some_and(|disk| disk.index == *based_on)
    }

    /// [`Self::diff_is_current`] for a hunk or lines to stage or unstage,
    /// which also need the `HEAD` the diff was read under. `based_on` is
    /// `None` while no diff that can be staged is loaded. [`PatchBasis::Busy`]
    /// comes first: our own work says nothing about the diff.
    pub fn patch_basis(&self, based_on: Option<&Expect>) -> PatchBasis {
        if self.ops.running.is_some() || !self.ops.queued.is_empty() {
            return PatchBasis::Busy;
        }
        match (self.fresh_disk(), based_on) {
            (Some(disk), Some(based_on))
                if disk.index == based_on.index && disk.head == based_on.head =>
            {
                PatchBasis::Current
            }
            _ => PatchBasis::Older,
        }
    }

    /// [`Self::patch_basis`] is [`PatchBasis::Current`].
    pub fn patch_is_current(&self, based_on: &Expect) -> bool {
        self.patch_basis(Some(based_on)) == PatchBasis::Current
    }
}

/// Whether a hunk or lines can be staged or unstaged from the diff on screen
/// ([`RepoState::patch_basis`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatchBasis {
    /// It is what the next write would run on.
    Current,
    /// A write of ours runs or waits. The diff need not be old; the click
    /// waits.
    Busy,
    /// Nothing of ours runs, but `HEAD` or the index is not the diff's, or
    /// the newest read has not landed. The user is told, and the repo is
    /// read again.
    Older,
}
