// F6 replay witnesses for Model 1 (specs/quint/refresh_vs_user.qnt).
//
// Read specs/quint/replay/README.md first. This module changes nothing in the
// model: it imports it and adds two ghosts, `replayAction` (the model action
// a step took) and `replayIdx` (how far the case script got).
//
// `act(name)` is the model's `step` split by action name, with every guard
// `step` puts around an action (search bounds included), so each scripted
// transition is a transition of `step` itself. `cargo test -p xtask` checks
// that the names in `act` are exactly the names in `step`.
//
// Each case is a script (`S_<case>`, the model actions in order), a guard
// on the state before each step (`pre_<case>(k)`, pins the outcome of the
// nondeterministic choices the scenario needs), and a witness on the last
// state (`w_<case>`). `cargo xtask replay-extract` runs
// `quint run --mbt --init initW --step stepW_<case> --invariant "not(w_<case>)"`;
// the simulator picks every nondeterministic value and the first trace
// that reaches the witness is written to traces/refresh_vs_user/<case>.itf.json.
module refresh_vs_user_witnesses {
  import refresh_vs_user.* from "../refresh_vs_user"

  var replayAction: str
  var replayIdx: int

  action initW = all { init, replayAction' = "initW", replayIdx' = 0 }

  // `step`, one model action at a time (the same guards as `step`).
  action act(name: str): bool = any {
    all { name == "userFileStage", requests < MaxRequests, userFileStage },
    all { name == "userPatchStage", requests < MaxRequests, userPatchStage },
    all { name == "userCommit", requests < MaxRequests, userCommit },
    all { name == "userDiscardPatch", requests < MaxRequests, userDiscardPatch },
    all { name == "userDiscardPath", requests < MaxRequests, userDiscardPath },
    all { name == "userUndo", requests < MaxRequests, userUndo },
    all { name == "userRunGitPlain", requests < MaxRequests, userRunGitPlain },
    all { name == "userCancelQueued", userCancelQueued },
    all { name == "userRemoveStaleLock", userRemoveStaleLock },
    all { name == "userRefresh", reads.length() < MaxReads, userRefresh },
    all { name == "watcherFire", reads.length() < MaxReads, watcherFire },
    all { name == "shellReadIndex", shellReadIndex },
    all { name == "shellReadLock", shellReadLock },
    all { name == "shellReadFailed", shellReadFailed },
    all { name == "coreStateRead", coreStateRead },
    all { name == "coreReadFailed", coreReadFailed },
    all { name == "coreUndoSnapshotTaken", coreUndoSnapshotTaken },
    all { name == "coreOpFinished", coreOpFinished },
    all { name == "shUndoSnap", shUndoSnap },
    all { name == "shCheckLock", shCheckLock },
    all { name == "shCheckValues", shCheckValues },
    all { name == "shCheckRefs", shCheckRefs },
    all { name == "shCheckStash", shCheckStash },
    all { name == "shRebaseCheck", shRebaseCheck },
    all { name == "shSequencerRecheck", shSequencerRecheck },
    all { name == "shAcquire", shAcquire },
    all { name == "shGitCheck", shGitCheck },
    all { name == "shGitRun", shGitRun },
    all { name == "shVerify", shVerify },
    all { name == "shInstall", shInstall },
    all { name == "shWorktreeInstall", shWorktreeInstall },
    all { name == "shLockRelease", shLockRelease },
    all { name == "shellRemoveLock", shellRemoveLock },
    all { name == "coreStaleLockRemoved", coreStaleLockRemoved },
    all { name == "outsideLock", outEvents < MaxOutside, outsideLock },
    all { name == "outsideRelease", outEvents < MaxOutside, outsideRelease },
    all { name == "outsideCrash", outEvents < MaxOutside, outsideCrash },
    all { name == "outsideWorktreeEdit", outEvents < MaxOutside, outsideWorktreeEdit },
    all { name == "quiescent", quiescent },
  }

  action scriptStep(script: List[str], ok: bool): bool = all {
    replayIdx < script.length(),
    ok,
    act(script[replayIdx]),
    replayAction' = script[replayIdx],
    replayIdx' = replayIdx + 1,
  }

  // ---- shared guards -----------------------------------------------------------

  // The app has read the repo once and nothing is in flight.
  val settledIdle =
    core.fresh == Fresh and not(core.snap.locked) and reads.length() == 0
    and disk.lock == Free and core.queue.length() == 0 and core.running.length() == 0

