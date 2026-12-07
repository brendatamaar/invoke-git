//! Opt-in, read-only observation probe for F5 trace validation
//! (`docs/DECISIONS.md`, 2026-12-07).
//!
//! Compiled only under the `trace-probe` Cargo feature (off by default, never
//! enabled by `crates/app`). [`emit`] returns `()` and sends through a
//! non-blocking `mpsc::Sender`, so it carries zero business logic (Rule 2) and
//! cannot alter control flow or decisions.
//!
//! F6 adds an opt-in [`StepHook`] run after each step (see its contract).

use std::cell::{Cell, RefCell};
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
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

/// F6 (`docs/DECISIONS.md` 2026-12-07, Q1): an opt-in callback run right
/// after each [`ShellStep`] is reported, so a replay can inject an outside
/// process's action at an exact point *inside* a shell operation (for example
/// between `CheckValues` and `LockAcquire`).
///
/// Contract for hook authors (the shell cannot enforce these):
/// - The hook returns `()`; it cannot change a decision, an error or control
///   flow in the shell (Rule 2).
/// - It must never block waiting on a git worker thread on
///   [`ShellStep::CancelFlagSet`]: that step is emitted while
///   `GitRunner::cancel` holds the runner's `ops` mutex, which the worker
///   needs to finish.
/// - On a worker thread it must not touch the app or call `core::step`; it
///   only performs outside filesystem/git mutations or non-blocking signals.
pub type StepHook = Arc<dyn Fn(&ShellStep) + Send + Sync>;

/// The thread-local observation sink: where steps are sent, and the hook run
/// after each one.
#[derive(Default)]
struct Sink {
    sender: Option<Sender<ShellStep>>,
    hook: Option<StepHook>,
}

thread_local! {
    static SINK: RefCell<Sink> = RefCell::new(Sink::default());
    /// Set while this thread runs the [`StepHook`]: steps emitted by shell
    /// helpers the hook itself calls (e.g. `remove_index_lock`) are still
    /// sent, but never re-enter the hook.
    static IN_HOOK: Cell<bool> = const { Cell::new(false) };
}

/// Restores the previous thread-local probe sink when dropped.
pub struct ProbeGuard {
    prev: Option<Sink>,
}

impl Drop for ProbeGuard {
    fn drop(&mut self) {
        if let Some(prev) = self.prev.take() {
            SINK.with(|slot| {
                *slot.borrow_mut() = prev;
            });
        }
    }
}

/// Installs `sender` as the thread-local probe sink for the lifetime of the
/// returned guard. Any installed [`StepHook`] is kept.
pub fn install(sender: Sender<ShellStep>) -> ProbeGuard {
    install_opt(Some(sender))
}

/// Installs `sender` (or none) as the thread-local probe sender, keeping any
/// installed [`StepHook`], and returns an RAII guard that restores the
/// previous sink on drop.
pub fn install_opt(sender: Option<Sender<ShellStep>>) -> ProbeGuard {
    let hook = SINK.with(|slot| slot.borrow().hook.clone());
    install_with_hook(sender, hook)
}

/// Installs both the probe `sender` and the step `hook` for this thread for
/// the lifetime of the returned guard; the previous sink is restored on drop.
pub fn install_with_hook(sender: Option<Sender<ShellStep>>, hook: Option<StepHook>) -> ProbeGuard {
    let prev = SINK.with(|slot| std::mem::replace(&mut *slot.borrow_mut(), Sink { sender, hook }));
    ProbeGuard { prev: Some(prev) }
}

/// Clones the current thread's probe sender and step hook, if any, so a
/// spawned worker thread can report steps into the same sequence stream and
/// run the same hook.
pub(crate) fn current() -> (Option<Sender<ShellStep>>, Option<StepHook>) {
    SINK.with(|slot| {
        let sink = slot.borrow();
        (sink.sender.clone(), sink.hook.clone())
    })
}

/// Resets [`IN_HOOK`] even if the hook panics.
struct InHookReset;

impl Drop for InHookReset {
    fn drop(&mut self) {
        IN_HOOK.with(|flag| flag.set(false));
    }
}

