//! The undo stack (law 8, law 9): what each write recorded before it ran,
//! what it left behind, and the plan for putting the old values back.
//!
//! Everything here is pure. The shell takes the snapshots and replays the
//! plans (`docs/spec/core-design.md` -> "Undo design").

use std::collections::VecDeque;

use crate::event::{Expect, HeadTarget, IndexEffect, RefValue, UndoPoint};
use crate::ids::{BranchName, IndexId, Oid, OpId, RefName, RepoPath};
use crate::stash::{self, StashEntry};
use crate::state::{DiskState, Head, Phase, Refusal, UndoMoved};

/// Undo points kept per repo; the oldest is dropped (and pruned on disk)
/// when a new one arrives.
pub const MAX_POINTS: usize = 50;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UndoStack {
    /// Oldest first; the last entry is what an undo would reverse.
    pub entries: VecDeque<UndoEntry>,
    pub pending: UndoPending,
}

/// A finished operation that can (or, for a push, cannot) be undone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UndoEntry {
    /// What was true before the operation. `point.op` names the saved tree
    /// under `refs/invoke-git/undo/<op>`.
    pub point: UndoPoint,
    /// The saved index: for `Rewrites` and `RestoreBytes`, a tree holding
    /// the index file's bytes (shell `save_index_bytes`); otherwise the tree
    /// the index makes.
    pub tree: Oid,
    /// The same refs as `point.refs`, as the operation left them. If disk
    /// differs at undo time, someone else moved them and undo refuses.
    pub after_refs: Vec<RefValue>,
    /// The index as the operation left it.
    pub after_index: IndexId,
    /// Which kind of `HEAD` the operation left (task 15: a switch or a
    /// rename of the current branch changes it). Undo refuses when `HEAD`
    /// is not as the operation left it.
    pub after_head: HeadTarget,
    pub reversible: Reversible,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reversible {
    Yes,
    No(Irreversible),
}

/// Why an operation cannot be undone. Such an entry still sits on the
/// stack, so an undo explains itself instead of silently reversing the
/// operation before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Irreversible {
    /// It changed the remote.
    Push,
    /// A stash save, apply or pop rewrote working files. Undo never rewrites
    /// them (only a discard's undo does, task 13); the stash entry itself is
    /// the way back.
    StashRewroteFiles,
    /// A stash that was not the newest was dropped. Putting it back at its
    /// old position would need the reflog rewritten; it can only go on top,
    /// which is not an exact restore (law 8).
    StashNotOnTop,
    /// A pull rewrote working-tree files, which an undo never does (task 17).
    Pull,
    /// The commit concluded a merge. Putting the refs and the index back
    /// would leave the merge's changes staged with `MERGE_HEAD` gone, and a
    /// plain commit of them would silently drop the second parent (task 14).
    MergeConcluded,
    /// Task 23: continuing a merge, rebase, cherry-pick or revert made
    /// commits out of a resolution. Undo stops here; abort is the way back
    /// while the operation is paused.
    Continued,
}

/// How an operation is reversed (task 20; recorded in its [`UndoPoint`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reversal {
    /// Restore the recorded refs and the index tree (commit, amend).
    Refs,
    /// Put a dropped stash back with `git stash store`. The commit is kept
    /// alive under `refs/invoke-git/undo/<op>-stash` until the point goes.
    StashStore(StashEntry),
    /// A stash that was not the newest was dropped: not undoable (see
    /// [`Irreversible::StashNotOnTop`]), but the commit is kept alive the
    /// same way, so the work can be recovered by hand.
    StashKept(StashEntry),
    /// Not undoable; an undo stops here with this reason.
    Never(Irreversible),
    /// Task 13: a discard. The shell saved the file's content before it ran
    /// (a blob plus its mode, kept alive under
    /// `refs/invoke-git/undo/<op>-discard`) and, once it succeeded, what it
    /// left behind (`<op>-discard-after`). The undo writes the saved content
    /// back, but only while the file still holds what the discard left. No
    /// ref and not the index are involved.
    Discard { path: RepoPath },
}

impl Reversal {
    /// Whether an entry with this reversal can be undone: the one value
    /// [`UndoEntry::reversible`] may hold for it.
    pub fn reversible(&self) -> Reversible {
        match self {
            Reversal::Never(why) => Reversible::No(*why),
            Reversal::StashKept(_) => Reversible::No(Irreversible::StashNotOnTop),
            Reversal::Refs | Reversal::StashStore(_) | Reversal::Discard { .. } => Reversible::Yes,
        }
    }
}

