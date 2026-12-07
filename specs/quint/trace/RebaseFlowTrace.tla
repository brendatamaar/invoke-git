--------------------------- MODULE RebaseFlowTrace ---------------------------
(* Trace validation wrapper for `specs/quint/explore/rebase_flow.qnt`        *)
(* (Model 4). Maps each NDJSON line 1:1 to a model action (`OTHER -> FALSE`).*)
EXTENDS rebase_flow, Json, IOUtils, Naturals, Sequences, TLC

Traces == JsonDeserialize(IOEnv.TRACES)
N == Len(Traces)

Labels == {
  "userEditPlan", "userStartRebase", "userAbort", "userRebaseCancel",
  "userContinue", "userSkip", "userResolve", "userReplay", "userForcePush",
  "userCancelQueued", "shellUndoSnapshot", "coreUndoSnapshotTaken",
  "shellCheck", "shellRecheck", "gitRun", "coreOpFinished",
  "shellRead", "coreStateRead", "coreReadFailed", "watcherEvent",
  "userRefresh", "outsideContinue", "outsideSkip", "outsideResolve",
  "outsideAbort", "outsideRebaseDir", "outsideRebaseDetach",
  "outsideMerge", "outsideOther", "coreOther"
}

VARIABLE t, i

Seen == [
  diskPhase    |-> obsDiskPhase,
  diskOrigin   |-> disk.origin,
  diskStep     |-> disk.step,
  diskConflict |-> disk.conflict,
  diskPause    |-> obsDiskPause,
  appRebase    |-> obsAppRebase,
  intent       |-> obsIntent,
  queueLen     |-> Len(app.queue),
  fresh        |-> obsFresh,
  ok           |-> obs.ok,
  readId       |-> obs.readId,
  snapPhase    |-> obsSnapPhase]

ObsOk(k, j, s) ==
  \A f \in DOMAIN s :
    IF f \in DOMAIN Traces[k][j] THEN Traces[k][j][f] = s[f] ELSE TRUE

Act(a) ==
  CASE a = "userEditPlan"          -> userEditPlan
    [] a = "userStartRebase"       -> userStartRebase
    [] a = "userAbort"             -> userAbort
    [] a = "userRebaseCancel"      -> userRebaseCancel
    [] a = "userContinue"          -> userContinue
    [] a = "userSkip"              -> userSkip
    [] a = "userResolve"           -> userResolve
    [] a = "userReplay"            -> userReplay
    [] a = "userForcePush"         -> userForcePush
    [] a = "userCancelQueued"      -> userCancelQueued
    [] a = "shellUndoSnapshot"     -> shellUndoSnapshot
    [] a = "coreUndoSnapshotTaken" -> coreUndoSnapshotTaken
    [] a = "shellCheck"            -> shellCheck
    [] a = "shellRecheck"          -> shellRecheck
    [] a = "gitRun"                -> gitRun
    [] a = "coreOpFinished"        -> coreOpFinished
    [] a = "shellRead"             -> shellRead
    [] a = "coreStateRead"         -> coreStateRead
    [] a = "coreReadFailed"        -> coreReadFailed
    [] a = "watcherEvent"          -> watcherEvent
    [] a = "userRefresh"           -> userRefresh
    [] a = "outsideContinue"       -> outsideContinue
    [] a = "outsideSkip"           -> outsideSkip
    [] a = "outsideResolve"        -> outsideResolve
    [] a = "outsideAbort"          -> outsideAbort
    [] a = "outsideRebaseDir"      -> outsideRebaseDir
    [] a = "outsideRebaseDetach"   -> outsideRebaseDetach
    [] a = "outsideMerge"          -> outsideMerge
    [] a = "outsideOther"          -> outsideOther
    [] a = "coreOther"             -> coreOther
    [] OTHER                       -> FALSE

Reach(k, j, st) ==
  IF j > TLCGet(k) THEN TLCSet(k, j) /\ TLCSet(N + k, st) ELSE TRUE

TraceInit ==
  /\ \A k \in 1..N : TLCSet(k, 0)
  /\ t \in 1..N
  /\ i = 1
  /\ init
  /\ Traces[t][1].action = "init"
  /\ ObsOk(t, 1, Seen)
  /\ Reach(t, 1, Seen)

TraceNext ==
  /\ i < Len(Traces[t])
  /\ Act(Traces[t][i + 1].action)
  /\ ObsOk(t, i + 1, Seen')
  /\ i' = i + 1
  /\ t' = t
  /\ Reach(t, i + 1, Seen')

vars == <<disk, app, job, readsRequested, readsCaptured, watcherPending,
          outsideCount, userCount, abortWanted, controlMismatch,
          movedUntargeted, pushedWhileRebasing, continuedNoCommitWithStaged,
          obs, t, i>>

TraceSpec == TraceInit /\ [][TraceNext]_vars

Verdict(k) ==
  LET r == TLCGet(k) IN
  IF r = Len(Traces[k])
  THEN PrintT("TRACE " \o ToString(k) \o " ACCEPTED (" \o ToString(r) \o " lines)")
  ELSE LET line == Traces[k][r + 1] IN
    /\ PrintT("TRACE " \o ToString(k) \o " REJECTED at line " \o ToString(r + 1)
         \o " " \o ToString(line) \o ": "
         \o (IF line.action \in Labels \cup {"init"}
               THEN "action not enabled here, or observed state differs"
               ELSE "action not in model")
         \o "; last matched line " \o ToString(r) \o ", model state "
         \o (IF r = 0 THEN "none" ELSE ToString(TLCGet(N + k))))
    /\ FALSE

Postcondition == FALSE \notin {Verdict(k) : k \in 1..N}
==============================================================================
