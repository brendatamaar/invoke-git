# Area D (F1, exploratory): proofs of LAWS.bend, and the counterexamples of
# the laws that do not hold, as `refute_*` facts the checker evaluates
# (see FINDINGS.md).
#
# covers: crates/shell/src/precondition.rs (index_id, check, check_values,
#           IndexLock::acquire), crates/core/src/step.rs (dispatch `based_on`
#           checks, `state.ops.retry`), crates/shell/src/runner.rs (execute),
#           crates/shell/src/staging.rs (write_paths), crates/core/src/undo.rs
#           (UndoStack::top, plan, head_restore, current_value),
#           crates/shell/src/undo.rs (try_snapshot, replay_outcome,
#           restore_index_bytes), through ./decisions.bend
# sync: 2c212fa
import Base
import ./LAWS.bend as Laws
import ./decisions.bend as D

# ================================================================ small lemmas

def bdisc(b: Bool) -> Type:
  match b:
    case False{}:
      Unit
    case True{}:
      Empty

def false_ne_true(+h: {False{} == True{} : Bool}) -> Empty:
  %h : bdisc(_)
  Unit{}

def absurd(-T: Type, +e: Empty) -> T:
  match e:

def and_l(+a: Bool, +b: Bool, +h: {Bool.and(a, b) == True{} : Bool}) -> {a == True{} : Bool}:
  match a:
    case False{}:
      absurd({False{} == True{} : Bool}, false_ne_true(h))
    case True{}:
      {==}

def and_r(+a: Bool, +b: Bool, +h: {Bool.and(a, b) == True{} : Bool}) -> {b == True{} : Bool}:
  match a:
    case False{}:
      absurd({b == True{} : Bool}, false_ne_true(h))
    case True{}:
      h

def nat_eq_sound(+a: Nat, +b: Nat, +h: {Nat.is_eq(a, b) == True{} : Bool}) -> {a == b : Nat}:
  match a b:
    case 0n 0n:
      {==}
    case 0n 1n+q:
      absurd({0n == 1n+q : Nat}, false_ne_true(h))
    case 1n+p 0n:
      absurd({1n+p == 0n : Nat}, false_ne_true(h))
    case 1n+p 1n+q:
      +e = nat_eq_sound(p, q, h)
      %e : {1n+p == 1n+_ : Nat}
      {==}

def bool_eq_sound(+a: Bool, +b: Bool, +h: {D.bool_eq(a, b) == True{} : Bool}) -> {a == b : Bool}:
  match a b:
    case False{} False{}:
      {==}
    case False{} True{}:
      absurd({False{} == True{} : Bool}, false_ne_true(h))
    case True{} False{}:
      absurd({True{} == False{} : Bool}, false_ne_true(h))
    case True{} True{}:
      {==}

def entry_eq_sound(+a: D.Entry, +b: D.Entry, +h: {D.entry_eq(a, b) == True{} : Bool}) -> {a == b : D.Entry}:
  match a b:
    case D.Ent{+p1, +b1, +i1} D.Ent{+p2, +b2, +i2}:
      +ep = nat_eq_sound(p1, p2, and_l(Nat.is_eq(p1, p2), Bool.and(Nat.is_eq(b1, b2), D.bool_eq(i1, i2)), h))
      +rest = and_r(Nat.is_eq(p1, p2), Bool.and(Nat.is_eq(b1, b2), D.bool_eq(i1, i2)), h)
      +eb = nat_eq_sound(b1, b2, and_l(Nat.is_eq(b1, b2), D.bool_eq(i1, i2), rest))
      +ei = bool_eq_sound(i1, i2, and_r(Nat.is_eq(b1, b2), D.bool_eq(i1, i2), rest))
      %ep : {D.Ent{p1, b1, i1} == D.Ent{_, b2, i2} : D.Entry}
      %eb : {D.Ent{p1, b1, i1} == D.Ent{p1, _, i2} : D.Entry}
      %ei : {D.Ent{p1, b1, i1} == D.Ent{p1, b1, _} : D.Entry}
      {==}