  // A write of `k` was dispatched now from a current diff and takes an undo
  // point (the normal app path outside a rebase pause).
  def startedWrite(k: Kind): bool =
    shell.length() == 1 and shell[0].op.kind == k and shell[0].op.takesUndo
    and shell[0].op.basedOn == core.snap.ver and shell[0].op.maxRuns == 1
    and shell[0].phase == UndoSnap

  val pcDone = shell.length() == 1 and shell[0].phase == Done(Failed(PreconditionChanged))

  def lastEnded(k: Kind, r: Result): bool =
    core.ended.length() > 0
    and core.ended[core.ended.length() - 1].op.kind == k
    and core.ended[core.ended.length() - 1].result == r

  // ---- #1 m1_check_to_acquire_outside_index (A1, P15b, R01c, Law 12) -------------
  // FileStage passes CheckLock and CheckValues; an outside git takes and
  // releases index.lock with a new index; IndexLock::acquire refuses.
  pure val S_m1_check_to_acquire_outside_index = [
    "userFileStage", "shUndoSnap", "coreUndoSnapshotTaken", "shCheckLock", "shCheckValues",
    "outsideLock", "outsideRelease", "shAcquire", "coreOpFinished",
  ]
  def pre_m1_check_to_acquire_outside_index(k: int): bool =
    if (k == 0) settledIdle
    else if (k == 1) startedWrite(FileStage)
    else if (k == 2) shell[0].undoEvt
    // outsideRelease was an outside `git add` of another path (realB).
    else if (k == 7) disk.lock == Free and disk.idx.bOut and not(disk.idx.aOut)
      and disk.head == shell[0].curHead
    else if (k == 8) pcDone and disk.lock == Free and disk.idx.ver != shell[0].curVer
      and disk.head == shell[0].curHead and not(shell[0].held)
    else true
  action stepW_m1_check_to_acquire_outside_index = scriptStep(
    S_m1_check_to_acquire_outside_index, pre_m1_check_to_acquire_outside_index(replayIdx))
  val w_m1_check_to_acquire_outside_index =
    replayIdx == S_m1_check_to_acquire_outside_index.length()
    and core.retry != -1 and core.queue.length() == 1
    and core.queue[0].kind == FileStage and core.queue[0].attempt == 2
    and log.length() == 0

  // ---- #2 m1_commit_check_to_acquire_outside_head (A2, P15b, R01c, Rule 4) -------
  // Commit passes CheckLock and CheckValues (run_commit has no ref check);
  // an outside commit moves HEAD before IndexLock::acquire, which refuses.
  pure val S_m1_commit_check_to_acquire_outside_head = [
    "userCommit", "shUndoSnap", "coreUndoSnapshotTaken", "shCheckLock", "shCheckValues",
    "outsideLock", "outsideRelease", "shAcquire", "coreOpFinished",
  ]
  def pre_m1_commit_check_to_acquire_outside_head(k: int): bool =
    if (k == 0) settledIdle
    else if (k == 1) startedWrite(Commit)
    else if (k == 2) shell[0].undoEvt
    // outsideRelease was an outside `git commit` (a new HEAD and a new index).
    else if (k == 7) disk.lock == Free and disk.head == disk.hiHead
      and disk.head != shell[0].curHead and disk.idx.ver == disk.hiVer
      and disk.idx.ver != shell[0].curVer and not(disk.idx.aOut) and not(disk.idx.bOut)
    else if (k == 8) pcDone and disk.lock == Free and disk.head != shell[0].curHead
      and not(shell[0].held)
    else true
  action stepW_m1_commit_check_to_acquire_outside_head = scriptStep(
    S_m1_commit_check_to_acquire_outside_head, pre_m1_commit_check_to_acquire_outside_head(replayIdx))
  val w_m1_commit_check_to_acquire_outside_head =
    replayIdx == S_m1_commit_check_to_acquire_outside_head.length()
    and lastEnded(Commit, Ended(Failed(PreconditionChanged)))
    and core.ended.length() == 1 and log.length() == 0

