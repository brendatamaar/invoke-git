//! `SnapshotForUndo`, `ReplayUndo` and `PruneUndo`: the git half of undo
//! (`docs/spec/core-design.md` -> "Undo design"). Everything goes through
//! the git CLI; no decisions are made here (the core planned the replay
//! and carries every expected value).
//!
//! Saved index trees live under `refs/invoke-git/undo/<op>` so `git gc`
//! keeps them.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use invoke_core::{
    BranchName, ErrorClass, Event, Failure, Head, HeadRestore, HeadTarget, IndexEffect, Oid, OpId,
    OpOutcome, RestoreRef, Reversal, StashRestore, UndoPoint, UndoReplay,
};

use crate::classify::classify;
use crate::git::{GLOBAL_ARGS, Git};
use crate::precondition::{self, RepoPaths};

/// Where the saved tree of the point of `op` is kept.
pub fn undo_ref(op: OpId) -> String {
    format!("refs/invoke-git/undo/{}", op.0)
}

/// Task 20: where the commit of a dropped stash is kept alive, so the drop
/// can be undone and `git gc` leaves it alone.
pub fn stash_keep_ref(op: OpId) -> String {
    format!("refs/invoke-git/undo/{}-stash", op.0)
}

/// The answer to `SnapshotForUndo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Snapshotted {
    /// Deliver this event and run the operation.
    Taken(Event),
    /// Deliver this event and do not run the operation.
    Failed(Event),
}

/// Task 13: where the content of a discarded file, as it was before the
/// discard, is kept alive (a tree holding the file's blob and mode).
pub fn discard_ref(op: OpId) -> String {
    format!("refs/invoke-git/undo/{}-discard", op.0)
}

/// Task 13: the same for the file as the discard left it. An undo only
/// writes the saved content back while the file still holds this.
pub fn discard_after_ref(op: OpId) -> String {
    format!("refs/invoke-git/undo/{}-discard-after", op.0)
}

pub struct UndoRunner {
    pub(crate) git: Git,
    pub(crate) paths: RepoPaths,
    pub(crate) env: Vec<(OsString, OsString)>,
    /// Ops whose `prune` arrived while another process held `index.lock`
    /// (Law 12): swept on the next `prune` or post-precondition `snapshot`
    /// once the lock is gone (P21, F4 Finding C).
    deferred_prunes: Mutex<BTreeSet<OpId>>,
}

impl UndoRunner {
    pub fn new(git: Git, paths: RepoPaths) -> Self {
        Self {
            git,
            paths,
            env: Vec::new(),
            deferred_prunes: Mutex::new(BTreeSet::new()),
        }
    }

    /// Extra environment for every git run (tests use it to isolate config).
    pub fn with_env(mut self, env: impl IntoIterator<Item = (OsString, OsString)>) -> Self {
        self.env.extend(env);
        self
    }

    /// Saves the index as a tree object and keeps it alive. `Taken` carries
    /// the `UndoSnapshotTaken` event. `Failed` carries the `OpFinished` for
    /// the operation: the driver must then not run the operation's `RunGit`.
    pub fn snapshot(&self, point: &UndoPoint) -> Snapshotted {
        probe_emit!(crate::probe::ShellStep::UndoSnapStart);
        let result = self.try_snapshot(point);
        probe_emit!(crate::probe::ShellStep::UndoSnapDone { ok: result.is_ok() });
        match result {
            Ok(tree) => Snapshotted::Taken(Event::UndoSnapshotTaken { op: point.op, tree }),
            Err(failure) => {
                Snapshotted::Failed(Event::OpFinished(point.op, OpOutcome::Failed(failure)))
            }
        }
    }

    /// An operation that rewrites the index (`Rewrites`, `RestoreBytes`)
    /// saves the index file's bytes, so its undo puts back intent-to-add,
    /// skip-worktree and assume-unchanged entries too (P18, `D1`; a tree
    /// cannot hold them). Any other saves the tree the index makes, written
    /// from a private copy of the index file (`GIT_INDEX_FILE`): `git
    /// write-tree` on the real index rewrites it (cache-tree), which would
    /// change its id under the operation's expected value.
    fn try_snapshot(&self, point: &UndoPoint) -> Result<Oid, Failure> {
        let op = point.op;
        let fail = |class, details: String| Failure { class, details };
        let current =
            precondition::current(&self.paths).map_err(|details| fail(ErrorClass::Bug, details))?;
        if self.paths.git_dir.join("index.lock").exists() {
            return Err(fail(
                ErrorClass::PreconditionChanged,
                "index.lock is held".into(),
            ));
        }
        if HeadTarget::of(&current.head) != point.head {
            return Err(fail(
                ErrorClass::PreconditionChanged,
                "HEAD moved before the undo snapshot".into(),
            ));
        }
        precondition::check_refs(&self.paths, &point.refs)?;
        if current.index != point.index {
            return Err(fail(
                ErrorClass::PreconditionChanged,
                format!(
                    "index changed before the undo snapshot: expected {:?}, found {:?}",
                    point.index, current.index
                ),
            ));
        }
        let real = self.paths.git_dir.join("index");
        let save_bytes = matches!(
            point.index_effect,
            IndexEffect::Rewrites | IndexEffect::RestoreBytes
        );
        let lock = (save_bytes || matches!(point.reverse, Reversal::Discard { .. }))
            .then(|| precondition::IndexLock::acquire(&self.paths, &current))
            .transpose()?;
        let tree = if save_bytes {
            self.save_index_bytes(op, &real)
                .map_err(|details| fail(ErrorClass::Bug, details))?
        } else {
            self.save_index_tree(op, &real, lock.as_ref(), &current)?
        };
        // Task 20: a drop's undo needs the stash commit, which nothing but
        // the stash list keeps alive.
        if let Reversal::StashStore(entry) | Reversal::StashKept(entry) = &point.reverse {
            self.run(
                &["update-ref", &stash_keep_ref(op), entry.id.as_hex()],
                &[],
                None,
            )
            .map_err(|details| fail(ErrorClass::Bug, details))?;
        }
        // Task 13: a discard's undo needs the file as it is right now, and
        // the snapshot is the last moment before the patch runs.
        if let Reversal::Discard { path } = &point.reverse {
            self.save_file(&discard_ref(op), path)?;
        }
        // Snapshot succeeded; release `index.lock` (if held) before sweeping
        // any undo refs whose prune was deferred under a foreign lock (P21).
        drop(lock);
        self.flush_deferred_prunes();
        Ok(tree)
    }

