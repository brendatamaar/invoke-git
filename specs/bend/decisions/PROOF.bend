# Proofs of ./LAWS.bend (F4, decisions), one def per law with the law's
# name, plus the lemmas they use. Total, proven definitions only. The
# LEB128 and frame lemmas are copied from ../diff/PROOF.bend (the codec is
# a copy of ../diff/WIRE.bend's).
#
# covers: see ./LAWS.bend
# sync: 815faa7
import Base
import ./LAWS.bend as Laws
import ./REF.bend as R
import ./WIRE.bend as W

# ================================================================ logic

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
    case 0n 1n+q:
      absurd({0n == 1n+q : Nat}, false_ne_true(h))
    case 1n+p 0n:
      absurd({1n+p == 0n : Nat}, false_ne_true(h))
    case 1n+p 1n+q:
      +ih = nat_eq_true(p, q, h)
      %ih : {1n+p == 1n+_ : Nat}
      {==}

def sub_zero(+n: Nat) -> {Nat.sub(n, 0n) == n : Nat}:
  match n:
    case 0n:
      {==}
    case 1n+_:
      {==}

def append_assoc(-A: Data, +xs: List<&2, A>, +ys: List<&2, A>, +zs: List<&2, A>) -> {List.append(&2, A, List.append(&2, A, xs, ys), zs) == List.append(&2, A, xs, List.append(&2, A, ys, zs)) : List<&2, A>}:
  match xs:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      +ih = append_assoc(A, t, ys, zs)
      %ih : {h <> List.append(&2, A, List.append(&2, A, t, ys), zs) == h <> _ : List<&2, A>}
      {==}

# ================================================================ LEB128

def lt128s(ds: List<&2, Nat>) -> Bool:
  match ds:
    case Nil{}:
      True{}
    case Con{d, t}:
      Bool.and(Nat.is_lt(d, 128n), lt128s(t))

def lt_shift(+d: Nat) -> {Nat.is_lt(128n+d, 128n) == False{} : Bool}:
  match d:
    case 0n:
      {==}
    case 1n+_:
      {==}

def dec_step_false(+b: Nat, +t: List<&2, Nat>, +cur: List<&2, Nat>, +out: List<&2, Nat>, +h: {Nat.is_lt(b, 128n) == False{} : Bool}) -> {W.dec_go(b <> t, cur, out) == W.dec_go(t, List.append(&2, Nat, cur, [Nat.sub(b, 128n)]), out) : Maybe<&2, List<&2, Nat>>}:
  +e = Equal.sym(Bool, Nat.is_lt(b, 128n), False{}, h)
  %e : {W.dec_go(t, W.dec_cur(_, b, cur), W.dec_out(_, b, cur, out)) == W.dec_go(t, List.append(&2, Nat, cur, [Nat.sub(b, 128n)]), out) : Maybe<&2, List<&2, Nat>>}
  {==}

def dec_step_true(+b: Nat, +t: List<&2, Nat>, +cur: List<&2, Nat>, +out: List<&2, Nat>, +h: {Nat.is_lt(b, 128n) == True{} : Bool}) -> {W.dec_go(b <> t, cur, out) == W.dec_go(t, [], W.from_digits(List.append(&2, Nat, cur, [b])) <> out) : Maybe<&2, List<&2, Nat>>}:
  +e = Equal.sym(Bool, Nat.is_lt(b, 128n), True{}, h)
  %e : {W.dec_go(t, W.dec_cur(_, b, cur), W.dec_out(_, b, cur, out)) == W.dec_go(t, [], W.from_digits(List.append(&2, Nat, cur, [b])) <> out) : Maybe<&2, List<&2, Nat>>}
  {==}

# Reading the bytes of digits `d <> t` finishes one number.
def dec_digits(+t: List<&2, Nat>, +d: Nat, +rest: List<&2, Nat>, +cur: List<&2, Nat>, +out: List<&2, Nat>, +h: {lt128s(d <> t) == True{} : Bool}) -> {W.dec_go(List.append(&2, Nat, W.enc_digits(d <> t), rest), cur, out) == W.dec_go(rest, [], W.from_digits(List.append(&2, Nat, cur, d <> t)) <> out) : Maybe<&2, List<&2, Nat>>}:
  match t:
    case Nil{}:
      dec_step_true(d, rest, cur, out, and_l(Nat.is_lt(d, 128n), True{}, h))
    case Con{+d2, +t2}:
      +X = List.append(&2, Nat, W.enc_digits(d2 <> t2), rest)
      +c2 = List.append(&2, Nat, cur, [d])
      -M = Maybe<&2, List<&2, Nat>>
      +s1 = dec_step_false(128n+d, X, cur, out, lt_shift(d))
      +s2 = Equal.cong(Nat, M, z => W.dec_go(X, List.append(&2, Nat, cur, [z]), out), Nat.sub(d, 0n), d, sub_zero(d))
      +s3 = dec_digits(t2, d2, rest, c2, out, and_r(Nat.is_lt(d, 128n), lt128s(d2 <> t2), h))
      +s4 = Equal.cong(List<&2, Nat>, M, z => W.dec_go(rest, [], W.from_digits(z) <> out), List.append(&2, Nat, c2, d2 <> t2), List.append(&2, Nat, cur, d <> (d2 <> t2)), append_assoc(Nat, cur, [d], d2 <> t2))
      -L = W.dec_go(List.append(&2, Nat, W.enc_digits(d <> (d2 <> t2)), rest), cur, out)
      -M1 = W.dec_go(X, List.append(&2, Nat, cur, [Nat.sub(d, 0n)]), out)
      -M2 = W.dec_go(X, c2, out)
      -M3 = W.dec_go(rest, [], W.from_digits(List.append(&2, Nat, c2, d2 <> t2)) <> out)
      -Rr = W.dec_go(rest, [], W.from_digits(List.append(&2, Nat, cur, d <> (d2 <> t2))) <> out)
      Equal.trans(M, L, M1, Rr, s1, Equal.trans(M, M1, M2, Rr, s2, Equal.trans(M, M2, M3, Rr, s3, s4)))

def lt_zero(+p: Nat) -> {Nat.is_lt(p, 0n) == False{} : Bool}:
  match p:
    case 0n:
      {==}
    case 1n+_:
      {==}

def succ_lt(+d: Nat, +m: Nat, +h1: {Nat.is_lt(d, 1n+m) == True{} : Bool}, +h2: {Nat.is_eq(d, m) == False{} : Bool}) -> {Nat.is_lt(1n+d, 1n+m) == True{} : Bool}:
  match d m:
    case 0n 0n:
      absurd({False{} == True{} : Bool}, true_ne_false(h2))
    case 0n 1n+_:
      {==}
    case 1n+p 0n:
      +z = Equal.sym(Bool, Nat.is_lt(p, 0n), False{}, lt_zero(p))
      absurd({False{} == True{} : Bool}, false_ne_true(Equal.trans(Bool, False{}, Nat.is_lt(p, 0n), True{}, z, h1)))
    case 1n+p 1n+q:
      succ_lt(p, q, h1, h2)

def inc_lt.at(+b: Bool, +d: Nat, +t: List<&2, Nat>, +hb: {Nat.is_eq(d, 127n) == b : Bool}, +h: {lt128s(d <> t) == True{} : Bool}, +ih: {lt128s(W.inc(t)) == True{} : Bool}) -> {lt128s(W.inc.step(b, d, t, W.inc(t))) == True{} : Bool}:
  match b:
    case True{}:
      ih
    case False{}:
      +l = succ_lt(d, 127n, and_l(Nat.is_lt(d, 128n), lt128s(t), h), hb)
      +e = Equal.sym(Bool, Nat.is_lt(1n+d, 128n), True{}, l)
      %e : {Bool.and(_, lt128s(t)) == True{} : Bool}
      and_r(Nat.is_lt(d, 128n), lt128s(t), h)

def inc_lt(+ds: List<&2, Nat>, +h: {lt128s(ds) == True{} : Bool}) -> {lt128s(W.inc(ds)) == True{} : Bool}:
  match ds:
    case Nil{}:
      {==}
    case Con{+d, +t}:
      +ih = inc_lt(t, and_r(Nat.is_lt(d, 128n), lt128s(t), h))
      inc_lt.at(Nat.is_eq(d, 127n), d, t, {==}, h, ih)

def digits_lt(+n: Nat) -> {lt128s(W.digits(n)) == True{} : Bool}:
  match n:
    case 0n:
      {==}
    case 1n+p:
      inc_lt(W.digits(p), digits_lt(p))

def from_inc.at(+b: Bool, +d: Nat, +t: List<&2, Nat>, +hb: {Nat.is_eq(d, 127n) == b : Bool}, +ih: {W.from_digits(W.inc(t)) == 1n+W.from_digits(t) : Nat}) -> {W.from_digits(W.inc.step(b, d, t, W.inc(t))) == 1n+W.from_digits(d <> t) : Nat}:
  match b:
    case True{}:
      +e = Equal.sym(Nat, d, 127n, nat_eq_true(d, 127n, hb))
      %e : {W.from_digits(0n <> W.inc(t)) == 1n+Nat.add(_, W.mul128(W.from_digits(t))) : Nat}
      +si = Equal.sym(Nat, W.from_digits(W.inc(t)), 1n+W.from_digits(t), ih)
      %si : {W.mul128(_) == 128n+W.mul128(W.from_digits(t)) : Nat}
      {==}
    case False{}:
      {==}

def from_inc(+ds: List<&2, Nat>) -> {W.from_digits(W.inc(ds)) == 1n+W.from_digits(ds) : Nat}:
  match ds:
    case Nil{}:
      {==}
    case Con{+d, +t}:
      from_inc.at(Nat.is_eq(d, 127n), d, t, {==}, from_inc(t))

def from_digits_of(+n: Nat) -> {W.from_digits(W.digits(n)) == n : Nat}:
  match n:
    case 0n:
      {==}
    case 1n+p:
      +e = from_inc(W.digits(p))
      +ih = from_digits_of(p)
      %ih : {W.from_digits(W.inc(W.digits(p))) == 1n+_ : Nat}
      e

def dec_leb.go(+ds: List<&2, Nat>, +x: Nat, +rest: List<&2, Nat>, +out: List<&2, Nat>, +hf: {W.from_digits(ds) == x : Nat}, +hl: {lt128s(ds) == True{} : Bool}) -> {W.dec_go(List.append(&2, Nat, W.enc_digits(ds), rest), [], out) == W.dec_go(rest, [], x <> out) : Maybe<&2, List<&2, Nat>>}:
  match ds:
    case Nil{}:
      %hf : {W.dec_go(0n <> rest, [], out) == W.dec_go(rest, [], _ <> out) : Maybe<&2, List<&2, Nat>>}
      {==}
    case Con{+d, +t}:
      %hf : {W.dec_go(List.append(&2, Nat, W.enc_digits(d <> t), rest), [], out) == W.dec_go(rest, [], _ <> out) : Maybe<&2, List<&2, Nat>>}
      dec_digits(t, d, rest, [], out, hl)

def dec_leb(+x: Nat, +rest: List<&2, Nat>, +out: List<&2, Nat>) -> {W.dec_go(List.append(&2, Nat, W.leb(x), rest), [], out) == W.dec_go(rest, [], x <> out) : Maybe<&2, List<&2, Nat>>}:
  dec_leb.go(W.digits(x), x, rest, out, from_digits_of(x), digits_lt(x))

def dec_enc(+xs: List<&2, Nat>, +out: List<&2, Nat>) -> {W.dec_go(W.enc_nats(xs), [], out) == Some{List.reverse.go(&2, Nat, out, xs)} : Maybe<&2, List<&2, Nat>>}:
  match xs:
    case Nil{}:
      {==}
    case Con{+x, +t}:
      -M = Maybe<&2, List<&2, Nat>>
      Equal.trans(M, W.dec_go(List.append(&2, Nat, W.leb(x), W.enc_nats(t)), [], out), W.dec_go(W.enc_nats(t), [], x <> out), Some{List.reverse.go(&2, Nat, out, x <> t)}, dec_leb(x, W.enc_nats(t), out), dec_enc(t, x <> out))

# ================================================================ frame

def take_app(+c: List<&2, Nat>, +r: List<&2, Nat>) -> {List.take(&2, Nat, List.append(&2, Nat, c, r), List.length(&2, Nat, c)) == c : List<&2, Nat>}:
  match c:
    case Nil{}:
      match r:
        case Nil{}:
          {==}
        case Con{_, _}:
          {==}
    case Con{+h, +t}:
      +ih = take_app(t, r)
      %ih : {h <> List.take(&2, Nat, List.append(&2, Nat, t, r), List.length(&2, Nat, t)) == h <> _ : List<&2, Nat>}
      {==}

def drop_app(+c: List<&2, Nat>, +r: List<&2, Nat>) -> {List.drop(&2, Nat, List.append(&2, Nat, c, r), List.length(&2, Nat, c)) == r : List<&2, Nat>}:
  match c:
    case Nil{}:
      match r:
        case Nil{}:
          {==}
        case Con{_, _}:
          {==}
    case Con{+h, +t}:
      drop_app(t, r)

