# Proofs of the laws in LAWS.bend (Law 14 checker soundness, reference
# witness, wire round trip), F3.
#
# covers: crates/graph/src/layout.rs (Layout::place, Layout::push_page,
#           Layout::edges_in, Layout::edges_out, Layout::passing,
#           Layout::lane_targets), crates/graph/tests/conformance.rs (encoder)
#   through ./REF.bend and ./WIRE.bend
# sync: unconfirmed
import Base
import ./LAWS.bend as Laws
import ./REF.bend as R
import ./WIRE.bend as W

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
      absurd({Bool.and(False{}, b) == True{} : Bool}, false_ne_true(ha))
    case True{}:
      hb

def nat_eq_refl(+n: Nat) -> {Nat.is_eq(n, n) == True{} : Bool}:
  match n:
    case 0n:
      {==}
    case 1n+p:
      nat_eq_refl(p)

def nat_eq_true(+a: Nat, +b: Nat, +h: {Nat.is_eq(a, b) == True{} : Bool}) -> {a == b : Nat}:
  match a b:
    case 0n 0n:
      {==}
    case 0n 1n+_:
      absurd({0n == b : Nat}, false_ne_true(h))
    case 1n+_ 0n:
      absurd({a == 0n : Nat}, false_ne_true(h))
    case 1n+p 1n+q:
      +e = nat_eq_true(p, q, h)
      %e : {1n+p == 1n+_ : Nat}
      {==}

def add_zero(+n: Nat) -> {Nat.add(n, 0n) == n : Nat}:
  match n:
    case 0n:
      {==}
    case 1n+p:
      %add_zero(p) : {1n+Nat.add(p, 0n) == 1n+_ : Nat}
      {==}

def lt_zero(+n: Nat) -> {Nat.is_lt(n, 0n) == False{} : Bool}:
  match n:
    case 0n:
      {==}
    case 1n+_:
      {==}

def lt_pred(+d: Nat, +m: Nat, +h1: {Nat.is_lt(d, 1n+m) == True{} : Bool}, +h2: {Nat.is_eq(d, m) == False{} : Bool}) -> {Nat.is_lt(d, m) == True{} : Bool}:
  match d m:
    case 0n 0n:
      absurd({Nat.is_lt(0n, 0n) == True{} : Bool}, true_ne_false(h2))
    case 0n 1n+_:
      {==}
    case 1n+p 0n:
      absurd({Nat.is_lt(1n+p, 0n) == True{} : Bool}, false_ne_true(Equal.trans(Bool, False{}, Nat.is_lt(p, 0n), True{}, Equal.sym(Bool, Nat.is_lt(p, 0n), False{}, lt_zero(p)), h1)))
    case 1n+p 1n+q:
      lt_pred(p, q, h1, h2)

# ================================================================ wire: digits

def all_lt(ds: List<&2, Nat>) -> Bool:
  match ds:
    case Nil{}:
      True{}
    case Con{d, t}:
      Bool.and(Nat.is_lt(d, 128n), all_lt(t))

def inc_value.k(
  +b: Bool,
  +d: Nat,
  +hs: List<&2, Nat>,
  +heq: {Nat.is_eq(d, 127n) == b : Bool},
  +ih: {W.value(W.inc(hs)) == 1n+W.value(hs) : Nat}
) -> {W.value(W.inc.k(b, d, hs, W.inc(hs))) == 1n+W.value(d <> hs) : Nat}:
  match b:
    case True{}:
      +hd = nat_eq_true(d, 127n, heq)
      %Equal.sym(Nat, d, 127n, hd) : {Nat.mul(W.value(W.inc(hs)), 128n) == 1n+Nat.add(_, Nat.mul(W.value(hs), 128n)) : Nat}
      %Equal.sym(Nat, W.value(W.inc(hs)), 1n+W.value(hs), ih) : {Nat.mul(_, 128n) == 1n+Nat.add(127n, Nat.mul(W.value(hs), 128n)) : Nat}
      {==}
    case False{}:
      {==}

def inc_value(+ds: List<&2, Nat>) -> {W.value(W.inc(ds)) == 1n+W.value(ds) : Nat}:
  match ds:
    case Nil{}:
      {==}
    case Con{+d, +hs}:
      inc_value.k(Nat.is_eq(d, 127n), d, hs, {==}, inc_value(hs))

def inc_lt.k(
  +b: Bool,
  +d: Nat,
  +hs: List<&2, Nat>,
  +heq: {Nat.is_eq(d, 127n) == b : Bool},
  +h: {all_lt(d <> hs) == True{} : Bool},
  +ih: {all_lt(W.inc(hs)) == True{} : Bool}
) -> {all_lt(W.inc.k(b, d, hs, W.inc(hs))) == True{} : Bool}:
  match b:
    case True{}:
      ih
    case False{}:
      +hd = and_l(Nat.is_lt(d, 128n), all_lt(hs), h)
      +ht = and_r(Nat.is_lt(d, 128n), all_lt(hs), h)
      and_intro(Nat.is_lt(d, 127n), all_lt(hs), lt_pred(d, 127n, hd, heq), ht)

def inc_lt(+ds: List<&2, Nat>, +h: {all_lt(ds) == True{} : Bool}) -> {all_lt(W.inc(ds)) == True{} : Bool}:
  match ds:
    case Nil{}:
      {==}
    case Con{+d, +hs}:
      +ih = inc_lt(hs, and_r(Nat.is_lt(d, 128n), all_lt(hs), h))
      inc_lt.k(Nat.is_eq(d, 127n), d, hs, {==}, h, ih)

def digits_value(+n: Nat) -> {W.value(W.digits(n)) == n : Nat}:
  match n:
    case 0n:
      {==}
    case 1n+p:
      %digits_value(p) : {W.value(W.inc(W.digits(p))) == 1n+_ : Nat}
      inc_value(W.digits(p))

def digits_lt(+n: Nat) -> {all_lt(W.digits(n)) == True{} : Bool}:
  match n:
    case 0n:
      {==}
    case 1n+p:
      inc_lt(W.digits(p), digits_lt(p))

# ================================================================ wire: bytes <-> tokens

def step_lt(+d: Nat, +m: Maybe<&2, List<&2, Nat>>, +h: {Nat.is_lt(d, 128n) == True{} : Bool}) -> {W.step(d, m) == W.cons_m(d, m) : Maybe<&2, List<&2, Nat>>}:
  match m:
    case None{}:
      {==}
    case Some{+ts}:
      %Equal.sym(Bool, Nat.is_lt(d, 128n), True{}, h) : {W.step.k(_, d, ts) == Some{d <> ts} : Maybe<&2, List<&2, Nat>>}
      {==}

def step_hi(+d: Nat, +v: Nat, +m: Maybe<&2, List<&2, Nat>>) -> {W.step(Nat.add(128n, d), W.cons_m(v, m)) == W.cons_m(Nat.add(d, Nat.mul(v, 128n)), m) : Maybe<&2, List<&2, Nat>>}:
  match d m:
    case _ None{}:
      {==}
    case 0n Some{_}:
      {==}
    case 1n+_ Some{_}:
      {==}

def emit_go_tokens(
  +tl: List<&2, Nat>,
  +d: Nat,
  +rest: List<&2, Nat>,
  +m: Maybe<&2, List<&2, Nat>>,
  +h: {all_lt(d <> tl) == True{} : Bool}
) -> {W.tokens_of(W.emit.go(tl, d, rest), m) == W.cons_m(W.value(d <> tl), W.tokens_of(rest, m)) : Maybe<&2, List<&2, Nat>>}:
  match tl:
    case Nil{}:
      %Equal.sym(Nat, Nat.add(d, 0n), d, add_zero(d)) : {W.step(d, W.tokens_of(rest, m)) == W.cons_m(_, W.tokens_of(rest, m)) : Maybe<&2, List<&2, Nat>>}
      step_lt(d, W.tokens_of(rest, m), and_l(Nat.is_lt(d, 128n), True{}, h))
    case Con{+h2, +t2}:
      +ih = emit_go_tokens(t2, h2, rest, m, and_r(Nat.is_lt(d, 128n), all_lt(h2 <> t2), h))
      %Equal.sym(Maybe<&2, List<&2, Nat>>, W.tokens_of(W.emit.go(t2, h2, rest), m), W.cons_m(W.value(h2 <> t2), W.tokens_of(rest, m)), ih) : {W.step(Nat.add(128n, d), _) == W.cons_m(W.value(d <> (h2 <> t2)), W.tokens_of(rest, m)) : Maybe<&2, List<&2, Nat>>}
      step_hi(d, W.value(h2 <> t2), W.tokens_of(rest, m))

def emit_tokens(
  +ds: List<&2, Nat>,
  +rest: List<&2, Nat>,
  +m: Maybe<&2, List<&2, Nat>>,
  +h: {all_lt(ds) == True{} : Bool}
) -> {W.tokens_of(W.emit(ds, rest), m) == W.cons_m(W.value(ds), W.tokens_of(rest, m)) : Maybe<&2, List<&2, Nat>>}:
  match ds:
    case Nil{}:
      step_lt(0n, W.tokens_of(rest, m), {==})
    case Con{+d, +tl}:
      emit_go_tokens(tl, d, rest, m, h)

def enc_nat_tokens(+n: Nat, +rest: List<&2, Nat>, +m: Maybe<&2, List<&2, Nat>>) -> {W.tokens_of(W.enc_nat(n, rest), m) == W.cons_m(n, W.tokens_of(rest, m)) : Maybe<&2, List<&2, Nat>>}:
  %digits_value(n) : {W.tokens_of(W.enc_nat(n, rest), m) == W.cons_m(_, W.tokens_of(rest, m)) : Maybe<&2, List<&2, Nat>>}
  emit_tokens(W.digits(n), rest, m, digits_lt(n))

def bytes_of_tokens(+ts: List<&2, Nat>) -> {W.tokens_of(W.bytes_of(ts, []), Some{[]}) == Some{ts} : Maybe<&2, List<&2, Nat>>}:
  match ts:
    case Nil{}:
      {==}
    case Con{+t, +tt}:
      +e = enc_nat_tokens(t, W.bytes_of(tt, []), Some{[]})
      %bytes_of_tokens(tt) : {W.tokens_of(W.enc_nat(t, W.bytes_of(tt, [])), Some{[]}) == W.cons_m(t, _) : Maybe<&2, List<&2, Nat>>}
      e

def tokens_rev_step(+b: Nat, +t: List<&2, Nat>, +m: Maybe<&2, List<&2, Nat>>) -> {W.tokens_rev(b <> t, m) == W.tokens_rev(t, W.step(b, m)) : Maybe<&2, List<&2, Nat>>}:
  match t m:
    case Nil{} None{}:
      {==}
    case Con{_, _} None{}:
      {==}
    case _ Some{_}:
      {==}

def rev_tokens(+xs: List<&2, Nat>, +acc: List<&2, Nat>, +m: Maybe<&2, List<&2, Nat>>) -> {W.tokens_rev(List.reverse.go(&2, Nat, xs, acc), m) == W.tokens_rev(acc, W.tokens_of(xs, m)) : Maybe<&2, List<&2, Nat>>}:
  match xs:
    case Nil{}:
      {==}
    case Con{+x, +xt}:
      +ih = rev_tokens(xt, x <> acc, m)
      %tokens_rev_step(x, acc, W.tokens_of(xt, m)) : {W.tokens_rev(List.reverse.go(&2, Nat, xt, x <> acc), m) == _ : Maybe<&2, List<&2, Nat>>}
      ih

def rev_bytes(+xs: List<&2, Nat>, +acc: List<&2, Nat>, +r: List<&2, Nat>) -> {W.bytes_rev(List.reverse.go(&2, Nat, xs, acc), r) == W.bytes_rev(acc, W.bytes_of(xs, r)) : List<&2, Nat>}:
  match xs:
    case Nil{}:
      {==}
    case Con{+x, +xt}:
      rev_bytes(xt, x <> acc, r)

def tokens_bytes(+ts: List<&2, Nat>) -> {W.tokens(W.bytes(ts)) == Some{ts} : Maybe<&2, List<&2, Nat>>}:
  +eb = rev_bytes(ts, [], [])
  %Equal.sym(List<&2, Nat>, W.bytes(ts), W.bytes_of(ts, []), eb) : {W.tokens(_) == Some{ts} : Maybe<&2, List<&2, Nat>>}
  +et = rev_tokens(W.bytes_of(ts, []), [], Some{[]})
  %Equal.sym(Maybe<&2, List<&2, Nat>>, W.tokens(W.bytes_of(ts, [])), W.tokens_of(W.bytes_of(ts, []), Some{[]}), et) : {_ == Some{ts} : Maybe<&2, List<&2, Nat>>}
  bytes_of_tokens(ts)