    /// Saves the tree the index makes under [`undo_ref`], from a private
    /// copy. With `lock` held, the index is checked again afterwards.
    fn save_index_tree(
        &self,
        op: OpId,
        real: &std::path::Path,
        lock: Option<&precondition::IndexLock>,
        current: &invoke_core::Expect,
    ) -> Result<Oid, Failure> {
        let fail = |class, details: String| Failure { class, details };
        let copy = self
            .paths
            .git_dir
            .join(format!("invoke-undo-index-{}", op.0));
        // An absent index is an empty one: write-tree gives the empty tree.
        if real.exists() {
            fs::copy(real, &copy)
                .map_err(|error| fail(ErrorClass::Environment, format!("copy index: {error}")))?;
        }
        let written = self.run_plumbing(
            &["write-tree"],
            &[("GIT_INDEX_FILE", copy.as_os_str())],
            None,
        );
        let _ = fs::remove_file(&copy);
        let tree = written.map_err(|details| fail(ErrorClass::Bug, details))?;
        if let Some(lock) = lock {
            lock.verify(&self.paths, current)?;
        } else if self.paths.git_dir.join("index.lock").exists() {
            return Err(fail(
                ErrorClass::PreconditionChanged,
                "index.lock is held".into(),
            ));
        }
        let tree = Oid::from_hex(tree.trim())
            .map_err(|error| fail(ErrorClass::Bug, format!("write-tree: {error:?}")))?;
        self.run(&["update-ref", &undo_ref(op), tree.as_hex()], &[], None)
            .map_err(|details| fail(ErrorClass::Bug, details))?;
        Ok(tree)
    }

