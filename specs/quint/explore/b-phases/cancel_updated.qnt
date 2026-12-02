// Coverage record (docs/spec/verification.md, "Coverage records"):
// covers: crates/core/src/step.rs (cancel, Event::OpCancelRequested,
//   Event::OpFinished, finish_undo),
//   crates/shell/src/runner.rs (GitRunner::cancel, Control::cancel,
//   Job::run_one outcome `done.killed && !done.success`, run_child, wait),
//   crates/shell/src/tree.rs (ProcessTree::terminate, ProcessTree::kill),
//   crates/shell/src/read.rs (read_state: `lock` is only index.lock, and
//   only Free or HeldByOther),
//   crates/shell/src/git.rs (invocation: GitArgs::Commit, GitArgs::Pull
//   with PullMode::Merge)
// sync: unconfirmed (written against 2c212fa)
//
// Exploratory update of Model 3 (specs/quint/cancel.qnt), area B of F1.
// Model 3 is not edited; this file is what Model 3 becomes when it is
// rewritten from the code. Differences with Model 3:
//   * A cancel is three steps in the code, not one: the core marks the op
//     Cancelling and emits CancelOp (step.rs cancel); GitRunner::cancel sets
//     the flag; the wait loop notices the flag between two polls (20 ms) and
//     sends SIGTERM to the group (Unix) or terminates the job (Windows).
//     Git keeps running until the signal: `lockRef`/`publish` stay enabled
//     after the user's cancel, exactly as the F1 handoff note saw.
//   * There is no `cleanUp` by the app: on Unix git's own signal handler
//     removes its lock files; on Windows the job is killed hard and the
//     locks stay. The shell never reports `LockState::HeldByUs`
//     (read.rs read_state), so a leftover index.lock shows as HeldByOther and
//     a leftover ref lock is not shown at all.
//   * The outcome is decided by the shell (`killed && !success` is
//     Cancelled) and the core drops the undo point of any op that did not
//     succeed (finish_undo).
//   * Two git programs: `git commit` (pre-commit hook, objects, ref lock,
//     publish, post-commit hook) and a fast-forward `git pull --no-rebase
//     --ff` (fetch, worktree + index under index.lock, index publish, ref
//     lock, ref publish), both cancellable in the core.
// The wait loop step "try_wait returned None" and the step "cancel flag
// checked" are separate, as in runner.rs wait().
module cancel_updated {
  type Kind = Commit | PullMerge
  type Platform = Unix | Windows
  type CorePhase = CRunning | CCancelling | CEnded
  type Outcome = ONone | OSucceeded | OFailed | OCancelled
  type Undo = UTaken | UKept | UPruned

  var kind: Kind
  var platform: Platform
  // git's program counter (see gitStep) and whether the process tree lives.
  var pc: int
  var alive: bool
  var exitOk: bool
  var ownFailure: bool      // git (or its hook) failed by itself
  // shell
  var cancelCmd: bool       // Command::CancelOp sent by the core
  var cancelFlag: bool      // Control.cancelled
  var termSent: bool        // wait(): terminated_at.is_some()
  var polled: bool          // wait(): try_wait returned None, cancel not yet checked
  // core
  var core: CorePhase
  var outcome: Outcome
  var undo: Undo
  // disk: 0 old value, 1 new value
  var ref: int
  var index: int
  var worktree: int
  var refLock: bool
  var indexLock: bool
  // ghost: git steps taken after the user's cancel reached the core
  var stepsAfterCancel: int

  action init = all {
    nondet k = Set(Commit, PullMerge).oneOf()
    nondet p = Set(Unix, Windows).oneOf()
    all { kind' = k, platform' = p },
    pc' = 0, alive' = true, exitOk' = false, ownFailure' = false,
    cancelCmd' = false, cancelFlag' = false, termSent' = false, polled' = false,
    core' = CRunning, outcome' = ONone,
    // app/src/session.rs: the undo snapshot is taken before the run starts.
    undo' = UTaken,
    ref' = 0, index' = 0, worktree' = 0, refLock' = false, indexLock' = false,
    stepsAfterCancel' = 0,
  }

  pure def last(k: Kind): int = if (k == Commit) 5 else 6

