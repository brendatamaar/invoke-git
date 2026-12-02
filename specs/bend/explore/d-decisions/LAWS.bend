# Area D (F1, exploratory): candidate invariants of the one-step decisions.
# Laws say what SHOULD hold by intent (PRD laws 8, 9, 11, 12;
# docs/spec/core-design.md; code comments; docs/DECISIONS.md), not what the
# code does. A disproved law stays as written; see FINDINGS.md.
#
# covers: crates/shell/src/precondition.rs (index_id, check, check_values,
#           IndexLock::acquire),
#         crates/core/src/step.rs (dispatch: `based_on` checks of
#           WriteRequest::File / Files, `state.ops.retry`),
#         crates/shell/src/runner.rs (execute), crates/shell/src/staging.rs
#           (write_paths),
#         crates/core/src/undo.rs (UndoStack::top, plan, head_restore,
#           current_value),
#         crates/shell/src/undo.rs (try_snapshot, replay_outcome,
#           restore_index_bytes)
#   through the reference in ./decisions.bend.
# sync: 2c212fa
import Base
import ./decisions.bend as D

# ================================================================ the write guard

# G1 (law 12, verification.md "Bend"): if the guard accepts a write, no
# `index.lock` is held and HEAD and the index id on disk are the expected
# ones.
law guard_accepts_only_the_expected_disk:
  for +skip: Bool
  for +lock: Bool
  for +eh: Nat
  for +ei: D.IndexId
  for +dh: Nat
  for +df: D.IndexFile
  for +h: {D.is_accept(D.check(skip, D.Expect{eh, ei}, D.Disk{lock, dh, df})) == True{} : Bool}
  {Bool.and(Bool.not(lock), Bool.and(Nat.is_eq(dh, eh), D.id_eq(D.index_id(skip, df), ei))) == True{} : Bool}

# G2 (rule 4 "refuses if disk changed", law 11): a write that the guard
# accepts runs on the index content it was planned on. `sf` is the index
# file the core's snapshot (and so `expect`) was read from.
law guard_accepts_only_the_planned_index:
  for +skip: Bool
  for +lock: Bool
  for +sh: Nat
  for +sf: D.IndexFile
  for +dh: Nat
  for +df: D.IndexFile
  for +h: {D.is_accept(D.check(skip, D.Expect{sh, D.index_id(skip, sf)}, D.Disk{lock, dh, df})) == True{} : Bool}
  {D.content(sf) == D.content(df) : List<&2, D.Entry>}

# G2c: G2 for the default index format (a real SHA trailer).
law guard_accepts_only_the_planned_index_checksum:
  for +lock: Bool
  for +sh: Nat
  for +sf: D.IndexFile
  for +dh: Nat
  for +df: D.IndexFile
  for +h: {D.is_accept(D.check(False{}, D.Expect{sh, D.index_id(False{}, sf)}, D.Disk{lock, dh, df})) == True{} : Bool}
  {D.content(sf) == D.content(df) : List<&2, D.Entry>}

# G3 (tasks/024.DONE.md question 1, DECISIONS 2026-12-01 rationale): a
# rewrite of the index that keeps its content (a refresh by `git status`)
# is not a change: with no lock and the same HEAD, the guard accepts.
law guard_ignores_a_refresh:
  for +skip: Bool
  for +sh: Nat
  for +sf: D.IndexFile
  for +df: D.IndexFile
  for +same: {D.content(sf) == D.content(df) : List<&2, D.Entry>}
  {D.is_accept(D.check(skip, D.Expect{sh, D.index_id(skip, sf)}, D.Disk{False{}, sh, df})) == True{} : Bool}

# G4: taking the lock (staging.rs, undo.rs) decides exactly as the plain
# check (runner.rs) on the same disk.
law acquire_decides_as_check:
  for +skip: Bool
  for +x: D.Expect
  for +d: D.Disk
  {D.acquire(skip, x, d) == D.check(skip, x, d) : D.Verdict}

