// F6 replay witnesses for Model 2 (specs/quint/fetch_vs_local.qnt).
//
// Layout and use: specs/quint/replay/README.md and the header of
// refresh_vs_user_witnesses.qnt. `act(name)` is the model's `step` split by
// action name, with `step`'s guards; scripts never use `coreOther` or
// `quiescent`. The network never fails in these cases: `cargo xtask
// replay-extract` also checks the nondet picks `ok`/`net` it cannot see in
// the state.
module fetch_vs_local_witnesses {
  import fetch_vs_local.* from "../fetch_vs_local"

  var replayAction: str
  var replayIdx: int

  action initW = all { init, replayAction' = "initW", replayIdx' = 0 }

  action act(name: str): bool = any {
    all { name == "remoteMoves", nextId < MAX_ID, remoteMoves },
    all { name == "outsideFetch", outsideFetch },
    all { name == "userCommit", nextId < MAX_ID, userCommit },
    all { name == "userRequestFetch", queue.length() < MAX_QUEUE, userRequestFetch },
    all { name == "userRequestPush", queue.length() < MAX_QUEUE, userRequestPush },
    all { name == "shellFetchDone", shellFetchDone },
    all { name == "shellPushDone", shellPushDone },
    all { name == "coreOpFinished", coreOpFinished },
    all { name == "coreStateRead", coreStateRead },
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

  // The app has read the repo and nothing is queued or running.
  val settledIdle = snapRead and fresh and queue.length() == 0 and running.kind == ""

  // `local` is a commit made just now (not a return to an older one).
  val localIsNew = local == nextId - 1 and local != 0 and local != remote

  // ---- #10 m2_remote_moves_force_push_rejected (Law 10, R06, R07) -----------------
  // Fetch, read (lease r0), someone pushes r1, the user commits and force
  // pushes: the remote refuses the lease r0.
  pure val S_m2_remote_moves_force_push_rejected = [
    "userRequestFetch", "shellFetchDone", "coreOpFinished", "coreStateRead",
    "remoteMoves", "userCommit", "userRequestPush", "shellPushDone",
  ]
  def pre_m2_remote_moves_force_push_rejected(k: int): bool =
    if (k == 0) settledIdle and tracking == -1
    else if (k == 1) running.kind == "Fetch"
    else if (k == 2) tracking == remote and shellDone
    else if (k == 4) fresh and snapTracking == remote and running.kind == ""
    else if (k == 6) localIsNew
    else if (k == 7) running.kind == "Push" and running.force and running.lease == snapTracking
      and queue.length() == 0
    else true
  action stepW_m2_remote_moves_force_push_rejected = scriptStep(
    S_m2_remote_moves_force_push_rejected, pre_m2_remote_moves_force_push_rejected(replayIdx))
  val w_m2_remote_moves_force_push_rejected =
    replayIdx == S_m2_remote_moves_force_push_rejected.length()
    and pushes.length() == 1 and pushes[0].force and not(pushes[0].accepted)
    and pushes[0].lease == pushes[0].snapAtRequest
    and pushes[0].lease != pushes[0].remoteAtPush
    and remote != local

  // ---- #11 m2_outside_fetch_before_read_uses_snap_lease (M2-1, Law 10, R07) -------
  // Someone pushes r1, another process fetches it before our read lands: a
  // force push uses the snapshot lease r0 and is refused; after the read
  // lands, the next force push carries r1 and is taken.
  pure val S_m2_outside_fetch_before_read_uses_snap_lease = [
    "remoteMoves", "outsideFetch", "userRequestPush", "shellPushDone",
    "coreOpFinished", "coreStateRead", "userRequestPush", "shellPushDone",
  ]
  def pre_m2_outside_fetch_before_read_uses_snap_lease(k: int): bool =
    if (k == 0) settledIdle and tracking == 0 and snapTracking == 0
    else if (k == 2) fresh and tracking == remote and snapTracking != tracking
    else if (k == 3) running.kind == "Push" and running.force and running.lease == snapTracking
      and queue.length() == 0
    else if (k == 6) fresh and snapTracking == tracking and running.kind == ""
    else if (k == 7) running.kind == "Push" and running.force and running.lease == snapTracking
      and queue.length() == 0
    else true
  action stepW_m2_outside_fetch_before_read_uses_snap_lease = scriptStep(
    S_m2_outside_fetch_before_read_uses_snap_lease,
    pre_m2_outside_fetch_before_read_uses_snap_lease(replayIdx))
  val w_m2_outside_fetch_before_read_uses_snap_lease =
    replayIdx == S_m2_outside_fetch_before_read_uses_snap_lease.length()
    and pushes.length() == 2
    and pushes[0].force and not(pushes[0].accepted) and pushes[0].lease != pushes[0].remoteAtPush
    and pushes[1].force and pushes[1].accepted and pushes[1].lease == pushes[1].remoteAtPush

  // ---- #12 m2_fetch_never_moves_local (fetchNeverMovesALocalBranch) ---------------
  // Someone pushes, the user commits, our fetch updates the tracking ref only.
  pure val S_m2_fetch_never_moves_local = [
    "remoteMoves", "userCommit", "userRequestFetch", "shellFetchDone",
    "coreOpFinished", "coreStateRead",
  ]
  def pre_m2_fetch_never_moves_local(k: int): bool =
    if (k == 0) settledIdle
    else if (k == 2) localIsNew
    else if (k == 3) running.kind == "Fetch"
    else if (k == 4) tracking == remote and shellDone
    else true
  action stepW_m2_fetch_never_moves_local = scriptStep(
    S_m2_fetch_never_moves_local, pre_m2_fetch_never_moves_local(replayIdx))
  val w_m2_fetch_never_moves_local =
    replayIdx == S_m2_fetch_never_moves_local.length()
    and fresh and tracking == remote and snapTracking == remote
    and local == localByUser and local != remote and pushes.length() == 0
}
