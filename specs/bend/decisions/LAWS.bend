# Laws of the one-step decisions (F4), stated over the reference in
# ./REF.bend and the wire format in ./WIRE.bend (docs/phases/
# F4-decision-invariants.md "Desain" §1). Each law is proven by a def of the
# same name in ./PROOF.bend; `bend PROOF.bend --verdict` is the guarantee.
# Only the user changes a law (specs/BRIEF.md, "Kendali perubahan").
#
# covers: see ./REF.bend (every Rust function named there), and
#         crates/harness/src/record.rs (wire encoder) through ./WIRE.bend
# sync: 815faa7
#
# Checks are judged by separate statements where the reference's own
# helpers would only restate themselves (refs by position, the undo
# loop's refs, argv shapes), so a reference that accepted too much fails
# its law.
import Base
import ./REF.bend as R
import ./WIRE.bend as W

# ================================================================ wire

# The codec: decoding an encoded frame gives the frame back.
law wire_decode_encode:
  for +f: W.Frame
  {W.decode(W.encode(f)) == Some{f} : Maybe<&2, W.Frame>}

# ================================================================ R02 (laws 12, 8)

def body_of(i: R.Index) -> Maybe<&2, Nat>:
  match i:
    case R.IAbsent{}:
      None{}
    case R.IFile{b, _}:
      Some{b}

# Same id, same bytes before the trailer (the trailer is collision free).
law index_id_injective:
  for +a: R.Index
  for +b: R.Index
  for +h: {R.id_eq(R.index_id(a), R.index_id(b)) == True{} : Bool}
  {body_of(a) == body_of(b) : Maybe<&2, Nat>}

# A real trailer and an all-zero one (index.skipHash) give the same id for
# the same bytes.
law index_id_ignores_skip_hash:
  for +b: Nat
  for +s1: Bool
  for +s2: Bool
  {R.index_id(R.IFile{b, s1}) == R.index_id(R.IFile{b, s2}) : R.IndexId}

law id_eq_is_equality:
  for +x: R.IndexId
  for +y: R.IndexId
  for +h: {R.id_eq(x, y) == True{} : Bool}
  {x == y : R.IndexId}

law head_eq_is_equality:
  for +x: R.Head
  for +y: R.Head
  for +h: {R.head_eq(x, y) == True{} : Bool}
  {x == y : R.Head}

law file_eq_is_equality:
  for +x: R.WFile
  for +y: R.WFile
  for +h: {R.file_eq(x, y) == True{} : Bool}
  {x == y : R.WFile}

# ================================================================ R01a-e (law 12, rule 4, laws 9, 7)

# R01a: a guard that passes saw no `index.lock`.
law lock_free_pass:
  for +l: Bool
  for +h: {R.is_pass(R.lock_free(l)) == True{} : Bool}
  {l == False{} : Bool}

# R01b: check_values passes only on the expected HEAD and index id.
law values_pass:
  for +eh: R.Head
  for +ei: R.Index
  for +o: R.Obs
  for +h: {R.is_pass(R.values(eh, ei, o)) == True{} : Bool}
  {Bool.and(R.head_eq(R.Obs.head(o), eh), R.id_eq(R.index_id(R.Obs.index(o)), R.index_id(ei))) == True{} : Bool}

# R01b, the other way: the same HEAD and the same index bytes are never
# refused (a refresh changes the bytes, so refusing it is right: D4).
law values_no_false_refusal:
  for +eh: R.Head
  for +ei: R.Index
  for +o: R.Obs
  for +hh: {R.Obs.head(o) == eh : R.Head}
  for +hi: {R.index_id(R.Obs.index(o)) == R.index_id(ei) : R.IndexId}
  {R.values(eh, ei, o) == R.Pass{} : R.Chk}

law index_only_pass:
  for +ei: R.Index
  for +o: R.Obs
  for +h: {R.is_pass(R.index_only(ei, o)) == True{} : Bool}
  {R.id_eq(R.index_id(R.Obs.index(o)), R.index_id(ei)) == True{} : Bool}

# R01c: taking the lock passes only when nobody held it.
law take_pass:
  for +l: Bool
  for +h: {R.is_pass(R.take(l)) == True{} : Bool}
  {l == False{} : Bool}

# R01d: still_holds requires the lock to be ours and the index unchanged.
law still_holds_pass:
  for +ours: Bool
  for +ei: R.Index
  for +o: R.Obs
  for +h: {R.all_pass(R.still_holds(ours, ei, o)) == True{} : Bool}
  {Bool.and(ours, R.id_eq(R.index_id(R.Obs.index(o)), R.index_id(ei))) == True{} : Bool}

