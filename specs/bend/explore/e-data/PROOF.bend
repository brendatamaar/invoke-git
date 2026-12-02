# Area E (F1, exploratory): proofs of holding laws in LAWS.bend, and concrete
# `refute_*` counterexample facts for disproved laws (see FINDINGS.md).
#
# covers: crates/diff/src/model.rs, lines.rs, hunks.rs, lib.rs, apply.rs,
#           patch.rs; crates/graph/src/layout.rs
#   through ./diff.bend and ./graph.bend
# sync: unconfirmed
import Base
import ./LAWS.bend as Laws
import ./diff.bend as D
import ./graph.bend as G

# ================================================================ core helpers

def bdisc(b: Bool) -> Type:
  match b:
    case False{}:
      Unit
    case True{}:
      Empty

def false_ne_true(+h: {False{} == True{} : Bool}) -> Empty:
  %h : bdisc(_)
  Unit{}

def true_ne_false(+h: {True{} == False{} : Bool}) -> Empty:
  false_ne_true(Equal.sym(Bool, True{}, False{}, h))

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

def and_intro(+a: Bool, +b: Bool, +ha: {a == True{} : Bool}, +hb: {b == True{} : Bool}) -> {Bool.and(a, b) == True{} : Bool}:
  match a:
    case False{}:
      absurd({False{} == True{} : Bool}, false_ne_true(ha))
    case True{}:
      hb

def not_true_is_false(+b: Bool, +h: {Bool.not(b) == True{} : Bool}) -> {b == False{} : Bool}:
  match b:
    case False{}:
      {==}
    case True{}:
      absurd({True{} == False{} : Bool}, false_ne_true(h))

def or_r_true(+a: Bool, +b: Bool, +hb: {b == True{} : Bool}) -> {Bool.or(a, b) == True{} : Bool}:
  match a:
    case True{}:
      {==}
    case False{}:
      hb

def or_l_true(+a: Bool, +b: Bool, +ha: {a == True{} : Bool}) -> {Bool.or(a, b) == True{} : Bool}:
  match a:
    case False{}:
      absurd({b == True{} : Bool}, false_ne_true(ha))
    case True{}:
      {==}

def or_false_l(+a: Bool, +b: Bool, +h: {Bool.or(a, b) == False{} : Bool}) -> {a == False{} : Bool}:
  match a:
    case False{}:
      {==}
    case True{}:
      absurd({True{} == False{} : Bool}, true_ne_false(h))

def or_false_r(+a: Bool, +b: Bool, +h: {Bool.or(a, b) == False{} : Bool}) -> {b == False{} : Bool}:
  match a:
    case False{}:
      h
    case True{}:
      absurd({b == False{} : Bool}, true_ne_false(h))

def nat_eq_refl(+n: Nat) -> {Nat.is_eq(n, n) == True{} : Bool}:
  match n:
    case 0n:
      {==}
    case 1n+p:
      nat_eq_refl(p)

def nat_eq_sym(+a: Nat, +b: Nat) -> {Nat.is_eq(a, b) == Nat.is_eq(b, a) : Bool}:
  match a b:
    case 0n 0n:
      {==}
    case 0n 1n+_:
      {==}
    case 1n+_ 0n:
      {==}
    case 1n+p 1n+q:
      nat_eq_sym(p, q)

def nat_sub_zero(+n: Nat) -> {Nat.sub(n, 0n) == n : Nat}:
  match n:
    case 0n:
      {==}
    case 1n+_:
      {==}

def list_append_nil(-A: Data, +xs: List<&2, A>) -> {List.append(&2, A, xs, []) == xs : List<&2, A>}:
  match xs:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      +ih = list_append_nil(A, t)
      %ih : {h <> List.append(&2, A, t, []) == h <> _ : List<&2, A>}
      {==}

def list_append_assoc(
  -A: Data,
  +xs: List<&2, A>,
  +ys: List<&2, A>,
  +zs: List<&2, A>
) -> {List.append(&2, A, List.append(&2, A, xs, ys), zs) == List.append(&2, A, xs, List.append(&2, A, ys, zs)) : List<&2, A>}:
  match xs:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      +ih = list_append_assoc(A, t, ys, zs)
      %ih : {h <> List.append(&2, A, List.append(&2, A, t, ys), zs) == h <> _ : List<&2, A>}
      {==}

def list_drop_len(-A: Data, +xs: List<&2, A>) -> {List.drop(&2, A, xs, List.length(&2, A, xs)) == [] : List<&2, A>}:
  match xs:
    case Nil{}:
      {==}
    case Con{_, +t}:
      list_drop_len(A, t)

# ================================================================ diff & patch lemmas

def eol_eq_refl(+e: D.Eol) -> {D.eol_eq(e, e) == True{} : Bool}:
  match e:
    case D.Lf{}:
      {==}
    case D.CrLf{}:
      {==}
    case D.NoEol{}:
      {==}

def line_eq_refl(+l: D.Line) -> {D.line_eq(l, l) == True{} : Bool}:
  match l:
    case D.Line{+t, +w, +e}:
      and_intro(Nat.is_eq(t, t), Bool.and(Nat.is_eq(w, w), D.eol_eq(e, e)), nat_eq_refl(t), and_intro(Nat.is_eq(w, w), D.eol_eq(e, e), nat_eq_refl(w), eol_eq_refl(e)))

def lines_eq_refl(+xs: List<&2, D.Line>) -> {D.lines_eq(xs, xs) == True{} : Bool}:
  match xs:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      and_intro(D.line_eq(h, h), D.lines_eq(t, t), line_eq_refl(h), lines_eq_refl(t))

def key_eq_refl(+ws: D.Whitespace, +l: D.Line) -> {D.key_eq(ws, l, l) == True{} : Bool}:
  match ws:
    case D.Exact{}:
      line_eq_refl(l)
    case D.IgnoreChange{}:
      match l:
        case D.Line{+t, _, _}:
          nat_eq_refl(t)
    case D.IgnoreAll{}:
      match l:
        case D.Line{+t, _, _}:
          nat_eq_refl(t)

def common_prefix_same(+ws: D.Whitespace, +a: List<&2, D.Line>) -> {D.common_prefix(ws, a, a) == List.length(&2, D.Line, a) : Nat}:
  match a:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      +ek = Equal.sym(Bool, D.key_eq(ws, h, h), True{}, key_eq_refl(ws, h))
      +ih = common_prefix_same(ws, t)
      %ek : {D.common_prefix.step(_, D.common_prefix(ws, t, t)) == 1n+List.length(&2, D.Line, t) : Nat}
      %ih : {1n+D.common_prefix(ws, t, t) == 1n+_ : Nat}
      {==}

# E-D1b proof
def Laws.diff_same_is_empty_within_budget(a, ws, ig, ctx, max_w, ok):
  +n = List.length(&2, D.Line, a)
  +sok = Equal.sym(Bool, Nat.is_gt(Nat.add(n, n), max_w), False{}, ok)
  %sok : {D.TextDiff.hunks(D.diff_text.budget(_, a, a, n, n, ws, ctx, ig)) == [] : List<&2, D.Hunk>}
  +scp = Equal.sym(Nat, D.common_prefix(ws, a, a), n, common_prefix_same(ws, a))
  %scp : {D.TextDiff.hunks(D.diff_text.after_prefix(Bool.and(Nat.is_eq(_, Nat.sub(n, D.common_suffix(ws, List.drop(&2, D.Line, a, _), List.drop(&2, D.Line, a, _)))), Nat.is_eq(_, Nat.sub(n, D.common_suffix(ws, List.drop(&2, D.Line, a, _), List.drop(&2, D.Line, a, _))))), a, a, _, Nat.sub(n, D.common_suffix(ws, List.drop(&2, D.Line, a, _), List.drop(&2, D.Line, a, _))), _, Nat.sub(n, D.common_suffix(ws, List.drop(&2, D.Line, a, _), List.drop(&2, D.Line, a, _))), ctx, ig)) == [] : List<&2, D.Hunk>}
  +sdr = Equal.sym(List<&2, D.Line>, List.drop(&2, D.Line, a, n), [], list_drop_len(D.Line, a))
  %sdr : {D.TextDiff.hunks(D.diff_text.after_prefix(Bool.and(Nat.is_eq(n, Nat.sub(n, D.common_suffix(ws, _, _))), Nat.is_eq(n, Nat.sub(n, D.common_suffix(ws, _, _)))), a, a, n, Nat.sub(n, D.common_suffix(ws, _, _)), n, Nat.sub(n, D.common_suffix(ws, _, _)), ctx, ig)) == [] : List<&2, D.Hunk>}
  +ssz = Equal.sym(Nat, Nat.sub(n, 0n), n, nat_sub_zero(n))
  %ssz : {D.TextDiff.hunks(D.diff_text.after_prefix(Bool.and(Nat.is_eq(n, _), Nat.is_eq(n, _)), a, a, n, _, n, _, ctx, ig)) == [] : List<&2, D.Hunk>}
  +sen = Equal.sym(Bool, Nat.is_eq(n, n), True{}, nat_eq_refl(n))
  %sen : {D.TextDiff.hunks(D.diff_text.after_prefix(Bool.and(_, _), a, a, n, n, n, n, ctx, ig)) == [] : List<&2, D.Hunk>}
  {==}

# P1 lemmas
def count_old_eq_src_len(+xs: List<&2, D.OutLine>) -> {D.count_old(xs) == List.length(&2, D.Line, D.patch_source_lines(xs)) : Nat}:
  match xs:
    case Nil{}:
      {==}
    case Con{D.OutLine{+s, _}, +t}:
      match s:
        case D.Add{}:
          count_old_eq_src_len(t)
        case D.Ctx{}:
          +ih = count_old_eq_src_len(t)
          %ih : {1n+D.count_old(t) == 1n+_ : Nat}
          {==}
        case D.Rem{}:
          +ih = count_old_eq_src_len(t)
          %ih : {1n+D.count_old(t) == 1n+_ : Nat}
          {==}

def count_new_eq_res_len(+xs: List<&2, D.OutLine>) -> {D.count_new(xs) == List.length(&2, D.Line, D.patch_result_lines(xs)) : Nat}:
  match xs:
    case Nil{}:
      {==}
    case Con{D.OutLine{+s, _}, +t}:
      match s:
        case D.Rem{}:
          count_new_eq_res_len(t)
        case D.Ctx{}:
          +ih = count_new_eq_res_len(t)
          %ih : {1n+D.count_new(t) == 1n+_ : Nat}
          {==}
        case D.Add{}:
          +ih = count_new_eq_res_len(t)
          %ih : {1n+D.count_new(t) == 1n+_ : Nat}
          {==}

# E-P1 proof
def Laws.patch_header_counts_match_body(dir, before, new_before, xs):
  +outs = D.rewrite(dir, D.widen(dir, xs))
  +eo = Equal.sym(Nat, D.count_old(outs), List.length(&2, D.Line, D.patch_source_lines(outs)), count_old_eq_src_len(outs))
  +en = Equal.sym(Nat, D.count_new(outs), List.length(&2, D.Line, D.patch_result_lines(outs)), count_new_eq_res_len(outs))
  +ro = nat_eq_refl(List.length(&2, D.Line, D.patch_source_lines(outs)))
  +rn = nat_eq_refl(List.length(&2, D.Line, D.patch_result_lines(outs)))
  %eo : {Bool.and(Nat.is_eq(_, List.length(&2, D.Line, D.patch_source_lines(outs))), Nat.is_eq(D.count_new(outs), List.length(&2, D.Line, D.patch_result_lines(outs)))) == True{} : Bool}
  %en : {Bool.and(Nat.is_eq(List.length(&2, D.Line, D.patch_source_lines(outs)), List.length(&2, D.Line, D.patch_source_lines(outs))), Nat.is_eq(_, List.length(&2, D.Line, D.patch_result_lines(outs)))) == True{} : Bool}
  and_intro(Nat.is_eq(List.length(&2, D.Line, D.patch_source_lines(outs)), List.length(&2, D.Line, D.patch_source_lines(outs))), Nat.is_eq(List.length(&2, D.Line, D.patch_result_lines(outs)), List.length(&2, D.Line, D.patch_result_lines(outs))), ro, rn)

# P2 lemmas: sort_runs preserves patch_source_lines and patch_result_lines
def patch_src_append(+xs: List<&2, D.OutLine>, +ys: List<&2, D.OutLine>) -> {D.patch_source_lines(List.append(&2, D.OutLine, xs, ys)) == List.append(&2, D.Line, D.patch_source_lines(xs), D.patch_source_lines(ys)) : List<&2, D.Line>}:
  match xs:
    case Nil{}:
      {==}
    case Con{D.OutLine{+s, +l}, +t}:
      match s:
        case D.Add{}:
          patch_src_append(t, ys)
        case D.Ctx{}:
          +ih = patch_src_append(t, ys)
          %ih : {l <> D.patch_source_lines(List.append(&2, D.OutLine, t, ys)) == l <> _ : List<&2, D.Line>}
          {==}
        case D.Rem{}:
          +ih = patch_src_append(t, ys)
          %ih : {l <> D.patch_source_lines(List.append(&2, D.OutLine, t, ys)) == l <> _ : List<&2, D.Line>}
          {==}

def patch_res_append(+xs: List<&2, D.OutLine>, +ys: List<&2, D.OutLine>) -> {D.patch_result_lines(List.append(&2, D.OutLine, xs, ys)) == List.append(&2, D.Line, D.patch_result_lines(xs), D.patch_result_lines(ys)) : List<&2, D.Line>}:
  match xs:
    case Nil{}:
      {==}
    case Con{D.OutLine{+s, +l}, +t}:
      match s:
        case D.Rem{}:
          patch_res_append(t, ys)
        case D.Ctx{}:
          +ih = patch_res_append(t, ys)
          %ih : {l <> D.patch_result_lines(List.append(&2, D.OutLine, t, ys)) == l <> _ : List<&2, D.Line>}
          {==}
        case D.Add{}:
          +ih = patch_res_append(t, ys)
          %ih : {l <> D.patch_result_lines(List.append(&2, D.OutLine, t, ys)) == l <> _ : List<&2, D.Line>}
          {==}

def sort_runs_src_go(
  +xs: List<&2, D.OutLine>,
  +rems: List<&2, D.OutLine>,
  +adds: List<&2, D.OutLine>,
  +ha: {D.patch_source_lines(adds) == [] : List<&2, D.Line>}
) -> {D.patch_source_lines(D.sort_runs.go(xs, rems, adds)) == List.append(&2, D.Line, D.patch_source_lines(rems), D.patch_source_lines(xs)) : List<&2, D.Line>}:
  match xs:
    case Nil{}:
      +p1 = Equal.sym(List<&2, D.Line>, D.patch_source_lines(List.append(&2, D.OutLine, rems, List.append(&2, D.OutLine, adds, []))), List.append(&2, D.Line, D.patch_source_lines(rems), D.patch_source_lines(List.append(&2, D.OutLine, adds, []))), patch_src_append(rems, List.append(&2, D.OutLine, adds, [])))
      +p2 = Equal.sym(List<&2, D.Line>, D.patch_source_lines(List.append(&2, D.OutLine, adds, [])), List.append(&2, D.Line, D.patch_source_lines(adds), []), patch_src_append(adds, []))
      +sha = Equal.sym(List<&2, D.Line>, D.patch_source_lines(adds), [], ha)
      %p1 : {_ == List.append(&2, D.Line, D.patch_source_lines(rems), []) : List<&2, D.Line>}
      %p2 : {List.append(&2, D.Line, D.patch_source_lines(rems), _) == List.append(&2, D.Line, D.patch_source_lines(rems), []) : List<&2, D.Line>}
      %sha : {List.append(&2, D.Line, D.patch_source_lines(rems), List.append(&2, D.Line, _, [])) == List.append(&2, D.Line, D.patch_source_lines(rems), []) : List<&2, D.Line>}
      {==}
    case Con{D.OutLine{+s, +l}, +t}:
      match s:
        case D.Ctx{}:
          +ih = Equal.sym(List<&2, D.Line>, D.patch_source_lines(D.sort_runs.go(t, [], [])), D.patch_source_lines(t), sort_runs_src_go(t, [], [], {==}))
          +p1 = Equal.sym(List<&2, D.Line>, D.patch_source_lines(List.append(&2, D.OutLine, rems, List.append(&2, D.OutLine, adds, D.OutLine{D.Ctx{}, l} <> D.sort_runs.go(t, [], [])))), List.append(&2, D.Line, D.patch_source_lines(rems), D.patch_source_lines(List.append(&2, D.OutLine, adds, D.OutLine{D.Ctx{}, l} <> D.sort_runs.go(t, [], [])))), patch_src_append(rems, List.append(&2, D.OutLine, adds, D.OutLine{D.Ctx{}, l} <> D.sort_runs.go(t, [], []))))
          +p2 = Equal.sym(List<&2, D.Line>, D.patch_source_lines(List.append(&2, D.OutLine, adds, D.OutLine{D.Ctx{}, l} <> D.sort_runs.go(t, [], []))), List.append(&2, D.Line, D.patch_source_lines(adds), l <> D.patch_source_lines(D.sort_runs.go(t, [], []))), patch_src_append(adds, D.OutLine{D.Ctx{}, l} <> D.sort_runs.go(t, [], [])))
          +sha = Equal.sym(List<&2, D.Line>, D.patch_source_lines(adds), [], ha)
          %p1 : {_ == List.append(&2, D.Line, D.patch_source_lines(rems), l <> D.patch_source_lines(t)) : List<&2, D.Line>}
          %p2 : {List.append(&2, D.Line, D.patch_source_lines(rems), _) == List.append(&2, D.Line, D.patch_source_lines(rems), l <> D.patch_source_lines(t)) : List<&2, D.Line>}
          %sha : {List.append(&2, D.Line, D.patch_source_lines(rems), List.append(&2, D.Line, _, l <> D.patch_source_lines(D.sort_runs.go(t, [], [])))) == List.append(&2, D.Line, D.patch_source_lines(rems), l <> D.patch_source_lines(t)) : List<&2, D.Line>}
          %ih : {List.append(&2, D.Line, D.patch_source_lines(rems), l <> _) == List.append(&2, D.Line, D.patch_source_lines(rems), l <> D.patch_source_lines(t)) : List<&2, D.Line>}
          {==}
        case D.Rem{}:
          +rems2 = List.append(&2, D.OutLine, rems, [D.OutLine{D.Rem{}, l}])
          +ih = Equal.sym(List<&2, D.Line>, D.patch_source_lines(D.sort_runs.go(t, rems2, adds)), List.append(&2, D.Line, D.patch_source_lines(rems2), D.patch_source_lines(t)), sort_runs_src_go(t, rems2, adds, ha))
          +p1 = Equal.sym(List<&2, D.Line>, D.patch_source_lines(rems2), List.append(&2, D.Line, D.patch_source_lines(rems), [l]), patch_src_append(rems, [D.OutLine{D.Rem{}, l}]))
          +p2 = Equal.sym(List<&2, D.Line>, List.append(&2, D.Line, List.append(&2, D.Line, D.patch_source_lines(rems), [l]), D.patch_source_lines(t)), List.append(&2, D.Line, D.patch_source_lines(rems), l <> D.patch_source_lines(t)), list_append_assoc(D.Line, D.patch_source_lines(rems), [l], D.patch_source_lines(t)))
          %ih : {_ == List.append(&2, D.Line, D.patch_source_lines(rems), l <> D.patch_source_lines(t)) : List<&2, D.Line>}
          %p1 : {List.append(&2, D.Line, _, D.patch_source_lines(t)) == List.append(&2, D.Line, D.patch_source_lines(rems), l <> D.patch_source_lines(t)) : List<&2, D.Line>}
          %p2 : {_ == List.append(&2, D.Line, D.patch_source_lines(rems), l <> D.patch_source_lines(t)) : List<&2, D.Line>}
          {==}
        case D.Add{}:
          +adds2 = List.append(&2, D.OutLine, adds, [D.OutLine{D.Add{}, l}])
          +p1 = patch_src_append(adds, [D.OutLine{D.Add{}, l}])
          +ha2 = Equal.trans(List<&2, D.Line>, D.patch_source_lines(adds2), List.append(&2, D.Line, D.patch_source_lines(adds), []), [], p1, Equal.trans(List<&2, D.Line>, List.append(&2, D.Line, D.patch_source_lines(adds), []), List.append(&2, D.Line, [], []), [], Equal.cong(List<&2, D.Line>, List<&2, D.Line>, z => List.append(&2, D.Line, z, []), D.patch_source_lines(adds), [], ha), {==}))
          sort_runs_src_go(t, rems, adds2, ha2)

