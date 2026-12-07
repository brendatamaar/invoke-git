// Coverage record (docs/spec/verification.md, "Coverage records"):
// covers:
//   crates/core/src/step.rs: cancel (:556, Event::OpCancelRequested),
//     step Event::OpFinished (:415, the finish_undo call), finish_undo (:782),
//     Event::OpProgress (:401, as coreOther);
//   crates/core/src/ops.rs: WriteRequest::may_kill (:178, proved in Bend R10),
//     WriteRequest::takes_undo_point (:238);
//   crates/shell/src/runner.rs: Control::cancel / is_cancelled (:64),
//     GitRunner::run (:135, defer_cancellation = !args.may_kill()),
//     GitRunner::cancel (:173), Job::execute and run_commit pre-spawn cancel
//     checks (:283, :591), run_one_on outcome (:703, R04/R11 `landed`),
//     Job::landed (:754), run_child (:854), wait (:894);
//   crates/shell/src/tree.rs: ProcessTree::terminate (:47; SIGTERM to the
//     group on Unix, TerminateJobObject on Windows);
//   crates/app/src/session.rs: Command::CancelOp -> GitRunner::cancel (:367).
// sync: unconfirmed
//
// Model 3 of docs/spec/verification.md: cancel. Rewritten in F5 from
// explore/b-phases/cancel_updated.qnt and the P16 code (main e5a0795).
//
// One `RunGit` operation, from the moment it starts running to the core's
// `OpFinished` (trace slices of docs/phases/F5-trace-validation.md §2 cut
// exactly there). Actors: the user (cancel), the core, the shell's job
// thread (spawn, wait loop, outcome), and git itself.
//
// The request is not named. Two facts about it come from `init`:
//   * `killable` = WriteRequest::may_kill() (Bend R10). R10 proves that a
//     killable request is one atomic git write (or network work before it),
//     so a killable op runs the one-publish program below; a non-killable op
//     may run the multi-publish program, and is never killed.
//   * `hasUndo` = the op took an undo point (`UndoSnapshotTaken` landed
//     before the run: UndoPending::Taken), else there is none (Idle).
//
// Steps, each one step of the code:
//   userCancel        step.rs cancel (Cancelling + CancelOp when killable)
//   shellCancel       GitRunner::cancel -> Control::cancel sets the flag
//   shellPoll         wait(): try_wait returned None (the process lives)
//   shellCheckCancel  wait(): `None if control.is_cancelled()` -> terminate
//   shellOutcome      the job thread computes OpOutcome (pre-spawn cancel
//                     check, or git exited: success / killed + landed())
//   coreOpFinished    step.rs Event::OpFinished -> finish_undo
//   coreOther         any other core event of the slice (OpProgress): no
//                     model variable changes
//   gitStep/gitFails/gitDies  git's own steps (unobserved by the app)
//
// The wait loop is polled every 20 ms; the trace keeps at most one poll per
// value of the cancel flag (F5 §2). An idle loop round (a cancel check that
// found no flag, then try_wait None again) changes no model variable once
// `loop == LCheck`, so `shellPoll` may repeat from LCheck and `shellOutcome`
// may follow LCheck directly, except when the flag was already set at the
// poll: then the very next check must signal (`flagAtPoll`).
//
// Invariants (laws 8 and 13; DECISIONS 2026-12-02 law 13 clarification):
//   * law13NeverHalfWritten: once the op ended, the repo is unchanged or the
//     whole write is there;
//   * law13CancelledMeansUnchanged: an op reported Cancelled left the repo
//     unchanged (a cancel that lost the race is reported Succeeded, R04);
//   * law8ChangedKeepsUndo: an op with an undo point that changed the repo
//     keeps its point;
//   * noLeftoverLock: once the op ended no lock of the killed git is left;
//   * nothingRunsAfterOutcome: no git runs after the outcome is computed.
// Q3 hybrid (DECISIONS 2026-12-07): `init` (used by CI) is Unix, where git's
// signal handler removes its own lock files. `initWindows` +
// `strict_windowsNoLeftoverLock` keep the Windows hard kill (B-C5, open):
//   quint run --init initWindows --invariant strict_windowsNoLeftoverLock cancel.qnt
// is expected to fail until B-C5 is decided.
//
// Not modelled: a credential prompt (OpPhase::AwaitingAuth, the `declined`
// path of a deferred cancel), the grace-period SIGKILL (same effect as the
// signal here), a disk that cannot be read in `landed` (answers true),
// several git runs in one op (each one is this program), and a rebase that
// is Running (finish_rebase instead of finish_undo; Model 4).
module cancel {
  type Platform = Unix | Windows
  type CorePhase = CRunning | CCancelling | CEnded
  type Outcome = ONone | OSucceeded | OFailed | OCancelled
  type Undo = UNone | UTaken | UKept | UPruned
  // Where the job thread's wait loop is: LPre before its first try_wait
  // (also before the spawn), LTryWait about to call try_wait, LCheck
  // between try_wait (None) and the cancel check.
  type Loop = LPre | LTryWait | LCheck