# ================================================================ wire: tokens <-> frame

def pi_nat(+n: Nat, +rest: List<&2, Nat>) -> {W.Pr{n, rest, True{}} == W.p_nat(W.s_nat(n, rest)) : W.Pr<Nat>}:
  {==}

def pi_bool(+b: Bool, +rest: List<&2, Nat>) -> {W.Pr{b, rest, True{}} == W.p_bool(W.s_bool(b, rest)) : W.Pr<Bool>}:
  match b:
    case True{}:
      {==}
    case False{}:
      {==}

def pi_edge(+e: R.Edge, +rest: List<&2, Nat>) -> {W.Pr{e, rest, True{}} == W.p_edge(W.s_edge(e, rest)) : W.Pr<R.Edge>}:
  match e:
    case R.Edge{_, _}:
      {==}

def pi_lane(+m: Maybe<&2, Nat>, +rest: List<&2, Nat>) -> {W.Pr{m, rest, True{}} == W.p_lane(W.s_lane(m, rest)) : W.Pr<Maybe<&2, Nat>>}:
  match m:
    case None{}:
      {==}
    case Some{_}:
      {==}

def pgo_nats(+xs: List<&2, Nat>, +rest: List<&2, Nat>) -> {W.Pr{xs, rest, True{}} == W.p_nats.go(List.length(&2, Nat, xs), W.s_nats.go(xs, rest)) : W.Pr<List<&2, Nat>>}:
  match xs:
    case Nil{}:
      {==}
    case Con{+x, +t}:
      %pi_nat(x, W.s_nats.go(t, rest)) : {W.Pr{x <> t, rest, True{}} == W.p_nats.cons(_, W.p_nats.go(List.length(&2, Nat, t), W.Pr.rest(Nat, _))) : W.Pr<List<&2, Nat>>}
      %pgo_nats(t, rest) : {W.Pr{x <> t, rest, True{}} == W.p_nats.cons(W.Pr{x, W.s_nats.go(t, rest), True{}}, _) : W.Pr<List<&2, Nat>>}
      {==}

def pl_nats(+xs: List<&2, Nat>, +rest: List<&2, Nat>) -> {W.Pr{xs, rest, True{}} == W.p_nats(W.s_nats(xs, rest)) : W.Pr<List<&2, Nat>>}:
  %pgo_nats(xs, rest) : {W.Pr{xs, rest, True{}} == W.p_nats.fin(True{}, _) : W.Pr<List<&2, Nat>>}
  {==}

def pgo_edges(+xs: List<&2, R.Edge>, +rest: List<&2, Nat>) -> {W.Pr{xs, rest, True{}} == W.p_edges.go(List.length(&2, R.Edge, xs), W.s_edges.go(xs, rest)) : W.Pr<List<&2, R.Edge>>}:
  match xs:
    case Nil{}:
      {==}
    case Con{+x, +t}:
      %pi_edge(x, W.s_edges.go(t, rest)) : {W.Pr{x <> t, rest, True{}} == W.p_edges.cons(_, W.p_edges.go(List.length(&2, R.Edge, t), W.Pr.rest(R.Edge, _))) : W.Pr<List<&2, R.Edge>>}
      %pgo_edges(t, rest) : {W.Pr{x <> t, rest, True{}} == W.p_edges.cons(W.Pr{x, W.s_edges.go(t, rest), True{}}, _) : W.Pr<List<&2, R.Edge>>}
      {==}

def pl_edges(+xs: List<&2, R.Edge>, +rest: List<&2, Nat>) -> {W.Pr{xs, rest, True{}} == W.p_edges(W.s_edges(xs, rest)) : W.Pr<List<&2, R.Edge>>}:
  %pgo_edges(xs, rest) : {W.Pr{xs, rest, True{}} == W.p_edges.fin(True{}, _) : W.Pr<List<&2, R.Edge>>}
  {==}

def pgo_lanes(+xs: List<&2, Maybe<&2, Nat>>, +rest: List<&2, Nat>) -> {W.Pr{xs, rest, True{}} == W.p_lanes.go(List.length(&2, Maybe<&2, Nat>, xs), W.s_lanes.go(xs, rest)) : W.Pr<List<&2, Maybe<&2, Nat>>>}:
  match xs:
    case Nil{}:
      {==}
    case Con{+x, +t}:
      %pi_lane(x, W.s_lanes.go(t, rest)) : {W.Pr{x <> t, rest, True{}} == W.p_lanes.cons(_, W.p_lanes.go(List.length(&2, Maybe<&2, Nat>, t), W.Pr.rest(Maybe<&2, Nat>, _))) : W.Pr<List<&2, Maybe<&2, Nat>>>}
      %pgo_lanes(t, rest) : {W.Pr{x <> t, rest, True{}} == W.p_lanes.cons(W.Pr{x, W.s_lanes.go(t, rest), True{}}, _) : W.Pr<List<&2, Maybe<&2, Nat>>>}
      {==}

def pl_lanes(+xs: List<&2, Maybe<&2, Nat>>, +rest: List<&2, Nat>) -> {W.Pr{xs, rest, True{}} == W.p_lanes(W.s_lanes(xs, rest)) : W.Pr<List<&2, Maybe<&2, Nat>>>}:
  %pgo_lanes(xs, rest) : {W.Pr{xs, rest, True{}} == W.p_lanes.fin(True{}, _) : W.Pr<List<&2, Maybe<&2, Nat>>>}
  {==}

def pi_commit(+c: R.Commit, +rest: List<&2, Nat>) -> {W.Pr{c, rest, True{}} == W.p_commit(W.s_commit(c, rest)) : W.Pr<R.Commit>}:
  match c:
    case R.Commit{+id, +ps, +tr}:
      %pl_nats(ps, W.s_bool(tr, rest)) : {W.Pr{R.Commit{id, ps, tr}, rest, True{}} == W.p_commit.b(id, True{}, _) : W.Pr<R.Commit>}
      %pi_bool(tr, rest) : {W.Pr{R.Commit{id, ps, tr}, rest, True{}} == W.p_commit.c(id, ps, True{}, _) : W.Pr<R.Commit>}
      {==}

def pgo_commits(+xs: List<&2, R.Commit>, +rest: List<&2, Nat>) -> {W.Pr{xs, rest, True{}} == W.p_commits.go(List.length(&2, R.Commit, xs), W.s_commits.go(xs, rest)) : W.Pr<List<&2, R.Commit>>}:
  match xs:
    case Nil{}:
      {==}
    case Con{+x, +t}:
      %pi_commit(x, W.s_commits.go(t, rest)) : {W.Pr{x <> t, rest, True{}} == W.p_commits.cons(_, W.p_commits.go(List.length(&2, R.Commit, t), W.Pr.rest(R.Commit, _))) : W.Pr<List<&2, R.Commit>>}
      %pgo_commits(t, rest) : {W.Pr{x <> t, rest, True{}} == W.p_commits.cons(W.Pr{x, W.s_commits.go(t, rest), True{}}, _) : W.Pr<List<&2, R.Commit>>}
      {==}

def pl_commits(+xs: List<&2, R.Commit>, +rest: List<&2, Nat>) -> {W.Pr{xs, rest, True{}} == W.p_commits(W.s_commits(xs, rest)) : W.Pr<List<&2, R.Commit>>}:
  %pgo_commits(xs, rest) : {W.Pr{xs, rest, True{}} == W.p_commits.fin(True{}, _) : W.Pr<List<&2, R.Commit>>}
  {==}

def pi_row(+r: R.Row, +rest: List<&2, Nat>) -> {W.Pr{r, rest, True{}} == W.p_row(W.s_row(r, rest)) : W.Pr<R.Row>}:
  match r:
    case R.Row{+col, +color, +merge, +tr, +w, +ins, +outs, +ps}:
      +s3 = W.s_edges(ps, rest)
      +s2 = W.s_edges(outs, s3)
      +s1 = W.s_edges(ins, s2)
      %pi_bool(merge, W.s_bool(tr, w <> s1)) : {W.Pr{R.Row{col, color, merge, tr, w, ins, outs, ps}, rest, True{}} == W.p_row.c(col, color, True{}, _) : W.Pr<R.Row>}
      %pi_bool(tr, w <> s1) : {W.Pr{R.Row{col, color, merge, tr, w, ins, outs, ps}, rest, True{}} == W.p_row.d(col, color, merge, True{}, _) : W.Pr<R.Row>}
      %pl_edges(ins, s2) : {W.Pr{R.Row{col, color, merge, tr, w, ins, outs, ps}, rest, True{}} == W.p_row.f(col, color, merge, tr, w, True{}, _) : W.Pr<R.Row>}
      %pl_edges(outs, s3) : {W.Pr{R.Row{col, color, merge, tr, w, ins, outs, ps}, rest, True{}} == W.p_row.g(col, color, merge, tr, w, ins, True{}, _) : W.Pr<R.Row>}
      %pl_edges(ps, rest) : {W.Pr{R.Row{col, color, merge, tr, w, ins, outs, ps}, rest, True{}} == W.p_row.h(col, color, merge, tr, w, ins, outs, True{}, _) : W.Pr<R.Row>}
      {==}

def pgo_rows(+xs: List<&2, R.Row>, +rest: List<&2, Nat>) -> {W.Pr{xs, rest, True{}} == W.p_rows.go(List.length(&2, R.Row, xs), W.s_rows.go(xs, rest)) : W.Pr<List<&2, R.Row>>}:
  match xs:
    case Nil{}:
      {==}
    case Con{+x, +t}:
      %pi_row(x, W.s_rows.go(t, rest)) : {W.Pr{x <> t, rest, True{}} == W.p_rows.cons(_, W.p_rows.go(List.length(&2, R.Row, t), W.Pr.rest(R.Row, _))) : W.Pr<List<&2, R.Row>>}
      %pgo_rows(t, rest) : {W.Pr{x <> t, rest, True{}} == W.p_rows.cons(W.Pr{x, W.s_rows.go(t, rest), True{}}, _) : W.Pr<List<&2, R.Row>>}
      {==}

def pl_rows(+xs: List<&2, R.Row>, +rest: List<&2, Nat>) -> {W.Pr{xs, rest, True{}} == W.p_rows(W.s_rows(xs, rest)) : W.Pr<List<&2, R.Row>>}:
  %pgo_rows(xs, rest) : {W.Pr{xs, rest, True{}} == W.p_rows.fin(True{}, _) : W.Pr<List<&2, R.Row>>}
  {==}

def pi_case(+k: R.Case, +rest: List<&2, Nat>) -> {W.Pr{k, rest, True{}} == W.p_case(W.s_case(k, rest)) : W.Pr<R.Case>}:
  match k:
    case R.Case{+cs, +rows, +lanes}:
      %pl_commits(cs, W.s_rows(rows, W.s_lanes(lanes, rest))) : {W.Pr{R.Case{cs, rows, lanes}, rest, True{}} == W.p_case.a(_) : W.Pr<R.Case>}
      %pl_rows(rows, W.s_lanes(lanes, rest)) : {W.Pr{R.Case{cs, rows, lanes}, rest, True{}} == W.p_case.b(cs, True{}, _) : W.Pr<R.Case>}
      %pl_lanes(lanes, rest) : {W.Pr{R.Case{cs, rows, lanes}, rest, True{}} == W.p_case.c(cs, rows, True{}, _) : W.Pr<R.Case>}
      {==}

def pgo_cases(+xs: List<&2, R.Case>, +rest: List<&2, Nat>) -> {W.Pr{xs, rest, True{}} == W.p_cases.go(List.length(&2, R.Case, xs), W.s_cases.go(xs, rest)) : W.Pr<List<&2, R.Case>>}:
  match xs:
    case Nil{}:
      {==}
    case Con{+x, +t}:
      %pi_case(x, W.s_cases.go(t, rest)) : {W.Pr{x <> t, rest, True{}} == W.p_cases.cons(_, W.p_cases.go(List.length(&2, R.Case, t), W.Pr.rest(R.Case, _))) : W.Pr<List<&2, R.Case>>}
      %pgo_cases(t, rest) : {W.Pr{x <> t, rest, True{}} == W.p_cases.cons(W.Pr{x, W.s_cases.go(t, rest), True{}}, _) : W.Pr<List<&2, R.Case>>}
      {==}