def entries_eq_sound(+xs: List<&2, D.Entry>, +ys: List<&2, D.Entry>, +h: {D.entries_eq(xs, ys) == True{} : Bool}) -> {xs == ys : List<&2, D.Entry>}:
  match xs ys:
    case Nil{} Nil{}:
      {==}
    case Nil{} Con{+y, +yt}:
      absurd({Nil{} == Con{y, yt} : List<&2, D.Entry>}, false_ne_true(h))
    case Con{+x, +xt} Nil{}:
      absurd({Con{x, xt} == Nil{} : List<&2, D.Entry>}, false_ne_true(h))
    case Con{+x, +xt} Con{+y, +yt}:
      +eh = entry_eq_sound(x, y, and_l(D.entry_eq(x, y), D.entries_eq(xt, yt), h))
      +et = entries_eq_sound(xt, yt, and_r(D.entry_eq(x, y), D.entries_eq(xt, yt), h))
      %eh : {Con{x, xt} == Con{_, yt} : List<&2, D.Entry>}
      %et : {Con{x, xt} == Con{x, _} : List<&2, D.Entry>}
      {==}

def id_eq_sound(+a: D.IndexId, +b: D.IndexId, +h: {D.id_eq(a, b) == True{} : Bool}) -> {a == b : D.IndexId}:
  match a b:
    case D.Absent{} D.Absent{}:
      {==}
    case D.Absent{} D.Checksum{+e, +s}:
      absurd({D.Absent{} == D.Checksum{e, s} : D.IndexId}, false_ne_true(h))
    case D.Absent{} D.Stamp{+l, +m}:
      absurd({D.Absent{} == D.Stamp{l, m} : D.IndexId}, false_ne_true(h))
    case D.Checksum{+e, +s} D.Absent{}:
      absurd({D.Checksum{e, s} == D.Absent{} : D.IndexId}, false_ne_true(h))
    case D.Checksum{+e1, +s1} D.Checksum{+e2, +s2}:
      +ee = entries_eq_sound(e1, e2, and_l(D.entries_eq(e1, e2), Nat.is_eq(s1, s2), h))
      +es = nat_eq_sound(s1, s2, and_r(D.entries_eq(e1, e2), Nat.is_eq(s1, s2), h))
      %ee : {D.Checksum{e1, s1} == D.Checksum{_, s2} : D.IndexId}
      %es : {D.Checksum{e1, s1} == D.Checksum{e1, _} : D.IndexId}
      {==}
    case D.Checksum{+e, +s} D.Stamp{+l, +m}:
      absurd({D.Checksum{e, s} == D.Stamp{l, m} : D.IndexId}, false_ne_true(h))
    case D.Stamp{+l, +m} D.Absent{}:
      absurd({D.Stamp{l, m} == D.Absent{} : D.IndexId}, false_ne_true(h))
    case D.Stamp{+l, +m} D.Checksum{+e, +s}:
      absurd({D.Stamp{l, m} == D.Checksum{e, s} : D.IndexId}, false_ne_true(h))
    case D.Stamp{+l1, +m1} D.Stamp{+l2, +m2}:
      +el = nat_eq_sound(l1, l2, and_l(Nat.is_eq(l1, l2), Nat.is_eq(m1, m2), h))
      +em = nat_eq_sound(m1, m2, and_r(Nat.is_eq(l1, l2), Nat.is_eq(m1, m2), h))
      %el : {D.Stamp{l1, m1} == D.Stamp{_, m2} : D.IndexId}
      %em : {D.Stamp{l1, m1} == D.Stamp{l1, _} : D.IndexId}
      {==}

# The entries a checksum id stands for (the trailer is collision free).
def id_content(i: D.IndexId) -> List<&2, D.Entry>:
  match i:
    case D.Absent{}:
      []
    case D.Checksum{+e, _}:
      e
    case D.Stamp{_, _}:
      []

def content_of_checksum(+f: D.IndexFile) -> {id_content(D.index_id(False{}, f)) == D.content(f) : List<&2, D.Entry>}:
  match f:
    case D.NoIndex{}:
      {==}
    case D.Index{+e, +s, +m}:
      {==}