impl UndoEntry {
    /// P18 (`D5`, `R03`): what every entry the core records satisfies and
    /// [`plan`] and the shell rely on. A stored entry that breaks it is
    /// refused when it is read back (`undo_codec::decode`), never guessed at.
    /// - `after_refs` names the same refs as `point.refs`, in the same order;
    /// - `reversible` is what `point.reverse` implies
    ///   ([`Reversal::reversible`]);
    /// - a `RestoreBytes` operation recorded no ref and left `HEAD` where it
    ///   was: its undo restores the index file and nothing else.
    pub fn well_formed(&self) -> Result<(), String> {
        let point = &self.point;
        if let Some(at) = ref_mismatch(&point.refs, &self.after_refs) {
            return Err(format!("after_refs do not match the recorded refs at {at}"));
        }
        if self.reversible != point.reverse.reversible() {
            return Err(format!(
                "reversible {:?} does not match reversal {:?}",
                self.reversible, point.reverse
            ));
        }
        if point.index_effect == IndexEffect::RestoreBytes
            && (!point.refs.is_empty() || point.head != self.after_head)
        {
            return Err("an index-bytes restore records no ref and no HEAD move".to_owned());
        }
        Ok(())
    }
}

/// The first position at which `after` does not name the ref `before` names
/// (one list longer counts), if any.
fn ref_mismatch(before: &[RefValue], after: &[RefValue]) -> Option<usize> {
    (0..before.len().max(after.len())).find(|&at| {
        before.get(at).map(|value| &value.name) != after.get(at).map(|value| &value.name)
    })
}

/// Where the point of the operation in flight is in its life.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UndoPending {
    #[default]
    Idle,
    /// `SnapshotForUndo` was sent; the saved tree is not known yet.
    Recording { point: UndoPoint },
    /// The tree is saved and the operation is running.
    Taken { point: UndoPoint, tree: Oid },
    /// The operation succeeded; the point waits for a fresh read to learn
    /// what the operation left behind.
    Settling { point: UndoPoint, tree: Oid },
    /// An undo is running with this entry taken off the stack.
    Replaying { entry: UndoEntry },
    /// The undo of `undone` succeeded; the next fresh read decides which
    /// index the new top entry expects ([`next_after_index`]).
    Rewinding { undone: UndoEntry },
}

/// Ref and index restore, with everything the shell must check first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UndoReplay {
    pub op: OpId,
    pub refs: Vec<RestoreRef>,
    /// The saved index (see [`UndoEntry::tree`]).
    pub tree: Oid,
    /// Whether and how `tree` is put back into the index. `Untouched` for
    /// operations that never changed it.
    pub index_effect: IndexEffect,
    /// Where `HEAD` must go back to, when the operation moved it (task 15).
    pub head: Option<HeadRestore>,
    /// Head and index as read just now; the shell refuses if they moved.
    pub expect: Expect,
    /// Task 13: when set, the replay writes a discarded file back (the refs
    /// and index above are then empty / unused). The shell checks the file
    /// still holds what the discard left.
    pub discard: Option<DiscardRestore>,
    /// Task 20: when set, the replay puts this stash back (the refs and
    /// index above are then empty / unused: the stash is stored, not the
    /// refs restored). The shell checks the stash list still has
    /// `expect_top` on top first.
    pub stash: Option<StashRestore>,
}

/// Writing a discarded file back (task 13).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscardRestore {
    /// The discard being undone: its saved content is kept under its own
    /// op id (the replay's `op` is the undo's).
    pub discarded: OpId,
    pub path: RepoPath,
}

/// Putting a dropped stash back on top of the stash list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StashRestore {
    pub entry: StashEntry,
    /// What the newest stash must be now (`None`: the list must be empty).
    pub expect_top: Option<Oid>,
}

/// How `HEAD` goes back. It happens before the refs are restored, because a
/// branch cannot be deleted while checked out and a branch to switch back to
/// may have to be made first (rename).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeadRestore {
    /// Point `HEAD` at the branch without touching files: the commit is the
    /// same one `HEAD` is on now (`git symbolic-ref`).
    Symbolic(BranchName),
    /// Check the branch out again (`git switch`).
    Branch(BranchName),
    /// Check the commit out, detached (`git switch --detach`).
    Detached(Oid),
}

/// One ref to restore, atomically: only if it still holds `expect`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreRef {
    pub name: RefName,
    /// What the ref must hold now (`None`: must not exist).
    pub expect: Option<Oid>,
    /// What to put back (`None`: delete the ref).
    pub restore: Option<Oid>,
}

/// What taking restored entries changed.
#[derive(Debug, PartialEq, Eq)]
pub struct Restored {
    /// The highest op id among the entries now on the stack.
    pub max_op: Option<OpId>,
    /// Entries that did not fit (only the newest [`MAX_POINTS`] are kept):
    /// their saved trees are to be pruned.
    pub dropped: Vec<OpId>,
}

