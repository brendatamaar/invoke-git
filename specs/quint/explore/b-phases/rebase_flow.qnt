// Coverage record (docs/spec/verification.md, "Coverage records"):
// covers: crates/core/src/step.rs (step: Event::RebasePlanEdited,
//   Event::RebaseStartRequested, Event::AbortRequested,
//   Event::ContinueRequested, Event::SkipRequested, Event::PushRequested via
//   request_push, Event::OpCancelRequested via cancel, Event::OpFinished,
//   Event::StateRead via apply_read, Event::ReadFailed, Event::DiskChanged;
//   dispatch arms InteractiveRebase, Continue, Skip, Abort, Push;
//   finish_rebase, settle_rebase, resume_rebase, request_conflict,
//   enqueue_front),
//   crates/core/src/rebase.rs (RebaseState, RebaseRun, RebaseIntent,
//   RebaseFinish), crates/core/src/conflict.rs (check_operation,
//   plan_continue, plan_skip, plan_abort, Operation::can_skip),
//   crates/core/src/detect.rs (detect_phase, rebasing),
//   crates/shell/src/runner.rs (Job::execute: precondition::check then
//   rebase::check; Job::run_one: second precondition::check for a
//   sequencer, then run_child), crates/shell/src/rebase.rs (check,
//   is_sequencer), crates/shell/src/read.rs (read_markers, rebase_origin),
//   crates/app/src/session.rs (exec_all: the undo snapshot gates the run)
// sync: unconfirmed (written against 2c212fa)
//
// Exploratory model, area B of F1 (docs/phases/F1-exploratory-formalization.md).
//
// Actors: the user (edit/start an interactive rebase, Abort, Continue,
// Skip, cancel a queued op, force push), the core (`step`, which ends with
// `dispatch`), the shell (undo snapshot, the two checks, the git run, the
// state reads), the watcher, and an outside git process (continue, resolve,
// abort, start its own rebase, start a merge).
//
// Abstractions (each one named in FINDINGS.md):
//   * One branch per rebase origin: origin 1 is the branch the app's
//     interactive rebase runs on, origin 2 is a branch an outside rebase runs
//     on. A rebase has 2 steps. `ver` stands for HEAD + index id: every
//     change on disk bumps it, so the shell's expected-state check is
//     `disk.ver == expect`.
//   * A git run (rebase start, --continue, --skip, --abort, push) is one
//     atomic step: its cancellation is deferred (rebase::is_sequencer) or the
//     core ignores the cancel (step.rs cancel / is_conflict_flow).
//   * The outside rebase start is two steps, as in git: the state directory
//     appears (with head-name and orig-head), then HEAD is detached.
//   * The undo stack is only followed for the rebase's own point
//     (`undo`: Recording, Taken, kept, pruned).
//   * The head target check of settle_rebase's `Done` arm always holds (no
//     action switches branches).
module rebase_flow {
  // ---------------------------------------------------------------- disk
  type DPhase = DClean | DRebasing | DMerging
  // origin: 0 none, 1 the app's branch, 2 another branch (outside rebase).
  // detached: HEAD is detached (a rebase checked out `onto`).
  type Disk = {
    phase: DPhase, origin: int, step: int, conflict: bool, edit: bool,
    detached: bool, ver: int,
  }
  pure val TOTAL = 2

  // ---------------------------------------------------------------- core
  type Run = Starting | Resuming
  type Intent = IRun | IAbortAtPause
  type Finish = FCompleted | FAborted | FFailed
  // crates/core/src/rebase.rs RebaseState. `intent` lives in a separate
  // field of App and only means something in RRunning and RReading.
  type RState =
    | RIdle | REditing | RQueued
    | RRunning(Run)
    | RReading(Finish)
    | RPaused | RDone | RAborted
  type Kind = KRebase | KContinue | KSkip | KAbort | KPush
  // A queued or running request. `op`/`step`/`origin` are the Operation the
  // core planned from the snapshot (conflict.rs Operation::Rebase{step}) and
  // the origin a GuardedRebase carries; `guarded` is resume_rebase's
  // conversion; `expect` is the Expect the dispatch handed to the shell.
  type OpK = ONone | ORebase | OMerge
  type Req = { kind: Kind, op: OpK, step: int, origin: int, guarded: bool, expect: int }
  type Freshness = Fresh | Pending(int) | Failed(int)
  type Undo = UIdle | URecording | UTaken | UKept | UPruned
  type Outcome = OSucceeded | OFailed | OCancelled
  type App = {
    rebase: RState, intent: Intent,
    snap: Disk, applied: int, nextRead: int, fresh: Freshness,
    queue: List[Req],
    running: List[Req],     // empty or one: state.ops.running
    undo: Undo,
    notice: str,
  }