def parse_cases_of(+cs: List<&2, List<&2, Nat>>) -> {W.parse_cases(List.length(&2, List<&2, Nat>, cs), W.cases_nats(cs)) == Some{cs} : Maybe<&2, List<&2, List<&2, Nat>>>}:
  match cs:
    case Nil{}:
      {==}
    case Con{+c, +t}:
      +r = W.cases_nats(t)
      +tk = Equal.sym(List<&2, Nat>, List.take(&2, Nat, List.append(&2, Nat, c, r), List.length(&2, Nat, c)), c, take_app(c, r))
      +dr = Equal.sym(List<&2, Nat>, List.drop(&2, Nat, List.append(&2, Nat, c, r), List.length(&2, Nat, c)), r, drop_app(c, r))
      +ih = Equal.sym(Maybe<&2, List<&2, List<&2, Nat>>>, W.parse_cases(List.length(&2, List<&2, Nat>, t), r), Some{t}, parse_cases_of(t))
      +ln = Equal.sym(Bool, Nat.is_eq(List.length(&2, Nat, c), List.length(&2, Nat, c)), True{}, nat_eq_refl(List.length(&2, Nat, c)))
      %tk : {W.parse_cases.cons(Nat.is_eq(List.length(&2, Nat, _), List.length(&2, Nat, c)), _, W.parse_cases(List.length(&2, List<&2, Nat>, t), List.drop(&2, Nat, List.append(&2, Nat, c, r), List.length(&2, Nat, c)))) == Some{c <> t} : Maybe<&2, List<&2, List<&2, Nat>>>}
      %dr : {W.parse_cases.cons(Nat.is_eq(List.length(&2, Nat, c), List.length(&2, Nat, c)), c, W.parse_cases(List.length(&2, List<&2, Nat>, t), _)) == Some{c <> t} : Maybe<&2, List<&2, List<&2, Nat>>>}
      %ih : {W.parse_cases.cons(Nat.is_eq(List.length(&2, Nat, c), List.length(&2, Nat, c)), c, _) == Some{c <> t} : Maybe<&2, List<&2, List<&2, Nat>>>}
      %ln : {W.parse_cases.cons(_, c, Some{t}) == Some{c <> t} : Maybe<&2, List<&2, List<&2, Nat>>>}
      {==}

def Laws.wire_decode_encode(f):
  match f:
    case W.Frame{+m, +cs}:
      +ns = W.frame_nats(W.Frame{m, cs})
      +e = Equal.sym(Maybe<&2, List<&2, Nat>>, W.dec_go(W.enc_nats(ns), [], []), Some{ns}, dec_enc(ns, []))
      +pc = Equal.sym(Maybe<&2, List<&2, List<&2, Nat>>>, W.parse_cases(List.length(&2, List<&2, Nat>, cs), W.cases_nats(cs)), Some{cs}, parse_cases_of(cs))
      %e : {W.decode.go(_) == Some{W.Frame{m, cs}} : Maybe<&2, W.Frame>}
      %pc : {W.parse_frame.mk(m, _) == Some{W.Frame{m, cs}} : Maybe<&2, W.Frame>}
      {==}

# ================================================================ more logic

def and_t(+a: Bool, +b: Bool, +ha: {a == True{} : Bool}, +hb: {b == True{} : Bool}) -> {Bool.and(a, b) == True{} : Bool}:
  match a:
    case False{}:
      absurd({Bool.and(False{}, b) == True{} : Bool}, false_ne_true(ha))
    case True{}:
      hb

def not_t(+a: Bool, +h: {Bool.not(a) == True{} : Bool}) -> {a == False{} : Bool}:
  match a:
    case False{}:
      {==}
    case True{}:
      absurd({True{} == False{} : Bool}, false_ne_true(h))

def or_l_t(+a: Bool, +b: Bool, +h: {a == True{} : Bool}) -> {Bool.or(a, b) == True{} : Bool}:
  match a:
    case False{}:
      absurd({Bool.or(False{}, b) == True{} : Bool}, false_ne_true(h))
    case True{}:
      {==}

def or_r_t(+a: Bool, +b: Bool, +h: {b == True{} : Bool}) -> {Bool.or(a, b) == True{} : Bool}:
  match a:
    case False{}:
      h
    case True{}:
      {==}

def mnat_eq_true(+a: Maybe<&2, Nat>, +b: Maybe<&2, Nat>, +h: {R.mnat_eq(a, b) == True{} : Bool}) -> {a == b : Maybe<&2, Nat>}:
  match a b:
    case None{} None{}:
      {==}
    case None{} Some{+y}:
      absurd({None{} == Some{y} : Maybe<&2, Nat>}, false_ne_true(h))
    case Some{+x} None{}:
      absurd({Some{x} == None{} : Maybe<&2, Nat>}, false_ne_true(h))
    case Some{+x} Some{+y}:
      +e = nat_eq_true(x, y, h)
      %e : {Some{x} == Some{_} : Maybe<&2, Nat>}
      {==}

def head_eq_refl(+h: R.Head) -> {R.head_eq(h, h) == True{} : Bool}:
  match h:
    case R.HBranch{+n, +o}:
      and_t(Nat.is_eq(n, n), Nat.is_eq(o, o), nat_eq_refl(n), nat_eq_refl(o))
    case R.HDetached{+o}:
      nat_eq_refl(o)
    case R.HUnborn{+n}:
      nat_eq_refl(n)

def id_eq_refl(+i: R.IndexId) -> {R.id_eq(i, i) == True{} : Bool}:
  match i:
    case R.IdAbsent{}:
      {==}
    case R.IdSum{+b}:
      nat_eq_refl(b)

def pass_clash(-T: Type, +k: R.Code, +h: {R.is_pass(R.Refuse{k}) == True{} : Bool}) -> T:
  absurd(T, false_ne_true(h))

def is_pass_when(+c: Bool, +k: R.Code, +h: {R.is_pass(R.when(c, k)) == True{} : Bool}) -> {c == True{} : Bool}:
  match c:
    case True{}:
      {==}
    case False{}:
      pass_clash({False{} == True{} : Bool}, k, h)

def is_pass_relabel(+c: R.Chk, +k: R.Code, +h: {R.is_pass(R.relabel(c, k)) == True{} : Bool}) -> {R.is_pass(c) == True{} : Bool}:
  match c:
    case R.Pass{}:
      {==}
    case R.Refuse{+j}:
      pass_clash({R.is_pass(R.Refuse{j}) == True{} : Bool}, k, h)

# ================================================================ R02

def Laws.index_id_injective(a, b, h):
  match a b:
    case R.IAbsent{} R.IAbsent{}:
      {==}
    case R.IAbsent{} R.IFile{+y, +s}:
      absurd({None{} == Some{y} : Maybe<&2, Nat>}, false_ne_true(h))
    case R.IFile{+x, +s} R.IAbsent{}:
      absurd({Some{x} == None{} : Maybe<&2, Nat>}, false_ne_true(h))
    case R.IFile{+x, +s} R.IFile{+y, +t}:
      +e = nat_eq_true(x, y, h)
      %e : {Some{x} == Some{_} : Maybe<&2, Nat>}
      {==}

def Laws.index_id_ignores_skip_hash(b, s1, s2):
  {==}

def Laws.id_eq_is_equality(x, y, h):
  match x y:
    case R.IdAbsent{} R.IdAbsent{}:
      {==}
    case R.IdAbsent{} R.IdSum{+b}:
      absurd({R.IdAbsent{} == R.IdSum{b} : R.IndexId}, false_ne_true(h))
    case R.IdSum{+a} R.IdAbsent{}:
      absurd({R.IdSum{a} == R.IdAbsent{} : R.IndexId}, false_ne_true(h))
    case R.IdSum{+a} R.IdSum{+b}:
      +e = nat_eq_true(a, b, h)
      %e : {R.IdSum{a} == R.IdSum{_} : R.IndexId}
      {==}

def Laws.head_eq_is_equality(x, y, h):
  match x y:
    case R.HBranch{+n1, +o1} R.HBranch{+n2, +o2}:
      +en = nat_eq_true(n1, n2, and_l(Nat.is_eq(n1, n2), Nat.is_eq(o1, o2), h))
      +eo = nat_eq_true(o1, o2, and_r(Nat.is_eq(n1, n2), Nat.is_eq(o1, o2), h))
      %en : {R.HBranch{n1, o1} == R.HBranch{_, o2} : R.Head}
      %eo : {R.HBranch{n1, o1} == R.HBranch{n1, _} : R.Head}
      {==}
    case R.HBranch{+n1, +o1} R.HDetached{+o2}:
      absurd({R.HBranch{n1, o1} == R.HDetached{o2} : R.Head}, false_ne_true(h))
    case R.HBranch{+n1, +o1} R.HUnborn{+n2}:
      absurd({R.HBranch{n1, o1} == R.HUnborn{n2} : R.Head}, false_ne_true(h))
    case R.HDetached{+o1} R.HBranch{+n2, +o2}:
      absurd({R.HDetached{o1} == R.HBranch{n2, o2} : R.Head}, false_ne_true(h))
    case R.HDetached{+o1} R.HDetached{+o2}:
      +eo = nat_eq_true(o1, o2, h)
      %eo : {R.HDetached{o1} == R.HDetached{_} : R.Head}
      {==}
    case R.HDetached{+o1} R.HUnborn{+n2}:
      absurd({R.HDetached{o1} == R.HUnborn{n2} : R.Head}, false_ne_true(h))
    case R.HUnborn{+n1} R.HBranch{+n2, +o2}:
      absurd({R.HUnborn{n1} == R.HBranch{n2, o2} : R.Head}, false_ne_true(h))
    case R.HUnborn{+n1} R.HDetached{+o2}:
      absurd({R.HUnborn{n1} == R.HDetached{o2} : R.Head}, false_ne_true(h))
    case R.HUnborn{+n1} R.HUnborn{+n2}:
      +en = nat_eq_true(n1, n2, h)
      %en : {R.HUnborn{n1} == R.HUnborn{_} : R.Head}
      {==}

def Laws.file_eq_is_equality(x, y, h):
  match x y:
    case R.FAbsent{} R.FAbsent{}:
      {==}
    case R.FAbsent{} R.FFile{+b, +m}:
      absurd({R.FAbsent{} == R.FFile{b, m} : R.WFile}, false_ne_true(h))
    case R.FFile{+b, +m} R.FAbsent{}:
      absurd({R.FFile{b, m} == R.FAbsent{} : R.WFile}, false_ne_true(h))
    case R.FFile{+b1, +m1} R.FFile{+b2, +m2}:
      +eb = nat_eq_true(b1, b2, and_l(Nat.is_eq(b1, b2), Nat.is_eq(m1, m2), h))
      +em = nat_eq_true(m1, m2, and_r(Nat.is_eq(b1, b2), Nat.is_eq(m1, m2), h))
      %eb : {R.FFile{b1, m1} == R.FFile{_, m2} : R.WFile}
      %em : {R.FFile{b1, m1} == R.FFile{b1, _} : R.WFile}
      {==}

# ================================================================ R01a-e

def Laws.lock_free_pass(l, h):
  match l:
    case True{}:
      pass_clash({True{} == False{} : Bool}, R.KLock{}, h)
    case False{}:
      {==}

def values_go_pass(+hs: Bool, +ix: Bool, +h: {R.is_pass(R.values.go(hs, ix)) == True{} : Bool}) -> {Bool.and(hs, ix) == True{} : Bool}:
  match hs:
    case False{}:
      pass_clash({Bool.and(False{}, ix) == True{} : Bool}, R.KHead{}, h)
    case True{}:
      is_pass_when(ix, R.KIndex{}, h)

def Laws.values_pass(eh, ei, o, h):
  values_go_pass(R.head_eq(R.Obs.head(o), eh), R.id_eq(R.index_id(R.Obs.index(o)), R.index_id(ei)), h)

def values_go_tt(+hs: Bool, +ix: Bool, +h1: {hs == True{} : Bool}, +h2: {ix == True{} : Bool}) -> {R.values.go(hs, ix) == R.Pass{} : R.Chk}:
  match hs:
    case False{}:
      absurd({R.values.go(False{}, ix) == R.Pass{} : R.Chk}, false_ne_true(h1))
    case True{}:
      match ix:
        case False{}:
          absurd({R.values.go(True{}, False{}) == R.Pass{} : R.Chk}, false_ne_true(h2))
        case True{}:
          {==}

def Laws.values_no_false_refusal(eh, ei, o, hh, hi):
  +s1 = Equal.sym(R.Head, R.Obs.head(o), eh, hh)
  +s2 = Equal.sym(R.IndexId, R.index_id(R.Obs.index(o)), R.index_id(ei), hi)
  %s1 : {R.values.go(R.head_eq(_, eh), R.id_eq(R.index_id(R.Obs.index(o)), R.index_id(ei))) == R.Pass{} : R.Chk}
  %s2 : {R.values.go(R.head_eq(eh, eh), R.id_eq(_, R.index_id(ei))) == R.Pass{} : R.Chk}
  values_go_tt(R.head_eq(eh, eh), R.id_eq(R.index_id(ei), R.index_id(ei)), head_eq_refl(eh), id_eq_refl(R.index_id(ei)))

def Laws.index_only_pass(ei, o, h):
  is_pass_when(R.id_eq(R.index_id(R.Obs.index(o)), R.index_id(ei)), R.KIndex{}, h)

def Laws.take_pass(l, h):
  match l:
    case True{}:
      pass_clash({True{} == False{} : Bool}, R.KTake{}, h)
    case False{}:
      {==}

def Laws.still_holds_pass(ours, ei, o, h):
  +a = and_l(R.is_pass(R.ours(ours)), Bool.and(R.is_pass(R.index_only(ei, o)), True{}), h)
  +b = and_l(R.is_pass(R.index_only(ei, o)), True{}, and_r(R.is_pass(R.ours(ours)), Bool.and(R.is_pass(R.index_only(ei, o)), True{}), h))
  and_t(ours, R.id_eq(R.index_id(R.Obs.index(o)), R.index_id(ei)), is_pass_when(ours, R.KOurs{}, a), is_pass_when(R.id_eq(R.index_id(R.Obs.index(o)), R.index_id(ei)), R.KIndex{}, b))

def none_ne_some(-A: Data, +x: A, +h: {None{} == Some{x} : Maybe<&2, A>}) -> Empty:
  false_ne_true(Equal.cong(Maybe<&2, A>, Bool, m => Maybe.is_some(&2, A, m), None{}, Some{x}, h))

def get_name(m: Maybe<&2, R.RefV>) -> Nat:
  match m:
    case None{}:
      0n
    case Some{R.RefV{n, _}}:
      n

def get_oid(m: Maybe<&2, R.RefV>) -> Maybe<&2, Nat>:
  match m:
    case None{}:
      None{}
    case Some{R.RefV{_, e}}:
      e