impl UndoStack {
    /// Task 22: takes the entries of an earlier run, but only while nothing has
    /// been recorded in this one (an empty stack and no operation in flight):
    /// anything recorded since is newer and wins. `None`: not taken.
    pub fn restore(&mut self, mut entries: Vec<UndoEntry>) -> Option<Restored> {
        if !self.entries.is_empty() || self.pending != UndoPending::Idle {
            return None;
        }
        let excess = entries.len().saturating_sub(MAX_POINTS);
        let dropped = entries
            .drain(..excess)
            .map(|entry| entry.point.op)
            .collect();
        let max_op = entries.iter().map(|entry| entry.point.op).max();
        self.entries = entries.into();
        Some(Restored { max_op, dropped })
    }

    /// Records an operation that cannot be undone (a push, task 17) so an
    /// undo stops at it with a reason. Returns the points that fell off the
    /// bottom of the stack; the caller prunes them.
    pub fn push_irreversible(&mut self, entry: UndoEntry) -> Vec<OpId> {
        debug_assert!(matches!(entry.reversible, Reversible::No(_)));
        self.push(entry)
    }

    pub(crate) fn push(&mut self, entry: UndoEntry) -> Vec<OpId> {
        self.entries.push_back(entry);
        let mut pruned = Vec::new();
        while self.entries.len() > MAX_POINTS {
            if let Some(old) = self.entries.pop_front() {
                pruned.push(old.point.op);
            }
        }
        pruned
    }

    /// What an undo would hit, ignoring disk.
    pub fn top(&self) -> Result<&UndoEntry, Refusal> {
        let entry = self.entries.back().ok_or(Refusal::NothingToUndo)?;
        match entry.reversible {
            Reversible::Yes => Ok(entry),
            Reversible::No(why) => Err(Refusal::NotUndoable(why)),
        }
    }
}

/// Decides whether the top entry can be undone against `disk`, and builds
/// the plan. Refuses unless every recorded ref, the head's target and the
/// index are exactly where the operation left them (law 9: only the
/// recorded refs are ever touched).
pub fn plan(undo: &UndoStack, disk: &DiskState, op: OpId) -> Result<UndoReplay, Refusal> {
    let entry = undo.top()?;
    // P18 (`D5`): a recorded ref with no after value (or one paired with
    // another ref's) cannot be checked, so it counts as moved: pairing by
    // position would skip it and report an exact restore that is not.
    if let Some(at) = ref_mismatch(&entry.point.refs, &entry.after_refs) {
        let name = entry
            .point
            .refs
            .get(at)
            .or_else(|| entry.after_refs.get(at))
            .map(|value| value.name.clone())
            .expect("a mismatch is inside one of the lists");
        return Err(Refusal::Changed(UndoMoved::Ref(name)));
    }
    if let Reversal::StashStore(stashed) = &entry.point.reverse {
        return plan_stash_store(entry, stashed, disk, op);
    }
    if disk.phase != Phase::Clean {
        return Err(Refusal::RepoBusy);
    }
    if let Reversal::Discard { path } = &entry.point.reverse {
        return Ok(plan_discard(entry, path, disk, op));
    }
    if HeadTarget::of(&disk.head) != entry.after_head {
        return Err(Refusal::Changed(UndoMoved::Head));
    }
    let head = head_restore(entry, disk);
    if head.is_none() && entry.after_head != entry.point.head {
        // The operation moved `HEAD` but the old place was not recorded.
        return Err(Refusal::Changed(UndoMoved::Head));
    }
    // P18 (`D5`): an index-bytes restore puts back the index file only, so
    // `HEAD` (moved by someone else while the write ran) would stay put.
    if entry.point.index_effect == IndexEffect::RestoreBytes && head.is_some() {
        return Err(Refusal::Changed(UndoMoved::Head));
    }
    let mut refs = Vec::with_capacity(entry.point.refs.len());
    for (before, after) in entry.point.refs.iter().zip(&entry.after_refs) {
        let now = current_value(disk, &before.name);
        if now != after.oid {
            return Err(Refusal::Changed(UndoMoved::Ref(before.name.clone())));
        }
        // `HEAD` itself is put back by `head`, not as a ref.
        if head.is_some() && before.name.0 == "HEAD" {
            continue;
        }
        refs.push(RestoreRef {
            name: before.name.clone(),
            expect: now,
            restore: before.oid.clone(),
        });
    }
    if entry.point.index_effect != IndexEffect::Untouched && disk.index != entry.after_index {
        return Err(Refusal::Changed(UndoMoved::Index));
    }
    Ok(UndoReplay {
        op,
        refs,
        tree: entry.tree.clone(),
        index_effect: entry.point.index_effect,
        head,
        expect: Expect {
            head: disk.head.clone(),
            index: disk.index.clone(),
        },
        stash: None,
        discard: None,
    })
}

