// Coverage record (docs/spec/verification.md, "Coverage records"):
// covers:
//   crates/core/src/step.rs: step (Event::NoticeDismissed, Event::ReadFailed,
//     Event::StateRead -> apply_read, Event::DiskChanged, Event::OpFinished,
//     Event::OpCancelRequested -> cancel), refuse_because, enqueue,
//     enqueue_front, retries_after_collision, request_read, dispatch (only its
//     "fresh snapshot, lock free, pop the head" part);
//   crates/core/src/state.rs: RepoState::notice, Notice, OpQueue::retry,
//     Freshness, LockState;
//   crates/app/src/session.rs: RepoSession::deliver, RepoSession::pump (a
//     batch of shell events is delivered in one update, observers run once);
//   crates/app/src/repo_view.rs: RepoView::session_changed (the notice,
//     `stuck`, `seen_notice`, `named_op`, `finishing_op`, `read_failed` part),
//     stays_until_dismissed, show_success, arm_success_timer, hover_success,
//     clear_success, dismiss, Render::render (which notice banner is drawn);
//   crates/app/src/linger.rs: Linger::set and its timer callback;
//   crates/app/src/sync_view.rs: SyncStrip::session_changed (lock_held),
//     SyncStrip::send (rejected-push Dismiss), while_busy (cancel);
//   crates/app/src/sync.rs: lock_to_offer, what, done;
//   crates/app/src/branch_panel.rs: BranchPanel::deliver (NoticeDismissed
//     then the event, in one update).
// sync: unconfirmed (written against 2c212fac4553d7efa27a893f60d82b07cbe0f4bd; read, not run, for crates/app)
//
// Exploratory model for F1 area C: notices and banners. Not a CI model.
//
// Abstractions (each one a choice, stated so a reviewer can check it):
//   * Operation kinds: Stage (a whole-file stage or unstage: FileRequest or
//     Files, the only kind `retries_after_collision` accepts), Fetch and Push
//     (network, `sync::what`/`sync::done` name them, cancel is offered),
//     Branch (a branch-panel write: no name, no success banner, no cancel
//     button). Hunk patches, commits, rebase and the conflict flow are left
//     out; `RebaseState` stays Idle, so `finish_rebase` never runs.
//   * Only the newest requested read lands or fails. An older read is ignored
//     for the notice by the code (`ReadFailed` checks `latest == read`) and
//     does not make the snapshot fresh (`apply_read`), so leaving it out
//     loses no notice transition; it may refresh `snapshot.lock` early, which
//     is not modelled.
//   * `Notice::ReadFailed { read }` is modelled without its read id. The id
//     only matters to `seen_notice`, and a ReadFailed is never `stuck`.
//   * All refusals are one value `Refused` (equal values, as two identical
//     `Notice::Refused` are in the code), produced by `refuse_because` from
//     any user request (empty patch, bad branch name, ...). Refusals that
//     `dispatch` makes for queued ops are not modelled.
//   * Timers (`Linger` GRACE = 2 s, SUCCESS_TTL = 5 s) are events that may fire
//     any time while armed. A dropped gpui Task never fires.
//   * The three observers (RepoView, SyncStrip, CommitBox) run in one effect
//     flush after an update; they touch disjoint state, so `observe` is one
//     step. No user input or timer runs between an update and its flush.
//   * Pointer: `pointerOn` is "the pointer is on the success banner"; it is
//     reset when the banner goes away. gpui calls `on_hover` only when the
//     hover state of the element ("success-banner") changes.

module notices {
  // ---------------------------------------------------------------- types

  type Op = { id: int, kind: str }
  type Run = { id: int, kind: str, cancelling: bool }
  // tag: None | Refused | Ok | Failed | Collision | Cancelled | ReadFailed |
  //      PushRejected. Ok/Failed/Collision/Cancelled are Notice::OpEnded with
  //      that OpOutcome (Collision = Failed with ErrorClass::PreconditionChanged).
  type Notice = { tag: str, op: int }