# R01e: check_refs passes only when every named ref (by position) holds the
# value the core saw.
law refs_pass:
  for +xs: List<&2, R.RefV>
  for +o: R.Obs
  for +h: {R.is_pass(R.refs_ok(xs, o)) == True{} : Bool}
  for +i: Nat
  for +n: Nat
  for +e: Maybe<&2, Nat>
  for +hi: {List.get(&2, R.RefV, xs, i) == Some{R.RefV{n, e}} : Maybe<&2, R.RefV>}
  {R.mnat_eq(R.peeled_value(n, o), e) == True{} : Bool}

# R01e: check_stash passes only when stash@{i} is the commit addressed.
law stash_pass:
  for +i: Nat
  for +oid: Nat
  for +o: R.Obs
  for +h: {R.is_pass(R.stash_ok(R.StashAt{i, oid}, o)) == True{} : Bool}
  {List.get(&2, Nat, R.Obs.stash(o), i) == Some{oid} : Maybe<&2, Nat>}

# R01e: a discard runs only over the file version it was planned on.
law file_pass:
  for +ef: R.WFile
  for +ff: R.WFile
  for +h: {R.is_pass(R.file_ok(ef, ff)) == True{} : Bool}
  {ff == ef : R.WFile}

# ---------------------------------------------------------------- R01 composition

# A Pass from checks run in order means every one of them passed.
law first_pass_all:
  for +cs: List<&2, R.Chk>
  for +h: {R.first(cs) == R.Pass{} : R.Chk}
  {R.all_pass(cs) == True{} : Bool}

# A refusal names a check that refused, and every check before it passed.
law first_refusal_is_first:
  for +cs: List<&2, R.Chk>
  for +k: R.Code
  for +h: {R.first(cs) == R.Refuse{k} : R.Chk}
  exs n: Nat
  {List.get(&2, R.Chk, cs, n) == Some{R.Refuse{k}} : Maybe<&2, R.Chk>} & {R.all_pass(List.take(&2, R.Chk, cs, n)) == True{} : Bool}

# What a Pass of execute_prechecks guarantees, per runner (with the laws
# above: no lock, HEAD and index as expected, refs, stash, rebase step).
law prechecks_plain:
  for +eh: R.Head
  for +ei: R.Index
  for +er: List<&2, R.RefV>
  for +es: R.StashAt
  for +ef: R.WFile
  for +ff: R.WFile
  for +rb: R.Rebase
  for +o: R.Obs
  for +h: {R.execute_prechecks(R.CPlain{}, R.Pre{eh, ei, er, es, ef, ff, rb}, o) == R.Pass{} : R.Chk}
  {Bool.and(R.is_pass(R.lock_free(R.Obs.lock(o))), Bool.and(R.is_pass(R.values(eh, ei, o)), Bool.and(R.is_pass(R.refs_ok(er, o)), Bool.and(R.is_pass(R.stash_ok(es, o)), R.all_pass(R.rebase_check(rb, o)))))) == True{} : Bool}

law prechecks_staging:
  for +eh: R.Head
  for +ei: R.Index
  for +er: List<&2, R.RefV>
  for +es: R.StashAt
  for +ef: R.WFile
  for +ff: R.WFile
  for +rb: R.Rebase
  for +o: R.Obs
  for +h: {R.execute_prechecks(R.CStaging{}, R.Pre{eh, ei, er, es, ef, ff, rb}, o) == R.Pass{} : R.Chk}
  {Bool.and(R.is_pass(R.lock_free(R.Obs.lock(o))), R.is_pass(R.values(eh, ei, o))) == True{} : Bool}

law prechecks_discard:
  for +eh: R.Head
  for +ei: R.Index
  for +er: List<&2, R.RefV>
  for +es: R.StashAt
  for +ef: R.WFile
  for +ff: R.WFile
  for +rb: R.Rebase
  for +o: R.Obs
  for +h: {R.execute_prechecks(R.CDiscard{}, R.Pre{eh, ei, er, es, ef, ff, rb}, o) == R.Pass{} : R.Chk}
  {Bool.and(R.is_pass(R.lock_free(R.Obs.lock(o))), Bool.and(R.is_pass(R.values(eh, ei, o)), R.is_pass(R.file_ok(ef, ff)))) == True{} : Bool}