def pl_cases(+xs: List<&2, R.Case>, +rest: List<&2, Nat>) -> {W.Pr{xs, rest, True{}} == W.p_cases(W.s_cases(xs, rest)) : W.Pr<List<&2, R.Case>>}:
  %pgo_cases(xs, rest) : {W.Pr{xs, rest, True{}} == W.p_cases.fin(True{}, _) : W.Pr<List<&2, R.Case>>}
  {==}

def p_frame_ser(+f: W.Frame) -> {W.p_frame(W.ser_frame(f)) == Some{f} : Maybe<&2, W.Frame>}:
  match f:
    case W.Frame{+mode, +cases}:
      %pl_cases(cases, []) : {W.p_frame.c(True{}, mode, _) == Some{W.Frame{mode, cases}} : Maybe<&2, W.Frame>}
      {==}

def Laws.wire_round_trip(f):
  %Equal.sym(Maybe<&2, List<&2, Nat>>, W.tokens(W.bytes(W.ser_frame(f))), Some{W.ser_frame(f)}, tokens_bytes(W.ser_frame(f))) : {W.decode.k(_) == Some{f} : Maybe<&2, W.Frame>}
  p_frame_ser(f)

# ================================================================ Law 14: helpers

def ndisc(n: Nat) -> Type:
  match n:
    case 0n:
      Empty
    case 1n+_:
      Unit

def succ_ne_zero(-n: Nat, +h: {1n+n == 0n : Nat}) -> Empty:
  %h : ndisc(_)
  Unit{}

def mdisc(-A: Data, m: Maybe<&2, A>) -> Type:
  match m:
    case None{}:
      Unit
    case Some{_}:
      Empty

def none_ne_some(-A: Data, -x: A, +h: {None{} == Some{x} : Maybe<&2, A>}) -> Empty:
  %h : mdisc(A, _)
  Unit{}

def or_l_true(+a: Bool, +b: Bool, +ha: {a == True{} : Bool}) -> {Bool.or(a, b) == True{} : Bool}:
  match a:
    case False{}:
      absurd({Bool.or(False{}, b) == True{} : Bool}, false_ne_true(ha))
    case True{}:
      {==}

def not_false(+b: Bool, +h: {b == False{} : Bool}) -> {Bool.not(b) == True{} : Bool}:
  match b:
    case False{}:
      {==}
    case True{}:
      absurd({Bool.not(True{}) == True{} : Bool}, true_ne_false(h))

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

def eq_flip(+a: Nat, +b: Nat, +v: Bool, +h: {Nat.is_eq(a, b) == v : Bool}) -> {Nat.is_eq(b, a) == v : Bool}:
  Equal.trans(Bool, Nat.is_eq(b, a), Nat.is_eq(a, b), v, nat_eq_sym(b, a), h)

def edge_eq_true(+a: R.Edge, +b: R.Edge, +h: {R.edge_eq(a, b) == True{} : Bool}) -> {a == b : R.Edge}:
  match a b:
    case R.Edge{+c1, +k1} R.Edge{+c2, +k2}:
      +ec = nat_eq_true(c1, c2, and_l(Nat.is_eq(c1, c2), Nat.is_eq(k1, k2), h))
      +ek = nat_eq_true(k1, k2, and_r(Nat.is_eq(c1, c2), Nat.is_eq(k1, k2), h))
      %ec : {R.Edge{c1, k1} == R.Edge{_, k2} : R.Edge}
      %ek : {R.Edge{c1, k1} == R.Edge{c1, _} : R.Edge}
      {==}

def edges_eq_true(+xs: List<&2, R.Edge>, +ys: List<&2, R.Edge>, +h: {R.edges_eq(xs, ys) == True{} : Bool}) -> {xs == ys : List<&2, R.Edge>}:
  match xs ys:
    case Nil{} Nil{}:
      {==}
    case Con{+x, +xt} Con{+y, +yt}:
      +ex = edge_eq_true(x, y, and_l(R.edge_eq(x, y), R.edges_eq(xt, yt), h))
      +et = edges_eq_true(xt, yt, and_r(R.edge_eq(x, y), R.edges_eq(xt, yt), h))
      %ex : {x <> xt == _ <> yt : List<&2, R.Edge>}
      %et : {x <> xt == x <> _ : List<&2, R.Edge>}
      {==}
    case Nil{} Con{_, _}:
      absurd({xs == ys : List<&2, R.Edge>}, false_ne_true(h))
    case Con{_, _} Nil{}:
      absurd({xs == ys : List<&2, R.Edge>}, false_ne_true(h))

def pick_true(+a: Bool, +x: Bool, +y: Bool, +ha: {a == True{} : Bool}, +hx: {x == True{} : Bool}) -> {Laws.reaches.pick(a, x, y) == True{} : Bool}:
  match a:
    case True{}:
      hx
    case False{}:
      absurd({Laws.reaches.pick(False{}, x, y) == True{} : Bool}, false_ne_true(ha))

def pick_false(+a: Bool, +x: Bool, +y: Bool, +ha: {a == False{} : Bool}, +hy: {y == True{} : Bool}) -> {Laws.reaches.pick(a, x, y) == True{} : Bool}:
  match a:
    case False{}:
      hy
    case True{}:
      absurd({Laws.reaches.pick(True{}, x, y) == True{} : Bool}, true_ne_false(ha))

# row_code == 0 gives each of its checks.
def rc3(+b3: Bool, -b4: Bool, -b5: Bool, -b6: Bool, -b7: Bool, -b8: Bool, +h: {R.row_code(b3, b4, b5, b6, b7, b8) == 0n : Nat}) -> {b3 == True{} : Bool}:
  match b3:
    case True{}:
      {==}
    case False{}:
      absurd({False{} == True{} : Bool}, succ_ne_zero(2n, h))

def rc4(+b3: Bool, +b4: Bool, -b5: Bool, -b6: Bool, -b7: Bool, -b8: Bool, +h: {R.row_code(b3, b4, b5, b6, b7, b8) == 0n : Nat}) -> {b4 == True{} : Bool}:
  match b3 b4:
    case True{} True{}:
      {==}
    case True{} False{}:
      absurd({False{} == True{} : Bool}, succ_ne_zero(3n, h))
    case False{} _:
      absurd({b4 == True{} : Bool}, succ_ne_zero(2n, h))

def rc5(+b3: Bool, +b4: Bool, +b5: Bool, -b6: Bool, -b7: Bool, -b8: Bool, +h: {R.row_code(b3, b4, b5, b6, b7, b8) == 0n : Nat}) -> {b5 == True{} : Bool}:
  match b3 b4 b5:
    case True{} True{} True{}:
      {==}
    case True{} True{} False{}:
      absurd({False{} == True{} : Bool}, succ_ne_zero(4n, h))
    case True{} False{} _:
      absurd({b5 == True{} : Bool}, succ_ne_zero(3n, h))
    case False{} _ _:
      absurd({b5 == True{} : Bool}, succ_ne_zero(2n, h))

def rc6(+b3: Bool, +b4: Bool, +b5: Bool, +b6: Bool, -b7: Bool, -b8: Bool, +h: {R.row_code(b3, b4, b5, b6, b7, b8) == 0n : Nat}) -> {b6 == True{} : Bool}:
  match b3 b4 b5 b6:
    case True{} True{} True{} True{}:
      {==}
    case True{} True{} True{} False{}:
      absurd({False{} == True{} : Bool}, succ_ne_zero(5n, h))
    case True{} True{} False{} _:
      absurd({b6 == True{} : Bool}, succ_ne_zero(4n, h))
    case True{} False{} _ _:
      absurd({b6 == True{} : Bool}, succ_ne_zero(3n, h))
    case False{} _ _ _:
      absurd({b6 == True{} : Bool}, succ_ne_zero(2n, h))

def rc7(+b3: Bool, +b4: Bool, +b5: Bool, +b6: Bool, +b7: Bool, -b8: Bool, +h: {R.row_code(b3, b4, b5, b6, b7, b8) == 0n : Nat}) -> {b7 == True{} : Bool}:
  match b3 b4 b5 b6 b7:
    case True{} True{} True{} True{} True{}:
      {==}
    case True{} True{} True{} True{} False{}:
      absurd({False{} == True{} : Bool}, succ_ne_zero(6n, h))
    case True{} True{} True{} False{} _:
      absurd({b7 == True{} : Bool}, succ_ne_zero(5n, h))
    case True{} True{} False{} _ _:
      absurd({b7 == True{} : Bool}, succ_ne_zero(4n, h))
    case True{} False{} _ _ _:
      absurd({b7 == True{} : Bool}, succ_ne_zero(3n, h))
    case False{} _ _ _ _:
      absurd({b7 == True{} : Bool}, succ_ne_zero(2n, h))

def rc8(+b3: Bool, +b4: Bool, +b5: Bool, +b6: Bool, +b7: Bool, +b8: Bool, +h: {R.row_code(b3, b4, b5, b6, b7, b8) == 0n : Nat}) -> {b8 == True{} : Bool}:
  match b3 b4 b5 b6 b7 b8:
    case True{} True{} True{} True{} True{} True{}:
      {==}
    case True{} True{} True{} True{} True{} False{}:
      absurd({False{} == True{} : Bool}, succ_ne_zero(7n, h))
    case True{} True{} True{} True{} False{} _:
      absurd({b8 == True{} : Bool}, succ_ne_zero(6n, h))
    case True{} True{} True{} False{} _ _:
      absurd({b8 == True{} : Bool}, succ_ne_zero(5n, h))
    case True{} True{} False{} _ _ _:
      absurd({b8 == True{} : Bool}, succ_ne_zero(4n, h))
    case True{} False{} _ _ _ _:
      absurd({b8 == True{} : Bool}, succ_ne_zero(3n, h))
    case False{} _ _ _ _ _:
      absurd({b8 == True{} : Bool}, succ_ne_zero(2n, h))

def g0_code(+code: Nat, -rest: Nat, +h: {R.guard0(code, rest) == 0n : Nat}) -> {code == 0n : Nat}:
  match code:
    case 0n:
      {==}
    case 1n+k:
      absurd({1n+k == 0n : Nat}, succ_ne_zero(k, h))

def g0_rest(+code: Nat, +rest: Nat, +h: {R.guard0(code, rest) == 0n : Nat}) -> {rest == 0n : Nat}:
  match code:
    case 0n:
      h
    case 1n+k:
      absurd({rest == 0n : Nat}, succ_ne_zero(k, h))

# ================================================================ Law 14: lanes

def on_shift(+col: Nat, +color: Nat, +es: List<&2, R.Edge>) -> {Laws.on_lane(1n+col, color, R.shift(es)) == Laws.on_lane(col, color, es) : Bool}:
  match es:
    case Nil{}:
      {==}
    case Con{R.Edge{+c, +k}, +t}:
      %on_shift(col, color, t) : {Bool.or(Bool.and(Nat.is_eq(c, col), Nat.is_eq(k, color)), Laws.on_lane(1n+col, color, R.shift(t))) == Bool.or(Bool.and(Nat.is_eq(c, col), Nat.is_eq(k, color)), _) : Bool}
      {==}

def on_shift0(+color: Nat, +es: List<&2, R.Edge>) -> {Laws.on_lane(0n, color, R.shift(es)) == False{} : Bool}:
  match es:
    case Nil{}:
      {==}
    case Con{R.Edge{_, _}, +t}:
      on_shift0(color, t)

# An edge at column 0 is not on a lane at column 1+p.
def on_pick_a(+b: Bool, +c: Nat, +p: Nat, +color: Nat, +s: List<&2, R.Edge>) -> {Laws.on_lane(1n+p, color, R.pick(List<&2, R.Edge>, b, R.Edge{0n, c} <> s, s)) == Laws.on_lane(1n+p, color, s) : Bool}:
  match b:
    case True{}:
      {==}
    case False{}:
      {==}

def on_pick_r(+b: Bool, +c: Nat, +p: Nat, +color: Nat, +s: List<&2, R.Edge>) -> {Laws.on_lane(1n+p, color, R.pick(List<&2, R.Edge>, b, s, R.Edge{0n, c} <> s)) == Laws.on_lane(1n+p, color, s) : Bool}:
  match b:
    case True{}:
      {==}
    case False{}:
      {==}