  // crates/core/src/state.rs: RepoState, the parts that matter here.
  type Core = {
    nextOp: int,         // OpQueue::next
    queue: List[Op],     // OpQueue::queued
    running: Run,        // OpQueue::running (id -1: None)
    retry: int,          // OpQueue::retry (-1: None)
    fresh: str,          // Reads::freshness: Fresh | Pending | Failed
    snapLock: bool,      // snapshot disk.lock == HeldByOther
    notice: Notice,      // RepoState::notice
  }

  // crates/app/src/repo_view.rs RepoView fields, linger.rs Linger,
  // sync_view.rs SyncStrip::lock_held.
  type App = {
    seen: Notice,        // RepoView::seen_notice
    stuck: Notice,       // RepoView::stuck (tag None: None)
    namedOp: int,        // RepoView::named_op id (-1: None)
    finishing: int,      // RepoView::finishing_op id (-1: None)
    success: int,        // RepoView::success: Finished(text of op) (-1: None)
    successTimer: bool,  // RepoView::success_timer is Some
    hovered: bool,       // RepoView::success_hovered
    pointerOn: bool,     // environment: pointer on the success banner
    rlShown: bool,       // RepoView::read_failed.shown
    rlTimer: bool,       // RepoView::read_failed.timer is Some
    llShown: bool,       // SyncStrip::lock_held.shown
    llTimer: bool,       // SyncStrip::lock_held.timer is Some
  }

  // History, for the invariants only (not in the code).
  type Ghost = {
    owed: Notice,        // newest error/refusal/cancel not dismissed on its banner
    quiet: bool,         // the user dismissed the notice banner; no new notice since
    userOps: Set[int],   // ops the user asked for
    retryIds: Set[int],  // ops made by OpQueue::retry
    okOps: Set[int],     // ops that finished Succeeded
    unreported: Set[int],// retries that collided again without a notice
  }

  // How the update that is being processed came about.
  //   Idle: no update pending; user input and timers may run.
  //   Mid: inside BranchPanel::deliver, between its two `deliver` calls.
  //   ObserveUser / ObserveShell: an update ended, the effect flush is due.
  //     More shell events of the same batch (RepoSession::pump) may still be
  //     delivered before it in ObserveShell.
  // started / readIssued: an op was started / a read requested in this
  // update; its result cannot be in the same batch (it did not exist when
  // the batch was collected).
  type Ui = { mode: str, started: bool, readIssued: bool }

  pure val NONE: Notice = { tag: "None", op: -1 }
  pure val NO_RUN: Run = { id: -1, kind: "", cancelling: false }
  pure val MAX_OPS: int = 3
  pure val KINDS: Set[str] = Set("Stage", "Fetch", "Push")
  pure val ENDED: Set[str] = Set("Ok", "Failed", "Collision", "Cancelled")
  pure val NO_OPS: Set[int] = Set()

  var core: Core
  var app: App
  var ghost: Ghost
  var ui: Ui
  // environment: another process holds index.lock on disk
  var diskLock: bool

  // ------------------------------------------------------ core (pure step)

  // crates/app/src/repo_view.rs: stays_until_dismissed (an error, cancel or
  // refusal; OpEnded Succeeded has no message, ReadFailed and PushRejected
  // are excluded).
  pure def isErr(n: Notice): bool = Set("Refused", "Failed", "Collision", "Cancelled").contains(n.tag)

  pure def isNet(kind: str): bool = kind == "Fetch" or kind == "Push"

  // crates/core/src/step.rs: dispatch. Only one op can start (no refusal in
  // dispatch is modelled, so the loop pops at most one).
  pure def dispatch(c: Core): Core =
    if (c.running.id == -1 and c.queue.length() > 0 and c.fresh == "Fresh" and not(c.snapLock))
      c.with("running", { id: c.queue.head().id, kind: c.queue.head().kind, cancelling: false })
       .with("queue", c.queue.tail())
    else c

  // step.rs: enqueue / enqueue_front clear a Refused notice.
  pure def clearRefused(n: Notice): Notice = if (n.tag == "Refused") NONE else n