def sort_runs_res_go(
  +xs: List<&2, D.OutLine>,
  +rems: List<&2, D.OutLine>,
  +adds: List<&2, D.OutLine>,
  +hr: {D.patch_result_lines(rems) == [] : List<&2, D.Line>}
) -> {D.patch_result_lines(D.sort_runs.go(xs, rems, adds)) == List.append(&2, D.Line, D.patch_result_lines(adds), D.patch_result_lines(xs)) : List<&2, D.Line>}:
  match xs:
    case Nil{}:
      +p1 = Equal.sym(List<&2, D.Line>, D.patch_result_lines(List.append(&2, D.OutLine, rems, List.append(&2, D.OutLine, adds, []))), List.append(&2, D.Line, D.patch_result_lines(rems), D.patch_result_lines(List.append(&2, D.OutLine, adds, []))), patch_res_append(rems, List.append(&2, D.OutLine, adds, [])))
      +shr = Equal.sym(List<&2, D.Line>, D.patch_result_lines(rems), [], hr)
      %p1 : {_ == List.append(&2, D.Line, D.patch_result_lines(adds), []) : List<&2, D.Line>}
      %shr : {List.append(&2, D.Line, _, D.patch_result_lines(List.append(&2, D.OutLine, adds, []))) == List.append(&2, D.Line, D.patch_result_lines(adds), []) : List<&2, D.Line>}
      patch_res_append(adds, [])
    case Con{D.OutLine{+s, +l}, +t}:
      match s:
        case D.Ctx{}:
          +ih = Equal.sym(List<&2, D.Line>, D.patch_result_lines(D.sort_runs.go(t, [], [])), D.patch_result_lines(t), sort_runs_res_go(t, [], [], {==}))
          +p1 = Equal.sym(List<&2, D.Line>, D.patch_result_lines(List.append(&2, D.OutLine, rems, List.append(&2, D.OutLine, adds, D.OutLine{D.Ctx{}, l} <> D.sort_runs.go(t, [], [])))), List.append(&2, D.Line, D.patch_result_lines(rems), D.patch_result_lines(List.append(&2, D.OutLine, adds, D.OutLine{D.Ctx{}, l} <> D.sort_runs.go(t, [], [])))), patch_res_append(rems, List.append(&2, D.OutLine, adds, D.OutLine{D.Ctx{}, l} <> D.sort_runs.go(t, [], []))))
          +shr = Equal.sym(List<&2, D.Line>, D.patch_result_lines(rems), [], hr)
          +p2 = Equal.sym(List<&2, D.Line>, D.patch_result_lines(List.append(&2, D.OutLine, adds, D.OutLine{D.Ctx{}, l} <> D.sort_runs.go(t, [], []))), List.append(&2, D.Line, D.patch_result_lines(adds), l <> D.patch_result_lines(D.sort_runs.go(t, [], []))), patch_res_append(adds, D.OutLine{D.Ctx{}, l} <> D.sort_runs.go(t, [], [])))
          %p1 : {_ == List.append(&2, D.Line, D.patch_result_lines(adds), l <> D.patch_result_lines(t)) : List<&2, D.Line>}
          %shr : {List.append(&2, D.Line, _, D.patch_result_lines(List.append(&2, D.OutLine, adds, D.OutLine{D.Ctx{}, l} <> D.sort_runs.go(t, [], [])))) == List.append(&2, D.Line, D.patch_result_lines(adds), l <> D.patch_result_lines(t)) : List<&2, D.Line>}
          %p2 : {_ == List.append(&2, D.Line, D.patch_result_lines(adds), l <> D.patch_result_lines(t)) : List<&2, D.Line>}
          %ih : {List.append(&2, D.Line, D.patch_result_lines(adds), l <> _) == List.append(&2, D.Line, D.patch_result_lines(adds), l <> D.patch_result_lines(t)) : List<&2, D.Line>}
          {==}
        case D.Rem{}:
          +rems2 = List.append(&2, D.OutLine, rems, [D.OutLine{D.Rem{}, l}])
          +p1 = patch_res_append(rems, [D.OutLine{D.Rem{}, l}])
          +hr2 = Equal.trans(List<&2, D.Line>, D.patch_result_lines(rems2), List.append(&2, D.Line, D.patch_result_lines(rems), []), [], p1, Equal.trans(List<&2, D.Line>, List.append(&2, D.Line, D.patch_result_lines(rems), []), List.append(&2, D.Line, [], []), [], Equal.cong(List<&2, D.Line>, List<&2, D.Line>, z => List.append(&2, D.Line, z, []), D.patch_result_lines(rems), [], hr), {==}))
          sort_runs_res_go(t, rems2, adds, hr2)
        case D.Add{}:
          +adds2 = List.append(&2, D.OutLine, adds, [D.OutLine{D.Add{}, l}])
          +ih = Equal.sym(List<&2, D.Line>, D.patch_result_lines(D.sort_runs.go(t, rems, adds2)), List.append(&2, D.Line, D.patch_result_lines(adds2), D.patch_result_lines(t)), sort_runs_res_go(t, rems, adds2, hr))
          +p1 = Equal.sym(List<&2, D.Line>, D.patch_result_lines(adds2), List.append(&2, D.Line, D.patch_result_lines(adds), [l]), patch_res_append(adds, [D.OutLine{D.Add{}, l}]))
          +p2 = Equal.sym(List<&2, D.Line>, List.append(&2, D.Line, List.append(&2, D.Line, D.patch_result_lines(adds), [l]), D.patch_result_lines(t)), List.append(&2, D.Line, D.patch_result_lines(adds), l <> D.patch_result_lines(t)), list_append_assoc(D.Line, D.patch_result_lines(adds), [l], D.patch_result_lines(t)))
          %ih : {_ == List.append(&2, D.Line, D.patch_result_lines(adds), l <> D.patch_result_lines(t)) : List<&2, D.Line>}
          %p1 : {List.append(&2, D.Line, _, D.patch_result_lines(t)) == List.append(&2, D.Line, D.patch_result_lines(adds), l <> D.patch_result_lines(t)) : List<&2, D.Line>}
          %p2 : {_ == List.append(&2, D.Line, D.patch_result_lines(adds), l <> D.patch_result_lines(t)) : List<&2, D.Line>}
          {==}

def sort_runs_src(+xs: List<&2, D.OutLine>) -> {D.patch_source_lines(D.sort_runs(xs)) == D.patch_source_lines(xs) : List<&2, D.Line>}:
  sort_runs_src_go(xs, [], [], {==})

def sort_runs_res(+xs: List<&2, D.OutLine>) -> {D.patch_result_lines(D.sort_runs(xs)) == D.patch_result_lines(xs) : List<&2, D.Line>}:
  sort_runs_res_go(xs, [], [], {==})

# E-P2 proof
def Laws.patch_sort_runs_preserves_semantics(outs):
  +es = Equal.sym(List<&2, D.Line>, D.patch_source_lines(D.sort_runs(outs)), D.patch_source_lines(outs), sort_runs_src(outs))
  +er = Equal.sym(List<&2, D.Line>, D.patch_result_lines(D.sort_runs(outs)), D.patch_result_lines(outs), sort_runs_res(outs))
  %es : {Bool.and(D.lines_eq(_, D.patch_source_lines(outs)), D.lines_eq(D.patch_result_lines(D.sort_runs(outs)), D.patch_result_lines(outs))) == True{} : Bool}
  %er : {Bool.and(D.lines_eq(D.patch_source_lines(outs), D.patch_source_lines(outs)), D.lines_eq(_, D.patch_result_lines(outs))) == True{} : Bool}
  and_intro(D.lines_eq(D.patch_source_lines(outs), D.patch_source_lines(outs)), D.lines_eq(D.patch_result_lines(outs), D.patch_result_lines(outs)), lines_eq_refl(D.patch_source_lines(outs)), lines_eq_refl(D.patch_result_lines(outs)))

# P5 lemmas: rewrite_raw result == oracle_result, and widen is identity under no_rem_no_eol
def rewrite_raw_one(+dir: D.Direction, +kind: D.LineKind, +on: Bool, +l: D.Line, +rs: List<&2, D.OutLine>) -> {D.patch_result_lines(D.rewrite_raw.put(D.rewrite_sign(dir, kind, on), l, rs)) == D.oracle_result.put(D.oracle_keep(dir, kind, on), l, D.patch_result_lines(rs)) : List<&2, D.Line>}:
  match dir kind on:
    case D.Stage{} D.Context{} False{}:
      {==}
    case D.Stage{} D.Context{} True{}:
      {==}
    case D.Stage{} D.Added{} False{}:
      {==}
    case D.Stage{} D.Added{} True{}:
      {==}
    case D.Stage{} D.Removed{} False{}:
      {==}
    case D.Stage{} D.Removed{} True{}:
      {==}
    case D.Unstage{} D.Context{} False{}:
      {==}
    case D.Unstage{} D.Context{} True{}:
      {==}
    case D.Unstage{} D.Added{} False{}:
      {==}
    case D.Unstage{} D.Added{} True{}:
      {==}
    case D.Unstage{} D.Removed{} False{}:
      {==}
    case D.Unstage{} D.Removed{} True{}:
      {==}
    case D.Discard{} D.Context{} False{}:
      {==}
    case D.Discard{} D.Context{} True{}:
      {==}
    case D.Discard{} D.Added{} False{}:
      {==}
    case D.Discard{} D.Added{} True{}:
      {==}
    case D.Discard{} D.Removed{} False{}:
      {==}
    case D.Discard{} D.Removed{} True{}:
      {==}

def rewrite_raw_eq_oracle(+dir: D.Direction, +xs: List<&2, D.SelLine>) -> {D.patch_result_lines(D.rewrite_raw(dir, xs)) == D.oracle_result(dir, xs) : List<&2, D.Line>}:
  match xs:
    case Nil{}:
      {==}
    case Con{D.SelLine{+kind, +l, +on}, +t}:
      +e1 = Equal.sym(List<&2, D.Line>, D.patch_result_lines(D.rewrite_raw.put(D.rewrite_sign(dir, kind, on), l, D.rewrite_raw(dir, t))), D.oracle_result.put(D.oracle_keep(dir, kind, on), l, D.patch_result_lines(D.rewrite_raw(dir, t))), rewrite_raw_one(dir, kind, on, l, D.rewrite_raw(dir, t)))
      +ih = rewrite_raw_eq_oracle(dir, t)
      %e1 : {_ == D.oracle_result.put(D.oracle_keep(dir, kind, on), l, D.oracle_result(dir, t)) : List<&2, D.Line>}
      %ih : {D.oracle_result.put(D.oracle_keep(dir, kind, on), l, D.patch_result_lines(D.rewrite_raw(dir, t))) == D.oracle_result.put(D.oracle_keep(dir, kind, on), l, _) : List<&2, D.Line>}
      {==}

def rewrite_eq_oracle(+dir: D.Direction, +xs: List<&2, D.SelLine>) -> {D.patch_result_lines(D.rewrite(dir, xs)) == D.oracle_result(dir, xs) : List<&2, D.Line>}:
  Equal.trans(List<&2, D.Line>, D.patch_result_lines(D.rewrite(dir, xs)), D.patch_result_lines(D.rewrite_raw(dir, xs)), D.oracle_result(dir, xs), sort_runs_res(D.rewrite_raw(dir, xs)), rewrite_raw_eq_oracle(dir, xs))

def widen_noop(+dir: D.Direction, +xs: List<&2, D.SelLine>, +h: {D.no_rem_no_eol(xs) == True{} : Bool}) -> {D.widen(dir, xs) == xs : List<&2, D.SelLine>}:
  match xs:
    case Nil{}:
      {==}
    case Con{D.SelLine{+k, +l, +on}, +t}:
      +h1 = Equal.sym(Bool, D.is_rem_no_eol(D.SelLine{k, l, on}), False{}, not_true_is_false(D.is_rem_no_eol(D.SelLine{k, l, on}), and_l(Bool.not(D.is_rem_no_eol(D.SelLine{k, l, on})), D.no_rem_no_eol(t), h)))
      +ht = and_r(Bool.not(D.is_rem_no_eol(D.SelLine{k, l, on})), D.no_rem_no_eol(t), h)
      +ih = widen_noop(dir, t, ht)
      %h1 : {D.widen.at(_, dir, k, l, on, t, D.widen(dir, t)) == D.SelLine{k, l, on} <> t : List<&2, D.SelLine>}
      %ih : {D.SelLine{k, l, on} <> D.widen(dir, t) == D.SelLine{k, l, on} <> _ : List<&2, D.SelLine>}
      {==}

# E-P5 proof
def Laws.patch_unwidened_selection_is_exact(dir, before, new_before, xs, h):
  +ew = Equal.sym(List<&2, D.SelLine>, D.widen(dir, xs), xs, widen_noop(dir, xs, h))
  +er = Equal.sym(List<&2, D.Line>, D.patch_result_lines(D.rewrite(dir, D.widen(dir, xs))), D.oracle_result(dir, D.widen(dir, xs)), rewrite_eq_oracle(dir, D.widen(dir, xs)))
  %er : {_ == D.oracle_result(dir, xs) : List<&2, D.Line>}
  %ew : {D.oracle_result(dir, _) == D.oracle_result(dir, xs) : List<&2, D.Line>}
  {==}

# P6 lemmas: EOF well-formedness after widen + rewrite
def all_term(xs: List<&2, D.Line>) -> Bool:
  match xs:
    case Nil{}:
      True{}
    case Con{h, t}:
      Bool.and(Bool.not(D.is_no_eol(D.Line.eol(h))), all_term(t))

def eof_wf_cons(+h: D.Line, +t: List<&2, D.Line>, +hh: {Bool.not(D.is_no_eol(D.Line.eol(h))) == True{} : Bool}, +ht: {D.eof_well_formed(t) == True{} : Bool}) -> {D.eof_well_formed(h <> t) == True{} : Bool}:
  match t:
    case Nil{}:
      {==}
    case Con{+h2, +t2}:
      and_intro(Bool.not(D.is_no_eol(D.Line.eol(h))), D.eof_well_formed.go(t2, h2), hh, ht)

def eof_wf_append(+xs: List<&2, D.Line>, +ys: List<&2, D.Line>, +hx: {all_term(xs) == True{} : Bool}, +hy: {D.eof_well_formed(ys) == True{} : Bool}) -> {D.eof_well_formed(List.append(&2, D.Line, xs, ys)) == True{} : Bool}:
  match xs:
    case Nil{}:
      hy
    case Con{+h, +t}:
      +hh = and_l(Bool.not(D.is_no_eol(D.Line.eol(h))), all_term(t), hx)
      +ht = and_r(Bool.not(D.is_no_eol(D.Line.eol(h))), all_term(t), hx)
      eof_wf_cons(h, List.append(&2, D.Line, t, ys), hh, eof_wf_append(t, ys, ht, hy))

def oracle_append.put(+keep: Bool, +l: D.Line, +a: List<&2, D.Line>, +b: List<&2, D.Line>) -> {List.append(&2, D.Line, D.oracle_result.put(keep, l, a), b) == D.oracle_result.put(keep, l, List.append(&2, D.Line, a, b)) : List<&2, D.Line>}:
  match keep:
    case True{}:
      {==}
    case False{}:
      {==}