law prechecks_commit:
  for +eh: R.Head
  for +ei: R.Index
  for +er: List<&2, R.RefV>
  for +es: R.StashAt
  for +ef: R.WFile
  for +ff: R.WFile
  for +rb: R.Rebase
  for +o: R.Obs
  for +h: {R.execute_prechecks(R.CCommit{}, R.Pre{eh, ei, er, es, ef, ff, rb}, o) == R.Pass{} : R.Chk}
  {Bool.and(R.is_pass(R.lock_free(R.Obs.lock(o))), Bool.and(R.is_pass(R.values(eh, ei, o)), Bool.and(R.is_pass(R.refs_ok(er, o)), Bool.and(R.is_pass(R.stash_ok(es, o)), Bool.and(R.all_pass(R.rebase_check(rb, o)), R.is_pass(R.take(R.Obs.lock(o)))))))) == True{} : Bool}

law prechecks_sequencer:
  for +eh: R.Head
  for +ei: R.Index
  for +er: List<&2, R.RefV>
  for +es: R.StashAt
  for +ef: R.WFile
  for +ff: R.WFile
  for +rb: R.Rebase
  for +o: R.Obs
  for +h: {R.execute_prechecks(R.CSequencer{}, R.Pre{eh, ei, er, es, ef, ff, rb}, o) == R.Pass{} : R.Chk}
  {Bool.and(R.is_pass(R.lock_free(R.Obs.lock(o))), Bool.and(R.is_pass(R.values(eh, ei, o)), Bool.and(R.is_pass(R.refs_ok(er, o)), Bool.and(R.is_pass(R.stash_ok(es, o)), R.all_pass(R.rebase_check(rb, o)))))) == True{} : Bool}

# A patch made from a diff needs the HEAD the diff was made from as well as
# the index: an unstage patch is made from HEAD, and a commit elsewhere can
# leave the index as it was.
law prechecks_patch_index:
  for +eh: R.Head
  for +ei: R.Index
  for +er: List<&2, R.RefV>
  for +es: R.StashAt
  for +ef: R.WFile
  for +ff: R.WFile
  for +rb: R.Rebase
  for +o: R.Obs
  for +h: {R.execute_prechecks(R.CPatchIndex{}, R.Pre{eh, ei, er, es, ef, ff, rb}, o) == R.Pass{} : R.Chk}
  {Bool.and(R.is_pass(R.take(R.Obs.lock(o))), R.is_pass(R.values(eh, ei, o))) == True{} : Bool}

law prechecks_patch_worktree:
  for +eh: R.Head
  for +ei: R.Index
  for +er: List<&2, R.RefV>
  for +es: R.StashAt
  for +ef: R.WFile
  for +ff: R.WFile
  for +rb: R.Rebase
  for +o: R.Obs
  for +h: {R.execute_prechecks(R.CPatchWorktree{}, R.Pre{eh, ei, er, es, ef, ff, rb}, o) == R.Pass{} : R.Chk}
  {Bool.and(R.is_pass(R.lock_free(R.Obs.lock(o))), Bool.and(R.is_pass(R.index_only(ei, o)), Bool.and(Bool.not(R.is_link(ff)), R.mnat_eq(R.file_bytes(ff), R.file_bytes(ef))))) == True{} : Bool}

# The undo snapshot (try_snapshot) is taken only on the disk the point
# describes.
law snapshot_pass:
  for +eh: R.Head
  for +ei: R.Index
  for +er: List<&2, R.RefV>
  for +o: R.Obs
  for +h: {R.snapshot_prechecks(eh, ei, er, o) == R.Pass{} : R.Chk}
  {Bool.and(Bool.not(R.Obs.lock(o)), Bool.and(R.ht_eq(R.head_target(R.Obs.head(o)), R.head_target(eh)), Bool.and(R.is_pass(R.refs_ok(er, o)), R.id_eq(R.index_id(R.Obs.index(o)), R.index_id(ei))))) == True{} : Bool}

# ---------------------------------------------------------------- R05b (law 9)

def rebase_seen(found: Maybe<&2, R.Op>, +s: Nat, +t: Nat, +eo: R.Origin, +app_run: Bool, +o: R.Obs) -> Bool:
  match found:
    case Some{R.ORebase{fs, ft, +fo}}:
      Bool.and(Nat.is_eq(fs, s), Bool.and(Nat.is_eq(ft, t), Bool.and(R.origin_readable(fo), Bool.and(Bool.and(R.origin_readable(eo), R.origin_eq(eo, fo)), Bool.or(app_run, R.is_pass(R.tip_ok(fo, o)))))))
    case _:
      False{}

