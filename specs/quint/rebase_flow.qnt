// Coverage record (docs/spec/verification.md, "Coverage records"):
// covers:
//   crates/core/src/step.rs: step (Event::RebasePlanEdited, RebaseStartRequested,
//     AbortRequested, RebaseCancelRequested [P17 B-R2], ContinueRequested,
//     SkipRequested, ResolveFileRequested, CherryPickRequested, RevertRequested,
//     PushRequested -> request_push, OpCancelRequested -> cancel,
//     UndoSnapshotTaken, OpFinished, StateRead -> apply_read, ReadFailed,
//     DiskChanged, RefreshRequested), dispatch (InteractiveRebase, Continue,
//     Skip, Abort, ResolveFile, CherryPick, Revert, Push [RepoBusy]),
//     finish_rebase, settle_rebase, resume_rebase, request_conflict;
//   crates/core/src/rebase.rs: RebaseState, RebaseRun, RebaseIntent,
//     RebaseFinish, RebasePause (Conflict, Edit, NoCommit, Other);
//   crates/core/src/conflict.rs: Operation::Rebase { step, total, origin } [P17 B-R1],
//     check_operation, ContinueGate::StagedChanges [P17 R22],
//     plan_continue, plan_skip, plan_abort;
//   crates/shell/src/runner.rs: Job::execute (precondition::check, rebase::check),
//     Job::run_one_on (sequencer-only second precondition::check, then run_child);
//   crates/shell/src/rebase.rs: check, is_sequencer;
//   crates/shell/src/read.rs: read_markers, rebase_origin.
// sync: 815faa7 (promoted from explore/rebase_flow.qnt in P22 per DECISIONS.md 2026-12-08:
//       B-R3 non-IndexLock Push window accepted as trade-off; kept as strict_law10NoPushWhileRebasing);
//       KContinue updated 2026-12-31 to git's empty cherry-pick/revert (DECISIONS.md)
//
// Model 4 (F5, updated from explore/b-phases/rebase_flow.qnt against main e5a0795 / P17).
//
// Search bounds (`outsideBudget`, `userBudget`, queue length cap) live ONLY in
// `action step`, never inside individual named actions called by
// `specs/quint/trace/RebaseFlowTrace.tla`.
module rebase_flow {
  // ---------------------------------------------------------------- disk
  type DPhase = DClean | DRebasing | DMerging | DCherryPick | DRevert
  type DPause = PNone | PConflict | PEdit | PNoCommit
  // origin: 0 none, 1 app branch, 2 outside branch
  type Disk = {
    phase: DPhase, origin: int, step: int, conflict: bool,
    pause: DPause, stagedChanges: bool, detached: bool, locked: bool, ver: int,
  }
  pure val TOTAL = 2

  // ---------------------------------------------------------------- core
  type Run = Starting | Resuming
  type Intent = IRun | IAbortAtPause
  type Finish = FCompleted | FAborted | FFailed
  type RState =
    | RIdle | REditing | RQueued
    | RRunning(Run)
    | RReading(Finish)
    | RPaused | RDone | RAborted
  type Kind = KRebase | KContinue | KSkip | KAbort | KResolve | KReplay | KPush
  type OpK = ONone | ORebase | OMerge | OCherryPick | ORevert
  type Req = {
    kind: Kind, op: OpK, step: int, origin: int, guarded: bool, expect: int,
    takesUndo: bool,
  }
  type Freshness = Fresh | Pending(int) | Failed(int)
  type Undo = UIdle | URecording | UTaken | UKept | UPruned
  type Outcome = OSucceeded | OFailed | OCancelled
  type App = {
    rebase: RState, intent: Intent,
    snap: Disk, applied: int, nextRead: int, fresh: Freshness,
    queue: List[Req],
    running: List[Req],
    undo: Undo,
    notice: str,
  }

  // ---------------------------------------------------------------- shell
  type JStage = JStart | JChecked | JRechecked | JRan(Outcome)
  type Job = { req: Req, stage: JStage, undoEvt: bool }
  type Obs = { ok: bool, readId: int }

  // ---------------------------------------------------------------- vars
  var disk: Disk
  var app: App
  var job: List[Job]
  var readsRequested: Set[int]
  var readsCaptured: Set[(int, Disk)]
  var watcherPending: bool
  var outsideCount: int
  var userCount: int
  // Ghosts (invariants only)
  var abortWanted: bool
  var controlMismatch: bool
  var movedUntargeted: bool
  var pushedWhileRebasing: bool
  var continuedNoCommitWithStaged: bool
  var obs: Obs

  pure val clean: Disk = {
    phase: DClean, origin: 0, step: 0, conflict: false,
    pause: PNone, stagedChanges: false, detached: false, locked: false, ver: 0,
  }
  pure val MAX_OUTSIDE = 2
  pure val MAX_USER = 6
  pure val MAX_QUEUE = 2