def refs_go_get(+xs: List<&2, R.RefV>, +o: R.Obs, +hg: {R.refs_ok.go(xs, o) == True{} : Bool}, +i: Nat, +n: Nat, +e: Maybe<&2, Nat>, +hi: {List.get(&2, R.RefV, xs, i) == Some{R.RefV{n, e}} : Maybe<&2, R.RefV>}) -> {R.mnat_eq(R.peeled_value(n, o), e) == True{} : Bool}:
  match xs i:
    case Nil{} _:
      absurd({R.mnat_eq(R.peeled_value(n, o), e) == True{} : Bool}, none_ne_some(R.RefV, R.RefV{n, e}, hi))
    case Con{R.RefV{+m, +f}, +t} 0n:
      +en = Equal.cong(Maybe<&2, R.RefV>, Nat, get_name, Some{R.RefV{m, f}}, Some{R.RefV{n, e}}, hi)
      +ee = Equal.cong(Maybe<&2, R.RefV>, Maybe<&2, Nat>, get_oid, Some{R.RefV{m, f}}, Some{R.RefV{n, e}}, hi)
      +g = and_l(R.mnat_eq(R.peeled_value(m, o), f), R.refs_ok.go(t, o), hg)
      %en : {R.mnat_eq(R.peeled_value(_, o), e) == True{} : Bool}
      %ee : {R.mnat_eq(R.peeled_value(m, o), _) == True{} : Bool}
      g
    case Con{R.RefV{+m, +f}, +t} 1n+p:
      refs_go_get(t, o, and_r(R.mnat_eq(R.peeled_value(m, o), f), R.refs_ok.go(t, o), hg), p, n, e, hi)

def Laws.refs_pass(xs, o, h, i, n, e, hi):
  refs_go_get(xs, o, is_pass_when(R.refs_ok.go(xs, o), R.KRefs{}, h), i, n, e, hi)

def stash_at_pass(+m: Maybe<&2, Nat>, +oid: Nat, +h: {R.is_pass(R.stash_ok.at(m, oid)) == True{} : Bool}) -> {m == Some{oid} : Maybe<&2, Nat>}:
  match m:
    case None{}:
      pass_clash({None{} == Some{oid} : Maybe<&2, Nat>}, R.KStash{}, h)
    case Some{+x}:
      +e = nat_eq_true(x, oid, is_pass_when(Nat.is_eq(x, oid), R.KStash{}, h))
      %e : {Some{x} == Some{_} : Maybe<&2, Nat>}
      {==}

def Laws.stash_pass(i, oid, o, h):
  stash_at_pass(List.get(&2, Nat, R.Obs.stash(o), i), oid, h)

def Laws.file_pass(ef, ff, h):
  Laws.file_eq_is_equality(ff, ef, is_pass_when(R.file_eq(ff, ef), R.KFile{}, h))

# ================================================================ R01 composition

def chk_clash(-T: Type, +k: R.Code, +h: {R.Refuse{k} == R.Pass{} : R.Chk}) -> T:
  absurd(T, false_ne_true(Equal.cong(R.Chk, Bool, R.is_pass, R.Refuse{k}, R.Pass{}, h)))

def Laws.first_pass_all(cs, h):
  match cs:
    case Nil{}:
      {==}
    case Con{R.Pass{}, +t}:
      Laws.first_pass_all(t, h)
    case Con{R.Refuse{+k}, +t}:
      chk_clash({R.all_pass(Con{R.Refuse{k}, t}) == True{} : Bool}, k, h)

def code_of(c: R.Chk) -> R.Code:
  match c:
    case R.Pass{}:
      R.KLock{}
    case R.Refuse{k}:
      k

def FRF(+cs: List<&2, R.Chk>, +k: R.Code) -> Type:
  &n: Nat -> ({List.get(&2, R.Chk, cs, n) == Some{R.Refuse{k}} : Maybe<&2, R.Chk>} & {R.all_pass(List.take(&2, R.Chk, cs, n)) == True{} : Bool})

def frf_shift(+t: List<&2, R.Chk>, +k: R.Code, r: FRF(t, k)) -> FRF(Con{R.Pass{}, t}, k):
  match r:
    case (n, pq):
      (1n+n, pq)

def Laws.first_refusal_is_first(cs, k, h):
  match cs:
    case Nil{}:
      chk_clash(FRF([], k), k, Equal.sym(R.Chk, R.Pass{}, R.Refuse{k}, h))
    case Con{R.Pass{}, +t}:
      frf_shift(t, k, Laws.first_refusal_is_first(t, k, h))
    case Con{R.Refuse{+j}, +t}:
      +e = Equal.cong(R.Chk, R.Code, code_of, R.Refuse{j}, R.Refuse{k}, h)
      +g = Equal.sym(R.Code, j, k, e)
      %g : FRF(Con{R.Refuse{_}, t}, k)
      (0n, ({==}, {==}))

def all_pass_app_l(+a: List<&2, R.Chk>, +b: List<&2, R.Chk>, +h: {R.all_pass(List.append(&2, R.Chk, a, b)) == True{} : Bool}) -> {R.all_pass(a) == True{} : Bool}:
  match a:
    case Nil{}:
      {==}
    case Con{+c, +t}:
      and_t(R.is_pass(c), R.all_pass(t), and_l(R.is_pass(c), R.all_pass(List.append(&2, R.Chk, t, b)), h), all_pass_app_l(t, b, and_r(R.is_pass(c), R.all_pass(List.append(&2, R.Chk, t, b)), h)))

def all_pass_app_r(+a: List<&2, R.Chk>, +b: List<&2, R.Chk>, +h: {R.all_pass(List.append(&2, R.Chk, a, b)) == True{} : Bool}) -> {R.all_pass(b) == True{} : Bool}:
  match a:
    case Nil{}:
      h
    case Con{+c, +t}:
      all_pass_app_r(t, b, and_r(R.is_pass(c), R.all_pass(List.append(&2, R.Chk, t, b)), h))

def Laws.prechecks_plain(eh, ei, er, es, ef, ff, rb, o, h):
  Laws.first_pass_all(R.r01_checks(R.CPlain{}, R.Pre{eh, ei, er, es, ef, ff, rb}, o), h)

def Laws.prechecks_staging(eh, ei, er, es, ef, ff, rb, o, h):
  +a = Laws.first_pass_all(R.r01_checks(R.CStaging{}, R.Pre{eh, ei, er, es, ef, ff, rb}, o), h)
  +lf = R.is_pass(R.lock_free(R.Obs.lock(o)))
  +v = R.is_pass(R.values(eh, ei, o))
  +rest = Bool.and(R.is_pass(R.take(R.Obs.lock(o))), Bool.and(v, Bool.and(v, True{})))
  and_t(lf, v, and_l(lf, Bool.and(v, rest), a), and_l(v, rest, and_r(lf, Bool.and(v, rest), a)))

def Laws.prechecks_discard(eh, ei, er, es, ef, ff, rb, o, h):
  +a = Laws.first_pass_all(R.r01_checks(R.CDiscard{}, R.Pre{eh, ei, er, es, ef, ff, rb}, o), h)
  +lf = R.is_pass(R.lock_free(R.Obs.lock(o)))
  +v = R.is_pass(R.values(eh, ei, o))
  +tk = R.is_pass(R.take(R.Obs.lock(o)))
  +fl = R.is_pass(R.file_ok(ef, ff))
  +r4 = Bool.and(fl, Bool.and(v, True{}))
  +r3 = Bool.and(v, r4)
  +r2 = Bool.and(tk, r3)
  +r1 = Bool.and(v, r2)
  +a1 = and_r(lf, r1, a)
  +a2 = and_r(v, r2, a1)
  +a3 = and_r(tk, r3, a2)
  +a4 = and_r(v, r4, a3)
  and_t(lf, Bool.and(v, fl), and_l(lf, r1, a), and_t(v, fl, and_l(v, r2, a1), and_l(fl, Bool.and(v, True{}), a4)))

def Laws.prechecks_commit(eh, ei, er, es, ef, ff, rb, o, h):
  +a = Laws.first_pass_all(R.r01_checks(R.CCommit{}, R.Pre{eh, ei, er, es, ef, ff, rb}, o), h)
  +lf = R.is_pass(R.lock_free(R.Obs.lock(o)))
  +v = R.is_pass(R.values(eh, ei, o))
  +rf = R.is_pass(R.refs_ok(er, o))
  +st = R.is_pass(R.stash_ok(es, o))
  +tk = R.is_pass(R.take(R.Obs.lock(o)))
  +rbs = R.rebase_check(rb, o)
  +acq = R.acquire(eh, ei, o)
  +tail = R.all_pass(List.append(&2, R.Chk, rbs, acq))
  +a1 = and_r(lf, Bool.and(v, Bool.and(rf, Bool.and(st, tail))), a)
  +a2 = and_r(v, Bool.and(rf, Bool.and(st, tail)), a1)
  +a3 = and_r(rf, Bool.and(st, tail), a2)
  +a4 = and_r(st, tail, a3)
  +pr = all_pass_app_l(rbs, acq, a4)
  +pa = all_pass_app_r(rbs, acq, a4)
  +pt = and_l(tk, Bool.and(v, True{}), pa)
  and_t(lf, Bool.and(v, Bool.and(rf, Bool.and(st, Bool.and(R.all_pass(rbs), tk)))), and_l(lf, Bool.and(v, Bool.and(rf, Bool.and(st, tail))), a), and_t(v, Bool.and(rf, Bool.and(st, Bool.and(R.all_pass(rbs), tk))), and_l(v, Bool.and(rf, Bool.and(st, tail)), a1), and_t(rf, Bool.and(st, Bool.and(R.all_pass(rbs), tk)), and_l(rf, Bool.and(st, tail), a2), and_t(st, Bool.and(R.all_pass(rbs), tk), and_l(st, tail, a3), and_t(R.all_pass(rbs), tk, pr, pt)))))

def Laws.prechecks_sequencer(eh, ei, er, es, ef, ff, rb, o, h):
  +a = Laws.first_pass_all(R.r01_checks(R.CSequencer{}, R.Pre{eh, ei, er, es, ef, ff, rb}, o), h)
  +lf = R.is_pass(R.lock_free(R.Obs.lock(o)))
  +v = R.is_pass(R.values(eh, ei, o))
  +rf = R.is_pass(R.refs_ok(er, o))
  +st = R.is_pass(R.stash_ok(es, o))
  +rbs = R.rebase_check(rb, o)
  +gd = R.check(eh, ei, o)
  +tail = R.all_pass(List.append(&2, R.Chk, rbs, gd))
  +a1 = and_r(lf, Bool.and(v, Bool.and(rf, Bool.and(st, tail))), a)
  +a2 = and_r(v, Bool.and(rf, Bool.and(st, tail)), a1)
  +a3 = and_r(rf, Bool.and(st, tail), a2)
  +a4 = and_r(st, tail, a3)
  and_t(lf, Bool.and(v, Bool.and(rf, Bool.and(st, R.all_pass(rbs)))), and_l(lf, Bool.and(v, Bool.and(rf, Bool.and(st, tail))), a), and_t(v, Bool.and(rf, Bool.and(st, R.all_pass(rbs))), and_l(v, Bool.and(rf, Bool.and(st, tail)), a1), and_t(rf, Bool.and(st, R.all_pass(rbs)), and_l(rf, Bool.and(st, tail), a2), and_t(st, R.all_pass(rbs), and_l(st, tail, a3), all_pass_app_l(rbs, gd, a4)))))

def Laws.prechecks_patch_index(eh, ei, er, es, ef, ff, rb, o, h):
  +a = Laws.first_pass_all(R.r01_checks(R.CPatchIndex{}, R.Pre{eh, ei, er, es, ef, ff, rb}, o), h)
  +tk = R.is_pass(R.take(R.Obs.lock(o)))
  +io = R.is_pass(R.index_only(ei, o))
  +rest = Bool.and(R.is_pass(R.ours(True{})), Bool.and(io, True{}))
  and_t(tk, io, and_l(tk, Bool.and(io, rest), a), and_l(io, rest, and_r(tk, Bool.and(io, rest), a)))

def Laws.prechecks_patch_worktree(eh, ei, er, es, ef, ff, rb, o, h):
  +a = Laws.first_pass_all(R.r01_checks(R.CPatchWorktree{}, R.Pre{eh, ei, er, es, ef, ff, rb}, o), h)
  +lf = R.is_pass(R.lock_free(R.Obs.lock(o)))
  +io = R.is_pass(R.index_only(ei, o))
  +nl = Bool.not(R.is_link(ff))
  +by = R.mnat_eq(R.file_bytes(ff), R.file_bytes(ef))
  +w1 = R.is_pass(R.when(nl, R.KFile{}))
  +w2 = R.is_pass(R.when(by, R.KFile{}))
  +a1 = and_r(lf, Bool.and(io, Bool.and(w1, Bool.and(w2, True{}))), a)
  +a2 = and_r(io, Bool.and(w1, Bool.and(w2, True{})), a1)
  +a3 = and_r(w1, Bool.and(w2, True{}), a2)
  and_t(lf, Bool.and(io, Bool.and(nl, by)), and_l(lf, Bool.and(io, Bool.and(w1, Bool.and(w2, True{}))), a), and_t(io, Bool.and(nl, by), and_l(io, Bool.and(w1, Bool.and(w2, True{})), a1), and_t(nl, by, is_pass_when(nl, R.KFile{}, and_l(w1, Bool.and(w2, True{}), a2)), is_pass_when(by, R.KFile{}, and_l(w2, True{}, a3)))))

def not_of_false(+l: Bool, +h: {l == False{} : Bool}) -> {Bool.not(l) == True{} : Bool}:
  match l:
    case False{}:
      {==}
    case True{}:
      absurd({Bool.not(True{}) == True{} : Bool}, true_ne_false(h))