# Two files with the same checksum id hold the same entries.
def same_checksum_same_content(+a: D.IndexFile, +b: D.IndexFile, +e: {D.index_id(False{}, a) == D.index_id(False{}, b) : D.IndexId}) -> {D.content(a) == D.content(b) : List<&2, D.Entry>}:
  +c = Equal.cong(D.IndexId, List<&2, D.Entry>, id_content, D.index_id(False{}, a), D.index_id(False{}, b), e)
  +ca = Equal.sym(List<&2, D.Entry>, id_content(D.index_id(False{}, a)), D.content(a), content_of_checksum(a))
  +cb = content_of_checksum(b)
  Equal.trans(List<&2, D.Entry>, D.content(a), id_content(D.index_id(False{}, b)), D.content(b), Equal.trans(List<&2, D.Entry>, D.content(a), id_content(D.index_id(False{}, a)), id_content(D.index_id(False{}, b)), ca, c), cb)

# ================================================================ guard lemmas

def accept_lock(+lock: Bool, +hs: Bool, +ix: Bool, +h: {D.is_accept(D.check.lock(lock, hs, ix)) == True{} : Bool}) -> {Bool.and(Bool.not(lock), Bool.and(hs, ix)) == True{} : Bool}:
  match lock:
    case True{}:
      absurd({False{} == True{} : Bool}, false_ne_true(h))
    case False{}:
      match hs:
        case False{}:
          absurd({False{} == True{} : Bool}, false_ne_true(h))
        case True{}:
          match ix:
            case False{}:
              absurd({False{} == True{} : Bool}, false_ne_true(h))
            case True{}:
              {==}

def accept_index(+lock: Bool, +hs: Bool, +ix: Bool, +h: {D.is_accept(D.check.lock(lock, hs, ix)) == True{} : Bool}) -> {ix == True{} : Bool}:
  +g = accept_lock(lock, hs, ix, h)
  and_r(hs, ix, and_r(Bool.not(lock), Bool.and(hs, ix), g))

def both_first(+v1: D.Verdict, +v2: D.Verdict, +h: {D.is_accept(D.file_write.both(v1, v2)) == True{} : Bool}) -> {D.is_accept(v1) == True{} : Bool}:
  match v1:
    case D.Refuse{}:
      absurd({False{} == True{} : Bool}, false_ne_true(h))
    case D.Accept{}:
      {==}

def shell_core(+cb: Bool, +skip: Bool, +x: D.Expect, +d: D.Disk, +h: {D.is_accept(D.file_write.shell(D.core_based_on(cb, False{}), skip, x, d)) == True{} : Bool}) -> {cb == True{} : Bool}:
  match cb:
    case False{}:
      absurd({False{} == True{} : Bool}, false_ne_true(h))
    case True{}:
      {==}

def shell_check(+cb: Bool, +skip: Bool, +x: D.Expect, +d: D.Disk, +h: {D.is_accept(D.file_write.shell(D.core_based_on(cb, False{}), skip, x, d)) == True{} : Bool}) -> {D.is_accept(D.check(skip, x, d)) == True{} : Bool}:
  match cb:
    case False{}:
      absurd({D.is_accept(D.check(skip, x, d)) == True{} : Bool}, false_ne_true(h))
    case True{}:
      both_first(D.check(skip, x, d), D.acquire(skip, x, d), h)

# ================================================================ undo lemmas (U2c)

# A plan that is not a Replay is not equal to one.
def pdisc(p: D.Plan) -> Type:
  match p:
    case D.Refused{_}:
      Unit
    case D.Replay{_, _, _}:
      Empty
    case D.StashReplay{}:
      Unit
    case D.DiscardReplay{}:
      Unit

def pclash(+p: D.Plan, +rs: List<&2, D.Restore>, +hr: Maybe<&2, D.HeadRestore>, +eff: D.Effect, +h: {p == D.Replay{rs, hr, eff} : D.Plan}, u: pdisc(p)) -> Empty:
  %h : pdisc(_)
  u