# A1: a lane waiting for `id` is in `arrived` (edges_in).
def on_arrived(
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +col: Nat,
  +t: Nat,
  +color: Nat,
  +id: Nat,
  +hl: {R.lane_at(ls, col) == Some{R.Lane{t, color}} : Maybe<&2, R.Lane>},
  +ht: {Nat.is_eq(t, id) == True{} : Bool}
) -> {Laws.on_lane(col, color, R.arrived(ls, id)) == True{} : Bool}:
  match ls col:
    case Nil{} _:
      absurd({Laws.on_lane(col, color, []) == True{} : Bool}, none_ne_some(R.Lane, R.Lane{t, color}, hl))
    case Con{+h, +tl} 0n:
      %Equal.sym(Maybe<&2, R.Lane>, h, Some{R.Lane{t, color}}, hl) : {Laws.on_lane(0n, color, R.arrived(_ <> tl, id)) == True{} : Bool}
      %Equal.sym(Bool, Nat.is_eq(t, id), True{}, ht) : {Laws.on_lane(0n, color, R.pick(List<&2, R.Edge>, _, R.Edge{0n, color} <> R.shift(R.arrived(tl, id)), R.shift(R.arrived(tl, id)))) == True{} : Bool}
      or_l_true(Bool.and(True{}, Nat.is_eq(color, color)), Laws.on_lane(0n, color, R.shift(R.arrived(tl, id))), nat_eq_refl(color))
    case Con{None{}, +tl} 1n+p:
      Equal.trans(Bool, Laws.on_lane(1n+p, color, R.shift(R.arrived(tl, id))), Laws.on_lane(p, color, R.arrived(tl, id)), True{}, on_shift(p, color, R.arrived(tl, id)), on_arrived(tl, p, t, color, id, hl, ht))
    case Con{Some{R.Lane{+w, +c}}, +tl} 1n+p:
      +s = R.shift(R.arrived(tl, id))
      Equal.trans(Bool, Laws.on_lane(1n+p, color, R.pick(List<&2, R.Edge>, Nat.is_eq(w, id), R.Edge{0n, c} <> s, s)), Laws.on_lane(1n+p, color, s), True{}, on_pick_a(Nat.is_eq(w, id), c, p, color, s), Equal.trans(Bool, Laws.on_lane(1n+p, color, s), Laws.on_lane(p, color, R.arrived(tl, id)), True{}, on_shift(p, color, R.arrived(tl, id)), on_arrived(tl, p, t, color, id, hl, ht)))

# A2: a lane waiting for another commit is not in `arrived`.
def off_arrived(
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +col: Nat,
  +t: Nat,
  +color: Nat,
  +id: Nat,
  +hl: {R.lane_at(ls, col) == Some{R.Lane{t, color}} : Maybe<&2, R.Lane>},
  +ht: {Nat.is_eq(t, id) == False{} : Bool}
) -> {Laws.on_lane(col, color, R.arrived(ls, id)) == False{} : Bool}:
  match ls col:
    case Nil{} _:
      absurd({Laws.on_lane(col, color, []) == False{} : Bool}, none_ne_some(R.Lane, R.Lane{t, color}, hl))
    case Con{+h, +tl} 0n:
      %Equal.sym(Maybe<&2, R.Lane>, h, Some{R.Lane{t, color}}, hl) : {Laws.on_lane(0n, color, R.arrived(_ <> tl, id)) == False{} : Bool}
      %Equal.sym(Bool, Nat.is_eq(t, id), False{}, ht) : {Laws.on_lane(0n, color, R.pick(List<&2, R.Edge>, _, R.Edge{0n, color} <> R.shift(R.arrived(tl, id)), R.shift(R.arrived(tl, id)))) == False{} : Bool}
      on_shift0(color, R.arrived(tl, id))
    case Con{None{}, +tl} 1n+p:
      Equal.trans(Bool, Laws.on_lane(1n+p, color, R.shift(R.arrived(tl, id))), Laws.on_lane(p, color, R.arrived(tl, id)), False{}, on_shift(p, color, R.arrived(tl, id)), off_arrived(tl, p, t, color, id, hl, ht))
    case Con{Some{R.Lane{+w, +c}}, +tl} 1n+p:
      +s = R.shift(R.arrived(tl, id))
      Equal.trans(Bool, Laws.on_lane(1n+p, color, R.pick(List<&2, R.Edge>, Nat.is_eq(w, id), R.Edge{0n, c} <> s, s)), Laws.on_lane(1n+p, color, s), False{}, on_pick_a(Nat.is_eq(w, id), c, p, color, s), Equal.trans(Bool, Laws.on_lane(1n+p, color, s), Laws.on_lane(p, color, R.arrived(tl, id)), False{}, on_shift(p, color, R.arrived(tl, id)), off_arrived(tl, p, t, color, id, hl, ht)))

# A3: a lane waiting for another commit is in `remain` (passing).
def on_remain(
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +col: Nat,
  +t: Nat,
  +color: Nat,
  +id: Nat,
  +hl: {R.lane_at(ls, col) == Some{R.Lane{t, color}} : Maybe<&2, R.Lane>},
  +ht: {Nat.is_eq(t, id) == False{} : Bool}
) -> {Laws.on_lane(col, color, R.remain(ls, id)) == True{} : Bool}:
  match ls col:
    case Nil{} _:
      absurd({Laws.on_lane(col, color, []) == True{} : Bool}, none_ne_some(R.Lane, R.Lane{t, color}, hl))
    case Con{+h, +tl} 0n:
      %Equal.sym(Maybe<&2, R.Lane>, h, Some{R.Lane{t, color}}, hl) : {Laws.on_lane(0n, color, R.remain(_ <> tl, id)) == True{} : Bool}
      %Equal.sym(Bool, Nat.is_eq(t, id), False{}, ht) : {Laws.on_lane(0n, color, R.pick(List<&2, R.Edge>, _, R.shift(R.remain(tl, id)), R.Edge{0n, color} <> R.shift(R.remain(tl, id)))) == True{} : Bool}
      or_l_true(Bool.and(True{}, Nat.is_eq(color, color)), Laws.on_lane(0n, color, R.shift(R.remain(tl, id))), nat_eq_refl(color))
    case Con{None{}, +tl} 1n+p:
      Equal.trans(Bool, Laws.on_lane(1n+p, color, R.shift(R.remain(tl, id))), Laws.on_lane(p, color, R.remain(tl, id)), True{}, on_shift(p, color, R.remain(tl, id)), on_remain(tl, p, t, color, id, hl, ht))
    case Con{Some{R.Lane{+w, +c}}, +tl} 1n+p:
      +s = R.shift(R.remain(tl, id))
      Equal.trans(Bool, Laws.on_lane(1n+p, color, R.pick(List<&2, R.Edge>, Nat.is_eq(w, id), s, R.Edge{0n, c} <> s)), Laws.on_lane(1n+p, color, s), True{}, on_pick_r(Nat.is_eq(w, id), c, p, color, s), Equal.trans(Bool, Laws.on_lane(1n+p, color, s), Laws.on_lane(p, color, R.remain(tl, id)), True{}, on_shift(p, color, R.remain(tl, id)), on_remain(tl, p, t, color, id, hl, ht)))

# A4: the dot is not on a lane waiting for another commit.
def dot_off.k(
  +b: Bool,
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +rc: Nat,
  +col: Nat,
  +t: Nat,
  +color: Nat,
  +id: Nat,
  +heq: {Nat.is_eq(rc, col) == b : Bool},
  +hl: {R.lane_at(ls, col) == Some{R.Lane{t, color}} : Maybe<&2, R.Lane>},
  +ht: {Nat.is_eq(t, id) == False{} : Bool},
  +h7: {R.col_ok(R.lane_at(ls, rc), id) == True{} : Bool}
) -> {b == False{} : Bool}:
  match b:
    case False{}:
      {==}
    case True{}:
      +er = nat_eq_true(rc, col, heq)
      +e1 = Equal.cong(Nat, Bool, z => R.col_ok(R.lane_at(ls, z), id), rc, col, er)
      +e2 = Equal.cong(Maybe<&2, R.Lane>, Bool, m => R.col_ok(m, id), R.lane_at(ls, col), Some{R.Lane{t, color}}, hl)
      +e3 = Equal.trans(Bool, R.col_ok(R.lane_at(ls, rc), id), R.col_ok(R.lane_at(ls, col), id), False{}, e1, Equal.trans(Bool, R.col_ok(R.lane_at(ls, col), id), Nat.is_eq(t, id), False{}, e2, ht))
      absurd({True{} == False{} : Bool}, true_ne_false(Equal.trans(Bool, True{}, R.col_ok(R.lane_at(ls, rc), id), False{}, Equal.sym(Bool, R.col_ok(R.lane_at(ls, rc), id), True{}, h7), e3)))

# K1: clearing the lanes of `id` keeps a lane waiting for another commit.
def clear_keep(
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +col: Nat,
  +t: Nat,
  +color: Nat,
  +id: Nat,
  +hl: {R.lane_at(ls, col) == Some{R.Lane{t, color}} : Maybe<&2, R.Lane>},
  +ht: {Nat.is_eq(t, id) == False{} : Bool}
) -> {R.lane_at(R.clear(ls, id), col) == Some{R.Lane{t, color}} : Maybe<&2, R.Lane>}:
  match ls col:
    case Nil{} _:
      absurd({R.lane_at([], col) == Some{R.Lane{t, color}} : Maybe<&2, R.Lane>}, none_ne_some(R.Lane, R.Lane{t, color}, hl))
    case Con{+h, +tl} 0n:
      %Equal.sym(Maybe<&2, R.Lane>, h, Some{R.Lane{t, color}}, hl) : {R.lane_at(R.clear(_ <> tl, id), 0n) == Some{R.Lane{t, color}} : Maybe<&2, R.Lane>}
      %Equal.sym(Bool, Nat.is_eq(t, id), False{}, ht) : {R.pick(Maybe<&2, R.Lane>, _, None{}, Some{R.Lane{t, color}}) == Some{R.Lane{t, color}} : Maybe<&2, R.Lane>}
      {==}
    case Con{None{}, +tl} 1n+p:
      clear_keep(tl, p, t, color, id, hl, ht)
    case Con{Some{R.Lane{_, _}}, +tl} 1n+p:
      clear_keep(tl, p, t, color, id, hl, ht)

def set_same(+ls: List<&2, Maybe<&2, R.Lane>>, +k: Nat, +w: Nat, +c: Nat) -> {R.lane_at(R.set_lane(ls, k, w, c), k) == Some{R.Lane{w, c}} : Maybe<&2, R.Lane>}:
  match ls k:
    case Nil{} 0n:
      {==}
    case Nil{} 1n+p:
      set_same([], p, w, c)
    case Con{_, _} 0n:
      {==}
    case Con{_, +t} 1n+p:
      set_same(t, p, w, c)

# Setting a free column keeps every other lane.
def set_keep(
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +k: Nat,
  +col: Nat,
  +w: Nat,
  +c: Nat,
  +l: R.Lane,
  +hk: {R.lane_at(ls, k) == None{} : Maybe<&2, R.Lane>},
  +hl: {R.lane_at(ls, col) == Some{l} : Maybe<&2, R.Lane>}
) -> {R.lane_at(R.set_lane(ls, k, w, c), col) == Some{l} : Maybe<&2, R.Lane>}:
  match ls k col:
    case Nil{} _ _:
      absurd({R.lane_at(R.set_lane([], k, w, c), col) == Some{l} : Maybe<&2, R.Lane>}, none_ne_some(R.Lane, l, hl))
    case Con{+h, _} 0n 0n:
      absurd({R.lane_at(R.set_lane(ls, 0n, w, c), 0n) == Some{l} : Maybe<&2, R.Lane>}, none_ne_some(R.Lane, l, Equal.trans(Maybe<&2, R.Lane>, None{}, h, Some{l}, Equal.sym(Maybe<&2, R.Lane>, h, None{}, hk), hl)))
    case Con{_, _} 0n 1n+_:
      hl
    case Con{_, _} 1n+_ 0n:
      hl
    case Con{_, +t} 1n+p 1n+q:
      set_keep(t, p, q, w, c, l, hk, hl)

def open_one_keep(
  +m: Maybe<&2, R.Lane>,
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +k: Nat,
  +p: Nat,
  +c: Nat,
  +col: Nat,
  +l: R.Lane,
  +hm: {R.lane_at(ls, k) == m : Maybe<&2, R.Lane>},
  +hl: {R.lane_at(ls, col) == Some{l} : Maybe<&2, R.Lane>}
) -> {R.lane_at(R.OpenRes.lanes(R.open_one(m, ls, k, p, c)), col) == Some{l} : Maybe<&2, R.Lane>}:
  match m:
    case None{}:
      set_keep(ls, k, col, p, c, l, hm, hl)
    case Some{_}:
      hl

