// F6 replay witnesses for Model 4 (specs/quint/explore/rebase_flow.qnt).
//
// Layout and use: specs/quint/replay/README.md and the header of
// refresh_vs_user_witnesses.qnt. `act(name)` is the model's `step` split by
// action name, with `step`'s guards (`userCount`, queue and outside bounds,
// `watcherPending`, `fresh` for a refresh); scripts never use `quiescent`.
module rebase_flow_witnesses {
  import rebase_flow.* from "../explore/rebase_flow"

  var replayAction: str
  var replayIdx: int

  action initW = all { init, replayAction' = "initW", replayIdx' = 0 }

  action act(name: str): bool = any {
    all { name == "userEditPlan", userCount < MAX_USER, userEditPlan },
    all { name == "userStartRebase", userCount < MAX_USER, app.queue.length() < MAX_QUEUE, userStartRebase },
    all { name == "userAbort", userCount < MAX_USER, app.queue.length() < MAX_QUEUE, userAbort },
    all { name == "userRebaseCancel", userCount < MAX_USER, app.queue.length() < MAX_QUEUE, userRebaseCancel },
    all { name == "userContinue", userCount < MAX_USER, app.queue.length() < MAX_QUEUE, userContinue },
    all { name == "userSkip", userCount < MAX_USER, app.queue.length() < MAX_QUEUE, userSkip },
    all { name == "userResolve", userCount < MAX_USER, app.queue.length() < MAX_QUEUE, userResolve },
    all { name == "userReplay", userCount < MAX_USER, app.queue.length() < MAX_QUEUE, userReplay },
    all { name == "userForcePush", userCount < MAX_USER, app.queue.length() < MAX_QUEUE, userForcePush },
    all { name == "userCancelQueued", userCount < MAX_USER, userCancelQueued },
    all { name == "userRefresh", userCount < MAX_USER, app.fresh != Fresh, userRefresh },
    all { name == "coreReadFailed", userCount < MAX_USER, coreReadFailed },
    all { name == "shellUndoSnapshot", shellUndoSnapshot },
    all { name == "coreUndoSnapshotTaken", coreUndoSnapshotTaken },
    all { name == "shellCheck", shellCheck },
    all { name == "shellRecheck", shellRecheck },
    all { name == "gitRun", gitRun },
    all { name == "coreOpFinished", coreOpFinished },
    all { name == "shellRead", shellRead },
    all { name == "coreStateRead", coreStateRead },
    all { name == "watcherEvent", watcherPending, watcherEvent },
    all { name == "outsideContinue", outsideCount < MAX_OUTSIDE, outsideContinue },
    all { name == "outsideSkip", outsideCount < MAX_OUTSIDE, outsideSkip },
    all { name == "outsideResolve", outsideCount < MAX_OUTSIDE, outsideResolve },
    all { name == "outsideAbort", outsideCount < MAX_OUTSIDE, outsideAbort },
    all { name == "outsideRebaseDir", outsideCount < MAX_OUTSIDE, outsideRebaseDir },
    all { name == "outsideRebaseDetach", outsideCount < MAX_OUTSIDE, outsideRebaseDetach },
    all { name == "outsideMerge", outsideCount < MAX_OUTSIDE, outsideMerge },
    all { name == "outsideOther", outsideCount < MAX_OUTSIDE, outsideOther },
    all { name == "quiescent", quiescent },
  }

  action scriptStep(script: List[str], ok: bool): bool = all {
    replayIdx < script.length(),
    ok,
    act(script[replayIdx]),
    replayAction' = script[replayIdx],
    replayIdx' = replayIdx + 1,
  }

  // The app has read the clean repo and nothing is in flight.
  val settledIdle =
    app.fresh == Fresh and app.applied >= 0 and job.length() == 0 and app.queue.length() == 0
    and readsRequested == Set() and readsCaptured == Set() and disk == clean

  // The first ten steps of #16 and #18: the app's own rebase (branch `a`,
  // origin 1), from the plan editor to a pause at an `edit` stop on step 1
  // of 2, read back by the app.
  def preToPaused(k: int): bool =
    if (k == 0) settledIdle
    else if (k == 2) app.rebase == RRunning(Starting) and job.length() == 1
      and job[0].req.kind == KRebase and app.undo == URecording
    else if (k == 3) job[0].undoEvt
    else if (k == 7) disk.phase == DRebasing and disk.origin == 1 and disk.step == 1
      and disk.pause == PEdit and not(disk.conflict) and job[0].stage == JRan(OSucceeded)
    else if (k == 8) readsRequested.size() == 1
    else true
  val pausedOnStep1 =
    app.rebase == RPaused and app.fresh == Fresh and app.snap.phase == DRebasing
    and app.snap.origin == 1 and app.snap.step == 1 and app.queue.length() == 0
    and job.length() == 0