  // One atomic step of git. Commit: 0 pre-commit hook, 1 objects written,
  // 2 ref locked, 3 lock renamed over the ref, 4 post-commit hook, 5 exit 0.
  // Pull (fast-forward): 0 fetch, 1 tracking ref updated, 2 index.lock
  // taken and worktree files rewritten (unpack_trees), 3 index.lock renamed
  // over the index, 4 ref locked, 5 ref published, 6 exit 0.
  action gitStep = all {
    alive, not(termSent), pc < last(kind),
    val n = pc + 1
    all {
      pc' = n,
      alive' = n < last(kind),
      exitOk' = n == last(kind),
      ref' = if ((kind == Commit and n == 3) or (kind == PullMerge and n == 5)) 1 else ref,
      refLock' = if ((kind == Commit and n == 2) or (kind == PullMerge and n == 4)) true
                 else if ((kind == Commit and n == 3) or (kind == PullMerge and n == 5)) false
                 else refLock,
      index' = if (kind == PullMerge and n == 3) 1 else index,
      worktree' = if (kind == PullMerge and n == 2) 1 else worktree,
      indexLock' = if (kind == PullMerge and n == 2) true
                   else if (kind == PullMerge and n == 3) false
                   else indexLock,
    },
    stepsAfterCancel' = if (core != CRunning) stepsAfterCancel + 1 else stepsAfterCancel,
    ownFailure' = ownFailure,
    kind' = kind, platform' = platform,
    cancelCmd' = cancelCmd, cancelFlag' = cancelFlag, termSent' = termSent, polled' = polled,
    core' = core, outcome' = outcome, undo' = undo,
  }

  // The hook (pre-commit) or the fetch fails on its own: nothing written.
  action gitFails = all {
    alive, not(termSent), pc == 0,
    alive' = false, exitOk' = false, ownFailure' = true,
    pc' = pc, ref' = ref, index' = index, worktree' = worktree,
    refLock' = refLock, indexLock' = indexLock,
    stepsAfterCancel' = stepsAfterCancel,
    kind' = kind, platform' = platform,
    cancelCmd' = cancelCmd, cancelFlag' = cancelFlag, termSent' = termSent, polled' = polled,
    core' = core, outcome' = outcome, undo' = undo,
  }

  // The signal reaches the tree. Unix SIGTERM: git's tempfile handler
  // removes its lock files before dying. Windows TerminateJobObject: no
  // handler runs, the locks stay.
  action gitDies = all {
    alive, termSent,
    alive' = false, exitOk' = false,
    refLock' = if (platform == Unix) false else refLock,
    indexLock' = if (platform == Unix) false else indexLock,
    pc' = pc, ref' = ref, index' = index, worktree' = worktree,
    ownFailure' = ownFailure, stepsAfterCancel' = stepsAfterCancel,
    kind' = kind, platform' = platform,
    cancelCmd' = cancelCmd, cancelFlag' = cancelFlag, termSent' = termSent, polled' = polled,
    core' = core, outcome' = outcome, undo' = undo,
  }

  // step.rs cancel (Event::OpCancelRequested): Commit and Pull are not in
  // the never-killed list, so the op becomes Cancelling and CancelOp is sent.
  action userCancel = all {
    core == CRunning,
    core' = CCancelling, cancelCmd' = true,
    kind' = kind, platform' = platform, pc' = pc, alive' = alive, exitOk' = exitOk,
    ownFailure' = ownFailure, cancelFlag' = cancelFlag, termSent' = termSent, polled' = polled,
    outcome' = outcome, undo' = undo, ref' = ref, index' = index, worktree' = worktree,
    refLock' = refLock, indexLock' = indexLock, stepsAfterCancel' = stepsAfterCancel,
  }

  // runner.rs GitRunner::cancel -> Control::cancel (defer_cancellation is
  // false: neither is a sequencer).
  action shellCancel = all {
    cancelCmd, not(cancelFlag), outcome == ONone,
    cancelFlag' = true,
    kind' = kind, platform' = platform, pc' = pc, alive' = alive, exitOk' = exitOk,
    ownFailure' = ownFailure, cancelCmd' = cancelCmd, termSent' = termSent, polled' = polled,
    core' = core, outcome' = outcome, undo' = undo, ref' = ref, index' = index,
    worktree' = worktree, refLock' = refLock, indexLock' = indexLock,
    stepsAfterCancel' = stepsAfterCancel,
  }