  // crates/core/src/step.rs: enqueue
  pure def enqueue(c: Core, kind: str): Core =
    c.with("nextOp", c.nextOp + 1)
     .with("queue", c.queue.append({ id: c.nextOp, kind: kind }))
     .with("notice", clearRefused(c.notice))

  // crates/core/src/step.rs: enqueue_front
  pure def enqueueFront(c: Core, kind: str): Core =
    c.with("nextOp", c.nextOp + 1)
     .with("queue", [{ id: c.nextOp, kind: kind }].concat(c.queue))
     .with("notice", clearRefused(c.notice))

  // crates/core/src/step.rs: request_read
  pure def requestRead(c: Core): Core = c.with("fresh", "Pending")

  // crates/core/src/step.rs: step, Event::OpFinished (with
  // retries_after_collision), then the trailing dispatch.
  pure def finish(c: Core, outcome: str): Core =
    val r = c.running
    val c1 = c.with("running", NO_RUN)
    val wasRetry = c.retry == r.id
    val c2 = if (wasRetry) c1.with("retry", -1) else c1
    if (not(wasRetry) and r.kind == "Stage" and outcome == "Collision")
      dispatch(requestRead(enqueueFront(c2, r.kind).with("retry", c2.nextOp)))
    else
      val n = if (r.kind == "Push" and outcome == "Rejected") { tag: "PushRejected", op: r.id }
              else { tag: outcome, op: r.id }
      dispatch(requestRead(c2.with("notice", n)))

  pure def queuedHas(c: Core, op: int): bool = c.queue.select(q => q.id == op).length() > 0

  // crates/core/src/step.rs: cancel, then dispatch. Only Fetch/Push reach it
  // (sync_view.rs while_busy is the only sender of OpCancelRequested).
  pure def cancel(c: Core, op: int): Core =
    if (c.running.id == op)
      if (c.running.cancelling) c else c.with("running", c.running.with("cancelling", true))
    else if (queuedHas(c, op))
      dispatch(c.with("queue", c.queue.select(q => q.id != op))
                .with("notice", { tag: "Cancelled", op: op }))
    else c

  // ------------------------------------------------------ app (pure parts)

  // crates/app/src/linger.rs: Linger::set. Returns (shown, timer).
  pure def lingerSet(holds: bool, shown: bool, timer: bool): (bool, bool) =
    if (not(holds)) (false, false)
    else if (shown or timer) (shown, timer)
    else (false, true)

  // crates/app/src/sync.rs: lock_to_offer
  pure def lockCond(c: Core): bool = c.snapLock and c.running.id == -1 and c.queue.length() == 0

  // crates/app/src/repo_view.rs: RepoView::dismiss (app side) and clear_success.
  pure def dismissApp(a: App): App =
    a.with("stuck", NONE).with("success", -1).with("hovered", false)
     .with("successTimer", false).with("pointerOn", false)

  // History update for a core change.
  pure def track(g: Ghost, before: Core, after: Core): Ghost =
    val changed = after.notice != before.notice and after.notice.tag != "None"
    g.with("owed", if (changed and isErr(after.notice)) after.notice else g.owed)
     .with("quiet", g.quiet and not(changed))

  // crates/app/src/repo_view.rs: Render::render, `let notice = match &self.stuck`.
  // Stuck: the stuck notice; Read: the core's ReadFailed once lingered.
  def noticeBanner: str =
    if (app.stuck.tag != "None") "Stuck"
    else if (core.notice.tag == "ReadFailed" and app.rlShown) "Read"
    else "None"

  // ---------------------------------------------------------------- init