  // ---- #3 m1_patch_stage_stale_diff_refused_in_dispatch (A4, P15b, R15, Law 15) --
  // A PatchStage is queued from the current diff while a Commit runs; the
  // commit installs a new index; after the read, dispatch refuses the patch.
  pure val S_m1_patch_stage_stale_diff_refused_in_dispatch = [
    "userCommit", "shUndoSnap", "coreUndoSnapshotTaken", "userPatchStage",
    "shCheckLock", "shCheckValues", "shAcquire", "shGitRun", "shVerify", "shInstall",
    "coreOpFinished", "shellReadIndex", "shellReadLock", "coreStateRead",
  ]
  def pre_m1_patch_stage_stale_diff_refused_in_dispatch(k: int): bool =
    if (k == 0) settledIdle
    else if (k == 1) startedWrite(Commit)
    else if (k == 2) shell[0].undoEvt
    else if (k == 4) core.queue.length() == 1 and core.queue[0].kind == PatchStage
      and core.queue[0].takesUndo and core.queue[0].basedOn == core.snap.ver
    else if (k == 8) shell[0].phase == Verify(false) and obs.ok and disk.head == disk.hiHead
      and disk.head != shell[0].expHead
    else if (k == 10) shell[0].phase == Done(Succeeded) and disk.idx.ver != core.snap.ver
    else if (k == 11) reads.length() == 1
    else true
  action stepW_m1_patch_stage_stale_diff_refused_in_dispatch = scriptStep(
    S_m1_patch_stage_stale_diff_refused_in_dispatch,
    pre_m1_patch_stage_stale_diff_refused_in_dispatch(replayIdx))
  val w_m1_patch_stage_stale_diff_refused_in_dispatch =
    replayIdx == S_m1_patch_stage_stale_diff_refused_in_dispatch.length()
    and core.ended.length() == 2
    and core.ended[0].op.kind == Commit and core.ended[0].result == Ended(Succeeded)
    and lastEnded(PatchStage, StaleDiff)
    and core.running.length() == 0 and core.queue.length() == 0

  // ---- #4 m1_stale_lock_removal_blocks_dispatch (A6, A7 core half, P15a, Law 12) --
  // A crashed git leaves index.lock; the read shows it; the user removes it
  // and asks for a stage meanwhile; dispatch waits for the removal and the
  // read after it.
  pure val S_m1_stale_lock_removal_blocks_dispatch = [
    "outsideLock", "outsideCrash", "watcherFire", "shellReadIndex", "shellReadLock",
    "coreStateRead", "userRemoveStaleLock", "userFileStage", "shellRemoveLock",
    "coreStaleLockRemoved", "shellReadIndex", "shellReadLock", "coreStateRead",
  ]
  def pre_m1_stale_lock_removal_blocks_dispatch(k: int): bool =
    if (k == 0) settledIdle
    else if (k == 3) reads.length() == 1
    else if (k == 6) core.snap.locked and core.fresh == Fresh and disk.lock == Stale
    else if (k == 7) core.lockRemoval == Removing and removeCmd == RPending
    else if (k == 8) core.queue.length() == 1 and core.running.length() == 0
      and core.queue[0].kind == FileStage and core.queue[0].takesUndo
      and core.queue[0].basedOn == core.snap.ver and core.queue[0].maxRuns == 1
    else if (k == 10) reads.length() == 1 and core.running.length() == 0
    else true
  action stepW_m1_stale_lock_removal_blocks_dispatch = scriptStep(
    S_m1_stale_lock_removal_blocks_dispatch, pre_m1_stale_lock_removal_blocks_dispatch(replayIdx))
  val w_m1_stale_lock_removal_blocks_dispatch =
    replayIdx == S_m1_stale_lock_removal_blocks_dispatch.length()
    and core.running.length() == 1 and core.running[0].op.kind == FileStage
    and disk.lock == Free and core.lockRemoval == LIdle and not(core.snap.locked)
    and not(removedLive)

  // ---- #5 m1_second_remove_lock_while_pending_refused (A6, P15a, Law 12) ----------
  // After a stale lock is removed and before the read after it lands, an
  // outside git takes index.lock; a second removal request is refused and
  // the live lock stays.
  pure val S_m1_second_remove_lock_while_pending_refused = [
    "outsideLock", "outsideCrash", "watcherFire", "shellReadIndex", "shellReadLock",
    "coreStateRead", "userRemoveStaleLock", "shellRemoveLock", "coreStaleLockRemoved",
    "outsideLock", "userRemoveStaleLock", "shellReadIndex", "shellReadLock", "coreStateRead",
  ]
  def pre_m1_second_remove_lock_while_pending_refused(k: int): bool =
    if (k == 0) settledIdle
    else if (k == 3) reads.length() == 1
    else if (k == 6) core.snap.locked and core.fresh == Fresh and disk.lock == Stale
    else if (k == 7) core.lockRemoval == Removing and removeCmd == RPending
    else if (k == 10) core.fresh != Fresh and disk.lock == Foreign
      and core.lockRemoval == LIdle and removeCmd == RNone
    else if (k == 11) core.lockRemoval == LIdle and removeCmd == RNone and reads.length() == 1
    else true
  action stepW_m1_second_remove_lock_while_pending_refused = scriptStep(
    S_m1_second_remove_lock_while_pending_refused,
    pre_m1_second_remove_lock_while_pending_refused(replayIdx))
  val w_m1_second_remove_lock_while_pending_refused =
    replayIdx == S_m1_second_remove_lock_while_pending_refused.length()
    and disk.lock == Foreign and core.snap.locked and core.fresh == Fresh
    and not(removedLive) and removeCmd == RNone and core.lockRemoval == LIdle