def oracle_append(+dir: D.Direction, +xs: List<&2, D.SelLine>, +ys: List<&2, D.SelLine>) -> {D.oracle_result(dir, List.append(&2, D.SelLine, xs, ys)) == List.append(&2, D.Line, D.oracle_result(dir, xs), D.oracle_result(dir, ys)) : List<&2, D.Line>}:
  match xs:
    case Nil{}:
      {==}
    case Con{D.SelLine{+k, +l, +on}, +t}:
      +ih = Equal.sym(List<&2, D.Line>, D.oracle_result(dir, List.append(&2, D.SelLine, t, ys)), List.append(&2, D.Line, D.oracle_result(dir, t), D.oracle_result(dir, ys)), oracle_append(dir, t, ys))
      +ep = Equal.sym(List<&2, D.Line>, List.append(&2, D.Line, D.oracle_result.put(D.oracle_keep(dir, k, on), l, D.oracle_result(dir, t)), D.oracle_result(dir, ys)), D.oracle_result.put(D.oracle_keep(dir, k, on), l, List.append(&2, D.Line, D.oracle_result(dir, t), D.oracle_result(dir, ys))), oracle_append.put(D.oracle_keep(dir, k, on), l, D.oracle_result(dir, t), D.oracle_result(dir, ys)))
      %ih : {D.oracle_result.put(D.oracle_keep(dir, k, on), l, _) == List.append(&2, D.Line, D.oracle_result.put(D.oracle_keep(dir, k, on), l, D.oracle_result(dir, t)), D.oracle_result(dir, ys)) : List<&2, D.Line>}
      ep

def widen_append_term_rems(
  +dir: D.Direction,
  +pre: List<&2, D.SelLine>,
  +ys: List<&2, D.SelLine>,
  +hp: {Laws.mk_term_rems(pre) == True{} : Bool}
) -> {D.widen(dir, List.append(&2, D.SelLine, pre, ys)) == List.append(&2, D.SelLine, pre, D.widen(dir, ys)) : List<&2, D.SelLine>}:
  match pre:
    case Nil{}:
      {==}
    case Con{D.SelLine{+k, +l, +on}, +t}:
      match k:
        case D.Added{}:
          absurd({D.widen(dir, List.append(&2, D.SelLine, D.SelLine{D.Added{}, l, on} <> t, ys)) == List.append(&2, D.SelLine, D.SelLine{D.Added{}, l, on} <> t, D.widen(dir, ys)) : List<&2, D.SelLine>}, false_ne_true(hp))
        case D.Context{}:
          +ht = and_r(Bool.not(D.is_no_eol(D.Line.eol(l))), Laws.mk_term_rems(t), hp)
          +ih = widen_append_term_rems(dir, t, ys, ht)
          %ih : {D.SelLine{D.Context{}, l, on} <> D.widen(dir, List.append(&2, D.SelLine, t, ys)) == D.SelLine{D.Context{}, l, on} <> _ : List<&2, D.SelLine>}
          {==}
        case D.Removed{}:
          +hl = Equal.sym(Bool, D.is_no_eol(D.Line.eol(l)), False{}, not_true_is_false(D.is_no_eol(D.Line.eol(l)), and_l(Bool.not(D.is_no_eol(D.Line.eol(l))), Laws.mk_term_rems(t), hp)))
          +ht = and_r(Bool.not(D.is_no_eol(D.Line.eol(l))), Laws.mk_term_rems(t), hp)
          +ih = widen_append_term_rems(dir, t, ys, ht)
          %hl : {D.widen.at(_, dir, D.Removed{}, l, on, List.append(&2, D.SelLine, t, ys), D.widen(dir, List.append(&2, D.SelLine, t, ys))) == D.SelLine{D.Removed{}, l, on} <> List.append(&2, D.SelLine, t, D.widen(dir, ys)) : List<&2, D.SelLine>}
          %ih : {D.SelLine{D.Removed{}, l, on} <> D.widen(dir, List.append(&2, D.SelLine, t, ys)) == D.SelLine{D.Removed{}, l, on} <> _ : List<&2, D.SelLine>}
          {==}

def oracle_all_term_put(+keep: Bool, +l: D.Line, +rest: List<&2, D.Line>, +hl: {Bool.not(D.is_no_eol(D.Line.eol(l))) == True{} : Bool}, +hr: {all_term(rest) == True{} : Bool}) -> {all_term(D.oracle_result.put(keep, l, rest)) == True{} : Bool}:
  match keep:
    case False{}:
      hr
    case True{}:
      and_intro(Bool.not(D.is_no_eol(D.Line.eol(l))), all_term(rest), hl, hr)

def oracle_term_rems(+dir: D.Direction, +xs: List<&2, D.SelLine>, +hp: {Laws.mk_term_rems(xs) == True{} : Bool}) -> {all_term(D.oracle_result(dir, xs)) == True{} : Bool}:
  match xs:
    case Nil{}:
      {==}
    case Con{D.SelLine{+k, +l, +on}, +t}:
      match k:
        case D.Added{}:
          absurd({all_term(D.oracle_result(dir, D.SelLine{D.Added{}, l, on} <> t)) == True{} : Bool}, false_ne_true(hp))
        case D.Context{}:
          +hl = and_l(Bool.not(D.is_no_eol(D.Line.eol(l))), Laws.mk_term_rems(t), hp)
          +ht = and_r(Bool.not(D.is_no_eol(D.Line.eol(l))), Laws.mk_term_rems(t), hp)
          oracle_all_term_put(D.oracle_keep(dir, D.Context{}, on), l, D.oracle_result(dir, t), hl, oracle_term_rems(dir, t, ht))
        case D.Removed{}:
          +hl = and_l(Bool.not(D.is_no_eol(D.Line.eol(l))), Laws.mk_term_rems(t), hp)
          +ht = and_r(Bool.not(D.is_no_eol(D.Line.eol(l))), Laws.mk_term_rems(t), hp)
          oracle_all_term_put(D.oracle_keep(dir, D.Removed{}, on), l, D.oracle_result(dir, t), hl, oracle_term_rems(dir, t, ht))

def oracle_term_adds(+dir: D.Direction, +xs: List<&2, D.SelLine>, +ha: {Laws.mk_term_adds(xs) == True{} : Bool}) -> {all_term(D.oracle_result(dir, xs)) == True{} : Bool}:
  match xs:
    case Nil{}:
      {==}
    case Con{D.SelLine{+k, +l, +on}, +t}:
      match k:
        case D.Added{}:
          +hl = and_l(Bool.not(D.is_no_eol(D.Line.eol(l))), Laws.mk_term_adds(t), ha)
          +ht = and_r(Bool.not(D.is_no_eol(D.Line.eol(l))), Laws.mk_term_adds(t), ha)
          oracle_all_term_put(D.oracle_keep(dir, D.Added{}, on), l, D.oracle_result(dir, t), hl, oracle_term_adds(dir, t, ht))
        case D.Removed{}:
          absurd({all_term(D.oracle_result(dir, D.SelLine{D.Removed{}, l, on} <> t)) == True{} : Bool}, false_ne_true(ha))
        case D.Context{}:
          absurd({all_term(D.oracle_result(dir, D.SelLine{D.Context{}, l, on} <> t)) == True{} : Bool}, false_ne_true(ha))

def adds_no_rem_no_eol(+xs: List<&2, D.SelLine>, +ha: {Laws.mk_term_adds(xs) == True{} : Bool}) -> {D.no_rem_no_eol(xs) == True{} : Bool}:
  match xs:
    case Nil{}:
      {==}
    case Con{D.SelLine{+k, +l, +on}, +t}:
      match k:
        case D.Added{}:
          adds_no_rem_no_eol(t, and_r(Bool.not(D.is_no_eol(D.Line.eol(l))), Laws.mk_term_adds(t), ha))
        case D.Removed{}:
          absurd({D.no_rem_no_eol(D.SelLine{D.Removed{}, l, on} <> t) == True{} : Bool}, false_ne_true(ha))
        case D.Context{}:
          absurd({D.no_rem_no_eol(D.SelLine{D.Context{}, l, on} <> t) == True{} : Bool}, false_ne_true(ha))

def no_rem_no_eol_append(+xs: List<&2, D.SelLine>, +ys: List<&2, D.SelLine>, +hx: {D.no_rem_no_eol(xs) == True{} : Bool}, +hy: {D.no_rem_no_eol(ys) == True{} : Bool}) -> {D.no_rem_no_eol(List.append(&2, D.SelLine, xs, ys)) == True{} : Bool}:
  match xs:
    case Nil{}:
      hy
    case Con{+h, +t}:
      +hh = and_l(Bool.not(D.is_rem_no_eol(h)), D.no_rem_no_eol(t), hx)
      +ht = and_r(Bool.not(D.is_rem_no_eol(h)), D.no_rem_no_eol(t), hx)
      and_intro(Bool.not(D.is_rem_no_eol(h)), D.no_rem_no_eol(List.append(&2, D.SelLine, t, ys)), hh, no_rem_no_eol_append(t, ys, ht, hy))

def eof_wf_single_or_empty(+dir: D.Direction, +a_last: D.Line, +a_on: Bool) -> {D.eof_well_formed(D.oracle_result(dir, [D.SelLine{D.Added{}, a_last, a_on}])) == True{} : Bool}:
  match dir a_on:
    case D.Stage{} False{}:
      {==}
    case D.Stage{} True{}:
      {==}
    case D.Unstage{} False{}:
      {==}
    case D.Unstage{} True{}:
      {==}
    case D.Discard{} False{}:
      {==}
    case D.Discard{} True{}:
      {==}

def eof_wf_adds(+dir: D.Direction, +add_pre: List<&2, D.SelLine>, +a_last: D.Line, +a_on: Bool, +ha: {Laws.mk_term_adds(add_pre) == True{} : Bool}) -> {D.eof_well_formed(D.oracle_result(dir, List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}]))) == True{} : Bool}:
  +ea = Equal.sym(List<&2, D.Line>, D.oracle_result(dir, List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])), List.append(&2, D.Line, D.oracle_result(dir, add_pre), D.oracle_result(dir, [D.SelLine{D.Added{}, a_last, a_on}])), oracle_append(dir, add_pre, [D.SelLine{D.Added{}, a_last, a_on}]))
  %ea : {D.eof_well_formed(_) == True{} : Bool}
  eof_wf_append(D.oracle_result(dir, add_pre), D.oracle_result(dir, [D.SelLine{D.Added{}, a_last, a_on}]), oracle_term_adds(dir, add_pre, ha), eof_wf_single_or_empty(dir, a_last, a_on))

def twin_preserves_adds_wf.base(+hit: Bool, +a_last: D.Line, +a_on: Bool) -> {D.eof_well_formed(D.oracle_result(D.Stage{}, D.select_first_twin.step(hit, a_last, a_on, [], []))) == True{} : Bool}:
  match hit:
    case True{}:
      {==}
    case False{}:
      eof_wf_single_or_empty(D.Stage{}, a_last, a_on)

def twin_preserves_adds_wf.step(
  +hit: Bool,
  +l: D.Line,
  +on: Bool,
  +t: List<&2, D.SelLine>,
  +a_last: D.Line,
  +a_on: Bool,
  +rec: List<&2, D.SelLine>,
  +hl: {Bool.not(D.is_no_eol(D.Line.eol(l))) == True{} : Bool},
  +ht: {Laws.mk_term_adds(t) == True{} : Bool},
  +hrec: {D.eof_well_formed(D.oracle_result(D.Stage{}, rec)) == True{} : Bool}
) -> {D.eof_well_formed(D.oracle_result(D.Stage{}, D.select_first_twin.step(hit, l, on, List.append(&2, D.SelLine, t, [D.SelLine{D.Added{}, a_last, a_on}]), rec))) == True{} : Bool}:
  match hit:
    case True{}:
      eof_wf_cons(l, D.oracle_result(D.Stage{}, List.append(&2, D.SelLine, t, [D.SelLine{D.Added{}, a_last, a_on}])), hl, eof_wf_adds(D.Stage{}, t, a_last, a_on, ht))
    case False{}:
      match on:
        case True{}:
          eof_wf_cons(l, D.oracle_result(D.Stage{}, rec), hl, hrec)
        case False{}:
          hrec

def twin_preserves_adds_wf(
  +target: D.Line,
  +add_pre: List<&2, D.SelLine>,
  +a_last: D.Line,
  +a_on: Bool,
  +ha: {Laws.mk_term_adds(add_pre) == True{} : Bool}
) -> {D.eof_well_formed(D.oracle_result(D.Stage{}, D.select_first_twin(target, List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])))) == True{} : Bool}:
  match add_pre:
    case Nil{}:
      twin_preserves_adds_wf.base(D.line_text_eq(a_last, target), a_last, a_on)
    case Con{D.SelLine{+k, +l, +on}, +t}:
      match k:
        case D.Added{}:
          +hl = and_l(Bool.not(D.is_no_eol(D.Line.eol(l))), Laws.mk_term_adds(t), ha)
          +ht = and_r(Bool.not(D.is_no_eol(D.Line.eol(l))), Laws.mk_term_adds(t), ha)
          +hrec = twin_preserves_adds_wf(target, t, a_last, a_on, ht)
          twin_preserves_adds_wf.step(D.line_text_eq(l, target), l, on, t, a_last, a_on, D.select_first_twin(target, List.append(&2, D.SelLine, t, [D.SelLine{D.Added{}, a_last, a_on}])), hl, ht, hrec)
        case D.Removed{}:
          absurd({D.eof_well_formed(D.oracle_result(D.Stage{}, D.select_first_twin(target, D.SelLine{D.Removed{}, l, on} <> List.append(&2, D.SelLine, t, [D.SelLine{D.Added{}, a_last, a_on}])))) == True{} : Bool}, false_ne_true(ha))
        case D.Context{}:
          absurd({D.eof_well_formed(D.oracle_result(D.Stage{}, D.select_first_twin(target, D.SelLine{D.Context{}, l, on} <> List.append(&2, D.SelLine, t, [D.SelLine{D.Added{}, a_last, a_on}])))) == True{} : Bool}, false_ne_true(ha))

def stage_adds_unselected_empty(
  +add_pre: List<&2, D.SelLine>,
  +a_last: D.Line,
  +a_on: Bool,
  +ha: {Laws.mk_term_adds(add_pre) == True{} : Bool},
  +none: {D.any_added_selected(List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])) == False{} : Bool}
) -> {D.oracle_result(D.Stage{}, List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])) == [] : List<&2, D.Line>}:
  match add_pre:
    case Nil{}:
      +h1 = Equal.sym(Bool, a_on, False{}, or_false_l(a_on, False{}, none))
      %h1 : {D.oracle_result.put(D.oracle_keep(D.Stage{}, D.Added{}, _), a_last, []) == [] : List<&2, D.Line>}
      {==}
    case Con{D.SelLine{+k, +l, +on}, +t}:
      match k:
        case D.Added{}:
          +h1 = Equal.sym(Bool, on, False{}, or_false_l(on, D.any_added_selected(List.append(&2, D.SelLine, t, [D.SelLine{D.Added{}, a_last, a_on}])), none))
          +h2 = or_false_r(on, D.any_added_selected(List.append(&2, D.SelLine, t, [D.SelLine{D.Added{}, a_last, a_on}])), none)
          +ht = and_r(Bool.not(D.is_no_eol(D.Line.eol(l))), Laws.mk_term_adds(t), ha)
          %h1 : {D.oracle_result.put(D.oracle_keep(D.Stage{}, D.Added{}, _), l, D.oracle_result(D.Stage{}, List.append(&2, D.SelLine, t, [D.SelLine{D.Added{}, a_last, a_on}]))) == [] : List<&2, D.Line>}
          stage_adds_unselected_empty(t, a_last, a_on, ht, h2)
        case D.Removed{}:
          absurd({D.oracle_result(D.Stage{}, D.SelLine{D.Removed{}, l, on} <> List.append(&2, D.SelLine, t, [D.SelLine{D.Added{}, a_last, a_on}])) == [] : List<&2, D.Line>}, false_ne_true(ha))
        case D.Context{}:
          absurd({D.oracle_result(D.Stage{}, D.SelLine{D.Context{}, l, on} <> List.append(&2, D.SelLine, t, [D.SelLine{D.Added{}, a_last, a_on}])) == [] : List<&2, D.Line>}, false_ne_true(ha))

def revert_all_added_empty(
  +add_pre: List<&2, D.SelLine>,
  +is_discard: Bool,
  +a_last: D.Line,
  +a_on: Bool,
  +ha: {Laws.mk_term_adds(add_pre) == True{} : Bool}
) -> {D.oracle_result(Bool.pick(D.Direction, is_discard, D.Discard{}, D.Unstage{}), D.select_all_added(List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}]))) == [] : List<&2, D.Line>}:
  match add_pre:
    case Nil{}:
      match is_discard:
        case True{}:
          {==}
        case False{}:
          {==}
    case Con{D.SelLine{+k, +l, +on}, +t}:
      match k:
        case D.Added{}:
          match is_discard:
            case True{}:
              revert_all_added_empty(t, True{}, a_last, a_on, and_r(Bool.not(D.is_no_eol(D.Line.eol(l))), Laws.mk_term_adds(t), ha))
            case False{}:
              revert_all_added_empty(t, False{}, a_last, a_on, and_r(Bool.not(D.is_no_eol(D.Line.eol(l))), Laws.mk_term_adds(t), ha))
        case D.Removed{}:
          absurd({D.oracle_result(Bool.pick(D.Direction, is_discard, D.Discard{}, D.Unstage{}), D.select_all_added(D.SelLine{D.Removed{}, l, on} <> List.append(&2, D.SelLine, t, [D.SelLine{D.Added{}, a_last, a_on}]))) == [] : List<&2, D.Line>}, false_ne_true(ha))
        case D.Context{}:
          absurd({D.oracle_result(Bool.pick(D.Direction, is_discard, D.Discard{}, D.Unstage{}), D.select_all_added(D.SelLine{D.Context{}, l, on} <> List.append(&2, D.SelLine, t, [D.SelLine{D.Added{}, a_last, a_on}]))) == [] : List<&2, D.Line>}, false_ne_true(ha))