def true_ne_false(+h: {True{} == False{} : Bool}) -> Empty:
  false_ne_true(Equal.sym(Bool, True{}, False{}, h))

# What U2c needs from the plan: the index check passed.
def IndexChecked(+e: D.UEntry, +d: D.UDisk) -> Type:
  {D.id_eq(D.UDisk.index(d), D.UEntry.after_index(e)) == True{} : Bool}

def u_index3(+same: Bool, +rs2: List<&2, D.Restore>, +hr2: Maybe<&2, D.HeadRestore>, +eff2: D.Effect, +rs: List<&2, D.Restore>, +hr: Maybe<&2, D.HeadRestore>, +eff: D.Effect, +h: {D.plan.index3(same, rs2, hr2, eff2) == D.Replay{rs, hr, eff} : D.Plan}) -> {same == True{} : Bool}:
  match same:
    case False{}:
      absurd({False{} == True{} : Bool}, pclash(D.Refused{D.MovedIndex{}}, rs, hr, eff, h, Unit{}))
    case True{}:
      {==}

def u_index2(+untouched: Bool, +same: Bool, +rs2: List<&2, D.Restore>, +hr2: Maybe<&2, D.HeadRestore>, +eff2: D.Effect, +rs: List<&2, D.Restore>, +hr: Maybe<&2, D.HeadRestore>, +eff: D.Effect, +h: {D.plan.index2(untouched, same, rs2, hr2, eff2) == D.Replay{rs, hr, eff} : D.Plan}, +rw: {untouched == False{} : Bool}) -> {same == True{} : Bool}:
  match untouched:
    case True{}:
      absurd({same == True{} : Bool}, true_ne_false(rw))
    case False{}:
      u_index3(same, rs2, hr2, eff2, rs, hr, eff, h)

def u_index(+res: Result<&2, &2, D.Why, List<&2, D.Restore>>, +hr2: Maybe<&2, D.HeadRestore>, +e: D.UEntry, +d: D.UDisk, +rs: List<&2, D.Restore>, +hr: Maybe<&2, D.HeadRestore>, +eff: D.Effect, +h: {D.plan.index(res, hr2, e, d) == D.Replay{rs, hr, eff} : D.Plan}, +rw: {D.is_untouched(D.UEntry.effect(e)) == False{} : Bool}) -> IndexChecked(e, d):
  match res:
    case Fail{+w}:
      absurd(IndexChecked(e, d), pclash(D.Refused{w}, rs, hr, eff, h, Unit{}))
    case Done{+rs2}:
      u_index2(D.is_untouched(D.UEntry.effect(e)), D.id_eq(D.UDisk.index(d), D.UEntry.after_index(e)), rs2, hr2, D.UEntry.effect(e), rs, hr, eff, h, rw)

def u_refs(+hr2: Maybe<&2, D.HeadRestore>, +e: D.UEntry, +d: D.UDisk, +rs: List<&2, D.Restore>, +hr: Maybe<&2, D.HeadRestore>, +eff: D.Effect, +h: {D.plan.refs(hr2, e, d) == D.Replay{rs, hr, eff} : D.Plan}, +rw: {D.is_untouched(D.UEntry.effect(e)) == False{} : Bool}) -> IndexChecked(e, d):
  u_index(D.refs_loop(D.UEntry.refs(e), D.UEntry.after_refs(e), D.is_some_hr(hr2), D.UDisk.head(d), D.UDisk.refs(d)), hr2, e, d, rs, hr, eff, h, rw)

def u_unrecorded2(+unmoved: Bool, +e: D.UEntry, +d: D.UDisk, +rs: List<&2, D.Restore>, +hr: Maybe<&2, D.HeadRestore>, +eff: D.Effect, +h: {D.plan.unrecorded2(unmoved, e, d) == D.Replay{rs, hr, eff} : D.Plan}, +rw: {D.is_untouched(D.UEntry.effect(e)) == False{} : Bool}) -> IndexChecked(e, d):
  match unmoved:
    case False{}:
      absurd(IndexChecked(e, d), pclash(D.Refused{D.MovedHead{}}, rs, hr, eff, h, Unit{}))
    case True{}:
      u_refs(None{}, e, d, rs, hr, eff, h, rw)

