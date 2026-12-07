// Coverage record (docs/spec/verification.md, "Coverage records"):
// covers:
//   crates/core/src/step.rs: step (Event::NoticeDismissed, Event::ReadFailed,
//     Event::StateRead -> apply_read [P20 C1 clears ReadFailed on fresh read],
//     Event::DiskChanged, Event::RemoveStaleLockRequested, Event::StaleLockRemoved,
//     Event::OpFinished, Event::OpCancelRequested -> cancel), refuse_because,
//     enqueue, enqueue_front, retries_after_collision, request_read, dispatch;
//   crates/core/src/state.rs: RepoState::notice, Notice, OpQueue::retry,
//     OpQueue::lock_removal, Freshness, LockState;
//   crates/app/src/session.rs: RepoSession::deliver, RepoSession::pump;
//   crates/app/src/repo_view.rs: RepoView::session_changed (`stuck`, `seen_notice`,
//     `named_op`, `finishing_op`, `read_failed`, `read_failed_notice` [P20 C3]),
//     stays_until_dismissed, show_success [P20 C4 keeps hover], arm_success_timer,
//     hover_success, clear_success, dismiss_stuck / dismiss_read_failed /
//     dismiss_success [P20 C2], Render::render (independent banners);
//   crates/app/src/linger.rs: Linger::set and its timer callback;
//   crates/app/src/sync_view.rs: SyncStrip::session_changed (lock_held),
//     SyncStrip::send (rejected-push Dismiss), while_busy (cancel);
//   crates/app/src/sync.rs: lock_to_offer, what, done;
//   crates/app/src/branch_panel.rs: BranchPanel::deliver [P20 C3: does not
//     dismiss Notice::ReadFailed].
// sync: unconfirmed (promoted from explore/c-notices/notices.qnt with P20 C1-C4 fixes;
//       verified by quint run + quint verify; crates/app GPUI does not run on headless Linux)
//
// Model 5 (full core + app layer): notices and banners (R23, R24, R25 in
// `specs/CLASSIFICATION.md`). Pair with `specs/quint/notices_core.qnt` for
// trace validation against `crates/harness`.
module notices {
  // ---------------------------------------------------------------- types

  type Op = { id: int, kind: str }
  type Run = { id: int, kind: str, cancelling: bool }
  type Notice = { tag: str, op: int }

  type Core = {
    nextOp: int,
    queue: List[Op],
    running: Run,
    retry: int,
    removingLock: bool,
    fresh: str,
    snapLock: bool,
    notice: Notice,
  }

  // crates/app/src/repo_view.rs (post-P20): separate `stuck` and
  // `read_failed_notice` slots, plus `success` banner with hover preservation.
  type App = {
    seen: Notice,
    stuck: Notice,
    readFailedNotice: bool, // RepoView::read_failed_notice.is_some() (P20 C3)
    namedOp: int,
    finishing: int,
    success: int,
    successTimer: bool,
    hovered: bool,
    pointerOn: bool,
    rlShown: bool,
    rlTimer: bool,
    llShown: bool,
    llTimer: bool,
  }

  type Ghost = {
    owed: Notice,        // newest error/refusal/cancel not yet dismissed on stuck banner
    quietStuck: bool,    // user dismissed stuck banner; no new stuck error since
    quietRead: bool,     // user dismissed read-failed banner; no new ReadFailed since
    userOps: Set[int],
    retryIds: Set[int],
    okOps: Set[int],
    unreported: Set[int],
  }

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
  var diskLock: bool

  // ------------------------------------------------------ core (pure step)

  pure def isErr(n: Notice): bool =
    Set("Refused", "Failed", "Collision", "Cancelled").contains(n.tag)

  pure def isNet(kind: str): bool = kind == "Fetch" or kind == "Push"

  pure def dispatch(c: Core): Core =
    if (c.running.id == -1 and c.queue.length() > 0 and c.fresh == "Fresh"
        and not(c.snapLock) and not(c.removingLock))
      c.with("running", { id: c.queue.head().id, kind: c.queue.head().kind, cancelling: false })
       .with("queue", c.queue.tail())
    else c

  pure def clearRefused(n: Notice): Notice = if (n.tag == "Refused") NONE else n

  pure def enqueue(c: Core, kind: str): Core =
    c.with("nextOp", c.nextOp + 1)
     .with("queue", c.queue.append({ id: c.nextOp, kind: kind }))
     .with("notice", clearRefused(c.notice))

  pure def enqueueFront(c: Core, kind: str): Core =
    c.with("nextOp", c.nextOp + 1)
     .with("queue", [{ id: c.nextOp, kind: kind }].concat(c.queue))
     .with("notice", clearRefused(c.notice))