  action init = all {
    // crates/core/src/step.rs: open (RepoState::new, then request_read)
    core' = { nextOp: 0, queue: [], running: NO_RUN, retry: -1, fresh: "Pending",
              snapLock: false, notice: NONE },
    app' = { seen: NONE, stuck: NONE, namedOp: -1, finishing: -1, success: -1,
             successTimer: false, hovered: false, pointerOn: false,
             rlShown: false, rlTimer: false, llShown: false, llTimer: false },
    ghost' = { owed: NONE, quiet: false, userOps: NO_OPS, retryIds: NO_OPS,
               okOps: NO_OPS, unreported: NO_OPS },
    ui' = { mode: "Idle", started: false, readIssued: false },
    diskLock' = false,
  }

  // One user update: the core steps, the flush is due.
  action userStep(c2: Core, g2: Ghost): bool = all {
    core' = c2,
    ghost' = track(g2, core, c2),
    ui' = { mode: "ObserveUser", started: false, readIssued: false },
    app' = app, diskLock' = diskLock,
  }

  // ---------------------------------------------------------- user input

  // repo_view.rs RepoView::deliver (stage) / sync_view.rs deliver (fetch,
  // push) -> session.rs RepoSession::deliver -> step.rs step:
  // Event::FileRequested / FetchRequested / PushRequested -> enqueue, dispatch.
  action userRequest = {
    nondet kind = oneOf(KINDS)
    all {
      ui.mode == "Idle", core.nextOp < MAX_OPS,
      userStep(dispatch(enqueue(core, kind)), ghost.with("userOps", ghost.userOps.union(Set(core.nextOp)))),
    }
  }

  // Any request the core turns down up front: step.rs refuse_because
  // (e.g. enqueue_index_write with an empty patch).
  action userRefused = all {
    ui.mode == "Idle",
    userStep(dispatch(core.with("notice", { tag: "Refused", op: -1 })), ghost),
  }

  // sync_view.rs while_busy on_cancel -> Event::OpCancelRequested -> step.rs cancel.
  action userCancel = {
    nondet op = oneOf(0.to(MAX_OPS))
    all {
      ui.mode == "Idle",
      (core.running.id == op and isNet(core.running.kind) and not(core.running.cancelling))
        or core.queue.select(q => q.id == op and isNet(q.kind)).length() > 0,
      userStep(cancel(core, op), ghost),
    }
  }

  // branch_panel.rs BranchPanel::deliver, first call: Event::NoticeDismissed
  // (step.rs: state.notice = None), then dispatch.
  action panelDismiss = all {
    ui.mode == "Idle",
    core' = dispatch(core.with("notice", NONE)),
    ghost' = ghost,
    ui' = { mode: "Mid", started: false, readIssued: false },
    app' = app, diskLock' = diskLock,
  }

  // branch_panel.rs BranchPanel::deliver, second call in the same update:
  // the branch event, accepted (enqueue) or refused (refuse_because).
  action panelEvent = {
    nondet accepted = oneOf(Set(true, false))
    all {
      ui.mode == "Mid",
      if (accepted) all {
        core.nextOp < MAX_OPS,
        userStep(dispatch(enqueue(core, "Branch")), ghost.with("userOps", ghost.userOps.union(Set(core.nextOp)))),
      } else
        userStep(dispatch(core.with("notice", { tag: "Refused", op: -1 })), ghost),
    }
  }

  // repo_view.rs: Dismiss on the notice banner ("dismiss-notice") ->
  // RepoView::dismiss: stuck, details and success cleared, then
  // Event::NoticeDismissed.
  action dismissNotice = all {
    ui.mode == "Idle", noticeBanner != "None",
    core' = dispatch(core.with("notice", NONE)),
    app' = dismissApp(app),
    ghost' = ghost.with("owed", NONE).with("quiet", true),
    ui' = { mode: "ObserveUser", started: false, readIssued: false },
    diskLock' = diskLock,
  }

  // repo_view.rs: Dismiss on the success banner ("success-dismiss") -> the
  // same RepoView::dismiss.
  action dismissSuccess = all {
    ui.mode == "Idle", app.success != -1,
    core' = dispatch(core.with("notice", NONE)),
    app' = dismissApp(app),
    ghost' = ghost,
    ui' = { mode: "ObserveUser", started: false, readIssued: false },
    diskLock' = diskLock,
  }

  // sync_view.rs: "rejected-dismiss" -> SyncStrip::send(Some(NoticeDismissed)).
  action dismissRejected = all {
    ui.mode == "Idle", core.notice.tag == "PushRejected",
    userStep(dispatch(core.with("notice", NONE)), ghost),
  }

  // repo_view.rs: on_hover(true) on "success-banner" -> hover_success(true).
  action pointerEnter = all {
    ui.mode == "Idle", app.success != -1, not(app.pointerOn),
    app' = if (app.hovered) app.with("pointerOn", true)
           else app.with("pointerOn", true).with("hovered", true).with("successTimer", false),
    core' = core, ghost' = ghost, ui' = ui, diskLock' = diskLock,
  }

  // repo_view.rs: on_hover(false) -> hover_success(false) -> arm_success_timer.
  action pointerLeave = all {
    ui.mode == "Idle", app.success != -1, app.pointerOn,
    app' = if (not(app.hovered)) app.with("pointerOn", false)
           else app.with("pointerOn", false).with("hovered", false).with("successTimer", true),
    core' = core, ghost' = ghost, ui' = ui, diskLock' = diskLock,
  }

  // ---------------------------------------------------------- timers

  // linger.rs: the task spawned by Linger::set, for RepoView::read_failed.
  action readLingerFires = all {
    ui.mode == "Idle", app.rlTimer,
    app' = app.with("rlTimer", false).with("rlShown", true),
    core' = core, ghost' = ghost, ui' = ui, diskLock' = diskLock,
  }

  // linger.rs: the same task, for SyncStrip::lock_held.
  action lockLingerFires = all {
    ui.mode == "Idle", app.llTimer,
    app' = app.with("llTimer", false).with("llShown", true),
    core' = core, ghost' = ghost, ui' = ui, diskLock' = diskLock,
  }

  // repo_view.rs: arm_success_timer's task -> clear_success.
  action successTimerFires = all {
    ui.mode == "Idle", app.successTimer,
    app' = app.with("success", -1).with("hovered", false).with("successTimer", false)
              .with("pointerOn", false),
    core' = core, ghost' = ghost, ui' = ui, diskLock' = diskLock,
  }

  // ------------------------------------------------- shell events (pump)

  // One shell event delivered by RepoSession::pump. It may join a batch whose
  // flush is still due (ObserveShell), but not a user update.
  action shellStep(c2: Core, g2: Ghost, readNow: bool): bool = all {
    core' = c2,
    ghost' = track(g2, core, c2),
    ui' = { mode: "ObserveShell",
            started: ui.started or (c2.running.id != -1 and c2.running.id != core.running.id),
            readIssued: ui.readIssued or readNow },
    app' = app, diskLock' = diskLock,
  }

  pure def canPump(u: Ui): bool = u.mode == "Idle" or u.mode == "ObserveShell"

  // shell reports Event::OpFinished(op, outcome) -> step.rs step.
  action opFinished = {
    nondet outcome = oneOf(Set("Ok", "Failed", "Collision", "Cancelled", "Rejected"))
    val r = core.running
    val c2 = finish(core, outcome)
    val wasRetry = core.retry == r.id
    all {
      canPump(ui), r.id != -1, not(ui.started),
      // What the shell can report for each kind.
      if (r.kind == "Stage") Set("Ok", "Failed", "Collision").contains(outcome)
      else if (r.kind == "Branch") Set("Ok", "Failed").contains(outcome)
      else if (r.kind == "Fetch") Set("Ok", "Failed").contains(outcome) or (outcome == "Cancelled" and r.cancelling)
      else Set("Ok", "Failed", "Rejected").contains(outcome) or (outcome == "Cancelled" and r.cancelling),
      val g1 = ghost
        .with("okOps", if (outcome == "Ok") ghost.okOps.union(Set(r.id)) else ghost.okOps)
        .with("retryIds", if (c2.retry != -1 and c2.retry != core.retry) ghost.retryIds.union(Set(c2.retry)) else ghost.retryIds)
        .with("unreported",
              if (wasRetry and outcome == "Collision" and c2.notice != { tag: "Collision", op: r.id })
                ghost.unreported.union(Set(r.id))
              else ghost.unreported)
      shellStep(c2, g1, true),
    }
  }

  // Event::ReadFailed for the newest read -> step.rs step.
  action readFails = all {
    canPump(ui), core.fresh == "Pending", not(ui.readIssued),
    shellStep(dispatch(core.with("fresh", "Failed").with("notice", { tag: "ReadFailed", op: -1 }))
              , ghost, false),
  }

  // Event::StateRead for the newest read -> step.rs apply_read, dispatch.
  action readLands = all {
    canPump(ui), core.fresh == "Pending", not(ui.readIssued),
    shellStep(dispatch(core.with("fresh", "Fresh").with("snapLock", diskLock)), ghost, false),
  }

  // Event::DiskChanged (watcher) -> step.rs request_read, dispatch.
  action diskChanged = all {
    canPump(ui),
    shellStep(dispatch(requestRead(core)), ghost, true),
  }

  // Environment: an outside git process takes or drops index.lock. The
  // watcher reports it later as diskChanged.
  action lockFlip = all {
    diskLock' = not(diskLock),
    core' = core, app' = app, ghost' = ghost, ui' = ui,
  }

  // ------------------------------------------------- effect flush

  // repo_view.rs RepoView::session_changed (named_op/finishing_op, the
  // `state.notice != self.seen_notice` block, `ended`/`finished`,
  // read_failed.set, show_success) and sync_view.rs SyncStrip::session_changed
  // (lock_held.set), in the one flush after an update.
  action observe = {
    val c = core
    val a = app
    val renamed = c.running.id != -1 and (a.namedOp == -1 or a.namedOp != c.running.id)
    val fin1 = if (renamed) (if (isNet(c.running.kind)) c.running.id else -1) else a.finishing
    val named1 = if (renamed) (if (isNet(c.running.kind)) c.running.id else -1) else a.namedOp
    val isNew = c.notice != a.seen
    val stuck1 = if (isNew and isErr(c.notice)) c.notice else a.stuck
    val matched = ENDED.contains(c.notice.tag) and fin1 != -1 and fin1 == c.notice.op
    val fin2 = if (matched) -1 else fin1
    val finished = if (matched and c.notice.tag == "Ok") c.notice.op else -1
    val failing = c.fresh == "Failed" or c.notice.tag == "ReadFailed"
    val rl = lingerSet(failing, a.rlShown, a.rlTimer)
    val ll = lingerSet(lockCond(c), a.llShown, a.llTimer)
    val a1 = a.with("namedOp", named1).with("finishing", fin2).with("seen", c.notice)
              .with("stuck", stuck1).with("rlShown", rl._1).with("rlTimer", rl._2)
              .with("llShown", ll._1).with("llTimer", ll._2)
    // show_success: success set, success_hovered = false, timer armed.
    val a2 = if (finished != -1) a1.with("success", finished).with("hovered", false).with("successTimer", true)
             else a1
    all {
      ui.mode == "ObserveUser" or ui.mode == "ObserveShell",
      app' = a2,
      ui' = { mode: "Idle", started: false, readIssued: false },
      core' = core, ghost' = ghost, diskLock' = diskLock,
    }
  }

  action step = any {
    userRequest, userRefused, userCancel, panelDismiss, panelEvent,
    dismissNotice, dismissSuccess, dismissRejected, pointerEnter, pointerLeave,
    readLingerFires, lockLingerFires, successTimerFires,
    opFinished, readFails, readLands, diskChanged, lockFlip, observe,
  }

  // ---------------------------------------------------------- invariants
  // Written from intent (DECISIONS 2026-12-01, core-design.md "Errors",
  // code comments in repo_view.rs and linger.rs), checked only when no
  // update is half done (ui.mode == "Idle"), i.e. what the user can see.

  val idle = ui.mode == "Idle"

  // I1. DECISIONS 2026-12-01: an error, refusal or cancel stays until the
  // user dismisses it, and a later success does not take it away. (A newer
  // error replacing it is by design: repo_view.rs "A new error or refusal
  // replaces the one on screen".)
  val errorStaysUntilDismissed = idle and ghost.owed.tag != "None" implies app.stuck == ghost.owed

  // I2. A notice the user dismissed never comes back.
  val dismissedStaysGone = idle and ghost.quiet implies noticeBanner == "None"

  // I3. No notice or success banner for an op the user did not start (a
  // retry is the user's own stage, run again).
  val noticeOnlyForUserOps = and {
    ENDED.contains(app.stuck.tag) implies ghost.userOps.union(ghost.retryIds).contains(app.stuck.op),
    app.success != -1 implies ghost.userOps.contains(app.success),
  }

  // I4. A success banner only for an op that succeeded.
  val successOnlyForSucceeded = app.success != -1 implies ghost.okOps.contains(app.success)

  // I5. core-design.md "Precondition changed": the first collision of a
  // whole-file stage shows nothing (the retry succeeds silently or is reported).
  val firstCollisionQuiet = and {
    core.notice.tag == "Collision" implies ghost.retryIds.contains(core.notice.op),
    app.stuck.tag == "Collision" implies ghost.retryIds.contains(app.stuck.op),
  }

  // I6. ... and a second collision is reported.
  val secondCollisionReported = ghost.unreported == NO_OPS

  // I7. OpQueue::retry names an op that is still queued or running.
  val retryNotStranded = core.retry != -1 implies
    (core.running.id == core.retry or queuedHas(core, core.retry))

  // I8. repo_view.rs "a failed read lasts only while it is true": once a read
  // succeeds, the read-failed banner is gone.
  val readBannerClearsOnRecovery = idle and core.fresh == "Fresh" implies noticeBanner != "Read"

  // I9. DECISIONS 2026-12-01 (Linger): reads that keep failing stay visible
  // after the grace period (unless the user dismissed it).
  val readBannerShownWhileFailing =
    idle and app.rlShown and core.fresh == "Failed" and not(ghost.quiet) implies noticeBanner == "Read"

  // I10. The lock banner disappears when its condition clears, and is shown
  // only while the condition holds.
  val lockBannerFollowsCondition = idle and app.llShown implies lockCond(core)

  // I11. A success banner can always leave: its timer is armed, or the
  // pointer is on it (and leaving re-arms it).
  val successCanLeave = idle and app.success != -1 implies
    (app.successTimer or (app.hovered and app.pointerOn))

  // I12. DECISIONS 2026-12-01: the success timer restarts while the pointer
  // is on the banner, so it never vanishes under the pointer.
  val successStaysWhileHovered = idle and app.pointerOn and app.success != -1 implies not(app.successTimer)

  val allInvariants = and {
    errorStaysUntilDismissed, dismissedStaysGone, noticeOnlyForUserOps,
    successOnlyForSucceeded, firstCollisionQuiet, secondCollisionReported,
    retryNotStranded, readBannerClearsOnRecovery, readBannerShownWhileFailing,
    lockBannerFollowsCondition, successCanLeave, successStaysWhileHovered,
  }

  // Directed witness for C4 (`successStaysWhileHovered`): random 10000x30
  // simulation did not stumble onto two consecutive network successes while
  // the pointer stays on the success banner. These two deterministic slices
  // of `userRequest` (`kind = "Fetch"`) and `opFinished` (`outcome = "Ok"`)
  // are witness-only (not in `step`) and show the 12-step path reaches
  // `not(successStaysWhileHovered)`.
  action witnessFetch = all {
    ui.mode == "Idle", core.nextOp < MAX_OPS,
    userStep(dispatch(enqueue(core, "Fetch")), ghost.with("userOps", ghost.userOps.union(Set(core.nextOp)))),
  }
  action witnessOk = {
    val r = core.running
    val c2 = finish(core, "Ok")
    all {
      canPump(ui), r.id != -1, not(ui.started),
      shellStep(c2, ghost.with("okOps", ghost.okOps.union(Set(r.id))), true),
    }
  }
  run hoverOverwrittenWitnessTest =
    init
    .then(readLands).then(observe)
    .then(witnessFetch).then(observe)
    .then(witnessOk).then(observe)
    .then(pointerEnter)
    .then(readLands).then(observe)
    .then(witnessFetch).then(observe)
    .then(witnessOk).then(observe)
    .expect(not(successStaysWhileHovered))
}
