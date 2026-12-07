------------------------------ MODULE FetchTrace ------------------------------
(* Trace validation wrapper for `specs/quint/fetch_vs_local.qnt` (Model 2).  *)
(* Generated `fetch_vs_local.tla` comes from `quint compile --target tlaplus`*)
(* This wrapper only maps trace lines to model actions (no catch-all).       *)
EXTENDS fetch_vs_local, Json, IOUtils, Naturals, Sequences, TLC

Traces == JsonDeserialize(IOEnv.TRACES)
N == Len(Traces)

Labels == {
  "remoteMoves", "outsideFetch", "userCommit",
  "userRequestFetch", "userRequestPush",
  "shellFetchDone", "shellPushDone",
  "coreOpFinished", "coreStateRead", "coreOther"
}

VARIABLE t, i

\* Use IF (never \/) inside actions so TLC does not branch nondeterministically.
ObsOk(line, rem, trk, snapTrk, loc, evRec) ==
  /\ IF "remote" \in DOMAIN line THEN rem = line.remote ELSE TRUE
  /\ IF "tracking" \in DOMAIN line THEN trk = line.tracking ELSE TRUE
  /\ IF "snapTracking" \in DOMAIN line THEN snapTrk = line.snapTracking ELSE TRUE
  /\ IF "local" \in DOMAIN line THEN loc = line.local ELSE TRUE
  /\ IF "force" \in DOMAIN line THEN evRec.force = line.force ELSE TRUE
  /\ IF "lease" \in DOMAIN line THEN evRec.lease = line.lease ELSE TRUE
  /\ IF "accepted" \in DOMAIN line THEN evRec.accepted = line.accepted ELSE TRUE
  /\ IF "ok" \in DOMAIN line THEN evRec.ok = line.ok ELSE TRUE
  /\ IF "kind" \in DOMAIN line THEN evRec.kind = line.kind ELSE TRUE

Act(a) ==
  CASE a = "remoteMoves"      -> remoteMoves
    [] a = "outsideFetch"     -> outsideFetch
    [] a = "userCommit"       -> userCommit
    [] a = "userRequestFetch" -> userRequestFetch
    [] a = "userRequestPush"  -> userRequestPush
    [] a = "shellFetchDone"   -> shellFetchDone
    [] a = "shellPushDone"    -> shellPushDone
    [] a = "coreOpFinished"   -> coreOpFinished
    [] a = "coreStateRead"    -> coreStateRead
    [] a = "coreOther"        -> coreOther
    [] OTHER                  -> FALSE

Reach(k, j, st) ==
  IF j > TLCGet(k) THEN TLCSet(k, j) /\ TLCSet(N + k, st) ELSE TRUE

SnapState(rem, trk, snapTrk, loc, fr, q, run, sd) ==
  [remote |-> rem, tracking |-> trk, snapTracking |-> snapTrk,
   local |-> loc, fresh |-> fr, queueLen |-> Len(q),
   running |-> run.kind, shellDone |-> sd]

TraceInit ==
  /\ \A k \in 1..N : TLCSet(k, 0)
  /\ t \in 1..N
  /\ i = 1
  /\ init
  /\ Traces[t][1].action = "init"
  /\ ObsOk(Traces[t][1], remote, tracking, snapTracking, local, ev)
  /\ Reach(t, 1, SnapState(remote, tracking, snapTracking, local, fresh, queue, running, shellDone))

TraceNext ==
  /\ i < Len(Traces[t])
  /\ Act(Traces[t][i + 1].action)
  /\ ObsOk(Traces[t][i + 1], remote', tracking', snapTracking', local', ev')
  /\ i' = i + 1
  /\ t' = t
  /\ Reach(t, i + 1, SnapState(remote', tracking', snapTracking', local', fresh', queue', running', shellDone'))

TraceSpec == TraceInit /\ [][TraceNext]_<<remote, tracking, local, localHist, nextId, knownIds,
  snapRead, snapTracking, fresh, seen, queue, running, shellDone,
  localByUser, pushes, ev, t, i>>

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