  // runner.rs wait(), first half: try_wait. Exited: the loop returns
  // (success, terminated_at.is_some()) and run_one turns it into the
  // outcome; the job thread then sends OpFinished, and the core runs
  // finish_undo (one step here: nothing else touches this op in between).
  action shellTryWait = all {
    outcome == ONone, not(polled),
    if (alive) all {
      polled' = true,
      outcome' = outcome, undo' = undo, core' = core,
    } else all {
      polled' = false,
      val o = if (termSent and not(exitOk)) OCancelled
              else if (exitOk) OSucceeded else OFailed
      all {
        outcome' = o,
        // step.rs finish_undo: Taken + success -> Settling (kept); anything
        // else drops the point.
        undo' = if (o == OSucceeded) UKept else UPruned,
        core' = CEnded,
      },
    },
    kind' = kind, platform' = platform, pc' = pc, alive' = alive, exitOk' = exitOk,
    ownFailure' = ownFailure, cancelCmd' = cancelCmd, cancelFlag' = cancelFlag,
    termSent' = termSent, ref' = ref, index' = index, worktree' = worktree,
    refLock' = refLock, indexLock' = indexLock, stepsAfterCancel' = stepsAfterCancel,
  }

  // runner.rs wait(), second half: `None if control.is_cancelled()` sends
  // terminate to the group (whether or not git exited since try_wait).
  action shellCheckCancel = all {
    polled,
    polled' = false,
    termSent' = (termSent or cancelFlag),
    kind' = kind, platform' = platform, pc' = pc, alive' = alive, exitOk' = exitOk,
    ownFailure' = ownFailure, cancelCmd' = cancelCmd, cancelFlag' = cancelFlag,
    core' = core, outcome' = outcome, undo' = undo, ref' = ref, index' = index,
    worktree' = worktree, refLock' = refLock, indexLock' = indexLock,
    stepsAfterCancel' = stepsAfterCancel,
  }

  // The op has ended and the app stays idle (no further action of this op
  // exists in the code): an explicit stutter so `quint verify` does not
  // report the end as a deadlock.
  action ended = all {
    core == CEnded,
    kind' = kind, platform' = platform, pc' = pc, alive' = alive, exitOk' = exitOk,
    ownFailure' = ownFailure, cancelCmd' = cancelCmd, cancelFlag' = cancelFlag,
    termSent' = termSent, polled' = polled, core' = core, outcome' = outcome, undo' = undo,
    ref' = ref, index' = index, worktree' = worktree, refLock' = refLock,
    indexLock' = indexLock, stepsAfterCancel' = stepsAfterCancel,
  }

  action step = any {
    gitStep, gitFails, gitDies, userCancel, shellCancel, shellTryWait, shellCheckCancel, ended,
  }

  // ---------------------------------------------------------------- invariants
  val unchanged = ref == 0 and index == 0 and worktree == 0
  val complete = if (kind == Commit) ref == 1 else (ref == 1 and index == 1 and worktree == 1)

  // Law 13: once the op has ended, the repo is unchanged or the whole write
  // is there (a fast-forward has no resumable state of git's own).
  val law13NeverHalfWritten = core == CEnded implies (unchanged or complete)

  // Law 13, strict reading: an op reported as Cancelled left the repo
  // unchanged (Model 3 also accepted "Published").
  val law13CancelledMeansUnchanged = outcome == OCancelled implies unchanged

  // Law 8: when an op of ours changed the repo, its undo point is kept.
  val law8ChangedKeepsUndo = (core == CEnded and not(unchanged)) implies undo == UKept

  // Model 3's leftoverLockIsOurs, rewritten for the code: once the op has
  // ended no lock of the killed git is left (nothing in the app removes one).
  val noLeftoverLock = core == CEnded implies not(refLock or indexLock)

  // No git (or hook) of the op runs after the outcome is reported.
  val nothingRunsAfterOutcome = outcome != ONone implies not(alive)

  // Model 3's comment: nothing of the write runs after the user's cancel.
  val noGitStepAfterCancel = stepsAfterCancel == 0

  // A failure of git's own is not reported as a cancel.
  val ownFailureNotMasked = outcome == OCancelled implies not(ownFailure)

  // Model 3's three invariants, on this model.
  val m3NeverHalfWritten = core == CEnded implies (ref == 0 or ref == 1)
  val m3CancelledMeansUnchangedOrPublished =
    outcome == OCancelled implies (ref == 1 or ref == 0)

  // Witness queries (not invariants of intent): their counterexamples are
  // the exact traces replayed on the real code (FINDINGS.md B-C1, B-C2).
  val witnessUnixPullRefLocked =
    not(kind == PullMerge and platform == Unix and core == CEnded and pc == 4 and index == 1 and ref == 0)
  val witnessCommitPublishedThenCancelled =
    not(kind == Commit and platform == Unix and outcome == OCancelled and ref == 1)

  val allInvariants = law13NeverHalfWritten and law13CancelledMeansUnchanged
    and law8ChangedKeepsUndo and noLeftoverLock and nothingRunsAfterOutcome
    and noGitStepAfterCancel and ownFailureNotMasked
}