  var platform: Platform
  var killable: bool        // WriteRequest::may_kill (Bend R10)
  var hasUndo: bool         // UndoPending::Taken at the start of the run
  // git: program counter, process alive, exit status, own failure
  var pc: int
  var alive: bool
  var exitOk: bool
  var ownFailure: bool
  // shell
  var cancelCmd: bool       // Command::CancelOp sent by the core
  var cancelFlag: bool      // Control.cancelled
  var termSent: bool        // wait(): terminated_at.is_some()
  var loop: Loop
  var flagAtPoll: bool      // cancelFlag as the last try_wait None saw it
  var landed: bool          // the write was on disk when the outcome was computed
  // core
  var core: CorePhase
  var outcome: Outcome
  var undo: Undo
  // disk: 0 old value, 1 new value
  var ref: int
  var index: int
  var worktree: int
  var refLock: bool         // git's own <ref>.lock
  var indexLock: bool       // git's own index.lock

  // ---------------------------------------------------------------- init

  // CI and trace validation run on Linux.
  action init = {
    nondet k = Set(true, false).oneOf()
    nondet u = Set(true, false).oneOf()
    all {
      platform' = Unix, killable' = k, hasUndo' = u,
      pc' = 0, alive' = true, exitOk' = false, ownFailure' = false,
      cancelCmd' = false, cancelFlag' = false, termSent' = false,
      loop' = LPre, flagAtPoll' = false, landed' = false,
      core' = CRunning, outcome' = ONone,
      undo' = if (u) UTaken else UNone,
      ref' = 0, index' = 0, worktree' = 0, refLock' = false, indexLock' = false,
    }
  }

  // B-C5 (open): the Windows hard kill.
  action initWindows = {
    nondet k = Set(true, false).oneOf()
    nondet u = Set(true, false).oneOf()
    all {
      platform' = Windows, killable' = k, hasUndo' = u,
      pc' = 0, alive' = true, exitOk' = false, ownFailure' = false,
      cancelCmd' = false, cancelFlag' = false, termSent' = false,
      loop' = LPre, flagAtPoll' = false, landed' = false,
      core' = CRunning, outcome' = ONone,
      undo' = if (u) UTaken else UNone,
      ref' = 0, index' = 0, worktree' = 0, refLock' = false, indexLock' = false,
    }
  }

  // ---------------------------------------------------------------- git

  // The last step of the program: exit 0.
  pure def last(k: bool): int = if (k) 5 else 6