# K2: opening and joining leaving edges keeps every open lane.
def open_keep(
  +ps: List<&2, Nat>,
  +es: List<&2, R.Edge>,
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +col: Nat,
  +l: R.Lane,
  +hl: {R.lane_at(ls, col) == Some{l} : Maybe<&2, R.Lane>}
) -> {R.lane_at(R.OpenRes.lanes(R.open_outs(ps, es, ls)), col) == Some{l} : Maybe<&2, R.Lane>}:
  match ps es:
    case Nil{} Nil{}:
      hl
    case Con{+p, +pt} Con{R.Edge{+k, +c}, +et}:
      +s = R.open_one(R.lane_at(ls, k), ls, k, p, c)
      open_keep(pt, et, R.OpenRes.lanes(s), col, l, open_one_keep(R.lane_at(ls, k), ls, k, p, c, col, l, {==}, hl))
    case Nil{} Con{_, _}:
      hl
    case Con{_, _} Nil{}:
      hl

# A leaving edge that opens or joins leaves its lane waiting for its parent.
def open_one_sets(
  +m: Maybe<&2, R.Lane>,
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +k: Nat,
  +p: Nat,
  +c: Nat,
  +hm: {R.lane_at(ls, k) == m : Maybe<&2, R.Lane>},
  +hs: {R.OpenRes.ok(R.open_one(m, ls, k, p, c)) == True{} : Bool}
) -> {R.lane_at(R.OpenRes.lanes(R.open_one(m, ls, k, p, c)), k) == Some{R.Lane{p, c}} : Maybe<&2, R.Lane>}:
  match m:
    case None{}:
      set_same(ls, k, p, c)
    case Some{R.Lane{+w, +c2}}:
      +ew = nat_eq_true(w, p, and_l(Nat.is_eq(w, p), Nat.is_eq(c2, c), hs))
      +ec = nat_eq_true(c2, c, and_r(Nat.is_eq(w, p), Nat.is_eq(c2, c), hs))
      %ew : {R.lane_at(ls, k) == Some{R.Lane{_, c}} : Maybe<&2, R.Lane>}
      %ec : {R.lane_at(ls, k) == Some{R.Lane{w, _}} : Maybe<&2, R.Lane>}
      hm

def put_head(+rt: List<&2, Maybe<&2, R.Lane>>, +h: Maybe<&2, R.Lane>, +l: R.Lane, +hl: {h == Some{l} : Maybe<&2, R.Lane>}) -> {R.lane_at(R.trim.put(rt, h), 0n) == Some{l} : Maybe<&2, R.Lane>}:
  match rt h:
    case Nil{} None{}:
      absurd({R.lane_at([], 0n) == Some{l} : Maybe<&2, R.Lane>}, none_ne_some(R.Lane, l, hl))
    case Nil{} Some{_}:
      hl
    case Con{_, _} _:
      hl

def put_tail(+rt: List<&2, Maybe<&2, R.Lane>>, +h: Maybe<&2, R.Lane>, +p: Nat, +l: R.Lane, +ih: {R.lane_at(rt, p) == Some{l} : Maybe<&2, R.Lane>}) -> {R.lane_at(R.trim.put(rt, h), 1n+p) == Some{l} : Maybe<&2, R.Lane>}:
  match rt:
    case Nil{}:
      absurd({R.lane_at(R.trim.put([], h), 1n+p) == Some{l} : Maybe<&2, R.Lane>}, none_ne_some(R.Lane, l, ih))
    case Con{_, _}:
      ih

# K4: trimming free lanes at the right end keeps every open lane.
def trim_keep(+ls: List<&2, Maybe<&2, R.Lane>>, +col: Nat, +l: R.Lane, +hl: {R.lane_at(ls, col) == Some{l} : Maybe<&2, R.Lane>}) -> {R.lane_at(R.trim(ls), col) == Some{l} : Maybe<&2, R.Lane>}:
  match ls col:
    case Nil{} _:
      absurd({R.lane_at([], col) == Some{l} : Maybe<&2, R.Lane>}, none_ne_some(R.Lane, l, hl))
    case Con{+h, +t} 0n:
      put_head(R.trim(t), h, l, hl)
    case Con{+h, +t} 1n+p:
      put_tail(R.trim(t), h, p, l, trim_keep(t, p, l, hl))

# ================================================================ Law 14: soundness

def lane_reach.k(
  +b: Bool,
  +id: Nat,
  +t: Nat,
  +col: Nat,
  +color: Nat,
  +rc: Nat,
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +e: List<&2, Nat>,
  +outs: List<&2, R.Edge>,
  +ct: List<&2, R.Commit>,
  +rt: List<&2, R.Row>,
  +heq: {Nat.is_eq(t, id) == b : Bool},
  +hl: {R.lane_at(ls, col) == Some{R.Lane{t, color}} : Maybe<&2, R.Lane>},
  +h7: {R.col_ok(R.lane_at(ls, rc), id) == True{} : Bool},
  ih_fn: {R.lane_at(R.trim(R.OpenRes.lanes(R.open_outs(e, outs, R.clear(ls, id)))), col) == Some{R.Lane{t, color}} : Maybe<&2, R.Lane>} -> {Laws.reaches(col, color, t, ct, rt) == True{} : Bool}
) -> {Laws.reaches.pick(Laws.on_lane(col, color, R.arrived(ls, id)), Nat.is_eq(id, t), Bool.and(Laws.on_lane(col, color, R.remain(ls, id)), Bool.and(Bool.not(Nat.is_eq(rc, col)), Bool.and(Bool.not(Nat.is_eq(id, t)), Laws.reaches(col, color, t, ct, rt))))) == True{} : Bool}:
  match b:
    case True{}:
      pick_true(Laws.on_lane(col, color, R.arrived(ls, id)), Nat.is_eq(id, t), Bool.and(Laws.on_lane(col, color, R.remain(ls, id)), Bool.and(Bool.not(Nat.is_eq(rc, col)), Bool.and(Bool.not(Nat.is_eq(id, t)), Laws.reaches(col, color, t, ct, rt)))), on_arrived(ls, col, t, color, id, hl, heq), eq_flip(t, id, True{}, heq))
    case False{}:
      +hid = eq_flip(t, id, False{}, heq)
      +keep = trim_keep(R.OpenRes.lanes(R.open_outs(e, outs, R.clear(ls, id))), col, R.Lane{t, color}, open_keep(e, outs, R.clear(ls, id), col, R.Lane{t, color}, clear_keep(ls, col, t, color, id, hl, heq)))
      +down = and_intro(Bool.not(Nat.is_eq(id, t)), Laws.reaches(col, color, t, ct, rt), not_false(Nat.is_eq(id, t), hid), ih_fn(keep))
      +nodot = not_false(Nat.is_eq(rc, col), dot_off.k(Nat.is_eq(rc, col), ls, rc, col, t, color, id, {==}, hl, heq, h7))
      +rest = and_intro(Bool.not(Nat.is_eq(rc, col)), Bool.and(Bool.not(Nat.is_eq(id, t)), Laws.reaches(col, color, t, ct, rt)), nodot, down)
      pick_false(Laws.on_lane(col, color, R.arrived(ls, id)), Nat.is_eq(id, t), Bool.and(Laws.on_lane(col, color, R.remain(ls, id)), Bool.and(Bool.not(Nat.is_eq(rc, col)), Bool.and(Bool.not(Nat.is_eq(id, t)), Laws.reaches(col, color, t, ct, rt)))), off_arrived(ls, col, t, color, id, hl, heq), and_intro(Laws.on_lane(col, color, R.remain(ls, id)), Bool.and(Bool.not(Nat.is_eq(rc, col)), Bool.and(Bool.not(Nat.is_eq(id, t)), Laws.reaches(col, color, t, ct, rt))), on_remain(ls, col, t, color, id, hl, heq), rest))

# Every lane open at the top of `rows` reaches its target, or runs off the end.
def lane_reach(
  +cs: List<&2, R.Commit>,
  +rows: List<&2, R.Row>,
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +seen: List<&2, Nat>,
  +fin: List<&2, Maybe<&2, Nat>>,
  +col: Nat,
  +t: Nat,
  +color: Nat,
  +hl: {R.lane_at(ls, col) == Some{R.Lane{t, color}} : Maybe<&2, R.Lane>},
  +hc: {R.check_rows(cs, rows, ls, seen, fin) == 0n : Nat}
) -> {Laws.reaches(col, color, t, cs, rows) == True{} : Bool}:
  match cs rows:
    case Nil{} _:
      {==}
    case Con{_, _} Nil{}:
      {==}
    case Con{R.Commit{+id, +ps, +tr}, +ct} Con{R.Row{+rc, +rcolor, +merge, +rtr, +w, +ins, +outs, +passing}, +rt}:
      +e = R.eff_of(tr, ps)
      +o = R.open_outs(e, outs, R.clear(ls, id))
      +b3 = R.bool_eq(rtr, tr)
      +b4 = R.bool_eq(merge, R.is_merge(e))
      +b5 = R.edges_eq(ins, R.arrived(ls, id))
      +b6 = R.edges_eq(passing, R.remain(ls, id))
      +b7 = R.col_ok(R.lane_at(ls, rc), id)
      +b8 = R.OpenRes.ok(o)
      +next = R.check_rows(ct, rt, R.trim(R.OpenRes.lanes(o)), id <> seen, fin)
      +hcode = g0_code(R.row_code(b3, b4, b5, b6, b7, b8), next, hc)
      +hrec = g0_rest(R.row_code(b3, b4, b5, b6, b7, b8), next, hc)
      +ein = edges_eq_true(ins, R.arrived(ls, id), rc5(b3, b4, b5, b6, b7, b8, hcode))
      +epass = edges_eq_true(passing, R.remain(ls, id), rc6(b3, b4, b5, b6, b7, b8, hcode))
      +h7 = rc7(b3, b4, b5, b6, b7, b8, hcode)
      %Equal.sym(List<&2, R.Edge>, ins, R.arrived(ls, id), ein) : {Laws.reaches.pick(Laws.on_lane(col, color, _), Nat.is_eq(id, t), Bool.and(Laws.on_lane(col, color, passing), Bool.and(Bool.not(Nat.is_eq(rc, col)), Bool.and(Bool.not(Nat.is_eq(id, t)), Laws.reaches(col, color, t, ct, rt))))) == True{} : Bool}
      %Equal.sym(List<&2, R.Edge>, passing, R.remain(ls, id), epass) : {Laws.reaches.pick(Laws.on_lane(col, color, R.arrived(ls, id)), Nat.is_eq(id, t), Bool.and(Laws.on_lane(col, color, _), Bool.and(Bool.not(Nat.is_eq(rc, col)), Bool.and(Bool.not(Nat.is_eq(id, t)), Laws.reaches(col, color, t, ct, rt))))) == True{} : Bool}
      lane_reach.k(Nat.is_eq(t, id), id, t, col, color, rc, ls, e, outs, ct, rt, {==}, hl, h7, hk => lane_reach(ct, rt, R.trim(R.OpenRes.lanes(o)), id <> seen, fin, col, t, color, hk, hrec))

# Every leaving edge of a row reaches its parent.
def outs_sound(
  +ps: List<&2, Nat>,
  +es: List<&2, R.Edge>,
  +ls1: List<&2, Maybe<&2, R.Lane>>,
  +ct: List<&2, R.Commit>,
  +rt: List<&2, R.Row>,
  +seen: List<&2, Nat>,
  +fin: List<&2, Maybe<&2, Nat>>,
  +hrec: {R.check_rows(ct, rt, R.trim(R.OpenRes.lanes(R.open_outs(ps, es, ls1))), seen, fin) == 0n : Nat},
  +hok: {R.OpenRes.ok(R.open_outs(ps, es, ls1)) == True{} : Bool}
) -> {Laws.outs_reach(ps, es, ct, rt) == True{} : Bool}:
  match ps es:
    case Nil{} Nil{}:
      {==}
    case Con{+p, +pt} Con{R.Edge{+k, +c}, +et}:
      +s = R.open_one(R.lane_at(ls1, k), ls1, k, p, c)
      +r = R.open_outs(pt, et, R.OpenRes.lanes(s))
      +hs = and_l(R.OpenRes.ok(s), R.OpenRes.ok(r), hok)
      +hr = and_r(R.OpenRes.ok(s), R.OpenRes.ok(r), hok)
      +hset = open_one_sets(R.lane_at(ls1, k), ls1, k, p, c, {==}, hs)
      +hfin = open_keep(pt, et, R.OpenRes.lanes(s), k, R.Lane{p, c}, hset)
      +reach = lane_reach(ct, rt, R.trim(R.OpenRes.lanes(r)), seen, fin, k, p, c, trim_keep(R.OpenRes.lanes(r), k, R.Lane{p, c}, hfin), hrec)
      and_intro(Laws.reaches(k, c, p, ct, rt), Laws.outs_reach(pt, et, ct, rt), reach, outs_sound(pt, et, R.OpenRes.lanes(s), ct, rt, seen, fin, hrec, hr))
    case Nil{} Con{_, _}:
      absurd({False{} == True{} : Bool}, false_ne_true(hok))
    case Con{_, _} Nil{}:
      absurd({False{} == True{} : Bool}, false_ne_true(hok))