  // ---- #16 m4_queued_skip_refused_on_swapped_origin (B-R1, P17, R05a, Law 9) ------
  // Paused on our rebase (step 1/2); a Skip is queued while a read is out;
  // an outside process aborts it and starts a rebase of another branch
  // (origin 2, also step 1/2); the read lands and dispatch refuses the Skip.
  pure val S_m4_queued_skip_refused_on_swapped_origin = [
    "userEditPlan", "userStartRebase", "shellUndoSnapshot", "coreUndoSnapshotTaken",
    "shellCheck", "shellRecheck", "gitRun", "coreOpFinished", "shellRead", "coreStateRead",
    "watcherEvent", "userSkip", "outsideAbort", "outsideRebaseDir", "shellRead", "coreStateRead",
  ]
  def pre_m4_queued_skip_refused_on_swapped_origin(k: int): bool =
    if (k < 10) preToPaused(k)
    else if (k == 10) pausedOnStep1 and watcherPending
    else if (k == 12) app.queue.length() == 1 and app.queue[0].kind == KSkip
      and app.queue[0].origin == 1 and app.queue[0].step == 1 and app.fresh != Fresh
    else if (k == 14) disk.phase == DRebasing and disk.origin == 2 and disk.step == 1
      and readsRequested.size() == 1 and readsCaptured == Set()
    else true
  action stepW_m4_queued_skip_refused_on_swapped_origin = scriptStep(
    S_m4_queued_skip_refused_on_swapped_origin,
    pre_m4_queued_skip_refused_on_swapped_origin(replayIdx))
  val w_m4_queued_skip_refused_on_swapped_origin =
    replayIdx == S_m4_queued_skip_refused_on_swapped_origin.length()
    and app.notice == "PhaseChanged" and app.queue.length() == 0 and job.length() == 0
    and app.fresh == Fresh and app.snap.origin == 2 and app.rebase == RIdle
    and not(controlMismatch)

  // ---- #17 m4_conflict_abort_not_swallowed_by_draft (B-R2, P17) -------------------
  // The rebase plan editor is open; an outside merge stops on a conflict;
  // Abort aborts the merge (the draft stays open); RebaseCancel then only
  // closes the draft.
  pure val S_m4_conflict_abort_not_swallowed_by_draft = [
    "userEditPlan", "outsideMerge", "watcherEvent", "shellRead", "coreStateRead",
    "userAbort", "shellCheck", "gitRun", "coreOpFinished", "userRebaseCancel",
  ]
  def pre_m4_conflict_abort_not_swallowed_by_draft(k: int): bool =
    if (k == 0) settledIdle
    else if (k == 5) app.rebase == REditing and app.fresh == Fresh
      and app.snap.phase == DMerging and app.snap.conflict
    else if (k == 6) app.rebase == REditing and job.length() == 1
      and job[0].req.kind == KAbort and job[0].req.op == OMerge
    else if (k == 9) app.rebase == REditing and disk.phase == DClean
      and app.notice == "OpEnded(Succeeded)"
    else true
  action stepW_m4_conflict_abort_not_swallowed_by_draft = scriptStep(
    S_m4_conflict_abort_not_swallowed_by_draft,
    pre_m4_conflict_abort_not_swallowed_by_draft(replayIdx))
  val w_m4_conflict_abort_not_swallowed_by_draft =
    replayIdx == S_m4_conflict_abort_not_swallowed_by_draft.length()
    and app.rebase == RAborted and disk.phase == DClean
    and app.notice == "OpEnded(Succeeded)" and job.length() == 0 and app.queue.length() == 0

  // ---- #18 m4_sequencer_recheck_catches_outside_change (R05b, runner.rs:723) ------
  // Paused on our rebase; Continue passes RebaseCheck; an outside process
  // changes the index before the sequencer recheck, which refuses: git
  // rebase --continue never runs.
  pure val S_m4_sequencer_recheck_catches_outside_change = [
    "userEditPlan", "userStartRebase", "shellUndoSnapshot", "coreUndoSnapshotTaken",
    "shellCheck", "shellRecheck", "gitRun", "coreOpFinished", "shellRead", "coreStateRead",
    "userContinue", "shellCheck", "outsideOther", "shellRecheck", "coreOpFinished",
  ]
  def pre_m4_sequencer_recheck_catches_outside_change(k: int): bool =
    if (k < 10) preToPaused(k)
    else if (k == 10) pausedOnStep1
    else if (k == 11) app.rebase == RRunning(Resuming) and job.length() == 1
      and job[0].req.kind == KContinue and job[0].req.op == ORebase
    else if (k == 12) job[0].stage == JChecked
    else if (k == 13) disk.ver != job[0].req.expect and not(disk.locked)
      and disk.phase == DRebasing and disk.origin == 1 and disk.step == 1
    else if (k == 14) job[0].stage == JRan(OFailed)
    else true
  action stepW_m4_sequencer_recheck_catches_outside_change = scriptStep(
    S_m4_sequencer_recheck_catches_outside_change,
    pre_m4_sequencer_recheck_catches_outside_change(replayIdx))
  val w_m4_sequencer_recheck_catches_outside_change =
    replayIdx == S_m4_sequencer_recheck_catches_outside_change.length()
    and app.rebase == RReading(FFailed) and app.notice == "OpEnded(Failed)"
    and job.length() == 0 and disk.phase == DRebasing and disk.step == 1
    and not(controlMismatch)
}