def Laws.snapshot_pass(eh, ei, er, o, h):
  +a = Laws.first_pass_all(R.snapshot_checks(eh, ei, er, o), h)
  +lf = R.is_pass(R.lock_free(R.Obs.lock(o)))
  +ht = R.ht_eq(R.head_target(R.Obs.head(o)), R.head_target(eh))
  +wh = R.is_pass(R.when(ht, R.KHead{}))
  +rf = R.is_pass(R.refs_ok(er, o))
  +ie = R.id_eq(R.index_id(R.Obs.index(o)), R.index_id(ei))
  +io = R.is_pass(R.index_only(ei, o))
  +a1 = and_r(lf, Bool.and(wh, Bool.and(rf, Bool.and(io, True{}))), a)
  +a2 = and_r(wh, Bool.and(rf, Bool.and(io, True{})), a1)
  +a3 = and_r(rf, Bool.and(io, True{}), a2)
  +nl = not_of_false(R.Obs.lock(o), Laws.lock_free_pass(R.Obs.lock(o), and_l(lf, Bool.and(wh, Bool.and(rf, Bool.and(io, True{}))), a)))
  and_t(Bool.not(R.Obs.lock(o)), Bool.and(ht, Bool.and(rf, ie)), nl, and_t(ht, Bool.and(rf, ie), is_pass_when(ht, R.KHead{}, and_l(wh, Bool.and(rf, Bool.and(io, True{})), a1)), and_t(rf, ie, and_l(rf, Bool.and(io, True{}), a2), Laws.index_only_pass(ei, o, and_l(io, True{}, a3)))))

# ================================================================ R05b

def Laws.interactive_needs_clean(o, h):
  is_pass_when(R.is_clean(R.Obs.phase(o)), R.KBusy{}, and_l(R.is_pass(R.when(R.is_clean(R.Obs.phase(o)), R.KBusy{})), True{}, h))

def tip_check_pass(+app_run: Bool, +fo: R.Origin, +o: R.Obs, +h: {R.is_pass(R.tip_check(app_run, fo, o)) == True{} : Bool}) -> {Bool.or(app_run, R.is_pass(R.tip_ok(fo, o))) == True{} : Bool}:
  match app_run:
    case True{}:
      {==}
    case False{}:
      is_pass_relabel(R.tip_ok(fo, o), R.KTip{}, h)

def rebase_step_pass(+s: Nat, +t: Nat, +eo: R.Origin, +app_run: Bool, +found: Maybe<&2, R.Op>, +o: R.Obs, +h: {R.all_pass(R.rebase.step(s, t, eo, app_run, found, o)) == True{} : Bool}) -> {Laws.rebase_seen(found, s, t, eo, app_run, o) == True{} : Bool}:
  match found:
    case None{}:
      absurd({False{} == True{} : Bool}, false_ne_true(h))
    case Some{R.OMerge{}}:
      absurd({False{} == True{} : Bool}, false_ne_true(h))
    case Some{R.OApply{+a, +b}}:
      absurd({False{} == True{} : Bool}, false_ne_true(h))
    case Some{R.OCherryPick{}}:
      absurd({False{} == True{} : Bool}, false_ne_true(h))
    case Some{R.ORevert{}}:
      absurd({False{} == True{} : Bool}, false_ne_true(h))
    case Some{R.ORebase{+fs, +ft, +fo}}:
      +st = Bool.and(Nat.is_eq(fs, s), Nat.is_eq(ft, t))
      +rd = R.origin_readable(fo)
      +oq = Bool.and(R.origin_readable(eo), R.origin_eq(eo, fo))
      +tp = R.tip_check(app_run, fo, o)
      +w1 = R.is_pass(R.when(st, R.KStep{}))
      +w2 = R.is_pass(R.when(rd, R.KOriginUnreadable{}))
      +w3 = R.is_pass(R.when(oq, R.KOrigin{}))
      +w4 = R.is_pass(tp)
      +a1 = and_r(w1, Bool.and(w2, Bool.and(w3, Bool.and(w4, True{}))), h)
      +a2 = and_r(w2, Bool.and(w3, Bool.and(w4, True{})), a1)
      +a3 = and_r(w3, Bool.and(w4, True{}), a2)
      +p1 = is_pass_when(st, R.KStep{}, and_l(w1, Bool.and(w2, Bool.and(w3, Bool.and(w4, True{}))), h))
      +p2 = is_pass_when(rd, R.KOriginUnreadable{}, and_l(w2, Bool.and(w3, Bool.and(w4, True{})), a1))
      +p3 = is_pass_when(oq, R.KOrigin{}, and_l(w3, Bool.and(w4, True{}), a2))
      +p4 = tip_check_pass(app_run, fo, o, and_l(w4, True{}, a3))
      +tl = Bool.or(app_run, R.is_pass(R.tip_ok(fo, o)))
      and_t(Nat.is_eq(fs, s), Bool.and(Nat.is_eq(ft, t), Bool.and(rd, Bool.and(oq, tl))), and_l(Nat.is_eq(fs, s), Nat.is_eq(ft, t), p1), and_t(Nat.is_eq(ft, t), Bool.and(rd, Bool.and(oq, tl)), and_r(Nat.is_eq(fs, s), Nat.is_eq(ft, t), p1), and_t(rd, Bool.and(oq, tl), p2, and_t(oq, tl, p3, p4))))

def Laws.rebase_check_pass(s, t, eo, app_run, o, h):
  rebase_step_pass(s, t, eo, app_run, R.phase_op(R.Obs.phase(o)), o, h)

# ================================================================ R03d

# `left` against itself is never "different".
def same_clash(-T: Type, +i: R.Index, +h: {R.id_eq(R.index_id(i), R.index_id(i)) == False{} : Bool}) -> T:
  absurd(T, true_ne_false(Equal.trans(Bool, True{}, R.id_eq(R.index_id(i), R.index_id(i)), False{}, Equal.sym(Bool, R.id_eq(R.index_id(i), R.index_id(i)), True{}, id_eq_refl(R.index_id(i))), h)))

def next_of(+same: Bool, +e: R.Effect, +left: R.Index, +after: R.Index, +now: R.Index) -> R.Index:
  Bool.pick(R.Index, same, R.next_after_index.moved(e, left, after, now), left)

def reanchor_go(+same: Bool, +e: R.Effect, +left: R.Index, +after: R.Index, +now: R.Index, +h: {R.id_eq(R.index_id(next_of(same, e, left, after, now)), R.index_id(left)) == False{} : Bool}) -> {Bool.and(same, Laws.made_by_app(e, next_of(same, e, left, after, now), after, now)) == True{} : Bool}:
  match same:
    case False{}:
      same_clash({False{} == True{} : Bool}, left, h)
    case True{}:
      match e:
        case R.ERewrites{}:
          same_clash({False{} == True{} : Bool}, left, h)
        case R.ERestoreBytes{}:
          same_clash({False{} == True{} : Bool}, left, h)
        case R.EUntouched{}:
          id_eq_refl(R.index_id(after))
        case R.ERewritesTree{}:
          id_eq_refl(R.index_id(now))

def Laws.undo_keeps_outside_index_change(e, before, left, after, now, h):
  reanchor_go(R.id_eq(R.index_id(before), R.index_id(left)), e, left, after, now, h)

# ================================================================ R03c

def mis_step_same(+same: Bool, +n: Nat, +rest: Maybe<&2, Nat>, +h: {Maybe.is_none(&2, Nat, R.ref_mismatch.step(same, n, rest)) == True{} : Bool}) -> {same == True{} : Bool}:
  match same:
    case False{}:
      absurd({False{} == True{} : Bool}, false_ne_true(h))
    case True{}:
      {==}

def mis_step_rest(+same: Bool, +n: Nat, +rest: Maybe<&2, Nat>, +h: {Maybe.is_none(&2, Nat, R.ref_mismatch.step(same, n, rest)) == True{} : Bool}) -> {Maybe.is_none(&2, Nat, rest) == True{} : Bool}:
  match same:
    case False{}:
      absurd({Maybe.is_none(&2, Nat, rest) == True{} : Bool}, false_ne_true(h))
    case True{}:
      h

def names_of_match(+bf: List<&2, R.RefV>, +af: List<&2, R.RefV>, +h: {Maybe.is_none(&2, Nat, R.ref_mismatch(bf, af)) == True{} : Bool}) -> {R.names(bf) == R.names(af) : List<&2, Nat>}:
  match bf af:
    case Nil{} Nil{}:
      {==}
    case Nil{} Con{R.RefV{+m, +b}, +at}:
      absurd({R.names([]) == R.names(Con{R.RefV{m, b}, at}) : List<&2, Nat>}, false_ne_true(h))
    case Con{R.RefV{+n, +a}, +bt} Nil{}:
      absurd({R.names(Con{R.RefV{n, a}, bt}) == R.names([]) : List<&2, Nat>}, false_ne_true(h))
    case Con{R.RefV{+n, +a}, +bt} Con{R.RefV{+m, +b}, +at}:
      +s = mis_step_same(Nat.is_eq(n, m), n, R.ref_mismatch(bt, at), h)
      +en = nat_eq_true(n, m, s)
      +ih = names_of_match(bt, at, mis_step_rest(Nat.is_eq(n, m), n, R.ref_mismatch(bt, at), h))
      %en : {Con{n, R.names(bt)} == Con{_, R.names(at)} : List<&2, Nat>}
      %ih : {Con{n, R.names(bt)} == Con{n, _} : List<&2, Nat>}
      {==}

def Laws.well_formed_names(ph, bf, af, ai, ah, ef, rev, rv, h):
  names_of_match(bf, af, and_l(R.names_match(bf, af), Bool.and(R.rvb_eq(rv, R.reversible_of(rev)), Bool.not(Bool.and(R.is_restore_bytes(ef), Bool.or(Bool.not(List.is_empty(&2, R.RefV, bf)), Bool.not(R.ht_eq(ph, ah)))))), h))

def Laws.well_formed_reversible(ph, bf, af, ai, ah, ef, rev, rv, h):
  +rb = Bool.not(Bool.and(R.is_restore_bytes(ef), Bool.or(Bool.not(List.is_empty(&2, R.RefV, bf)), Bool.not(R.ht_eq(ph, ah)))))
  and_l(R.rvb_eq(rv, R.reversible_of(rev)), rb, and_r(R.names_match(bf, af), Bool.and(R.rvb_eq(rv, R.reversible_of(rev)), rb), h))

def not_or_not(+a: Bool, +b: Bool, +h: {Bool.not(Bool.or(Bool.not(a), Bool.not(b))) == True{} : Bool}) -> {Bool.and(a, b) == True{} : Bool}:
  match a:
    case False{}:
      absurd({Bool.and(False{}, b) == True{} : Bool}, false_ne_true(h))
    case True{}:
      match b:
        case False{}:
          absurd({False{} == True{} : Bool}, false_ne_true(h))
        case True{}:
          {==}

def Laws.well_formed_bytes(ph, bf, af, ai, ah, rev, rv, h):
  +e = List.is_empty(&2, R.RefV, bf)
  +ht = R.ht_eq(ph, ah)
  +rb = Bool.not(Bool.or(Bool.not(e), Bool.not(ht)))
  not_or_not(e, ht, and_r(R.rvb_eq(rv, R.reversible_of(rev)), rb, and_r(R.names_match(bf, af), Bool.and(R.rvb_eq(rv, R.reversible_of(rev)), rb), h)))

# ================================================================ R04

def is_prune(f: R.Fin) -> Bool:
  match f:
    case R.FPrune{}:
      True{}
    case _:
      False{}

def settle_ne_prune(-T: Type, +h: {R.FSettle{} == R.FPrune{} : R.Fin}) -> T:
  absurd(T, false_ne_true(Equal.cong(R.Fin, Bool, is_prune, R.FSettle{}, R.FPrune{}, h)))

def Laws.cancel_lost_race_is_success(success):
  match success:
    case True{}:
      {==}
    case False{}:
      {==}

def Laws.prune_only_unchanged(u, rep, h):
  match rep:
    case R.RSucceeded{}:
      settle_ne_prune({True{} == False{} : Bool}, h)
    case R.RCancelled{}:
      {==}
    case R.RFailed{}:
      {==}

def Laws.prune_never_drops_a_landed_write(success, stopped, landed, conflicted, u, atomic, h):
  match success:
    case True{}:
      settle_ne_prune({Bool.or(Bool.not(landed), Bool.and(Bool.not(stopped), conflicted)) == True{} : Bool}, h)
    case False{}:
      match stopped:
        case True{}:
          match landed:
            case True{}:
              settle_ne_prune({Bool.or(False{}, Bool.and(False{}, conflicted)) == True{} : Bool}, h)
            case False{}:
              {==}
        case False{}:
          match landed:
            case False{}:
              {==}
            case True{}:
              match conflicted:
                case True{}:
                  {==}
                case False{}:
                  absurd({False{} == True{} : Bool}, true_ne_false(atomic))

# ================================================================ R05a

def is_ctl_pass(c: R.Ctl) -> Bool:
  match c:
    case R.CtlPass{}:
      True{}
    case R.CtlRefuse{_}:
      False{}

def ctl_clash(-T: Type, +w: R.CWhy, +h: {R.CtlRefuse{w} == R.CtlPass{} : R.Ctl}) -> T:
  absurd(T, false_ne_true(Equal.cong(R.Ctl, Bool, is_ctl_pass, R.CtlRefuse{w}, R.CtlPass{}, h)))

def co_found(+same: Bool, +c: R.Control, +e: R.Op, +p: R.Phase, +h: {R.control.checked(R.check_operation.found(same), c, e, p) == R.CtlPass{} : R.Ctl}) -> {same == True{} : Bool}:
  match same:
    case True{}:
      {==}
    case False{}:
      ctl_clash({False{} == True{} : Bool}, R.CPhaseChanged{}, h)