  // One atomic step of git.
  // Killable (one publish, Bend R10): 0 spawned (pre hook / network),
  //   1 objects written, 2 ref locked, 3 lock renamed over the ref,
  //   4 post hook, 5 exit 0.
  // Not killable (several publishes, e.g. a fast-forward pull): 0 spawned
  //   (network), 1 index.lock taken + worktree rewritten, 2 index published,
  //   3 ref locked, 4 ref published, 5 post work, 6 exit 0.
  action gitStep = all {
    alive, pc < last(killable),
    val n = pc + 1
    // Killable ops without an undo point (Fetch, SetUpstream) write no local
    // branch/index/worktree ref (runner.rs:791 landed() covers all local-write
    // killable ops: Commit, Push, CreateBranch, CreateTag, DeleteTag).
    val pubRef = if (killable) (hasUndo and n == 3) else n == 4
    val lockRef = if (killable) (hasUndo and n == 2) else n == 3
    all {
      pc' = n,
      alive' = n < last(killable),
      exitOk' = n == last(killable),
      ref' = if (pubRef) 1 else ref,
      refLock' = if (lockRef) true else if (pubRef) false else refLock,
      index' = if (not(killable) and n == 2) 1 else index,
      worktree' = if (not(killable) and n == 1) 1 else worktree,
      indexLock' = if (not(killable) and n == 1) true
                   else if (not(killable) and n == 2) false
                   else indexLock,
    },
    ownFailure' = ownFailure,
    platform' = platform, killable' = killable, hasUndo' = hasUndo,
    cancelCmd' = cancelCmd, cancelFlag' = cancelFlag, termSent' = termSent,
    loop' = loop, flagAtPoll' = flagAtPoll, landed' = landed,
    core' = core, outcome' = outcome, undo' = undo,
  }

  // git (a hook, the network, or a shell precondition before the spawn)
  // fails on its own before anything is written.
  action gitFails = all {
    alive, pc == 0,
    alive' = false, exitOk' = false, ownFailure' = true,
    pc' = pc, ref' = ref, index' = index, worktree' = worktree,
    refLock' = refLock, indexLock' = indexLock,
    platform' = platform, killable' = killable, hasUndo' = hasUndo,
    cancelCmd' = cancelCmd, cancelFlag' = cancelFlag, termSent' = termSent,
    loop' = loop, flagAtPoll' = flagAtPoll, landed' = landed,
    core' = core, outcome' = outcome, undo' = undo,
  }

  // The signal reaches the tree. Unix SIGTERM: git's tempfile handler
  // removes its lock files before dying. Windows TerminateJobObject: no
  // handler runs, the locks stay (B-C5).
  action gitDies = all {
    alive, termSent,
    alive' = false, exitOk' = false,
    refLock' = if (platform == Unix) false else refLock,
    indexLock' = if (platform == Unix) false else indexLock,
    pc' = pc, ref' = ref, index' = index, worktree' = worktree,
    ownFailure' = ownFailure,
    platform' = platform, killable' = killable, hasUndo' = hasUndo,
    cancelCmd' = cancelCmd, cancelFlag' = cancelFlag, termSent' = termSent,
    loop' = loop, flagAtPoll' = flagAtPoll, landed' = landed,
    core' = core, outcome' = outcome, undo' = undo,
  }

  // ---------------------------------------------------------------- core

  // step.rs cancel (Event::OpCancelRequested). A running op that may not be
  // killed is left alone (R10); a second cancel, or one after the op ended,
  // changes nothing.
  action userCancel = {
    val sends = core == CRunning and killable
    all {
      core' = if (sends) CCancelling else core,
      cancelCmd' = (cancelCmd or sends),
      platform' = platform, killable' = killable, hasUndo' = hasUndo,
      pc' = pc, alive' = alive, exitOk' = exitOk, ownFailure' = ownFailure,
      cancelFlag' = cancelFlag, termSent' = termSent,
      loop' = loop, flagAtPoll' = flagAtPoll, landed' = landed,
      outcome' = outcome, undo' = undo, ref' = ref, index' = index, worktree' = worktree,
      refLock' = refLock, indexLock' = indexLock,
    }
  }

  // step.rs Event::OpFinished: the op is no longer running; finish_undo
  // keeps a Taken point (Settling) only when the op succeeded, and prunes
  // it otherwise. No point: nothing to do.
  action coreOpFinished = all {
    outcome != ONone, core != CEnded,
    core' = CEnded,
    undo' = if (undo == UTaken) (if (outcome == OSucceeded) UKept else UPruned) else undo,
    platform' = platform, killable' = killable, hasUndo' = hasUndo,
    pc' = pc, alive' = alive, exitOk' = exitOk, ownFailure' = ownFailure,
    cancelCmd' = cancelCmd, cancelFlag' = cancelFlag, termSent' = termSent,
    loop' = loop, flagAtPoll' = flagAtPoll, landed' = landed,
    outcome' = outcome, ref' = ref, index' = index, worktree' = worktree,
    refLock' = refLock, indexLock' = indexLock,
  }

