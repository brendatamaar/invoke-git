// F6 replay witnesses for Model 3 (specs/quint/cancel.qnt).
//
// Layout and use: specs/quint/replay/README.md and the header of
// refresh_vs_user_witnesses.qnt. `act(name)` is the model's `step` split by
// action name; scripts never use `coreOther` or `ended`.
//
// Code steps inside one `git` process (`gitStep`, `pc`, `refLock`) cannot be
// forced one by one in a real git (docs/phases/F6-model-to-code-replay.md
// §2), so every cancel here happens where a hook can pin it: the commit is
// stopped in `pre-commit` (pc 0, nothing published, `landed == false`) or in
// `post-commit` (pc 4 for a killable op, the ref published,
// `landed == true`), or the op is not killable (a pull).
module cancel_witnesses {
  import cancel.* from "../cancel"

  var replayAction: str
  var replayIdx: int

  action initW = all { init, replayAction' = "initW", replayIdx' = 0 }

  action act(name: str): bool = any {
    all { name == "gitStep", gitStep },
    all { name == "gitFails", gitFails },
    all { name == "gitDies", gitDies },
    all { name == "userCancel", userCancel },
    all { name == "shellCancel", shellCancel },
    all { name == "shellPoll", shellPoll },
    all { name == "shellCheckCancel", shellCheckCancel },
    all { name == "shellOutcome", shellOutcome },
    all { name == "coreOpFinished", coreOpFinished },
    all { name == "coreOther", coreOther },
    all { name == "ended", ended },
  }

  action scriptStep(script: List[str], ok: bool): bool = all {
    replayIdx < script.length(),
    ok,
    act(script[replayIdx]),
    replayAction' = script[replayIdx],
    replayIdx' = replayIdx + 1,
  }

  // ---- #13 m3_cancel_killable_commit_in_hook (Law 13, R10, R04) -------------------
  // A commit (killable, undo point taken) waits in its pre-commit hook; the
  // user cancels; the shell kills it: Cancelled, repo unchanged, no lock,
  // undo point pruned.
  pure val S_m3_cancel_killable_commit_in_hook = [
    "shellPoll", "userCancel", "shellCancel", "shellPoll", "shellCheckCancel",
    "gitDies", "shellOutcome", "coreOpFinished",
  ]
  def pre_m3_cancel_killable_commit_in_hook(k: int): bool =
    if (k == 0) killable and hasUndo
    else if (k == 1) alive and pc == 0 and loop == LCheck and not(flagAtPoll)
    else true
  action stepW_m3_cancel_killable_commit_in_hook = scriptStep(
    S_m3_cancel_killable_commit_in_hook, pre_m3_cancel_killable_commit_in_hook(replayIdx))
  val w_m3_cancel_killable_commit_in_hook =
    replayIdx == S_m3_cancel_killable_commit_in_hook.length()
    and core == CEnded and outcome == OCancelled and undo == UPruned
    and pc == 0 and not(landed) and termSent and unchanged
    and not(refLock) and not(indexLock) and not(ownFailure)

  // ---- #14 m3_cancel_lost_race_after_land_keeps_undo (B-C2, P16, R11, Law 8, 13) --
  // A commit (killable, undo point taken) has published its ref and waits in
  // its post-commit hook; the cancel kills the hook: landed() is true, so
  // the outcome is Succeeded and the undo point is kept.
  pure val S_m3_cancel_lost_race_after_land_keeps_undo = [
    "gitStep", "gitStep", "gitStep", "gitStep", "shellPoll",
    "userCancel", "shellCancel", "shellPoll", "shellCheckCancel",
    "gitDies", "shellOutcome", "coreOpFinished",
  ]
  def pre_m3_cancel_lost_race_after_land_keeps_undo(k: int): bool =
    if (k == 0) killable and hasUndo
    else if (k == 5) alive and pc == 4 and ref == 1 and not(refLock)
    else true
  action stepW_m3_cancel_lost_race_after_land_keeps_undo = scriptStep(
    S_m3_cancel_lost_race_after_land_keeps_undo,
    pre_m3_cancel_lost_race_after_land_keeps_undo(replayIdx))
  val w_m3_cancel_lost_race_after_land_keeps_undo =
    replayIdx == S_m3_cancel_lost_race_after_land_keeps_undo.length()
    and core == CEnded and outcome == OSucceeded and undo == UKept
    and landed and termSent and pc == 4 and ref == 1
    and not(refLock) and not(indexLock)

  // ---- #15 m3_cancel_non_killable_pull_not_killed (B-C1, B-C4, P16, R10, Law 13) --
  // A pull (not killable, undo point taken) is running; the cancel is
  // ignored (no CancelOp, no flag, no signal) and the pull completes.
  pure val S_m3_cancel_non_killable_pull_not_killed = [
    "gitStep", "shellPoll", "userCancel",
    "gitStep", "gitStep", "gitStep", "gitStep", "gitStep",
    "shellOutcome", "coreOpFinished",
  ]
  def pre_m3_cancel_non_killable_pull_not_killed(k: int): bool =
    if (k == 0) not(killable) and hasUndo
    else if (k == 2) alive and core == CRunning and pc == 1
    else if (k == 3) core == CRunning and not(cancelCmd)
    else true
  action stepW_m3_cancel_non_killable_pull_not_killed = scriptStep(
    S_m3_cancel_non_killable_pull_not_killed,
    pre_m3_cancel_non_killable_pull_not_killed(replayIdx))
  val w_m3_cancel_non_killable_pull_not_killed =
    replayIdx == S_m3_cancel_non_killable_pull_not_killed.length()
    and not(killable) and core == CEnded and outcome == OSucceeded and undo == UKept
    and not(cancelCmd) and not(cancelFlag) and not(termSent)
    and ref == 1 and index == 1 and worktree == 1
    and not(refLock) and not(indexLock)
}