  // ---- #6 m1_whole_file_retry_once_then_collision (R14, F5 planted bug #1) --------
  // A whole-file stage meets an outside index.lock at acquire (silent retry),
  // then meets one again on the retry: it ends PreconditionChanged, no third try.
  pure val S_m1_whole_file_retry_once_then_collision = [
    "userFileStage", "shUndoSnap", "coreUndoSnapshotTaken", "shCheckLock", "shCheckValues",
    "outsideLock", "shAcquire", "coreOpFinished",
    "outsideRelease", "shellReadIndex", "shellReadLock", "coreStateRead",
    "shUndoSnap", "coreUndoSnapshotTaken", "shCheckLock", "shCheckValues",
    "outsideLock", "shAcquire", "coreOpFinished",
  ]
  def pre_m1_whole_file_retry_once_then_collision(k: int): bool =
    if (k == 0) settledIdle
    else if (k == 1) startedWrite(FileStage)
    else if (k == 2) shell[0].undoEvt
    else if (k == 7) pcDone and disk.lock == Foreign and not(shell[0].held)
    else if (k == 8) core.retry != -1 and core.queue.length() == 1 and reads.length() == 1
    else if (k == 9) disk.lock == Free and reads.length() == 1
      and disk.idx.ver == core.snap.ver and disk.head == core.snap.head
    else if (k == 12) shell.length() == 1 and shell[0].op.attempt == 2
      and shell[0].phase == UndoSnap
    else if (k == 13) shell[0].undoEvt
    else if (k == 18) pcDone and disk.lock == Foreign and not(shell[0].held)
    else true
  action stepW_m1_whole_file_retry_once_then_collision = scriptStep(
    S_m1_whole_file_retry_once_then_collision,
    pre_m1_whole_file_retry_once_then_collision(replayIdx))
  val w_m1_whole_file_retry_once_then_collision =
    replayIdx == S_m1_whole_file_retry_once_then_collision.length()
    and core.retry == -1 and core.queue.length() == 0 and core.ended.length() == 1
    and core.ended[0].op.attempt == 2
    and lastEnded(FileStage, Ended(Failed(PreconditionChanged)))
    and log.length() == 0

  // ---- #7 m1_patch_stage_acquire_collision_not_bug (A5, P15b, R17, Law 15) --------
  // A PatchStage (no precondition::check) meets an outside index change just
  // before IndexLock::acquire: PreconditionChanged, never ErrorClass::Bug.
  pure val S_m1_patch_stage_acquire_collision_not_bug = [
    "userPatchStage", "shUndoSnap", "coreUndoSnapshotTaken",
    "outsideLock", "outsideRelease", "shAcquire", "coreOpFinished",
  ]
  def pre_m1_patch_stage_acquire_collision_not_bug(k: int): bool =
    if (k == 0) settledIdle
    else if (k == 1) startedWrite(PatchStage)
    else if (k == 2) shell[0].undoEvt and shell[0].phase == Acquire
    else if (k == 5) disk.lock == Free and disk.idx.bOut and not(disk.idx.aOut)
      and disk.head == shell[0].curHead
    else if (k == 6) pcDone and disk.lock == Free and disk.idx.ver != shell[0].curVer
      and not(shell[0].held)
    else true
  action stepW_m1_patch_stage_acquire_collision_not_bug = scriptStep(
    S_m1_patch_stage_acquire_collision_not_bug,
    pre_m1_patch_stage_acquire_collision_not_bug(replayIdx))
  val w_m1_patch_stage_acquire_collision_not_bug =
    replayIdx == S_m1_patch_stage_acquire_collision_not_bug.length()
    and core.ended.length() == 1
    and lastEnded(PatchStage, Ended(Failed(PreconditionChanged)))
    and log.length() == 0