# A rebase control passes only at the step and total the user saw, with a
# readable origin equal to the expected one, and, for a rebase the app did
# not start, with its branch still at the origin's tip.
law rebase_check_pass:
  for +s: Nat
  for +t: Nat
  for +eo: R.Origin
  for +app_run: Bool
  for +o: R.Obs
  for +h: {R.all_pass(R.rebase_expected(R.ORebase{s, t, eo}, app_run, o)) == True{} : Bool}
  {rebase_seen(R.phase_op(R.Obs.phase(o)), s, t, eo, app_run, o) == True{} : Bool}

# An interactive rebase starts only on a clean phase.
law interactive_needs_clean:
  for +o: R.Obs
  for +h: {R.all_pass(R.rebase_check(R.RbInteractive{}, o)) == True{} : Bool}
  {R.is_clean(R.Obs.phase(o)) == True{} : Bool}

# ================================================================ R03 (laws 8, 9)

def refs_unmoved(before: List<&2, R.RefV>, after: List<&2, R.RefV>, +o: R.Obs) -> Bool:
  match before after:
    case Con{R.RefV{+n, _}, bt} Con{R.RefV{_, a}, at}:
      Bool.and(R.mnat_eq(R.current_value(n, o), a), refs_unmoved(bt, at, o))
    case _ _:
      True{}

def restores_of(rs: List<&2, R.Restore>) -> List<&2, R.RefV>:
  match rs:
    case Nil{}:
      []
    case Con{R.Restore{n, _, b}, t}:
      R.RefV{n, b} <> restores_of(t)

def recorded_of.keep(skip: Bool, r: R.RefV, rest: List<&2, R.RefV>) -> List<&2, R.RefV>:
  match skip:
    case True{}:
      rest
    case False{}:
      r <> rest

# The recorded refs, less HEAD when the head restore puts it back.
def recorded_of(xs: List<&2, R.RefV>, +skip_head: Bool) -> List<&2, R.RefV>:
  match xs:
    case Nil{}:
      []
    case Con{R.RefV{+n, b}, t}:
      recorded_of.keep(Bool.and(skip_head, Nat.is_eq(n, 0n)), R.RefV{n, b}, recorded_of(t, skip_head))

# undo_overwrites_nothing: a refs replay is planned only when the phase is
# clean, HEAD's target is the one the operation left, every recorded ref
# is where the operation left it, and (unless the index was untouched) the
# index is the one it left.
law undo_overwrites_nothing:
  for +ph: R.HTarget
  for +bf: List<&2, R.RefV>
  for +af: List<&2, R.RefV>
  for +ai: R.Index
  for +ah: R.HTarget
  for +ef: R.Effect
  for +rev: R.Reverse
  for +rv: R.Rvb
  for +o: R.Obs
  for +rs: List<&2, R.Restore>
  for +hr: Maybe<&2, R.HRest>
  for +eff: R.Effect
  for +h: {R.undo_plan(Some{R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}}, o) == R.PReplay{rs, hr, eff, None{}, False{}} : R.Plan}
  {Bool.and(R.is_clean(R.Obs.phase(o)), Bool.and(R.ht_eq(R.head_target(R.Obs.head(o)), ah), Bool.and(refs_unmoved(bf, af, o), Bool.or(R.is_untouched(ef), R.id_eq(R.index_id(R.Obs.index(o)), R.index_id(ai)))))) == True{} : Bool}

# undo_restores_recorded (D5): the planned restores are exactly the
# recorded refs, in order, each back to its recorded value, less HEAD when
# the head restore puts it back. No ref is skipped.
law undo_restores_recorded:
  for +ph: R.HTarget
  for +bf: List<&2, R.RefV>
  for +af: List<&2, R.RefV>
  for +ai: R.Index
  for +ah: R.HTarget
  for +ef: R.Effect
  for +rev: R.Reverse
  for +rv: R.Rvb
  for +o: R.Obs
  for +rs: List<&2, R.Restore>
  for +hr: Maybe<&2, R.HRest>
  for +eff: R.Effect
  for +h: {R.undo_plan(Some{R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}}, o) == R.PReplay{rs, hr, eff, None{}, False{}} : R.Plan}
  {restores_of(rs) == recorded_of(bf, R.is_some_hr(hr)) : List<&2, R.RefV>}