  pure def requestRead(c: Core): Core = c.with("fresh", "Pending")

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

  pure def queuedHas(c: Core, op: int): bool =
    c.queue.select(q => q.id == op).length() > 0

  pure def cancel(c: Core, op: int): Core =
    if (c.running.id == op)
      if (c.running.cancelling) c else c.with("running", c.running.with("cancelling", true))
    else if (queuedHas(c, op))
      dispatch(c.with("queue", c.queue.select(q => q.id != op))
                .with("notice", { tag: "Cancelled", op: op }))
    else c

  // ------------------------------------------------------ app (pure parts)

  pure def lingerSet(holds: bool, shown: bool, timer: bool): (bool, bool) =
    if (not(holds)) (false, false)
    else if (shown or timer) (shown, timer)
    else (false, true)

  pure def lockCond(c: Core): bool =
    c.snapLock and c.running.id == -1 and c.queue.length() == 0 and not(c.removingLock)

  pure def track(g: Ghost, before: Core, after: Core): Ghost =
    val changed = after.notice != before.notice and after.notice.tag != "None"
    val newErr = changed and isErr(after.notice)
    val newReadFail = changed and after.notice.tag == "ReadFailed"
    g.with("owed", if (newErr) after.notice else g.owed)
     .with("quietStuck", g.quietStuck and not(newErr))
     .with("quietRead", g.quietRead and not(newReadFail))

  // P20 C3: two independent banners (stuck error/refusal and read-failed).
  def stuckBannerShown: bool = app.stuck.tag != "None"
  def readBannerShown: bool = app.rlShown and app.readFailedNotice

  // ---------------------------------------------------------------- init