  // ---------------------------------------------------------------- shell
  type JStage = JStart | JChecked | JRechecked | JRan(Outcome)
  type Job = { req: Req, stage: JStage }

  // ---------------------------------------------------------------- vars
  var disk: Disk
  var app: App
  var job: List[Job]                 // the shell's running job, empty or one
  var readsRequested: Set[int]       // Command::ReadState not yet executed
  var readsCaptured: Set[(int, Disk)] // read_state done, StateRead not yet delivered
  var watcherPending: bool           // disk changed, DiskChanged not yet delivered
  var outsideBudget: int
  // Bound on user requests and failed reads per run (a search bound, not
  // code: it keeps random simulation from drowning in user noise).
  var userBudget: int
  // Ghosts (never read by the modelled code).
  var abortWanted: bool              // AbortRequested while Running/Reading
  var controlMismatch: bool          // a git control ran on another step/origin than planned
  var movedUntargeted: bool          // a git run moved a branch other than the one planned
  var pushedWhileRebasing: bool      // a push ran while a rebase was in progress on disk
  var lastAction: str

  pure val clean: Disk = { phase: DClean, origin: 0, step: 0, conflict: false, edit: false, detached: false, ver: 0 }

  action init = all {
    disk' = clean,
    app' = {
      // step.rs open(): the first full read is requested at once (read ids
      // are shifted by one: 0 here means Snapshot::NotRead).
      rebase: RIdle, intent: IRun, snap: clean, applied: 0, nextRead: 2,
      fresh: Pending(1), queue: [], running: [], undo: UIdle, notice: "",
    },
    job' = [],
    readsRequested' = Set(1),
    readsCaptured' = Set(),
    watcherPending' = false,
    outsideBudget' = 2,
    userBudget' = 6,
    abortWanted' = false,
    controlMismatch' = false,
    movedUntargeted' = false,
    pushedWhileRebasing' = false,
    lastAction' = "init",
  }

  // ---------------------------------------------------------------- helpers
  // Phase::operation (conflict.rs) on a disk record.
  pure def operationOf(d: Disk): OpK = match d.phase {
    | DClean => ONone
    | DRebasing => ORebase
    | DMerging => OMerge
  }
  // check_operation: same operation and, for a rebase, the same step.
  pure def sameOperation(d: Disk, r: Req): bool =
    operationOf(d) == r.op and (r.op != ORebase or d.step == r.step)

  // step.rs request_read: hands out the next read id.
  pure def requestRead(a: App): App =
    { ...a, nextRead: a.nextRead + 1, fresh: Pending(a.nextRead) }

  // step.rs Phase.allows_local_writes for this model's phases.
  pure def allowsLocalWrites(d: Disk): bool = d.phase == DClean

  // step.rs dispatch, one loop iteration. Returns the app and the job the
  // RunGit command starts (empty when nothing starts).
  pure def dispatchOnce(a: App, d: Disk): (App, List[Job]) =
    if (a.running.length() > 0 or a.queue.length() == 0 or a.fresh != Fresh) (a, [])
    else
      val r0 = a.queue.head()
      val rest = a.queue.tail()
      val exp = a.snap.ver   // Expect { head, index } from the fresh disk
      val r = { ...r0, expect: exp }
      val a1 = { ...a, queue: rest }
      match r.kind {
        | KRebase =>
          // dispatch: WriteRequest::InteractiveRebase
          if (a.snap.phase != DClean)
            ({ ...a1, rebase: REditing, notice: "Refused(RepoBusy)" }, [])
          else
            ({ ...a1, rebase: RRunning(Starting), intent: IRun, undo: URecording,
               running: [r] }, [{ req: r, stage: JStart }])
        | KPush =>
          // dispatch: WriteRequest::Push (still_on + allows_local_writes)
          if (not(allowsLocalWrites(a.snap)) or a.snap.detached)
            ({ ...a1, notice: "Refused(RepoBusy)" }, [])
          else ({ ...a1, running: [r] }, [{ req: r, stage: JStart }])
        | _ =>
          // dispatch: Continue / Skip / Abort; conflict::plan_* on the fresh disk
          val planned =
            if (not(sameOperation(a.snap, r))) "PhaseChanged"
            else if (r.kind == KContinue and a.snap.conflict) "Unresolved"
            else if (r.kind == KSkip and r.op != ORebase) "SkipNotAvailable"
            else "ok"
          if (planned != "ok") ({ ...a1, notice: planned }, [])
          else
            // resume_rebase: only a Rebase operation while Paused is guarded.
            if (r.op == ORebase and a.rebase == RPaused)
              val g = { ...r, guarded: true, origin: 1 }
              ({ ...a1, rebase: RRunning(Resuming), intent: IRun, running: [g] },
               [{ req: g, stage: JStart }])
            else ({ ...a1, running: [r] }, [{ req: r, stage: JStart }])
      }

  // dispatch loops while nothing runs: at most as many iterations as queued
  // requests (the queue is bounded by 2 in this model).
  pure def dispatch(a: App, d: Disk): (App, List[Job]) =
    val s1 = dispatchOnce(a, d)
    if (s1._2.length() > 0) s1
    else
      val s2 = dispatchOnce(s1._1, d)
      if (s2._2.length() > 0) s2 else dispatchOnce(s2._1, d)

  // step.rs settle_rebase, on the snapshot just applied.
  pure def settleRebase(a: App): App =
    val d = a.snap
    val matchesOrigin = d.phase == DRebasing and d.origin == 1
    match a.rebase {
      | RReading(finish) =>
        if (matchesOrigin)
          if (a.intent == IAbortAtPause)
            // requested_abort = disk.phase.operation(); enqueue_front Abort
            { ...a, rebase: RPaused,
              queue: [{ kind: KAbort, op: operationOf(d), step: d.step, origin: d.origin,
                        guarded: false, expect: 0 }].concat(a.queue) }
          else { ...a, rebase: RPaused }
        else if (finish == FCompleted and d.phase == DClean)
          { ...a, rebase: RDone, undo: UKept }
        else if (finish == FAborted) { ...a, rebase: RAborted, undo: UPruned }
        else { ...a, rebase: RIdle, undo: UPruned }
      | RPaused =>
        if (not(matchesOrigin)) { ...a, rebase: RIdle, undo: UPruned } else a
      | _ => a
    }

  // step.rs apply_read.
  pure def applyRead(a: App, id: int, d: Disk): App =
    if (id >= a.nextRead or id <= a.applied) a
    else
      val a1 = { ...a, snap: d, applied: id }
      match a.fresh {
        | Fresh => a1
        | Pending(latest) =>
          if (id >= latest) settleRebase({ ...a1, fresh: Fresh }) else a1
        | Failed(latest) =>
          if (id >= latest) settleRebase({ ...a1, fresh: Fresh }) else a1
      }

  // A core step ends with dispatch; a RunGit starts a shell job.
  pure val userEvents = Set("userEditPlan", "userStartRebase", "userAbort", "userContinue",
    "userSkip", "userForcePush", "userCancelQueued", "userRefresh", "readFailed")
  // `baseJob` is the shell job after the event (OpFinished ends it).
  action coreStepJ(a: App, name: str, baseJob: List[Job]): bool = {
    val r = dispatch(a, disk)
    val cost = if (userEvents.contains(name)) 1 else 0
    all {
      userBudget >= cost,
      userBudget' = userBudget - cost,
      app' = r._1,
      job' = if (r._2.length() > 0) r._2 else baseJob,
      lastAction' = name,
    }
  }
  action coreStep(a: App, name: str): bool = coreStepJ(a, name, job)

  // ---------------------------------------------------------------- user
  // step.rs Event::RebasePlanEdited (Idle/Done/Aborted and a Clean snapshot).
  action userEditPlan = all {
    app.rebase.in(Set(RIdle, RDone, RAborted)),
    app.applied > 0,
    coreStep(
      if (app.snap.phase == DClean) { ...app, rebase: REditing }
      else { ...app, notice: "Refused(RepoBusy)" }, "userEditPlan"),
    disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideBudget' = outsideBudget,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
  }

  // step.rs Event::RebaseStartRequested.
  action userStartRebase = all {
    app.rebase == REditing,
    app.queue.length() < 2,
    coreStep({ ...app, rebase: RQueued,
               queue: app.queue.append({ kind: KRebase, op: ONone, step: 0, origin: 1,
                                         guarded: false, expect: 0 }) }, "userStartRebase"),
    disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideBudget' = outsideBudget,
    abortWanted' = false,   // ghost: a new run, a new intent
    controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
  }

  // step.rs request_conflict: the operation comes from the snapshot (fresh
  // or not); the plan is checked again at dispatch.
  pure def requestConflict(a: App, k: Kind): App =
    val op = operationOf(a.snap)
    if (a.applied == 0) { ...a, notice: "Refused(NotRead)" }
    else if (op == ONone) { ...a, notice: "Refused(NotInProgress)" }
    else if (k == KSkip and op != ORebase) { ...a, notice: "Refused(SkipNotAvailable)" }
    else { ...a, queue: a.queue.append({ kind: k, op: op, step: a.snap.step,
                                          origin: a.snap.origin, guarded: false, expect: 0 }) }

  // step.rs Event::AbortRequested.
  action userAbort = all {
    app.queue.length() < 2,
    val a = app
    val nxt = match a.rebase {
      | REditing => { ...a, rebase: RAborted }
      // cancel(op) of the queued rebase: removed, RebaseState::Aborted.
      | RQueued => { ...a, rebase: RAborted,
                     queue: a.queue.select(r => r.kind != KRebase),
                     notice: "OpEnded(Cancelled)" }
      | RRunning(_) => { ...a, intent: IAbortAtPause }
      | RReading(_) => { ...a, intent: IAbortAtPause }
      | _ => requestConflict(a, KAbort)
    }
    coreStep(nxt, "userAbort"),
    abortWanted' = (abortWanted or (match app.rebase { | RRunning(_) => true | RReading(_) => true | _ => false })),
    disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideBudget' = outsideBudget,
    controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
  }

  // step.rs Event::ContinueRequested / Event::SkipRequested.
  action userControl(k: Kind): bool = all {
    app.queue.length() < 2,
    coreStep(requestConflict(app, k), if (k == KContinue) "userContinue" else "userSkip"),
    disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideBudget' = outsideBudget,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
  }

  // step.rs request_push (force: the lease is taken from the snapshot):
  // checked_out needs a branch HEAD.
  action userForcePush = all {
    app.queue.length() < 2,
    app.applied > 0,
    coreStep(
      if (app.snap.detached) { ...app, notice: "Refused(NoBranch)" }
      else { ...app, queue: app.queue.append({ kind: KPush, op: ONone, step: 0, origin: 0,
                                               guarded: false, expect: 0 }) },
      "userForcePush"),
    disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideBudget' = outsideBudget,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
  }

  // step.rs Event::OpCancelRequested on the first queued op (a running
  // rebase or control is never killed: cancel() returns early for
  // is_conflict_flow; the shell defers it for a sequencer).
  action userCancelQueued = all {
    app.queue.length() > 0,
    val r = app.queue.head()
    coreStep({ ...app, queue: app.queue.tail(), notice: "OpEnded(Cancelled)",
               rebase: if (r.kind == KRebase and app.rebase == RQueued) RAborted else app.rebase },
             "userCancelQueued"),
    disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideBudget' = outsideBudget,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
  }

  // ---------------------------------------------------------------- shell
  // app/src/session.rs exec_all + SnapshotForUndo: the snapshot's
  // UndoSnapshotTaken reaches the core before the run starts (the gate).
  action shellUndoSnapshot = all {
    app.undo == URecording,
    job.length() > 0, job[0].stage == JStart, job[0].req.kind == KRebase,
    coreStep({ ...app, undo: UTaken }, "shellUndoSnapshot"),
    disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideBudget' = outsideBudget,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
  }

  // shell/rebase.rs check, as called by runner.rs Job::execute, on the disk
  // as it is now (with the precondition::check before it: HEAD, index).
  pure def shellChecks(d: Disk, r: Req): bool =
    d.ver == r.expect and
    match r.kind {
      | KRebase => d.phase == DClean
      | KPush => true
      | _ =>
        if (r.op == ORebase)
          d.phase == DRebasing and d.step == r.step and (not(r.guarded) or d.origin == r.origin)
        else true   // merge: no extra check
    }

  // runner.rs Job::execute: precondition::check, check_refs, rebase::check.
  action shellCheck = all {
    job.length() > 0, job[0].stage == JStart,
    // the session gate: a rebase waits for its snapshot
    not(job[0].req.kind == KRebase and app.undo == URecording),
    val j = job[0]
    job' = [{ ...j, stage: if (shellChecks(disk, j.req)) JChecked else JRan(OFailed) }],
    app' = app, disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideBudget' = outsideBudget,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
    userBudget' = userBudget,
    lastAction' = "shellCheck",
  }

  // runner.rs Job::run_one: for a sequencer, precondition::check again just
  // before run_child (HEAD, index, index.lock; not the step or origin).
  action shellRecheck = all {
    job.length() > 0, job[0].stage == JChecked,
    val j = job[0]
    val seq = j.req.kind == KRebase or j.req.op == ORebase
    job' = [{ ...j, stage: if (not(seq) or disk.ver == j.req.expect) JRechecked else JRan(OFailed) }],
    app' = app, disk' = disk, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideBudget' = outsideBudget,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
    userBudget' = userBudget,
    lastAction' = "shellRecheck",
  }

  // git replays from step `from` on: each step either stops (conflict or
  // edit) or applies; past the last step the rebase completes and the
  // origin branch moves. `stop` picks the first step that stops (0: none).
  pure def replay(d: Disk, origin: int, first: int, stop: int, conflict: bool): Disk =
    if (stop >= first and stop <= TOTAL)
      { phase: DRebasing, origin: origin, step: stop, conflict: conflict, edit: not(conflict),
        detached: true, ver: d.ver + 1 }
    else { ...clean, ver: d.ver + 1 }

  // The git process of the job, one atomic step (cancel deferred/ignored).
  // `stop`/`conflict` are git's nondeterministic outcome.
  action gitRun(stop: int, conflict: bool): bool = all {
    job.length() > 0, job[0].stage == JRechecked,
    val j = job[0]
    val r = j.req
    val d = disk
    // (new disk, outcome, moved origin or 0)
    val res: (Disk, Outcome, int) = match r.kind {
      | KRebase =>
        // `git rebase -i` from a clean disk, on the app's branch (origin 1).
        val nd = replay(d, 1, 1, stop, conflict)
        (nd, if (nd.phase == DRebasing and nd.conflict) OFailed else OSucceeded,
         if (nd.phase == DClean) 1 else 0)
      | KPush => (d, OSucceeded, 0)
      | KAbort =>
        if (d.phase == DClean) (d, OFailed, 0)
        else ({ ...clean, ver: d.ver + 1 }, OSucceeded, 0)
      | KContinue =>
        if (d.phase == DClean or d.conflict) (d, OFailed, 0)
        else if (d.phase == DMerging) ({ ...clean, ver: d.ver + 1 }, OSucceeded, 0)
        else
          val nd = replay(d, d.origin, d.step + 1, stop, conflict)
          (nd, if (nd.phase == DRebasing and nd.conflict) OFailed else OSucceeded,
           if (nd.phase == DClean) d.origin else 0)
      | KSkip =>
        if (d.phase != DRebasing) (d, OFailed, 0)
        else
          val nd = replay(d, d.origin, d.step + 1, stop, conflict)
          (nd, if (nd.phase == DRebasing and nd.conflict) OFailed else OSucceeded,
           if (nd.phase == DClean) d.origin else 0)
    }
    all {
      stop.in(0.to(TOTAL)),
      disk' = res._1,
      job' = [{ ...j, stage: JRan(res._2) }],
      watcherPending' = (watcherPending or res._1 != d),
      controlMismatch' = (controlMismatch or
        (r.op == ORebase and (d.phase != DRebasing or d.step != r.step or d.origin != r.origin))),
      movedUntargeted' = (movedUntargeted or (res._3 != 0 and res._3 != r.origin)),
      pushedWhileRebasing' = (pushedWhileRebasing or (r.kind == KPush and d.phase != DClean)),
      app' = app, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
      outsideBudget' = outsideBudget, abortWanted' = abortWanted,
      userBudget' = userBudget,
    lastAction' = "gitRun",
    }
  }

  // step.rs Event::OpFinished: finish_rebase (while Running) or
  // finish_undo, the notice, request_read, dispatch.
  action opFinished = all {
    job.length() > 0,
    val j = job[0]
    val outcome = match j.stage { | JRan(o) => o | _ => OFailed }
    val isRan = match j.stage { | JRan(_) => true | _ => false }
    val a = app
    val afterRebase = match a.rebase {
      | RRunning(rn) =>
        // finish_rebase
        if (rn == Starting and a.undo != UTaken) { ...a, rebase: RIdle, undo: UPruned }
        else
          val finish =
            if (outcome == OSucceeded and j.req.kind == KAbort) FAborted
            else if (outcome == OSucceeded) FCompleted else FFailed
          { ...a, rebase: RReading(finish) }
      | _ => a
    }
    val a2 = requestRead({ ...afterRebase, running: [],
                           notice: if (outcome == OSucceeded) "OpEnded(Succeeded)" else "OpEnded(Failed)" })
    all {
      isRan,
      coreStepJ(a2, "opFinished", []),
      readsRequested' = readsRequested.union(Set(a.nextRead)),
      disk' = disk, readsCaptured' = readsCaptured,
      watcherPending' = watcherPending, outsideBudget' = outsideBudget,
      abortWanted' = abortWanted, controlMismatch' = controlMismatch,
      movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
    }
  }

  // read.rs read_state: the shell reads disk for one requested read.
  action shellRead(id: int): bool = all {
    readsRequested.contains(id),
    readsRequested' = readsRequested.exclude(Set(id)),
    readsCaptured' = readsCaptured.union(Set((id, disk))),
    app' = app, disk' = disk, job' = job,
    watcherPending' = watcherPending, outsideBudget' = outsideBudget,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
    userBudget' = userBudget,
    lastAction' = "shellRead",
  }

  // step.rs Event::StateRead -> apply_read (settle_rebase), then dispatch.
  action stateRead(c: (int, Disk)): bool = all {
    readsCaptured.contains(c),
    readsCaptured' = readsCaptured.exclude(Set(c)),
    // settle_rebase clears the intent's effect: the Abort it queued answers
    // the user's AbortRequested.
    val a1 = applyRead(app, c._1, c._2)
    all {
      coreStep(a1, "stateRead"),
      abortWanted' = (abortWanted and not(a1.queue.select(r => r.kind == KAbort).length() > 0
                                         and app.queue.select(r => r.kind == KAbort).length() == 0)),
    },
    disk' = disk, readsRequested' = readsRequested,
    watcherPending' = watcherPending, outsideBudget' = outsideBudget,
    controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
  }

  // step.rs Event::ReadFailed for a requested read.
  action readFailed(id: int): bool = all {
    readsRequested.contains(id),
    readsRequested' = readsRequested.exclude(Set(id)),
    val a1 = match app.fresh {
      | Pending(latest) => if (latest == id) { ...app, fresh: Failed(id), notice: "ReadFailed" } else app
      | _ => app
    }
    coreStep(a1, "readFailed"),
    disk' = disk, readsCaptured' = readsCaptured,
    watcherPending' = watcherPending, outsideBudget' = outsideBudget,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
  }

  // watch.rs -> Event::DiskChanged -> request_read.
  action watcherEvent = all {
    watcherPending,
    watcherPending' = false,
    coreStep(requestRead(app), "watcherEvent"),
    readsRequested' = readsRequested.union(Set(app.nextRead)),
    disk' = disk, readsCaptured' = readsCaptured, outsideBudget' = outsideBudget,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
  }

  // Event::RefreshRequested (the user's way out of a failed read).
  action userRefresh = all {
    app.fresh != Fresh,
    coreStep(requestRead(app), "userRefresh"),
    readsRequested' = readsRequested.union(Set(app.nextRead)),
    disk' = disk, readsCaptured' = readsCaptured, outsideBudget' = outsideBudget,
    watcherPending' = watcherPending,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
  }

  // ---------------------------------------------------------------- outside git
  action outsideChange(nd: Disk, name: str): bool = all {
    outsideBudget > 0,
    // An outside git may run at any job stage before `gitRun`, including
    // between the shell's last check and the spawn (runner.rs run_one:
    // precondition::check, then run_child). Concurrency with the app's own
    // git process is not modelled: `gitRun` is atomic.
    disk' = { ...nd, ver: disk.ver + 1 },
    outsideBudget' = outsideBudget - 1,
    watcherPending' = true,
    app' = app, job' = job, readsRequested' = readsRequested, readsCaptured' = readsCaptured,
    abortWanted' = abortWanted, controlMismatch' = controlMismatch,
    movedUntargeted' = movedUntargeted, pushedWhileRebasing' = pushedWhileRebasing,
    userBudget' = userBudget,
    lastAction' = name,
  }

  action outsideContinue(stop: int, conflict: bool): bool = all {
    disk.phase == DRebasing, not(disk.conflict), stop.in(0.to(TOTAL)),
    outsideChange(replay(disk, disk.origin, disk.step + 1, stop, conflict), "outsideContinue"),
  }
  action outsideSkip(stop: int, conflict: bool): bool = all {
    disk.phase == DRebasing, stop.in(0.to(TOTAL)),
    outsideChange(replay(disk, disk.origin, disk.step + 1, stop, conflict), "outsideSkip"),
  }
  action outsideResolve = all {
    disk.phase != DClean, disk.conflict,
    outsideChange({ ...disk, conflict: false }, "outsideResolve"),
  }
  action outsideAbort = all {
    disk.phase != DClean,
    outsideChange(clean, "outsideAbort"),
  }
  // `git rebase` on branch 2 (after a checkout of it), step one: the state
  // directory with head-name and orig-head; HEAD not yet detached.
  action outsideRebaseDir = all {
    disk.phase == DClean,
    outsideChange({ ...clean, phase: DRebasing, origin: 2, step: 1, conflict: false }, "outsideRebaseDir"),
  }
  // step two: HEAD detached onto `onto`; the rebase then stops at step 1.
  action outsideRebaseDetach(conflict: bool): bool = all {
    disk.phase == DRebasing, not(disk.detached),
    outsideChange({ ...disk, detached: true, conflict: conflict, edit: not(conflict) }, "outsideRebaseDetach"),
  }
  action outsideMerge = all {
    disk.phase == DClean,
    outsideChange({ ...clean, phase: DMerging, conflict: true }, "outsideMerge"),
  }

  action step = any {
    userEditPlan, userStartRebase, userAbort,
    userControl(KContinue), userControl(KSkip),
    userForcePush, userCancelQueued,
    shellUndoSnapshot, shellCheck, shellRecheck,
    nondet stop = 0.to(TOTAL).oneOf()
    nondet conflict = Bool.oneOf()
    gitRun(stop, conflict),
    opFinished,
    nondet id = readsRequested.union(Set(0)).oneOf()
    shellRead(id),
    nondet c = readsCaptured.union(Set((0, clean))).oneOf()
    stateRead(c),
    nondet fid = readsRequested.union(Set(0)).oneOf()
    readFailed(fid),
    watcherEvent, userRefresh,
    nondet ostop = 0.to(TOTAL).oneOf()
    nondet oconflict = Bool.oneOf()
    any {
      outsideContinue(ostop, oconflict), outsideSkip(ostop, oconflict),
      outsideResolve, outsideAbort, outsideRebaseDir, outsideRebaseDetach(oconflict),
      outsideMerge,
    },
  }

  // ---------------------------------------------------------------- invariants
  // Nothing of ours is writing, no watcher event is pending and the newest
  // read has landed.
  val settled = app.fresh == Fresh and not(watcherPending) and readsRequested == Set()
    and readsCaptured == Set()

  // Law 11: after the next watcher event (and its read) the app's phase is
  // the phase derived from disk, including after an outside continue/abort.
  val law11PhaseIsDisk = settled implies (app.snap == disk)

  // Law 11 for the app's own rebase lifecycle: the app never believes its
  // rebase is paused when disk says it is not.
  val pausedOnlyIfDiskPaused =
    (settled and app.rebase == RPaused) implies (disk.phase == DRebasing and disk.origin == 1)

  // No RebaseState that can never be left: Running has the op that ends it,
  // Reading has a read (or a failed read, left by Refresh) to settle it,
  // Queued has its request in the queue.
  val runningHasOp = (match app.rebase { | RRunning(_) => true | _ => false })
    implies (app.running.length() == 1 and job.length() == 1)
  val readingHasRead = (match app.rebase { | RReading(_) => true | _ => false })
    implies (app.fresh != Fresh)
  val queuedHasRequest = app.rebase == RQueued
    implies app.queue.select(r => r.kind == KRebase).length() == 1

  // An Abort the user asked for while the rebase was running is not lost
  // when the rebase pauses.
  val abortNotLost = (abortWanted and settled and job.length() == 0 and app.queue.length() == 0)
    implies not(disk.phase == DRebasing and disk.origin == 1)

  // Conflict-flow controls land on the step (and rebase) the user saw: a
  // double click must not skip two commits (conflict.rs Operation).
  val controlOnSeenStep = not(controlMismatch)

  // Law 9: no git run of ours moves a branch other than the one planned.
  val law9OnlyTargetMoves = not(movedUntargeted)

  // Law 10: a paused (or starting) rebase is never pushed.
  val law10NoPushWhileRebasing = not(pushedWhileRebasing)

  // Reachability witnesses (expected to be violated: they show the
  // simulator reaches the states the invariants talk about).
  val witnessPaused = app.rebase != RPaused
  val witnessDone = app.rebase != RDone
  val witnessGuardedRan = not(job.length() > 0 and job[0].req.guarded
                              and (match job[0].stage { | JRan(_) => true | _ => false }))
  val witnessAutoAbort = not(abortWanted and app.rebase == RPaused)

  val allInvariants = law11PhaseIsDisk and pausedOnlyIfDiskPaused and runningHasOp
    and readingHasRead and queuedHasRequest and abortNotLost and controlOnSeenStep
    and law9OnlyTargetMoves and law10NoPushWhileRebasing

  // ---------------------------------------------------------------- deeper starting points
  // Random simulation from `init` rarely reaches a paused app rebase (it
  // takes ~16 exact steps). These initial states are reached from `init`
  // by the `run` tests below (`quint test`), so starting there loses
  // nothing; they only spend the simulator's steps where the flow is.
  pure def pausedDisk(conflict: bool): Disk =
    { phase: DRebasing, origin: 1, step: 1, conflict: conflict, edit: not(conflict),
      detached: true, ver: 1 }
  action initFrom(a: App, d: Disk): bool = all {
    disk' = d, app' = a, job' = [], readsRequested' = Set(), readsCaptured' = Set(),
    watcherPending' = false, outsideBudget' = 2, userBudget' = 6,
    abortWanted' = false, controlMismatch' = false, movedUntargeted' = false,
    pushedWhileRebasing' = false, lastAction' = "init",
  }
  pure def appAt(r: RState, d: Disk, applied: int, undo: Undo): App =
    { rebase: r, intent: IRun, snap: d, applied: applied, nextRead: applied + 1,
      fresh: Fresh, queue: [], running: [], undo: undo, notice: "" }
  // The app's rebase paused on an edit (or a conflict), snapshot fresh.
  action initPausedEdit = initFrom(appAt(RPaused, pausedDisk(false), 3, UTaken), pausedDisk(false))
  action initPausedConflict = initFrom(appAt(RPaused, pausedDisk(true), 3, UTaken), pausedDisk(true))
  // The interactive-rebase editor is open on a clean repo.
  action initEditing = initFrom(appAt(REditing, clean, 1, UIdle), clean)

  // Reachability of the starting points, and the guarded continue path.
  run pausedEditReachableTest =
    init.then(shellRead(1)).then(stateRead((1, clean))).then(userEditPlan)
    .expect(app == appAt(REditing, clean, 1, UIdle))
    .then(userStartRebase).then(shellUndoSnapshot).then(shellCheck).then(shellRecheck)
    .then(gitRun(1, false)).then(opFinished).expect(app.rebase == RReading(FCompleted))
    .then(shellRead(2))
    .then(all { stateRead(readsCaptured.filter(c => c._1 == 2).getOnlyElement()) })
    .then(watcherEvent).then(shellRead(3))
    .then(all { stateRead(readsCaptured.filter(c => c._1 == 3).getOnlyElement()) })
    .expect(app == { ...appAt(RPaused, pausedDisk(false), 3, UTaken), notice: "OpEnded(Succeeded)" }
            and disk == pausedDisk(false))
    .then(userControl(KContinue)).expect(job.length() == 1 and job[0].req.guarded)
    .then(shellCheck).then(shellRecheck).then(gitRun(0, false)).expect(disk.phase == DClean)
    .then(opFinished).expect(job.length() == 0 and app.rebase == RReading(FCompleted))

  run pausedConflictReachableTest =
    init.then(shellRead(1)).then(stateRead((1, clean))).then(userEditPlan)
    .then(userStartRebase).then(shellUndoSnapshot).then(shellCheck).then(shellRecheck)
    .then(gitRun(1, true)).then(opFinished).expect(app.rebase == RReading(FFailed))
    .then(shellRead(2))
    .then(all { stateRead(readsCaptured.filter(c => c._1 == 2).getOnlyElement()) })
    .then(watcherEvent).then(shellRead(3))
    .then(all { stateRead(readsCaptured.filter(c => c._1 == 3).getOnlyElement()) })
    .expect(app == { ...appAt(RPaused, pausedDisk(true), 3, UTaken), notice: "OpEnded(Failed)" }
            and disk == pausedDisk(true))

  // Abort pressed while the rebase runs: the pause is followed by an Abort.
  run abortAtPauseTest =
    init.then(shellRead(1)).then(stateRead((1, clean))).then(userEditPlan)
    .then(userStartRebase).then(shellUndoSnapshot).then(userAbort)
    .expect(app.intent == IAbortAtPause)
    .then(shellCheck).then(shellRecheck).then(gitRun(1, true)).then(opFinished)
    .then(shellRead(2))
    .then(all { stateRead(readsCaptured.filter(c => c._1 == 2).getOnlyElement()) })
    .expect(app.rebase == RRunning(Resuming) and job.length() == 1 and job[0].req.kind == KAbort)
}