/// The index the next undo point expects once `undone` was undone: `left` is
/// the one its own operation left, `now` the one on disk after the undo.
///
/// A change made outside the app must keep refusing the next undo, which
/// would drop it (law 8). So `left` stays, unless `undone` had started on it
/// (nothing changed the index between the two operations) and the app itself
/// moved the index on from there:
/// - `Untouched`: git may rewrite the index file without changing what is
///   staged (`git switch` to a branch on the same commit). The next point
///   expects the file `undone` left, whatever is on disk now. The undo
///   normally leaves that file alone too. Going back to a detached `HEAD` is
///   a checkout, which may refresh it; the next undo is then refused, which
///   loses nothing;
/// - `RewritesTree` (saved before P18): the undo built a new index file from
///   a tree, so its id is only known from disk.
///
/// Any other undo puts the index file back byte for byte, which is `left`.
pub fn next_after_index(undone: &UndoEntry, left: &IndexId, now: &IndexId) -> IndexId {
    if undone.point.index != *left {
        return left.clone();
    }
    match undone.point.index_effect {
        IndexEffect::Rewrites | IndexEffect::RestoreBytes => left.clone(),
        IndexEffect::Untouched => undone.after_index.clone(),
        IndexEffect::RewritesTree => now.clone(),
    }
}

/// Undo of a discard touches one worktree file and nothing in `.git`, so no
/// ref or index check applies: the shell compares the file's bytes with what
/// the discard left, which is the only thing that can make it unsafe. A
/// branch switch that changed the file makes it refuse; one that did not
/// change it does not matter.
fn plan_discard(entry: &UndoEntry, path: &RepoPath, disk: &DiskState, op: OpId) -> UndoReplay {
    UndoReplay {
        op,
        refs: Vec::new(),
        tree: entry.tree.clone(),
        index_effect: IndexEffect::Untouched,
        head: None,
        expect: Expect {
            head: disk.head.clone(),
            index: disk.index.clone(),
        },
        stash: None,
        discard: Some(DiscardRestore {
            discarded: entry.point.op,
            path: path.clone(),
        }),
    }
}

/// Undo of a stash drop touches only the stash list, so only that is
/// checked: the stash list must still be as the drop left it (nobody saved,
/// popped or dropped since). Branch switches, staging and merges in
/// progress do not matter to it.
fn plan_stash_store(
    entry: &UndoEntry,
    stashed: &StashEntry,
    disk: &DiskState,
    op: OpId,
) -> Result<UndoReplay, Refusal> {
    let name = stash::stash_ref();
    let after = entry.after_refs.iter().find(|r| r.name == name);
    let now = current_value(disk, &name);
    if now != after.and_then(|after| after.oid.clone()) {
        return Err(Refusal::Changed(UndoMoved::Ref(name)));
    }
    Ok(UndoReplay {
        op,
        refs: Vec::new(),
        tree: entry.tree.clone(),
        index_effect: IndexEffect::Untouched,
        head: None,
        expect: Expect {
            head: disk.head.clone(),
            index: disk.index.clone(),
        },
        stash: Some(StashRestore {
            entry: stashed.clone(),
            expect_top: now,
        }),
        discard: None,
    })
}

/// What puts `HEAD` back, when the operation moved it to another branch.
/// The old commit is the recorded value of the old branch (or of `HEAD`
/// itself when it was detached).
fn head_restore(entry: &UndoEntry, disk: &DiskState) -> Option<HeadRestore> {
    if entry.after_head == entry.point.head {
        return None;
    }
    let recorded = |name: &RefName| {
        entry
            .point
            .refs
            .iter()
            .find(|item| &item.name == name)
            .and_then(|item| item.oid.clone())
    };
    match &entry.point.head {
        HeadTarget::Detached => recorded(&RefName("HEAD".into())).map(HeadRestore::Detached),
        HeadTarget::Branch(name) => {
            let before = recorded(&name.to_ref());
            let now = match &disk.head {
                Head::Branch { oid, .. } | Head::Detached(oid) => Some(oid),
                Head::Unborn(_) => None,
            };
            if before.as_ref() == now {
                Some(HeadRestore::Symbolic(name.clone()))
            } else {
                Some(HeadRestore::Branch(name.clone()))
            }
        }
    }
}

/// The value a recorded ref has on disk. `HEAD` is the detached head.
pub fn current_value(disk: &DiskState, name: &RefName) -> Option<Oid> {
    if name.0 == "HEAD" {
        return match &disk.head {
            Head::Detached(oid) => Some(oid.clone()),
            Head::Branch { .. } | Head::Unborn(_) => None,
        };
    }
    disk.refs.refs.get(name).cloned()
}