# A stash put back finds refs/stash as the drop left it.
law undo_stash_unmoved:
  for +ph: R.HTarget
  for +bf: List<&2, R.RefV>
  for +af: List<&2, R.RefV>
  for +ai: R.Index
  for +ah: R.HTarget
  for +ef: R.Effect
  for +rev: R.Reverse
  for +rv: R.Rvb
  for +o: R.Obs
  for +rs: List<&2, R.Restore>
  for +hr: Maybe<&2, R.HRest>
  for +eff: R.Effect
  for +top: Maybe<&2, Nat>
  for +d: Bool
  for +h: {R.undo_plan(Some{R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}}, o) == R.PReplay{rs, hr, eff, Some{top}, d} : R.Plan}
  {R.mnat_eq(R.current_value(1n, o), R.recorded(1n, af)) == True{} : Bool}

# A discard is written back only on a clean phase.
law undo_discard_clean:
  for +ph: R.HTarget
  for +bf: List<&2, R.RefV>
  for +af: List<&2, R.RefV>
  for +ai: R.Index
  for +ah: R.HTarget
  for +ef: R.Effect
  for +rev: R.Reverse
  for +rv: R.Rvb
  for +o: R.Obs
  for +rs: List<&2, R.Restore>
  for +hr: Maybe<&2, R.HRest>
  for +eff: R.Effect
  for +h: {R.undo_plan(Some{R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}}, o) == R.PReplay{rs, hr, eff, None{}, True{}} : R.Plan}
  {R.is_clean(R.Obs.phase(o)) == True{} : Bool}

# R03b: a replay runs only on the disk the plan was made on.
law replay_checks_disk:
  for +rs: List<&2, R.Restore>
  for +hr: Maybe<&2, R.HRest>
  for +eff: R.Effect
  for +eh: R.Head
  for +ei: R.Index
  for +st: Maybe<&2, Maybe<&2, Nat>>
  for +d: R.DiscardAt
  for +fl: Bool
  for +o: R.Obs
  for +h: {R.undo_replay(rs, hr, eff, eh, ei, st, d, fl, o) == R.Pass{} : R.Chk}
  {R.is_pass(R.first(R.check(eh, ei, o))) == True{} : Bool}

# R03b: a stash goes back only onto the top it expects.
law replay_stash_top:
  for +rs: List<&2, R.Restore>
  for +hr: Maybe<&2, R.HRest>
  for +eff: R.Effect
  for +eh: R.Head
  for +ei: R.Index
  for +top: Maybe<&2, Nat>
  for +d: R.DiscardAt
  for +fl: Bool
  for +o: R.Obs
  for +h: {R.undo_replay(rs, hr, eff, eh, ei, Some{top}, d, fl, o) == R.Pass{} : R.Chk}
  {R.mnat_eq(R.stash_top(R.Obs.stash(o)), top) == True{} : Bool}

# R03b: a discard goes back only over what the discard left.
law replay_discard_file:
  for +rs: List<&2, R.Restore>
  for +hr: Maybe<&2, R.HRest>
  for +eff: R.Effect
  for +eh: R.Head
  for +ei: R.Index
  for +af: R.WFile
  for +fd: R.WFile
  for +fl: Bool
  for +o: R.Obs
  for +h: {R.undo_replay(rs, hr, eff, eh, ei, None{}, R.DiscardAt{af, fd}, fl, o) == R.Pass{} : R.Chk}
  {R.file_eq(fd, af) == True{} : Bool}

def not_bytes(e: R.Effect) -> Bool:
  Bool.not(R.is_restore_bytes(e))

# R03b: a ref replay runs only when every ref still holds its `expect`.
law replay_refs_cas:
  for +rs: List<&2, R.Restore>
  for +hr: Maybe<&2, R.HRest>
  for +eff: R.Effect
  for +eh: R.Head
  for +ei: R.Index
  for +fl: Bool
  for +o: R.Obs
  for +hb: {not_bytes(eff) == True{} : Bool}
  for +h: {R.undo_replay(rs, hr, eff, eh, ei, None{}, R.NoDiscard{}, fl, o) == R.Pass{} : R.Chk}
  {R.restore_ok.go(rs, o) == True{} : Bool}

# R03b: a tree-only point over an index with ITA/skip-worktree/assume-
# unchanged entries is refused as RefusedFlags, never run and never taken
# for a precondition refusal.
law replay_flags_refuse:
  for +rs: List<&2, R.Restore>
  for +hr: Maybe<&2, R.HRest>
  for +eh: R.Head
  for +ei: R.Index
  for +o: R.Obs
  for +hc: {R.is_pass(R.first(R.check(eh, ei, o))) == True{} : Bool}
  {R.undo_replay(rs, hr, R.ERewritesTree{}, eh, ei, None{}, R.NoDiscard{}, True{}, o) == R.Refuse{R.XFlags{}} : R.Chk}