# ================================================================ whole-file stage and its retry

# W1 (rule 4, law 12; DECISIONS 2026-12-01 "retry"): a whole-file stage or
# unstage of path `p`, planned on index `base` (`based_on`), runs only if
# nobody else changed the entry of `p` since `base`, retry or not.
law stage_keeps_changes_to_its_path:
  for +skip: Bool
  for +is_retry: Bool
  for +p: Nat
  for +base: D.IndexFile
  for +s: D.Snap
  for +lock: Bool
  for +dh: Nat
  for +df: D.IndexFile
  for +h: {D.is_accept(D.file_write(skip, is_retry, D.index_id(skip, base), s, D.Disk{lock, dh, df})) == True{} : Bool}
  {D.lookup(p, D.content(base)) == D.lookup(p, D.content(df)) : Maybe<&2, D.Entry>}

# W1n: W1 for a first attempt (no retry) on the default index format.
law stage_keeps_changes_to_its_path_first_attempt:
  for +p: Nat
  for +base: D.IndexFile
  for +s: D.Snap
  for +lock: Bool
  for +dh: Nat
  for +df: D.IndexFile
  for +h: {D.is_accept(D.file_write(False{}, False{}, D.index_id(False{}, base), s, D.Disk{lock, dh, df})) == True{} : Bool}
  {D.lookup(p, D.content(base)) == D.lookup(p, D.content(df)) : Maybe<&2, D.Entry>}

# ================================================================ the undo decision

# The recorded refs an undo must put back: all of them, except `HEAD`
# itself when the head restore moves it (undo.rs plan comment).
def recorded.keep(skip: Bool, n: Nat, o: Maybe<&2, Nat>, rest: List<&2, D.RefVal>) -> List<&2, D.RefVal>:
  match skip:
    case True{}:
      rest
    case False{}:
      D.RefVal{n, o} <> rest

def recorded(refs: List<&2, D.RefVal>, +head_some: Bool) -> List<&2, D.RefVal>:
  match refs:
    case Nil{}:
      []
    case Con{D.RefVal{+n, o}, rt}:
      recorded.keep(Bool.and(head_some, Nat.is_eq(n, 0n)), n, o, recorded(rt, head_some))

# What a replay writes: each restored ref with the value it puts back.
def restored(rs: List<&2, D.Restore>) -> List<&2, D.RefVal>:
  match rs:
    case Nil{}:
      []
    case Con{D.Restore{n, _, r}, rt}:
      D.RefVal{n, r} <> restored(rt)

# Whether `plan` accepted the undo of refs and index.
def is_replay(p: D.Plan) -> Bool:
  match p:
    case D.Refused{_}:
      False{}
    case D.Replay{_, _, _}:
      True{}
    case D.StashReplay{}:
      False{}
    case D.DiscardReplay{}:
      False{}

# U1 (laws 8, 9): an accepted undo puts back exactly the refs its point
# recorded, each to its recorded value, in order, and no other ref.
law undo_restores_exactly_the_recorded_refs:
  for +e: D.UEntry
  for +d: D.UDisk
  for +rs: List<&2, D.Restore>
  for +hr: Maybe<&2, D.HeadRestore>
  for +eff: D.Effect
  for +h: {D.plan(Some{e}, d) == D.Replay{rs, hr, eff} : D.Plan}
  {restored(rs) == recorded(D.UEntry.refs(e), D.is_some_hr(hr)) : List<&2, D.RefVal>}