def u_unrecorded(+hr2: Maybe<&2, D.HeadRestore>, +unmoved: Bool, +e: D.UEntry, +d: D.UDisk, +rs: List<&2, D.Restore>, +hr: Maybe<&2, D.HeadRestore>, +eff: D.Effect, +h: {D.plan.unrecorded(hr2, unmoved, e, d) == D.Replay{rs, hr, eff} : D.Plan}, +rw: {D.is_untouched(D.UEntry.effect(e)) == False{} : Bool}) -> IndexChecked(e, d):
  match hr2:
    case Some{+x}:
      u_refs(Some{x}, e, d, rs, hr, eff, h, rw)
    case None{}:
      u_unrecorded2(unmoved, e, d, rs, hr, eff, h, rw)

def u_head(+same: Bool, +e: D.UEntry, +d: D.UDisk, +rs: List<&2, D.Restore>, +hr: Maybe<&2, D.HeadRestore>, +eff: D.Effect, +h: {D.plan.head(same, e, d) == D.Replay{rs, hr, eff} : D.Plan}, +rw: {D.is_untouched(D.UEntry.effect(e)) == False{} : Bool}) -> IndexChecked(e, d):
  match same:
    case False{}:
      absurd(IndexChecked(e, d), pclash(D.Refused{D.MovedHead{}}, rs, hr, eff, h, Unit{}))
    case True{}:
      u_unrecorded(D.head_restore(e, d), D.headt_eq(D.UEntry.after_head(e), D.UEntry.head(e)), e, d, rs, hr, eff, h, rw)

def u_discard(+rev: D.Rev, +e: D.UEntry, +d: D.UDisk, +rs: List<&2, D.Restore>, +hr: Maybe<&2, D.HeadRestore>, +eff: D.Effect, +h: {D.plan.discard(rev, e, d) == D.Replay{rs, hr, eff} : D.Plan}, +rw: {D.is_untouched(D.UEntry.effect(e)) == False{} : Bool}) -> IndexChecked(e, d):
  match rev:
    case D.RevDiscard{}:
      absurd(IndexChecked(e, d), pclash(D.DiscardReplay{}, rs, hr, eff, h, Unit{}))
    case D.RevRefs{}:
      u_head(D.headt_eq(D.head_target(D.UDisk.head(d)), D.UEntry.after_head(e)), e, d, rs, hr, eff, h, rw)
    case D.RevStashStore{}:
      u_head(D.headt_eq(D.head_target(D.UDisk.head(d)), D.UEntry.after_head(e)), e, d, rs, hr, eff, h, rw)
    case D.RevNever{}:
      u_head(D.headt_eq(D.head_target(D.UDisk.head(d)), D.UEntry.after_head(e)), e, d, rs, hr, eff, h, rw)

def u_phase(+clean: Bool, +rev: D.Rev, +e: D.UEntry, +d: D.UDisk, +rs: List<&2, D.Restore>, +hr: Maybe<&2, D.HeadRestore>, +eff: D.Effect, +h: {D.plan.phase(clean, rev, e, d) == D.Replay{rs, hr, eff} : D.Plan}, +rw: {D.is_untouched(D.UEntry.effect(e)) == False{} : Bool}) -> IndexChecked(e, d):
  match clean:
    case False{}:
      absurd(IndexChecked(e, d), pclash(D.Refused{D.RepoBusy{}}, rs, hr, eff, h, Unit{}))
    case True{}:
      u_discard(rev, e, d, rs, hr, eff, h, rw)

def u_stash(+same: Bool, +rs: List<&2, D.Restore>, +hr: Maybe<&2, D.HeadRestore>, +eff: D.Effect, +h: {D.plan.stash(same) == D.Replay{rs, hr, eff} : D.Plan}) -> Empty:
  match same:
    case False{}:
      pclash(D.Refused{D.MovedRef{1n}}, rs, hr, eff, h, Unit{})
    case True{}:
      pclash(D.StashReplay{}, rs, hr, eff, h, Unit{})