def rows_sound(
  +cs: List<&2, R.Commit>,
  +rows: List<&2, R.Row>,
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +seen: List<&2, Nat>,
  +fin: List<&2, Maybe<&2, Nat>>,
  +hc: {R.check_rows(cs, rows, ls, seen, fin) == 0n : Nat}
) -> {Laws.law14(cs, rows) == True{} : Bool}:
  match cs rows:
    case Nil{} Nil{}:
      {==}
    case Nil{} Con{_, _}:
      absurd({False{} == True{} : Bool}, succ_ne_zero(0n, hc))
    case Con{_, _} Nil{}:
      absurd({False{} == True{} : Bool}, succ_ne_zero(1n, hc))
    case Con{R.Commit{+id, +ps, +tr}, +ct} Con{R.Row{+rc, +rcolor, +merge, +rtr, +w, +ins, +outs, +passing}, +rt}:
      +e = R.eff_of(tr, ps)
      +o = R.open_outs(e, outs, R.clear(ls, id))
      +b3 = R.bool_eq(rtr, tr)
      +b4 = R.bool_eq(merge, R.is_merge(e))
      +b5 = R.edges_eq(ins, R.arrived(ls, id))
      +b6 = R.edges_eq(passing, R.remain(ls, id))
      +b7 = R.col_ok(R.lane_at(ls, rc), id)
      +b8 = R.OpenRes.ok(o)
      +next = R.check_rows(ct, rt, R.trim(R.OpenRes.lanes(o)), id <> seen, fin)
      +hcode = g0_code(R.row_code(b3, b4, b5, b6, b7, b8), next, hc)
      +hrec = g0_rest(R.row_code(b3, b4, b5, b6, b7, b8), next, hc)
      +flags = and_intro(b3, b4, rc3(b3, b4, b5, b6, b7, b8, hcode), rc4(b3, b4, b5, b6, b7, b8, hcode))
      +outs_ok = outs_sound(e, outs, R.clear(ls, id), ct, rt, id <> seen, fin, hrec, rc8(b3, b4, b5, b6, b7, b8, hcode))
      and_intro(Bool.and(b3, b4), Bool.and(Laws.outs_reach(e, outs, ct, rt), Laws.law14(ct, rt)), flags, and_intro(Laws.outs_reach(e, outs, ct, rt), Laws.law14(ct, rt), outs_ok, rows_sound(ct, rt, R.trim(R.OpenRes.lanes(o)), id <> seen, fin, hrec)))

def Laws.check_layout_is_sound(cs, rows, fin, h):
  rows_sound(cs, rows, [], [], fin, h)

# ================================================================ Law 14: witness helpers

def not_true(+b: Bool, +h: {Bool.not(b) == True{} : Bool}) -> {b == False{} : Bool}:
  match b:
    case False{}:
      {==}
    case True{}:
      absurd({True{} == False{} : Bool}, false_ne_true(h))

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

def gok(+ok: Bool, -k: Nat, -rest: Nat, +h: {R.guard(ok, 1n+k, rest) == 0n : Nat}) -> {ok == True{} : Bool}:
  match ok:
    case True{}:
      {==}
    case False{}:
      absurd({False{} == True{} : Bool}, succ_ne_zero(k, h))

def grest(+ok: Bool, -k: Nat, +rest: Nat, +h: {R.guard(ok, 1n+k, rest) == 0n : Nat}) -> {rest == 0n : Nat}:
  match ok:
    case True{}:
      h
    case False{}:
      absurd({rest == 0n : Nat}, succ_ne_zero(k, h))

def bool_refl(+b: Bool) -> {R.bool_eq(b, b) == True{} : Bool}:
  match b:
    case True{}:
      {==}
    case False{}:
      {==}

def edges_refl(+xs: List<&2, R.Edge>) -> {R.edges_eq(xs, xs) == True{} : Bool}:
  match xs:
    case Nil{}:
      {==}
    case Con{R.Edge{+c, +k}, +t}:
      and_intro(Bool.and(Nat.is_eq(c, c), Nat.is_eq(k, k)), R.edges_eq(t, t), and_intro(Nat.is_eq(c, c), Nat.is_eq(k, k), nat_eq_refl(c), nat_eq_refl(k)), edges_refl(t))

def mnats_refl(+xs: List<&2, Maybe<&2, Nat>>) -> {R.mnats_eq(xs, xs) == True{} : Bool}:
  match xs:
    case Nil{}:
      {==}
    case Con{None{}, +t}:
      mnats_refl(t)
    case Con{Some{+x}, +t}:
      and_intro(Nat.is_eq(x, x), R.mnats_eq(t, t), nat_eq_refl(x), mnats_refl(t))

def rc_zero(
  +b3: Bool, +b4: Bool, +b5: Bool, +b6: Bool, +b7: Bool, +b8: Bool,
  +h3: {b3 == True{} : Bool}, +h4: {b4 == True{} : Bool}, +h5: {b5 == True{} : Bool},
  +h6: {b6 == True{} : Bool}, +h7: {b7 == True{} : Bool}, +h8: {b8 == True{} : Bool}
) -> {R.row_code(b3, b4, b5, b6, b7, b8) == 0n : Nat}:
  %Equal.sym(Bool, b3, True{}, h3) : {R.row_code(_, b4, b5, b6, b7, b8) == 0n : Nat}
  %Equal.sym(Bool, b4, True{}, h4) : {R.row_code(True{}, _, b5, b6, b7, b8) == 0n : Nat}
  %Equal.sym(Bool, b5, True{}, h5) : {R.row_code(True{}, True{}, _, b6, b7, b8) == 0n : Nat}
  %Equal.sym(Bool, b6, True{}, h6) : {R.row_code(True{}, True{}, True{}, _, b7, b8) == 0n : Nat}
  %Equal.sym(Bool, b7, True{}, h7) : {R.row_code(True{}, True{}, True{}, True{}, _, b8) == 0n : Nat}
  %Equal.sym(Bool, b8, True{}, h8) : {R.row_code(True{}, True{}, True{}, True{}, True{}, _) == 0n : Nat}
  {==}

# ================================================================ Law 14: reference rows pass the checks

def lane_at_free(+ls: List<&2, Maybe<&2, R.Lane>>) -> {R.lane_at(ls, R.free_column(ls)) == None{} : Maybe<&2, R.Lane>}:
  match ls:
    case Nil{}:
      {==}
    case Con{None{}, _}:
      {==}
    case Con{Some{_}, +t}:
      lane_at_free(t)

# A column that is free or arrives at `id` is free after clearing `id`.
def clear_frees(
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +col: Nat,
  +id: Nat,
  +h: {R.col_ok(R.lane_at(ls, col), id) == True{} : Bool}
) -> {R.lane_at(R.clear(ls, id), col) == None{} : Maybe<&2, R.Lane>}:
  match ls col:
    case Nil{} _:
      {==}
    case Con{None{}, _} 0n:
      {==}
    case Con{Some{R.Lane{+w, +c}}, _} 0n:
      %Equal.sym(Bool, Nat.is_eq(w, id), True{}, h) : {R.pick(Maybe<&2, R.Lane>, _, None{}, Some{R.Lane{w, c}}) == None{} : Maybe<&2, R.Lane>}
      {==}
    case Con{None{}, +t} 1n+p:
      clear_frees(t, p, id, h)
    case Con{Some{R.Lane{_, _}}, +t} 1n+p:
      clear_frees(t, p, id, h)

# The first arriving edge sits on a lane waiting for `id`.
def hd_ok(ls: List<&2, Maybe<&2, R.Lane>>, es: List<&2, R.Edge>, +id: Nat) -> Bool:
  match es:
    case Nil{}:
      True{}
    case Con{R.Edge{k, _}, _}:
      R.col_ok(R.lane_at(ls, k), id)

def hd_shift(+h: Maybe<&2, R.Lane>, +t: List<&2, Maybe<&2, R.Lane>>, +es: List<&2, R.Edge>, +id: Nat) -> {hd_ok(h <> t, R.shift(es), id) == hd_ok(t, es, id) : Bool}:
  match es:
    case Nil{}:
      {==}
    case Con{R.Edge{_, _}, _}:
      {==}

def hd_arrived.k(
  +b: Bool,
  +w: Nat,
  +c: Nat,
  +t: List<&2, Maybe<&2, R.Lane>>,
  +id: Nat,
  +heq: {Nat.is_eq(w, id) == b : Bool},
  +ih: {hd_ok(t, R.arrived(t, id), id) == True{} : Bool}
) -> {hd_ok(Some{R.Lane{w, c}} <> t, R.pick(List<&2, R.Edge>, b, R.Edge{0n, c} <> R.shift(R.arrived(t, id)), R.shift(R.arrived(t, id))), id) == True{} : Bool}:
  match b:
    case True{}:
      heq
    case False{}:
      Equal.trans(Bool, hd_ok(Some{R.Lane{w, c}} <> t, R.shift(R.arrived(t, id)), id), hd_ok(t, R.arrived(t, id), id), True{}, hd_shift(Some{R.Lane{w, c}}, t, R.arrived(t, id), id), ih)

def hd_arrived(+ls: List<&2, Maybe<&2, R.Lane>>, +id: Nat) -> {hd_ok(ls, R.arrived(ls, id), id) == True{} : Bool}:
  match ls:
    case Nil{}:
      {==}
    case Con{None{}, +t}:
      Equal.trans(Bool, hd_ok(None{} <> t, R.shift(R.arrived(t, id)), id), hd_ok(t, R.arrived(t, id), id), True{}, hd_shift(None{}, t, R.arrived(t, id), id), hd_arrived(t, id))
    case Con{Some{R.Lane{+w, +c}}, +t}:
      hd_arrived.k(Nat.is_eq(w, id), w, c, t, id, {==}, hd_arrived(t, id))

# A lane found by `find_waiting` can be joined.
def jat(m: Maybe<&2, R.Lane>, +p: Nat, +c: Nat) -> Bool:
  match m:
    case None{}:
      False{}
    case Some{l}:
      R.join_ok(l, p, c)

def jm(ls: List<&2, Maybe<&2, R.Lane>>, m: Maybe<&2, R.Edge>, +p: Nat) -> Bool:
  match m:
    case None{}:
      True{}
    case Some{R.Edge{k, c}}:
      jat(R.lane_at(ls, k), p, c)

def jm_shift(+h: Maybe<&2, R.Lane>, +t: List<&2, Maybe<&2, R.Lane>>, +m: Maybe<&2, R.Edge>, +p: Nat) -> {jm(h <> t, R.shift_m(m), p) == jm(t, m, p) : Bool}:
  match m:
    case None{}:
      {==}
    case Some{R.Edge{_, _}}:
      {==}

def fw_ok.k(
  +b: Bool,
  +w: Nat,
  +c: Nat,
  +t: List<&2, Maybe<&2, R.Lane>>,
  +p: Nat,
  +heq: {Nat.is_eq(w, p) == b : Bool},
  +ih: {jm(t, R.find_waiting(t, p), p) == True{} : Bool}
) -> {jm(Some{R.Lane{w, c}} <> t, R.pick(Maybe<&2, R.Edge>, b, Some{R.Edge{0n, c}}, R.shift_m(R.find_waiting(t, p))), p) == True{} : Bool}:
  match b:
    case True{}:
      and_intro(Nat.is_eq(w, p), Nat.is_eq(c, c), heq, nat_eq_refl(c))
    case False{}:
      Equal.trans(Bool, jm(Some{R.Lane{w, c}} <> t, R.shift_m(R.find_waiting(t, p)), p), jm(t, R.find_waiting(t, p), p), True{}, jm_shift(Some{R.Lane{w, c}}, t, R.find_waiting(t, p), p), ih)

def fw_ok(+ls: List<&2, Maybe<&2, R.Lane>>, +p: Nat) -> {jm(ls, R.find_waiting(ls, p), p) == True{} : Bool}:
  match ls:
    case Nil{}:
      {==}
    case Con{None{}, +t}:
      Equal.trans(Bool, jm(None{} <> t, R.shift_m(R.find_waiting(t, p)), p), jm(t, R.find_waiting(t, p), p), True{}, jm_shift(None{}, t, R.find_waiting(t, p), p), fw_ok(t, p))
    case Con{Some{R.Lane{+w, +c}}, +t}:
      fw_ok.k(Nat.is_eq(w, p), w, c, t, p, {==}, fw_ok(t, p))