def p6_stage_no_eol(
  +r_on: Bool,
  +any_sel: Bool,
  +r_last: D.Line,
  +add_pre: List<&2, D.SelLine>,
  +a_last: D.Line,
  +a_on: Bool,
  +ha: {Laws.mk_term_adds(add_pre) == True{} : Bool},
  +hany: {D.any_added_selected(List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])) == any_sel : Bool}
) -> {D.eof_well_formed(D.oracle_result(D.Stage{}, D.widen.stage_hit(Bool.and(Bool.not(r_on), any_sel), r_last, r_on, List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])))) == True{} : Bool}:
  match r_on any_sel:
    case True{} _:
      eof_wf_adds(D.Stage{}, add_pre, a_last, a_on, ha)
    case False{} True{}:
      twin_preserves_adds_wf(r_last, add_pre, a_last, a_on, ha)
    case False{} False{}:
      +adds = List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])
      +em = Equal.sym(List<&2, D.Line>, D.oracle_result(D.Stage{}, adds), [], stage_adds_unselected_empty(add_pre, a_last, a_on, ha, hany))
      %em : {D.eof_well_formed(r_last <> _) == True{} : Bool}
      {==}

def p6_tail(
  +dir: D.Direction,
  +r_eol: D.Eol,
  +rt: Nat,
  +rw: Nat,
  +r_on: Bool,
  +add_pre: List<&2, D.SelLine>,
  +a_last: D.Line,
  +a_on: Bool,
  +ha: {Laws.mk_term_adds(add_pre) == True{} : Bool}
) -> {D.eof_well_formed(D.oracle_result(dir, D.widen(dir, D.SelLine{D.Removed{}, D.Line{rt, rw, r_eol}, r_on} <> List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])))) == True{} : Bool}:
  match dir r_eol r_on:
    case D.Stage{} D.Lf{} True{}:
      +adds = List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])
      +wn = Equal.sym(List<&2, D.SelLine>, D.widen(D.Stage{}, adds), adds, widen_noop(D.Stage{}, adds, no_rem_no_eol_append(add_pre, [D.SelLine{D.Added{}, a_last, a_on}], adds_no_rem_no_eol(add_pre, ha), {==})))
      %wn : {D.eof_well_formed(D.oracle_result(D.Stage{}, _)) == True{} : Bool}
      eof_wf_adds(D.Stage{}, add_pre, a_last, a_on, ha)
    case D.Stage{} D.Lf{} False{}:
      +adds = List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])
      +wn = Equal.sym(List<&2, D.SelLine>, D.widen(D.Stage{}, adds), adds, widen_noop(D.Stage{}, adds, no_rem_no_eol_append(add_pre, [D.SelLine{D.Added{}, a_last, a_on}], adds_no_rem_no_eol(add_pre, ha), {==})))
      %wn : {D.eof_well_formed(D.Line{rt, rw, D.Lf{}} <> D.oracle_result(D.Stage{}, _)) == True{} : Bool}
      eof_wf_cons(D.Line{rt, rw, D.Lf{}}, D.oracle_result(D.Stage{}, adds), {==}, eof_wf_adds(D.Stage{}, add_pre, a_last, a_on, ha))
    case D.Stage{} D.CrLf{} True{}:
      +adds = List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])
      +wn = Equal.sym(List<&2, D.SelLine>, D.widen(D.Stage{}, adds), adds, widen_noop(D.Stage{}, adds, no_rem_no_eol_append(add_pre, [D.SelLine{D.Added{}, a_last, a_on}], adds_no_rem_no_eol(add_pre, ha), {==})))
      %wn : {D.eof_well_formed(D.oracle_result(D.Stage{}, _)) == True{} : Bool}
      eof_wf_adds(D.Stage{}, add_pre, a_last, a_on, ha)
    case D.Stage{} D.CrLf{} False{}:
      +adds = List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])
      +wn = Equal.sym(List<&2, D.SelLine>, D.widen(D.Stage{}, adds), adds, widen_noop(D.Stage{}, adds, no_rem_no_eol_append(add_pre, [D.SelLine{D.Added{}, a_last, a_on}], adds_no_rem_no_eol(add_pre, ha), {==})))
      %wn : {D.eof_well_formed(D.Line{rt, rw, D.CrLf{}} <> D.oracle_result(D.Stage{}, _)) == True{} : Bool}
      eof_wf_cons(D.Line{rt, rw, D.CrLf{}}, D.oracle_result(D.Stage{}, adds), {==}, eof_wf_adds(D.Stage{}, add_pre, a_last, a_on, ha))
    case D.Stage{} D.NoEol{} True{}:
      p6_stage_no_eol(True{}, D.any_added_selected(List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])), D.Line{rt, rw, D.NoEol{}}, add_pre, a_last, a_on, ha, {==})
    case D.Stage{} D.NoEol{} False{}:
      p6_stage_no_eol(False{}, D.any_added_selected(List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])), D.Line{rt, rw, D.NoEol{}}, add_pre, a_last, a_on, ha, {==})
    case D.Unstage{} D.Lf{} True{}:
      +adds = List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])
      +wn = Equal.sym(List<&2, D.SelLine>, D.widen(D.Unstage{}, adds), adds, widen_noop(D.Unstage{}, adds, no_rem_no_eol_append(add_pre, [D.SelLine{D.Added{}, a_last, a_on}], adds_no_rem_no_eol(add_pre, ha), {==})))
      %wn : {D.eof_well_formed(D.Line{rt, rw, D.Lf{}} <> D.oracle_result(D.Unstage{}, _)) == True{} : Bool}
      eof_wf_cons(D.Line{rt, rw, D.Lf{}}, D.oracle_result(D.Unstage{}, adds), {==}, eof_wf_adds(D.Unstage{}, add_pre, a_last, a_on, ha))
    case D.Unstage{} D.Lf{} False{}:
      +adds = List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])
      +wn = Equal.sym(List<&2, D.SelLine>, D.widen(D.Unstage{}, adds), adds, widen_noop(D.Unstage{}, adds, no_rem_no_eol_append(add_pre, [D.SelLine{D.Added{}, a_last, a_on}], adds_no_rem_no_eol(add_pre, ha), {==})))
      %wn : {D.eof_well_formed(D.oracle_result(D.Unstage{}, _)) == True{} : Bool}
      eof_wf_adds(D.Unstage{}, add_pre, a_last, a_on, ha)
    case D.Unstage{} D.CrLf{} True{}:
      +adds = List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])
      +wn = Equal.sym(List<&2, D.SelLine>, D.widen(D.Unstage{}, adds), adds, widen_noop(D.Unstage{}, adds, no_rem_no_eol_append(add_pre, [D.SelLine{D.Added{}, a_last, a_on}], adds_no_rem_no_eol(add_pre, ha), {==})))
      %wn : {D.eof_well_formed(D.Line{rt, rw, D.CrLf{}} <> D.oracle_result(D.Unstage{}, _)) == True{} : Bool}
      eof_wf_cons(D.Line{rt, rw, D.CrLf{}}, D.oracle_result(D.Unstage{}, adds), {==}, eof_wf_adds(D.Unstage{}, add_pre, a_last, a_on, ha))
    case D.Unstage{} D.CrLf{} False{}:
      +adds = List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])
      +wn = Equal.sym(List<&2, D.SelLine>, D.widen(D.Unstage{}, adds), adds, widen_noop(D.Unstage{}, adds, no_rem_no_eol_append(add_pre, [D.SelLine{D.Added{}, a_last, a_on}], adds_no_rem_no_eol(add_pre, ha), {==})))
      %wn : {D.eof_well_formed(D.oracle_result(D.Unstage{}, _)) == True{} : Bool}
      eof_wf_adds(D.Unstage{}, add_pre, a_last, a_on, ha)
    case D.Unstage{} D.NoEol{} True{}:
      +adds = List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])
      +em = Equal.sym(List<&2, D.Line>, D.oracle_result(D.Unstage{}, D.select_all_added(adds)), [], revert_all_added_empty(add_pre, False{}, a_last, a_on, ha))
      %em : {D.eof_well_formed(D.Line{rt, rw, D.NoEol{}} <> _) == True{} : Bool}
      {==}
    case D.Unstage{} D.NoEol{} False{}:
      eof_wf_adds(D.Unstage{}, add_pre, a_last, a_on, ha)
    case D.Discard{} D.Lf{} True{}:
      +adds = List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])
      +wn = Equal.sym(List<&2, D.SelLine>, D.widen(D.Discard{}, adds), adds, widen_noop(D.Discard{}, adds, no_rem_no_eol_append(add_pre, [D.SelLine{D.Added{}, a_last, a_on}], adds_no_rem_no_eol(add_pre, ha), {==})))
      %wn : {D.eof_well_formed(D.Line{rt, rw, D.Lf{}} <> D.oracle_result(D.Discard{}, _)) == True{} : Bool}
      eof_wf_cons(D.Line{rt, rw, D.Lf{}}, D.oracle_result(D.Discard{}, adds), {==}, eof_wf_adds(D.Discard{}, add_pre, a_last, a_on, ha))
    case D.Discard{} D.Lf{} False{}:
      +adds = List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])
      +wn = Equal.sym(List<&2, D.SelLine>, D.widen(D.Discard{}, adds), adds, widen_noop(D.Discard{}, adds, no_rem_no_eol_append(add_pre, [D.SelLine{D.Added{}, a_last, a_on}], adds_no_rem_no_eol(add_pre, ha), {==})))
      %wn : {D.eof_well_formed(D.oracle_result(D.Discard{}, _)) == True{} : Bool}
      eof_wf_adds(D.Discard{}, add_pre, a_last, a_on, ha)
    case D.Discard{} D.CrLf{} True{}:
      +adds = List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])
      +wn = Equal.sym(List<&2, D.SelLine>, D.widen(D.Discard{}, adds), adds, widen_noop(D.Discard{}, adds, no_rem_no_eol_append(add_pre, [D.SelLine{D.Added{}, a_last, a_on}], adds_no_rem_no_eol(add_pre, ha), {==})))
      %wn : {D.eof_well_formed(D.Line{rt, rw, D.CrLf{}} <> D.oracle_result(D.Discard{}, _)) == True{} : Bool}
      eof_wf_cons(D.Line{rt, rw, D.CrLf{}}, D.oracle_result(D.Discard{}, adds), {==}, eof_wf_adds(D.Discard{}, add_pre, a_last, a_on, ha))
    case D.Discard{} D.CrLf{} False{}:
      +adds = List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])
      +wn = Equal.sym(List<&2, D.SelLine>, D.widen(D.Discard{}, adds), adds, widen_noop(D.Discard{}, adds, no_rem_no_eol_append(add_pre, [D.SelLine{D.Added{}, a_last, a_on}], adds_no_rem_no_eol(add_pre, ha), {==})))
      %wn : {D.eof_well_formed(D.oracle_result(D.Discard{}, _)) == True{} : Bool}
      eof_wf_adds(D.Discard{}, add_pre, a_last, a_on, ha)
    case D.Discard{} D.NoEol{} True{}:
      +adds = List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}])
      +em = Equal.sym(List<&2, D.Line>, D.oracle_result(D.Discard{}, D.select_all_added(adds)), [], revert_all_added_empty(add_pre, True{}, a_last, a_on, ha))
      %em : {D.eof_well_formed(D.Line{rt, rw, D.NoEol{}} <> _) == True{} : Bool}
      {==}
    case D.Discard{} D.NoEol{} False{}:
      eof_wf_adds(D.Discard{}, add_pre, a_last, a_on, ha)

# E-P6 proof
def Laws.patch_eof_well_formed_after_widen(dir, pre, r_last, r_on, add_pre, a_last, a_on, hp, ha):
  match r_last:
    case D.Line{+rt, +rw, +re}:
      +rl = {D.Line{rt, rw, re} : D.Line}
      +tail = {D.SelLine{D.Removed{}, rl, r_on} <> List.append(&2, D.SelLine, add_pre, [D.SelLine{D.Added{}, a_last, a_on}]) : List<&2, D.SelLine>}
      +hunk = List.append(&2, D.SelLine, pre, tail)
      +er = Equal.sym(List<&2, D.Line>, D.patch_result_lines(D.rewrite(dir, D.widen(dir, hunk))), D.oracle_result(dir, D.widen(dir, hunk)), rewrite_eq_oracle(dir, D.widen(dir, hunk)))
      %er : {D.eof_well_formed(_) == True{} : Bool}
      +ew = Equal.sym(List<&2, D.SelLine>, D.widen(dir, hunk), List.append(&2, D.SelLine, pre, D.widen(dir, tail)), widen_append_term_rems(dir, pre, tail, hp))
      %ew : {D.eof_well_formed(D.oracle_result(dir, _)) == True{} : Bool}
      +ea = Equal.sym(List<&2, D.Line>, D.oracle_result(dir, List.append(&2, D.SelLine, pre, D.widen(dir, tail))), List.append(&2, D.Line, D.oracle_result(dir, pre), D.oracle_result(dir, D.widen(dir, tail))), oracle_append(dir, pre, D.widen(dir, tail)))
      %ea : {D.eof_well_formed(_) == True{} : Bool}
      eof_wf_append(D.oracle_result(dir, pre), D.oracle_result(dir, D.widen(dir, tail)), oracle_term_rems(dir, pre, hp), p6_tail(dir, re, rt, rw, r_on, add_pre, a_last, a_on, ha))

# E-P7 proof
def header_start_ok(+b: Nat, +len: Nat) -> {Bool.pick(Bool, Nat.is_eq(len, 0n), Nat.is_eq(D.header_start(b, len), b), Nat.is_eq(D.header_start(b, len), 1n+b)) == True{} : Bool}:
  match len:
    case 0n:
      nat_eq_refl(b)
    case 1n+_:
      nat_eq_refl(1n+b)

def Laws.patch_header_start_tracks_hunks(hs, po, pn):
  match hs:
    case Nil{}:
      {==}
    case Con{D.HunkSpan{+before, +ol, +nl}, +rest}:
      +gap = Nat.sub(before, po)
      +nb = Nat.add(pn, gap)
      +ho = header_start_ok(before, ol)
      +hn = header_start_ok(nb, nl)
      +ih = Laws.patch_header_start_tracks_hunks(rest, Nat.add(before, ol), Nat.add(nb, nl))
      and_intro(Bool.pick(Bool, Nat.is_eq(ol, 0n), Nat.is_eq(D.header_start(before, ol), before), Nat.is_eq(D.header_start(before, ol), 1n+before)), Bool.and(Bool.pick(Bool, Nat.is_eq(nl, 0n), Nat.is_eq(D.header_start(nb, nl), nb), Nat.is_eq(D.header_start(nb, nl), 1n+nb)), D.trace_starts.go(rest, Nat.add(before, ol), Nat.add(nb, nl))), ho, and_intro(Bool.pick(Bool, Nat.is_eq(nl, 0n), Nat.is_eq(D.header_start(nb, nl), nb), Nat.is_eq(D.header_start(nb, nl), 1n+nb)), D.trace_starts.go(rest, Nat.add(before, ol), Nat.add(nb, nl)), hn, ih))

# ================================================================ graph lemmas & proofs

# E-G5 lemmas: trim_right never ends with None
def trim_right_no_none.put(-A: Data, +rt: List<&2, Maybe<&2, A>>, +h: Maybe<&2, A>, +ih: {G.ends_with_none(A, rt) == False{} : Bool}) -> {G.ends_with_none(A, G.trim_right.put(A, rt, h)) == False{} : Bool}:
  match rt:
    case Nil{}:
      match h:
        case None{}:
          {==}
        case Some{_}:
          {==}
    case Con{_, _}:
      ih

def trim_right_no_none(-A: Data, +ls: List<&2, Maybe<&2, A>>) -> {G.ends_with_none(A, G.trim_right(A, ls)) == False{} : Bool}:
  match ls:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      trim_right_no_none.put(A, G.trim_right(A, t), h, trim_right_no_none(A, t))

def place_parents_trims(+col: Nat, +color: Nat, +tr: Bool, +ins: List<&2, G.Edge>, +ps: List<&2, Nat>, +ls: List<&2, Maybe<&2, G.Lane>>, +nc: Nat) -> {G.ends_with_none(G.Lane, G.State.lanes(G.StepOut.state(G.place_parents(col, color, tr, ins, ps, ls, nc)))) == False{} : Bool}:
  match ps:
    case Nil{}:
      trim_right_no_none(G.Lane, ls)
    case Con{+first, +rest}:
      trim_right_no_none(G.Lane, G.TailRes.lanes(G.place_other(rest, G.set_lane(ls, col, first, color), nc)))

def place_with_arriving_trims(+arr: List<&2, G.Edge>, +ls: List<&2, Maybe<&2, G.Lane>>, +nc: Nat, +c: G.Commit) -> {G.ends_with_none(G.Lane, G.State.lanes(G.StepOut.state(G.place_with_arriving(arr, ls, nc, c)))) == False{} : Bool}:
  match arr:
    case Nil{}:
      place_parents_trims(G.free_column(ls), nc, G.Commit.truncated(c), [], G.eff_parents(c), G.clear_arriving(ls, G.Commit.id(c)), G.next_color_step(nc))
    case Con{G.Edge{+col, +color}, +rest}:
      place_parents_trims(col, color, G.Commit.truncated(c), {G.Edge{col, color} <> rest : List<&2, G.Edge>}, G.eff_parents(c), G.clear_arriving(ls, G.Commit.id(c)), nc)

# E-G5 proof
def Laws.place_trims_right_end(st, c):
  match st:
    case G.State{+ls, +nc}:
      place_with_arriving_trims(G.find_arriving(ls, G.Commit.id(c)), ls, nc, c)

# E-G7 proof
def Laws.place_paging_invariant(xs, ys, st):
  match xs:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      Laws.place_paging_invariant(t, ys, G.StepOut.state(G.place(st, h)))

# ---- shared graph helpers (free_column, find_arriving, find_waiting, trim_right)

def free_col_shift(+ls: List<&2, Maybe<&2, G.Lane>>, +k: Nat) -> {G.free_column.go(ls, 1n+k) == 1n+G.free_column.go(ls, k) : Nat}:
  match ls:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      match h:
        case None{}:
          {==}
        case Some{_}:
          free_col_shift(t, 1n+k)