  // ---- #8 m1_read_split_lock_appears_mid_read (Law 11, Law 12) ---------------------
  // index.lock appears between the read's HEAD/index part and its lock part;
  // the snapshot shows the lock, so a stage asked for next is held.
  pure val S_m1_read_split_lock_appears_mid_read = [
    "userRefresh", "shellReadIndex", "outsideLock", "shellReadLock", "coreStateRead",
    "userFileStage",
  ]
  def pre_m1_read_split_lock_appears_mid_read(k: int): bool =
    if (k == 0) settledIdle
    else if (k == 1) reads.length() == 1
    else if (k == 5) core.snap.locked and core.fresh == Fresh and reads.length() == 0
    else true
  action stepW_m1_read_split_lock_appears_mid_read = scriptStep(
    S_m1_read_split_lock_appears_mid_read, pre_m1_read_split_lock_appears_mid_read(replayIdx))
  val w_m1_read_split_lock_appears_mid_read =
    replayIdx == S_m1_read_split_lock_appears_mid_read.length()
    and core.snap.locked and core.fresh == Fresh and disk.lock == Foreign
    and core.queue.length() == 1 and core.queue[0].kind == FileStage
    and core.queue[0].takesUndo and core.queue[0].basedOn == core.snap.ver
    and core.running.length() == 0 and shell.length() == 0

  // ---- #9 m1_undo_snapshot_fails_skips_write (P21, R01, Law 8) ---------------------
  // An outside git changes the index after dispatch and before the undo
  // snapshot; the snapshot fails, the write is skipped, PreconditionChanged.
  pure val S_m1_undo_snapshot_fails_skips_write = [
    "userCommit", "outsideLock", "outsideRelease", "shUndoSnap", "coreOpFinished",
  ]
  def pre_m1_undo_snapshot_fails_skips_write(k: int): bool =
    if (k == 0) settledIdle
    else if (k == 1) startedWrite(Commit)
    else if (k == 3) disk.lock == Free and disk.idx.bOut and not(disk.idx.aOut)
      and disk.head == shell[0].expHead
    else if (k == 4) pcDone and not(shell[0].undoEvt) and shell[0].runs == 0
      and disk.lock == Free and disk.idx.ver != shell[0].expVer
    else true
  action stepW_m1_undo_snapshot_fails_skips_write = scriptStep(
    S_m1_undo_snapshot_fails_skips_write, pre_m1_undo_snapshot_fails_skips_write(replayIdx))
  val w_m1_undo_snapshot_fails_skips_write =
    replayIdx == S_m1_undo_snapshot_fails_skips_write.length()
    and core.ended.length() == 1
    and lastEnded(Commit, Ended(Failed(PreconditionChanged)))
    and core.undo == UIdle and log.length() == 0

  // ---- #21 m1_patch_stage_acquire_outside_head (A1, R01, Rule 4) --------------------
  // An outside git moves HEAD and leaves the index as it was after a
  // PatchStage was dispatched: IndexLock::acquire refuses, nothing is written.
  pure val S_m1_patch_stage_acquire_outside_head = [
    "userPatchStage", "shUndoSnap", "coreUndoSnapshotTaken",
    "outsideLock", "outsideRelease", "shAcquire", "coreOpFinished",
  ]
  def pre_m1_patch_stage_acquire_outside_head(k: int): bool =
    if (k == 0) settledIdle
    else if (k == 1) startedWrite(PatchStage)
    else if (k == 2) shell[0].undoEvt and shell[0].phase == Acquire
    else if (k == 5) disk.lock == Free and disk.idx.ver == shell[0].curVer
      and disk.head == disk.hiHead and disk.head != shell[0].curHead
    else if (k == 6) pcDone and disk.lock == Free and disk.idx.ver == shell[0].curVer
      and disk.head != shell[0].curHead and not(shell[0].held)
    else true
  action stepW_m1_patch_stage_acquire_outside_head = scriptStep(
    S_m1_patch_stage_acquire_outside_head,
    pre_m1_patch_stage_acquire_outside_head(replayIdx))
  val w_m1_patch_stage_acquire_outside_head =
    replayIdx == S_m1_patch_stage_acquire_outside_head.length()
    and core.ended.length() == 1
    and lastEnded(PatchStage, Ended(Failed(PreconditionChanged)))
    and log.length() == 0
}