def co_seen(+found: Maybe<&2, R.Op>, +c: R.Control, +e: R.Op, +p: R.Phase, +h: {R.control.checked(R.check_operation(found, e), c, e, p) == R.CtlPass{} : R.Ctl}) -> {R.op_eq_m(found, e) == True{} : Bool}:
  match found:
    case None{}:
      ctl_clash({False{} == True{} : Bool}, R.CNotInProgress{}, h)
    case Some{+f}:
      co_found(R.op_eq(f, e), c, e, p, h)

def Laws.control_hits_seen_op(c, e, p, h):
  co_seen(R.phase_op(p), c, e, p, h)

def gate_ready(+n: Nat, +x: Bool, +h: {R.continue_gate(n, x) == R.CtlPass{} : R.Ctl}) -> {Bool.and(Nat.is_eq(n, 0n), Bool.not(x)) == True{} : Bool}:
  match n:
    case 0n:
      match x:
        case True{}:
          ctl_clash({False{} == True{} : Bool}, R.CStagedChanges{}, h)
        case False{}:
          {==}
    case 1n+q:
      ctl_clash({False{} == True{} : Bool}, R.CUnresolved{1n+q}, h)

def continue_after(+first: R.Ctl, +e: R.Op, +p: R.Phase, +h: {R.control.checked(first, R.KContinue{}, e, p) == R.CtlPass{} : R.Ctl}) -> {Laws.ready(p) == True{} : Bool}:
  match first:
    case R.CtlRefuse{+w}:
      ctl_clash({Laws.ready(p) == True{} : Bool}, w, h)
    case R.CtlPass{}:
      match p:
        case R.PClean{}:
          ctl_clash({False{} == True{} : Bool}, R.CNotInProgress{}, h)
        case R.PBisect{}:
          ctl_clash({False{} == True{} : Bool}, R.CNotInProgress{}, h)
        case R.PPaused{+op, +n, +st}:
          gate_ready(n, Bool.and(R.is_rebase(op), st), h)

def Laws.continue_needs_ready(e, p, h):
  continue_after(R.check_operation(R.phase_op(p), e), e, p, h)

def skip_pick(+b: Bool, +h: {Bool.pick(R.Ctl, b, R.CtlPass{}, R.CtlRefuse{R.CSkipNotAvailable{}}) == R.CtlPass{} : R.Ctl}) -> {b == True{} : Bool}:
  match b:
    case True{}:
      {==}
    case False{}:
      ctl_clash({False{} == True{} : Bool}, R.CSkipNotAvailable{}, h)

def skip_after(+first: R.Ctl, +e: R.Op, +p: R.Phase, +h: {R.control.checked(first, R.KSkip{}, e, p) == R.CtlPass{} : R.Ctl}) -> {R.can_skip(e) == True{} : Bool}:
  match first:
    case R.CtlRefuse{+w}:
      ctl_clash({R.can_skip(e) == True{} : Bool}, w, h)
    case R.CtlPass{}:
      skip_pick(R.can_skip(e), h)

def Laws.skip_needs_sequencer(e, p, h):
  skip_after(R.check_operation(R.phase_op(p), e), e, p, h)

# ================================================================ R06

def is_enqueue(p: R.PushReq) -> Bool:
  match p:
    case R.PREnqueue{_}:
      True{}
    case _:
      False{}

def lease_of(p: R.PushReq) -> Maybe<&2, Nat>:
  match p:
    case R.PREnqueue{l}:
      l
    case _:
      None{}

def push_clash(-T: Type, +a: R.PushReq, +l: Maybe<&2, Nat>, +ha: {is_enqueue(a) == False{} : Bool}, +h: {a == R.PREnqueue{l} : R.PushReq}) -> T:
  +c = Equal.cong(R.PushReq, Bool, is_enqueue, a, R.PREnqueue{l}, h)
  absurd(T, false_ne_true(Equal.trans(Bool, False{}, is_enqueue(a), True{}, Equal.sym(Bool, is_enqueue(a), False{}, ha), c)))

def Laws.force_only_with_lease(read, hd, tr, l, h):
  match read:
    case False{}:
      push_clash({Bool.and(Maybe.is_some(&2, Nat, l), R.mnat_eq(l, tr)) == True{} : Bool}, R.PRNotRead{}, l, {==}, h)
    case True{}:
      match hd:
        case R.HDetached{+o}:
          push_clash({Bool.and(Maybe.is_some(&2, Nat, l), R.mnat_eq(l, tr)) == True{} : Bool}, R.PRNoBranch{}, l, {==}, h)
        case R.HUnborn{+n}:
          push_clash({Bool.and(Maybe.is_some(&2, Nat, l), R.mnat_eq(l, tr)) == True{} : Bool}, R.PRNoBranch{}, l, {==}, h)
        case R.HBranch{+n, +o}:
          match tr:
            case None{}:
              push_clash({Bool.and(Maybe.is_some(&2, Nat, l), R.mnat_eq(l, None{})) == True{} : Bool}, R.PRNoRemoteValue{}, l, {==}, h)
            case Some{+x}:
              +el = Equal.cong(R.PushReq, Maybe<&2, Nat>, lease_of, R.PREnqueue{Some{x}}, R.PREnqueue{l}, h)
              %el : {Bool.and(Maybe.is_some(&2, Nat, _), R.mnat_eq(_, Some{x})) == True{} : Bool}
              nat_eq_refl(x)

def Laws.plain_push_no_lease(read, hd, tr, l, h):
  match read:
    case False{}:
      push_clash({l == None{} : Maybe<&2, Nat>}, R.PRNotRead{}, l, {==}, h)
    case True{}:
      match hd:
        case R.HDetached{+o}:
          push_clash({l == None{} : Maybe<&2, Nat>}, R.PRNoBranch{}, l, {==}, h)
        case R.HUnborn{+n}:
          push_clash({l == None{} : Maybe<&2, Nat>}, R.PRNoBranch{}, l, {==}, h)
        case R.HBranch{+n, +o}:
          Equal.sym(Maybe<&2, Nat>, None{}, l, Equal.cong(R.PushReq, Maybe<&2, Nat>, lease_of, R.PREnqueue{None{}}, R.PREnqueue{l}, h))

def is_run(p: R.PushRun) -> Bool:
  match p:
    case R.PDRun{}:
      True{}
    case _:
      False{}

def run_clash(-T: Type, +a: R.PushRun, +ha: {is_run(a) == False{} : Bool}, +h: {a == R.PDRun{} : R.PushRun}) -> T:
  +c = Equal.cong(R.PushRun, Bool, is_run, a, R.PDRun{}, h)
  absurd(T, false_ne_true(Equal.trans(Bool, False{}, is_run(a), True{}, Equal.sym(Bool, is_run(a), False{}, ha), c)))

def dp_phase(+ok: Bool, +h: {R.dispatch_push.phase(ok) == R.PDRun{} : R.PushRun}) -> {ok == True{} : Bool}:
  match ok:
    case True{}:
      {==}
    case False{}:
      run_clash({False{} == True{} : Bool}, R.PDRepoBusy{}, {==}, h)

def dp_go(+on: Bool, +p: R.Phase, +h: {R.dispatch_push.go(on, p) == R.PDRun{} : R.PushRun}) -> {Bool.and(on, R.allows_local_writes(p)) == True{} : Bool}:
  match on:
    case False{}:
      run_clash({False{} == True{} : Bool}, R.PDBranchChanged{}, {==}, h)
    case True{}:
      dp_phase(R.allows_local_writes(p), h)

def Laws.no_push_while_paused(b, hd, p, h):
  dp_go(R.still_on(b, hd), p, h)

def Laws.no_blind_force(local, to, lease, up):
  match lease:
    case None{}:
      match up:
        case True{}:
          {==}
        case False{}:
          {==}
    case Some{R.Lease{+r, +o}}:
      match up:
        case True{}:
          {==}
        case False{}:
          {==}

def Laws.lease_in_argv(local, to, lease, up):
  match lease:
    case None{}:
      match up:
        case True{}:
          {==}
        case False{}:
          {==}
    case Some{R.Lease{+r, +o}}:
      match up:
        case True{}:
          {==}
        case False{}:
          {==}

# ================================================================ R10

def is_send(d: R.CancelD) -> Bool:
  match d:
    case R.DSendCancel{}:
      True{}
    case _:
      False{}

def cancel_clash(-T: Type, +a: R.CancelD, +ha: {is_send(a) == False{} : Bool}, +h: {a == R.DSendCancel{} : R.CancelD}) -> T:
  +c = Equal.cong(R.CancelD, Bool, is_send, a, R.DSendCancel{}, h)
  absurd(T, false_ne_true(Equal.trans(Bool, False{}, is_send(a), True{}, Equal.sym(Bool, is_send(a), False{}, ha), c)))

def ck_kill(+m: Bool, +h: {R.cancel.kill(m) == R.DSendCancel{} : R.CancelD}) -> {m == True{} : Bool}:
  match m:
    case True{}:
      {==}
    case False{}:
      cancel_clash({False{} == True{} : Bool}, R.DIgnore{}, {==}, h)

def Laws.cancel_respects_kill(run, q, r, h):
  match run:
    case R.NotRunning{}:
      match q:
        case True{}:
          cancel_clash({Bool.or(R.may_kill(r), False{}) == True{} : Bool}, R.DDropQueued{}, {==}, h)
        case False{}:
          cancel_clash({Bool.or(R.may_kill(r), False{}) == True{} : Bool}, R.DIgnore{}, {==}, h)
    case R.RRunning{}:
      or_l_t(R.may_kill(r), False{}, ck_kill(R.may_kill(r), h))
    case R.RAwaitingAuth{}:
      or_r_t(R.may_kill(r), True{}, {==})
    case R.RCancelling{}:
      cancel_clash({Bool.or(R.may_kill(r), False{}) == True{} : Bool}, R.DIgnore{}, {==}, h)

def Laws.non_atomic_never_killed(r):
  match r:
    case R.QCommit{}:
      {==}
    case R.QUndo{}:
      {==}
    case R.QInteractiveRebase{}:
      {==}
    case R.QStage{}:
      {==}
    case R.QUnstage{}:
      {==}
    case R.QDiscard{}:
      {==}
    case R.QFile{}:
      {==}
    case R.QFiles{}:
      {==}
    case R.QCreateBranch{}:
      {==}
    case R.QCreateBranchSwitch{}:
      {==}
    case R.QSwitchBranch{}:
      {==}
    case R.QRenameBranch{}:
      {==}
    case R.QDeleteBranch{}:
      {==}
    case R.QCreateTag{}:
      {==}
    case R.QDeleteTag{}:
      {==}
    case R.QPushTag{}:
      {==}
    case R.QDeleteRemoteTag{}:
      {==}
    case R.QStashSave{}:
      {==}
    case R.QStashApply{}:
      {==}
    case R.QStashPop{}:
      {==}
    case R.QStashDrop{}:
      {==}
    case R.QFetch{}:
      {==}
    case R.QPull{}:
      {==}
    case R.QPush{}:
      {==}
    case R.QSetUpstream{}:
      {==}
    case R.QResolveFile{}:
      {==}
    case R.QContinue{}:
      {==}
    case R.QSkip{}:
      {==}
    case R.QAbort{}:
      {==}
    case R.QCherryPick{}:
      {==}
    case R.QRevert{}:
      {==}
    case R.QReset{}:
      {==}
    case R.QWorktreeAdd{}:
      {==}
    case R.QWorktreeRemove{}:
      {==}
    case R.QSubmodule{}:
      {==}
    case R.QLfsPull{}:
      {==}
    case R.QCheckoutPr{}:
      {==}

def Laws.request_and_args_agree(r):
  match r:
    case R.QCommit{}:
      {==}
    case R.QUndo{}:
      {==}
    case R.QInteractiveRebase{}:
      {==}
    case R.QStage{}:
      {==}
    case R.QUnstage{}:
      {==}
    case R.QDiscard{}:
      {==}
    case R.QFile{}:
      {==}
    case R.QFiles{}:
      {==}
    case R.QCreateBranch{}:
      {==}
    case R.QCreateBranchSwitch{}:
      {==}
    case R.QSwitchBranch{}:
      {==}
    case R.QRenameBranch{}:
      {==}
    case R.QDeleteBranch{}:
      {==}
    case R.QCreateTag{}:
      {==}
    case R.QDeleteTag{}:
      {==}
    case R.QPushTag{}:
      {==}
    case R.QDeleteRemoteTag{}:
      {==}
    case R.QStashSave{}:
      {==}
    case R.QStashApply{}:
      {==}
    case R.QStashPop{}:
      {==}
    case R.QStashDrop{}:
      {==}
    case R.QFetch{}:
      {==}
    case R.QPull{}:
      {==}
    case R.QPush{}:
      {==}
    case R.QSetUpstream{}:
      {==}
    case R.QResolveFile{}:
      {==}
    case R.QContinue{}:
      {==}
    case R.QSkip{}:
      {==}
    case R.QAbort{}:
      {==}
    case R.QCherryPick{}:
      {==}
    case R.QRevert{}:
      {==}
    case R.QReset{}:
      {==}
    case R.QWorktreeAdd{}:
      {==}
    case R.QWorktreeRemove{}:
      {==}
    case R.QSubmodule{}:
      {==}
    case R.QLfsPull{}:
      {==}
    case R.QCheckoutPr{}:
      {==}

# ================================================================ R03b

def Laws.replay_checks_disk(rs, hr, eff, eh, ei, st, d, fl, o, h):
  +a = Laws.first_pass_all(R.replay_checks(rs, hr, eff, eh, ei, st, d, fl, o), h)
  +c = R.relabel(R.first(R.check(eh, ei, o)), R.XCheck{})
  is_pass_relabel(R.first(R.check(eh, ei, o)), R.XCheck{}, and_l(R.is_pass(c), R.all_pass(R.replay.branch(st, d, eff, rs, hr, eh, ei, fl, o)), a))

