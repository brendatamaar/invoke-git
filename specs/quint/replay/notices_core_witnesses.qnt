// F6 replay witnesses for Model 5 core (specs/quint/notices_core.qnt).
//
// Layout and use: specs/quint/replay/README.md and the header of
// refresh_vs_user_witnesses.qnt. `act(name)` is the model's `step` split by
// action name; scripts never use `coreOther` or `quiescent`.
//
// The nondeterministic choices of this model are limited to what the real
// code can produce (docs/phases/F6-model-to-code-replay.md §2): no queued op
// is refused inside `dispatch` (`drops == 0`), every read that lands or
// fails is the newest one (`isLatest == true`), and a read sees the lock
// that is on disk (`seenLock == diskLock`). The guards below pin these
// through the state after each step; `cargo xtask replay-extract` checks
// the recorded picks again.
module notices_core_witnesses {
  import notices_core.* from "../notices_core"

  var replayAction: str
  var replayIdx: int

  action initW = all { init, replayAction' = "initW", replayIdx' = 0 }

  action act(name: str): bool = any {
    all { name == "userRequest", core.nextOp < MAX_OPS, userRequest },
    all { name == "userRefused", userRefused },
    all { name == "userCancel", userCancel },
    all { name == "userRemoveLock", userRemoveLock },
    all { name == "userDismiss", userDismiss },
    all { name == "opFinished", opFinished },
    all { name == "readFails", readFails },
    all { name == "readLands", readLands },
    all { name == "diskChanged", diskChanged },
    all { name == "lockFlip", lockFlip },
    all { name == "coreOther", coreOther },
    all { name == "quiescent", quiescent },
  }

  action scriptStep(script: List[str], ok: bool): bool = all {
    replayIdx < script.length(),
    ok,
    act(script[replayIdx]),
    replayAction' = script[replayIdx],
    replayIdx' = replayIdx + 1,
  }

  val idle = core.running.id == -1 and core.queue.length() == 0 and core.retry == -1
    and not(core.removingLock) and core.notice == NONE

  // A read landed as the newest read and saw the lock on disk.
  val landedFresh = core.fresh == "Fresh" and core.snapLock == diskLock

  // ---- #19 m5_read_failed_clears_on_fresh_keeps_other_errors (C1, P20, R23-R25) --
  // (a) A failed read shows ReadFailed; the next fresh read clears it.
  // (b) A Failed notice of an op stays through a fresh read and a new request.
  pure val S_m5_read_failed_clears_on_fresh_keeps_other_errors = [
    "readFails", "diskChanged", "readLands", "userRequest", "opFinished",
    "readLands", "userRequest",
  ]
  def pre_m5_read_failed_clears_on_fresh_keeps_other_errors(k: int): bool =
    if (k == 0) idle and core.fresh == "Pending" and not(diskLock)
    else if (k == 1) core.fresh == "Failed" and core.notice.tag == "ReadFailed"
    else if (k == 2) core.fresh == "Pending" and core.notice.tag == "ReadFailed"
    else if (k == 3) landedFresh and core.notice == NONE
    else if (k == 4) core.running == { id: 0, kind: "Fetch", cancelling: false }
      and core.queue.length() == 0
    else if (k == 5) core.notice == { tag: "Failed", op: 0 } and core.fresh == "Pending"
      and core.running.id == -1
    else if (k == 6) landedFresh and core.notice == { tag: "Failed", op: 0 }
    else true
  action stepW_m5_read_failed_clears_on_fresh_keeps_other_errors = scriptStep(
    S_m5_read_failed_clears_on_fresh_keeps_other_errors,
    pre_m5_read_failed_clears_on_fresh_keeps_other_errors(replayIdx))
  val w_m5_read_failed_clears_on_fresh_keeps_other_errors =
    replayIdx == S_m5_read_failed_clears_on_fresh_keeps_other_errors.length()
    and core.notice == { tag: "Failed", op: 0 } and core.fresh == "Fresh"
    and core.running.id == 1 and core.running.kind == "Other" and core.queue.length() == 0

  // ---- #20 m5_double_collision_surfaces_notice_no_third_try (R14, R25) -----------
  // A whole-file Stage meets an outside index.lock (silent retry, no
  // notice); the retry meets it again (Collision notice, no third try); the
  // user dismisses the notice.
  pure val S_m5_double_collision_surfaces_notice_no_third_try = [
    "userRequest", "lockFlip", "opFinished", "lockFlip", "readLands",
    "lockFlip", "opFinished", "userDismiss",
  ]
  def pre_m5_double_collision_surfaces_notice_no_third_try(k: int): bool =
    if (k == 0) idle and core.fresh == "Fresh" and not(diskLock) and not(core.snapLock)
    else if (k == 1) core.running == { id: 0, kind: "Stage", cancelling: false }
    else if (k == 2) diskLock
    else if (k == 3) core.notice == NONE and core.retry == 1 and core.fresh == "Pending"
      and core.queue == [{ id: 1, kind: "Stage" }]
    else if (k == 4) not(diskLock)
    else if (k == 5) landedFresh and core.running == { id: 1, kind: "Stage", cancelling: false }
    else if (k == 6) diskLock
    else if (k == 7) core.notice == { tag: "Collision", op: 1 } and core.retry == -1
      and core.queue.length() == 0
    else true
  action stepW_m5_double_collision_surfaces_notice_no_third_try = scriptStep(
    S_m5_double_collision_surfaces_notice_no_third_try,
    pre_m5_double_collision_surfaces_notice_no_third_try(replayIdx))
  val w_m5_double_collision_surfaces_notice_no_third_try =
    replayIdx == S_m5_double_collision_surfaces_notice_no_third_try.length()
    and core.notice == NONE and core.retry == -1 and core.running.id == -1
    and core.queue.length() == 0 and ghost.retryIds == Set(1)
    and not(ghost.doubleRetried) and ghost.unreported == NO_OPS
}