    fn save_index_bytes(&self, op: OpId, real: &std::path::Path) -> Result<Oid, String> {
        let bytes = match fs::read(real) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(format!("read index: {error}")),
        };
        let hash = precondition::open(&self.paths)?.object_hash();
        // The blobs the saved tree holds, by name: the index, its timestamp,
        // and the shared index a split index points at.
        let mut blobs: Vec<(String, Vec<u8>)> = Vec::with_capacity(3);
        if !bytes.is_empty() {
            let modified = real
                .metadata()
                .and_then(|metadata| metadata.modified())
                .map_err(|error| format!("read index timestamp: {error}"))?;
            let (duration, sign) = match modified.duration_since(UNIX_EPOCH) {
                Ok(duration) => (duration, 1),
                Err(error) => (error.duration(), -1),
            };
            let timestamp = (sign * duration.as_nanos() as i128).to_le_bytes();
            blobs.push(("index-time".into(), timestamp.to_vec()));
        }
        if let Some(name) = shared_index_name(&bytes, hash)? {
            let shared = fs::read(self.paths.git_dir.join(&name))
                .map_err(|error| format!("read {name}: {error}"))?;
            blobs.push((name, shared));
        }
        blobs.insert(0, ("index".into(), bytes));
        // Git's GC cannot see the staged object ids inside a raw index blob.
        // Keep the index tree reachable alongside it.
        let scratch = precondition::ScratchDir::for_index(&self.paths)
            .map_err(|error| format!("prepare index snapshot: {error}"))?;
        let copy = scratch.0.join("index");
        let index_bytes = &blobs[0].1;
        if !index_bytes.is_empty() {
            fs::write(&copy, index_bytes).map_err(|error| format!("copy index: {error}"))?;
        }
        // One `hash-object` for every blob, beside `write-tree`: they read
        // different files and only add content-addressed objects, so neither
        // can see the other's work. Each spawn costs ~20 ms on Windows.
        let (ids, staged) = std::thread::scope(|scope| {
            let saved = scope.spawn(|| self.save_blobs(&scratch.0, &blobs, hash));
            let staged = self.run_plumbing(
                &["write-tree"],
                &[("GIT_INDEX_FILE", copy.as_os_str())],
                None,
            );
            let saved = saved
                .join()
                .unwrap_or_else(|_| Err("saving the index blobs panicked".into()));
            (saved, staged)
        });
        let (ids, staged) = (ids?, staged?);
        let mut entries = String::new();
        for ((name, _), id) in blobs.iter().zip(&ids) {
            entries.push_str(&format!("100644 blob {id}\t{name}\n"));
        }
        entries.push_str(&format!("040000 tree {}\tstaged\n", staged.trim()));
        let tree = self.run_plumbing(&["mktree"], &[], Some(entries.as_bytes()))?;
        let id = Oid::from_hex(tree.trim()).map_err(|error| format!("save index: {error:?}"))?;
        self.run(&["update-ref", &undo_ref(op), id.as_hex()], &[], None)?;
        Ok(id)
    }

    /// Restores the recorded refs, atomically and only if each still holds
    /// the expected value, then the index from the saved tree. Returns the
    /// `OpFinished` for the undo.
    pub fn replay(&self, replay: &UndoReplay) -> Event {
        Event::OpFinished(replay.op, self.replay_outcome(replay))
    }

    fn replay_outcome(&self, replay: &UndoReplay) -> OpOutcome {
        if let Err(failure) = precondition::check(&self.paths, &replay.expect) {
            return OpOutcome::Failed(failure);
        }
        if let Some(restore) = &replay.stash {
            return self.restore_stash(restore);
        }
        // Task 13: a discard's undo writes one file back and touches no ref
        // and not the index.
        if let Some(restore) = &replay.discard {
            let _lock = match precondition::IndexLock::acquire(&self.paths, &replay.expect) {
                Ok(lock) => lock,
                Err(failure) => return OpOutcome::Failed(failure),
            };
            return self.restore_discard(restore);
        }
        if replay.index_effect == IndexEffect::RestoreBytes {
            return self.restore_index_bytes(replay);
        }
        // P18 (`D1`): an entry saved before P18 holds a plain tree, which
        // would drop intent-to-add, skip-worktree and assume-unchanged
        // entries. Refused while the index has one, before anything moves.
        if replay.index_effect == IndexEffect::RewritesTree
            && let Err(failure) = self.tree_can_hold_the_index()
        {
            return OpOutcome::Failed(failure);
        }
        // P18 (`D1`): the saved index is read before anything changes. When
        // `HEAD` stays, the index lock is held from the expected-state check
        // across the ref transaction to the index install; a `HEAD` move
        // (`git switch`) needs the lock itself, so then it is taken after.
        let saved = match replay.index_effect {
            IndexEffect::Rewrites => match self.saved_index(&replay.tree) {
                Ok(saved) => Some(saved),
                Err(details) => return failed(ErrorClass::Bug, details),
            },
            _ => None,
        };
        let mut lock = None;
        if saved.is_some() && replay.head.is_none() {
            match precondition::IndexLock::acquire(&self.paths, &replay.expect) {
                Ok(held) => lock = Some(held),
                Err(failure) => return OpOutcome::Failed(failure),
            }
        }
        let zero = "0".repeat(replay.tree.as_hex().len());
        let placed = match self.head_after_move(replay) {
            Ok(placed) => placed,
            Err(details) => return failed(ErrorClass::Bug, details),
        };
        // Another process may switch to a branch this transaction deletes
        // after `HEAD` was moved or checked, which would leave `HEAD` unborn.
        // `verify HEAD` makes git refuse that, and lock `HEAD` until the
        // commit. It cannot stand beside an item of the branch `HEAD` is on,
        // so it replaces an unchanged one: `restore_refs` checks under that
        // lock that `HEAD` is still on this branch, at the same commit.
        let (head_name, head_oid) = match &placed {
            Head::Branch { name, oid } => (name.to_ref().0, Some(oid)),
            Head::Unborn(name) => (name.to_ref().0, None),
            Head::Detached(oid) => ("HEAD".to_owned(), Some(oid)),
        };
        let is_head = |item: &RestoreRef| item.name.0 == "HEAD" || item.name.0 == head_name;
        let head_item = replay.refs.iter().find(|item| is_head(item));
        let head_changes = head_item.is_some_and(|item| item.expect != item.restore);
        let head_oid = head_item.map_or(head_oid, |item| item.expect.as_ref());
        let transaction = |restore: bool| {
            let mut script = String::from("start\n");
            if restore && !head_changes {
                let oid = head_oid.map_or(zero.clone(), |oid| oid.to_string());
                script.push_str(&format!("option no-deref\nverify HEAD {oid}\n"));
            }
            for item in &replay.refs {
                if restore && is_head(item) {
                    if !head_changes {
                        continue;
                    }
                    // A rename's undo makes the branch the unborn `HEAD` is
                    // on, so `HEAD` cannot be verified beside it. Making it
                    // through `HEAD` has git check the same: `HEAD` must be
                    // unborn, and not on the branch that is deleted.
                    if let (None, Some(to), Head::Unborn(_)) =
                        (&item.expect, &item.restore, &placed)
                    {
                        script.push_str(&format!("update HEAD {to} {zero}\n"));
                        continue;
                    }
                }
                let (from, to) = if restore {
                    (&item.expect, &item.restore)
                } else {
                    (&item.restore, &item.expect)
                };
                let hex = |oid: &Option<Oid>| oid.as_ref().map_or(zero.clone(), |o| o.to_string());
                match to {
                    Some(to) => script.push_str(&format!(
                        "option no-deref\nupdate {} {to} {}\n",
                        item.name.0,
                        hex(from)
                    )),
                    None if from.is_some() => script.push_str(&format!(
                        "option no-deref\ndelete {} {}\n",
                        item.name.0,
                        hex(from)
                    )),
                    None => {}
                }
            }
            script.push_str("prepare\n");
            script
        };
        if let Some(restore) = &replay.head {
            // Check every ref first, so a stale one is found before `HEAD`
            // moves (a checkout cannot be undone without side effects).
            let mut script = String::from("start\n");
            for item in &replay.refs {
                let expect = item.expect.as_ref().map_or(zero.clone(), |o| o.to_string());
                script.push_str(&format!("verify {} {expect}\n", item.name.0));
            }
            script.push_str("prepare\nabort\n");
            if let Err(details) = self.run(
                &["update-ref", "--no-deref", "--stdin"],
                &[],
                Some(script.as_bytes()),
            ) {
                return failed(ErrorClass::PreconditionChanged, details);
            }
            probe_emit!(crate::probe::ShellStep::GitSpawned {
                tag: crate::probe::RunTag::UndoReplay,
            });
            let moved = self.move_head(restore);
            probe_emit!(crate::probe::ShellStep::GitExited {
                tag: crate::probe::RunTag::UndoReplay,
                success: moved.is_ok(),
                killed: false,
            });
            if let Err(details) = moved {
                // git refuses a checkout before changing anything.
                return classify(false, &details);
            }
        }
        probe_emit!(crate::probe::ShellStep::GitSpawned {
            tag: crate::probe::RunTag::UndoReplay,
        });
        let applied_refs = self.restore_refs(&transaction(true), &placed);
        probe_emit!(crate::probe::ShellStep::GitExited {
            tag: crate::probe::RunTag::UndoReplay,
            success: applied_refs.is_ok(),
            killed: false,
        });
        if let Err(details) = applied_refs {
            // The ref transaction is all or nothing; only `HEAD` may have
            // moved, and that is put back.
            let back = replay.head.as_ref().map_or(String::new(), |restore| {
                self.rollback_head(restore, &placed, &replay.expect.head)
            });
            return failed(ErrorClass::PreconditionChanged, format!("{details}{back}"));
        }
        let index = match (replay.index_effect, saved) {
            (IndexEffect::Rewrites, Some((bytes, modified))) => {
                let held = match lock.take() {
                    Some(held) => Ok(held),
                    None => precondition::current(&self.paths)
                        .map_err(|details| Failure {
                            class: ErrorClass::Bug,
                            details,
                        })
                        .and_then(|now| precondition::IndexLock::acquire(&self.paths, &now)),
                };
                held.and_then(|held| held.replace(&self.paths.git_dir, &bytes, modified))
                    .map_err(|failure| Failure {
                        class: failure.class,
                        details: format!("restore index: {}", failure.details),
                    })
            }
            (IndexEffect::RewritesTree, _) => self
                .run(&["read-tree", replay.tree.as_hex()], &[], None)
                .map(|_| ())
                .map_err(|details| Failure {
                    class: ErrorClass::Bug,
                    details,
                }),
            _ => Ok(()),
        };
        if let Err(failure) = index {
            let script = transaction(false) + "commit\n";
            let back = self.run(&["update-ref", "--stdin"], &[], Some(script.as_bytes()));
            let mut rollback = match back {
                Ok(_) => "refs rolled back".to_owned(),
                Err(error) => format!("refs could NOT be rolled back: {error}"),
            };
            if let Some(restore) = &replay.head {
                rollback.push_str(&self.rollback_head(restore, &placed, &replay.expect.head));
            }
            return failed(failure.class, format!("{}\n{rollback}", failure.details));
        }
        OpOutcome::Succeeded
    }

    /// P18 (`D1`): `Failed` when the index holds an entry a tree cannot
    /// represent (intent-to-add, skip-worktree, assume-unchanged), which a
    /// `git read-tree` of a saved tree would silently drop.
    fn tree_can_hold_the_index(&self) -> Result<(), Failure> {
        use gix::index::entry::Flags;
        let repo = precondition::open(&self.paths).map_err(|details| Failure {
            class: ErrorClass::Bug,
            details,
        })?;
        let index = repo.index_or_empty().map_err(|error| Failure {
            class: ErrorClass::Bug,
            details: format!("read index: {error}"),
        })?;
        let special = Flags::INTENT_TO_ADD | Flags::SKIP_WORKTREE | Flags::ASSUME_VALID;
        match index
            .entries()
            .iter()
            .find(|entry| entry.flags.intersects(special))
        {
            None => Ok(()),
            Some(entry) => Err(Failure {
                class: ErrorClass::Expected,
                details: format!(
                    "this undo point saved the index as a tree, which cannot keep the \
                     intent-to-add, skip-worktree or assume-unchanged entry {}; \
                     undo refused so it is not lost",
                    entry.path(&index)
                ),
            }),
        }
    }

    fn restore_index_bytes(&self, replay: &UndoReplay) -> OpOutcome {
        let lock = match precondition::IndexLock::acquire(&self.paths, &replay.expect) {
            Ok(lock) => lock,
            Err(failure) => return OpOutcome::Failed(failure),
        };
        match self.saved_index(&replay.tree) {
            Ok((bytes, modified)) => match lock.replace(&self.paths.git_dir, &bytes, modified) {
                Ok(()) => OpOutcome::Succeeded,
                Err(failure) => {
                    failed(failure.class, format!("restore index: {}", failure.details))
                }
            },
            Err(details) => failed(ErrorClass::Bug, details),
        }
    }

    /// The index bytes and timestamp `save_index_bytes` kept in `tree`. A
    /// split index's shared index is written back first when it is gone
    /// (it is named by its checksum, so nothing else can be there).
    fn saved_index(&self, tree: &Oid) -> Result<(Vec<u8>, Option<SystemTime>), String> {
        let repo = precondition::open(&self.paths)?;
        let id =
            gix::ObjectId::from_hex(tree.as_hex().as_bytes()).map_err(|error| error.to_string())?;
        let tree = repo.find_tree(id).map_err(|error| error.to_string())?;
        let read = |name: &str| -> Result<gix::Blob<'_>, String> {
            let entry = tree
                .lookup_entry_by_path(name)
                .map_err(|error| error.to_string())?
                .ok_or_else(|| format!("index snapshot is missing {name}"))?;
            repo.find_blob(entry.object_id())
                .map_err(|error| error.to_string())
        };
        let index = read("index")?;
        let modified = if index.data.is_empty() {
            None
        } else {
            Some(index_timestamp(&read("index-time")?.data)?)
        };
        if let Some(name) = shared_index_name(&index.data, repo.object_hash())? {
            let base = read(&name)?;
            let path = self.paths.git_dir.join(&name);
            match fs::read(&path) {
                Ok(bytes) if bytes == base.data => {}
                Ok(_) => return Err(format!("{name} differs from the saved shared index")),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    let scratch = precondition::ScratchDir::for_index(&self.paths)
                        .map_err(|error| format!("prepare shared index restore: {error}"))?;
                    let copy = scratch.0.join(&name);
                    fs::write(&copy, &base.data)
                        .and_then(|()| fs::rename(&copy, &path))
                        .map_err(|error| format!("restore {name}: {error}"))?;
                }
                Err(error) => return Err(format!("read {name}: {error}")),
            }
        }
        Ok((index.data.clone(), modified))
    }

    /// Puts `HEAD` where the operation found it.
    fn move_head(&self, restore: &HeadRestore) -> Result<(), String> {
        match restore {
            HeadRestore::Symbolic(name) => {
                self.run(&["symbolic-ref", "HEAD", &name.to_ref().0], &[], None)
            }
            HeadRestore::Branch(name) => self.run(&["switch", "--no-guess", &name.0], &[], None),
            HeadRestore::Detached(oid) => {
                self.run(&["switch", "--detach", oid.as_hex()], &[], None)
            }
        }
        .map(|_| ())
    }

    /// What `HEAD` holds once `move_head` ran and before the refs change.
    fn head_after_move(&self, replay: &UndoReplay) -> Result<Head, String> {
        let name = match &replay.head {
            None => return Ok(replay.expect.head.clone()),
            Some(HeadRestore::Detached(oid)) => return Ok(Head::Detached(oid.clone())),
            Some(HeadRestore::Symbolic(name) | HeadRestore::Branch(name)) => name,
        };
        self.head_on(name)
    }

    /// What `HEAD` is when it is on the branch `name`, as that is on disk.
    fn head_on(&self, name: &BranchName) -> Result<Head, String> {
        let name = name.clone();
        let repo = precondition::open(&self.paths)?;
        let found = repo
            .try_find_reference(name.to_ref().0.as_str())
            .map_err(|error| format!("read {}: {error}", name.0))?;
        let Some(id) = found.as_ref().and_then(|found| found.try_id()) else {
            return Ok(Head::Unborn(name));
        };
        let oid = precondition::oid(&id)?;
        Ok(Head::Branch { name, oid })
    }

    /// Runs the ref transaction `script` (up to its `prepare`), and commits
    /// it only if `HEAD` is as in `placed` while git holds it prepared, with
    /// `HEAD` locked. git and its hooks may write much to stderr, so that is
    /// read on its own thread; stdout gets one short line per phase. No path
    /// returns before stdin is closed (git then drops its locks) and git has
    /// ended.
    fn restore_refs(&self, script: &str, placed: &Head) -> Result<(), String> {
        let mut command = self.git.command(&self.paths.workdir);
        let mut child = command
            .args(GLOBAL_ARGS)
            .args(["update-ref", "--stdin"])
            .envs(self.env.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("start git: {error}"))?;
        let (stdin, stdout, stderr) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (mut stdin, stdout, mut stderr) = (
            stdin.expect("stdin is piped"),
            stdout.expect("stdout is piped"),
            stderr.expect("stderr is piped"),
        );
        let (moved, committed, complaint) = std::thread::scope(|scope| {
            let complaint = scope.spawn(move || {
                let mut text = Vec::new();
                let _ = stderr.read_to_end(&mut text);
                String::from_utf8_lossy(&text).trim().to_owned()
            });
            let mut answers = BufReader::new(stdout).lines().map_while(Result::ok);
            // A failed write means git ended; then no answer comes either.
            let _ = stdin.write_all(script.as_bytes());
            let mut moved = None;
            if answers.any(|line| line == "prepare: ok") {
                // The repo is closed again before git renames any file.
                let found =
                    precondition::open(&self.paths).and_then(|repo| precondition::read_head(&repo));
                if found.as_ref() != Ok(placed) {
                    moved = Some(format!("HEAD moved: expected {placed:?}, found {found:?}"));
                }
                let end: &[u8] = if moved.is_none() {
                    b"commit\n"
                } else {
                    b"abort\n"
                };
                let _ = stdin.write_all(end);
            }
            drop(stdin);
            let committed = answers.any(|line| line == "commit: ok");
            let complaint = complaint.join().unwrap_or_default();
            (moved, committed, complaint)
        });
        let status = child
            .wait()
            .map_err(|error| format!("wait for git: {error}"))?;
        match moved {
            Some(moved) => Err(moved),
            None if committed && status.success() => Ok(()),
            None => Err(format!("git update-ref --stdin: {complaint}")),
        }
    }

    /// Undoes `move_head`: back to `now`, as read before the replay. Returns
    /// what happened, as a line for the failure. If another process moved
    /// `HEAD` off the place `move_head` gave it (`placed`), it stays there.
    /// If the branch of `now` is gone or moved since, `HEAD` is detached at
    /// the commit it had, so that `HEAD`, index and files still agree.
    fn rollback_head(&self, restore: &HeadRestore, placed: &Head, now: &Head) -> String {
        let not_back = |error| format!("\nHEAD could NOT be put back: {error}");
        let found =
            match precondition::open(&self.paths).and_then(|repo| precondition::read_head(&repo)) {
                Ok(found) => found,
                Err(error) => return not_back(error),
            };
        // Only where `HEAD` points counts: a branch that moved under it did
        // not take the user anywhere.
        let (at, stayed) = match &found {
            Head::Detached(oid) => (oid.to_string(), found == *placed),
            Head::Branch { name, .. } | Head::Unborn(name) => (
                format!("'{}'", name.0),
                HeadTarget::of(&found) == HeadTarget::of(placed),
            ),
        };
        if !stayed {
            return format!("\nHEAD changed during the undo, so it was left on {at}");
        }
        let kept = match now {
            Head::Branch { name, .. } | Head::Unborn(name) => match self.head_on(name) {
                Ok(there) => (there == *now).then_some(name),
                Err(error) => return not_back(error),
            },
            Head::Detached(_) => None,
        };
        // `symbolic-ref` left index and files alone, so going back must too;
        // a `git switch` changed them, and another one changes them back.
        let symbolic = matches!(restore, HeadRestore::Symbolic(_));
        let (result, done) = match (kept, now) {
            (Some(name), _) => {
                let full = name.to_ref().0;
                let result = if symbolic {
                    self.run(&["symbolic-ref", "HEAD", &full], &[], None)
                } else {
                    self.run(&["switch", "--no-guess", &name.0], &[], None)
                };
                (result, "HEAD put back".to_owned())
            }
            (None, Head::Branch { oid, .. } | Head::Detached(oid)) => {
                let result = if symbolic {
                    self.run(
                        &["update-ref", "--no-deref", "HEAD", oid.as_hex()],
                        &[],
                        None,
                    )
                } else {
                    self.run(&["switch", "--detach", oid.as_hex()], &[], None)
                };
                let done = match now {
                    Head::Branch { name, .. } => format!(
                        "'{}' was moved or deleted during the undo, so HEAD was detached at {oid}, \
                         the commit it had",
                        name.0
                    ),
                    _ => "HEAD put back".to_owned(),
                };
                (result, done)
            }
            (None, Head::Unborn(name)) => {
                return not_back(format!("'{}' was created during the undo", name.0));
            }
        };
        match result {
            Ok(_) => format!("\n{done}"),
            Err(error) => not_back(error),
        }
    }

    /// Undo of a stash drop: put the stash back on top of the list, if the
    /// list is still as the drop left it. Index and refs are not touched
    /// (`git stash store` writes only `refs/stash` and its reflog).
    fn restore_stash(&self, restore: &StashRestore) -> OpOutcome {
        let fail = |class, details: String| failed(class, details);
        let repo = match precondition::open(&self.paths) {
            Ok(repo) => repo,
            Err(details) => return fail(ErrorClass::Bug, details),
        };
        match crate::read::read_stashes(&repo) {
            Ok(stashes) if invoke_core::stash::top(&stashes) == restore.expect_top.as_ref() => {}
            Ok(_) => {
                return fail(
                    ErrorClass::PreconditionChanged,
                    "the stash list changed since the drop".into(),
                );
            }
            Err(details) => return fail(ErrorClass::Bug, details),
        }
        let message = format!("--message={}", restore.entry.message);
        match self.run(
            &["stash", "store", &message, restore.entry.id.as_hex()],
            &[],
            None,
        ) {
            Ok(_) => OpOutcome::Succeeded,
            Err(details) => fail(ErrorClass::Bug, details),
        }
    }

    /// Deletes the saved trees of points that left the stack. Best effort:
    /// a ref that is already gone is fine. While another process holds
    /// `index.lock` (Law 12), ops are queued and swept on the next `prune`
    /// or post-precondition `snapshot` once the lock clears (P21, Finding C).
    pub fn prune(&self, ops: &[OpId]) {
        if !ops.is_empty() {
            let mut deferred = self
                .deferred_prunes
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            deferred.extend(ops.iter().copied());
        }
        self.flush_deferred_prunes();
    }

    fn flush_deferred_prunes(&self) {
        if self.paths.git_dir.join("index.lock").exists() {
            return;
        }
        let batch: Vec<OpId> = {
            let mut deferred = self
                .deferred_prunes
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if deferred.is_empty() {
                return;
            }
            std::mem::take(&mut *deferred).into_iter().collect()
        };
        for (idx, op) in batch.iter().enumerate() {
            if self.paths.git_dir.join("index.lock").exists() {
                let mut deferred = self
                    .deferred_prunes
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                deferred.extend(batch[idx..].iter().copied());
                return;
            }
            let _ = self.run(&["update-ref", "-d", &undo_ref(*op)], &[], None);
            let _ = self.run(&["update-ref", "-d", &stash_keep_ref(*op)], &[], None);
            let _ = self.run(&["update-ref", "-d", &discard_ref(*op)], &[], None);
            let _ = self.run(&["update-ref", "-d", &discard_after_ref(*op)], &[], None);
        }
    }

    /// Saves `bytes` as a blob, as they are, and returns its id once it is
    /// known to be the id of exactly these bytes.
    pub(crate) fn save_blob(&self, bytes: &[u8]) -> Result<String, String> {
        let hash = precondition::open(&self.paths)?.object_hash();
        let found = self.run(
            &["hash-object", "-w", "--no-filters", "--stdin"],
            &[],
            Some(bytes),
        )?;
        checked_blob(&found, bytes, hash)
    }

    /// Saves `blobs` with one `hash-object`, from files written in `dir`, and
    /// checks each id git printed (in order) against its bytes. A path that
    /// is not UTF-8 cannot be an argument: then one run per blob, from stdin.
    fn save_blobs(
        &self,
        dir: &std::path::Path,
        blobs: &[(String, Vec<u8>)],
        hash: gix::hash::Kind,
    ) -> Result<Vec<String>, String> {
        let mut files = Vec::with_capacity(blobs.len());
        for (at, (_, bytes)) in blobs.iter().enumerate() {
            let file = dir.join(format!("blob-{at}"));
            fs::write(&file, bytes).map_err(|error| format!("write blob: {error}"))?;
            files.push(file);
        }
        let Some(names) = files
            .iter()
            .map(|file| file.to_str())
            .collect::<Option<Vec<&str>>>()
        else {
            return blobs
                .iter()
                .map(|(_, bytes)| self.save_blob(bytes))
                .collect();
        };
        let mut args = vec!["hash-object", "-w", "--no-filters", "--"];
        args.extend(names);
        let printed = self.run_plumbing(&args, &[], None)?;
        let ids: Vec<&str> = printed.lines().collect();
        if ids.len() != blobs.len() {
            return Err(format!(
                "hash-object printed {} ids for {} blobs",
                ids.len(),
                blobs.len()
            ));
        }
        ids.iter()
            .zip(blobs)
            .map(|(id, (_, bytes))| checked_blob(id, bytes, hash))
            .collect()
    }

    /// Runs git and returns stdout, or stderr (with the command) on failure.
    pub(crate) fn run(
        &self,
        args: &[&str],
        extra_env: &[(&str, &std::ffi::OsStr)],
        stdin: Option<&[u8]>,
    ) -> Result<String, String> {
        self.run_with(args, extra_env, stdin, false)
    }

    /// [`run`](Self::run) for plumbing that starts no program of its own,
    /// without a console (see [`crate::git::detach_console`]).
    fn run_plumbing(
        &self,
        args: &[&str],
        extra_env: &[(&str, &std::ffi::OsStr)],
        stdin: Option<&[u8]>,
    ) -> Result<String, String> {
        self.run_with(args, extra_env, stdin, true)
    }

    fn run_with(
        &self,
        args: &[&str],
        extra_env: &[(&str, &std::ffi::OsStr)],
        stdin: Option<&[u8]>,
        plumbing: bool,
    ) -> Result<String, String> {
        let mut command: Command = self.git.command(&self.paths.workdir);
        if plumbing {
            crate::git::detach_console(&mut command);
        }
        command
            .args(GLOBAL_ARGS)
            .args(args)
            .envs(self.env.iter().map(|(key, value)| (key, value)))
            .envs(extra_env.iter().copied())
            .stdin(if stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command
            .spawn()
            .map_err(|error| format!("start git: {error}"))?;
        // stdin is written on its own thread while `wait_with_output` drains
        // stdout and stderr: git may write a lot (`GIT_TRACE`, a large
        // index's errors) before it reads all of stdin, and a full pipe on
        // each side would block both forever. Dropping the pipe at the end
        // closes git's stdin. A write that fails means git saw only part of
        // the input, so the run fails even when git exits 0.
        let (output, written) = std::thread::scope(|scope| {
            let writer = match (child.stdin.take(), stdin) {
                (Some(mut pipe), Some(bytes)) => {
                    Some(scope.spawn(move || pipe.write_all(bytes).and_then(|()| pipe.flush())))
                }
                _ => None,
            };
            let output = child.wait_with_output();
            let written = writer.map_or(Ok(()), |writer| {
                writer
                    .join()
                    .unwrap_or_else(|_| Err(std::io::Error::other("stdin writer panicked")))
            });
            (output, written)
        });
        let output = output.map_err(|error| format!("wait for git: {error}"))?;
        if output.status.success() {
            if let Err(error) = written {
                return Err(format!(
                    "git {}: did not read all of its input: {error}",
                    args.join(" ")
                ));
            }
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            Err(format!(
                "git {}: {}",
                args.join(" "),
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    }
}

/// The id `hash-object` printed, if it is the id of `bytes`.
fn checked_blob(found: &str, bytes: &[u8], hash: gix::hash::Kind) -> Result<String, String> {
    let want = crate::staging::blob_id(hash, bytes)?;
    if found.trim() == want.as_hex() {
        Ok(want.to_string())
    } else {
        Err(format!(
            "git saved {:?} for {} bytes whose id is {want}",
            found.trim(),
            bytes.len()
        ))
    }
}

fn shared_index_name(bytes: &[u8], hash: gix::hash::Kind) -> Result<Option<String>, String> {
    if bytes.is_empty() {
        return Ok(None);
    }
    let timestamp = gix::index::State::new(hash).timestamp();
    let (index, _) = gix::index::State::from_bytes(bytes, timestamp, hash, Default::default())
        .map_err(|error| format!("decode saved index: {error}"))?;
    Ok(index
        .link()
        .filter(|link| !link.shared_index_checksum.is_null())
        .map(|link| format!("sharedindex.{}", link.shared_index_checksum)))
}

fn index_timestamp(bytes: &[u8]) -> Result<SystemTime, String> {
    let nanos = i128::from_le_bytes(bytes.try_into().map_err(|_| "invalid index timestamp")?);
    let distance = nanos.unsigned_abs();
    let seconds =
        u64::try_from(distance / 1_000_000_000).map_err(|_| "index timestamp overflow")?;
    let duration = Duration::new(seconds, (distance % 1_000_000_000) as u32);
    let time = if nanos < 0 {
        UNIX_EPOCH.checked_sub(duration)
    } else {
        UNIX_EPOCH.checked_add(duration)
    };
    time.ok_or_else(|| "index timestamp outside the supported range".into())
}

fn failed(class: ErrorClass, details: String) -> OpOutcome {
    OpOutcome::Failed(Failure { class, details })
}

/// What is left of the undo points kept from an earlier run (task 22).
#[derive(Debug, PartialEq, Eq)]
pub struct Reconciled {
    /// The points whose saved trees (and stash or discard copies) are still
    /// in the repository, in their old order.
    pub kept: Vec<invoke_core::UndoEntry>,
    /// Ops that have refs under `refs/invoke-git/undo/` but no kept point:
    /// to be pruned.
    pub orphans: Vec<OpId>,
}

/// The op a ref under `refs/invoke-git/undo/` belongs to: `12`, `12-stash`,
/// `12-discard` and `12-discard-after` are all op 12.
pub fn op_of_ref(name: &str) -> Option<u64> {
    let rest = name.strip_prefix("refs/invoke-git/undo/")?;
    let digits = rest.split('-').next()?;
    let op: u64 = digits.parse().ok()?;
    // Only the spellings this app writes: no sign, no leading zero.
    (op.to_string() == digits).then_some(op)
}

/// Checks the points kept from an earlier run against the refs now in the
/// repository: a point whose saved tree is gone cannot be undone and is left
/// out; refs of ops that are not kept (a point that fell off the stack, a
/// crash between a snapshot and its record) are reported for pruning.
pub fn reconcile(
    paths: &RepoPaths,
    entries: Vec<invoke_core::UndoEntry>,
) -> Result<Reconciled, String> {
    let repo = precondition::open(paths)?;
    let platform = repo
        .references()
        .map_err(|error| format!("read refs: {error}"))?;
    let found = platform
        .prefixed("refs/invoke-git/undo/")
        .map_err(|error| format!("read refs: {error}"))?;
    let mut names = std::collections::BTreeSet::new();
    for reference in found {
        let reference = reference.map_err(|error| format!("read ref: {error}"))?;
        names.insert(reference.name().as_bstr().to_string());
    }
    let has = |name: String| names.contains(&name);
    let kept: Vec<invoke_core::UndoEntry> = entries
        .into_iter()
        .filter(|entry| {
            let op = entry.point.op;
            has(undo_ref(op))
                && match &entry.point.reverse {
                    Reversal::StashStore(_) | Reversal::StashKept(_) => has(stash_keep_ref(op)),
                    Reversal::Discard { .. } => has(discard_ref(op)) && has(discard_after_ref(op)),
                    Reversal::Refs | Reversal::Never(_) => true,
                }
        })
        .collect();
    let live: std::collections::BTreeSet<u64> = kept.iter().map(|entry| entry.point.op.0).collect();
    let mut orphans: Vec<OpId> = names
        .iter()
        .filter_map(|name| op_of_ref(name))
        .filter(|op| !live.contains(op))
        .collect::<std::collections::BTreeSet<u64>>()
        .into_iter()
        .map(OpId)
        .collect();
    orphans.sort();
    Ok(Reconciled { kept, orphans })
}

#[cfg(test)]
mod reconcile_tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn a_ref_belongs_to_the_op_in_its_name() {
        for (name, op) in [
            ("refs/invoke-git/undo/12", Some(12)),
            ("refs/invoke-git/undo/12-stash", Some(12)),
            ("refs/invoke-git/undo/12-discard-after", Some(12)),
            ("refs/invoke-git/undo/0", Some(0)),
            ("refs/invoke-git/undo/012", None),
            ("refs/invoke-git/undo/x", None),
            ("refs/invoke-git/undo/", None),
            ("refs/heads/12", None),
            ("refs/invoke-git/undo/-5", None),
        ] {
            assert_eq!(op_of_ref(name), op, "{name}");
        }
    }

    proptest! {
        #[test]
        fn the_op_of_a_ref_we_write_is_found(op in any::<u64>()) {
            for name in [
                undo_ref(OpId(op)),
                stash_keep_ref(OpId(op)),
                discard_ref(OpId(op)),
                discard_after_ref(OpId(op)),
            ] {
                prop_assert_eq!(op_of_ref(&name), Some(op));
            }
        }
    }
}

#[cfg(test)]
mod run_tests {
    use super::*;

    /// Cross review: git may write a lot to stderr (`GIT_TRACE`, hooks)
    /// before it reads stdin. Writing all of stdin first would then block
    /// both sides forever.
    #[test]
    fn big_stdin_and_chatty_stderr_do_not_deadlock() {
        let dir = std::env::temp_dir().join(format!(
            "invoke-git-undo-run-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let global = dir.join("gitconfig");
        fs::write(&global, "").unwrap();
        let runner = UndoRunner::new(
            Git::detect("git").unwrap(),
            RepoPaths {
                git_dir: dir.join(".git"),
                workdir: dir.clone(),
            },
        )
        .with_env([
            (OsString::from("GIT_CONFIG_NOSYSTEM"), OsString::from("1")),
            (OsString::from("GIT_CONFIG_GLOBAL"), global.into_os_string()),
        ]);
        let size = 4 << 20;
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let alias = "!i=0; while [ $i -lt 4000 ]; do \
                 echo 0123456789012345678901234567890123456789012345678901234567890 >&2; \
                 i=$((i+1)); done; wc -c";
            let env: [(&str, &std::ffi::OsStr); 3] = [
                ("GIT_CONFIG_COUNT", "1".as_ref()),
                ("GIT_CONFIG_KEY_0", "alias.noisy".as_ref()),
                ("GIT_CONFIG_VALUE_0", alias.as_ref()),
            ];
            let _ = send.send(runner.run(&["noisy"], &env, Some(&vec![b'x'; size])));
        });
        let result = receive
            .recv_timeout(Duration::from_secs(60))
            .expect("the runner and git deadlocked");
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(result.unwrap().trim(), size.to_string());
    }

    /// Re-check: when git stops reading stdin and still exits 0, what it
    /// saw is a prefix of the input. That must fail, never pass as saved.
    #[test]
    fn stdin_that_git_did_not_take_whole_fails_the_run() {
        let dir = std::env::temp_dir().join(format!(
            "invoke-git-undo-stdin-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let global = dir.join("gitconfig");
        fs::write(&global, "").unwrap();
        let runner = UndoRunner::new(
            Git::detect("git").unwrap(),
            RepoPaths {
                git_dir: dir.join(".git"),
                workdir: dir.clone(),
            },
        )
        .with_env([
            (OsString::from("GIT_CONFIG_NOSYSTEM"), OsString::from("1")),
            (OsString::from("GIT_CONFIG_GLOBAL"), global.into_os_string()),
        ]);
        let env: [(&str, &std::ffi::OsStr); 3] = [
            ("GIT_CONFIG_COUNT", "1".as_ref()),
            ("GIT_CONFIG_KEY_0", "alias.quits".as_ref()),
            ("GIT_CONFIG_VALUE_0", "!true".as_ref()),
        ];
        let result = runner.run(&["quits"], &env, Some(&vec![b'x'; 4 << 20]));
        let _ = fs::remove_dir_all(&dir);
        assert!(result.is_err(), "{result:?}");
    }

    /// Re-check: the id git reports for a saved blob must be the id of the
    /// bytes handed to it.
    #[test]
    fn a_blob_id_that_is_not_the_inputs_is_refused() {
        let hash = gix::hash::Kind::Sha1;
        let id = crate::staging::blob_id(hash, b"whole").unwrap();
        assert_eq!(
            checked_blob(&format!("{id}\n"), b"whole", hash),
            Ok(id.to_string())
        );
        let prefix = crate::staging::blob_id(hash, b"who").unwrap();
        assert!(checked_blob(&format!("{prefix}\n"), b"whole", hash).is_err());
        assert!(checked_blob("", b"whole", hash).is_err());
    }
}