def lane_at_free(+ls: List<&2, Maybe<&2, G.Lane>>) -> {G.lane_at(ls, G.free_column(ls)) == None{} : Maybe<&2, G.Lane>}:
  match ls:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      match h:
        case None{}:
          {==}
        case Some{+l}:
          +fs = Equal.sym(Nat, G.free_column.go(t, 1n), 1n+G.free_column.go(t, 0n), free_col_shift(t, 0n))
          %fs : {G.lane_at(Some{l} <> t, _) == None{} : Maybe<&2, G.Lane>}
          lane_at_free(t)

def shift_edges(es: List<&2, G.Edge>) -> List<&2, G.Edge>:
  match es:
    case Nil{}:
      []
    case Con{G.Edge{col, color}, t}:
      G.Edge{1n+col, color} <> shift_edges(t)

def find_arriving_shift.pick(+hit: Bool, +k: Nat, +c: Nat, +rest: List<&2, G.Edge>) -> {G.find_arriving.pick(hit, 1n+k, c, shift_edges(rest)) == shift_edges(G.find_arriving.pick(hit, k, c, rest)) : List<&2, G.Edge>}:
  match hit:
    case True{}:
      {==}
    case False{}:
      {==}

def find_arriving_shift(+ls: List<&2, Maybe<&2, G.Lane>>, +id: Nat, +k: Nat) -> {G.find_arriving.go(ls, id, 1n+k) == shift_edges(G.find_arriving.go(ls, id, k)) : List<&2, G.Edge>}:
  match ls:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      match h:
        case None{}:
          find_arriving_shift(t, id, 1n+k)
        case Some{G.Lane{+w, +c}}:
          +ih = Equal.sym(List<&2, G.Edge>, G.find_arriving.go(t, id, 2n+k), shift_edges(G.find_arriving.go(t, id, 1n+k)), find_arriving_shift(t, id, 1n+k))
          %ih : {G.find_arriving.pick(Nat.is_eq(w, id), 1n+k, c, _) == shift_edges(G.find_arriving.pick(Nat.is_eq(w, id), k, c, G.find_arriving.go(t, id, 1n+k))) : List<&2, G.Edge>}
          find_arriving_shift.pick(Nat.is_eq(w, id), k, c, G.find_arriving.go(t, id, 1n+k))

def head_arriving_ok(es: List<&2, G.Edge>, +ls: List<&2, Maybe<&2, G.Lane>>, +id: Nat) -> Bool:
  match es:
    case Nil{}:
      True{}
    case Con{G.Edge{col, _}, _}:
      Laws.lane_ok_for(G.lane_at(ls, col), id)

def head_arriving_shift(+es: List<&2, G.Edge>, +h: Maybe<&2, G.Lane>, +t: List<&2, Maybe<&2, G.Lane>>, +id: Nat, +ok: {head_arriving_ok(es, t, id) == True{} : Bool}) -> {head_arriving_ok(shift_edges(es), h <> t, id) == True{} : Bool}:
  match es:
    case Nil{}:
      {==}
    case Con{G.Edge{_, _}, _}:
      ok

def head_arriving_pick(+hit: Bool, +w: Nat, +c: Nat, +t: List<&2, Maybe<&2, G.Lane>>, +id: Nat, +heq: {Nat.is_eq(w, id) == hit : Bool}, +ht: {head_arriving_ok(G.find_arriving(t, id), t, id) == True{} : Bool}) -> {head_arriving_ok(G.find_arriving.pick(hit, 0n, c, shift_edges(G.find_arriving(t, id))), Some{G.Lane{w, c}} <> t, id) == True{} : Bool}:
  match hit:
    case True{}:
      heq
    case False{}:
      head_arriving_shift(G.find_arriving(t, id), Some{G.Lane{w, c}}, t, id, ht)

def find_arriving_head_ok(+ls: List<&2, Maybe<&2, G.Lane>>, +id: Nat) -> {head_arriving_ok(G.find_arriving(ls, id), ls, id) == True{} : Bool}:
  match ls:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      match h:
        case None{}:
          +sh = Equal.sym(List<&2, G.Edge>, G.find_arriving.go(t, id, 1n), shift_edges(G.find_arriving(t, id)), find_arriving_shift(t, id, 0n))
          %sh : {head_arriving_ok(_, None{} <> t, id) == True{} : Bool}
          head_arriving_shift(G.find_arriving(t, id), None{}, t, id, find_arriving_head_ok(t, id))
        case Some{G.Lane{+w, +c}}:
          +sh = Equal.sym(List<&2, G.Edge>, G.find_arriving.go(t, id, 1n), shift_edges(G.find_arriving(t, id)), find_arriving_shift(t, id, 0n))
          %sh : {head_arriving_ok(G.find_arriving.pick(Nat.is_eq(w, id), 0n, c, _), Some{G.Lane{w, c}} <> t, id) == True{} : Bool}
          head_arriving_pick(Nat.is_eq(w, id), w, c, t, id, {==}, find_arriving_head_ok(t, id))

def place_parents_col(+col: Nat, +color: Nat, +tr: Bool, +ins: List<&2, G.Edge>, +ps: List<&2, Nat>, +ls: List<&2, Maybe<&2, G.Lane>>, +nc: Nat) -> {G.Row.col(G.StepOut.row(G.place_parents(col, color, tr, ins, ps, ls, nc))) == col : Nat}:
  match ps:
    case Nil{}:
      {==}
    case Con{_, _}:
      {==}

def g4_with_arr(+arr: List<&2, G.Edge>, +ls: List<&2, Maybe<&2, G.Lane>>, +nc: Nat, +c: G.Commit, +ha: {head_arriving_ok(arr, ls, G.Commit.id(c)) == True{} : Bool}) -> {Laws.lane_ok_for(G.lane_at(ls, G.Row.col(G.StepOut.row(G.place_with_arriving(arr, ls, nc, c)))), G.Commit.id(c)) == True{} : Bool}:
  match arr:
    case Nil{}:
      +pc = Equal.sym(Nat, G.Row.col(G.StepOut.row(G.place_parents(G.free_column(ls), nc, G.Commit.truncated(c), [], G.eff_parents(c), G.clear_arriving(ls, G.Commit.id(c)), G.next_color_step(nc)))), G.free_column(ls), place_parents_col(G.free_column(ls), nc, G.Commit.truncated(c), [], G.eff_parents(c), G.clear_arriving(ls, G.Commit.id(c)), G.next_color_step(nc)))
      %pc : {Laws.lane_ok_for(G.lane_at(ls, _), G.Commit.id(c)) == True{} : Bool}
      +lf = Equal.sym(Maybe<&2, G.Lane>, G.lane_at(ls, G.free_column(ls)), None{}, lane_at_free(ls))
      %lf : {Laws.lane_ok_for(_, G.Commit.id(c)) == True{} : Bool}
      {==}
    case Con{G.Edge{+col, +color}, +rest}:
      +pc = Equal.sym(Nat, G.Row.col(G.StepOut.row(G.place_parents(col, color, G.Commit.truncated(c), {G.Edge{col, color} <> rest : List<&2, G.Edge>}, G.eff_parents(c), G.clear_arriving(ls, G.Commit.id(c)), nc))), col, place_parents_col(col, color, G.Commit.truncated(c), {G.Edge{col, color} <> rest : List<&2, G.Edge>}, G.eff_parents(c), G.clear_arriving(ls, G.Commit.id(c)), nc))
      %pc : {Laws.lane_ok_for(G.lane_at(ls, _), G.Commit.id(c)) == True{} : Bool}
      ha

# E-G4 proof
def Laws.place_dot_never_collides(st, c):
  match st:
    case G.State{+ls, +nc}:
      g4_with_arr(G.find_arriving(ls, G.Commit.id(c)), ls, nc, c, find_arriving_head_ok(ls, G.Commit.id(c)))

# ---- E-G1 lemmas & proof (place_preserves_waiting_parents)

def lane_at_clear_none.pick(+hit: Bool, +l: G.Lane, +heq: {hit == True{} : Bool}) -> {G.clear_arriving.pick(hit, l) == None{} : Maybe<&2, G.Lane>}:
  match hit:
    case True{}:
      {==}
    case False{}:
      absurd({Some{l} == None{} : Maybe<&2, G.Lane>}, false_ne_true(heq))

def lane_at_clear_none(+ls: List<&2, Maybe<&2, G.Lane>>, +col: Nat, +id: Nat, +ok: {Laws.lane_ok_for(G.lane_at(ls, col), id) == True{} : Bool}) -> {G.lane_at(G.clear_arriving(ls, id), col) == None{} : Maybe<&2, G.Lane>}:
  match ls col:
    case Nil{} _:
      {==}
    case Con{None{}, _} 0n:
      {==}
    case Con{Some{G.Lane{+w, +c}}, _} 0n:
      lane_at_clear_none.pick(Nat.is_eq(w, id), G.Lane{w, c}, ok)
    case Con{None{}, +t} 1n+p:
      lane_at_clear_none(t, p, id, ok)
    case Con{Some{G.Lane{_, _}}, +t} 1n+p:
      lane_at_clear_none(t, p, id, ok)

def nat_eq_trans_false(+w: Nat, +id: Nat, +q: Nat, +hwi: {Nat.is_eq(w, id) == True{} : Bool}, +hqi: {Nat.is_eq(q, id) == False{} : Bool}) -> {Nat.is_eq(w, q) == False{} : Bool}:
  match w id q:
    case 0n 0n 0n:
      absurd({True{} == False{} : Bool}, true_ne_false(hqi))
    case 0n 0n 1n+_:
      {==}
    case 0n 1n+_ _:
      absurd({Nat.is_eq(0n, q) == False{} : Bool}, false_ne_true(hwi))
    case 1n+pw 0n _:
      absurd({Nat.is_eq(1n+pw, q) == False{} : Bool}, false_ne_true(hwi))
    case 1n+pw 1n+pi 0n:
      {==}
    case 1n+pw 1n+pi 1n+pq:
      nat_eq_trans_false(pw, pi, pq, hwi, hqi)

def mdisc(-A: Data, m: Maybe<&2, A>) -> Type:
  match m:
    case None{}:
      Empty
    case Some{_}:
      Unit

def some_ne_none(-A: Data, +x: A, +h: {Some{x} == None{} : Maybe<&2, A>}) -> Empty:
  %h : mdisc(A, _)
  Unit{}

def or_false_unit(+b: Bool) -> {Bool.or(b, False{}) == b : Bool}:
  match b:
    case False{}:
      {==}
    case True{}:
      {==}

def waits_clear.keep(
  +b: Bool,
  +wt: Bool,
  +wc: Bool,
  +was: {Bool.or(b, wt) == True{} : Bool},
  ih_fn: {wt == True{} : Bool} -> {wc == True{} : Bool}
) -> {Bool.or(b, wc) == True{} : Bool}:
  match b:
    case True{}:
      {==}
    case False{}:
      ih_fn(was)

def waits_clear.pick(
  +hit: Bool,
  +w: Nat,
  +c: Nat,
  +t: List<&2, Maybe<&2, G.Lane>>,
  +id: Nat,
  +q: Nat,
  +hwi: {Nat.is_eq(w, id) == hit : Bool},
  +neq: {Nat.is_eq(q, id) == False{} : Bool},
  +was: {Bool.or(Nat.is_eq(w, q), G.waits_for_any(t, q)) == True{} : Bool},
  ih_fn: {G.waits_for_any(t, q) == True{} : Bool} -> {G.waits_for_any(G.clear_arriving(t, id), q) == True{} : Bool}
) -> {G.waits_for_any(G.clear_arriving.pick(hit, G.Lane{w, c}) <> G.clear_arriving(t, id), q) == True{} : Bool}:
  match hit:
    case True{}:
      +wt = Equal.trans(Bool, G.waits_for_any(t, q), Bool.or(False{}, G.waits_for_any(t, q)), True{}, {==}, Equal.trans(Bool, Bool.or(False{}, G.waits_for_any(t, q)), Bool.or(Nat.is_eq(w, q), G.waits_for_any(t, q)), True{}, Equal.cong(Bool, Bool, z => Bool.or(z, G.waits_for_any(t, q)), False{}, Nat.is_eq(w, q), Equal.sym(Bool, Nat.is_eq(w, q), False{}, nat_eq_trans_false(w, id, q, hwi, neq))), was))
      ih_fn(wt)
    case False{}:
      waits_clear.keep(Nat.is_eq(w, q), G.waits_for_any(t, q), G.waits_for_any(G.clear_arriving(t, id), q), was, ih_fn)

def waits_after_clear(+ls: List<&2, Maybe<&2, G.Lane>>, +id: Nat, +q: Nat, +neq: {Nat.is_eq(q, id) == False{} : Bool}, +was: {G.waits_for_any(ls, q) == True{} : Bool}) -> {G.waits_for_any(G.clear_arriving(ls, id), q) == True{} : Bool}:
  match ls:
    case Nil{}:
      absurd({False{} == True{} : Bool}, false_ne_true(was))
    case Con{+h, +t}:
      match h:
        case None{}:
          waits_after_clear(t, id, q, neq, was)
        case Some{G.Lane{+w, +c}}:
          waits_clear.pick(Nat.is_eq(w, id), w, c, t, id, q, {==}, neq, was, h2 => waits_after_clear(t, id, q, neq, h2))

def waits_after_set_empty(
  +ls: List<&2, Maybe<&2, G.Lane>>,
  +col: Nat,
  +w: Nat,
  +c: Nat,
  +q: Nat,
  +empty: {G.lane_at(ls, col) == None{} : Maybe<&2, G.Lane>},
  +was: {G.waits_for_any(ls, q) == True{} : Bool}
) -> {G.waits_for_any(G.set_lane(ls, col, w, c), q) == True{} : Bool}:
  match ls col:
    case Nil{} _:
      absurd({G.waits_for_any(G.set_lane([], col, w, c), q) == True{} : Bool}, false_ne_true(was))
    case Con{None{}, +t} 0n:
      or_r_true(Nat.is_eq(w, q), G.waits_for_any(t, q), was)
    case Con{Some{+l}, +t} 0n:
      absurd({G.waits_for_any(G.set_lane(Some{l} <> t, 0n, w, c), q) == True{} : Bool}, some_ne_none(G.Lane, l, empty))
    case Con{None{}, +t} 1n+p:
      waits_after_set_empty(t, p, w, c, q, empty, was)
    case Con{Some{G.Lane{+hw, _}}, +t} 1n+p:
      waits_clear.keep(Nat.is_eq(hw, q), G.waits_for_any(t, q), G.waits_for_any(G.set_lane(t, p, w, c), q), was, h2 => waits_after_set_empty(t, p, w, c, q, empty, h2))

def waits_after_place_one.pick(+found: Maybe<&2, G.Edge>, +p: Nat, +ls: List<&2, Maybe<&2, G.Lane>>, +nc: Nat, +q: Nat, +was: {G.waits_for_any(ls, q) == True{} : Bool}) -> {G.waits_for_any(G.OneParent.lanes(G.place_one.pick(found, p, ls, nc)), q) == True{} : Bool}:
  match found:
    case Some{G.Edge{_, _}}:
      was
    case None{}:
      waits_after_set_empty(ls, G.free_column(ls), p, nc, q, lane_at_free(ls), was)

def waits_after_place_other(+ps: List<&2, Nat>, +ls: List<&2, Maybe<&2, G.Lane>>, +nc: Nat, +q: Nat, +was: {G.waits_for_any(ls, q) == True{} : Bool}) -> {G.waits_for_any(G.TailRes.lanes(G.place_other(ps, ls, nc)), q) == True{} : Bool}:
  match ps:
    case Nil{}:
      was
    case Con{+p, +pt}:
      +step = G.place_one(p, ls, nc)
      +w1 = waits_after_place_one.pick(G.find_waiting(ls, p), p, ls, nc, q, was)
      waits_after_place_other(pt, G.OneParent.lanes(step), G.OneParent.nc(step), q, w1)

def waits_after_trim.put(+rt: List<&2, Maybe<&2, G.Lane>>, +h: Maybe<&2, G.Lane>, +q: Nat, +was: {G.waits_for_any(h <> [], q) == True{} : Bool}) -> {G.waits_for_any(G.trim_right.put(G.Lane, rt, h), q) == True{} : Bool}:
  match rt:
    case Nil{}:
      match h:
        case None{}:
          absurd({False{} == True{} : Bool}, false_ne_true(was))
        case Some{G.Lane{_, _}}:
          was
    case Con{+rh, +rtt}:
      match h:
        case None{}:
          absurd({G.waits_for_any(rh <> rtt, q) == True{} : Bool}, false_ne_true(was))
        case Some{G.Lane{+hw, _}}:
          or_l_true(Nat.is_eq(hw, q), G.waits_for_any(rh <> rtt, q), Equal.trans(Bool, Nat.is_eq(hw, q), Bool.or(Nat.is_eq(hw, q), False{}), True{}, Equal.sym(Bool, Bool.or(Nat.is_eq(hw, q), False{}), Nat.is_eq(hw, q), or_false_unit(Nat.is_eq(hw, q))), was))

def waits_after_trim.put_r(+rt: List<&2, Maybe<&2, G.Lane>>, +h: Maybe<&2, G.Lane>, +q: Nat, +hr: {G.waits_for_any(rt, q) == True{} : Bool}) -> {G.waits_for_any(G.trim_right.put(G.Lane, rt, h), q) == True{} : Bool}:
  match rt:
    case Nil{}:
      absurd({G.waits_for_any(G.trim_right.put(G.Lane, [], h), q) == True{} : Bool}, false_ne_true(hr))
    case Con{+rh, +rtt}:
      match h:
        case None{}:
          hr
        case Some{G.Lane{+hw, _}}:
          or_r_true(Nat.is_eq(hw, q), G.waits_for_any(rh <> rtt, q), hr)

