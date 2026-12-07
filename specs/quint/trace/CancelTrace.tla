------------------------------ MODULE CancelTrace -----------------------------
(* Trace validation wrapper for `specs/quint/cancel.qnt` (Model 3).          *)
(* Each trace is one cancelled `RunGit` slice. Internal unobserved OS git    *)
(* steps (`gitStep`, `gitFails`, `gitDies`) may advance between observed     *)
(* core/shell lines via a bounded internal closure (`gitSteps <= 6`).        *)
(* Every observed core/shell step consumes strictly 1 trace line.            *)
EXTENDS cancel, Json, IOUtils, Naturals, Sequences, TLC

Traces == JsonDeserialize(IOEnv.TRACES)
N == Len(Traces)

Labels == {
  "userCancel", "shellCancel", "shellPoll", "shellCheckCancel",
  "shellOutcome", "coreOpFinished", "coreOther"
}

VARIABLE t, i, gsteps

ObsOk(line, k, u, c, cCmd, cFlag, tSent, lnd, out, und, idxLock) ==
  /\ IF "killable" \in DOMAIN line THEN k = line.killable ELSE TRUE
  /\ IF "hasUndo" \in DOMAIN line THEN u = line.hasUndo ELSE TRUE
  /\ IF "core" \in DOMAIN line THEN VariantTag(c) = line.core ELSE TRUE
  /\ IF "cancelCmd" \in DOMAIN line THEN cCmd = line.cancelCmd ELSE TRUE
  /\ IF "cancelFlag" \in DOMAIN line THEN cFlag = line.cancelFlag ELSE TRUE
  /\ IF "termSent" \in DOMAIN line THEN tSent = line.termSent ELSE TRUE
  /\ IF "landed" \in DOMAIN line THEN lnd = line.landed ELSE TRUE
  /\ IF "outcome" \in DOMAIN line THEN VariantTag(out) = line.outcome ELSE TRUE
  /\ IF "undo" \in DOMAIN line THEN VariantTag(und) = line.undo ELSE TRUE
  /\ IF "indexLock" \in DOMAIN line THEN idxLock = line.indexLock ELSE TRUE

Act(a) ==
  CASE a = "userCancel"       -> userCancel
    [] a = "shellCancel"      -> shellCancel
    [] a = "shellPoll"        -> shellPoll
    [] a = "shellCheckCancel" -> shellCheckCancel
    [] a = "shellOutcome"     -> shellOutcome
    [] a = "coreOpFinished"   -> coreOpFinished
    [] a = "coreOther"        -> coreOther
    [] OTHER                  -> FALSE

Reach(k, j, st) ==
  IF j > TLCGet(k) THEN TLCSet(k, j) /\ TLCSet(N + k, st) ELSE TRUE

SnapState(k, u, c, cCmd, cFlag, tSent, out, und, p, al) ==
  [killable |-> k, hasUndo |-> u, core |-> VariantTag(c),
   cancelCmd |-> cCmd, cancelFlag |-> cFlag, termSent |-> tSent,
   outcome |-> VariantTag(out), undo |-> VariantTag(und),
   pc |-> p, alive |-> al]

TraceInit ==
  /\ \A k \in 1..N : TLCSet(k, 0)
  /\ t \in 1..N
  /\ i = 1
  /\ gsteps = 0
  /\ init
  /\ Traces[t][1].action = "init"
  /\ ObsOk(Traces[t][1], killable, hasUndo, core, cancelCmd, cancelFlag,
           termSent, landed, outcome, undo, indexLock)
  /\ Reach(t, 1, SnapState(killable, hasUndo, core, cancelCmd, cancelFlag,
           termSent, outcome, undo, pc, alive))

\* Unobserved internal OS git step (bounded to <= 6 between trace lines).
InternalGit ==
  /\ i < Len(Traces[t])
  /\ gsteps < 6
  /\ (gitStep \/ gitFails \/ gitDies)
  /\ gsteps' = gsteps + 1
  /\ i' = i
  /\ t' = t

\* Observed core/shell step: consumes strictly 1 trace line.
ObservedStep ==
  /\ i < Len(Traces[t])
  /\ Act(Traces[t][i + 1].action)
  /\ ObsOk(Traces[t][i + 1], killable', hasUndo', core', cancelCmd', cancelFlag',
           termSent', landed', outcome', undo', indexLock')
  /\ i' = i + 1
  /\ gsteps' = 0
  /\ t' = t
  /\ Reach(t, i + 1, SnapState(killable', hasUndo', core', cancelCmd', cancelFlag',
           termSent', outcome', undo', pc', alive'))

TraceNext == ObservedStep \/ InternalGit

TraceSpec == TraceInit /\ [][TraceNext]_<<platform, killable, hasUndo, pc, alive,
  exitOk, ownFailure, cancelCmd, cancelFlag, termSent, loop, flagAtPoll, landed,
  core, outcome, undo, ref, index, worktree, refLock, indexLock, t, i, gsteps>>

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