def u_rev(+rev: D.Rev, +e: D.UEntry, +d: D.UDisk, +rs: List<&2, D.Restore>, +hr: Maybe<&2, D.HeadRestore>, +eff: D.Effect, +h: {D.plan.rev(rev, e, d) == D.Replay{rs, hr, eff} : D.Plan}, +rw: {D.is_untouched(D.UEntry.effect(e)) == False{} : Bool}) -> IndexChecked(e, d):
  match rev:
    case D.RevStashStore{}:
      absurd(IndexChecked(e, d), u_stash(D.mnat_eq(D.current_value(1n, D.UDisk.head(d), D.UDisk.refs(d)), D.ref_value(1n, D.UEntry.after_refs(e))), rs, hr, eff, h))
    case D.RevRefs{}:
      u_phase(D.UDisk.clean(d), D.RevRefs{}, e, d, rs, hr, eff, h, rw)
    case D.RevDiscard{}:
      u_phase(D.UDisk.clean(d), D.RevDiscard{}, e, d, rs, hr, eff, h, rw)
    case D.RevNever{}:
      u_phase(D.UDisk.clean(d), D.RevNever{}, e, d, rs, hr, eff, h, rw)

def u_reversible(+ok: Bool, +rev: D.Rev, +e: D.UEntry, +d: D.UDisk, +rs: List<&2, D.Restore>, +hr: Maybe<&2, D.HeadRestore>, +eff: D.Effect, +h: {D.plan.reversible(ok, rev, e, d) == D.Replay{rs, hr, eff} : D.Plan}, +rw: {D.is_untouched(D.UEntry.effect(e)) == False{} : Bool}) -> IndexChecked(e, d):
  match ok:
    case False{}:
      absurd(IndexChecked(e, d), pclash(D.Refused{D.NotUndoable{}}, rs, hr, eff, h, Unit{}))
    case True{}:
      u_rev(rev, e, d, rs, hr, eff, h, rw)

# ================================================================ proofs

def Laws.guard_accepts_only_the_expected_disk(skip, lock, eh, ei, dh, df, h):
  accept_lock(lock, Nat.is_eq(dh, eh), D.id_eq(D.index_id(skip, df), ei), h)

def Laws.guard_accepts_only_the_planned_index_checksum(lock, sh, sf, dh, df, h):
  +i = accept_index(lock, Nat.is_eq(dh, sh), D.id_eq(D.index_id(False{}, df), D.index_id(False{}, sf)), h)
  +e = id_eq_sound(D.index_id(False{}, df), D.index_id(False{}, sf), i)
  Equal.sym(List<&2, D.Entry>, D.content(df), D.content(sf), same_checksum_same_content(df, sf, e))

def Laws.acquire_decides_as_check(skip, x, d):
  match x d:
    case D.Expect{+eh, +ei} D.Disk{+lock, +dh, +df}:
      match lock:
        case True{}:
          {==}
        case False{}:
          {==}

def Laws.stage_keeps_changes_to_its_path_first_attempt(p, base, s, lock, dh, df, h):
  match s:
    case D.Snap{+sh, +sf}:
      +cb = shell_core(D.id_eq(D.index_id(False{}, base), D.index_id(False{}, sf)), False{}, D.Expect{sh, D.index_id(False{}, sf)}, D.Disk{lock, dh, df}, h)
      +ck = shell_check(D.id_eq(D.index_id(False{}, base), D.index_id(False{}, sf)), False{}, D.Expect{sh, D.index_id(False{}, sf)}, D.Disk{lock, dh, df}, h)
      +i = accept_index(lock, Nat.is_eq(dh, sh), D.id_eq(D.index_id(False{}, df), D.index_id(False{}, sf)), ck)
      +bs = id_eq_sound(D.index_id(False{}, base), D.index_id(False{}, sf), cb)
      +ds = id_eq_sound(D.index_id(False{}, df), D.index_id(False{}, sf), i)
      +bd = Equal.trans(D.IndexId, D.index_id(False{}, base), D.index_id(False{}, sf), D.index_id(False{}, df), bs, Equal.sym(D.IndexId, D.index_id(False{}, df), D.index_id(False{}, sf), ds))
      +c = same_checksum_same_content(base, df, bd)
      Equal.cong(List<&2, D.Entry>, Maybe<&2, D.Entry>, xs => D.lookup(p, xs), D.content(base), D.content(df), c)