  // Any other core event in the slice (Event::OpProgress): nothing here changes.
  action coreOther = all {
    platform' = platform, killable' = killable, hasUndo' = hasUndo,
    pc' = pc, alive' = alive, exitOk' = exitOk, ownFailure' = ownFailure,
    cancelCmd' = cancelCmd, cancelFlag' = cancelFlag, termSent' = termSent,
    loop' = loop, flagAtPoll' = flagAtPoll, landed' = landed,
    core' = core, outcome' = outcome, undo' = undo,
    ref' = ref, index' = index, worktree' = worktree,
    refLock' = refLock, indexLock' = indexLock,
  }

  // ---------------------------------------------------------------- shell

  // GitRunner::cancel -> Control::cancel. A non-killable op is never sent
  // CancelOp (defer_cancellation = !may_kill only matters for a credential
  // prompt, not modelled). Once the job thread has returned the op is gone
  // from GitRunner::ops and the cancel is ignored.
  action shellCancel = all {
    cancelCmd, not(cancelFlag), core != CEnded,
    cancelFlag' = true,
    platform' = platform, killable' = killable, hasUndo' = hasUndo,
    pc' = pc, alive' = alive, exitOk' = exitOk, ownFailure' = ownFailure,
    cancelCmd' = cancelCmd, termSent' = termSent,
    loop' = loop, flagAtPoll' = flagAtPoll, landed' = landed,
    core' = core, outcome' = outcome, undo' = undo,
    ref' = ref, index' = index, worktree' = worktree,
    refLock' = refLock, indexLock' = indexLock,
  }

  // wait(): try_wait returned None. From LCheck this is an idle round (the
  // check found no flag): impossible when the flag was set at the last poll
  // and no signal was sent yet.
  action shellPoll = all {
    alive, outcome == ONone, not(termSent),
    loop == LPre or loop == LTryWait or (loop == LCheck and not(flagAtPoll)),
    loop' = LCheck, flagAtPoll' = cancelFlag,
    platform' = platform, killable' = killable, hasUndo' = hasUndo,
    pc' = pc, alive' = alive, exitOk' = exitOk, ownFailure' = ownFailure,
    cancelCmd' = cancelCmd, cancelFlag' = cancelFlag, termSent' = termSent,
    landed' = landed, core' = core, outcome' = outcome, undo' = undo,
    ref' = ref, index' = index, worktree' = worktree,
    refLock' = refLock, indexLock' = indexLock,
  }

  // wait(): `None if control.is_cancelled()` -> tree.terminate (also when git
  // exited since try_wait: terminating a dead tree is harmless).
  action shellCheckCancel = all {
    loop == LCheck, cancelFlag, not(termSent), outcome == ONone,
    termSent' = true, loop' = LTryWait,
    platform' = platform, killable' = killable, hasUndo' = hasUndo,
    pc' = pc, alive' = alive, exitOk' = exitOk, ownFailure' = ownFailure,
    cancelCmd' = cancelCmd, cancelFlag' = cancelFlag, flagAtPoll' = flagAtPoll,
    landed' = landed, core' = core, outcome' = outcome, undo' = undo,
    ref' = ref, index' = index, worktree' = worktree,
    refLock' = refLock, indexLock' = indexLock,
  }

  val unchanged = ref == 0 and index == 0 and worktree == 0