  // ---------------------------------------------------------------- init
  action init = {
    nondet settled = Bool.oneOf()
    all {
      disk' = clean,
      app' = {
        rebase: RIdle, intent: IRun, snap: clean,
        applied: if (settled) 0 else -1,
        nextRead: if (settled) 1 else 2,
        fresh: if (settled) Fresh else Pending(1),
        queue: [], running: [], undo: UIdle, notice: "",
      },
      job' = [],
      readsRequested' = if (settled) Set() else Set(1),
      readsCaptured' = Set(),
      watcherPending' = false,
      outsideCount' = 0,
      userCount' = 0,
      abortWanted' = false,
      controlMismatch' = false,
      movedUntargeted' = false,
      pushedWhileRebasing' = false,
      continuedNoCommitWithStaged' = false,
      obs' = { ok: true, readId: 0 },
    }
  }

  // ---------------------------------------------------------------- helpers
  pure def operationOf(d: Disk): OpK = match d.phase {
    | DClean => ONone
    | DRebasing => ORebase
    | DMerging => OMerge
    | DCherryPick => OCherryPick
    | DRevert => ORevert
  }

  pure def isSequencer(r: Req): bool =
    r.kind == KRebase or (r.kind.in(Set(KContinue, KSkip, KAbort)) and r.op == ORebase)

  // P17 B-R1: Operation::Rebase carries `origin` as well as `step`.
  pure def sameOperation(d: Disk, r: Req): bool =
    operationOf(d) == r.op and
    (r.op != ORebase or (d.step == r.step and d.origin == r.origin))

  pure def requestRead(a: App): App =
    { ...a, nextRead: a.nextRead + 1, fresh: Pending(a.nextRead) }

  pure def allowsLocalWrites(d: Disk): bool = d.phase == DClean

  pure def dispatchOnce(a: App, dirtyRefused: bool): (App, List[Job]) =
    if (a.running.length() > 0 or a.queue.length() == 0 or a.fresh != Fresh or a.snap.locked) (a, [])
    else
      val r0 = a.queue.head()
      val rest = a.queue.tail()
      val exp = a.snap.ver
      val r = { ...r0, expect: exp }
      val a1 = { ...a, queue: rest }
      match r.kind {
        | KRebase =>
          if (a.snap.phase != DClean)
            ({ ...a1, rebase: REditing, notice: "Refused(RepoBusy)" }, [])
          else if (dirtyRefused)
            ({ ...a1, rebase: REditing, notice: "Refused(UncommittedChanges)" }, [])
          else
            ({ ...a1, rebase: RRunning(Starting), intent: IRun, undo: URecording,
               running: [r] }, [{ req: r, stage: JStart, undoEvt: false }])
        | KPush =>
          // dispatch: WriteRequest::Push checks allows_local_writes & branch HEAD
          // (`WriteRequest::Push.takes_undo_point() == true`, ops.rs:238).
          if (not(allowsLocalWrites(a.snap)) or a.snap.detached)
            ({ ...a1, notice: "Refused(RepoBusy)" }, [])
          else
            ({ ...a1, undo: URecording, running: [r] },
             [{ req: r, stage: JStart, undoEvt: false }])
        | KResolve =>
          if (a.snap.phase == DClean or not(a.snap.conflict))
            ({ ...a1, notice: "Refused(NotInProgress)" }, [])
          else
            ({ ...a1, running: [r] }, [{ req: r, stage: JStart, undoEvt: false }])
        | KReplay =>
          if (a.snap.phase != DClean)
            ({ ...a1, notice: "Refused(RepoBusy)" }, [])
          else
            ({ ...a1, undo: URecording, running: [r] },
             [{ req: r, stage: JStart, undoEvt: false }])
        | _ =>
          // Continue / Skip / Abort: conflict::plan_* including P17 R22 StagedChanges
          val planned =
            if (not(sameOperation(a.snap, r))) "PhaseChanged"
            else if (r.kind == KContinue and a.snap.conflict) "Unresolved"
            else if (r.kind == KContinue and a.snap.phase == DRebasing
                     and a.snap.pause == PNoCommit and a.snap.stagedChanges) "StagedChanges"
            else if (r.kind == KSkip and r.op != ORebase) "SkipNotAvailable"
            else "ok"
          if (planned != "ok") ({ ...a1, notice: planned }, [])
          else if (r.op == ORebase and a.rebase == RPaused)
            val g = { ...r, guarded: true, origin: 1 }
            ({ ...a1, rebase: RRunning(Resuming), intent: IRun, running: [g] },
             [{ req: g, stage: JStart, undoEvt: false }])
          else
            val a2 = if (r.takesUndo) { ...a1, undo: URecording } else a1
            ({ ...a2, running: [r] }, [{ req: r, stage: JStart, undoEvt: false }])
      }

  pure def dispatch(a: App, dirtyRefused: bool): (App, List[Job]) =
    val s1 = dispatchOnce(a, dirtyRefused)
    if (s1._2.length() > 0) s1
    else
      val s2 = dispatchOnce(s1._1, dirtyRefused)
      if (s2._2.length() > 0) s2 else dispatchOnce(s2._1, dirtyRefused)

  pure def settleRebase(a: App): App =
    val d = a.snap
    val matchesOrigin = d.phase == DRebasing and d.origin == 1
    match a.rebase {
      | RReading(finish) =>
        if (matchesOrigin)
          if (a.intent == IAbortAtPause)
            { ...a, rebase: RPaused,
              queue: [{ kind: KAbort, op: operationOf(d), step: d.step, origin: d.origin,
                        guarded: false, expect: 0, takesUndo: false }].concat(a.queue) }
          else { ...a, rebase: RPaused }
        else if (finish == FCompleted and d.phase == DClean)
          { ...a, rebase: RDone, undo: UKept }
        else if (finish == FAborted) { ...a, rebase: RAborted, undo: UPruned }
        else { ...a, rebase: RIdle, undo: UPruned }
      | RPaused =>
        if (not(matchesOrigin)) { ...a, rebase: RIdle, undo: UPruned } else a
      | _ => a
    }

  pure def applyRead(a: App, id: int, d: Disk): App =
    if (id >= a.nextRead or id <= a.applied) a
    else
      val a1 = { ...a, snap: d, applied: id }
      match a.fresh {
        | Fresh => a1
        | Pending(latest) => if (id >= latest) settleRebase({ ...a1, fresh: Fresh }) else a1
        | Failed(latest) => if (id >= latest) settleRebase({ ...a1, fresh: Fresh }) else a1
      }

  action coreStepJ(a: App, isUser: bool, baseJob: List[Job]): bool = {
    nondet dirtyRefused = (if (a.queue.length() > 0 and a.queue.head().kind == KRebase) Bool else Set(false)).oneOf()
    val r = dispatch(a, dirtyRefused)
    all {
      app' = r._1,
      job' = if (r._2.length() > 0) r._2 else baseJob,
      userCount' = if (isUser) userCount + 1 else userCount,
    }
  }

  action coreStep(a: App, isUser: bool): bool = coreStepJ(a, isUser, job)

  // ---------------------------------------------------------------- user
  action userEditPlan = all {
    app.applied >= 0,
    val nxt =
      if (app.rebase.in(Set(RIdle, RDone, RAborted)) and app.snap.phase == DClean)
        { ...app, rebase: REditing }
      else { ...app, notice: "Refused(RepoBusy)" }
    coreStep(nxt, true),
    disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideCount' = outsideCount,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
    continuedNoCommitWithStaged' = continuedNoCommitWithStaged, obs' = obs,
  }

  action userStartRebase = {
    nondet dirtyRefused = Bool.oneOf()
    val nxt =
      if (dirtyRefused) { ...app, notice: "Refused(UncommittedChanges)" }
      else { ...app, rebase: RQueued,
             queue: app.queue.append({ kind: KRebase, op: ONone, step: 0, origin: 1,
                                       guarded: false, expect: 0, takesUndo: true }) }
    all {
      app.rebase == REditing,
      coreStep(nxt, true),
      disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
      watcherPending' = watcherPending, outsideCount' = outsideCount,
      abortWanted' = if (dirtyRefused) abortWanted else false,
      controlMismatch' = controlMismatch,
      movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
      continuedNoCommitWithStaged' = continuedNoCommitWithStaged, obs' = obs,
    }
  }

  pure def requestConflict(a: App, k: Kind): App =
    val op = operationOf(a.snap)
    val takesU = k == KContinue and (op == OCherryPick or op == ORevert or op == OMerge)
    if (a.applied < 0) { ...a, notice: "Refused(NotRead)" }
    else if (op == ONone) { ...a, notice: "Refused(NotInProgress)" }
    else if (k == KSkip and op != ORebase) { ...a, notice: "Refused(SkipNotAvailable)" }
    else { ...a, queue: a.queue.append({ kind: k, op: op, step: a.snap.step,
                                          origin: a.snap.origin, guarded: false,
                                          expect: 0, takesUndo: takesU }) }

  // P17 B-R2 (`step.rs:149`): Event::AbortRequested acts ONLY on paused/running ops;
  // never closes Editing or drops Queued draft.
  action userAbort = {
    val a = app
    val nxt = match a.rebase {
      | RRunning(_) => { ...a, intent: IAbortAtPause }
      | RReading(_) => { ...a, intent: IAbortAtPause }
      | _ => requestConflict(a, KAbort)
    }
    all {
      coreStep(nxt, true),
      abortWanted' = (abortWanted or (match app.rebase { | RRunning(_) => true | RReading(_) => true | _ => false })),
      disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
      watcherPending' = watcherPending, outsideCount' = outsideCount,
      controlMismatch' = controlMismatch,
      movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
      continuedNoCommitWithStaged' = continuedNoCommitWithStaged, obs' = obs,
    }
  }

  // P17 B-R2 (`step.rs:159`): Event::RebaseCancelRequested handles the app's
  // own rebase draft/queued/running/paused lifecycle.
  action userRebaseCancel = {
    val a = app
    val nxt = match a.rebase {
      | REditing => { ...a, rebase: RAborted }
      | RQueued => { ...a, rebase: RAborted,
                     queue: a.queue.select(r => r.kind != KRebase),
                     notice: "OpEnded(Cancelled)" }
      | RRunning(_) => { ...a, intent: IAbortAtPause }
      | RReading(_) => { ...a, intent: IAbortAtPause }
      | RPaused => requestConflict(a, KAbort)
      | _ => a
    }
    all {
      coreStep(nxt, true),
      abortWanted' = (abortWanted or (match app.rebase { | RRunning(_) => true | RReading(_) => true | _ => false })),
      disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
      watcherPending' = watcherPending, outsideCount' = outsideCount,
      controlMismatch' = controlMismatch,
      movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
      continuedNoCommitWithStaged' = continuedNoCommitWithStaged, obs' = obs,
    }
  }

  action userContinue = all {
    coreStep(requestConflict(app, KContinue), true),
    disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideCount' = outsideCount,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
    continuedNoCommitWithStaged' = continuedNoCommitWithStaged, obs' = obs,
  }

  action userSkip = all {
    coreStep(requestConflict(app, KSkip), true),
    disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideCount' = outsideCount,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
    continuedNoCommitWithStaged' = continuedNoCommitWithStaged, obs' = obs,
  }

  action userResolve = all {
    coreStep({ ...app, queue: app.queue.append({ kind: KResolve, op: operationOf(app.snap),
                                                 step: app.snap.step, origin: app.snap.origin,
                                                 guarded: false, expect: 0, takesUndo: false }) }, true),
    disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideCount' = outsideCount,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
    continuedNoCommitWithStaged' = continuedNoCommitWithStaged, obs' = obs,
  }

  action userReplay = all {
    val nxt =
      if (app.applied < 0) { ...app, notice: "Refused(NotRead)" }
      else { ...app, queue: app.queue.append({ kind: KReplay, op: ONone, step: 0, origin: 1,
                                               guarded: false, expect: 0, takesUndo: true }) }
    coreStep(nxt, true),
    disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideCount' = outsideCount,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
    continuedNoCommitWithStaged' = continuedNoCommitWithStaged, obs' = obs,
  }

  // `step.rs:1696`: request_push checks only NotRead / NoBranch / NoRemoteValue
  // up front; RepoBusy during rebase/cherry-pick/revert happens in `dispatch`.
  action userForcePush = all {
    app.applied >= 0,
    nondet noRemote = Bool.oneOf()
    val nxt =
      if (app.snap.detached) { ...app, notice: "Refused(NoBranch)" }
      else if (noRemote) { ...app, notice: "Refused(NoRemoteValue)" }
      else { ...app, queue: app.queue.append({ kind: KPush, op: ONone, step: 0, origin: 0,
                                               guarded: false, expect: 0, takesUndo: true }) }
    coreStep(nxt, true),
    disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideCount' = outsideCount,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
    continuedNoCommitWithStaged' = continuedNoCommitWithStaged, obs' = obs,
  }

  action userCancelQueued = all {
    app.queue.length() > 0,
    val r = app.queue.head()
    coreStep({ ...app, queue: app.queue.tail(), notice: "OpEnded(Cancelled)",
               rebase: if (r.kind == KRebase and app.rebase == RQueued) RAborted else app.rebase }, true),
    disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideCount' = outsideCount,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
    continuedNoCommitWithStaged' = continuedNoCommitWithStaged, obs' = obs,
  }

  // ---------------------------------------------------------------- shell
  // Separate shell undo snapshot vs core `UndoSnapshotTaken`.
  action shellUndoSnapshot = all {
    app.undo == URecording,
    job.length() == 1, job[0].stage == JStart, job[0].req.takesUndo, not(job[0].undoEvt),
    val ok = disk.ver == job[0].req.expect
    all {
      job' = [if (ok) { ...job[0], undoEvt: true } else { ...job[0], stage: JRan(OFailed) }],
      obs' = { ...obs, ok: ok },
    },
    app' = app, disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideCount' = outsideCount, userCount' = userCount,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
    continuedNoCommitWithStaged' = continuedNoCommitWithStaged,
  }

  action coreUndoSnapshotTaken = all {
    job.length() == 1, job[0].undoEvt,
    coreStepJ({ ...app, undo: UTaken }, false, [{ ...job[0], undoEvt: false }]),
    disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideCount' = outsideCount,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
    continuedNoCommitWithStaged' = continuedNoCommitWithStaged, obs' = obs,
  }

  // P17 B-R1: `rebase::check` compares origin + step on ALL rebase controls.
  pure def shellChecks(d: Disk, r: Req): bool =
    d.ver == r.expect and
    match r.kind {
      | KRebase => d.phase == DClean
      | KPush => true
      | KResolve => d.phase != DClean
      | KReplay => d.phase == DClean
      | _ =>
        if (r.op == ORebase)
          d.phase == DRebasing and d.step == r.step and d.origin == r.origin
        else true
    }

  action shellCheck = all {
    job.length() == 1, job[0].stage == JStart,
    not(job[0].req.takesUndo and app.undo == URecording),
    not(job[0].undoEvt),
    val j = job[0]
    val ok = shellChecks(disk, j.req)
    all {
      job' = [{ ...j, stage: if (ok) JChecked else JRan(OFailed) }],
      obs' = { ...obs, ok: ok },
    },
    app' = app, disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideCount' = outsideCount, userCount' = userCount,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
    continuedNoCommitWithStaged' = continuedNoCommitWithStaged,
  }

  // Only `isSequencer` ops run the second `precondition::check` (`runner.rs:722`).
  action shellRecheck = all {
    job.length() == 1, job[0].stage == JChecked, isSequencer(job[0].req),
    val j = job[0]
    val ok = disk.ver == j.req.expect
    all {
      job' = [{ ...j, stage: if (ok) JRechecked else JRan(OFailed) }],
      obs' = { ...obs, ok: ok },
    },
    app' = app, disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideCount' = outsideCount, userCount' = userCount,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
    continuedNoCommitWithStaged' = continuedNoCommitWithStaged,
  }

  pure def replayStep(d: Disk, origin: int, first: int, stop: int, pause: DPause): Disk =
    if (stop >= first and stop <= TOTAL)
      { phase: DRebasing, origin: origin, step: stop,
        conflict: pause == PConflict, pause: pause, stagedChanges: false,
        detached: true, locked: false, ver: d.ver + 1 }
    else { ...clean, ver: d.ver + 1 }

  // Sequencers require `JRechecked`; non-sequencers run directly from `JChecked`.
  action gitRun = {
    nondet stop = 0.to(TOTAL).oneOf()
    nondet pause = Set(PConflict, PEdit, PNoCommit).oneOf()
    nondet replayKind = Set(DCherryPick, DRevert).oneOf()
    nondet replayStops = Bool.oneOf()
    nondet replayConflict = Bool.oneOf()
    nondet replayFailsClean = Bool.oneOf()
    nondet rebaseFailsClean = Bool.oneOf()
    nondet pauseNonZero = Bool.oneOf()
    nondet pushOk = Bool.oneOf()
    all {
      job.length() == 1,
      val j = job[0]
      val r = j.req
      val d = disk
      val ready = if (isSequencer(r)) j.stage == JRechecked else j.stage == JChecked
      val res: (Disk, Outcome, int) = match r.kind {
        | KRebase =>
          if (rebaseFailsClean) (d, OFailed, 0)
          else
            val nd = replayStep(d, 1, 1, stop, pause)
            (nd, if (nd.phase == DRebasing and (nd.conflict or pauseNonZero)) OFailed else OSucceeded,
             if (nd.phase == DClean) 1 else 0)
        | KPush => (d, if (pushOk) OSucceeded else OFailed, 0)
        | KResolve =>
          if (d.phase == DClean) (d, OFailed, 0)
          else
            val nextPause = if (pauseNonZero) PConflict else if (d.phase == DRebasing) (if (pause == PConflict) PNone else pause) else PNone
            ({ ...d, conflict: pauseNonZero, pause: nextPause, ver: d.ver + 1 }, OSucceeded, 0)
        | KReplay =>
          if (replayFailsClean) (d, OFailed, 0)
          else if (replayStops)
            ({ ...clean, phase: replayKind, origin: 1, conflict: replayConflict,
               pause: if (replayConflict) PConflict else PNone, ver: d.ver + 1 },
             OFailed, 0)
          else ({ ...clean, ver: d.ver + 1 }, OSucceeded, 1)
        | KAbort =>
          if (d.phase == DClean) (d, OFailed, 0)
          else ({ ...clean, ver: d.ver + 1 }, OSucceeded, 0)
        | KContinue =>
          if (d.phase == DClean or d.conflict) (d, OFailed, 0)
          // The resolution left nothing to commit: git refuses the empty pick or
          // revert and stays paused (DECISIONS.md 2026-12-31). A merge commits.
          else if (replayStops and (d.phase == DCherryPick or d.phase == DRevert))
            (d, OFailed, 0)
          else if (d.phase == DMerging or d.phase == DCherryPick or d.phase == DRevert)
            ({ ...clean, ver: d.ver + 1 }, OSucceeded, 0)
          else
            val nd = replayStep(d, d.origin, d.step + 1, stop, pause)
            (nd, if (nd.phase == DRebasing and (nd.conflict or pauseNonZero)) OFailed else OSucceeded,
             if (nd.phase == DClean) d.origin else 0)
        | KSkip =>
          if (d.phase != DRebasing) (d, OFailed, 0)
          else
            val nd = replayStep(d, d.origin, d.step + 1, stop, pause)
            (nd, if (nd.phase == DRebasing and (nd.conflict or pauseNonZero)) OFailed else OSucceeded,
             if (nd.phase == DClean) d.origin else 0)
      }
      all {
        ready,
        disk' = res._1,
        job' = [{ ...j, stage: JRan(res._2) }],
        obs' = { ...obs, ok: res._2 == OSucceeded },
        watcherPending' = (watcherPending or res._1 != d),
        controlMismatch' = (controlMismatch or
          (r.op == ORebase and (d.phase != DRebasing or d.step != r.step or d.origin != r.origin))),
        movedUntargeted' = (movedUntargeted or (res._3 != 0 and res._3 != r.origin)),
        pushedWhileRebasing' = (pushedWhileRebasing or (r.kind == KPush and d.phase != DClean)),
        continuedNoCommitWithStaged' = (continuedNoCommitWithStaged or
          (r.kind == KContinue and d.phase == DRebasing and d.pause == PNoCommit and d.stagedChanges)),
        app' = app, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
        outsideCount' = outsideCount, userCount' = userCount, abortWanted' = abortWanted,
      }
    }
  }

  action coreOpFinished = all {
    job.length() == 1,
    val j = job[0]
    val outcome = match j.stage { | JRan(o) => o | _ => OFailed }
    val isRan = match j.stage { | JRan(_) => true | _ => false }
    val a = app
    val afterRebase = match a.rebase {
      | RRunning(rn) =>
        if (rn == Starting and a.undo != UTaken) { ...a, rebase: RIdle, undo: UPruned }
        else
          val finish =
            if (outcome == OSucceeded and j.req.kind == KAbort) FAborted
            else if (outcome == OSucceeded) FCompleted else FFailed
          { ...a, rebase: RReading(finish) }
      | _ =>
        if (a.undo == UTaken or a.undo == URecording)
          { ...a, undo: if (outcome == OSucceeded) UKept else UPruned }
        else a
    }
    val a2 = requestRead({ ...afterRebase, running: [],
                           notice: if (outcome == OSucceeded) "OpEnded(Succeeded)" else "OpEnded(Failed)" })
    all {
      isRan,
      coreStepJ(a2, false, []),
      readsRequested' = readsRequested.union(Set(a.nextRead)),
      obs' = { ...obs, ok: outcome == OSucceeded, readId: a.nextRead },
      disk' = disk, readsCaptured' = readsCaptured,
      watcherPending' = watcherPending, outsideCount' = outsideCount,
      abortWanted' = abortWanted, controlMismatch' = controlMismatch,
      movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
      continuedNoCommitWithStaged' = continuedNoCommitWithStaged,
    }
  }

  action shellRead = all {
    readsRequested.size() > 0,
    nondet id = readsRequested.oneOf()
    all {
      readsRequested' = readsRequested.exclude(Set(id)),
      readsCaptured' = readsCaptured.union(Set((id, disk))),
      obs' = { ...obs, readId: id },
      app' = app, disk' = disk, job' = job,
      watcherPending' = watcherPending, outsideCount' = outsideCount, userCount' = userCount,
      abortWanted' = abortWanted, controlMismatch' = controlMismatch,
      movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
      continuedNoCommitWithStaged' = continuedNoCommitWithStaged,
    }
  }

  action coreStateRead = all {
    readsCaptured.size() > 0,
    nondet c = readsCaptured.oneOf()
    val a1 = applyRead(app, c._1, c._2)
    all {
      readsCaptured' = readsCaptured.exclude(Set(c)),
      coreStep(a1, false),
      obs' = { ...obs, readId: c._1 },
      abortWanted' = (abortWanted and not(a1.queue.select(r => r.kind == KAbort).length() > 0
                                         and app.queue.select(r => r.kind == KAbort).length() == 0)),
      disk' = disk, readsRequested' = readsRequested,
      watcherPending' = watcherPending, outsideCount' = outsideCount,
      controlMismatch' = controlMismatch,
      movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
      continuedNoCommitWithStaged' = continuedNoCommitWithStaged,
    }
  }

  action coreReadFailed = all {
    readsRequested.size() > 0,
    nondet id = readsRequested.oneOf()
    val a1 = match app.fresh {
      | Pending(latest) => if (latest == id) { ...app, fresh: Failed(id), notice: "ReadFailed" } else app
      | _ => app
    }
    all {
      readsRequested' = readsRequested.exclude(Set(id)),
      coreStep(a1, true),
      obs' = { ...obs, readId: id },
      disk' = disk, readsCaptured' = readsCaptured,
      watcherPending' = watcherPending, outsideCount' = outsideCount,
      abortWanted' = abortWanted, controlMismatch' = controlMismatch,
      movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
      continuedNoCommitWithStaged' = continuedNoCommitWithStaged,
    }
  }

  action watcherEvent = all {
    watcherPending' = false,
    coreStep(requestRead(app), false),
    readsRequested' = readsRequested.union(Set(app.nextRead)),
    obs' = { ...obs, readId: app.nextRead },
    disk' = disk, readsCaptured' = readsCaptured, outsideCount' = outsideCount,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
    continuedNoCommitWithStaged' = continuedNoCommitWithStaged,
  }

  action userRefresh = all {
    coreStep(requestRead(app), true),
    readsRequested' = readsRequested.union(Set(app.nextRead)),
    obs' = { ...obs, readId: app.nextRead },
    disk' = disk, readsCaptured' = readsCaptured, outsideCount' = outsideCount,
    watcherPending' = watcherPending,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
    continuedNoCommitWithStaged' = continuedNoCommitWithStaged,
  }

  // ---------------------------------------------------------------- outside
  action outsideChange(nd: Disk): bool = all {
    disk' = { ...nd, ver: disk.ver + 1 },
    outsideCount' = outsideCount + 1,
    watcherPending' = true,
    app' = app, job' = job, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
    continuedNoCommitWithStaged' = continuedNoCommitWithStaged, userCount' = userCount,
    obs' = obs,
  }

  action outsideContinue = {
    nondet stop = 0.to(TOTAL).oneOf()
    nondet pause = Set(PConflict, PEdit, PNoCommit).oneOf()
    all {
      disk.phase == DRebasing, not(disk.conflict),
      outsideChange(replayStep(disk, disk.origin, disk.step + 1, stop, pause)),
    }
  }

  action outsideSkip = {
    nondet stop = 0.to(TOTAL).oneOf()
    nondet pause = Set(PConflict, PEdit, PNoCommit).oneOf()
    all {
      disk.phase == DRebasing,
      outsideChange(replayStep(disk, disk.origin, disk.step + 1, stop, pause)),
    }
  }

  action outsideResolve = all {
    disk.phase != DClean, disk.conflict,
    outsideChange({ ...disk, conflict: false }),
  }

  action outsideAbort = all {
    disk.phase != DClean,
    outsideChange(clean),
  }

  action outsideRebaseDir = all {
    disk.phase == DClean,
    outsideChange({ ...clean, phase: DRebasing, origin: 2, step: 1, pause: PEdit }),
  }

  action outsideRebaseDetach = {
    nondet pause = Set(PConflict, PEdit, PNoCommit).oneOf()
    all {
      disk.phase == DRebasing, not(disk.detached),
      outsideChange({ ...disk, detached: true, conflict: pause == PConflict, pause: pause }),
    }
  }

  action outsideMerge = all {
    disk.phase == DClean,
    outsideChange({ ...clean, phase: DMerging, conflict: true, pause: PConflict }),
  }

  // Any other outside change (worktree edit, stage/commit, lock flip, reset).
  // Worktree edits / remote moves do not change HEAD/index (`bumpsVer = false`).
  action outsideOther = {
    nondet staged = Bool.oneOf()
    nondet lockVal = Bool.oneOf()
    nondet bumpsVer = Bool.oneOf()
    all {
      disk' = {
        ...disk,
        locked: lockVal,
        stagedChanges: if (disk.phase == DRebasing and disk.pause == PNoCommit) staged else disk.stagedChanges,
        ver: if (bumpsVer) disk.ver + 1 else disk.ver,
      },
      watcherPending' = true,
      outsideCount' = outsideCount + 1,
      app' = app, job' = job,
      readsRequested' = readsRequested, readsCaptured' = readsCaptured,
      userCount' = userCount, abortWanted' = abortWanted,
      controlMismatch' = controlMismatch, movedUntargeted' = movedUntargeted,
      pushedWhileRebasing' = pushedWhileRebasing,
      continuedNoCommitWithStaged' = continuedNoCommitWithStaged, obs' = obs,
    }
  }

  // Any other core event not affecting rebase state (NoticeDismissed, OpProgress,
  // non-rebase writes/OpFinished/StaleLockRemoved, which may request a read).
  action coreOther = {
    nondet reads = Bool.oneOf()
    val a1 = if (reads) requestRead(app) else app
    all {
      app' = a1,
      readsRequested' = if (reads) readsRequested.union(Set(app.nextRead)) else readsRequested,
      disk' = disk, job' = job,
      readsCaptured' = readsCaptured,
      watcherPending' = watcherPending, outsideCount' = outsideCount, userCount' = userCount,
      abortWanted' = abortWanted, controlMismatch' = controlMismatch,
      movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
      continuedNoCommitWithStaged' = continuedNoCommitWithStaged, obs' = obs,
    }
  }

  action quiescent = all {
    job.length() == 0, app.queue.length() == 0,
    readsRequested == Set(), readsCaptured == Set(), not(watcherPending),
    coreOther,
  }

  action step = any {
    all {
      userCount < MAX_USER,
      any {
        userEditPlan,
        all { app.queue.length() < MAX_QUEUE, userStartRebase },
        all { app.queue.length() < MAX_QUEUE, userAbort },
        all { app.queue.length() < MAX_QUEUE, userRebaseCancel },
        all { app.queue.length() < MAX_QUEUE, userContinue },
        all { app.queue.length() < MAX_QUEUE, userSkip },
        all { app.queue.length() < MAX_QUEUE, userResolve },
        all { app.queue.length() < MAX_QUEUE, userReplay },
        all { app.queue.length() < MAX_QUEUE, userForcePush },
        userCancelQueued,
        all { app.fresh != Fresh, userRefresh },
        coreReadFailed,
      },
    },
    shellUndoSnapshot, coreUndoSnapshotTaken, shellCheck, shellRecheck, gitRun,
    coreOpFinished, shellRead, coreStateRead,
    all { watcherPending, watcherEvent },
    all {
      outsideCount < MAX_OUTSIDE,
      any {
        outsideContinue, outsideSkip, outsideResolve, outsideAbort,
        outsideRebaseDir, outsideRebaseDetach, outsideMerge, outsideOther,
      },
    },
    quiescent,
  }

  // ---------------------------------------------------------------- observations
  val obsDiskPhase = match disk.phase {
    | DClean => "DClean" | DRebasing => "DRebasing" | DMerging => "DMerging"
    | DCherryPick => "DCherryPick" | DRevert => "DRevert"
  }
  val obsDiskPause = match disk.pause {
    | PNone => "PNone" | PConflict => "PConflict" | PEdit => "PEdit" | PNoCommit => "PNoCommit"
  }
  val obsSnapPhase = match app.snap.phase {
    | DClean => "DClean" | DRebasing => "DRebasing" | DMerging => "DMerging"
    | DCherryPick => "DCherryPick" | DRevert => "DRevert"
  }
  val obsAppRebase = match app.rebase {
    | RIdle => "RIdle" | REditing => "REditing" | RQueued => "RQueued"
    | RRunning(_) => "RRunning" | RReading(_) => "RReading"
    | RPaused => "RPaused" | RDone => "RDone" | RAborted => "RAborted"
  }
  val obsIntent = match app.intent { | IRun => "IRun" | IAbortAtPause => "IAbortAtPause" }
  val obsFresh = match app.fresh { | Fresh => "Fresh" | Pending(_) => "Pending" | Failed(_) => "Failed" }

  // ---------------------------------------------------------------- invariants
  val settled = app.fresh == Fresh and not(watcherPending) and readsRequested == Set()
    and readsCaptured == Set()

  val law11PhaseIsDisk = settled implies (app.snap == disk)

  val pausedOnlyIfDiskPaused =
    (settled and app.rebase == RPaused) implies (disk.phase == DRebasing and disk.origin == 1)

  val runningHasOp = (match app.rebase { | RRunning(_) => true | _ => false })
    implies (app.running.length() == 1 and job.length() == 1)

  val readingHasRead = (match app.rebase { | RReading(_) => true | _ => false })
    implies (app.fresh != Fresh)

  val queuedHasRequest = app.rebase == RQueued
    implies app.queue.select(r => r.kind == KRebase).length() == 1

  val abortNotLost = (abortWanted and settled and job.length() == 0 and app.queue.length() == 0)
    implies not(disk.phase == DRebasing and disk.origin == 1)

  // Law 9: no git run moves an untargeted branch.
  val law9OnlyTargetMoves = not(movedUntargeted)

  // P17 R22: Continue never runs on a NoCommit pause with staged changes.
  val noContinueOnNoCommitStaged = not(continuedNoCommitWithStaged)

  // Stricter properties for approved check-then-spawn trade-offs (not in allInvariants):
  // - Law 10 (B-R3 — non-IndexLock Push check-then-spawn trade-off accepted in
  //   DECISIONS.md 2026-12-08):
  val strict_law10NoPushWhileRebasing = not(pushedWhileRebasing)

  // - P17 B-R1 residual (DECISIONS.md 2026-12-08, FINDINGS.md:518): outside rebase
  //   advance/abort between shellRecheck/KResolve and gitRun can reach controlMismatch;
  //   git itself refuses safely on clean disk so `law9OnlyTargetMoves` still holds.
  val strict_controlOnSeenStep = not(controlMismatch)

  // All CI invariants (DECISIONS.md 2026-12-08):
  val postP17Invariants = and {
    law11PhaseIsDisk, pausedOnlyIfDiskPaused, runningHasOp, readingHasRead,
    queuedHasRequest, abortNotLost, law9OnlyTargetMoves,
    noContinueOnNoCommitStaged,
  }

  val allInvariants = postP17Invariants
}
