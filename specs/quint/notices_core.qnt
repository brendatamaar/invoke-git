// Coverage record (docs/spec/verification.md, "Coverage records"):
// covers:
//   crates/core/src/step.rs: step (Event::NoticeDismissed, Event::ReadFailed,
//     Event::StateRead -> apply_read [P20 C1 clears ReadFailed on fresh read],
//     Event::DiskChanged, Event::RefreshRequested, Event::RemoveStaleLockRequested,
//     Event::StaleLockRemoved, Event::OpFinished [retries_after_collision <= 1x,
//     PushRejected], Event::OpCancelRequested -> cancel), refuse_because,
//     enqueue, enqueue_front, request_read, dispatch (including queued-op
//     refusals);
//   crates/core/src/state.rs: RepoState::notice, Notice, OpQueue::retry,
//     OpQueue::lock_removal, Freshness, LockState.
// sync: unconfirmed
//
// Model 5 (core layer, trace-validated against `crates/harness`): notice
// lifecycle, retry ceiling, and ReadFailed recovery (R23, R24, R25 in
// `specs/CLASSIFICATION.md`; P20 C1).
//
// Pair with `specs/quint/notices.qnt` (which extends this core model with
// `crates/app` `RepoView`/`Linger`/`SyncStrip` for `quint run` and
// `quint verify`; GPUI app traces cannot run on headless Linux).
//
// Invariants:
//   * firstCollisionQuiet: a whole-file Stage's first collision retries
//     silently instead of setting a Collision notice;
//   * secondCollisionReported: a retry that collides again is never retried
//     a second time and always surfaces a Collision notice;
//   * retryNotStranded: an active `retry` id always refers to a live queued
//     or running op;
//   * readFailedClearedOnFresh: once a newest read lands (`fresh == "Fresh"`),
//     `notice` is never `ReadFailed` (P20 C1 / R23);
//   * noWriteDuringLockRemoval: while `removingLock` is true, nothing runs.
module notices_core {
  type Op = { id: int, kind: str }
  type Run = { id: int, kind: str, cancelling: bool }
  type Notice = { tag: str, op: int }
  type Ev = { kind: str, accepted: bool, outcome: str, retried: bool }

  type Core = {
    nextOp: int,
    queue: List[Op],
    running: Run,
    retry: int,          // -1 = None
    removingLock: bool,  // OpQueue::lock_removal == Removing
    fresh: str,          // "Fresh" | "Pending" | "Failed"
    snapLock: bool,      // snapshot disk.lock != Free
    notice: Notice,
  }

  type Ghost = {
    userOps: Set[int],
    stageUserOps: Set[int],
    retryIds: Set[int],
    unreported: Set[int],
    doubleRetried: bool,
  }

  pure val NONE: Notice = { tag: "None", op: -1 }
  pure val NO_RUN: Run = { id: -1, kind: "", cancelling: false }
  pure val NO_EV: Ev = { kind: "", accepted: false, outcome: "", retried: false }
  pure val NO_OPS: Set[int] = Set()
  pure val MAX_OPS: int = 4
  pure val KINDS: Set[str] = Set("Stage", "Fetch", "Push", "Other")
  pure val OUTCOMES: Set[str] = Set("Ok", "Failed", "Collision", "Cancelled", "Rejected")

  var core: Core
  var diskLock: bool
  var ghost: Ghost
  var ev: Ev

  // ---------------------------------------------------------------- helpers

  pure def clearRefused(n: Notice): Notice =
    if (n.tag == "Refused") NONE else n

  pure def queuedHas(c: Core, op: int): bool =
    c.queue.select(q => q.id == op).length() > 0

  pure def enqueue(c: Core, kind: str): Core =
    c.with("nextOp", c.nextOp + 1)
     .with("queue", c.queue.append({ id: c.nextOp, kind: kind }))
     .with("notice", clearRefused(c.notice))