  // The job thread computes OpOutcome (the worker then sends OpFinished,
  // which the core takes later: coreOpFinished is its own step).
  //   * Pre-spawn (runner.rs :283, :591): the flag is set before git
  //     started (no poll yet, git did nothing): Cancelled.
  //   * git exited (try_wait Some): `!success && killed` -> landed() ?
  //     Succeeded : Cancelled (R04/R11); success -> Succeeded; else Failed.
  //     landed() sees the write of an op that has an undo point (Commit,
  //     Push, CreateBranch, CreateTag, DeleteTag; PushTag/DeleteRemoteTag
  //     write nothing local) and answers false for the others (`_ => false`).
  action shellOutcome = {
    val preSpawn = alive and loop == LPre and pc == 0 and cancelFlag
    val exited = not(alive) and
      (loop == LPre or loop == LTryWait or (loop == LCheck and (not(flagAtPoll) or termSent)))
    val sees = hasUndo and not(unchanged)
    val o = if (preSpawn) OCancelled
            else if (exitOk) OSucceeded
            else if (termSent) (if (sees) OSucceeded else OCancelled)
            else OFailed
    all {
      outcome == ONone, preSpawn or exited,
      outcome' = o,
      landed' = not(unchanged),
      alive' = false,
      platform' = platform, killable' = killable, hasUndo' = hasUndo,
      pc' = pc, exitOk' = exitOk, ownFailure' = ownFailure,
      cancelCmd' = cancelCmd, cancelFlag' = cancelFlag, termSent' = termSent,
      loop' = loop, flagAtPoll' = flagAtPoll,
      core' = core, undo' = undo,
      ref' = ref, index' = index, worktree' = worktree,
      refLock' = refLock, indexLock' = indexLock,
    }
  }

  // The op has ended and the slice is over: an explicit stutter so
  // `quint verify` does not report the end as a deadlock.
  action ended = all {
    core == CEnded,
    platform' = platform, killable' = killable, hasUndo' = hasUndo,
    pc' = pc, alive' = alive, exitOk' = exitOk, ownFailure' = ownFailure,
    cancelCmd' = cancelCmd, cancelFlag' = cancelFlag, termSent' = termSent,
    loop' = loop, flagAtPoll' = flagAtPoll, landed' = landed,
    core' = core, outcome' = outcome, undo' = undo,
    ref' = ref, index' = index, worktree' = worktree,
    refLock' = refLock, indexLock' = indexLock,
  }

  // No search bound is needed: every git program ends, and the stutters
  // (shellPoll from LCheck, coreOther, userCancel) are cut by --max-steps.
  action step = any {
    gitStep, gitFails, gitDies, userCancel, shellCancel, shellPoll,
    shellCheckCancel, shellOutcome, coreOpFinished, coreOther, ended,
  }

  // ---------------------------------------------------------- invariants

  val complete = if (killable) ref == 1 else (ref == 1 and index == 1 and worktree == 1)

  // Law 13: once the op has ended, the repo is unchanged or the whole write
  // is there.
  val law13NeverHalfWritten = core == CEnded implies (unchanged or complete)

  // Law 13 as clarified (DECISIONS 2026-12-02, R04/R11): Cancelled means
  // the repo is unchanged.
  val law13CancelledMeansUnchanged = outcome == OCancelled implies unchanged

  // Law 8: an op of ours that took an undo point and changed the repo keeps it.
  val law8ChangedKeepsUndo =
    (core == CEnded and hasUndo and not(unchanged)) implies undo == UKept

  // Once the op has ended no lock of the killed git is left (nothing in the
  // app removes one; read.rs never reports HeldByUs).
  val noLeftoverLock = core == CEnded implies not(refLock or indexLock)

  // No git (or hook) of the op runs after the outcome is computed.
  val nothingRunsAfterOutcome = outcome != ONone implies not(alive)

  // B-C5 (open, Windows): checked with `--init initWindows`; expected to fail.
  val strict_windowsNoLeftoverLock = noLeftoverLock

  // B-C6 (dropped in F2): a failure of git's own may be reported Cancelled
  // when the signal crossed it. Kept as a query, not an invariant.
  val ownFailureNotMasked = outcome == OCancelled implies not(ownFailure)

  val allInvariants = law13NeverHalfWritten and law13CancelledMeansUnchanged
    and law8ChangedKeepsUndo and noLeftoverLock and nothingRunsAfterOutcome
}