# Joining a lane `jat` accepts leaves the lanes as they are.
def join_open(
  +m: Maybe<&2, R.Lane>,
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +k: Nat,
  +p: Nat,
  +c: Nat,
  +h: {jat(m, p, c) == True{} : Bool}
) -> {R.open_one(m, ls, k, p, c) == R.OpenRes{True{}, ls} : R.OpenRes}:
  match m:
    case None{}:
      absurd({R.open_one(None{}, ls, k, p, c) == R.OpenRes{True{}, ls} : R.OpenRes}, false_ne_true(h))
    case Some{+l}:
      %Equal.sym(Bool, R.join_ok(l, p, c), True{}, h) : {R.OpenRes{_, ls} == R.OpenRes{True{}, ls} : R.OpenRes}
      {==}

def one_open(
  +found: Maybe<&2, R.Edge>,
  +p: Nat,
  +pt: List<&2, Nat>,
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +nc: Nat,
  +hf: {jm(ls, found, p) == True{} : Bool},
  ih_fn: @l2: List<&2, Maybe<&2, R.Lane>> -> @n2: Nat -> {R.open_outs(pt, R.PP.outs(R.others(pt, l2, n2)), l2) == R.OpenRes{True{}, R.PP.lanes(R.others(pt, l2, n2))} : R.OpenRes}
) -> {R.open_outs(p <> pt, R.One.edge(R.one(found, p, ls, nc)) <> R.PP.outs(R.others(pt, R.One.lanes(R.one(found, p, ls, nc)), R.One.nc(R.one(found, p, ls, nc)))), ls) == R.OpenRes{True{}, R.PP.lanes(R.others(pt, R.One.lanes(R.one(found, p, ls, nc)), R.One.nc(R.one(found, p, ls, nc))))} : R.OpenRes}:
  match found:
    case Some{R.Edge{+k, +c}}:
      +rest = R.PP.outs(R.others(pt, ls, nc))
      %Equal.sym(R.OpenRes, R.open_one(R.lane_at(ls, k), ls, k, p, c), R.OpenRes{True{}, ls}, join_open(R.lane_at(ls, k), ls, k, p, c, hf)) : {R.OpenRes{Bool.and(R.OpenRes.ok(_), R.OpenRes.ok(R.open_outs(pt, rest, R.OpenRes.lanes(_)))), R.OpenRes.lanes(R.open_outs(pt, rest, R.OpenRes.lanes(_)))} == R.OpenRes{True{}, R.PP.lanes(R.others(pt, ls, nc))} : R.OpenRes}
      %Equal.sym(R.OpenRes, R.open_outs(pt, rest, ls), R.OpenRes{True{}, R.PP.lanes(R.others(pt, ls, nc))}, ih_fn(ls, nc)) : {R.OpenRes{Bool.and(True{}, R.OpenRes.ok(_)), R.OpenRes.lanes(_)} == R.OpenRes{True{}, R.PP.lanes(R.others(pt, ls, nc))} : R.OpenRes}
      {==}
    case None{}:
      +f = R.free_column(ls)
      +l2 = R.set_lane(ls, f, p, nc)
      +n2 = R.next_color(nc)
      +rest = R.PP.outs(R.others(pt, l2, n2))
      %Equal.sym(Maybe<&2, R.Lane>, R.lane_at(ls, f), None{}, lane_at_free(ls)) : {R.OpenRes{Bool.and(R.OpenRes.ok(R.open_one(_, ls, f, p, nc)), R.OpenRes.ok(R.open_outs(pt, rest, R.OpenRes.lanes(R.open_one(_, ls, f, p, nc))))), R.OpenRes.lanes(R.open_outs(pt, rest, R.OpenRes.lanes(R.open_one(_, ls, f, p, nc))))} == R.OpenRes{True{}, R.PP.lanes(R.others(pt, l2, n2))} : R.OpenRes}
      %Equal.sym(R.OpenRes, R.open_outs(pt, rest, l2), R.OpenRes{True{}, R.PP.lanes(R.others(pt, l2, n2))}, ih_fn(l2, n2)) : {R.OpenRes{Bool.and(True{}, R.OpenRes.ok(_)), R.OpenRes.lanes(_)} == R.OpenRes{True{}, R.PP.lanes(R.others(pt, l2, n2))} : R.OpenRes}
      {==}

# The checker opens and joins exactly the lanes the reference placement does.
def others_open(+ps: List<&2, Nat>, +ls: List<&2, Maybe<&2, R.Lane>>, +nc: Nat) -> {R.open_outs(ps, R.PP.outs(R.others(ps, ls, nc)), ls) == R.OpenRes{True{}, R.PP.lanes(R.others(ps, ls, nc))} : R.OpenRes}:
  match ps:
    case Nil{}:
      {==}
    case Con{+p, +pt}:
      one_open(R.find_waiting(ls, p), p, pt, ls, nc, fw_ok(ls, p), l2 => n2 => others_open(pt, l2, n2))

def parents_open(
  +ps: List<&2, Nat>,
  +col: Nat,
  +color: Nat,
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +nc: Nat,
  +hfree: {R.lane_at(ls, col) == None{} : Maybe<&2, R.Lane>}
) -> {R.open_outs(ps, R.PP.outs(R.parents(ps, col, color, ls, nc)), ls) == R.OpenRes{True{}, R.PP.lanes(R.parents(ps, col, color, ls, nc))} : R.OpenRes}:
  match ps:
    case Nil{}:
      {==}
    case Con{+first, +rest}:
      +l2 = R.set_lane(ls, col, first, color)
      +outs = R.PP.outs(R.others(rest, l2, nc))
      %Equal.sym(Maybe<&2, R.Lane>, R.lane_at(ls, col), None{}, hfree) : {R.OpenRes{Bool.and(R.OpenRes.ok(R.open_one(_, ls, col, first, color)), R.OpenRes.ok(R.open_outs(rest, outs, R.OpenRes.lanes(R.open_one(_, ls, col, first, color))))), R.OpenRes.lanes(R.open_outs(rest, outs, R.OpenRes.lanes(R.open_one(_, ls, col, first, color))))} == R.OpenRes{True{}, R.PP.lanes(R.others(rest, l2, nc))} : R.OpenRes}
      %Equal.sym(R.OpenRes, R.open_outs(rest, outs, l2), R.OpenRes{True{}, R.PP.lanes(R.others(rest, l2, nc))}, others_open(rest, l2, nc)) : {R.OpenRes{Bool.and(True{}, R.OpenRes.ok(_)), R.OpenRes.lanes(_)} == R.OpenRes{True{}, R.PP.lanes(R.others(rest, l2, nc))} : R.OpenRes}
      {==}

# The checker accepts the row the reference places, and continues with the
# reference's lanes.
def step_row.arr(
  +arr: List<&2, R.Edge>,
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +nc: Nat,
  +id: Nat,
  +ps: List<&2, Nat>,
  +tr: Bool,
  +harr: {R.arrived(ls, id) == arr : List<&2, R.Edge>}
) -> {R.check_row(R.Commit{id, ps, tr}, R.Placed.row(R.place.arr(arr, ls, nc, id, R.eff_of(tr, ps), tr)), ls) == R.RowRes{0n, R.Placed.lanes(R.place.arr(arr, ls, nc, id, R.eff_of(tr, ps), tr))} : R.RowRes}:
  match arr:
    case Nil{}:
      +e = R.eff_of(tr, ps)
      +f = R.free_column(ls)
      +l1 = R.clear(ls, id)
      +pr = R.parents(e, f, nc, l1, R.next_color(nc))
      +h7 = Equal.cong(Maybe<&2, R.Lane>, Bool, m => R.col_ok(m, id), R.lane_at(ls, f), None{}, lane_at_free(ls))
      +h5 = Equal.cong(List<&2, R.Edge>, Bool, z => R.edges_eq([], z), R.arrived(ls, id), [], harr)
      +op = parents_open(e, f, nc, l1, R.next_color(nc), clear_frees(ls, f, id, h7))
      +b3 = R.bool_eq(tr, tr)
      +b4 = R.bool_eq(R.is_merge(e), R.is_merge(e))
      +b5 = R.edges_eq([], R.arrived(ls, id))
      +b6 = R.edges_eq(R.remain(ls, id), R.remain(ls, id))
      +b7 = R.col_ok(R.lane_at(ls, f), id)
      %Equal.sym(R.OpenRes, R.open_outs(e, R.PP.outs(pr), l1), R.OpenRes{True{}, R.PP.lanes(pr)}, op) : {R.RowRes{R.row_code(b3, b4, b5, b6, b7, R.OpenRes.ok(_)), R.trim(R.OpenRes.lanes(_))} == R.RowRes{0n, R.trim(R.PP.lanes(pr))} : R.RowRes}
      Equal.cong(Nat, R.RowRes, z => R.RowRes{z, R.trim(R.PP.lanes(pr))}, R.row_code(b3, b4, b5, b6, b7, True{}), 0n, rc_zero(b3, b4, b5, b6, b7, True{}, bool_refl(tr), bool_refl(R.is_merge(e)), h5, edges_refl(R.remain(ls, id)), h7, {==}))
    case Con{R.Edge{+col, +color}, +rest}:
      +e = R.eff_of(tr, ps)
      +ins = {R.Edge{col, color} <> rest : List<&2, R.Edge>}
      +l1 = R.clear(ls, id)
      +pr = R.parents(e, col, color, l1, nc)
      +hd = Equal.cong(List<&2, R.Edge>, Bool, z => hd_ok(ls, z, id), R.arrived(ls, id), ins, harr)
      +h7 = Equal.trans(Bool, R.col_ok(R.lane_at(ls, col), id), hd_ok(ls, R.arrived(ls, id), id), True{}, Equal.sym(Bool, hd_ok(ls, R.arrived(ls, id), id), hd_ok(ls, ins, id), hd), hd_arrived(ls, id))
      +h5 = Equal.trans(Bool, R.edges_eq(ins, R.arrived(ls, id)), R.edges_eq(ins, ins), True{}, Equal.cong(List<&2, R.Edge>, Bool, z => R.edges_eq(ins, z), R.arrived(ls, id), ins, harr), edges_refl(ins))
      +op = parents_open(e, col, color, l1, nc, clear_frees(ls, col, id, h7))
      +b3 = R.bool_eq(tr, tr)
      +b4 = R.bool_eq(R.is_merge(e), R.is_merge(e))
      +b5 = R.edges_eq(ins, R.arrived(ls, id))
      +b6 = R.edges_eq(R.remain(ls, id), R.remain(ls, id))
      +b7 = R.col_ok(R.lane_at(ls, col), id)
      %Equal.sym(R.OpenRes, R.open_outs(e, R.PP.outs(pr), l1), R.OpenRes{True{}, R.PP.lanes(pr)}, op) : {R.RowRes{R.row_code(b3, b4, b5, b6, b7, R.OpenRes.ok(_)), R.trim(R.OpenRes.lanes(_))} == R.RowRes{0n, R.trim(R.PP.lanes(pr))} : R.RowRes}
      Equal.cong(Nat, R.RowRes, z => R.RowRes{z, R.trim(R.PP.lanes(pr))}, R.row_code(b3, b4, b5, b6, b7, True{}), 0n, rc_zero(b3, b4, b5, b6, b7, True{}, bool_refl(tr), bool_refl(R.is_merge(e)), h5, edges_refl(R.remain(ls, id)), h7, {==}))

def step_row(+ls: List<&2, Maybe<&2, R.Lane>>, +nc: Nat, +id: Nat, +ps: List<&2, Nat>, +tr: Bool) -> {R.check_row(R.Commit{id, ps, tr}, R.Placed.row(R.place(ls, nc, R.Commit{id, ps, tr})), ls) == R.RowRes{0n, R.Placed.lanes(R.place(ls, nc, R.Commit{id, ps, tr}))} : R.RowRes}:
  step_row.arr(R.arrived(ls, id), ls, nc, id, ps, tr, {==})

# ================================================================ Law 14: no lane waits for a placed commit

def nin_cons(+id: Nat, +seen: List<&2, Nat>, +w: Nat, +h1: {Nat.is_eq(id, w) == False{} : Bool}, +h2: {Bool.not(R.nat_in(seen, w)) == True{} : Bool}) -> {Bool.not(R.nat_in(id <> seen, w)) == True{} : Bool}:
  %Equal.sym(Bool, Nat.is_eq(id, w), False{}, h1) : {Bool.not(Bool.or(_, R.nat_in(seen, w))) == True{} : Bool}
  h2