  action init = all {
    core' = { nextOp: 0, queue: [], running: NO_RUN, retry: -1,
              removingLock: false, fresh: "Pending", snapLock: false, notice: NONE },
    app' = { seen: NONE, stuck: NONE, readFailedNotice: false, namedOp: -1,
             finishing: -1, success: -1, successTimer: false, hovered: false,
             pointerOn: false, rlShown: false, rlTimer: false, llShown: false,
             llTimer: false },
    ghost' = { owed: NONE, quietStuck: false, quietRead: false, userOps: NO_OPS,
               retryIds: NO_OPS, okOps: NO_OPS, unreported: NO_OPS },
    ui' = { mode: "Idle", started: false, readIssued: false },
    diskLock' = false,
  }

  action userStep(c2: Core, g2: Ghost): bool = all {
    core' = c2,
    ghost' = track(g2, core, c2),
    ui' = { mode: "ObserveUser", started: false, readIssued: false },
    app' = app, diskLock' = diskLock,
  }

  // ---------------------------------------------------------- user input

  action userRequest = {
    nondet kind = oneOf(KINDS)
    all {
      ui.mode == "Idle", core.nextOp < MAX_OPS,
      userStep(dispatch(enqueue(core, kind)),
               ghost.with("userOps", ghost.userOps.union(Set(core.nextOp)))),
    }
  }

  action userRefused = all {
    ui.mode == "Idle",
    userStep(dispatch(core.with("notice", { tag: "Refused", op: -1 })), ghost),
  }

  action userCancel = {
    nondet op = oneOf(0.to(MAX_OPS))
    all {
      ui.mode == "Idle",
      (core.running.id == op and isNet(core.running.kind) and not(core.running.cancelling))
        or core.queue.select(q => q.id == op and isNet(q.kind)).length() > 0,
      userStep(cancel(core, op), ghost),
    }
  }

  // P20 C3 (`branch_panel.rs:273`): BranchPanel::deliver skips NoticeDismissed
  // when `state.notice` is `ReadFailed`.
  action panelDismiss = all {
    ui.mode == "Idle",
    core' = if (core.notice.tag == "ReadFailed") core
            else dispatch(core.with("notice", NONE)),
    ghost' = ghost,
    ui' = { mode: "Mid", started: false, readIssued: false },
    app' = app, diskLock' = diskLock,
  }

  action panelEvent = {
    nondet accepted = oneOf(Set(true, false))
    all {
      ui.mode == "Mid",
      if (accepted) all {
        core.nextOp < MAX_OPS,
        userStep(dispatch(enqueue(core, "Branch")),
                 ghost.with("userOps", ghost.userOps.union(Set(core.nextOp)))),
      } else
        userStep(dispatch(core.with("notice", { tag: "Refused", op: -1 })), ghost),
    }
  }

  // P20 C2/C3 (`repo_view.rs:1371`): dismiss stuck banner only; never wipes
  // success banner or ReadFailed notice.
  action dismissStuck = all {
    ui.mode == "Idle", stuckBannerShown,
    core' = if (core.notice.tag == "ReadFailed") core
            else dispatch(core.with("notice", NONE)),
    app' = app.with("stuck", NONE),
    ghost' = ghost.with("owed", NONE).with("quietStuck", true),
    ui' = { mode: "ObserveUser", started: false, readIssued: false },
    diskLock' = diskLock,
  }

  // P20 C2/C3 (`repo_view.rs:1384`): dismiss read-failed banner only.
  action dismissReadFailed = all {
    ui.mode == "Idle", readBannerShown,
    core' = if (core.notice.tag == "ReadFailed") dispatch(core.with("notice", NONE))
            else core,
    app' = app.with("readFailedNotice", false),
    ghost' = ghost.with("quietRead", true),
    ui' = { mode: "ObserveUser", started: false, readIssued: false },
    diskLock' = diskLock,
  }

  // P20 C2 (`repo_view.rs:1397`): dismiss success banner only; never touches
  // core.notice or stuck.
  action dismissSuccess = all {
    ui.mode == "Idle", app.success != -1,
    core' = core,
    app' = app.with("success", -1).with("hovered", false)
              .with("successTimer", false).with("pointerOn", false),
    ghost' = ghost,
    ui' = ui,
    diskLock' = diskLock,
  }

  action dismissRejected = all {
    ui.mode == "Idle", core.notice.tag == "PushRejected",
    userStep(dispatch(core.with("notice", NONE)), ghost),
  }

  action pointerEnter = all {
    ui.mode == "Idle", app.success != -1, not(app.pointerOn),
    app' = if (app.hovered) app.with("pointerOn", true)
           else app.with("pointerOn", true).with("hovered", true).with("successTimer", false),
    core' = core, ghost' = ghost, ui' = ui, diskLock' = diskLock,
  }

  action pointerLeave = all {
    ui.mode == "Idle", app.success != -1, app.pointerOn,
    app' = if (not(app.hovered)) app.with("pointerOn", false)
           else app.with("pointerOn", false).with("hovered", false).with("successTimer", true),
    core' = core, ghost' = ghost, ui' = ui, diskLock' = diskLock,
  }

  // ---------------------------------------------------------- timers

  action readLingerFires = all {
    ui.mode == "Idle", app.rlTimer,
    app' = app.with("rlTimer", false).with("rlShown", true),
    core' = core, ghost' = ghost, ui' = ui, diskLock' = diskLock,
  }

  action lockLingerFires = all {
    ui.mode == "Idle", app.llTimer,
    app' = app.with("llTimer", false).with("llShown", true),
    core' = core, ghost' = ghost, ui' = ui, diskLock' = diskLock,
  }

  action successTimerFires = all {
    ui.mode == "Idle", app.successTimer,
    app' = app.with("success", -1).with("hovered", false).with("successTimer", false)
              .with("pointerOn", false),
    core' = core, ghost' = ghost, ui' = ui, diskLock' = diskLock,
  }

  // ------------------------------------------------- shell events (pump)

  action shellStep(c2: Core, g2: Ghost, readNow: bool): bool = all {
    core' = c2,
    ghost' = track(g2, core, c2),
    ui' = { mode: "ObserveShell",
            started: ui.started or (c2.running.id != -1 and c2.running.id != core.running.id),
            readIssued: ui.readIssued or readNow },
    app' = app, diskLock' = diskLock,
  }

  pure def canPump(u: Ui): bool = u.mode == "Idle" or u.mode == "ObserveShell"

  action opFinished = {
    nondet outcome = oneOf(Set("Ok", "Failed", "Collision", "Cancelled", "Rejected"))
    val r = core.running
    val c2 = finish(core, outcome)
    val wasRetry = core.retry == r.id
    all {
      canPump(ui), r.id != -1, not(ui.started),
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

  action readFails = all {
    canPump(ui), core.fresh == "Pending", not(ui.readIssued),
    shellStep(dispatch(core.with("fresh", "Failed").with("notice", { tag: "ReadFailed", op: -1 })),
              ghost, false),
  }

  // P20 C1 (`step.rs:608`): fresh read clears `Notice::ReadFailed`.
  action readLands = {
    val n1 = if (core.notice.tag == "ReadFailed") NONE else core.notice
    all {
      canPump(ui), core.fresh == "Pending", not(ui.readIssued),
      shellStep(dispatch(core.with("fresh", "Fresh").with("snapLock", diskLock).with("notice", n1)),
                ghost, false),
    }
  }

  action diskChanged = all {
    canPump(ui),
    shellStep(dispatch(requestRead(core)), ghost, true),
  }

  action lockFlip = all {
    diskLock' = not(diskLock),
    core' = core, app' = app, ghost' = ghost, ui' = ui,
  }

  // ------------------------------------------------- effect flush

  // P20 (`repo_view.rs:781-885`, `:1326-1336`):
  // - `read_failed_notice` clears on `is_fresh`, updates on `ReadFailed`;
  // - `show_success` preserves hover when replacing a hovered success banner.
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
    val isFresh = c.fresh == "Fresh"
    val newReadFailed = c.notice.tag == "ReadFailed"
    val rfn1 = if (isFresh) false else if (newReadFailed) true else a.readFailedNotice
    val failing = not(isFresh) and (c.fresh == "Failed" or newReadFailed)
    val rl = lingerSet(failing, a.rlShown, a.rlTimer)
    val ll = lingerSet(lockCond(c), a.llShown, a.llTimer)
    val a1 = a.with("namedOp", named1).with("finishing", fin2).with("seen", c.notice)
              .with("stuck", stuck1).with("readFailedNotice", rfn1)
              .with("rlShown", rl._1).with("rlTimer", rl._2)
              .with("llShown", ll._1).with("llTimer", ll._2)
    // P20 C4: replacing a hovered success banner keeps hover and timer off.
    val keepHover = a.success != -1 and a.hovered
    val a2 = if (finished != -1)
               a1.with("success", finished)
                 .with("hovered", keepHover)
                 .with("successTimer", not(keepHover))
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
    dismissStuck, dismissReadFailed, dismissSuccess, dismissRejected,
    pointerEnter, pointerLeave,
    readLingerFires, lockLingerFires, successTimerFires,
    opFinished, readFails, readLands, diskChanged, lockFlip, observe,
  }

  // ---------------------------------------------------------- invariants

  val idle = ui.mode == "Idle"

  // I1: an error, refusal or cancel stays until dismissed on its own banner.
  val errorStaysUntilDismissed = idle and ghost.owed.tag != "None" implies app.stuck == ghost.owed

  // I2: a dismissed banner never comes back without a fresh notice of its own kind.
  val dismissedStaysGone = and {
    idle and ghost.quietStuck implies not(stuckBannerShown),
    idle and ghost.quietRead implies not(readBannerShown),
  }

  // I3: no notice or success banner for an op the user did not start.
  val noticeOnlyForUserOps = and {
    ENDED.contains(app.stuck.tag) implies ghost.userOps.union(ghost.retryIds).contains(app.stuck.op),
    app.success != -1 implies ghost.userOps.contains(app.success),
  }

  // I4: a success banner only for an op that succeeded.
  val successOnlyForSucceeded = app.success != -1 implies ghost.okOps.contains(app.success)

  // I5: first collision of a whole-file stage is quiet.
  val firstCollisionQuiet = and {
    core.notice.tag == "Collision" implies ghost.retryIds.contains(core.notice.op),
    app.stuck.tag == "Collision" implies ghost.retryIds.contains(app.stuck.op),
  }

  // I6: second collision is reported.
  val secondCollisionReported = ghost.unreported == NO_OPS

  // I7: active retry is live.
  val retryNotStranded = core.retry != -1 implies
    (core.running.id == core.retry or queuedHas(core, core.retry))

  // I8 (P20 C1): fresh read clears read-failed banner.
  val readBannerClearsOnRecovery = idle and core.fresh == "Fresh" implies not(readBannerShown)

  // I9 (P20 C3): lasting read failure is visible after grace period (independent of stuck).
  val readBannerShownWhileFailing =
    idle and app.rlShown and core.fresh == "Failed" and not(ghost.quietRead) implies readBannerShown

  // I10: lock banner follows condition.
  val lockBannerFollowsCondition = idle and app.llShown implies lockCond(core)

  // I11: success banner can always leave.
  val successCanLeave = idle and app.success != -1 implies
    (app.successTimer or (app.hovered and app.pointerOn))

  // I12 (P20 C4): hovered success banner stays while pointer is on it.
  val successStaysWhileHovered =
    idle and app.pointerOn and app.success != -1 implies not(app.successTimer)

  val allInvariants = and {
    errorStaysUntilDismissed, dismissedStaysGone, noticeOnlyForUserOps,
    successOnlyForSucceeded, firstCollisionQuiet, secondCollisionReported,
    retryNotStranded, readBannerClearsOnRecovery, readBannerShownWhileFailing,
    lockBannerFollowsCondition, successCanLeave, successStaysWhileHovered,
  }
}