  pure def enqueueFront(c: Core, kind: str): Core =
    c.with("nextOp", c.nextOp + 1)
     .with("queue", [{ id: c.nextOp, kind: kind }].concat(c.queue))
     .with("notice", clearRefused(c.notice))

  pure def requestRead(c: Core): Core = c.with("fresh", "Pending")

  // Drop `drops` queued ops refused inside `dispatch`, then start the next
  // head if any remains. Models `step.rs:822-1486` `while` loop faithfully
  // without unbounded recursion.
  pure def dispatchWith(c: Core, drops: int): Core =
    if (c.running.id != -1 or c.queue.length() == 0 or c.fresh != "Fresh"
        or c.snapLock or c.removingLock)
      c
    else
      val k = if (drops > c.queue.length()) c.queue.length() else drops
      val rem = c.queue.slice(k, c.queue.length())
      val n1 = if (k > 0) { tag: "Refused", op: -1 } else c.notice
      // If a retried op was refused in dispatch, clear retry tracking too.
      val r1 = if (c.retry != -1 and rem.select(q => q.id == c.retry).length() == 0)
                 -1
               else c.retry
      if (rem.length() == 0)
        c.with("queue", rem).with("notice", n1).with("retry", r1)
      else
        val hd = rem.head()
        c.with("running", { id: hd.id, kind: hd.kind, cancelling: false })
         .with("queue", rem.tail())
         .with("notice", n1)
         .with("retry", r1)

  pure def dropChoices(c: Core): Set[int] =
    if (c.running.id != -1 or c.queue.length() == 0 or c.fresh != "Fresh"
        or c.snapLock or c.removingLock)
      Set(0)
    else
      c.queue.foldl((Set(0), 1), (acc, _) => (acc._1.union(Set(acc._2)), acc._2 + 1))._1

  // ---------------------------------------------------------------- init