# An index the app itself put there: the one an operation that leaves the
# staged entries alone left, or the one the undo of a point saved before P18
# rebuilt from a tree. The undo of the first kind normally leaves the index
# file alone; a checkout to a detached HEAD may refresh it, and then the next
# undo is refused, which is safe.
def made_by_app(e: R.Effect, next: R.Index, after: R.Index, now: R.Index) -> Bool:
  match e:
    case R.ERewrites{}:
      False{}
    case R.ERestoreBytes{}:
      False{}
    case R.EUntouched{}:
      R.id_eq(R.index_id(next), R.index_id(after))
    case R.ERewritesTree{}:
      R.id_eq(R.index_id(next), R.index_id(now))

# R03d undo_keeps_outside_index_change: an undo never re-anchors the next
# undo point over an index change made outside the app. When the index the
# next point expects changes at all, the undone operation had started on the
# index the next point left (nothing changed it between the two), and the new
# one is an index the app itself made. With undo_overwrites_nothing, a change
# made outside refuses the next undo instead of being dropped by it.
# One step: a change that lands between an app write and the read that
# follows it is an interleaving, not visible here.
law undo_keeps_outside_index_change:
  for +e: R.Effect
  for +before: R.Index
  for +left: R.Index
  for +after: R.Index
  for +now: R.Index
  for +h: {R.id_eq(R.index_id(R.next_after_index(e, before, left, after, now)), R.index_id(left)) == False{} : Bool}
  {Bool.and(R.id_eq(R.index_id(before), R.index_id(left)), made_by_app(e, R.next_after_index(e, before, left, after, now), after, now)) == True{} : Bool}

# R03c: decode accepts only well-formed entries: after_refs name the
# recorded refs in order, ...
law well_formed_names:
  for +ph: R.HTarget
  for +bf: List<&2, R.RefV>
  for +af: List<&2, R.RefV>
  for +ai: R.Index
  for +ah: R.HTarget
  for +ef: R.Effect
  for +rev: R.Reverse
  for +rv: R.Rvb
  for +h: {R.entry_ok(R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}) == True{} : Bool}
  {R.names(bf) == R.names(af) : List<&2, Nat>}

# ... `reversible` is what the reversal implies, ...
law well_formed_reversible:
  for +ph: R.HTarget
  for +bf: List<&2, R.RefV>
  for +af: List<&2, R.RefV>
  for +ai: R.Index
  for +ah: R.HTarget
  for +ef: R.Effect
  for +rev: R.Reverse
  for +rv: R.Rvb
  for +h: {R.entry_ok(R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}) == True{} : Bool}
  {R.rvb_eq(rv, R.reversible_of(rev)) == True{} : Bool}

# ... and an index-bytes restore recorded no ref and no HEAD move.
law well_formed_bytes:
  for +ph: R.HTarget
  for +bf: List<&2, R.RefV>
  for +af: List<&2, R.RefV>
  for +ai: R.Index
  for +ah: R.HTarget
  for +rev: R.Reverse
  for +rv: R.Rvb
  for +h: {R.entry_ok(R.UEntry{ph, bf, af, ai, ah, R.ERestoreBytes{}, rev, rv}) == True{} : Bool}
  {Bool.and(List.is_empty(&2, R.RefV, bf), R.ht_eq(ph, ah)) == True{} : Bool}

# ================================================================ R04 (laws 13, 8)

# R04a cancel_lost_race_is_success: git stopped (kill or refused prompt)
# after its write landed is reported Succeeded.
law cancel_lost_race_is_success:
  for +success: Bool
  {R.shell_report(success, True{}, True{}) == R.RSucceeded{} : R.Report}

# R04b prune_only_unchanged: a point whose snapshot was taken (`Taken`, for
# a request that takes one) is pruned only when the op did not succeed.
# For `Recording` (snapshot not reported) the code prunes whatever the
# outcome; RUN.bend checks at sequence level that Recording never meets
# Succeeded (`R04b:recording`), see the F4 handoff.
law prune_only_unchanged:
  for +u: Bool
  for +rep: R.Report
  for +h: {R.finish_undo(R.PTaken{}, u, True{}, R.is_succeeded(rep)) == R.FPrune{} : R.Fin}
  {R.is_succeeded(rep) == False{} : Bool}

