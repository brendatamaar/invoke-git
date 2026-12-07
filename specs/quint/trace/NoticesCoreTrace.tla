--------------------------- MODULE NoticesCoreTrace ---------------------------
(* Trace validation wrapper for `specs/quint/notices_core.qnt` (Model 5).    *)
EXTENDS notices_core, Json, IOUtils, Naturals, Sequences, TLC

Traces == JsonDeserialize(IOEnv.TRACES)
N == Len(Traces)

Labels == {
  "userRequest", "userRefused", "userCancel", "userRemoveLock", "userDismiss",
  "opFinished", "readFails", "readLands", "diskChanged", "lockFlip", "coreOther"
}

VARIABLE t, i

ObsOk(line, c, dLock, evRec) ==
  /\ IF "kind" \in DOMAIN line THEN evRec.kind = line.kind ELSE TRUE
  /\ IF "noticeTag" \in DOMAIN line THEN c.notice.tag = line.noticeTag ELSE TRUE
  /\ IF "fresh" \in DOMAIN line THEN c.fresh = line.fresh ELSE TRUE
  /\ IF "queueLen" \in DOMAIN line THEN Len(c.queue) = line.queueLen ELSE TRUE
  /\ IF "running" \in DOMAIN line THEN (c.running.id # -1) = line.running ELSE TRUE
  /\ IF "cancelling" \in DOMAIN line THEN c.running.cancelling = line.cancelling ELSE TRUE
  /\ IF "accepted" \in DOMAIN line THEN evRec.accepted = line.accepted ELSE TRUE
  /\ IF "outcome" \in DOMAIN line THEN evRec.outcome = line.outcome ELSE TRUE
  /\ IF "retried" \in DOMAIN line THEN evRec.retried = line.retried ELSE TRUE
  /\ IF "retryActive" \in DOMAIN line THEN (c.retry # -1) = line.retryActive ELSE TRUE
  /\ IF "snapLock" \in DOMAIN line THEN c.snapLock = line.snapLock ELSE TRUE
  /\ IF "diskLock" \in DOMAIN line THEN dLock = line.diskLock ELSE TRUE

Act(a) ==
  CASE a = "userRequest"    -> userRequest
    [] a = "userRefused"    -> userRefused
    [] a = "userCancel"     -> userCancel
    [] a = "userRemoveLock" -> userRemoveLock
    [] a = "userDismiss"    -> userDismiss
    [] a = "opFinished"     -> opFinished
    [] a = "readFails"      -> readFails
    [] a = "readLands"      -> readLands
    [] a = "diskChanged"    -> diskChanged
    [] a = "lockFlip"       -> lockFlip
    [] a = "coreOther"      -> coreOther
    [] OTHER                -> FALSE

Reach(k, j, st) ==
  IF j > TLCGet(k) THEN TLCSet(k, j) /\ TLCSet(N + k, st) ELSE TRUE

SnapState(c, dLock) ==
  [notice |-> c.notice.tag, fresh |-> c.fresh, queueLen |-> Len(c.queue),
   running |-> c.running.id # -1, retry |-> c.retry,
   snapLock |-> c.snapLock, diskLock |-> dLock]

TraceInit ==
  /\ \A k \in 1..N : TLCSet(k, 0)
  /\ t \in 1..N
  /\ i = 1
  /\ init
  /\ Traces[t][1].action = "init"
  /\ ObsOk(Traces[t][1], core, diskLock, ev)
  /\ Reach(t, 1, SnapState(core, diskLock))

TraceNext ==
  /\ i < Len(Traces[t])
  /\ Act(Traces[t][i + 1].action)
  /\ ObsOk(Traces[t][i + 1], core', diskLock', ev')
  /\ i' = i + 1
  /\ t' = t
  /\ Reach(t, i + 1, SnapState(core', diskLock'))

TraceSpec == TraceInit /\ [][TraceNext]_<<core, diskLock, ghost, ev, t, i>>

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