def branch_of(+rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +eh: R.Head, +ei: R.Index, +st: Maybe<&2, Maybe<&2, Nat>>, +d: R.DiscardAt, +fl: Bool, +o: R.Obs, +h: {R.undo_replay(rs, hr, eff, eh, ei, st, d, fl, o) == R.Pass{} : R.Chk}) -> {R.all_pass(R.replay.branch(st, d, eff, rs, hr, eh, ei, fl, o)) == True{} : Bool}:
  +a = Laws.first_pass_all(R.replay_checks(rs, hr, eff, eh, ei, st, d, fl, o), h)
  +c = R.relabel(R.first(R.check(eh, ei, o)), R.XCheck{})
  and_r(R.is_pass(c), R.all_pass(R.replay.branch(st, d, eff, rs, hr, eh, ei, fl, o)), a)

def Laws.replay_stash_top(rs, hr, eff, eh, ei, top, d, fl, o, h):
  +b = branch_of(rs, hr, eff, eh, ei, Some{top}, d, fl, o, h)
  +m = R.mnat_eq(R.stash_top(R.Obs.stash(o)), top)
  is_pass_when(m, R.XStash{}, and_l(R.is_pass(R.when(m, R.XStash{})), True{}, b))

def Laws.replay_discard_file(rs, hr, eff, eh, ei, af, fd, fl, o, h):
  +b = branch_of(rs, hr, eff, eh, ei, None{}, R.DiscardAt{af, fd}, fl, o, h)
  +w = R.is_pass(R.when(R.file_eq(fd, af), R.XDiscard{}))
  +ac = R.is_pass(R.replay.acquire(eh, ei, o))
  is_pass_when(R.file_eq(fd, af), R.XDiscard{}, and_l(w, True{}, and_r(ac, Bool.and(w, True{}), b)))

def refs_cas(+rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +o: R.Obs, +h: {R.all_pass(R.replay.refs(rs, hr, o)) == True{} : Bool}) -> {R.restore_ok.go(rs, o) == True{} : Bool}:
  match hr:
    case None{}:
      is_pass_when(R.restore_ok.go(rs, o), R.XCas{}, and_l(R.is_pass(R.restore_ok(rs, o, R.XCas{})), True{}, h))
    case Some{+x}:
      is_pass_when(R.restore_ok.go(rs, o), R.XHead{}, and_l(R.is_pass(R.restore_ok(rs, o, R.XHead{})), Bool.and(R.is_pass(R.restore_ok(rs, o, R.XCas{})), True{}), h))

def index_cas(+eff: R.Effect, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eh: R.Head, +ei: R.Index, +fl: Bool, +o: R.Obs, +hb: {Laws.not_bytes(eff) == True{} : Bool}, +h: {R.all_pass(R.replay.index(eff, rs, hr, eh, ei, fl, o)) == True{} : Bool}) -> {R.restore_ok.go(rs, o) == True{} : Bool}:
  match eff:
    case R.ERestoreBytes{}:
      absurd({R.restore_ok.go(rs, o) == True{} : Bool}, false_ne_true(hb))
    case R.ERewritesTree{}:
      refs_cas(rs, hr, o, and_r(R.is_pass(R.when(Bool.not(fl), R.XFlags{})), R.all_pass(R.replay.refs(rs, hr, o)), h))
    case R.EUntouched{}:
      refs_cas(rs, hr, o, h)
    case R.ERewrites{}:
      match hr:
        case None{}:
          refs_cas(rs, None{}, o, and_r(R.is_pass(R.replay.acquire(eh, ei, o)), R.all_pass(R.replay.refs(rs, None{}, o)), h))
        case Some{+x}:
          refs_cas(rs, Some{x}, o, h)

def Laws.replay_refs_cas(rs, hr, eff, eh, ei, fl, o, hb, h):
  index_cas(eff, rs, hr, eh, ei, fl, o, hb, branch_of(rs, hr, eff, eh, ei, None{}, R.NoDiscard{}, fl, o, h))

def flags_first(+c: R.Chk, +rest: List<&2, R.Chk>, +hc: {R.is_pass(c) == True{} : Bool}) -> {R.first(Con{R.relabel(c, R.XCheck{}), Con{R.Refuse{R.XFlags{}}, rest}}) == R.Refuse{R.XFlags{}} : R.Chk}:
  match c:
    case R.Pass{}:
      {==}
    case R.Refuse{+k}:
      pass_clash({R.first(Con{R.Refuse{R.XCheck{}}, Con{R.Refuse{R.XFlags{}}, rest}}) == R.Refuse{R.XFlags{}} : R.Chk}, k, hc)

def Laws.replay_flags_refuse(rs, hr, eh, ei, o, hc):
  flags_first(R.first(R.check(eh, ei, o)), R.replay.refs(rs, hr, o), hc)

# ================================================================ R03a

def kind_replay(s: Maybe<&2, Maybe<&2, Nat>>, d: Bool) -> Nat:
  match s:
    case Some{_}:
      1n
    case None{}:
      match d:
        case True{}:
          2n
        case False{}:
          3n

def kind_of(p: R.Plan) -> Nat:
  match p:
    case R.PRefuse{_}:
      0n
    case R.PReplay{_, _, _, s, d}:
      kind_replay(s, d)

def plan_clash(-T: Type, +a: R.Plan, +b: R.Plan, +h: {a == b : R.Plan}, +hn: {Nat.is_eq(kind_of(a), kind_of(b)) == False{} : Bool}) -> T:
  +c = Equal.cong(R.Plan, Bool, x => Nat.is_eq(kind_of(x), kind_of(b)), a, b, h)
  +t = Equal.trans(Bool, Nat.is_eq(kind_of(a), kind_of(b)), Nat.is_eq(kind_of(b), kind_of(b)), True{}, c, nat_eq_refl(kind_of(b)))
  absurd(T, false_ne_true(Equal.trans(Bool, False{}, Nat.is_eq(kind_of(a), kind_of(b)), True{}, Equal.sym(Bool, Nat.is_eq(kind_of(a), kind_of(b)), False{}, hn), t)))

def plan_refs(p: R.Plan) -> List<&2, R.Restore>:
  match p:
    case R.PRefuse{_}:
      []
    case R.PReplay{rs, _, _, _, _}:
      rs

def plan_head(p: R.Plan) -> Maybe<&2, R.HRest>:
  match p:
    case R.PRefuse{_}:
      None{}
    case R.PReplay{_, hr, _, _, _}:
      hr

def is_done(l: R.ULoop) -> Bool:
  match l:
    case R.LMoved{_}:
      False{}
    case R.LDone{_}:
      True{}

def done_of(l: R.ULoop) -> List<&2, R.Restore>:
  match l:
    case R.LMoved{_}:
      []
    case R.LDone{rs}:
      rs

def loop_clash(-T: Type, +n: Nat, +rs: List<&2, R.Restore>, +h: {R.LMoved{n} == R.LDone{rs} : R.ULoop}) -> T:
  absurd(T, false_ne_true(Equal.cong(R.ULoop, Bool, is_done, R.LMoved{n}, R.LDone{rs}, h)))

def some_ne_none(-T: Type, -A: Data, +x: A, +h: {Some{x} == None{} : Maybe<&2, A>}) -> T:
  absurd(T, true_ne_false(Equal.cong(Maybe<&2, A>, Bool, m => Maybe.is_some(&2, A, m), Some{x}, None{}, h)))

def F1(+o: R.Obs) -> Type:
  {R.is_clean(R.Obs.phase(o)) == True{} : Bool}

def F2(+ph: R.HTarget, +ah: R.HTarget, +ef: R.Effect, +bf: List<&2, R.RefV>, +o: R.Obs) -> Type:
  {R.head_gates(ph, ah, ef, R.head_restore(ph, ah, bf, o), o) == None{} : Maybe<&2, R.UWhy>}

def F3(+bf: List<&2, R.RefV>, +af: List<&2, R.RefV>, +hr: Maybe<&2, R.HRest>, +o: R.Obs, +rs: List<&2, R.Restore>) -> Type:
  {R.refs_loop(bf, af, R.is_some_hr(hr), o) == R.LDone{rs} : R.ULoop}

def F4(+ef: R.Effect, +ai: R.Index, +o: R.Obs) -> Type:
  {Bool.or(R.is_untouched(ef), R.id_eq(R.index_id(R.Obs.index(o)), R.index_id(ai))) == True{} : Bool}

def F5(+bf: List<&2, R.RefV>, +af: List<&2, R.RefV>) -> Type:
  {Maybe.is_none(&2, Nat, R.ref_mismatch(bf, af)) == True{} : Bool}

def idx_walk(-G: Type, +ok: Bool, +rs2: List<&2, R.Restore>, +hr2: Maybe<&2, R.HRest>, +eff2: R.Effect, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +h: {R.plan.index(ok, rs2, hr2, eff2) == R.PReplay{rs, hr, eff, None{}, False{}} : R.Plan}, k: {ok == True{} : Bool} -> {rs2 == rs : List<&2, R.Restore>} -> {hr2 == hr : Maybe<&2, R.HRest>} -> G) -> G:
  match ok:
    case False{}:
      plan_clash(G, R.PRefuse{R.UChangedIndex{}}, R.PReplay{rs, hr, eff, None{}, False{}}, h, {==})
    case True{}:
      k({==}, Equal.cong(R.Plan, List<&2, R.Restore>, plan_refs, R.PReplay{rs2, hr2, eff2, None{}, False{}}, R.PReplay{rs, hr, eff, None{}, False{}}, h), Equal.cong(R.Plan, Maybe<&2, R.HRest>, plan_head, R.PReplay{rs2, hr2, eff2, None{}, False{}}, R.PReplay{rs, hr, eff, None{}, False{}}, h))

def fin_walk(-G: Type, +gate: Maybe<&2, R.UWhy>, +loop: R.ULoop, +idx: Bool, +hr2: Maybe<&2, R.HRest>, +eff2: R.Effect, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +h: {R.plan.fin(gate, loop, idx, hr2, eff2) == R.PReplay{rs, hr, eff, None{}, False{}} : R.Plan}, k: {gate == None{} : Maybe<&2, R.UWhy>} -> {loop == R.LDone{rs} : R.ULoop} -> {Bool.or(R.is_untouched(eff2), idx) == True{} : Bool} -> {hr2 == hr : Maybe<&2, R.HRest>} -> G) -> G:
  match gate:
    case Some{+w}:
      plan_clash(G, R.PRefuse{w}, R.PReplay{rs, hr, eff, None{}, False{}}, h, {==})
    case None{}:
      match loop:
        case R.LMoved{+n}:
          plan_clash(G, R.PRefuse{R.UChangedRef{n}}, R.PReplay{rs, hr, eff, None{}, False{}}, h, {==})
        case R.LDone{+rs2}:
          idx_walk(G, Bool.or(R.is_untouched(eff2), idx), rs2, hr2, eff2, rs, hr, eff, h, ok => ers => ehr => k({==}, Equal.cong(List<&2, R.Restore>, R.ULoop, x => R.LDone{x}, rs2, rs, ers), ok, ehr))

def loop_fix(+bf: List<&2, R.RefV>, +af: List<&2, R.RefV>, +o: R.Obs, +rs: List<&2, R.Restore>, +hr2: Maybe<&2, R.HRest>, +hr: Maybe<&2, R.HRest>, +l: {R.refs_loop(bf, af, R.is_some_hr(hr2), o) == R.LDone{rs} : R.ULoop}, +e: {hr2 == hr : Maybe<&2, R.HRest>}) -> F3(bf, af, hr, o, rs):
  %e : F3(bf, af, _, o, rs)
  l

def main_walk(-G: Type, +ph: R.HTarget, +bf: List<&2, R.RefV>, +af: List<&2, R.RefV>, +ai: R.Index, +ah: R.HTarget, +ef: R.Effect, +rev: R.Reverse, +rv: R.Rvb, +o: R.Obs, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +h: {R.plan.main(R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}, o) == R.PReplay{rs, hr, eff, None{}, False{}} : R.Plan}, k: F2(ph, ah, ef, bf, o) -> F3(bf, af, hr, o, rs) -> F4(ef, ai, o) -> G) -> G:
  +HR = R.head_restore(ph, ah, bf, o)
  fin_walk(G, R.head_gates(ph, ah, ef, HR, o), R.refs_loop(bf, af, R.is_some_hr(HR), o), R.id_eq(R.index_id(R.Obs.index(o)), R.index_id(ai)), HR, ef, rs, hr, eff, h, g => l => i => e => k(g, loop_fix(bf, af, o, rs, HR, hr, l, e), i))

def discard_walk(-G: Type, +rev: R.Reverse, +ph: R.HTarget, +bf: List<&2, R.RefV>, +af: List<&2, R.RefV>, +ai: R.Index, +ah: R.HTarget, +ef: R.Effect, +rv: R.Rvb, +o: R.Obs, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +h: {R.plan.discard(rev, R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}, o) == R.PReplay{rs, hr, eff, None{}, False{}} : R.Plan}, k: F2(ph, ah, ef, bf, o) -> F3(bf, af, hr, o, rs) -> F4(ef, ai, o) -> G) -> G:
  match rev:
    case R.VDiscard{}:
      plan_clash(G, R.PReplay{[], None{}, R.EUntouched{}, None{}, True{}}, R.PReplay{rs, hr, eff, None{}, False{}}, h, {==})
    case R.VRefs{}:
      main_walk(G, ph, bf, af, ai, ah, ef, R.VRefs{}, rv, o, rs, hr, eff, h, k)
    case R.VStashStore{+x}:
      main_walk(G, ph, bf, af, ai, ah, ef, R.VStashStore{x}, rv, o, rs, hr, eff, h, k)
    case R.VStashKept{+x}:
      main_walk(G, ph, bf, af, ai, ah, ef, R.VStashKept{x}, rv, o, rs, hr, eff, h, k)
    case R.VNever{+w}:
      main_walk(G, ph, bf, af, ai, ah, ef, R.VNever{w}, rv, o, rs, hr, eff, h, k)