def waits_after_trim.cons(+b: Bool, +rt: List<&2, Maybe<&2, G.Lane>>, +hw: Nat, +hc: Nat, +t: List<&2, Maybe<&2, G.Lane>>, +q: Nat, +heq: {Nat.is_eq(hw, q) == b : Bool}, +was: {Bool.or(b, G.waits_for_any(t, q)) == True{} : Bool}, ih_fn: {G.waits_for_any(t, q) == True{} : Bool} -> {G.waits_for_any(rt, q) == True{} : Bool}) -> {G.waits_for_any(G.trim_right.put(G.Lane, rt, Some{G.Lane{hw, hc}}), q) == True{} : Bool}:
  match b:
    case True{}:
      +hw_true = Equal.trans(Bool, Bool.or(Nat.is_eq(hw, q), False{}), Nat.is_eq(hw, q), True{}, or_false_unit(Nat.is_eq(hw, q)), heq)
      waits_after_trim.put(rt, Some{G.Lane{hw, hc}}, q, hw_true)
    case False{}:
      waits_after_trim.put_r(rt, Some{G.Lane{hw, hc}}, q, ih_fn(was))

def waits_after_trim(+ls: List<&2, Maybe<&2, G.Lane>>, +q: Nat, +was: {G.waits_for_any(ls, q) == True{} : Bool}) -> {G.waits_for_any(G.trim_right(G.Lane, ls), q) == True{} : Bool}:
  match ls:
    case Nil{}:
      absurd({False{} == True{} : Bool}, false_ne_true(was))
    case Con{+h, +t}:
      match h:
        case None{}:
          waits_after_trim.put_r(G.trim_right(G.Lane, t), None{}, q, waits_after_trim(t, q, was))
        case Some{G.Lane{+hw, +hc}}:
          waits_after_trim.cons(Nat.is_eq(hw, q), G.trim_right(G.Lane, t), hw, hc, t, q, {==}, was, h2 => waits_after_trim(t, q, h2))

def g1_parents(
  +col: Nat,
  +color: Nat,
  +tr: Bool,
  +ins: List<&2, G.Edge>,
  +ps: List<&2, Nat>,
  +ls: List<&2, Maybe<&2, G.Lane>>,
  +nc: Nat,
  +q: Nat,
  +empty: {G.lane_at(ls, col) == None{} : Maybe<&2, G.Lane>},
  +was: {G.waits_for_any(ls, q) == True{} : Bool}
) -> {G.waits_for_any(G.State.lanes(G.StepOut.state(G.place_parents(col, color, tr, ins, ps, ls, nc))), q) == True{} : Bool}:
  match ps:
    case Nil{}:
      waits_after_trim(ls, q, was)
    case Con{+first, +rest}:
      +w1 = waits_after_set_empty(ls, col, first, color, q, empty, was)
      +w2 = waits_after_place_other(rest, G.set_lane(ls, col, first, color), nc, q, w1)
      waits_after_trim(G.TailRes.lanes(G.place_other(rest, G.set_lane(ls, col, first, color), nc)), q, w2)

def g1_with_arr(
  +arr: List<&2, G.Edge>,
  +ls: List<&2, Maybe<&2, G.Lane>>,
  +nc: Nat,
  +c: G.Commit,
  +q: Nat,
  +neq: {Nat.is_eq(q, G.Commit.id(c)) == False{} : Bool},
  +was: {G.waits_for_any(ls, q) == True{} : Bool},
  +ha: {head_arriving_ok(arr, ls, G.Commit.id(c)) == True{} : Bool}
) -> {G.waits_for_any(G.State.lanes(G.StepOut.state(G.place_with_arriving(arr, ls, nc, c))), q) == True{} : Bool}:
  match arr:
    case Nil{}:
      +w0 = waits_after_clear(ls, G.Commit.id(c), q, neq, was)
      +e0 = lane_at_clear_none(ls, G.free_column(ls), G.Commit.id(c), Equal.trans(Bool, Laws.lane_ok_for(G.lane_at(ls, G.free_column(ls)), G.Commit.id(c)), Laws.lane_ok_for(None{}, G.Commit.id(c)), True{}, Equal.cong(Maybe<&2, G.Lane>, Bool, m => Laws.lane_ok_for(m, G.Commit.id(c)), G.lane_at(ls, G.free_column(ls)), None{}, lane_at_free(ls)), {==}))
      g1_parents(G.free_column(ls), nc, G.Commit.truncated(c), [], G.eff_parents(c), G.clear_arriving(ls, G.Commit.id(c)), G.next_color_step(nc), q, e0, w0)
    case Con{G.Edge{+col, +color}, +rest}:
      +w0 = waits_after_clear(ls, G.Commit.id(c), q, neq, was)
      +e0 = lane_at_clear_none(ls, col, G.Commit.id(c), ha)
      g1_parents(col, color, G.Commit.truncated(c), {G.Edge{col, color} <> rest : List<&2, G.Edge>}, G.eff_parents(c), G.clear_arriving(ls, G.Commit.id(c)), nc, q, e0, w0)

# E-G1 proof
def Laws.place_preserves_waiting_parents(st, c, q, neq, was):
  match st:
    case G.State{+ls, +nc}:
      g1_with_arr(G.find_arriving(ls, G.Commit.id(c)), ls, nc, c, q, neq, was, find_arriving_head_ok(ls, G.Commit.id(c)))

# ---- E-G2 lemmas & proof (place_waits_for_all_parents)

def waits_at_set_lane(+ls: List<&2, Maybe<&2, G.Lane>>, +col: Nat, +w: Nat, +c: Nat) -> {G.waits_for_any(G.set_lane(ls, col, w, c), w) == True{} : Bool}:
  match ls col:
    case Nil{} 0n:
      or_l_true(Nat.is_eq(w, w), False{}, nat_eq_refl(w))
    case Nil{} 1n+p:
      waits_at_set_lane([], p, w, c)
    case Con{_, +t} 0n:
      or_l_true(Nat.is_eq(w, w), G.waits_for_any(t, w), nat_eq_refl(w))
    case Con{None{}, +t} 1n+p:
      waits_at_set_lane(t, p, w, c)
    case Con{Some{G.Lane{+hw, _}}, +t} 1n+p:
      or_r_true(Nat.is_eq(hw, w), G.waits_for_any(G.set_lane(t, p, w, c), w), waits_at_set_lane(t, p, w, c))

def shift_medge(m: Maybe<&2, G.Edge>) -> Maybe<&2, G.Edge>:
  match m:
    case None{}:
      None{}
    case Some{G.Edge{col, color}}:
      Some{G.Edge{1n+col, color}}

def find_waiting_shift.pick(+hit: Bool, +k: Nat, +c: Nat, +rest: Maybe<&2, G.Edge>) -> {G.find_waiting.pick(hit, 1n+k, c, shift_medge(rest)) == shift_medge(G.find_waiting.pick(hit, k, c, rest)) : Maybe<&2, G.Edge>}:
  match hit:
    case True{}:
      {==}
    case False{}:
      {==}

def find_waiting_shift(+ls: List<&2, Maybe<&2, G.Lane>>, +p: Nat, +k: Nat) -> {G.find_waiting.go(ls, p, 1n+k) == shift_medge(G.find_waiting.go(ls, p, k)) : Maybe<&2, G.Edge>}:
  match ls:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      match h:
        case None{}:
          find_waiting_shift(t, p, 1n+k)
        case Some{G.Lane{+w, +c}}:
          +ih = Equal.sym(Maybe<&2, G.Edge>, G.find_waiting.go(t, p, 2n+k), shift_medge(G.find_waiting.go(t, p, 1n+k)), find_waiting_shift(t, p, 1n+k))
          %ih : {G.find_waiting.pick(Nat.is_eq(w, p), 1n+k, c, _) == shift_medge(G.find_waiting.pick(Nat.is_eq(w, p), k, c, G.find_waiting.go(t, p, 1n+k))) : Maybe<&2, G.Edge>}
          find_waiting_shift.pick(Nat.is_eq(w, p), k, c, G.find_waiting.go(t, p, 1n+k))

def find_waiting_waits.pick(+hit: Bool, +w: Nat, +c: Nat, +k: Nat, +p: Nat, +t: List<&2, Maybe<&2, G.Lane>>, +e: G.Edge, +heq: {Nat.is_eq(w, p) == hit : Bool}, +hf: {G.find_waiting.pick(hit, k, c, G.find_waiting.go(t, p, 1n+k)) == Some{e} : Maybe<&2, G.Edge>}, ih_fn: {G.find_waiting.go(t, p, 1n+k) == Some{e} : Maybe<&2, G.Edge>} -> {G.waits_for_any(t, p) == True{} : Bool}) -> {Bool.or(Nat.is_eq(w, p), G.waits_for_any(t, p)) == True{} : Bool}:
  match hit:
    case True{}:
      or_l_true(Nat.is_eq(w, p), G.waits_for_any(t, p), heq)
    case False{}:
      or_r_true(Nat.is_eq(w, p), G.waits_for_any(t, p), ih_fn(hf))

def find_waiting_waits(+ls: List<&2, Maybe<&2, G.Lane>>, +p: Nat, +k: Nat, +e: G.Edge, +hf: {G.find_waiting.go(ls, p, k) == Some{e} : Maybe<&2, G.Edge>}) -> {G.waits_for_any(ls, p) == True{} : Bool}:
  match ls:
    case Nil{}:
      absurd({False{} == True{} : Bool}, some_ne_none(G.Edge, e, Equal.sym(Maybe<&2, G.Edge>, None{}, Some{e}, hf)))
    case Con{+h, +t}:
      match h:
        case None{}:
          find_waiting_waits(t, p, 1n+k, e, hf)
        case Some{G.Lane{+w, +c}}:
          find_waiting_waits.pick(Nat.is_eq(w, p), w, c, k, p, t, e, {==}, hf, h2 => find_waiting_waits(t, p, 1n+k, e, h2))

def place_one_waits_for_p.pick(+found: Maybe<&2, G.Edge>, +p: Nat, +ls: List<&2, Maybe<&2, G.Lane>>, +nc: Nat, +hf: {G.find_waiting(ls, p) == found : Maybe<&2, G.Edge>}) -> {G.waits_for_any(G.OneParent.lanes(G.place_one.pick(found, p, ls, nc)), p) == True{} : Bool}:
  match found:
    case Some{G.Edge{+tc, +tcol}}:
      find_waiting_waits(ls, p, 0n, G.Edge{tc, tcol}, hf)
    case None{}:
      waits_at_set_lane(ls, G.free_column(ls), p, nc)

def place_other_all_waited(+ps: List<&2, Nat>, +ls: List<&2, Maybe<&2, G.Lane>>, +nc: Nat) -> {G.all_waited(ps, G.TailRes.lanes(G.place_other(ps, ls, nc))) == True{} : Bool}:
  match ps:
    case Nil{}:
      {==}
    case Con{+p, +pt}:
      +step = G.place_one(p, ls, nc)
      +wp = place_one_waits_for_p.pick(G.find_waiting(ls, p), p, ls, nc, {==})
      +wp2 = waits_after_place_other(pt, G.OneParent.lanes(step), G.OneParent.nc(step), p, wp)
      +wpt = place_other_all_waited(pt, G.OneParent.lanes(step), G.OneParent.nc(step))
      and_intro(G.waits_for_any(G.TailRes.lanes(G.place_other(pt, G.OneParent.lanes(step), G.OneParent.nc(step))), p), G.all_waited(pt, G.TailRes.lanes(G.place_other(pt, G.OneParent.lanes(step), G.OneParent.nc(step)))), wp2, wpt)

def all_waited_trim(+ps: List<&2, Nat>, +ls: List<&2, Maybe<&2, G.Lane>>, +h: {G.all_waited(ps, ls) == True{} : Bool}) -> {G.all_waited(ps, G.trim_right(G.Lane, ls)) == True{} : Bool}:
  match ps:
    case Nil{}:
      {==}
    case Con{+p, +pt}:
      +hp = and_l(G.waits_for_any(ls, p), G.all_waited(pt, ls), h)
      +hpt = and_r(G.waits_for_any(ls, p), G.all_waited(pt, ls), h)
      and_intro(G.waits_for_any(G.trim_right(G.Lane, ls), p), G.all_waited(pt, G.trim_right(G.Lane, ls)), waits_after_trim(ls, p, hp), all_waited_trim(pt, ls, hpt))

def g2_parents(+col: Nat, +color: Nat, +tr: Bool, +ins: List<&2, G.Edge>, +ps: List<&2, Nat>, +ls: List<&2, Maybe<&2, G.Lane>>, +nc: Nat) -> {G.all_waited(ps, G.State.lanes(G.StepOut.state(G.place_parents(col, color, tr, ins, ps, ls, nc)))) == True{} : Bool}:
  match ps:
    case Nil{}:
      {==}
    case Con{+first, +rest}:
      +ls3 = G.set_lane(ls, col, first, color)
      +ls4 = G.TailRes.lanes(G.place_other(rest, ls3, nc))
      +wf = waits_after_place_other(rest, ls3, nc, first, waits_at_set_lane(ls, col, first, color))
      +wr = place_other_all_waited(rest, ls3, nc)
      all_waited_trim(first <> rest, ls4, and_intro(G.waits_for_any(ls4, first), G.all_waited(rest, ls4), wf, wr))

def g2_with_arr(+arr: List<&2, G.Edge>, +ls: List<&2, Maybe<&2, G.Lane>>, +nc: Nat, +c: G.Commit) -> {G.all_waited(G.eff_parents(c), G.State.lanes(G.StepOut.state(G.place_with_arriving(arr, ls, nc, c)))) == True{} : Bool}:
  match arr:
    case Nil{}:
      g2_parents(G.free_column(ls), nc, G.Commit.truncated(c), [], G.eff_parents(c), G.clear_arriving(ls, G.Commit.id(c)), G.next_color_step(nc))
    case Con{G.Edge{+col, +color}, +rest}:
      g2_parents(col, color, G.Commit.truncated(c), {G.Edge{col, color} <> rest : List<&2, G.Edge>}, G.eff_parents(c), G.clear_arriving(ls, G.Commit.id(c)), nc)

# E-G2 proof
def Laws.place_waits_for_all_parents(st, c):
  match st:
    case G.State{+ls, +nc}:
      g2_with_arr(G.find_arriving(ls, G.Commit.id(c)), ls, nc, c)

# ---- E-G3b lemmas & proof (place_clears_placed_commit_acyclic)

def clear_arriving_clears.pick(+hit: Bool, +w: Nat, +c: Nat, +id: Nat, +t: List<&2, Maybe<&2, G.Lane>>, +heq: {Nat.is_eq(w, id) == hit : Bool}, +ih: {G.waits_for_any(G.clear_arriving(t, id), id) == False{} : Bool}) -> {G.waits_for_any(G.clear_arriving.pick(hit, G.Lane{w, c}) <> G.clear_arriving(t, id), id) == False{} : Bool}:
  match hit:
    case True{}:
      ih
    case False{}:
      +se = Equal.sym(Bool, Nat.is_eq(w, id), False{}, heq)
      %se : {Bool.or(_, G.waits_for_any(G.clear_arriving(t, id), id)) == False{} : Bool}
      ih

def clear_arriving_clears(+ls: List<&2, Maybe<&2, G.Lane>>, +id: Nat) -> {G.waits_for_any(G.clear_arriving(ls, id), id) == False{} : Bool}:
  match ls:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      match h:
        case None{}:
          clear_arriving_clears(t, id)
        case Some{G.Lane{+w, +c}}:
          clear_arriving_clears.pick(Nat.is_eq(w, id), w, c, id, t, {==}, clear_arriving_clears(t, id))

def set_lane_preserves_absent(+ls: List<&2, Maybe<&2, G.Lane>>, +col: Nat, +w: Nat, +c: Nat, +id: Nat, +neq: {Nat.is_eq(w, id) == False{} : Bool}, +abs: {G.waits_for_any(ls, id) == False{} : Bool}) -> {G.waits_for_any(G.set_lane(ls, col, w, c), id) == False{} : Bool}:
  match ls col:
    case Nil{} 0n:
      +sn = Equal.sym(Bool, Nat.is_eq(w, id), False{}, neq)
      %sn : {Bool.or(_, False{}) == False{} : Bool}
      {==}
    case Nil{} 1n+p:
      set_lane_preserves_absent([], p, w, c, id, neq, {==})
    case Con{None{}, +t} 0n:
      +sn = Equal.sym(Bool, Nat.is_eq(w, id), False{}, neq)
      %sn : {Bool.or(_, G.waits_for_any(t, id)) == False{} : Bool}
      abs
    case Con{Some{G.Lane{+hw, _}}, +t} 0n:
      +sn = Equal.sym(Bool, Nat.is_eq(w, id), False{}, neq)
      %sn : {Bool.or(_, G.waits_for_any(t, id)) == False{} : Bool}
      or_false_r(Nat.is_eq(hw, id), G.waits_for_any(t, id), abs)
    case Con{None{}, +t} 1n+p:
      set_lane_preserves_absent(t, p, w, c, id, neq, abs)
    case Con{Some{G.Lane{+hw, _}}, +t} 1n+p:
      +h1 = Equal.sym(Bool, Nat.is_eq(hw, id), False{}, or_false_l(Nat.is_eq(hw, id), G.waits_for_any(t, id), abs))
      +h2 = or_false_r(Nat.is_eq(hw, id), G.waits_for_any(t, id), abs)
      %h1 : {Bool.or(_, G.waits_for_any(G.set_lane(t, p, w, c), id)) == False{} : Bool}
      set_lane_preserves_absent(t, p, w, c, id, neq, h2)

def place_one_preserves_absent.pick(+found: Maybe<&2, G.Edge>, +p: Nat, +ls: List<&2, Maybe<&2, G.Lane>>, +nc: Nat, +id: Nat, +neq: {Nat.is_eq(p, id) == False{} : Bool}, +abs: {G.waits_for_any(ls, id) == False{} : Bool}) -> {G.waits_for_any(G.OneParent.lanes(G.place_one.pick(found, p, ls, nc)), id) == False{} : Bool}:
  match found:
    case Some{G.Edge{_, _}}:
      abs
    case None{}:
      set_lane_preserves_absent(ls, G.free_column(ls), p, nc, id, neq, abs)