# Named assumption (docs/phases/F4 Q6, amended 2026-12-04): git that fails by
# itself (not stopped) publishes nothing unless it stopped on a conflict
# observed on disk (paused operation: merge/revert/cherry-pick/rebase/am, or
# unmerged index entries such as stash apply/pop conflict). Not guaranteed by
# the code; RUN.bend checks it on every Failed (`R04b:atomic`).
def git_failure_is_atomic(success: Bool, stopped: Bool, landed: Bool, conflicted: Bool) -> Data:
  {Bool.and(Bool.not(success), Bool.and(Bool.not(stopped), Bool.and(landed, Bool.not(conflicted)))) == False{} : Bool}

# R04a with R04b: under git_failure_is_atomic, a taken point is pruned only
# when the write did not land, or git failed on its own into a conflict
# (DECISIONS.md 2026-11-23: conflict drops the undo point; recovery is abort).
# For a stopped (cancelled/declined) write, a landed write is never pruned.
law prune_never_drops_a_landed_write:
  for +success: Bool
  for +stopped: Bool
  for +landed: Bool
  for +conflicted: Bool
  for +u: Bool
  for +atomic: git_failure_is_atomic(success, stopped, landed, conflicted)
  for +h: {R.finish_undo(R.PTaken{}, u, True{}, R.is_succeeded(R.shell_report(success, stopped, landed))) == R.FPrune{} : R.Fin}
  {Bool.or(Bool.not(landed), Bool.and(Bool.not(stopped), conflicted)) == True{} : Bool}

# ================================================================ R05a (law 9)

# control_hits_seen_op: a control passes only when the paused operation is
# the one the user saw (step and origin included).
law control_hits_seen_op:
  for +c: R.Control
  for +e: R.Op
  for +p: R.Phase
  for +h: {R.plan_control(c, e, p) == R.CtlPass{} : R.Ctl}
  {R.op_eq_m(R.phase_op(p), e) == True{} : Bool}

def ready(p: R.Phase) -> Bool:
  match p:
    case R.PPaused{op, n, st}:
      Bool.and(Nat.is_eq(n, 0n), Bool.not(Bool.and(R.is_rebase(op), st)))
    case _:
      False{}

# Continue passes only with every file resolved and nothing staged at a
# rebase stop with no commit waiting.
law continue_needs_ready:
  for +e: R.Op
  for +p: R.Phase
  for +h: {R.plan_control(R.KContinue{}, e, p) == R.CtlPass{} : R.Ctl}
  {ready(p) == True{} : Bool}

# Skip passes only for a rebase or `git am`.
law skip_needs_sequencer:
  for +e: R.Op
  for +p: R.Phase
  for +h: {R.plan_control(R.KSkip{}, e, p) == R.CtlPass{} : R.Ctl}
  {R.can_skip(e) == True{} : Bool}

# ================================================================ R06 (law 10)

# force_only_with_lease: a force push is leased against the tracking ref's
# snapshot value; a plain push has no lease.
law force_only_with_lease:
  for +read: Bool
  for +hd: R.Head
  for +tr: Maybe<&2, Nat>
  for +l: Maybe<&2, Nat>
  for +h: {R.request_push(read, hd, True{}, tr) == R.PREnqueue{l} : R.PushReq}
  {Bool.and(Maybe.is_some(&2, Nat, l), R.mnat_eq(l, tr)) == True{} : Bool}

law plain_push_no_lease:
  for +read: Bool
  for +hd: R.Head
  for +tr: Maybe<&2, Nat>
  for +l: Maybe<&2, Nat>
  for +h: {R.request_push(read, hd, False{}, tr) == R.PREnqueue{l} : R.PushReq}
  {l == None{} : Maybe<&2, Nat>}

# no_push_while_paused: a push runs only on the branch it was asked for
# and outside a paused operation.
law no_push_while_paused:
  for +b: Nat
  for +hd: R.Head
  for +p: R.Phase
  for +h: {R.dispatch_push(b, hd, p) == R.PDRun{} : R.PushRun}
  {Bool.and(R.still_on(b, hd), R.allows_local_writes(p)) == True{} : Bool}

def bytes_eq(a: List<&2, Nat>, b: List<&2, Nat>) -> Bool:
  match a b:
    case Nil{} Nil{}:
      True{}
    case Con{x, xt} Con{y, yt}:
      Bool.and(Nat.is_eq(x, y), bytes_eq(xt, yt))
    case _ _:
      False{}