def Laws.undo_restore_bytes_is_exact(before, now):
  {==}

def Laws.undo_overwrites_no_index_change_checksum(ph, refs, effect, rev, arefs, af, ah, ok, clean, dhead, drefs, df, rs, hr, eff, h, rewrites):
  i = u_reversible(ok, rev, D.UEntry{ph, refs, effect, rev, arefs, D.index_id(False{}, af), ah, ok}, D.UDisk{clean, dhead, drefs, D.index_id(False{}, df)}, rs, hr, eff, h, rewrites)
  e = id_eq_sound(D.index_id(False{}, df), D.index_id(False{}, af), i)
  Equal.sym(List<&2, D.Entry>, D.content(df), D.content(af), same_checksum_same_content(df, af, e))

# ================================================================ counterexamples

def mentry_eq(a: Maybe<&2, D.Entry>, b: Maybe<&2, D.Entry>) -> Bool:
  match a b:
    case None{} None{}:
      True{}
    case None{} Some{_}:
      False{}
    case Some{_} None{}:
      False{}
    case Some{x} Some{y}:
      D.entry_eq(x, y)

# U1: accepted, and only one of the two recorded refs is restored.
def u1_check(p: D.Plan) -> Bool:
  match p:
    case D.Refused{_}:
      False{}
    case D.Replay{rs, _, _}:
      Nat.is_eq(List.length(&2, D.Restore, rs), 1n)
    case D.StashReplay{}:
      False{}
    case D.DiscardReplay{}:
      False{}

# A counterexample, as a fact the checker evaluates: each `cx_*` is True
# exactly when the decision accepts (or refuses) as FINDINGS.md says and
# the law's conclusion fails on the same input.

# G2 / skipHash: same length (one entry) and same mtime (7), other blob.
def cx_g2() -> Bool:
  +sf = {D.Index{[D.Ent{1n, 10n, False{}}], 0n, 7n} : D.IndexFile}
  +df = {D.Index{[D.Ent{1n, 11n, False{}}], 0n, 7n} : D.IndexFile}
  Bool.and(D.is_accept(D.check(True{}, D.Expect{0n, D.index_id(True{}, sf)}, D.Disk{False{}, 0n, df})), Bool.not(D.entries_eq(D.content(sf), D.content(df))))
def refute_g2() -> {cx_g2() == True{} : Bool}:
  {==}

# G3 / refresh: same entries, other stat bytes (checksum) or mtime (skipHash).
def cx_g3() -> Bool:
  +rf = {D.Index{[D.Ent{1n, 10n, False{}}], 1n, 7n} : D.IndexFile}
  +rg = {D.Index{[D.Ent{1n, 10n, False{}}], 2n, 8n} : D.IndexFile}
  Bool.and(D.entries_eq(D.content(rf), D.content(rg)), Bool.not(D.is_accept(D.check(False{}, D.Expect{0n, D.index_id(False{}, rf)}, D.Disk{False{}, 0n, rg}))))
def refute_g3() -> {cx_g3() == True{} : Bool}:
  {==}

# W1 / retry: base has p=1 at blob 10; someone restaged it as blob 12;
# the retry runs on the fresh snapshot = disk.
def cx_w1() -> Bool:
  +base = {D.Index{[D.Ent{1n, 10n, False{}}], 0n, 1n} : D.IndexFile}
  +moved = {D.Index{[D.Ent{1n, 12n, False{}}], 0n, 2n} : D.IndexFile}
  Bool.and(D.is_accept(D.file_write(False{}, True{}, D.index_id(False{}, base), D.Snap{0n, moved}, D.Disk{False{}, 0n, moved})), Bool.not(mentry_eq(D.lookup(1n, D.content(base)), D.lookup(1n, D.content(moved)))))