/// Reports one shell IO sub-step, then runs the installed [`StepHook`] (if
/// any, and not already inside it on this thread). Always returns `()`; never
/// blocks on its own and never panics: the hook is cloned out of the
/// `RefCell` borrow before it runs, and a panicking hook is contained.
pub(crate) fn emit(step: ShellStep) {
    let hook = SINK.with(|slot| {
        let sink = slot.borrow();
        if let Some(sender) = sink.sender.as_ref() {
            let _ = sender.send(step.clone());
        }
        sink.hook.clone()
    });
    let Some(hook) = hook else {
        return;
    };
    if IN_HOOK.with(|flag| flag.replace(true)) {
        return;
    }
    let _reset = InHookReset;
    let _ = std::panic::catch_unwind(AssertUnwindSafe(|| hook(&step)));
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::mpsc;

    use super::*;

    fn recording_hook() -> (StepHook, Arc<Mutex<Vec<ShellStep>>>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        let hook: StepHook = Arc::new(move |step: &ShellStep| {
            log.lock().unwrap().push(step.clone());
        });
        (hook, seen)
    }

    #[test]
    fn emit_without_sink_is_a_no_op() {
        emit(ShellStep::ReadHeadIndex);
    }

    #[test]
    fn hook_runs_after_each_step_is_sent() {
        let (tx, rx) = mpsc::channel();
        let (hook, seen) = recording_hook();
        {
            let _guard = install_with_hook(Some(tx), Some(hook));
            emit(ShellStep::ReadHeadIndex);
            emit(ShellStep::ReadLock { locked: false });
        }
        let sent: Vec<_> = rx.try_iter().collect();
        let expected = vec![
            ShellStep::ReadHeadIndex,
            ShellStep::ReadLock { locked: false },
        ];
        assert_eq!(sent, expected);
        assert_eq!(*seen.lock().unwrap(), expected);
    }

    #[test]
    fn hook_alone_runs_without_a_sender() {
        let (hook, seen) = recording_hook();
        let _guard = install_with_hook(None, Some(hook));
        emit(ShellStep::RemoveLockDone);
        assert_eq!(*seen.lock().unwrap(), vec![ShellStep::RemoveLockDone]);
    }

    #[test]
    fn hook_that_emits_is_not_reentered_and_does_not_panic() {
        let (tx, rx) = mpsc::channel();
        let calls = Arc::new(Mutex::new(0usize));
        let counter = Arc::clone(&calls);
        let hook: StepHook = Arc::new(move |_step: &ShellStep| {
            *counter.lock().unwrap() += 1;
            // A shell helper called from the hook emits too (e.g.
            // `remove_index_lock`); it must be sent but not re-enter the hook,
            // and must not hit a `RefCell` double borrow.
            emit(ShellStep::RemoveLockDone);
        });
        let _guard = install_with_hook(Some(tx), Some(hook));
        emit(ShellStep::ReadHeadIndex);
        emit(ShellStep::ReadLock { locked: true });
        assert_eq!(*calls.lock().unwrap(), 2, "hook ran once per outer step");
        let sent: Vec<_> = rx.try_iter().collect();
        assert_eq!(
            sent,
            vec![
                ShellStep::ReadHeadIndex,
                ShellStep::RemoveLockDone,
                ShellStep::ReadLock { locked: true },
                ShellStep::RemoveLockDone,
            ]
        );
    }

    #[test]
    fn hook_may_reinstall_the_sink_without_a_borrow_panic() {
        let hook: StepHook = Arc::new(|_step: &ShellStep| {
            let (tx, _rx) = mpsc::channel();
            let _inner = install(tx);
        });
        let _guard = install_with_hook(None, Some(hook));
        emit(ShellStep::LockReleased);
    }

    #[test]
    fn panicking_hook_is_contained_and_resets_the_guard() {
        let hook: StepHook = Arc::new(|_step: &ShellStep| panic!("planted hook panic"));
        let _guard = install_with_hook(None, Some(hook));
        emit(ShellStep::LockReleased);
        assert!(!IN_HOOK.with(Cell::get), "IN_HOOK reset after a panic");
        emit(ShellStep::LockReleased);
    }

    #[test]
    fn guard_restores_previous_sink_and_install_keeps_the_hook() {
        let (hook, seen) = recording_hook();
        let (outer_tx, outer_rx) = mpsc::channel();
        let _outer = install_with_hook(Some(outer_tx), Some(hook));
        {
            let (inner_tx, inner_rx) = mpsc::channel();
            let _inner = install(inner_tx);
            emit(ShellStep::CancelFlagSet);
            assert_eq!(inner_rx.try_iter().count(), 1);
        }
        emit(ShellStep::CancelSignalled);
        assert_eq!(
            outer_rx.try_iter().collect::<Vec<_>>(),
            vec![ShellStep::CancelSignalled]
        );
        assert_eq!(
            *seen.lock().unwrap(),
            vec![ShellStep::CancelFlagSet, ShellStep::CancelSignalled],
            "install() kept the outer hook"
        );
    }

    #[test]
    fn current_hands_sender_and_hook_to_a_worker_thread() {
        let (tx, rx) = mpsc::channel();
        let (hook, seen) = recording_hook();
        let _guard = install_with_hook(Some(tx), Some(hook));
        let (sender, hook) = current();
        std::thread::spawn(move || {
            let _worker = install_with_hook(sender, hook);
            emit(ShellStep::GitSpawned {
                tag: RunTag::GitRunner,
            });
        })
        .join()
        .unwrap();
        assert_eq!(rx.try_iter().count(), 1);
        assert_eq!(seen.lock().unwrap().len(), 1);
    }
}