def starts_with(p: List<&2, Nat>, bs: List<&2, Nat>) -> Bool:
  match p bs:
    case Nil{} _:
      True{}
    case Con{x, pt} Con{y, bt}:
      Bool.and(Nat.is_eq(x, y), starts_with(pt, bt))
    case Con{_, _} Nil{}:
      False{}

# A blind force: `--force` or `-f` (or any `--force...` option but the
# lease the runner builds with its value), or a `+` refspec.
def blind(a: R.Arg) -> Bool:
  match a:
    case R.ALit{+bs}:
      Bool.or(starts_with(R.str("--force"), bs), Bool.or(bytes_eq(bs, R.str("-f")), starts_with(R.str("+"), bs)))
    case R.ALease{_, _}:
      False{}
    case R.ARemote{}:
      False{}
    case R.ASpec{_, _}:
      False{}

def none_blind(xs: List<&2, R.Arg>) -> Bool:
  match xs:
    case Nil{}:
      True{}
    case Con{x, t}:
      Bool.and(Bool.not(blind(x)), none_blind(t))

def leases(xs: List<&2, R.Arg>) -> List<&2, R.Lease>:
  match xs:
    case Nil{}:
      []
    case Con{R.ALease{r, o}, t}:
      R.Lease{r, o} <> leases(t)
    case Con{_, t}:
      leases(t)

def lease_list(m: Maybe<&2, R.Lease>) -> List<&2, R.Lease>:
  match m:
    case None{}:
      []
    case Some{l}:
      [l]

# no_blind_force: the argv has no blind force and carries exactly the lease
# of the args (with its expected value), nothing more.
law no_blind_force:
  for +local: Nat
  for +to: Nat
  for +lease: Maybe<&2, R.Lease>
  for +up: Bool
  {none_blind(R.push_argv(local, to, lease, up)) == True{} : Bool}

law lease_in_argv:
  for +local: Nat
  for +to: Nat
  for +lease: Maybe<&2, R.Lease>
  for +up: Bool
  {leases(R.push_argv(local, to, lease, up)) == lease_list(lease) : List<&2, R.Lease>}

# ================================================================ R10 (law 13)

# The requests that change local state in more than one step (part of the
# law: a new request kind is added to this list by change control only).
def non_atomic(r: R.WReq) -> Bool:
  match r:
    case R.QPull{}:
      True{}
    case R.QCreateBranchSwitch{}:
      True{}
    case R.QSwitchBranch{}:
      True{}
    case R.QRenameBranch{}:
      True{}
    case R.QDeleteBranch{}:
      True{}
    case R.QReset{}:
      True{}
    case R.QDiscard{}:
      True{}
    case R.QFile{}:
      True{}
    case R.QFiles{}:
      True{}
    case R.QStashSave{}:
      True{}
    case R.QStashApply{}:
      True{}
    case R.QStashPop{}:
      True{}
    case R.QStashDrop{}:
      True{}
    case R.QResolveFile{}:
      True{}
    case R.QContinue{}:
      True{}
    case R.QSkip{}:
      True{}
    case R.QAbort{}:
      True{}
    case R.QCherryPick{}:
      True{}
    case R.QRevert{}:
      True{}
    case R.QInteractiveRebase{}:
      True{}
    case _:
      False{}

law non_atomic_never_killed:
  for +r: R.WReq
  {Bool.and(non_atomic(r), R.may_kill(r)) == False{} : Bool}

def is_auth(r: R.Running) -> Bool:
  match r:
    case R.RAwaitingAuth{}:
      True{}
    case _:
      False{}

# cancel_respects_kill: a CancelOp goes out only for a request that may be
# killed, or to turn down a credential prompt.
law cancel_respects_kill:
  for +run: R.Running
  for +q: Bool
  for +r: R.WReq
  for +h: {R.cancel(run, q, r) == R.DSendCancel{} : R.CancelD}
  {Bool.or(R.may_kill(r), is_auth(run)) == True{} : Bool}

def agree_all(xs: List<&2, R.GArg>, +k: Bool) -> Bool:
  match xs:
    case Nil{}:
      True{}
    case Con{x, t}:
      Bool.and(R.bool_eq(R.args_may_kill(x), k), agree_all(t, k))

# request_and_args_agree: every GitArgs a request runs with may be killed
# exactly when the request may (the shell's Control and the core agree).
law request_and_args_agree:
  for +r: R.WReq
  {agree_all(R.args_of(r), R.may_kill(r)) == True{} : Bool}