  action init = {
    nondet f = Set("Fresh", "Pending").oneOf()
    all {
      core' = { nextOp: 0, queue: [], running: NO_RUN, retry: -1,
                removingLock: false, fresh: f, snapLock: false, notice: NONE },
      diskLock' = false,
      ghost' = { userOps: NO_OPS, stageUserOps: NO_OPS, retryIds: NO_OPS,
                 unreported: NO_OPS, doubleRetried: false },
      ev' = NO_EV,
    }
  }

  // ---------------------------------------------------------------- actions

  // Accepted write request: enqueue + dispatch.
  action userRequest = {
    nondet kind = oneOf(KINDS)
    val c1 = enqueue(core, kind)
    nondet drops = oneOf(dropChoices(c1))
    val c2 = dispatchWith(c1, drops)
    all {
      core' = c2,
      diskLock' = diskLock,
      ghost' = ghost
        .with("userOps", ghost.userOps.union(Set(core.nextOp)))
        .with("stageUserOps", if (kind == "Stage") ghost.stageUserOps.union(Set(core.nextOp)) else ghost.stageUserOps),
      ev' = NO_EV.with("kind", kind).with("accepted", true),
    }
  }

  // Request refused up front (`refuse_because`) or immediately refused in
  // `dispatch` (e.g. `StaleDiff`, `RepoBusy`, `NoBranch`, `NothingToUndo`).
  action userRefused = {
    nondet kind = oneOf(KINDS)
    val c1 = core.with("notice", { tag: "Refused", op: -1 })
    nondet drops = oneOf(dropChoices(c1))
    all {
      core' = dispatchWith(c1, drops),
      diskLock' = diskLock,
      ghost' = ghost,
      ev' = NO_EV.with("kind", kind).with("accepted", false),
    }
  }

  // `Event::OpCancelRequested` (or `RebaseCancelRequested` on a queued op).
  // May cancel a running killable op, leave a running non-killable op alone,
  // or drop a queued op (setting `Cancelled`).
  action userCancel = {
    nondet mode = Set("killRunning", "ignoreRunning", "dropQueued", "noop").oneOf()
    any {
      all {
        mode == "killRunning",
        core.running.id != -1, not(core.running.cancelling),
        val c1 = core.with("running", core.running.with("cancelling", true))
        all {
          core' = c1, diskLock' = diskLock, ghost' = ghost, ev' = NO_EV,
        }
      },
      all {
        mode == "ignoreRunning",
        core.running.id != -1,
        core' = core, diskLock' = diskLock, ghost' = ghost, ev' = NO_EV,
      },
      all {
        mode == "dropQueued",
        core.queue.length() > 0,
        nondet idx = oneOf(core.queue.indices())
        val dropped = core.queue[idx]
        val q1 = core.queue.select(q => q.id != dropped.id)
        val r1 = if (core.retry == dropped.id) -1 else core.retry
        val c1 = core.with("queue", q1)
                     .with("retry", r1)
                     .with("notice", { tag: "Cancelled", op: dropped.id })
        nondet drops = oneOf(dropChoices(c1))
        all {
          core' = dispatchWith(c1, drops),
          diskLock' = diskLock, ghost' = ghost, ev' = NO_EV,
        }
      },
      all {
        mode == "noop",
        core' = core, diskLock' = diskLock, ghost' = ghost, ev' = NO_EV,
      },
    }
  }

  // `Event::RemoveStaleLockRequested` (`step.rs:469-484`).
  action userRemoveLock = {
    val ok = core.fresh == "Fresh" and core.snapLock
             and core.running.id == -1 and core.queue.length() == 0
             and not(core.removingLock)
    val c1 = if (ok) core.with("notice", NONE).with("removingLock", true)
             else core.with("notice", { tag: "Refused", op: -1 })
    nondet drops = oneOf(dropChoices(c1))
    all {
      core' = dispatchWith(c1, drops),
      diskLock' = diskLock,
      ghost' = ghost,
      ev' = NO_EV.with("accepted", ok),
    }
  }

  // `Event::NoticeDismissed`: clears `state.notice`, then dispatch.
  action userDismiss = {
    val c1 = core.with("notice", NONE)
    nondet drops = oneOf(dropChoices(c1))
    all {
      core' = dispatchWith(c1, drops),
      diskLock' = diskLock,
      ghost' = ghost,
      ev' = NO_EV,
    }
  }

  // `Event::OpFinished(op, outcome)` (`step.rs:415-453`):
  // whole-file Stage retries AT MOST ONCE (`not(wasRetry)`).
  action opFinished = {
    nondet outcome = oneOf(OUTCOMES)
    val r = core.running
    val wasRetry = core.retry == r.id
    val c1 = core.with("running", NO_RUN)
    val c2 = if (wasRetry) c1.with("retry", -1) else c1
    val doesRetry = not(wasRetry) and r.kind == "Stage" and outcome == "Collision"
    val c3 = if (doesRetry)
               requestRead(enqueueFront(c2, r.kind).with("retry", c2.nextOp))
             else
               val n = if (r.kind == "Push" and outcome == "Rejected")
                         { tag: "PushRejected", op: r.id }
                       else { tag: outcome, op: r.id }
               requestRead(c2.with("notice", n))
    val g1 = ghost
      .with("retryIds", if (doesRetry) ghost.retryIds.union(Set(c2.nextOp)) else ghost.retryIds)
      .with("unreported",
            if (wasRetry and outcome == "Collision" and c3.notice != { tag: "Collision", op: r.id })
              ghost.unreported.union(Set(r.id))
            else ghost.unreported)
      .with("doubleRetried", ghost.doubleRetried or (wasRetry and doesRetry))
    all {
      r.id != -1,
      if (r.kind == "Push") outcome != "Collision" or true else outcome != "Rejected",
      core' = c3,
      diskLock' = diskLock,
      ghost' = g1,
      ev' = { kind: r.kind, accepted: true, outcome: outcome, retried: doesRetry },
    }
  }

  // `Event::ReadFailed` for the newest read (or stale read ignored).
  action readFails = {
    nondet isLatest = Set(true, false).oneOf()
    val c1 = if (isLatest and core.fresh == "Pending")
               core.with("fresh", "Failed").with("notice", { tag: "ReadFailed", op: -1 })
             else core
    all {
      core' = c1,
      diskLock' = diskLock,
      ghost' = ghost,
      ev' = NO_EV,
    }
  }

  // `Event::StateRead` -> `apply_read` (P20 C1: clears `ReadFailed` when fresh),
  // then `dispatch`.
  action readLands = {
    nondet isLatest = Set(true, false).oneOf()
    nondet seenLock = Set(diskLock, core.snapLock).oneOf()
    val becomesFresh = isLatest and core.fresh != "Fresh"
    val n1 = if (becomesFresh and core.notice.tag == "ReadFailed") NONE else core.notice
    val c1 = core.with("fresh", if (becomesFresh) "Fresh" else core.fresh)
                 .with("snapLock", seenLock)
                 .with("notice", n1)
    nondet drops = oneOf(dropChoices(c1))
    all {
      core' = dispatchWith(c1, drops),
      diskLock' = diskLock,
      ghost' = ghost,
      ev' = NO_EV,
    }
  }

  // `Event::DiskChanged`, `Event::RefreshRequested`, or `Event::StaleLockRemoved`.
  action diskChanged = {
    val c1 = requestRead(core.with("removingLock", false))
    all {
      core' = c1,
      diskLock' = if (core.removingLock) false else diskLock,
      ghost' = ghost,
      ev' = NO_EV,
    }
  }

  // External process acquires or releases `index.lock`.
  action lockFlip = all {
    diskLock' = not(diskLock),
    core' = core, ghost' = ghost, ev' = NO_EV,
  }

  // Any other core event (`OpProgress`, `UndoSnapshotTaken`, `RebasePlanEdited`,
  // `RebaseCancelRequested` on non-queued state): notice & queue state stay put.
  action coreOther = all {
    core' = core, diskLock' = diskLock, ghost' = ghost, ev' = NO_EV,
  }

  action quiescent = all {
    core.running.id == -1, core.queue.length() == 0,
    core' = core, diskLock' = diskLock, ghost' = ghost, ev' = ev,
  }

  // Search bounds live ONLY in `step`, never inside individual actions above.
  action step = any {
    all { core.nextOp < MAX_OPS, userRequest },
    userRefused,
    userCancel,
    userRemoveLock,
    userDismiss,
    opFinished,
    readFails,
    readLands,
    diskChanged,
    lockFlip,
    coreOther,
    quiescent,
  }

  // ---------------------------------------------------------------- invariants

  // I5: a whole-file Stage's first collision never sets a Collision notice
  // (only its retry op in `retryIds`, or a non-Stage op, may show Collision).
  val firstCollisionQuiet =
    core.notice.tag == "Collision" implies not(ghost.stageUserOps.contains(core.notice.op))

  // I6: a second collision is never retried and always reported.
  val secondCollisionReported =
    ghost.unreported == NO_OPS and not(ghost.doubleRetried)

  // I7: active `retry` id always points to a live queued or running op.
  val retryNotStranded =
    core.retry != -1 implies (core.running.id == core.retry or queuedHas(core, core.retry))

  // P20 C1 / R23: once a fresh read lands, `ReadFailed` is gone.
  val readFailedClearedOnFresh =
    core.fresh == "Fresh" implies core.notice.tag != "ReadFailed"

  // P15a: no write runs while stale lock removal is in flight.
  val noWriteDuringLockRemoval =
    core.removingLock implies core.running.id == -1

  val allInvariants = and {
    firstCollisionQuiet,
    secondCollisionReported,
    retryNotStranded,
    readFailedClearedOnFresh,
    noWriteDuringLockRemoval,
  }
}