def refute_w1() -> {cx_w1() == True{} : Bool}:
  {==}

# U1 / zip: two recorded refs (main = 3n was 5, dev = 4n was 6), one
# after value (main now 9). dev is neither checked nor restored.
def cx_u1() -> Bool:
  +e1 = {D.UEntry{D.TBranch{1n}, [D.RefVal{3n, Some{5n}}, D.RefVal{4n, Some{6n}}], D.Untouched{}, D.RevRefs{}, [D.RefVal{3n, Some{9n}}], D.Absent{}, D.TBranch{1n}, True{}} : D.UEntry}
  +d1 = {D.UDisk{True{}, D.HBranch{1n, 9n}, [D.RefVal{3n, Some{9n}}, D.RefVal{4n, Some{7n}}], D.Absent{}} : D.UDisk}
  u1_check(D.plan(Some{e1}, d1))
def refute_u1() -> {cx_u1() == True{} : Bool}:
  {==}

# U2 / skipHash: the operation left blob 10 at mtime 7; someone restaged
# it as blob 11 within the same mtime tick.
def cx_u2() -> Bool:
  +df = {D.Index{[D.Ent{1n, 11n, False{}}], 0n, 7n} : D.IndexFile}
  +af = {D.Index{[D.Ent{1n, 10n, False{}}], 0n, 7n} : D.IndexFile}
  +e2 = {D.UEntry{D.TBranch{1n}, [D.RefVal{3n, Some{5n}}], D.Rewrites{}, D.RevRefs{}, [D.RefVal{3n, Some{9n}}], D.index_id(True{}, af), D.TBranch{1n}, True{}} : D.UEntry}
  +d2 = {D.UDisk{True{}, D.HBranch{1n, 9n}, [D.RefVal{3n, Some{9n}}], D.index_id(True{}, df)} : D.UDisk}
  Bool.and(Laws.is_replay(D.plan(Some{e2}, d2)), Bool.not(D.entries_eq(D.content(af), D.content(df))))
def refute_u2() -> {cx_u2() == True{} : Bool}:
  {==}

# U3 / intent-to-add: path 2 is intent-to-add when the commit runs.
def cx_u3() -> Bool:
  +bf = {D.Index{[D.Ent{1n, 10n, False{}}, D.Ent{2n, 0n, True{}}], 0n, 1n} : D.IndexFile}
  Bool.not(D.entries_eq(D.content(D.undo_index(D.Rewrites{}, bf, bf)), D.content(bf)))
def refute_u3() -> {cx_u3() == True{} : Bool}:
  {==}

# U4 / refresh: the commit left `rf`; `git status` rewrote it as `rg`.
def cx_u4() -> Bool:
  +rf = {D.Index{[D.Ent{1n, 10n, False{}}], 1n, 7n} : D.IndexFile}
  +rg = {D.Index{[D.Ent{1n, 10n, False{}}], 2n, 8n} : D.IndexFile}
  +e4 = {D.UEntry{D.TBranch{1n}, [D.RefVal{3n, Some{5n}}], D.Rewrites{}, D.RevRefs{}, [D.RefVal{3n, Some{9n}}], D.index_id(False{}, rf), D.TBranch{1n}, True{}} : D.UEntry}
  +d4a = {D.UDisk{True{}, D.HBranch{1n, 9n}, [D.RefVal{3n, Some{9n}}], D.index_id(False{}, rf)} : D.UDisk}
  +d4b = {D.UDisk{True{}, D.HBranch{1n, 9n}, [D.RefVal{3n, Some{9n}}], D.index_id(False{}, rg)} : D.UDisk}
  Bool.and(Laws.is_replay(D.plan(Some{e4}, d4a)), Bool.not(Laws.is_replay(D.plan(Some{e4}, d4b))))
def refute_u4() -> {cx_u4() == True{} : Bool}:
  {==}