# U2 (law 8, core-design "Undo design": undo never overwrites someone
# else's change): an accepted undo that rewrites the index finds the index
# content the operation left (`af`) still on disk (`df`).
law undo_overwrites_no_index_change:
  for +skip: Bool
  for +ph: D.HeadT
  for +refs: List<&2, D.RefVal>
  for +effect: D.Effect
  for +rev: D.Rev
  for +arefs: List<&2, D.RefVal>
  for +af: D.IndexFile
  for +ah: D.HeadT
  for +ok: Bool
  for +clean: Bool
  for +dhead: D.Head
  for +drefs: List<&2, D.RefVal>
  for +df: D.IndexFile
  for +rs: List<&2, D.Restore>
  for +hr: Maybe<&2, D.HeadRestore>
  for +eff: D.Effect
  for +h: {D.plan(Some{D.UEntry{ph, refs, effect, rev, arefs, D.index_id(skip, af), ah, ok}}, D.UDisk{clean, dhead, drefs, D.index_id(skip, df)}) == D.Replay{rs, hr, eff} : D.Plan}
  for +rewrites: {D.is_untouched(effect) == False{} : Bool}
  {D.content(af) == D.content(df) : List<&2, D.Entry>}

# U2c: U2 for the default index format (a real SHA trailer).
law undo_overwrites_no_index_change_checksum:
  for +ph: D.HeadT
  for +refs: List<&2, D.RefVal>
  for +effect: D.Effect
  for +rev: D.Rev
  for +arefs: List<&2, D.RefVal>
  for +af: D.IndexFile
  for +ah: D.HeadT
  for +ok: Bool
  for +clean: Bool
  for +dhead: D.Head
  for +drefs: List<&2, D.RefVal>
  for +df: D.IndexFile
  for +rs: List<&2, D.Restore>
  for +hr: Maybe<&2, D.HeadRestore>
  for +eff: D.Effect
  for +h: {D.plan(Some{D.UEntry{ph, refs, effect, rev, arefs, D.index_id(False{}, af), ah, ok}}, D.UDisk{clean, dhead, drefs, D.index_id(False{}, df)}) == D.Replay{rs, hr, eff} : D.Plan}
  for +rewrites: {D.is_untouched(effect) == False{} : Bool}
  {D.content(af) == D.content(df) : List<&2, D.Entry>}

# U3 (law 8): an undo that rewrites the index puts back the index content
# its point saved, exactly.
law undo_restores_the_index_exactly:
  for +effect: D.Effect
  for +before: D.IndexFile
  for +now: D.IndexFile
  for +rewrites: {D.is_untouched(effect) == False{} : Bool}
  {D.content(D.undo_index(effect, before, now)) == D.content(before) : List<&2, D.Entry>}

# U3b: the byte restore (whole-file stage and unstage) is exact.
law undo_restore_bytes_is_exact:
  for +before: D.IndexFile
  for +now: D.IndexFile
  {D.undo_index(D.RestoreBytes{}, before, now) == before : D.IndexFile}

# U4 (tasks/024.DONE.md question 1): an index refresh after an operation
# does not take its undo away: if the undo is accepted on the disk the
# operation left, it is accepted on that disk with the index rewritten to
# the same content.
law undo_ignores_a_refresh:
  for +skip: Bool
  for +ph: D.HeadT
  for +refs: List<&2, D.RefVal>
  for +effect: D.Effect
  for +rev: D.Rev
  for +arefs: List<&2, D.RefVal>
  for +af: D.IndexFile
  for +ah: D.HeadT
  for +ok: Bool
  for +clean: Bool
  for +dhead: D.Head
  for +drefs: List<&2, D.RefVal>
  for +df: D.IndexFile
  for +same: {D.content(af) == D.content(df) : List<&2, D.Entry>}
  for +h: {is_replay(D.plan(Some{D.UEntry{ph, refs, effect, rev, arefs, D.index_id(skip, af), ah, ok}}, D.UDisk{clean, dhead, drefs, D.index_id(skip, af)})) == True{} : Bool}
  {is_replay(D.plan(Some{D.UEntry{ph, refs, effect, rev, arefs, D.index_id(skip, af), ah, ok}}, D.UDisk{clean, dhead, drefs, D.index_id(skip, df)})) == True{} : Bool}