def phase_walk(-G: Type, +clean: Bool, +rev: R.Reverse, +ph: R.HTarget, +bf: List<&2, R.RefV>, +af: List<&2, R.RefV>, +ai: R.Index, +ah: R.HTarget, +ef: R.Effect, +rv: R.Rvb, +o: R.Obs, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +h: {R.plan.phase(clean, rev, R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}, o) == R.PReplay{rs, hr, eff, None{}, False{}} : R.Plan}, k: {clean == True{} : Bool} -> F2(ph, ah, ef, bf, o) -> F3(bf, af, hr, o, rs) -> F4(ef, ai, o) -> G) -> G:
  match clean:
    case False{}:
      plan_clash(G, R.PRefuse{R.UBusy{}}, R.PReplay{rs, hr, eff, None{}, False{}}, h, {==})
    case True{}:
      discard_walk(G, rev, ph, bf, af, ai, ah, ef, rv, o, rs, hr, eff, h, k({==}))

def stash_go_clash(-T: Type, +same: Bool, +now: Maybe<&2, Nat>, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +h: {R.plan_stash_store.go(same, now) == R.PReplay{rs, hr, eff, None{}, False{}} : R.Plan}) -> T:
  match same:
    case False{}:
      plan_clash(T, R.PRefuse{R.UChangedRef{1n}}, R.PReplay{rs, hr, eff, None{}, False{}}, h, {==})
    case True{}:
      plan_clash(T, R.PReplay{[], None{}, R.EUntouched{}, Some{now}, False{}}, R.PReplay{rs, hr, eff, None{}, False{}}, h, {==})

def rev_walk(-G: Type, +rev: R.Reverse, +ph: R.HTarget, +bf: List<&2, R.RefV>, +af: List<&2, R.RefV>, +ai: R.Index, +ah: R.HTarget, +ef: R.Effect, +rv: R.Rvb, +o: R.Obs, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +h: {R.plan.rev(rev, R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}, o) == R.PReplay{rs, hr, eff, None{}, False{}} : R.Plan}, k: F1(o) -> F2(ph, ah, ef, bf, o) -> F3(bf, af, hr, o, rs) -> F4(ef, ai, o) -> G) -> G:
  match rev:
    case R.VStashStore{+x}:
      stash_go_clash(G, R.mnat_eq(R.current_value(1n, o), R.recorded(1n, af)), R.current_value(1n, o), rs, hr, eff, h)
    case R.VRefs{}:
      phase_walk(G, R.is_clean(R.Obs.phase(o)), R.VRefs{}, ph, bf, af, ai, ah, ef, rv, o, rs, hr, eff, h, k)
    case R.VStashKept{+x}:
      phase_walk(G, R.is_clean(R.Obs.phase(o)), R.VStashKept{x}, ph, bf, af, ai, ah, ef, rv, o, rs, hr, eff, h, k)
    case R.VNever{+w}:
      phase_walk(G, R.is_clean(R.Obs.phase(o)), R.VNever{w}, ph, bf, af, ai, ah, ef, rv, o, rs, hr, eff, h, k)
    case R.VDiscard{}:
      phase_walk(G, R.is_clean(R.Obs.phase(o)), R.VDiscard{}, ph, bf, af, ai, ah, ef, rv, o, rs, hr, eff, h, k)

def mm_walk(-G: Type, +m: Maybe<&2, Nat>, +ph: R.HTarget, +bf: List<&2, R.RefV>, +af: List<&2, R.RefV>, +ai: R.Index, +ah: R.HTarget, +ef: R.Effect, +rev: R.Reverse, +rv: R.Rvb, +o: R.Obs, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +h: {R.plan.mismatch(m, R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}, o) == R.PReplay{rs, hr, eff, None{}, False{}} : R.Plan}, k: {Maybe.is_none(&2, Nat, m) == True{} : Bool} -> F1(o) -> F2(ph, ah, ef, bf, o) -> F3(bf, af, hr, o, rs) -> F4(ef, ai, o) -> G) -> G:
  match m:
    case Some{+n}:
      plan_clash(G, R.PRefuse{R.UChangedRef{n}}, R.PReplay{rs, hr, eff, None{}, False{}}, h, {==})
    case None{}:
      rev_walk(G, rev, ph, bf, af, ai, ah, ef, rv, o, rs, hr, eff, h, k({==}))

def top_walk(-G: Type, +rv: R.Rvb, +ph: R.HTarget, +bf: List<&2, R.RefV>, +af: List<&2, R.RefV>, +ai: R.Index, +ah: R.HTarget, +ef: R.Effect, +rev: R.Reverse, +o: R.Obs, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +h: {R.undo_plan(Some{R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}}, o) == R.PReplay{rs, hr, eff, None{}, False{}} : R.Plan}, k: F5(bf, af) -> F1(o) -> F2(ph, ah, ef, bf, o) -> F3(bf, af, hr, o, rs) -> F4(ef, ai, o) -> G) -> G:
  match rv:
    case R.RNo{+w}:
      plan_clash(G, R.PRefuse{R.UNotUndoable{w}}, R.PReplay{rs, hr, eff, None{}, False{}}, h, {==})
    case R.RYes{}:
      mm_walk(G, R.ref_mismatch(bf, af), ph, bf, af, ai, ah, ef, rev, R.RYes{}, o, rs, hr, eff, h, k)

# ---------------------------------------------------------------- loop

def gates_go(+same: Bool, +u: Bool, +b: Bool, +h: {R.head_gates.go(same, u, b) == None{} : Maybe<&2, R.UWhy>}) -> {same == True{} : Bool}:
  match same:
    case False{}:
      some_ne_none({False{} == True{} : Bool}, R.UWhy, R.UChangedHead{}, h)
    case True{}:
      {==}

def step_done_same(+same: Bool, +rest: R.ULoop, +skip: Bool, +n: Nat, +now: Maybe<&2, Nat>, +back: Maybe<&2, Nat>, +h: {is_done(R.refs_loop.step(same, skip, n, now, back, rest)) == True{} : Bool}) -> {same == True{} : Bool}:
  match same:
    case False{}:
      absurd({False{} == True{} : Bool}, false_ne_true(h))
    case True{}:
      {==}

def step_done_rest(+same: Bool, +rest: R.ULoop, +skip: Bool, +n: Nat, +now: Maybe<&2, Nat>, +back: Maybe<&2, Nat>, +h: {is_done(R.refs_loop.step(same, skip, n, now, back, rest)) == True{} : Bool}) -> {is_done(rest) == True{} : Bool}:
  match same:
    case False{}:
      absurd({is_done(rest) == True{} : Bool}, false_ne_true(h))
    case True{}:
      match rest:
        case R.LMoved{+k}:
          absurd({False{} == True{} : Bool}, false_ne_true(h))
        case R.LDone{+rs}:
          {==}

def loop_unmoved(+bf: List<&2, R.RefV>, +af: List<&2, R.RefV>, +hs: Bool, +o: R.Obs, +h: {is_done(R.refs_loop(bf, af, hs, o)) == True{} : Bool}) -> {Laws.refs_unmoved(bf, af, o) == True{} : Bool}:
  match bf af:
    case Nil{} Nil{}:
      {==}
    case Nil{} Con{+y, +at}:
      {==}
    case Con{R.RefV{+n, +b}, +bt} Nil{}:
      {==}
    case Con{R.RefV{+n, +b}, +bt} Con{R.RefV{+m, +a}, +at}:
      +same = R.mnat_eq(R.current_value(n, o), a)
      +skip = Bool.and(hs, Nat.is_eq(n, 0n))
      +rest = R.refs_loop(bt, at, hs, o)
      and_t(same, Laws.refs_unmoved(bt, at, o), step_done_same(same, rest, skip, n, R.current_value(n, o), b, h), loop_unmoved(bt, at, hs, o, step_done_rest(same, rest, skip, n, R.current_value(n, o), b, h)))

def step_rest_eq(+same: Bool, +rest: R.ULoop, +skip: Bool, +n: Nat, +now: Maybe<&2, Nat>, +back: Maybe<&2, Nat>, +rs: List<&2, R.Restore>, +h: {R.refs_loop.step(same, skip, n, now, back, rest) == R.LDone{rs} : R.ULoop}) -> {rest == R.LDone{done_of(rest)} : R.ULoop}:
  match same:
    case False{}:
      loop_clash({rest == R.LDone{done_of(rest)} : R.ULoop}, n, rs, h)
    case True{}:
      match rest:
        case R.LMoved{+k}:
          loop_clash({R.LMoved{k} == R.LDone{done_of(R.LMoved{k})} : R.ULoop}, k, rs, h)
        case R.LDone{+rs2}:
          {==}

def step_restores(+same: Bool, +rest: R.ULoop, +skip: Bool, +n: Nat, +now: Maybe<&2, Nat>, +back: Maybe<&2, Nat>, +rs: List<&2, R.Restore>, +h: {R.refs_loop.step(same, skip, n, now, back, rest) == R.LDone{rs} : R.ULoop}) -> {Laws.restores_of(rs) == Laws.recorded_of.keep(skip, R.RefV{n, back}, Laws.restores_of(done_of(rest))) : List<&2, R.RefV>}:
  match same:
    case False{}:
      loop_clash({Laws.restores_of(rs) == Laws.recorded_of.keep(skip, R.RefV{n, back}, Laws.restores_of(done_of(rest))) : List<&2, R.RefV>}, n, rs, h)
    case True{}:
      match rest:
        case R.LMoved{+k}:
          loop_clash({Laws.restores_of(rs) == Laws.recorded_of.keep(skip, R.RefV{n, back}, Laws.restores_of(done_of(R.LMoved{k}))) : List<&2, R.RefV>}, k, rs, h)
        case R.LDone{+rs2}:
          match skip:
            case True{}:
              +e = Equal.cong(R.ULoop, List<&2, R.Restore>, done_of, R.LDone{rs2}, R.LDone{rs}, h)
              %e : {Laws.restores_of(_) == Laws.restores_of(rs2) : List<&2, R.RefV>}
              {==}
            case False{}:
              +e = Equal.cong(R.ULoop, List<&2, R.Restore>, done_of, R.LDone{R.Restore{n, now, back} <> rs2}, R.LDone{rs}, h)
              %e : {Laws.restores_of(_) == R.RefV{n, back} <> Laws.restores_of(rs2) : List<&2, R.RefV>}
              {==}

def loop_restores(+bf: List<&2, R.RefV>, +af: List<&2, R.RefV>, +hs: Bool, +o: R.Obs, +rs: List<&2, R.Restore>, +h: {R.refs_loop(bf, af, hs, o) == R.LDone{rs} : R.ULoop}, +hm: {Maybe.is_none(&2, Nat, R.ref_mismatch(bf, af)) == True{} : Bool}) -> {Laws.restores_of(rs) == Laws.recorded_of(bf, hs) : List<&2, R.RefV>}:
  match bf af:
    case Nil{} Nil{}:
      +e = Equal.cong(R.ULoop, List<&2, R.Restore>, done_of, R.LDone{[]}, R.LDone{rs}, h)
      %e : {Laws.restores_of(_) == [] : List<&2, R.RefV>}
      {==}
    case Nil{} Con{+y, +at}:
      +e = Equal.cong(R.ULoop, List<&2, R.Restore>, done_of, R.LDone{[]}, R.LDone{rs}, h)
      %e : {Laws.restores_of(_) == [] : List<&2, R.RefV>}
      {==}
    case Con{R.RefV{+n, +b}, +bt} Nil{}:
      absurd({Laws.restores_of(rs) == Laws.recorded_of(Con{R.RefV{n, b}, bt}, hs) : List<&2, R.RefV>}, false_ne_true(hm))
    case Con{R.RefV{+n, +b}, +bt} Con{R.RefV{+m, +a}, +at}:
      +same = R.mnat_eq(R.current_value(n, o), a)
      +skip = Bool.and(hs, Nat.is_eq(n, 0n))
      +rest = R.refs_loop(bt, at, hs, o)
      +now = R.current_value(n, o)
      +er = step_rest_eq(same, rest, skip, n, now, b, rs, h)
      +hm2 = mis_step_rest(Nat.is_eq(n, m), n, R.ref_mismatch(bt, at), hm)
      +ih = loop_restores(bt, at, hs, o, done_of(rest), er, hm2)
      +st = step_restores(same, rest, skip, n, now, b, rs, h)
      +c = Equal.cong(List<&2, R.RefV>, List<&2, R.RefV>, x => Laws.recorded_of.keep(skip, R.RefV{n, b}, x), Laws.restores_of(done_of(rest)), Laws.recorded_of(bt, hs), ih)
      Equal.trans(List<&2, R.RefV>, Laws.restores_of(rs), Laws.recorded_of.keep(skip, R.RefV{n, b}, Laws.restores_of(done_of(rest))), Laws.recorded_of.keep(skip, R.RefV{n, b}, Laws.recorded_of(bt, hs)), st, c)

def Laws.undo_overwrites_nothing(ph, bf, af, ai, ah, ef, rev, rv, o, rs, hr, eff, h):
  -G = {Bool.and(R.is_clean(R.Obs.phase(o)), Bool.and(R.ht_eq(R.head_target(R.Obs.head(o)), ah), Bool.and(Laws.refs_unmoved(bf, af, o), Bool.or(R.is_untouched(ef), R.id_eq(R.index_id(R.Obs.index(o)), R.index_id(ai)))))) == True{} : Bool}
  +HR = R.head_restore(ph, ah, bf, o)
  top_walk(G, rv, ph, bf, af, ai, ah, ef, rev, o, rs, hr, eff, h, f5 => f1 => f2 => f3 => f4 => and_t(R.is_clean(R.Obs.phase(o)), Bool.and(R.ht_eq(R.head_target(R.Obs.head(o)), ah), Bool.and(Laws.refs_unmoved(bf, af, o), Bool.or(R.is_untouched(ef), R.id_eq(R.index_id(R.Obs.index(o)), R.index_id(ai))))), f1, and_t(R.ht_eq(R.head_target(R.Obs.head(o)), ah), Bool.and(Laws.refs_unmoved(bf, af, o), Bool.or(R.is_untouched(ef), R.id_eq(R.index_id(R.Obs.index(o)), R.index_id(ai)))), gates_go(R.ht_eq(R.head_target(R.Obs.head(o)), ah), Bool.and(Bool.not(R.is_some_hr(HR)), Bool.not(R.ht_eq(ah, ph))), Bool.and(R.is_restore_bytes(ef), R.is_some_hr(HR)), f2), and_t(Laws.refs_unmoved(bf, af, o), Bool.or(R.is_untouched(ef), R.id_eq(R.index_id(R.Obs.index(o)), R.index_id(ai))), loop_unmoved(bf, af, R.is_some_hr(hr), o, Equal.cong(R.ULoop, Bool, is_done, R.refs_loop(bf, af, R.is_some_hr(hr), o), R.LDone{rs}, f3)), f4))))