def place_other_preserves_absent(+ps: List<&2, Nat>, +ls: List<&2, Maybe<&2, G.Lane>>, +nc: Nat, +id: Nat, +not_in: {G.nat_in(ps, id) == False{} : Bool}, +abs: {G.waits_for_any(ls, id) == False{} : Bool}) -> {G.waits_for_any(G.TailRes.lanes(G.place_other(ps, ls, nc)), id) == False{} : Bool}:
  match ps:
    case Nil{}:
      abs
    case Con{+p, +pt}:
      +hp = or_false_l(Nat.is_eq(p, id), G.nat_in(pt, id), not_in)
      +hpt = or_false_r(Nat.is_eq(p, id), G.nat_in(pt, id), not_in)
      +step = G.place_one(p, ls, nc)
      +a1 = place_one_preserves_absent.pick(G.find_waiting(ls, p), p, ls, nc, id, hp, abs)
      place_other_preserves_absent(pt, G.OneParent.lanes(step), G.OneParent.nc(step), id, hpt, a1)

def trim_preserves_absent.put(+rt: List<&2, Maybe<&2, G.Lane>>, +h: Maybe<&2, G.Lane>, +id: Nat, +hh: {G.waits_for_any(h <> [], id) == False{} : Bool}, +hr: {G.waits_for_any(rt, id) == False{} : Bool}) -> {G.waits_for_any(G.trim_right.put(G.Lane, rt, h), id) == False{} : Bool}:
  match rt:
    case Nil{}:
      match h:
        case None{}:
          {==}
        case Some{G.Lane{_, _}}:
          hh
    case Con{+rh, +rtt}:
      match h:
        case None{}:
          hr
        case Some{G.Lane{+hw, _}}:
          +h1 = Equal.sym(Bool, Nat.is_eq(hw, id), False{}, or_false_l(Nat.is_eq(hw, id), False{}, hh))
          %h1 : {Bool.or(_, G.waits_for_any(rh <> rtt, id)) == False{} : Bool}
          hr

def trim_preserves_absent(+ls: List<&2, Maybe<&2, G.Lane>>, +id: Nat, +abs: {G.waits_for_any(ls, id) == False{} : Bool}) -> {G.waits_for_any(G.trim_right(G.Lane, ls), id) == False{} : Bool}:
  match ls:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      match h:
        case None{}:
          trim_preserves_absent.put(G.trim_right(G.Lane, t), None{}, id, {==}, trim_preserves_absent(t, id, abs))
        case Some{G.Lane{+hw, +hc}}:
          +h1 = or_false_l(Nat.is_eq(hw, id), G.waits_for_any(t, id), abs)
          +h2 = or_false_r(Nat.is_eq(hw, id), G.waits_for_any(t, id), abs)
          +hh = Equal.trans(Bool, Bool.or(Nat.is_eq(hw, id), False{}), Nat.is_eq(hw, id), False{}, or_false_unit(Nat.is_eq(hw, id)), h1)
          trim_preserves_absent.put(G.trim_right(G.Lane, t), Some{G.Lane{hw, hc}}, id, hh, trim_preserves_absent(t, id, h2))

def g3b_parents(+col: Nat, +color: Nat, +tr: Bool, +ins: List<&2, G.Edge>, +ps: List<&2, Nat>, +ls: List<&2, Maybe<&2, G.Lane>>, +nc: Nat, +id: Nat, +acyc: {G.nat_in(ps, id) == False{} : Bool}, +abs: {G.waits_for_any(ls, id) == False{} : Bool}) -> {G.waits_for_any(G.State.lanes(G.StepOut.state(G.place_parents(col, color, tr, ins, ps, ls, nc))), id) == False{} : Bool}:
  match ps:
    case Nil{}:
      trim_preserves_absent(ls, id, abs)
    case Con{+first, +rest}:
      +hf = or_false_l(Nat.is_eq(first, id), G.nat_in(rest, id), acyc)
      +hr = or_false_r(Nat.is_eq(first, id), G.nat_in(rest, id), acyc)
      +ls3 = G.set_lane(ls, col, first, color)
      +a3 = set_lane_preserves_absent(ls, col, first, color, id, hf, abs)
      +a4 = place_other_preserves_absent(rest, ls3, nc, id, hr, a3)
      trim_preserves_absent(G.TailRes.lanes(G.place_other(rest, ls3, nc)), id, a4)

def g3b_with_arr(+arr: List<&2, G.Edge>, +ls: List<&2, Maybe<&2, G.Lane>>, +nc: Nat, +c: G.Commit, +acyc: {G.nat_in(G.eff_parents(c), G.Commit.id(c)) == False{} : Bool}) -> {G.waits_for_any(G.State.lanes(G.StepOut.state(G.place_with_arriving(arr, ls, nc, c))), G.Commit.id(c)) == False{} : Bool}:
  match arr:
    case Nil{}:
      g3b_parents(G.free_column(ls), nc, G.Commit.truncated(c), [], G.eff_parents(c), G.clear_arriving(ls, G.Commit.id(c)), G.next_color_step(nc), G.Commit.id(c), acyc, clear_arriving_clears(ls, G.Commit.id(c)))
    case Con{G.Edge{+col, +color}, +rest}:
      g3b_parents(col, color, G.Commit.truncated(c), {G.Edge{col, color} <> rest : List<&2, G.Edge>}, G.eff_parents(c), G.clear_arriving(ls, G.Commit.id(c)), nc, G.Commit.id(c), acyc, clear_arriving_clears(ls, G.Commit.id(c)))

# E-G3b proof
def Laws.place_clears_placed_commit_acyclic(st, c, acyc):
  match st:
    case G.State{+ls, +nc}:
      g3b_with_arr(G.find_arriving(ls, G.Commit.id(c)), ls, nc, c, acyc)

# ---- E-G6 lemmas & proof (place_apply_checkpoint_equiv)

def lane_color_opt(m: Maybe<&2, G.Lane>) -> Maybe<&2, Nat>:
  match m:
    case None{}:
      None{}
    case Some{G.Lane{_, c}}:
      Some{c}

def open_colors_trim.put(+rt: List<&2, Maybe<&2, G.Lane>>, +h: Maybe<&2, G.Lane>) -> {G.open_colors(G.trim_right.put(G.Lane, rt, h)) == G.trim_right.put(Nat, G.open_colors(rt), lane_color_opt(h)) : List<&2, Maybe<&2, Nat>>}:
  match rt h:
    case Nil{} None{}:
      {==}
    case Nil{} Some{G.Lane{_, _}}:
      {==}
    case Con{None{}, _} None{}:
      {==}
    case Con{None{}, _} Some{G.Lane{_, _}}:
      {==}
    case Con{Some{G.Lane{_, _}}, _} None{}:
      {==}
    case Con{Some{G.Lane{_, _}}, _} Some{G.Lane{_, _}}:
      {==}

def open_colors_trim(+ls: List<&2, Maybe<&2, G.Lane>>) -> {G.open_colors(G.trim_right(G.Lane, ls)) == G.trim_right(Nat, G.open_colors(ls)) : List<&2, Maybe<&2, Nat>>}:
  match ls:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      match h:
        case None{}:
          +p1 = Equal.sym(List<&2, Maybe<&2, Nat>>, G.open_colors(G.trim_right.put(G.Lane, G.trim_right(G.Lane, t), None{})), G.trim_right.put(Nat, G.open_colors(G.trim_right(G.Lane, t)), None{}), open_colors_trim.put(G.trim_right(G.Lane, t), None{}))
          +ih = open_colors_trim(t)
          %p1 : {_ == G.trim_right.put(Nat, G.trim_right(Nat, G.open_colors(t)), None{}) : List<&2, Maybe<&2, Nat>>}
          %ih : {G.trim_right.put(Nat, G.open_colors(G.trim_right(G.Lane, t)), None{}) == G.trim_right.put(Nat, _, None{}) : List<&2, Maybe<&2, Nat>>}
          {==}
        case Some{G.Lane{+w, +c}}:
          +p1 = Equal.sym(List<&2, Maybe<&2, Nat>>, G.open_colors(G.trim_right.put(G.Lane, G.trim_right(G.Lane, t), Some{G.Lane{w, c}})), G.trim_right.put(Nat, G.open_colors(G.trim_right(G.Lane, t)), Some{c}), open_colors_trim.put(G.trim_right(G.Lane, t), Some{G.Lane{w, c}}))
          +ih = open_colors_trim(t)
          %p1 : {_ == G.trim_right.put(Nat, G.trim_right(Nat, G.open_colors(t)), Some{c}) : List<&2, Maybe<&2, Nat>>}
          %ih : {G.trim_right.put(Nat, G.open_colors(G.trim_right(G.Lane, t)), Some{c}) == G.trim_right.put(Nat, _, Some{c}) : List<&2, Maybe<&2, Nat>>}
          {==}

def open_colors_set(+ls: List<&2, Maybe<&2, G.Lane>>, +col: Nat, +w: Nat, +c: Nat) -> {G.open_colors(G.set_lane(ls, col, w, c)) == G.set_color(G.open_colors(ls), col, c) : List<&2, Maybe<&2, Nat>>}:
  match ls col:
    case Nil{} 0n:
      {==}
    case Nil{} 1n+p:
      +ih = open_colors_set([], p, w, c)
      %ih : {None{} <> G.open_colors(G.set_lane([], p, w, c)) == None{} <> _ : List<&2, Maybe<&2, Nat>>}
      {==}
    case Con{None{}, _} 0n:
      {==}
    case Con{Some{G.Lane{_, _}}, _} 0n:
      {==}
    case Con{None{}, +t} 1n+p:
      +ih = open_colors_set(t, p, w, c)
      %ih : {None{} <> G.open_colors(G.set_lane(t, p, w, c)) == None{} <> _ : List<&2, Maybe<&2, Nat>>}
      {==}
    case Con{Some{G.Lane{_, +hc}}, +t} 1n+p:
      +ih = open_colors_set(t, p, w, c)
      %ih : {Some{hc} <> G.open_colors(G.set_lane(t, p, w, c)) == Some{hc} <> _ : List<&2, Maybe<&2, Nat>>}
      {==}

def apply_ins_shift(+es: List<&2, G.Edge>, +h: Maybe<&2, Nat>, +cs: List<&2, Maybe<&2, Nat>>) -> {G.apply_ins(shift_edges(es), h <> cs) == h <> G.apply_ins(es, cs) : List<&2, Maybe<&2, Nat>>}:
  match es:
    case Nil{}:
      {==}
    case Con{G.Edge{+col, _}, +t}:
      apply_ins_shift(t, h, G.clear_color(cs, col))

def apply_ins_pick(+hit: Bool, +w: Nat, +c: Nat, +es: List<&2, G.Edge>, +t: List<&2, Maybe<&2, G.Lane>>, +id: Nat, +ih: {G.apply_ins(es, G.open_colors(t)) == G.open_colors(G.clear_arriving(t, id)) : List<&2, Maybe<&2, Nat>>}) -> {G.apply_ins(G.find_arriving.pick(hit, 0n, c, shift_edges(es)), Some{c} <> G.open_colors(t)) == G.open_colors(G.clear_arriving.pick(hit, G.Lane{w, c}) <> G.clear_arriving(t, id)) : List<&2, Maybe<&2, Nat>>}:
  match hit:
    case True{}:
      +s1 = Equal.sym(List<&2, Maybe<&2, Nat>>, G.apply_ins(shift_edges(es), None{} <> G.open_colors(t)), None{} <> G.apply_ins(es, G.open_colors(t)), apply_ins_shift(es, None{}, G.open_colors(t)))
      %s1 : {_ == None{} <> G.open_colors(G.clear_arriving(t, id)) : List<&2, Maybe<&2, Nat>>}
      %ih : {None{} <> G.apply_ins(es, G.open_colors(t)) == None{} <> _ : List<&2, Maybe<&2, Nat>>}
      {==}
    case False{}:
      +s1 = Equal.sym(List<&2, Maybe<&2, Nat>>, G.apply_ins(shift_edges(es), Some{c} <> G.open_colors(t)), Some{c} <> G.apply_ins(es, G.open_colors(t)), apply_ins_shift(es, Some{c}, G.open_colors(t)))
      %s1 : {_ == Some{c} <> G.open_colors(G.clear_arriving(t, id)) : List<&2, Maybe<&2, Nat>>}
      %ih : {Some{c} <> G.apply_ins(es, G.open_colors(t)) == Some{c} <> _ : List<&2, Maybe<&2, Nat>>}
      {==}

def apply_ins_find_arriving(+ls: List<&2, Maybe<&2, G.Lane>>, +id: Nat) -> {G.apply_ins(G.find_arriving(ls, id), G.open_colors(ls)) == G.open_colors(G.clear_arriving(ls, id)) : List<&2, Maybe<&2, Nat>>}:
  match ls:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      match h:
        case None{}:
          +sh = Equal.sym(List<&2, G.Edge>, G.find_arriving.go(t, id, 1n), shift_edges(G.find_arriving(t, id)), find_arriving_shift(t, id, 0n))
          %sh : {G.apply_ins(_, None{} <> G.open_colors(t)) == None{} <> G.open_colors(G.clear_arriving(t, id)) : List<&2, Maybe<&2, Nat>>}
          +s1 = Equal.sym(List<&2, Maybe<&2, Nat>>, G.apply_ins(shift_edges(G.find_arriving(t, id)), None{} <> G.open_colors(t)), None{} <> G.apply_ins(G.find_arriving(t, id), G.open_colors(t)), apply_ins_shift(G.find_arriving(t, id), None{}, G.open_colors(t)))
          %s1 : {_ == None{} <> G.open_colors(G.clear_arriving(t, id)) : List<&2, Maybe<&2, Nat>>}
          +ih = apply_ins_find_arriving(t, id)
          %ih : {None{} <> G.apply_ins(G.find_arriving(t, id), G.open_colors(t)) == None{} <> _ : List<&2, Maybe<&2, Nat>>}
          {==}
        case Some{G.Lane{+w, +c}}:
          +sh = Equal.sym(List<&2, G.Edge>, G.find_arriving.go(t, id, 1n), shift_edges(G.find_arriving(t, id)), find_arriving_shift(t, id, 0n))
          %sh : {G.apply_ins(G.find_arriving.pick(Nat.is_eq(w, id), 0n, c, _), Some{c} <> G.open_colors(t)) == G.open_colors(G.clear_arriving.pick(Nat.is_eq(w, id), G.Lane{w, c}) <> G.clear_arriving(t, id)) : List<&2, Maybe<&2, Nat>>}
          apply_ins_pick(Nat.is_eq(w, id), w, c, G.find_arriving(t, id), t, id, apply_ins_find_arriving(t, id))

def set_color_medge(m: Maybe<&2, G.Edge>, cs: List<&2, Maybe<&2, Nat>>) -> List<&2, Maybe<&2, Nat>>:
  match m:
    case None{}:
      cs
    case Some{G.Edge{col, color}}:
      G.set_color(cs, col, color)

def set_color_shift_medge(+m: Maybe<&2, G.Edge>, +h: Maybe<&2, Nat>, +cs: List<&2, Maybe<&2, Nat>>) -> {set_color_medge(shift_medge(m), h <> cs) == h <> set_color_medge(m, cs) : List<&2, Maybe<&2, Nat>>}:
  match m:
    case None{}:
      {==}
    case Some{G.Edge{_, _}}:
      {==}

def find_waiting_set_color.pick(+hit: Bool, +c: Nat, +m: Maybe<&2, G.Edge>, +t: List<&2, Maybe<&2, G.Lane>>, +ih: {set_color_medge(m, G.open_colors(t)) == G.open_colors(t) : List<&2, Maybe<&2, Nat>>}) -> {set_color_medge(G.find_waiting.pick(hit, 0n, c, shift_medge(m)), Some{c} <> G.open_colors(t)) == Some{c} <> G.open_colors(t) : List<&2, Maybe<&2, Nat>>}:
  match hit:
    case True{}:
      {==}
    case False{}:
      +s1 = Equal.sym(List<&2, Maybe<&2, Nat>>, set_color_medge(shift_medge(m), Some{c} <> G.open_colors(t)), Some{c} <> set_color_medge(m, G.open_colors(t)), set_color_shift_medge(m, Some{c}, G.open_colors(t)))
      %s1 : {_ == Some{c} <> G.open_colors(t) : List<&2, Maybe<&2, Nat>>}
      %ih : {Some{c} <> set_color_medge(m, G.open_colors(t)) == Some{c} <> _ : List<&2, Maybe<&2, Nat>>}
      {==}

def find_waiting_set_color(+ls: List<&2, Maybe<&2, G.Lane>>, +p: Nat) -> {set_color_medge(G.find_waiting(ls, p), G.open_colors(ls)) == G.open_colors(ls) : List<&2, Maybe<&2, Nat>>}:
  match ls:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      match h:
        case None{}:
          +sh = Equal.sym(Maybe<&2, G.Edge>, G.find_waiting.go(t, p, 1n), shift_medge(G.find_waiting(t, p)), find_waiting_shift(t, p, 0n))
          %sh : {set_color_medge(_, None{} <> G.open_colors(t)) == None{} <> G.open_colors(t) : List<&2, Maybe<&2, Nat>>}
          +s1 = Equal.sym(List<&2, Maybe<&2, Nat>>, set_color_medge(shift_medge(G.find_waiting(t, p)), None{} <> G.open_colors(t)), None{} <> set_color_medge(G.find_waiting(t, p), G.open_colors(t)), set_color_shift_medge(G.find_waiting(t, p), None{}, G.open_colors(t)))
          %s1 : {_ == None{} <> G.open_colors(t) : List<&2, Maybe<&2, Nat>>}
          +ih = find_waiting_set_color(t, p)
          %ih : {None{} <> set_color_medge(G.find_waiting(t, p), G.open_colors(t)) == None{} <> _ : List<&2, Maybe<&2, Nat>>}
          {==}
        case Some{G.Lane{+w, +c}}:
          +sh = Equal.sym(Maybe<&2, G.Edge>, G.find_waiting.go(t, p, 1n), shift_medge(G.find_waiting(t, p)), find_waiting_shift(t, p, 0n))
          %sh : {set_color_medge(G.find_waiting.pick(Nat.is_eq(w, p), 0n, c, _), Some{c} <> G.open_colors(t)) == Some{c} <> G.open_colors(t) : List<&2, Maybe<&2, Nat>>}
          find_waiting_set_color.pick(Nat.is_eq(w, p), c, G.find_waiting(t, p), t, find_waiting_set_color(t, p))