def clear_none.k(
  +b: Bool,
  +w: Nat,
  +c: Nat,
  +t: List<&2, Maybe<&2, R.Lane>>,
  +id: Nat,
  +seen: List<&2, Nat>,
  +heq: {Nat.is_eq(w, id) == b : Bool},
  +hw: {Bool.not(R.nat_in(seen, w)) == True{} : Bool},
  +ih: {R.none_in(R.clear(t, id), id <> seen) == True{} : Bool}
) -> {R.none_in(R.pick(Maybe<&2, R.Lane>, b, None{}, Some{R.Lane{w, c}}) <> R.clear(t, id), id <> seen) == True{} : Bool}:
  match b:
    case True{}:
      ih
    case False{}:
      and_intro(Bool.not(R.nat_in(id <> seen, w)), R.none_in(R.clear(t, id), id <> seen), nin_cons(id, seen, w, eq_flip(w, id, False{}, heq), hw), ih)

def clear_none(+ls: List<&2, Maybe<&2, R.Lane>>, +id: Nat, +seen: List<&2, Nat>, +h: {R.none_in(ls, seen) == True{} : Bool}) -> {R.none_in(R.clear(ls, id), id <> seen) == True{} : Bool}:
  match ls:
    case Nil{}:
      {==}
    case Con{None{}, +t}:
      clear_none(t, id, seen, h)
    case Con{Some{R.Lane{+w, +c}}, +t}:
      +hw = and_l(Bool.not(R.nat_in(seen, w)), R.none_in(t, seen), h)
      +ht = and_r(Bool.not(R.nat_in(seen, w)), R.none_in(t, seen), h)
      clear_none.k(Nat.is_eq(w, id), w, c, t, id, seen, {==}, hw, clear_none(t, id, seen, ht))

def set_none(
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +k: Nat,
  +p: Nat,
  +c: Nat,
  +s: List<&2, Nat>,
  +h: {R.none_in(ls, s) == True{} : Bool},
  +hp: {Bool.not(R.nat_in(s, p)) == True{} : Bool}
) -> {R.none_in(R.set_lane(ls, k, p, c), s) == True{} : Bool}:
  match ls k:
    case Nil{} 0n:
      and_intro(Bool.not(R.nat_in(s, p)), True{}, hp, {==})
    case Nil{} 1n+q:
      set_none([], q, p, c, s, h, hp)
    case Con{None{}, +t} 0n:
      and_intro(Bool.not(R.nat_in(s, p)), R.none_in(t, s), hp, h)
    case Con{Some{R.Lane{+w, _}}, +t} 0n:
      and_intro(Bool.not(R.nat_in(s, p)), R.none_in(t, s), hp, and_r(Bool.not(R.nat_in(s, w)), R.none_in(t, s), h))
    case Con{None{}, +t} 1n+q:
      set_none(t, q, p, c, s, h, hp)
    case Con{Some{R.Lane{+w, _}}, +t} 1n+q:
      and_intro(Bool.not(R.nat_in(s, w)), R.none_in(R.set_lane(t, q, p, c), s), and_l(Bool.not(R.nat_in(s, w)), R.none_in(t, s), h), set_none(t, q, p, c, s, and_r(Bool.not(R.nat_in(s, w)), R.none_in(t, s), h), hp))

def one_none(
  +found: Maybe<&2, R.Edge>,
  +p: Nat,
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +nc: Nat,
  +s: List<&2, Nat>,
  +h: {R.none_in(ls, s) == True{} : Bool},
  +hp: {Bool.not(R.nat_in(s, p)) == True{} : Bool}
) -> {R.none_in(R.One.lanes(R.one(found, p, ls, nc)), s) == True{} : Bool}:
  match found:
    case Some{R.Edge{_, _}}:
      h
    case None{}:
      set_none(ls, R.free_column(ls), p, nc, s, h, hp)

def others_none(
  +ps: List<&2, Nat>,
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +nc: Nat,
  +s: List<&2, Nat>,
  +h: {R.none_in(ls, s) == True{} : Bool},
  +hf: {R.fresh(ps, s) == True{} : Bool}
) -> {R.none_in(R.PP.lanes(R.others(ps, ls, nc)), s) == True{} : Bool}:
  match ps:
    case Nil{}:
      h
    case Con{+p, +pt}:
      +o = R.one(R.find_waiting(ls, p), p, ls, nc)
      +hp = and_l(Bool.not(R.nat_in(s, p)), R.fresh(pt, s), hf)
      +hr = and_r(Bool.not(R.nat_in(s, p)), R.fresh(pt, s), hf)
      others_none(pt, R.One.lanes(o), R.One.nc(o), s, one_none(R.find_waiting(ls, p), p, ls, nc, s, h, hp), hr)

def parents_none(
  +ps: List<&2, Nat>,
  +col: Nat,
  +color: Nat,
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +nc: Nat,
  +s: List<&2, Nat>,
  +h: {R.none_in(ls, s) == True{} : Bool},
  +hf: {R.fresh(ps, s) == True{} : Bool}
) -> {R.none_in(R.PP.lanes(R.parents(ps, col, color, ls, nc)), s) == True{} : Bool}:
  match ps:
    case Nil{}:
      h
    case Con{+first, +rest}:
      +hp = and_l(Bool.not(R.nat_in(s, first)), R.fresh(rest, s), hf)
      +hr = and_r(Bool.not(R.nat_in(s, first)), R.fresh(rest, s), hf)
      others_none(rest, R.set_lane(ls, col, first, color), nc, s, set_none(ls, col, first, color, s, h, hp), hr)

def put_none(
  +rt: List<&2, Maybe<&2, R.Lane>>,
  +h: Maybe<&2, R.Lane>,
  +s: List<&2, Nat>,
  +hr: {R.none_in(rt, s) == True{} : Bool},
  +hh: {R.none_in([h], s) == True{} : Bool}
) -> {R.none_in(R.trim.put(rt, h), s) == True{} : Bool}:
  match rt h:
    case Nil{} None{}:
      {==}
    case Nil{} Some{_}:
      hh
    case Con{_, _} None{}:
      hr
    case Con{+rh, +rtt} Some{R.Lane{+w, _}}:
      and_intro(Bool.not(R.nat_in(s, w)), R.none_in(rh <> rtt, s), and_l(Bool.not(R.nat_in(s, w)), True{}, hh), hr)

def trim_none(+ls: List<&2, Maybe<&2, R.Lane>>, +s: List<&2, Nat>, +h: {R.none_in(ls, s) == True{} : Bool}) -> {R.none_in(R.trim(ls), s) == True{} : Bool}:
  match ls:
    case Nil{}:
      {==}
    case Con{None{}, +t}:
      put_none(R.trim(t), None{}, s, trim_none(t, s, h), {==})
    case Con{Some{R.Lane{+w, +c}}, +t}:
      +hw = and_l(Bool.not(R.nat_in(s, w)), R.none_in(t, s), h)
      put_none(R.trim(t), Some{R.Lane{w, c}}, s, trim_none(t, s, and_r(Bool.not(R.nat_in(s, w)), R.none_in(t, s), h)), and_intro(Bool.not(R.nat_in(s, w)), True{}, hw, {==}))

def fresh_cons(+ps: List<&2, Nat>, +id: Nat, +seen: List<&2, Nat>, +hs: {R.nat_in(ps, id) == False{} : Bool}, +hf: {R.fresh(ps, seen) == True{} : Bool}) -> {R.fresh(ps, id <> seen) == True{} : Bool}:
  match ps:
    case Nil{}:
      {==}
    case Con{+p, +pt}:
      +h1 = or_false_l(Nat.is_eq(p, id), R.nat_in(pt, id), hs)
      +h2 = or_false_r(Nat.is_eq(p, id), R.nat_in(pt, id), hs)
      and_intro(Bool.not(R.nat_in(id <> seen, p)), R.fresh(pt, id <> seen), nin_cons(id, seen, p, eq_flip(p, id, False{}, h1), and_l(Bool.not(R.nat_in(seen, p)), R.fresh(pt, seen), hf)), fresh_cons(pt, id, seen, h2, and_r(Bool.not(R.nat_in(seen, p)), R.fresh(pt, seen), hf)))

def place_none.arr(
  +arr: List<&2, R.Edge>,
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +nc: Nat,
  +id: Nat,
  +e: List<&2, Nat>,
  +tr: Bool,
  +seen: List<&2, Nat>,
  +h: {R.none_in(ls, seen) == True{} : Bool},
  +hf: {R.fresh(e, id <> seen) == True{} : Bool}
) -> {R.none_in(R.Placed.lanes(R.place.arr(arr, ls, nc, id, e, tr)), id <> seen) == True{} : Bool}:
  match arr:
    case Nil{}:
      trim_none(R.PP.lanes(R.parents(e, R.free_column(ls), nc, R.clear(ls, id), R.next_color(nc))), id <> seen, parents_none(e, R.free_column(ls), nc, R.clear(ls, id), R.next_color(nc), id <> seen, clear_none(ls, id, seen, h), hf))
    case Con{R.Edge{+col, +color}, _}:
      trim_none(R.PP.lanes(R.parents(e, col, color, R.clear(ls, id), nc)), id <> seen, parents_none(e, col, color, R.clear(ls, id), nc, id <> seen, clear_none(ls, id, seen, h), hf))

# ================================================================ Law 14: witness

def walk_ok(
  +cs: List<&2, R.Commit>,
  +ls: List<&2, Maybe<&2, R.Lane>>,
  +nc: Nat,
  +seen: List<&2, Nat>,
  +hinv: {R.none_in(ls, seen) == True{} : Bool},
  +hpre: {R.pre_go(cs, seen) == 0n : Nat}
) -> {R.check_rows(cs, R.Walk.rows(R.walk(cs, ls, nc)), ls, seen, R.targets(R.Walk.lanes(R.walk(cs, ls, nc)))) == 0n : Nat}:
  match cs:
    case Nil{}:
      %Equal.sym(Bool, R.mnats_eq(R.targets(ls), R.targets(ls)), True{}, mnats_refl(R.targets(ls))) : {R.guard(_, 9n, R.guard(R.none_in(ls, seen), 10n, 0n)) == 0n : Nat}
      %Equal.sym(Bool, R.none_in(ls, seen), True{}, hinv) : {R.guard(True{}, 9n, R.guard(_, 10n, 0n)) == 0n : Nat}
      {==}
    case Con{R.Commit{+id, +ps, +tr}, +ct}:
      +c = {R.Commit{id, ps, tr} : R.Commit}
      +e = R.eff_of(tr, ps)
      +pl = R.place(ls, nc, c)
      +w = R.walk(ct, R.Placed.lanes(pl), R.Placed.nc(pl))
      +fin = R.targets(R.Walk.lanes(w))
      +g4 = R.guard(R.fresh(e, seen), 4n, R.pre_go(ct, id <> seen))
      +g3 = R.guard(Bool.not(R.has_dup(e)), 3n, g4)
      +g2 = R.guard(Bool.not(R.nat_in(e, id)), 2n, g3)
      +p2 = grest(Bool.not(R.nat_in(seen, id)), 0n, g2, hpre)
      +hself = not_true(R.nat_in(e, id), gok(Bool.not(R.nat_in(e, id)), 1n, g3, p2))
      +p3 = grest(Bool.not(R.nat_in(e, id)), 1n, g3, p2)
      +p4 = grest(Bool.not(R.has_dup(e)), 2n, g4, p3)
      +hfresh = gok(R.fresh(e, seen), 3n, R.pre_go(ct, id <> seen), p4)
      +hpre2 = grest(R.fresh(e, seen), 3n, R.pre_go(ct, id <> seen), p4)
      +hinv2 = place_none.arr(R.arrived(ls, id), ls, nc, id, e, tr, seen, hinv, fresh_cons(e, id, seen, hself, hfresh))
      %Equal.sym(R.RowRes, R.check_row(c, R.Placed.row(pl), ls), R.RowRes{0n, R.Placed.lanes(pl)}, step_row(ls, nc, id, ps, tr)) : {R.guard0(R.RowRes.code(_), R.check_rows(ct, R.Walk.rows(w), R.RowRes.lanes(_), id <> seen, fin)) == 0n : Nat}
      walk_ok(ct, R.Placed.lanes(pl), R.Placed.nc(pl), id <> seen, hinv2, hpre2)

def Laws.reference_is_accepted(cs, h):
  walk_ok(cs, [], 0n, [], {==}, h)