def Laws.undo_restores_recorded(ph, bf, af, ai, ah, ef, rev, rv, o, rs, hr, eff, h):
  top_walk({Laws.restores_of(rs) == Laws.recorded_of(bf, R.is_some_hr(hr)) : List<&2, R.RefV>}, rv, ph, bf, af, ai, ah, ef, rev, o, rs, hr, eff, h, f5 => f1 => f2 => f3 => f4 => loop_restores(bf, af, R.is_some_hr(hr), o, rs, f3, f5))

# ---------------------------------------------------------------- discard and stash replays

def d_stash_go(-T: Type, +same: Bool, +now: Maybe<&2, Nat>, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +h: {R.plan_stash_store.go(same, now) == R.PReplay{rs, hr, eff, None{}, True{}} : R.Plan}) -> T:
  match same:
    case False{}:
      plan_clash(T, R.PRefuse{R.UChangedRef{1n}}, R.PReplay{rs, hr, eff, None{}, True{}}, h, {==})
    case True{}:
      plan_clash(T, R.PReplay{[], None{}, R.EUntouched{}, Some{now}, False{}}, R.PReplay{rs, hr, eff, None{}, True{}}, h, {==})

def d_phase(+clean: Bool, +rev: R.Reverse, +ph: R.HTarget, +bf: List<&2, R.RefV>, +af: List<&2, R.RefV>, +ai: R.Index, +ah: R.HTarget, +ef: R.Effect, +rv: R.Rvb, +o: R.Obs, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +h: {R.plan.phase(clean, rev, R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}, o) == R.PReplay{rs, hr, eff, None{}, True{}} : R.Plan}) -> {clean == True{} : Bool}:
  match clean:
    case False{}:
      plan_clash({False{} == True{} : Bool}, R.PRefuse{R.UBusy{}}, R.PReplay{rs, hr, eff, None{}, True{}}, h, {==})
    case True{}:
      {==}

def d_rev(+rev: R.Reverse, +ph: R.HTarget, +bf: List<&2, R.RefV>, +af: List<&2, R.RefV>, +ai: R.Index, +ah: R.HTarget, +ef: R.Effect, +rv: R.Rvb, +o: R.Obs, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +h: {R.plan.rev(rev, R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}, o) == R.PReplay{rs, hr, eff, None{}, True{}} : R.Plan}) -> F1(o):
  match rev:
    case R.VStashStore{+x}:
      d_stash_go(F1(o), R.mnat_eq(R.current_value(1n, o), R.recorded(1n, af)), R.current_value(1n, o), rs, hr, eff, h)
    case R.VRefs{}:
      d_phase(R.is_clean(R.Obs.phase(o)), R.VRefs{}, ph, bf, af, ai, ah, ef, rv, o, rs, hr, eff, h)
    case R.VStashKept{+x}:
      d_phase(R.is_clean(R.Obs.phase(o)), R.VStashKept{x}, ph, bf, af, ai, ah, ef, rv, o, rs, hr, eff, h)
    case R.VNever{+w}:
      d_phase(R.is_clean(R.Obs.phase(o)), R.VNever{w}, ph, bf, af, ai, ah, ef, rv, o, rs, hr, eff, h)
    case R.VDiscard{}:
      d_phase(R.is_clean(R.Obs.phase(o)), R.VDiscard{}, ph, bf, af, ai, ah, ef, rv, o, rs, hr, eff, h)

def d_mm(+m: Maybe<&2, Nat>, +ph: R.HTarget, +bf: List<&2, R.RefV>, +af: List<&2, R.RefV>, +ai: R.Index, +ah: R.HTarget, +ef: R.Effect, +rev: R.Reverse, +rv: R.Rvb, +o: R.Obs, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +h: {R.plan.mismatch(m, R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}, o) == R.PReplay{rs, hr, eff, None{}, True{}} : R.Plan}) -> F1(o):
  match m:
    case Some{+n}:
      plan_clash(F1(o), R.PRefuse{R.UChangedRef{n}}, R.PReplay{rs, hr, eff, None{}, True{}}, h, {==})
    case None{}:
      d_rev(rev, ph, bf, af, ai, ah, ef, rv, o, rs, hr, eff, h)

def Laws.undo_discard_clean(ph, bf, af, ai, ah, ef, rev, rv, o, rs, hr, eff, h):
  match rv:
    case R.RNo{+w}:
      plan_clash(F1(o), R.PRefuse{R.UNotUndoable{w}}, R.PReplay{rs, hr, eff, None{}, True{}}, h, {==})
    case R.RYes{}:
      d_mm(R.ref_mismatch(bf, af), ph, bf, af, ai, ah, ef, rev, R.RYes{}, o, rs, hr, eff, h)

def s_index(-T: Type, +ok: Bool, +rs2: List<&2, R.Restore>, +hr2: Maybe<&2, R.HRest>, +eff2: R.Effect, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +top: Maybe<&2, Nat>, +d: Bool, +h: {R.plan.index(ok, rs2, hr2, eff2) == R.PReplay{rs, hr, eff, Some{top}, d} : R.Plan}) -> T:
  match ok:
    case False{}:
      plan_clash(T, R.PRefuse{R.UChangedIndex{}}, R.PReplay{rs, hr, eff, Some{top}, d}, h, {==})
    case True{}:
      plan_clash(T, R.PReplay{rs2, hr2, eff2, None{}, False{}}, R.PReplay{rs, hr, eff, Some{top}, d}, h, {==})

def s_fin(-T: Type, +gate: Maybe<&2, R.UWhy>, +loop: R.ULoop, +idx: Bool, +hr2: Maybe<&2, R.HRest>, +eff2: R.Effect, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +top: Maybe<&2, Nat>, +d: Bool, +h: {R.plan.fin(gate, loop, idx, hr2, eff2) == R.PReplay{rs, hr, eff, Some{top}, d} : R.Plan}) -> T:
  match gate:
    case Some{+w}:
      plan_clash(T, R.PRefuse{w}, R.PReplay{rs, hr, eff, Some{top}, d}, h, {==})
    case None{}:
      match loop:
        case R.LMoved{+n}:
          plan_clash(T, R.PRefuse{R.UChangedRef{n}}, R.PReplay{rs, hr, eff, Some{top}, d}, h, {==})
        case R.LDone{+rs2}:
          s_index(T, Bool.or(R.is_untouched(eff2), idx), rs2, hr2, eff2, rs, hr, eff, top, d, h)

def s_main(-T: Type, +ph: R.HTarget, +bf: List<&2, R.RefV>, +af: List<&2, R.RefV>, +ai: R.Index, +ah: R.HTarget, +ef: R.Effect, +rev: R.Reverse, +rv: R.Rvb, +o: R.Obs, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +top: Maybe<&2, Nat>, +d: Bool, +h: {R.plan.main(R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}, o) == R.PReplay{rs, hr, eff, Some{top}, d} : R.Plan}) -> T:
  +HR = R.head_restore(ph, ah, bf, o)
  s_fin(T, R.head_gates(ph, ah, ef, HR, o), R.refs_loop(bf, af, R.is_some_hr(HR), o), R.id_eq(R.index_id(R.Obs.index(o)), R.index_id(ai)), HR, ef, rs, hr, eff, top, d, h)

def SG(+o: R.Obs, +af: List<&2, R.RefV>) -> Type:
  {R.mnat_eq(R.current_value(1n, o), R.recorded(1n, af)) == True{} : Bool}

def s_disc(+rev: R.Reverse, +ph: R.HTarget, +bf: List<&2, R.RefV>, +af: List<&2, R.RefV>, +ai: R.Index, +ah: R.HTarget, +ef: R.Effect, +rv: R.Rvb, +o: R.Obs, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +top: Maybe<&2, Nat>, +d: Bool, +h: {R.plan.discard(rev, R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}, o) == R.PReplay{rs, hr, eff, Some{top}, d} : R.Plan}) -> SG(o, af):
  match rev:
    case R.VDiscard{}:
      plan_clash(SG(o, af), R.PReplay{[], None{}, R.EUntouched{}, None{}, True{}}, R.PReplay{rs, hr, eff, Some{top}, d}, h, {==})
    case R.VRefs{}:
      s_main(SG(o, af), ph, bf, af, ai, ah, ef, R.VRefs{}, rv, o, rs, hr, eff, top, d, h)
    case R.VStashStore{+x}:
      s_main(SG(o, af), ph, bf, af, ai, ah, ef, R.VStashStore{x}, rv, o, rs, hr, eff, top, d, h)
    case R.VStashKept{+x}:
      s_main(SG(o, af), ph, bf, af, ai, ah, ef, R.VStashKept{x}, rv, o, rs, hr, eff, top, d, h)
    case R.VNever{+w}:
      s_main(SG(o, af), ph, bf, af, ai, ah, ef, R.VNever{w}, rv, o, rs, hr, eff, top, d, h)

def s_phase(+clean: Bool, +rev: R.Reverse, +ph: R.HTarget, +bf: List<&2, R.RefV>, +af: List<&2, R.RefV>, +ai: R.Index, +ah: R.HTarget, +ef: R.Effect, +rv: R.Rvb, +o: R.Obs, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +top: Maybe<&2, Nat>, +d: Bool, +h: {R.plan.phase(clean, rev, R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}, o) == R.PReplay{rs, hr, eff, Some{top}, d} : R.Plan}) -> SG(o, af):
  match clean:
    case False{}:
      plan_clash(SG(o, af), R.PRefuse{R.UBusy{}}, R.PReplay{rs, hr, eff, Some{top}, d}, h, {==})
    case True{}:
      s_disc(rev, ph, bf, af, ai, ah, ef, rv, o, rs, hr, eff, top, d, h)

def s_stash_go(+same: Bool, +now: Maybe<&2, Nat>, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +top: Maybe<&2, Nat>, +d: Bool, +h: {R.plan_stash_store.go(same, now) == R.PReplay{rs, hr, eff, Some{top}, d} : R.Plan}) -> {same == True{} : Bool}:
  match same:
    case False{}:
      plan_clash({False{} == True{} : Bool}, R.PRefuse{R.UChangedRef{1n}}, R.PReplay{rs, hr, eff, Some{top}, d}, h, {==})
    case True{}:
      {==}

def s_rev(+rev: R.Reverse, +ph: R.HTarget, +bf: List<&2, R.RefV>, +af: List<&2, R.RefV>, +ai: R.Index, +ah: R.HTarget, +ef: R.Effect, +rv: R.Rvb, +o: R.Obs, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +top: Maybe<&2, Nat>, +d: Bool, +h: {R.plan.rev(rev, R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}, o) == R.PReplay{rs, hr, eff, Some{top}, d} : R.Plan}) -> SG(o, af):
  match rev:
    case R.VStashStore{+x}:
      s_stash_go(R.mnat_eq(R.current_value(1n, o), R.recorded(1n, af)), R.current_value(1n, o), rs, hr, eff, top, d, h)
    case R.VRefs{}:
      s_phase(R.is_clean(R.Obs.phase(o)), R.VRefs{}, ph, bf, af, ai, ah, ef, rv, o, rs, hr, eff, top, d, h)
    case R.VStashKept{+x}:
      s_phase(R.is_clean(R.Obs.phase(o)), R.VStashKept{x}, ph, bf, af, ai, ah, ef, rv, o, rs, hr, eff, top, d, h)
    case R.VNever{+w}:
      s_phase(R.is_clean(R.Obs.phase(o)), R.VNever{w}, ph, bf, af, ai, ah, ef, rv, o, rs, hr, eff, top, d, h)
    case R.VDiscard{}:
      s_phase(R.is_clean(R.Obs.phase(o)), R.VDiscard{}, ph, bf, af, ai, ah, ef, rv, o, rs, hr, eff, top, d, h)

def s_mm(+m: Maybe<&2, Nat>, +ph: R.HTarget, +bf: List<&2, R.RefV>, +af: List<&2, R.RefV>, +ai: R.Index, +ah: R.HTarget, +ef: R.Effect, +rev: R.Reverse, +rv: R.Rvb, +o: R.Obs, +rs: List<&2, R.Restore>, +hr: Maybe<&2, R.HRest>, +eff: R.Effect, +top: Maybe<&2, Nat>, +d: Bool, +h: {R.plan.mismatch(m, R.UEntry{ph, bf, af, ai, ah, ef, rev, rv}, o) == R.PReplay{rs, hr, eff, Some{top}, d} : R.Plan}) -> SG(o, af):
  match m:
    case Some{+n}:
      plan_clash(SG(o, af), R.PRefuse{R.UChangedRef{n}}, R.PReplay{rs, hr, eff, Some{top}, d}, h, {==})
    case None{}:
      s_rev(rev, ph, bf, af, ai, ah, ef, rv, o, rs, hr, eff, top, d, h)

def Laws.undo_stash_unmoved(ph, bf, af, ai, ah, ef, rev, rv, o, rs, hr, eff, top, d, h):
  match rv:
    case R.RNo{+w}:
      plan_clash(SG(o, af), R.PRefuse{R.UNotUndoable{w}}, R.PReplay{rs, hr, eff, Some{top}, d}, h, {==})
    case R.RYes{}:
      s_mm(R.ref_mismatch(bf, af), ph, bf, af, ai, ah, ef, rev, R.RYes{}, o, rs, hr, eff, top, d, h)