def apply_one_edge(e: G.Edge, cs: List<&2, Maybe<&2, Nat>>) -> List<&2, Maybe<&2, Nat>>:
  match e:
    case G.Edge{col, color}:
      G.set_color(cs, col, color)

def apply_one_parent.pick(+found: Maybe<&2, G.Edge>, +p: Nat, +ls: List<&2, Maybe<&2, G.Lane>>, +nc: Nat, +hf: {G.find_waiting(ls, p) == found : Maybe<&2, G.Edge>}) -> {apply_one_edge(G.OneParent.edge(G.place_one.pick(found, p, ls, nc)), G.open_colors(ls)) == G.open_colors(G.OneParent.lanes(G.place_one.pick(found, p, ls, nc))) : List<&2, Maybe<&2, Nat>>}:
  match found:
    case Some{G.Edge{+tc, +tcol}}:
      +fw = find_waiting_set_color(ls, p)
      %hf : {set_color_medge(_, G.open_colors(ls)) == G.open_colors(ls) : List<&2, Maybe<&2, Nat>>}
      fw
    case None{}:
      Equal.sym(List<&2, Maybe<&2, Nat>>, G.open_colors(G.set_lane(ls, G.free_column(ls), p, nc)), G.set_color(G.open_colors(ls), G.free_column(ls), nc), open_colors_set(ls, G.free_column(ls), p, nc))

def apply_outs_cons_eq(+e: G.Edge, +es: List<&2, G.Edge>, +cs: List<&2, Maybe<&2, Nat>>) -> {G.apply_outs(e <> es, cs) == G.apply_outs(es, apply_one_edge(e, cs)) : List<&2, Maybe<&2, Nat>>}:
  match e:
    case G.Edge{_, _}:
      {==}

def apply_outs_place_other2(+ps: List<&2, Nat>, +ls: List<&2, Maybe<&2, G.Lane>>, +nc: Nat) -> {G.apply_outs(G.TailRes.outs(G.place_other(ps, ls, nc)), G.open_colors(ls)) == G.open_colors(G.TailRes.lanes(G.place_other(ps, ls, nc))) : List<&2, Maybe<&2, Nat>>}:
  match ps:
    case Nil{}:
      {==}
    case Con{+p, +pt}:
      +step = G.place_one(p, ls, nc)
      +ls1 = G.OneParent.lanes(step)
      +nc1 = G.OneParent.nc(step)
      +e1 = apply_one_parent.pick(G.find_waiting(ls, p), p, ls, nc, {==})
      +rest_outs = G.TailRes.outs(G.place_other(pt, ls1, nc1))
      +ec = apply_outs_cons_eq(G.OneParent.edge(step), rest_outs, G.open_colors(ls))
      +ih = apply_outs_place_other2(pt, ls1, nc1)
      Equal.trans(List<&2, Maybe<&2, Nat>>, G.apply_outs(G.OneParent.edge(step) <> rest_outs, G.open_colors(ls)), G.apply_outs(rest_outs, apply_one_edge(G.OneParent.edge(step), G.open_colors(ls))), G.open_colors(G.TailRes.lanes(G.place_other(pt, ls1, nc1))), ec, Equal.trans(List<&2, Maybe<&2, Nat>>, G.apply_outs(rest_outs, apply_one_edge(G.OneParent.edge(step), G.open_colors(ls))), G.apply_outs(rest_outs, G.open_colors(ls1)), G.open_colors(G.TailRes.lanes(G.place_other(pt, ls1, nc1))), Equal.cong(List<&2, Maybe<&2, Nat>>, List<&2, Maybe<&2, Nat>>, z => G.apply_outs(rest_outs, z), apply_one_edge(G.OneParent.edge(step), G.open_colors(ls)), G.open_colors(ls1), e1), ih))

def g6_parents(
  +col: Nat,
  +color: Nat,
  +tr: Bool,
  +ins: List<&2, G.Edge>,
  +ps: List<&2, Nat>,
  +ls: List<&2, Maybe<&2, G.Lane>>,
  +ls_cleared: List<&2, Maybe<&2, G.Lane>>,
  +nc: Nat,
  +hins: {G.apply_ins(ins, G.open_colors(ls)) == G.open_colors(ls_cleared) : List<&2, Maybe<&2, Nat>>}
) -> {G.apply_row(G.open_colors(ls), G.StepOut.row(G.place_parents(col, color, tr, ins, ps, ls_cleared, nc))) == G.open_colors(G.State.lanes(G.StepOut.state(G.place_parents(col, color, tr, ins, ps, ls_cleared, nc)))) : List<&2, Maybe<&2, Nat>>}:
  match ps:
    case Nil{}:
      +p1 = Equal.cong(List<&2, Maybe<&2, Nat>>, List<&2, Maybe<&2, Nat>>, z => G.trim_right(Nat, z), G.apply_ins(ins, G.open_colors(ls)), G.open_colors(ls_cleared), hins)
      +p2 = Equal.sym(List<&2, Maybe<&2, Nat>>, G.open_colors(G.trim_right(G.Lane, ls_cleared)), G.trim_right(Nat, G.open_colors(ls_cleared)), open_colors_trim(ls_cleared))
      Equal.trans(List<&2, Maybe<&2, Nat>>, G.trim_right(Nat, G.apply_ins(ins, G.open_colors(ls))), G.trim_right(Nat, G.open_colors(ls_cleared)), G.open_colors(G.trim_right(G.Lane, ls_cleared)), p1, p2)
    case Con{+first, +rest}:
      +ls3 = G.set_lane(ls_cleared, col, first, color)
      +tail = G.place_other(rest, ls3, nc)
      +ls4 = G.TailRes.lanes(tail)
      +routs = G.TailRes.outs(tail)
      +step_ins = Equal.cong(List<&2, Maybe<&2, Nat>>, List<&2, Maybe<&2, Nat>>, z => G.set_color(z, col, color), G.apply_ins(ins, G.open_colors(ls)), G.open_colors(ls_cleared), hins)
      +step_set = Equal.sym(List<&2, Maybe<&2, Nat>>, G.open_colors(ls3), G.set_color(G.open_colors(ls_cleared), col, color), open_colors_set(ls_cleared, col, first, color))
      +step_3 = Equal.trans(List<&2, Maybe<&2, Nat>>, G.set_color(G.apply_ins(ins, G.open_colors(ls)), col, color), G.set_color(G.open_colors(ls_cleared), col, color), G.open_colors(ls3), step_ins, step_set)
      +step_outs = Equal.trans(List<&2, Maybe<&2, Nat>>, G.apply_outs(routs, G.set_color(G.apply_ins(ins, G.open_colors(ls)), col, color)), G.apply_outs(routs, G.open_colors(ls3)), G.open_colors(ls4), Equal.cong(List<&2, Maybe<&2, Nat>>, List<&2, Maybe<&2, Nat>>, z => G.apply_outs(routs, z), G.set_color(G.apply_ins(ins, G.open_colors(ls)), col, color), G.open_colors(ls3), step_3), apply_outs_place_other2(rest, ls3, nc))
      +step_trim = Equal.trans(List<&2, Maybe<&2, Nat>>, G.trim_right(Nat, G.apply_outs(routs, G.set_color(G.apply_ins(ins, G.open_colors(ls)), col, color))), G.trim_right(Nat, G.open_colors(ls4)), G.open_colors(G.trim_right(G.Lane, ls4)), Equal.cong(List<&2, Maybe<&2, Nat>>, List<&2, Maybe<&2, Nat>>, z => G.trim_right(Nat, z), G.apply_outs(routs, G.set_color(G.apply_ins(ins, G.open_colors(ls)), col, color)), G.open_colors(ls4), step_outs), Equal.sym(List<&2, Maybe<&2, Nat>>, G.open_colors(G.trim_right(G.Lane, ls4)), G.trim_right(Nat, G.open_colors(ls4)), open_colors_trim(ls4)))
      step_trim

def g6_with_arr(+arr: List<&2, G.Edge>, +ls: List<&2, Maybe<&2, G.Lane>>, +nc: Nat, +c: G.Commit, +ha: {G.find_arriving(ls, G.Commit.id(c)) == arr : List<&2, G.Edge>}) -> {G.apply_row(G.open_colors(ls), G.StepOut.row(G.place_with_arriving(arr, ls, nc, c))) == G.open_colors(G.State.lanes(G.StepOut.state(G.place_with_arriving(arr, ls, nc, c)))) : List<&2, Maybe<&2, Nat>>}:
  match arr:
    case Nil{}:
      +hins = Equal.trans(List<&2, Maybe<&2, Nat>>, G.apply_ins([], G.open_colors(ls)), G.apply_ins(G.find_arriving(ls, G.Commit.id(c)), G.open_colors(ls)), G.open_colors(G.clear_arriving(ls, G.Commit.id(c))), Equal.cong(List<&2, G.Edge>, List<&2, Maybe<&2, Nat>>, z => G.apply_ins(z, G.open_colors(ls)), [], G.find_arriving(ls, G.Commit.id(c)), Equal.sym(List<&2, G.Edge>, G.find_arriving(ls, G.Commit.id(c)), [], ha)), apply_ins_find_arriving(ls, G.Commit.id(c)))
      g6_parents(G.free_column(ls), nc, G.Commit.truncated(c), [], G.eff_parents(c), ls, G.clear_arriving(ls, G.Commit.id(c)), G.next_color_step(nc), hins)
    case Con{G.Edge{+col, +color}, +rest}:
      +ins = {G.Edge{col, color} <> rest : List<&2, G.Edge>}
      +hins = Equal.trans(List<&2, Maybe<&2, Nat>>, G.apply_ins(ins, G.open_colors(ls)), G.apply_ins(G.find_arriving(ls, G.Commit.id(c)), G.open_colors(ls)), G.open_colors(G.clear_arriving(ls, G.Commit.id(c))), Equal.cong(List<&2, G.Edge>, List<&2, Maybe<&2, Nat>>, z => G.apply_ins(z, G.open_colors(ls)), ins, G.find_arriving(ls, G.Commit.id(c)), Equal.sym(List<&2, G.Edge>, G.find_arriving(ls, G.Commit.id(c)), ins, ha)), apply_ins_find_arriving(ls, G.Commit.id(c)))
      g6_parents(col, color, G.Commit.truncated(c), ins, G.eff_parents(c), ls, G.clear_arriving(ls, G.Commit.id(c)), nc, hins)

# E-G6 proof
def Laws.place_apply_checkpoint_equiv(st, c):
  match st:
    case G.State{+ls, +nc}:
      g6_with_arr(G.find_arriving(ls, G.Commit.id(c)), ls, nc, c, {==})

# ================================================================ counterexamples (refute_*)

# Helper lines
def ln_a() -> D.Line:
  D.Line{1n, 0n, D.Lf{}}
def ln_b_noeol() -> D.Line:
  D.Line{2n, 0n, D.NoEol{}}
def ln_b_lf() -> D.Line:
  D.Line{2n, 0n, D.Lf{}}
def ln_c() -> D.Line:
  D.Line{3n, 0n, D.Lf{}}
def ln_d() -> D.Line:
  D.Line{4n, 0n, D.Lf{}}
def ln_x() -> D.Line:
  D.Line{5n, 0n, D.Lf{}}
def ln_wrong() -> D.Line:
  D.Line{9n, 0n, D.Lf{}}

# E1 / D1: identical 2-line text with max_work = 3 produces a non-empty whole-file replace hunk.
def cx_d1() -> Bool:
  +a = {[ln_a(), ln_b_lf()] : List<&2, D.Line>}
  +opts = {D.DiffOptions{D.Exact{}, False{}, 3n, 3n} : D.DiffOptions}
  Bool.not(List.is_empty(&2, D.Hunk, D.TextDiff.hunks(D.diff_text(a, a, opts))))
def refute_d1() -> {cx_d1() == True{} : Bool}:
  {==}

# E3 / D2: under Whitespace::IgnoreChange, old = ["a\n", "b"] vs new = ["a\n", "b\n", "c\n"]
# yields apply(diff(old, new), old) = Done{["a\n", "b", "c\n"]} != Done{new} (corrupted EOF!).
def is_done_eq(res: Result<&2, &2, D.ApplyError, List<&2, D.Line>>, +want: List<&2, D.Line>) -> Bool:
  match res:
    case Fail{_}:
      False{}
    case Done{got}:
      D.lines_eq(got, want)

def cx_d2() -> Bool:
  +old = {[ln_a(), ln_b_noeol()] : List<&2, D.Line>}
  +new = {[ln_a(), ln_b_lf(), ln_c()] : List<&2, D.Line>}
  +opts = {D.DiffOptions{D.IgnoreChange{}, False{}, 3n, 100n} : D.DiffOptions}
  +d = D.diff_text(old, new, opts)
  Bool.not(is_done_eq(D.apply_diff(d, old), new))
def refute_d2() -> {cx_d2() == True{} : Bool}:
  {==}

# E2 / D2b: TextDiff::apply accepts a mismatched base file when only context lines differ.
def is_done_apply(res: Result<&2, &2, D.ApplyError, List<&2, D.Line>>) -> Bool:
  match res:
    case Fail{_}:
      False{}
    case Done{_}:
      True{}

def cx_d2b() -> Bool:
  +old = {[ln_a(), ln_b_lf(), ln_c()] : List<&2, D.Line>}
  +new = {[ln_a(), ln_x(), ln_c()] : List<&2, D.Line>}
  +wrong = {[ln_wrong(), ln_b_lf(), ln_wrong()] : List<&2, D.Line>}
  +d = D.diff_text(old, new, D.DiffOptions{D.Exact{}, False{}, 3n, 100n})
  Bool.and(is_done_apply(D.apply_diff(d, wrong)), Bool.not(Laws.hunks_ctx_match_base(D.TextDiff.hunks(d), wrong)))
def refute_d2b() -> {cx_d2b() == True{} : Bool}:
  {==}

# E3 / D3: under Whitespace::IgnoreChange, Context line 2 has Lf (from new) while old[1] has NoEol.
def cx_d3() -> Bool:
  +old = {[ln_a(), ln_b_noeol()] : List<&2, D.Line>}
  +new = {[ln_a(), ln_b_lf(), ln_c()] : List<&2, D.Line>}
  +opts = {D.DiffOptions{D.IgnoreChange{}, False{}, 3n, 100n} : D.DiffOptions}
  +d = D.diff_text(old, new, opts)
  Bool.not(D.hunks_ctx_match_both(D.TextDiff.hunks(d), old, new))
def refute_d3() -> {cx_d3() == True{} : Bool}:
  {==}

# E4 / P3: Stage selecting only `+d\n` after unterminated `-b` (no twin) silently deletes `b`.
def cx_p3() -> Bool:
  +xs = {[D.SelLine{D.Context{}, ln_a(), False{}}, D.SelLine{D.Removed{}, ln_b_noeol(), False{}}, D.SelLine{D.Added{}, ln_c(), False{}}, D.SelLine{D.Added{}, ln_d(), True{}}] : List<&2, D.SelLine>}
  +got = D.patch_result_lines(D.PatchHunk.lines(D.build_hunk_patch(D.Stage{}, 0n, 0n, xs)))
  +want = D.oracle_result(D.Stage{}, xs)
  Bool.and(D.lines_eq(got, [ln_a(), ln_d()]), Bool.not(D.lines_eq(got, want)))
def refute_p3() -> {cx_p3() == True{} : Bool}:
  {==}

# E5 / P4: Discard selecting only `-b` (NoEol) also discards unselected `+c\n` and `+b\n`.
def cx_p4() -> Bool:
  +xs = {[D.SelLine{D.Context{}, ln_a(), False{}}, D.SelLine{D.Removed{}, ln_b_noeol(), True{}}, D.SelLine{D.Added{}, ln_c(), False{}}, D.SelLine{D.Added{}, ln_b_lf(), False{}}] : List<&2, D.SelLine>}
  +got = D.patch_result_lines(D.PatchHunk.lines(D.build_hunk_patch(D.Discard{}, 0n, 0n, xs)))
  +want = D.oracle_result(D.Discard{}, xs)
  Bool.and(D.lines_eq(got, [ln_a(), ln_b_noeol()]), Bool.not(D.lines_eq(got, want)))
def refute_p4() -> {cx_p4() == True{} : Bool}:
  {==}

# E6 / G3: self-parent commit `Commit{0, [0], False}` leaves lane 0 waiting for 0.
def cx_g3() -> Bool:
  +c = {G.Commit{0n, [0n], False{}} : G.Commit}
  +st2 = G.StepOut.state(G.place(G.State{[], 0n}, c))
  G.waits_for_any(G.State.lanes(st2), 0n)
def refute_g3() -> {cx_g3() == True{} : Bool}:
  {==}

# E7 / G8: duplicate parents `Commit{0, [1, 1], False}` emits duplicate target column 0 in outs.
def cx_g8() -> Bool:
  +c = {G.Commit{0n, [1n, 1n], False{}} : G.Commit}
  +r = G.StepOut.row(G.place(G.State{[], 0n}, c))
  Bool.and(G.Row.merge(r), G.has_dup_edge_col(G.Row.outs(r)))
def refute_g8() -> {cx_g8() == True{} : Bool}:
  {==}

# E8 / G9: non-topological order leaves a dangling lane for already-placed commit 1;
# duplicate commit id places commit 0 twice.
def cx_g9_nontopo() -> Bool:
  +cs = {[G.Commit{1n, [], False{}}, G.Commit{0n, [1n], False{}}] : List<&2, G.Commit>}
  Bool.not(G.walk_valid(cs))
def refute_g9_nontopo() -> {cx_g9_nontopo() == True{} : Bool}:
  {==}

def cx_g9_dup() -> Bool:
  +cs = {[G.Commit{0n, [], False{}}, G.Commit{0n, [], False{}}] : List<&2, G.Commit>}
  Bool.not(G.walk_valid(cs))
def refute_g9_dup() -> {cx_g9_dup() == True{} : Bool}:
  {==}
