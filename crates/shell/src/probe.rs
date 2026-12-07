//! Opt-in, read-only observation probe for F5 trace validation
//! (`docs/DECISIONS.md`, 2026-12-07).
//!
//! Compiled only under the `trace-probe` Cargo feature (off by default, never
//! enabled by `crates/app`). [`emit`] returns `()` and sends through a
//! non-blocking `mpsc::Sender`, so it carries zero business logic (Rule 2) and
//! cannot alter control flow or decisions.

use std::cell::RefCell;
use std::sync::mpsc::Sender;

use invoke_core::OpOutcome;

/// Which shell helper spawned a git child process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunTag {
    /// `GitRunner::run_one_on` (`RunGit`).
    GitRunner,
    /// `StagingRunner::write_paths` (whole-file stage/unstage on private index).
    StagingPaths,
    /// `StagingRunner::write_patch` (`git apply --cached --check`).
    StagingPatchCheck,
    /// `StagingRunner::write_patch` (`git apply --cached`).
    StagingPatchApply,
    /// `DiscardRunner::discard_path` (checkout tracked file to scratch).
    DiscardCheckout,
    /// `DiscardRunner::apply_outcome` (`git apply --check`).
    DiscardPatchCheck,
    /// `DiscardRunner::apply_outcome` (`git apply`).
    DiscardPatchApply,
    /// `UndoRunner::replay` (`git switch` / `update-ref` / `read-tree`).
    UndoReplay,
    /// `GitRunner` preflight / auxiliary probes (worktree status, lfs version, PR switch).
    Preflight,
    /// `CloneRunner`.
    Clone,
}

/// One observable IO sub-step inside `crates/shell`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShellStep {
    ReadHeadIndex,
    ReadLock {
        locked: bool,
    },
    UndoSnapStart,
    UndoSnapDone {
        ok: bool,
    },
    CheckLock {
        free: bool,
    },
    CheckValues {
        ok: bool,
    },
    CheckRefs {
        ok: bool,
    },
    CheckStash {
        ok: bool,
    },
    RebaseCheck {
        ok: bool,
    },
    SequencerRecheck {
        ok: bool,
    },
    LockAcquire {
        ok: bool,
    },
    LockVerify {
        ok: bool,
    },
    GitSpawned {
        tag: RunTag,
    },
    GitExited {
        tag: RunTag,
        success: bool,
        killed: bool,
    },
    CancelFlagSet,
    CancelPoll {
        cancel_flag: bool,
    },
    CancelSignalled,
    LockInstall {
        ok: bool,
    },
    WorktreeInstall {
        ok: bool,
    },
    LockReleased,
    ShellOutcome {
        outcome: OpOutcome,
    },
    RemoveLockDone,
}

thread_local! {
    static SINK: RefCell<Option<Sender<ShellStep>>> = const { RefCell::new(None) };
}

/// Restores the previous thread-local probe sink when dropped.
pub struct ProbeGuard {
    prev: Option<Sender<ShellStep>>,
}

impl Drop for ProbeGuard {
    fn drop(&mut self) {
        SINK.with(|slot| {
            *slot.borrow_mut() = self.prev.take();
        });
    }
}

/// Installs `sender` as the thread-local probe sink for the lifetime of the
/// returned guard.
pub fn install(sender: Sender<ShellStep>) -> ProbeGuard {
    let prev = SINK.with(|slot| slot.borrow_mut().replace(sender));
    ProbeGuard { prev }
}

/// Installs `sender` if `Some`, returning an RAII guard that restores the
/// previous sink on drop.
pub(crate) fn install_opt(sender: Option<Sender<ShellStep>>) -> ProbeGuard {
    let prev = SINK.with(|slot| std::mem::replace(&mut *slot.borrow_mut(), sender));
    ProbeGuard { prev }
}

/// Clones the current thread's probe sender, if any, so a spawned worker
/// thread can report steps into the same sequence stream.
pub(crate) fn current() -> Option<Sender<ShellStep>> {
    SINK.with(|slot| slot.borrow().clone())
}

/// Reports one shell IO sub-step. Always returns `()`; never blocks or panics.
pub(crate) fn emit(step: ShellStep) {
    SINK.with(|slot| {
        if let Some(sender) = slot.borrow().as_ref() {
            let _ = sender.send(step);
        }
    });
}
