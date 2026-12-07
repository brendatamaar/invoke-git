# Proofs of ./LAWS.bend (F3, diff area), one def per law with the law's
# name, plus the lemmas they use. Total, proven definitions only.
#
# covers: see ./LAWS.bend
# sync: 49f3492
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

# ================================================================ lines

def eol_eq_refl(+e: R.Eol) -> {R.eol_eq(e, e) == True{} : Bool}:
  match e:
    case R.Lf{}:
      {==}
    case R.CrLf{}:
      {==}
    case R.NoEol{}:
      {==}

def line_eq_refl(+l: R.Line) -> {R.line_eq(l, l) == True{} : Bool}:
  match l:
    case R.Line{+t, +e}:
      +a = Equal.sym(Bool, Nat.is_eq(t, t), True{}, nat_eq_refl(t))
      %a : {Bool.and(_, R.eol_eq(e, e)) == True{} : Bool}
      eol_eq_refl(e)

def lines_eq_refl(+xs: List<&2, R.Line>) -> {R.lines_eq(xs, xs) == True{} : Bool}:
  match xs:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      +a = Equal.sym(Bool, R.line_eq(h, h), True{}, line_eq_refl(h))
      %a : {Bool.and(_, R.lines_eq(t, t)) == True{} : Bool}
      lines_eq_refl(t)

def eol_eq_true(+a: R.Eol, +b: R.Eol, +h: {R.eol_eq(a, b) == True{} : Bool}) -> {a == b : R.Eol}:
  match a b:
    case R.Lf{} R.Lf{}:
      {==}
    case R.CrLf{} R.CrLf{}:
      {==}
    case R.NoEol{} R.NoEol{}:
      {==}
    case R.Lf{} R.CrLf{}:
      absurd({R.Lf{} == R.CrLf{} : R.Eol}, false_ne_true(h))
    case R.Lf{} R.NoEol{}:
      absurd({R.Lf{} == R.NoEol{} : R.Eol}, false_ne_true(h))
    case R.CrLf{} R.Lf{}:
      absurd({R.CrLf{} == R.Lf{} : R.Eol}, false_ne_true(h))
    case R.CrLf{} R.NoEol{}:
      absurd({R.CrLf{} == R.NoEol{} : R.Eol}, false_ne_true(h))
    case R.NoEol{} R.Lf{}:
      absurd({R.NoEol{} == R.Lf{} : R.Eol}, false_ne_true(h))
    case R.NoEol{} R.CrLf{}:
      absurd({R.NoEol{} == R.CrLf{} : R.Eol}, false_ne_true(h))

def line_eq_true(+a: R.Line, +b: R.Line, +h: {R.line_eq(a, b) == True{} : Bool}) -> {a == b : R.Line}:
  match a b:
    case R.Line{+t1, +e1} R.Line{+t2, +e2}:
      +et = nat_eq_true(t1, t2, and_l(Nat.is_eq(t1, t2), R.eol_eq(e1, e2), h))
      +ee = eol_eq_true(e1, e2, and_r(Nat.is_eq(t1, t2), R.eol_eq(e1, e2), h))
      %et : {R.Line{t1, e1} == R.Line{_, e2} : R.Line}
      %ee : {R.Line{t1, e1} == R.Line{t1, _} : R.Line}
      {==}

def lines_eq_true(+xs: List<&2, R.Line>, +ys: List<&2, R.Line>, +h: {R.lines_eq(xs, ys) == True{} : Bool}) -> {xs == ys : List<&2, R.Line>}:
  match xs ys:
    case Nil{} Nil{}:
      {==}
    case Nil{} Con{+y, +yt}:
      absurd({[] == y <> yt : List<&2, R.Line>}, false_ne_true(h))
    case Con{+x, +xt} Nil{}:
      absurd({x <> xt == [] : List<&2, R.Line>}, false_ne_true(h))
    case Con{+x, +xt} Con{+y, +yt}:
      +e1 = line_eq_true(x, y, and_l(R.line_eq(x, y), R.lines_eq(xt, yt), h))
      +e2 = lines_eq_true(xt, yt, and_r(R.line_eq(x, y), R.lines_eq(xt, yt), h))
      %e1 : {x <> xt == _ <> yt : List<&2, R.Line>}
      %e2 : {x <> xt == x <> _ : List<&2, R.Line>}
      {==}

# ================================================================ law 2

def Laws.law2_ref_diff_of_same_text_is_empty(a, ctx, max_work):
  +e = Equal.sym(Bool, R.lines_eq(a, a), True{}, lines_eq_refl(a))
  %e : {R.ref_diff.eq(_, a, a, ctx, max_work) == R.Diff{R.NoNote{}, 0n, 0n, []} : R.Diff}
  {==}

def maybe_nat_eq_true(+a: Maybe<&2, Nat>, +b: Maybe<&2, Nat>, +h: {R.maybe_nat_eq(a, b) == True{} : Bool}) -> {a == b : Maybe<&2, Nat>}:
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

def kind_eq_true(+a: R.LKind, +b: R.LKind, +h: {R.kind_eq(a, b) == True{} : Bool}) -> {a == b : R.LKind}:
  match a b:
    case R.Ctx{} R.Ctx{}:
      {==}
    case R.Add{} R.Add{}:
      {==}
    case R.Rem{} R.Rem{}:
      {==}
    case R.Ctx{} R.Add{}:
      absurd({R.Ctx{} == R.Add{} : R.LKind}, false_ne_true(h))
    case R.Ctx{} R.Rem{}:
      absurd({R.Ctx{} == R.Rem{} : R.LKind}, false_ne_true(h))
    case R.Add{} R.Ctx{}:
      absurd({R.Add{} == R.Ctx{} : R.LKind}, false_ne_true(h))
    case R.Add{} R.Rem{}:
      absurd({R.Add{} == R.Rem{} : R.LKind}, false_ne_true(h))
    case R.Rem{} R.Ctx{}:
      absurd({R.Rem{} == R.Ctx{} : R.LKind}, false_ne_true(h))
    case R.Rem{} R.Add{}:
      absurd({R.Rem{} == R.Add{} : R.LKind}, false_ne_true(h))

def note_eq_true(+a: R.Note, +b: R.Note, +h: {R.note_eq(a, b) == True{} : Bool}) -> {a == b : R.Note}:
  match a b:
    case R.NoNote{} R.NoNote{}:
      {==}
    case R.TooExpensive{} R.TooExpensive{}:
      {==}
    case R.InputTooLarge{} R.InputTooLarge{}:
      {==}
    case R.NoNote{} R.TooExpensive{}:
      absurd({R.NoNote{} == R.TooExpensive{} : R.Note}, false_ne_true(h))
    case R.NoNote{} R.InputTooLarge{}:
      absurd({R.NoNote{} == R.InputTooLarge{} : R.Note}, false_ne_true(h))
    case R.TooExpensive{} R.NoNote{}:
      absurd({R.TooExpensive{} == R.NoNote{} : R.Note}, false_ne_true(h))
    case R.TooExpensive{} R.InputTooLarge{}:
      absurd({R.TooExpensive{} == R.InputTooLarge{} : R.Note}, false_ne_true(h))
    case R.InputTooLarge{} R.NoNote{}:
      absurd({R.InputTooLarge{} == R.NoNote{} : R.Note}, false_ne_true(h))
    case R.InputTooLarge{} R.TooExpensive{}:
      absurd({R.InputTooLarge{} == R.TooExpensive{} : R.Note}, false_ne_true(h))

def dlines_eq_true(+xs: List<&2, R.DLine>, +ys: List<&2, R.DLine>, +h: {R.dlines_eq(xs, ys) == True{} : Bool}) -> {xs == ys : List<&2, R.DLine>}:
  match xs ys:
    case Nil{} Nil{}:
      {==}
    case Nil{} Con{+y, +yt}:
      absurd({[] == y <> yt : List<&2, R.DLine>}, false_ne_true(h))
    case Con{+x, +xt} Nil{}:
      absurd({x <> xt == [] : List<&2, R.DLine>}, false_ne_true(h))
    case Con{R.DLine{+k1, +o1, +n1, +l1}, +xt} Con{R.DLine{+k2, +o2, +n2, +l2}, +yt}:
      +b5 = R.dlines_eq(xt, yt)
      +b4 = Bool.and(R.line_eq(l1, l2), b5)
      +b3 = Bool.and(R.maybe_nat_eq(n1, n2), b4)
      +b2 = Bool.and(R.maybe_nat_eq(o1, o2), b3)
      +h2 = and_r(R.kind_eq(k1, k2), b2, h)
      +h3 = and_r(R.maybe_nat_eq(o1, o2), b3, h2)
      +h4 = and_r(R.maybe_nat_eq(n1, n2), b4, h3)
      +ek = kind_eq_true(k1, k2, and_l(R.kind_eq(k1, k2), b2, h))
      +eo = maybe_nat_eq_true(o1, o2, and_l(R.maybe_nat_eq(o1, o2), b3, h2))
      +en = maybe_nat_eq_true(n1, n2, and_l(R.maybe_nat_eq(n1, n2), b4, h3))
      +el = line_eq_true(l1, l2, and_l(R.line_eq(l1, l2), b5, h4))
      +et = dlines_eq_true(xt, yt, and_r(R.line_eq(l1, l2), b5, h4))
      %ek : {R.DLine{k1, o1, n1, l1} <> xt == R.DLine{_, o2, n2, l2} <> yt : List<&2, R.DLine>}
      %eo : {R.DLine{k1, o1, n1, l1} <> xt == R.DLine{k1, _, n2, l2} <> yt : List<&2, R.DLine>}
      %en : {R.DLine{k1, o1, n1, l1} <> xt == R.DLine{k1, o1, _, l2} <> yt : List<&2, R.DLine>}
      %el : {R.DLine{k1, o1, n1, l1} <> xt == R.DLine{k1, o1, n1, _} <> yt : List<&2, R.DLine>}
      %et : {R.DLine{k1, o1, n1, l1} <> xt == R.DLine{k1, o1, n1, l1} <> _ : List<&2, R.DLine>}
      {==}

def hunks_eq_true(+xs: List<&2, R.Hunk>, +ys: List<&2, R.Hunk>, +h: {R.hunks_eq(xs, ys) == True{} : Bool}) -> {xs == ys : List<&2, R.Hunk>}:
  match xs ys:
    case Nil{} Nil{}:
      {==}
    case Nil{} Con{+y, +yt}:
      absurd({[] == y <> yt : List<&2, R.Hunk>}, false_ne_true(h))
    case Con{+x, +xt} Nil{}:
      absurd({x <> xt == [] : List<&2, R.Hunk>}, false_ne_true(h))
    case Con{R.Hunk{+a1, +b1, +c1, +d1, +l1}, +xt} Con{R.Hunk{+a2, +b2, +c2, +d2, +l2}, +yt}:
      +q6 = R.hunks_eq(xt, yt)
      +q5 = Bool.and(R.dlines_eq(l1, l2), q6)
      +q4 = Bool.and(Nat.is_eq(d1, d2), q5)
      +q3 = Bool.and(Nat.is_eq(c1, c2), q4)
      +q2 = Bool.and(Nat.is_eq(b1, b2), q3)
      +h2 = and_r(Nat.is_eq(a1, a2), q2, h)
      +h3 = and_r(Nat.is_eq(b1, b2), q3, h2)
      +h4 = and_r(Nat.is_eq(c1, c2), q4, h3)
      +h5 = and_r(Nat.is_eq(d1, d2), q5, h4)
      +ea = nat_eq_true(a1, a2, and_l(Nat.is_eq(a1, a2), q2, h))
      +eb = nat_eq_true(b1, b2, and_l(Nat.is_eq(b1, b2), q3, h2))
      +ec = nat_eq_true(c1, c2, and_l(Nat.is_eq(c1, c2), q4, h3))
      +ed = nat_eq_true(d1, d2, and_l(Nat.is_eq(d1, d2), q5, h4))
      +el = dlines_eq_true(l1, l2, and_l(R.dlines_eq(l1, l2), q6, h5))
      +et = hunks_eq_true(xt, yt, and_r(R.dlines_eq(l1, l2), q6, h5))
      %ea : {R.Hunk{a1, b1, c1, d1, l1} <> xt == R.Hunk{_, b2, c2, d2, l2} <> yt : List<&2, R.Hunk>}
      %eb : {R.Hunk{a1, b1, c1, d1, l1} <> xt == R.Hunk{a1, _, c2, d2, l2} <> yt : List<&2, R.Hunk>}
      %ec : {R.Hunk{a1, b1, c1, d1, l1} <> xt == R.Hunk{a1, b1, _, d2, l2} <> yt : List<&2, R.Hunk>}
      %ed : {R.Hunk{a1, b1, c1, d1, l1} <> xt == R.Hunk{a1, b1, c1, _, l2} <> yt : List<&2, R.Hunk>}
      %el : {R.Hunk{a1, b1, c1, d1, l1} <> xt == R.Hunk{a1, b1, c1, d1, _} <> yt : List<&2, R.Hunk>}
      %et : {R.Hunk{a1, b1, c1, d1, l1} <> xt == R.Hunk{a1, b1, c1, d1, l1} <> _ : List<&2, R.Hunk>}
      {==}

def Laws.law2_diff_eq_is_equality(x, y, h):
  match x y:
    case R.Diff{+n1, +a1, +r1, +h1} R.Diff{+n2, +a2, +r2, +h2}:
      +q4 = R.hunks_eq(h1, h2)
      +q3 = Bool.and(Nat.is_eq(r1, r2), q4)
      +q2 = Bool.and(Nat.is_eq(a1, a2), q3)
      +k2 = and_r(R.note_eq(n1, n2), q2, h)
      +k3 = and_r(Nat.is_eq(a1, a2), q3, k2)
      +en = note_eq_true(n1, n2, and_l(R.note_eq(n1, n2), q2, h))
      +ea = nat_eq_true(a1, a2, and_l(Nat.is_eq(a1, a2), q3, k2))
      +er = nat_eq_true(r1, r2, and_l(Nat.is_eq(r1, r2), q4, k3))
      +eh = hunks_eq_true(h1, h2, and_r(Nat.is_eq(r1, r2), q4, k3))
      %en : {R.Diff{n1, a1, r1, h1} == R.Diff{_, a2, r2, h2} : R.Diff}
      %ea : {R.Diff{n1, a1, r1, h1} == R.Diff{n1, _, r2, h2} : R.Diff}
      %er : {R.Diff{n1, a1, r1, h1} == R.Diff{n1, a1, _, h2} : R.Diff}
      %eh : {R.Diff{n1, a1, r1, h1} == R.Diff{n1, a1, r1, _} : R.Diff}
      {==}

# ================================================================ results and lists

type Both<-P: Data, -Q: Data> is Data:
  Both{p: P, q: Q}

def fst(-P: Data, -Q: Data, x: Both<P, Q>) -> P:
  match x:
    case Both{a, _}:
      a

def snd(-P: Data, -Q: Data, x: Both<P, Q>) -> Q:
  match x:
    case Both{_, b}:
      b

def rdisc(-E: Data, -A: Data, r: Result<&2, &2, E, A>) -> Type:
  match r:
    case Fail{_}:
      Unit
    case Done{_}:
      Empty

def fail_ne_done(-E: Data, -A: Data, +e: E, +x: A, +h: {Fail{e} == Done{x} : Result<&2, &2, E, A>}) -> Empty:
  %h : rdisc(E, A, _)
  Unit{}

def rval(-E: Data, -A: Data, r: Result<&2, &2, E, A>, +d: A) -> A:
  match r:
    case Fail{_}:
      d
    case Done{v}:
      v

def done_inj(-E: Data, -A: Data, +x: A, +y: A, +h: {Done{x} == Done{y} : Result<&2, &2, E, A>}) -> {x == y : A}:
  Equal.cong(Result<&2, &2, E, A>, A, r => rval(E, A, r, x), Done{x}, Done{y}, h)

def mdisc(-A: Data, m: Maybe<&2, A>) -> Type:
  match m:
    case None{}:
      Unit
    case Some{_}:
      Empty

def none_ne_some(-A: Data, +x: A, +h: {None{} == Some{x} : Maybe<&2, A>}) -> Empty:
  %h : mdisc(A, _)
  Unit{}

def mval(-A: Data, m: Maybe<&2, A>, +d: A) -> A:
  match m:
    case None{}:
      d
    case Some{v}:
      v

def some_inj(-A: Data, +x: A, +y: A, +h: {Some{x} == Some{y} : Maybe<&2, A>}) -> {x == y : A}:
  Equal.cong(Maybe<&2, A>, A, m => mval(A, m, x), Some{x}, Some{y}, h)

def ldisc(-A: Data, xs: List<&2, A>) -> Type:
  match xs:
    case Nil{}:
      Empty
    case Con{_, _}:
      Unit

def cons_ne_nil(-A: Data, +x: A, +t: List<&2, A>, +h: {x <> t == [] : List<&2, A>}) -> Empty:
  %h : ldisc(A, _)
  Unit{}

def lhead(-A: Data, xs: List<&2, A>, +d: A) -> A:
  match xs:
    case Nil{}:
      d
    case Con{h, _}:
      h

def cons_inj_h(-A: Data, +x: A, +t: List<&2, A>, +y: A, +u: List<&2, A>, +h: {x <> t == y <> u : List<&2, A>}) -> {x == y : A}:
  Equal.cong(List<&2, A>, A, l => lhead(A, l, x), x <> t, y <> u, h)

def cons_inj_t(-A: Data, +x: A, +t: List<&2, A>, +y: A, +u: List<&2, A>, +h: {x <> t == y <> u : List<&2, A>}) -> {t == u : List<&2, A>}:
  Equal.cong(List<&2, A>, List<&2, A>, l => List.tail(&2, A, l), x <> t, y <> u, h)

def append_nil(-A: Data, +xs: List<&2, A>) -> {List.append(&2, A, xs, []) == xs : List<&2, A>}:
  match xs:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      +ih = append_nil(A, t)
      %ih : {h <> List.append(&2, A, t, []) == h <> _ : List<&2, A>}
      {==}

def drop_zero(-A: Data, +xs: List<&2, A>) -> {List.drop(&2, A, xs, 0n) == xs : List<&2, A>}:
  match xs:
    case Nil{}:
      {==}
    case Con{_, _}:
      {==}

def take_zero(-A: Data, +xs: List<&2, A>) -> {List.take(&2, A, xs, 0n) == [] : List<&2, A>}:
  match xs:
    case Nil{}:
      {==}
    case Con{_, _}:
      {==}

def add_zero_r(+n: Nat) -> {Nat.add(n, 0n) == n : Nat}:
  match n:
    case 0n:
      {==}
    case 1n+p:
      +ih = add_zero_r(p)
      %ih : {1n+Nat.add(p, 0n) == 1n+_ : Nat}
      {==}

def add_succ_r(+n: Nat, +m: Nat) -> {Nat.add(n, 1n+m) == 1n+Nat.add(n, m) : Nat}:
  match n:
    case 0n:
      {==}
    case 1n+p:
      +ih = add_succ_r(p, m)
      %ih : {1n+Nat.add(p, 1n+m) == 1n+_ : Nat}
      {==}

def sub_add(+f: Nat, +c: Nat, +h: {Nat.is_lt(f, c) == False{} : Bool}) -> {Nat.add(Nat.sub(f, c), c) == f : Nat}:
  match f c:
    case 0n 0n:
      {==}
    case 0n 1n+q:
      absurd({1n+q == 0n : Nat}, true_ne_false(h))
    case 1n+p 0n:
      add_zero_r(1n+p)
    case 1n+p 1n+q:
      +ih = sub_add(p, q, h)
      +e = Equal.sym(Nat, Nat.add(Nat.sub(p, q), 1n+q), 1n+Nat.add(Nat.sub(p, q), q), add_succ_r(Nat.sub(p, q), q))
      %e : {_ == 1n+p : Nat}
      %ih : {1n+Nat.add(Nat.sub(p, q), q) == 1n+_ : Nat}
      {==}

def drop_drop(-A: Data, +xs: List<&2, A>, +c: Nat, +n: Nat) -> {List.drop(&2, A, List.drop(&2, A, xs, c), n) == List.drop(&2, A, xs, Nat.add(n, c)) : List<&2, A>}:
  match xs:
    case Nil{}:
      {==}
    case Con{+x, +t}:
      match c:
        case 0n:
          +e = Equal.sym(Nat, Nat.add(n, 0n), n, add_zero_r(n))
          %e : {List.drop(&2, A, x <> t, n) == List.drop(&2, A, x <> t, _) : List<&2, A>}
          {==}
        case 1n+p:
          +e = Equal.sym(Nat, Nat.add(n, 1n+p), 1n+Nat.add(n, p), add_succ_r(n, p))
          %e : {List.drop(&2, A, List.drop(&2, A, t, p), n) == List.drop(&2, A, x <> t, _) : List<&2, A>}
          drop_drop(A, t, p, n)

def nth_drop(+a: List<&2, R.Line>, +c: Nat, +hd: R.Line, +tl: List<&2, R.Line>, +h: {hd <> tl == List.drop(&2, R.Line, a, c) : List<&2, R.Line>}) -> Both<{List.drop(&2, R.Line, a, 1n+c) == tl : List<&2, R.Line>}, {Laws.nth(a, c) == Some{hd} : Maybe<&2, R.Line>}>:
  match a:
    case Nil{}:
      absurd(Both<{List.drop(&2, R.Line, [], 1n+c) == tl : List<&2, R.Line>}, {Laws.nth([], c) == Some{hd} : Maybe<&2, R.Line>}>, cons_ne_nil(R.Line, hd, tl, h))
    case Con{+x, +t}:
      match c:
        case 0n:
          +et = cons_inj_t(R.Line, hd, tl, x, t, h)
          +eh = cons_inj_h(R.Line, hd, tl, x, t, h)
          +d0 = Equal.trans(List<&2, R.Line>, List.drop(&2, R.Line, t, 0n), t, tl, drop_zero(R.Line, t), Equal.sym(List<&2, R.Line>, tl, t, et))
          +n0 = Equal.cong(R.Line, Maybe<&2, R.Line>, z => Some{z}, x, hd, Equal.sym(R.Line, hd, x, eh))
          Both{d0, n0}
        case 1n+p:
          nth_drop(t, p, hd, tl, h)

def ll_fst(x: R.LL) -> List<&2, R.Line>:
  match x:
    case R.LL{f, _}:
      f

def ll_snd(x: R.LL) -> List<&2, R.Line>:
  match x:
    case R.LL{_, s}:
      s

def split_cons_inv(+x: R.Line, +m: Maybe<&2, R.LL>, +g: List<&2, R.Line>, +rr: List<&2, R.Line>, +h: {R.split.cons(x, m) == Some{R.LL{g, rr}} : Maybe<&2, R.LL>}) -> Both<{m == Some{R.LL{List.tail(&2, R.Line, g), rr}} : Maybe<&2, R.LL>}, {g == x <> List.tail(&2, R.Line, g) : List<&2, R.Line>}>:
  match m:
    case None{}:
      absurd(Both<{None{} == Some{R.LL{List.tail(&2, R.Line, g), rr}} : Maybe<&2, R.LL>}, {g == x <> List.tail(&2, R.Line, g) : List<&2, R.Line>}>, none_ne_some(R.LL, R.LL{g, rr}, h))
    case Some{R.LL{+g1, +r1}}:
      +e = some_inj(R.LL, R.LL{x <> g1, r1}, R.LL{g, rr}, h)
      +eg = Equal.cong(R.LL, List<&2, R.Line>, z => ll_fst(z), R.LL{x <> g1, r1}, R.LL{g, rr}, e)
      +er = Equal.cong(R.LL, List<&2, R.Line>, z => ll_snd(z), R.LL{x <> g1, r1}, R.LL{g, rr}, e)
      %eg : Both<{Some{R.LL{g1, r1}} == Some{R.LL{List.tail(&2, R.Line, _), rr}} : Maybe<&2, R.LL>}, {_ == x <> List.tail(&2, R.Line, _) : List<&2, R.Line>}>
      %er : Both<{Some{R.LL{g1, r1}} == Some{R.LL{g1, _}} : Maybe<&2, R.LL>}, {x <> g1 == x <> g1 : List<&2, R.Line>}>
      Both{{==}, {==}}

def split_sound(+n: Nat, +xs: List<&2, R.Line>, +g: List<&2, R.Line>, +rr: List<&2, R.Line>, +h: {R.split(n, xs) == Some{R.LL{g, rr}} : Maybe<&2, R.LL>}) -> Both<{g == List.take(&2, R.Line, xs, n) : List<&2, R.Line>}, {rr == List.drop(&2, R.Line, xs, n) : List<&2, R.Line>}>:
  match n:
    case 0n:
      +e = some_inj(R.LL, R.LL{[], xs}, R.LL{g, rr}, h)
      +eg = Equal.cong(R.LL, List<&2, R.Line>, z => ll_fst(z), R.LL{[], xs}, R.LL{g, rr}, e)
      +er = Equal.cong(R.LL, List<&2, R.Line>, z => ll_snd(z), R.LL{[], xs}, R.LL{g, rr}, e)
      +g0 = Equal.trans(List<&2, R.Line>, g, [], List.take(&2, R.Line, xs, 0n), Equal.sym(List<&2, R.Line>, [], g, eg), Equal.sym(List<&2, R.Line>, List.take(&2, R.Line, xs, 0n), [], take_zero(R.Line, xs)))
      +r0 = Equal.trans(List<&2, R.Line>, rr, xs, List.drop(&2, R.Line, xs, 0n), Equal.sym(List<&2, R.Line>, xs, rr, er), Equal.sym(List<&2, R.Line>, List.drop(&2, R.Line, xs, 0n), xs, drop_zero(R.Line, xs)))
      Both{g0, r0}
    case 1n+p:
      match xs:
        case Nil{}:
          absurd(Both<{g == List.take(&2, R.Line, [], 1n+p) : List<&2, R.Line>}, {rr == List.drop(&2, R.Line, [], 1n+p) : List<&2, R.Line>}>, none_ne_some(R.LL, R.LL{g, rr}, h))
        case Con{+x, +t}:
          -T1 = {R.split(p, t) == Some{R.LL{List.tail(&2, R.Line, g), rr}} : Maybe<&2, R.LL>}
          -T2 = {g == x <> List.tail(&2, R.Line, g) : List<&2, R.Line>}
          -U1 = {List.tail(&2, R.Line, g) == List.take(&2, R.Line, t, p) : List<&2, R.Line>}
          -U2 = {rr == List.drop(&2, R.Line, t, p) : List<&2, R.Line>}
          +e = split_cons_inv(x, R.split(p, t), g, rr, h)
          +i = split_sound(p, t, List.tail(&2, R.Line, g), rr, fst(T1, T2, e))
          +i1 = fst(U1, U2, i)
          +e2 = snd(T1, T2, e)
          %i1 : Both<{g == x <> _ : List<&2, R.Line>}, {rr == List.drop(&2, R.Line, t, p) : List<&2, R.Line>}>
          Both{e2, snd(U1, U2, i)}

# ================================================================ apply inversion

def keep_out(keep: Bool, +o: List<&2, R.Line>, +l: R.Line) -> List<&2, R.Line>:
  match keep:
    case True{}:
      List.append(&2, R.Line, o, [l])
    case False{}:
      o

def lines_go_fail(ls: List<&2, R.DLine>, +e: R.AErr) -> {R.lines_go(ls, Fail{e}) == Fail{e} : Result<&2, &2, R.AErr, R.LSt>}:
  match ls:
    case Nil{}:
      {==}
    case Con{_, t}:
      lines_go_fail(t, e)

def apply_go_fail(hs: List<&2, R.Hunk>, +e: R.AErr) -> {R.apply_go(hs, Fail{e}) == Fail{e} : Result<&2, &2, R.AErr, R.ASt>}:
  match hs:
    case Nil{}:
      {==}
    case Con{_, t}:
      apply_go_fail(t, e)

def lst0() -> R.LSt:
  R.LSt{[], [], 0n, 0n}

def ast0() -> R.ASt:
  R.ASt{[], [], 0n}

def done_of_lines(+t: List<&2, R.DLine>, +x: Result<&2, &2, R.AErr, R.LSt>, +s: R.LSt, +h: {R.lines_go(t, x) == Done{s} : Result<&2, &2, R.AErr, R.LSt>}) -> {x == Done{rval(R.AErr, R.LSt, x, lst0)} : Result<&2, &2, R.AErr, R.LSt>}:
  match x:
    case Fail{+e}:
      +f = Equal.trans(Result<&2, &2, R.AErr, R.LSt>, Fail{e}, R.lines_go(t, Fail{e}), Done{s}, Equal.sym(Result<&2, &2, R.AErr, R.LSt>, R.lines_go(t, Fail{e}), Fail{e}, lines_go_fail(t, e)), h)
      absurd({Fail{e} == Done{lst0} : Result<&2, &2, R.AErr, R.LSt>}, fail_ne_done(R.AErr, R.LSt, e, s, f))
    case Done{_}:
      {==}

def done_of_apply(+t: List<&2, R.Hunk>, +x: Result<&2, &2, R.AErr, R.ASt>, +b: List<&2, R.Line>, +h: {R.apply_finish(R.apply_go(t, x)) == Done{b} : Result<&2, &2, R.AErr, List<&2, R.Line>>}) -> {x == Done{rval(R.AErr, R.ASt, x, ast0)} : Result<&2, &2, R.AErr, R.ASt>}:
  match x:
    case Fail{+e}:
      +c = Equal.cong(Result<&2, &2, R.AErr, R.ASt>, Result<&2, &2, R.AErr, List<&2, R.Line>>, z => R.apply_finish(z), R.apply_go(t, Fail{e}), Fail{e}, apply_go_fail(t, e))
      +f = Equal.trans(Result<&2, &2, R.AErr, List<&2, R.Line>>, Fail{e}, R.apply_finish(R.apply_go(t, Fail{e})), Done{b}, Equal.sym(Result<&2, &2, R.AErr, List<&2, R.Line>>, R.apply_finish(R.apply_go(t, Fail{e})), Fail{e}, c), h)
      absurd({Fail{e} == Done{ast0} : Result<&2, &2, R.AErr, R.ASt>}, fail_ne_done(R.AErr, List<&2, R.Line>, e, b, f))
    case Done{_}:
      {==}

def inv_eq(b: Bool, keep: Bool, +hd: R.Line, +l: R.Line, +o: List<&2, R.Line>, +tl: List<&2, R.Line>, +c: Nat, +k: Nat, +y: R.LSt, +hb: {R.line_eq(hd, l) == b : Bool}, +hx: {R.old_eq(b, keep, hd, o, tl, c, k) == Done{y} : Result<&2, &2, R.AErr, R.LSt>}) -> Both<{R.line_eq(hd, l) == True{} : Bool}, {y == R.LSt{keep_out(keep, o, l), tl, 1n+c, 1n+k} : R.LSt}>:
  match b:
    case False{}:
      absurd(Both<{R.line_eq(hd, l) == True{} : Bool}, {y == R.LSt{keep_out(keep, o, l), tl, 1n+c, 1n+k} : R.LSt}>, fail_ne_done(R.AErr, R.LSt, R.Mismatch{}, y, hx))
    case True{}:
      match keep:
        case True{}:
          +e = line_eq_true(hd, l, hb)
          +d = Equal.sym(R.LSt, R.LSt{List.append(&2, R.Line, o, [hd]), tl, 1n+c, 1n+k}, y, done_inj(R.AErr, R.LSt, R.LSt{List.append(&2, R.Line, o, [hd]), tl, 1n+c, 1n+k}, y, hx))
          %e : Both<{R.line_eq(hd, l) == True{} : Bool}, {y == R.LSt{List.append(&2, R.Line, o, [_]), tl, 1n+c, 1n+k} : R.LSt}>
          Both{hb, d}
        case False{}:
          +d = Equal.sym(R.LSt, R.LSt{o, tl, 1n+c, 1n+k}, y, done_inj(R.AErr, R.LSt, R.LSt{o, tl, 1n+c, 1n+k}, y, hx))
          Both{hb, d}

def inv_no(b: Bool, keep: Bool, +x: Nat, +l: R.Line, +o: List<&2, R.Line>, r: List<&2, R.Line>, +c: Nat, +k: Nat, +a: List<&2, R.Line>, +y: R.LSt, +hb: {Nat.is_eq(x, 1n+c) == b : Bool}, +hr: {r == List.drop(&2, R.Line, a, c) : List<&2, R.Line>}, +hx: {R.old_no_ok(b, keep, l, o, r, c, k) == Done{y} : Result<&2, &2, R.AErr, R.LSt>}) -> Both<{Laws.old_at(Some{x}, l, a) == True{} : Bool}, {y == R.LSt{keep_out(keep, o, l), List.drop(&2, R.Line, a, 1n+c), 1n+c, 1n+k} : R.LSt}>:
  match b:
    case False{}:
      absurd(Both<{Laws.old_at(Some{x}, l, a) == True{} : Bool}, {y == R.LSt{keep_out(keep, o, l), List.drop(&2, R.Line, a, 1n+c), 1n+c, 1n+k} : R.LSt}>, fail_ne_done(R.AErr, R.LSt, R.Mismatch{}, y, hx))
    case True{}:
      match r:
        case Nil{}:
          absurd(Both<{Laws.old_at(Some{x}, l, a) == True{} : Bool}, {y == R.LSt{keep_out(keep, o, l), List.drop(&2, R.Line, a, 1n+c), 1n+c, 1n+k} : R.LSt}>, fail_ne_done(R.AErr, R.LSt, R.Mismatch{}, y, hx))
        case Con{+hd, +tl}:
          -D1 = {List.drop(&2, R.Line, a, 1n+c) == tl : List<&2, R.Line>}
          -D2 = {Laws.nth(a, c) == Some{hd} : Maybe<&2, R.Line>}
          -E1 = {R.line_eq(hd, l) == True{} : Bool}
          -E2 = {y == R.LSt{keep_out(keep, o, l), tl, 1n+c, 1n+k} : R.LSt}
          +dr = nth_drop(a, c, hd, tl, hr)
          +iv = inv_eq(R.line_eq(hd, l), keep, hd, l, o, tl, c, k, y, {==}, hx)
          +ex = Equal.sym(Nat, x, 1n+c, nat_eq_true(x, 1n+c, hb))
          +d1 = Equal.sym(List<&2, R.Line>, List.drop(&2, R.Line, a, 1n+c), tl, fst(D1, D2, dr))
          +d2 = Equal.sym(Maybe<&2, R.Line>, Laws.nth(a, c), Some{hd}, snd(D1, D2, dr))
          %ex : Both<{Laws.old_at(Some{_}, l, a) == True{} : Bool}, {y == R.LSt{keep_out(keep, o, l), List.drop(&2, R.Line, a, 1n+c), 1n+c, 1n+k} : R.LSt}>
          %d2 : Both<{Laws.at_is(_, l) == True{} : Bool}, {y == R.LSt{keep_out(keep, o, l), List.drop(&2, R.Line, a, 1n+c), 1n+c, 1n+k} : R.LSt}>
          %d1 : Both<{R.line_eq(hd, l) == True{} : Bool}, {y == R.LSt{keep_out(keep, o, l), _, 1n+c, 1n+k} : R.LSt}>
          iv

def inv_old(keep: Bool, ono: Maybe<&2, Nat>, +l: R.Line, +o: List<&2, R.Line>, +r: List<&2, R.Line>, +c: Nat, +k: Nat, +a: List<&2, R.Line>, +y: R.LSt, +hr: {r == List.drop(&2, R.Line, a, c) : List<&2, R.Line>}, +hx: {R.old_line(keep, ono, l, o, r, c, k) == Done{y} : Result<&2, &2, R.AErr, R.LSt>}) -> Both<{Laws.old_at(ono, l, a) == True{} : Bool}, {y == R.LSt{keep_out(keep, o, l), List.drop(&2, R.Line, a, 1n+c), 1n+c, 1n+k} : R.LSt}>:
  match ono:
    case None{}:
      absurd(Both<{Laws.old_at(None{}, l, a) == True{} : Bool}, {y == R.LSt{keep_out(keep, o, l), List.drop(&2, R.Line, a, 1n+c), 1n+c, 1n+k} : R.LSt}>, fail_ne_done(R.AErr, R.LSt, R.BadHeader{}, y, hx))
    case Some{+x}:
      inv_no(Nat.is_eq(x, 1n+c), keep, x, l, o, r, c, k, a, y, {==}, hr, hx)

# The line walk of one hunk: what it checked and where it ends.
def lines_sound(ls: List<&2, R.DLine>, +a: List<&2, R.Line>, +o: List<&2, R.Line>, +r: List<&2, R.Line>, +c: Nat, +k: Nat, +s: R.LSt, +hr: {r == List.drop(&2, R.Line, a, c) : List<&2, R.Line>}, +h: {R.lines_go(ls, Done{R.LSt{o, r, c, k}}) == Done{s} : Result<&2, &2, R.AErr, R.LSt>}) -> Both<{Laws.olds_lines(ls, a) == True{} : Bool}, {s == R.LSt{List.append(&2, R.Line, o, Laws.new_side(ls)), List.drop(&2, R.Line, a, Nat.add(R.count_old(ls), c)), Nat.add(R.count_old(ls), c), Nat.add(R.count_old(ls), k)} : R.LSt}>:
  match ls:
    case Nil{}:
      +e = done_inj(R.AErr, R.LSt, R.LSt{o, r, c, k}, s, h)
      +san = Equal.sym(List<&2, R.Line>, List.append(&2, R.Line, o, []), o, append_nil(R.Line, o))
      %san : Both<{True{} == True{} : Bool}, {s == R.LSt{_, List.drop(&2, R.Line, a, c), c, k} : R.LSt}>
      %hr : Both<{True{} == True{} : Bool}, {s == R.LSt{o, _, c, k} : R.LSt}>
      Both{{==}, Equal.sym(R.LSt, R.LSt{o, r, c, k}, s, e)}
    case Con{R.DLine{kd, +ono, _, +l}, +t}:
      match kd:
        case R.Add{}:
          -NS = Laws.new_side(t)
          -CN = R.count_old(t)
          -P1 = {Laws.olds_lines(t, a) == True{} : Bool}
          -P2 = {s == R.LSt{List.append(&2, R.Line, List.append(&2, R.Line, o, [l]), NS), List.drop(&2, R.Line, a, Nat.add(CN, c)), Nat.add(CN, c), Nat.add(CN, k)} : R.LSt}
          +pr = lines_sound(t, a, List.append(&2, R.Line, o, [l]), r, c, k, s, hr, h)
          +as = append_assoc(R.Line, o, [l], Laws.new_side(t))
          %as : Both<{Laws.olds_lines(t, a) == True{} : Bool}, {s == R.LSt{_, List.drop(&2, R.Line, a, Nat.add(CN, c)), Nat.add(CN, c), Nat.add(CN, k)} : R.LSt}>
          Both{fst(P1, P2, pr), snd(P1, P2, pr)}
        case R.Ctx{}:
          -NS = Laws.new_side(t)
          -CN = R.count_old(t)
          -RS = Result<&2, &2, R.AErr, R.LSt>
          -LS = {R.LSt{List.append(&2, R.Line, o, [l]), List.drop(&2, R.Line, a, 1n+c), 1n+c, 1n+k} : R.LSt}
          -I1 = {Laws.old_at(ono, l, a) == True{} : Bool}
          -I2 = {rval(R.AErr, R.LSt, R.old_line(True{}, ono, l, o, r, c, k), lst0) == LS : R.LSt}
          -P1 = {Laws.olds_lines(t, a) == True{} : Bool}
          -P2 = {s == R.LSt{List.append(&2, R.Line, List.append(&2, R.Line, o, [l]), NS), List.drop(&2, R.Line, a, Nat.add(CN, 1n+c)), Nat.add(CN, 1n+c), Nat.add(CN, 1n+k)} : R.LSt}
          +x = R.old_line(True{}, ono, l, o, r, c, k)
          +hx = done_of_lines(t, x, s, h)
          +y = rval(R.AErr, R.LSt, x, lst0)
          +iv = inv_old(True{}, ono, l, o, r, c, k, a, y, hr, hx)
          +e1 = Equal.trans(RS, x, Done{y}, Done{LS}, hx, Equal.cong(R.LSt, RS, z => Done{z}, y, LS, snd(I1, I2, iv)))
          +h2 = Equal.trans(RS, R.lines_go(t, Done{LS}), R.lines_go(t, x), Done{s}, Equal.sym(RS, R.lines_go(t, x), R.lines_go(t, Done{LS}), Equal.cong(RS, RS, z => R.lines_go(t, z), x, Done{LS}, e1)), h)
          +pr = lines_sound(t, a, List.append(&2, R.Line, o, [l]), List.drop(&2, R.Line, a, 1n+c), 1n+c, 1n+k, s, {==}, h2)
          +i1 = Equal.sym(Bool, Laws.old_at(ono, l, a), True{}, fst(I1, I2, iv))
          +as = append_assoc(R.Line, o, [l], Laws.new_side(t))
          +sc = add_succ_r(R.count_old(t), c)
          +sk = add_succ_r(R.count_old(t), k)
          %i1 : Both<{Bool.and(_, Laws.olds_lines(t, a)) == True{} : Bool}, {s == R.LSt{List.append(&2, R.Line, o, l <> NS), List.drop(&2, R.Line, a, 1n+Nat.add(CN, c)), 1n+Nat.add(CN, c), 1n+Nat.add(CN, k)} : R.LSt}>
          %as : Both<{Laws.olds_lines(t, a) == True{} : Bool}, {s == R.LSt{_, List.drop(&2, R.Line, a, 1n+Nat.add(CN, c)), 1n+Nat.add(CN, c), 1n+Nat.add(CN, k)} : R.LSt}>
          %sc : Both<{Laws.olds_lines(t, a) == True{} : Bool}, {s == R.LSt{List.append(&2, R.Line, List.append(&2, R.Line, o, [l]), NS), List.drop(&2, R.Line, a, _), _, 1n+Nat.add(CN, k)} : R.LSt}>
          %sk : Both<{Laws.olds_lines(t, a) == True{} : Bool}, {s == R.LSt{List.append(&2, R.Line, List.append(&2, R.Line, o, [l]), NS), List.drop(&2, R.Line, a, Nat.add(CN, 1n+c)), Nat.add(CN, 1n+c), _} : R.LSt}>
          Both{fst(P1, P2, pr), snd(P1, P2, pr)}
        case R.Rem{}:
          -NS = Laws.new_side(t)
          -CN = R.count_old(t)
          -RS = Result<&2, &2, R.AErr, R.LSt>
          -LS = {R.LSt{o, List.drop(&2, R.Line, a, 1n+c), 1n+c, 1n+k} : R.LSt}
          -I1 = {Laws.old_at(ono, l, a) == True{} : Bool}
          -I2 = {rval(R.AErr, R.LSt, R.old_line(False{}, ono, l, o, r, c, k), lst0) == LS : R.LSt}
          -P1 = {Laws.olds_lines(t, a) == True{} : Bool}
          -P2 = {s == R.LSt{List.append(&2, R.Line, o, NS), List.drop(&2, R.Line, a, Nat.add(CN, 1n+c)), Nat.add(CN, 1n+c), Nat.add(CN, 1n+k)} : R.LSt}
          +x = R.old_line(False{}, ono, l, o, r, c, k)
          +hx = done_of_lines(t, x, s, h)
          +y = rval(R.AErr, R.LSt, x, lst0)
          +iv = inv_old(False{}, ono, l, o, r, c, k, a, y, hr, hx)
          +e1 = Equal.trans(RS, x, Done{y}, Done{LS}, hx, Equal.cong(R.LSt, RS, z => Done{z}, y, LS, snd(I1, I2, iv)))
          +h2 = Equal.trans(RS, R.lines_go(t, Done{LS}), R.lines_go(t, x), Done{s}, Equal.sym(RS, R.lines_go(t, x), R.lines_go(t, Done{LS}), Equal.cong(RS, RS, z => R.lines_go(t, z), x, Done{LS}, e1)), h)
          +pr = lines_sound(t, a, o, List.drop(&2, R.Line, a, 1n+c), 1n+c, 1n+k, s, {==}, h2)
          +i1 = Equal.sym(Bool, Laws.old_at(ono, l, a), True{}, fst(I1, I2, iv))
          +sc = add_succ_r(R.count_old(t), c)
          +sk = add_succ_r(R.count_old(t), k)
          %i1 : Both<{Bool.and(_, Laws.olds_lines(t, a)) == True{} : Bool}, {s == R.LSt{List.append(&2, R.Line, o, NS), List.drop(&2, R.Line, a, 1n+Nat.add(CN, c)), 1n+Nat.add(CN, c), 1n+Nat.add(CN, k)} : R.LSt}>
          %sc : Both<{Laws.olds_lines(t, a) == True{} : Bool}, {s == R.LSt{List.append(&2, R.Line, o, NS), List.drop(&2, R.Line, a, _), _, 1n+Nat.add(CN, k)} : R.LSt}>
          %sk : Both<{Laws.olds_lines(t, a) == True{} : Bool}, {s == R.LSt{List.append(&2, R.Line, o, NS), List.drop(&2, R.Line, a, Nat.add(CN, 1n+c)), Nat.add(CN, 1n+c), _} : R.LSt}>
          Both{fst(P1, P2, pr), snd(P1, P2, pr)}

def hf5(b: Bool, +cn: Nat, +ol: Nat, +o: List<&2, R.Line>, +d: List<&2, R.Line>, +c: Nat, +y: R.ASt, +hb: {Nat.is_eq(cn, ol) == b : Bool}, +hx: {R.hunk_cons(b, o, d, c) == Done{y} : Result<&2, &2, R.AErr, R.ASt>}) -> Both<{cn == ol : Nat}, {y == R.ASt{o, d, c} : R.ASt}>:
  match b:
    case False{}:
      absurd(Both<{cn == ol : Nat}, {y == R.ASt{o, d, c} : R.ASt}>, fail_ne_done(R.AErr, R.ASt, R.BadHeader{}, y, hx))
    case True{}:
      Both{nat_eq_true(cn, ol, hb), Equal.sym(R.ASt, R.ASt{o, d, c}, y, done_inj(R.AErr, R.ASt, R.ASt{o, d, c}, y, hx))}

def hf4(z: Result<&2, &2, R.AErr, R.LSt>, +ls: List<&2, R.DLine>, +a: List<&2, R.Line>, +o1: List<&2, R.Line>, +rr: List<&2, R.Line>, +f: Nat, +ol: Nat, +y: R.ASt, +hrr: {rr == List.drop(&2, R.Line, a, f) : List<&2, R.Line>}, +hz: {R.lines_go(ls, Done{R.LSt{o1, rr, f, 0n}}) == z : Result<&2, &2, R.AErr, R.LSt>}, +hx: {R.hunk_end(z, ol) == Done{y} : Result<&2, &2, R.AErr, R.ASt>}) -> Both<{Laws.olds_lines(ls, a) == True{} : Bool}, {y == R.ASt{List.append(&2, R.Line, o1, Laws.new_side(ls)), List.drop(&2, R.Line, a, Nat.add(ol, f)), Nat.add(ol, f)} : R.ASt}>:
  match z:
    case Fail{+e}:
      absurd(Both<{Laws.olds_lines(ls, a) == True{} : Bool}, {y == R.ASt{List.append(&2, R.Line, o1, Laws.new_side(ls)), List.drop(&2, R.Line, a, Nat.add(ol, f)), Nat.add(ol, f)} : R.ASt}>, fail_ne_done(R.AErr, R.ASt, e, y, hx))
    case Done{+s}:
      -NS = Laws.new_side(ls)
      -CN = R.count_old(ls)
      -LS = {R.LSt{List.append(&2, R.Line, o1, NS), List.drop(&2, R.Line, a, Nat.add(CN, f)), Nat.add(CN, f), Nat.add(CN, 0n)} : R.LSt}
      -P1 = {Laws.olds_lines(ls, a) == True{} : Bool}
      -P2 = {s == LS : R.LSt}
      -RA = Result<&2, &2, R.AErr, R.ASt>
      +ls1 = lines_sound(ls, a, o1, rr, f, 0n, s, hrr, hz)
      +hx2 = Equal.trans(RA, R.hunk_end(Done{LS}, ol), R.hunk_end(Done{s}, ol), Done{y}, Equal.sym(RA, R.hunk_end(Done{s}, ol), R.hunk_end(Done{LS}, ol), Equal.cong(R.LSt, RA, w => R.hunk_end(Done{w}, ol), s, LS, snd(P1, P2, ls1))), hx)
      +h5 = hf5(Nat.is_eq(Nat.add(R.count_old(ls), 0n), ol), Nat.add(R.count_old(ls), 0n), ol, List.append(&2, R.Line, o1, Laws.new_side(ls)), List.drop(&2, R.Line, a, Nat.add(R.count_old(ls), f)), Nat.add(R.count_old(ls), f), y, {==}, hx2)
      -Q1 = {Nat.add(CN, 0n) == ol : Nat}
      -Q2 = {y == R.ASt{List.append(&2, R.Line, o1, NS), List.drop(&2, R.Line, a, Nat.add(CN, f)), Nat.add(CN, f)} : R.ASt}
      +ecn = Equal.trans(Nat, R.count_old(ls), Nat.add(R.count_old(ls), 0n), ol, Equal.sym(Nat, Nat.add(R.count_old(ls), 0n), R.count_old(ls), add_zero_r(R.count_old(ls))), fst(Q1, Q2, h5))
      %ecn : Both<{Laws.olds_lines(ls, a) == True{} : Bool}, {y == R.ASt{List.append(&2, R.Line, o1, NS), List.drop(&2, R.Line, a, Nat.add(_, f)), Nat.add(_, f)} : R.ASt}>
      Both{fst(P1, P2, ls1), snd(Q1, Q2, h5)}

def hf3(m: Maybe<&2, R.LL>, +ls: List<&2, R.DLine>, +a: List<&2, R.Line>, +out: List<&2, R.Line>, +r: List<&2, R.Line>, +cur: Nat, +f: Nat, +ol: Nat, +y: R.ASt, +hb: {Nat.is_lt(f, cur) == False{} : Bool}, +hr: {r == List.drop(&2, R.Line, a, cur) : List<&2, R.Line>}, +hm: {R.split(Nat.sub(f, cur), r) == m : Maybe<&2, R.LL>}, +hx: {R.hunk_split(m, f, ol, ls, out) == Done{y} : Result<&2, &2, R.AErr, R.ASt>}) -> Both<{Laws.olds_lines(ls, a) == True{} : Bool}, {y == R.ASt{List.append(&2, R.Line, List.append(&2, R.Line, out, List.take(&2, R.Line, r, Nat.sub(f, cur))), Laws.new_side(ls)), List.drop(&2, R.Line, a, Nat.add(ol, f)), Nat.add(ol, f)} : R.ASt}>:
  match m:
    case None{}:
      absurd(Both<{Laws.olds_lines(ls, a) == True{} : Bool}, {y == R.ASt{List.append(&2, R.Line, List.append(&2, R.Line, out, List.take(&2, R.Line, r, Nat.sub(f, cur))), Laws.new_side(ls)), List.drop(&2, R.Line, a, Nat.add(ol, f)), Nat.add(ol, f)} : R.ASt}>, fail_ne_done(R.AErr, R.ASt, R.OutOfOrder{}, y, hx))
    case Some{R.LL{+g, +rr}}:
      -L = List<&2, R.Line>
      -SB = Nat.sub(f, cur)
      -S1 = {g == List.take(&2, R.Line, r, SB) : L}
      -S2 = {rr == List.drop(&2, R.Line, r, SB) : L}
      +ss = split_sound(Nat.sub(f, cur), r, g, rr, hm)
      +d1 = Equal.cong(L, L, w => List.drop(&2, R.Line, w, Nat.sub(f, cur)), r, List.drop(&2, R.Line, a, cur), hr)
      +d2 = drop_drop(R.Line, a, cur, Nat.sub(f, cur))
      +d3 = Equal.cong(Nat, L, w => List.drop(&2, R.Line, a, w), Nat.add(Nat.sub(f, cur), cur), f, sub_add(f, cur, hb))
      +hrr = Equal.trans(L, rr, List.drop(&2, R.Line, r, SB), List.drop(&2, R.Line, a, f), snd(S1, S2, ss), Equal.trans(L, List.drop(&2, R.Line, r, SB), List.drop(&2, R.Line, List.drop(&2, R.Line, a, cur), SB), List.drop(&2, R.Line, a, f), d1, Equal.trans(L, List.drop(&2, R.Line, List.drop(&2, R.Line, a, cur), SB), List.drop(&2, R.Line, a, Nat.add(SB, cur)), List.drop(&2, R.Line, a, f), d2, d3)))
      +h4 = hf4(R.lines_go(ls, Done{R.LSt{List.append(&2, R.Line, out, g), rr, f, 0n}}), ls, a, List.append(&2, R.Line, out, g), rr, f, ol, y, hrr, {==}, hx)
      +eg = fst(S1, S2, ss)
      %eg : Both<{Laws.olds_lines(ls, a) == True{} : Bool}, {y == R.ASt{List.append(&2, R.Line, List.append(&2, R.Line, out, _), Laws.new_side(ls)), List.drop(&2, R.Line, a, Nat.add(ol, f)), Nat.add(ol, f)} : R.ASt}>
      h4

def hf2(b: Bool, +ls: List<&2, R.DLine>, +a: List<&2, R.Line>, +out: List<&2, R.Line>, +r: List<&2, R.Line>, +cur: Nat, +f: Nat, +ol: Nat, +y: R.ASt, +hb: {Nat.is_lt(f, cur) == b : Bool}, +hr: {r == List.drop(&2, R.Line, a, cur) : List<&2, R.Line>}, +hx: {R.hunk_gap(b, f, ol, ls, out, r, cur) == Done{y} : Result<&2, &2, R.AErr, R.ASt>}) -> Both<{Laws.olds_lines(ls, a) == True{} : Bool}, {y == R.ASt{List.append(&2, R.Line, List.append(&2, R.Line, out, List.take(&2, R.Line, r, Nat.sub(f, cur))), Laws.new_side(ls)), List.drop(&2, R.Line, a, Nat.add(ol, f)), Nat.add(ol, f)} : R.ASt}>:
  match b:
    case True{}:
      absurd(Both<{Laws.olds_lines(ls, a) == True{} : Bool}, {y == R.ASt{List.append(&2, R.Line, List.append(&2, R.Line, out, List.take(&2, R.Line, r, Nat.sub(f, cur))), Laws.new_side(ls)), List.drop(&2, R.Line, a, Nat.add(ol, f)), Nat.add(ol, f)} : R.ASt}>, fail_ne_done(R.AErr, R.ASt, R.OutOfOrder{}, y, hx))
    case False{}:
      hf3(R.split(Nat.sub(f, cur), r), ls, a, out, r, cur, f, ol, y, hb, hr, {==}, hx)

def hf1(mf: Maybe<&2, Nat>, +os: Nat, +ol: Nat, +ls: List<&2, R.DLine>, +out: List<&2, R.Line>, +r: List<&2, R.Line>, +cur: Nat, +a: List<&2, R.Line>, +y: R.ASt, +hm: {R.side_first(os, ol) == mf : Maybe<&2, Nat>}, +hr: {r == List.drop(&2, R.Line, a, cur) : List<&2, R.Line>}, +hx: {R.hunk_first(mf, ol, ls, out, r, cur) == Done{y} : Result<&2, &2, R.AErr, R.ASt>}) -> Both<{Laws.olds_lines(ls, a) == True{} : Bool}, {y == R.ASt{List.append(&2, R.Line, List.append(&2, R.Line, out, List.take(&2, R.Line, List.drop(&2, R.Line, a, cur), Nat.sub(Laws.first_or0(os, ol), cur))), Laws.new_side(ls)), List.drop(&2, R.Line, a, Nat.add(ol, Laws.first_or0(os, ol))), Nat.add(ol, Laws.first_or0(os, ol))} : R.ASt}>:
  match mf:
    case None{}:
      absurd(Both<{Laws.olds_lines(ls, a) == True{} : Bool}, {y == R.ASt{List.append(&2, R.Line, List.append(&2, R.Line, out, List.take(&2, R.Line, List.drop(&2, R.Line, a, cur), Nat.sub(Laws.first_or0(os, ol), cur))), Laws.new_side(ls)), List.drop(&2, R.Line, a, Nat.add(ol, Laws.first_or0(os, ol))), Nat.add(ol, Laws.first_or0(os, ol))} : R.ASt}>, fail_ne_done(R.AErr, R.ASt, R.OutOfOrder{}, y, hx))
    case Some{+f}:
      +sm = Equal.sym(Maybe<&2, Nat>, R.side_first(os, ol), Some{f}, hm)
      %sm : Both<{Laws.olds_lines(ls, a) == True{} : Bool}, {y == R.ASt{List.append(&2, R.Line, List.append(&2, R.Line, out, List.take(&2, R.Line, List.drop(&2, R.Line, a, cur), Nat.sub(Maybe.default(&2, Nat, _, 0n), cur))), Laws.new_side(ls)), List.drop(&2, R.Line, a, Nat.add(ol, Maybe.default(&2, Nat, _, 0n))), Nat.add(ol, Maybe.default(&2, Nat, _, 0n))} : R.ASt}>
      %hr : Both<{Laws.olds_lines(ls, a) == True{} : Bool}, {y == R.ASt{List.append(&2, R.Line, List.append(&2, R.Line, out, List.take(&2, R.Line, _, Nat.sub(f, cur))), Laws.new_side(ls)), List.drop(&2, R.Line, a, Nat.add(ol, f)), Nat.add(ol, f)} : R.ASt}>
      hf2(Nat.is_lt(f, cur), ls, a, out, r, cur, f, ol, y, {==}, hr, hx)

def apply_sound(hs: List<&2, R.Hunk>, +a: List<&2, R.Line>, +out: List<&2, R.Line>, +r: List<&2, R.Line>, +cur: Nat, +b: List<&2, R.Line>, +hr: {r == List.drop(&2, R.Line, a, cur) : List<&2, R.Line>}, +h: {R.apply_finish(R.apply_go(hs, Done{R.ASt{out, r, cur}})) == Done{b} : Result<&2, &2, R.AErr, List<&2, R.Line>>}) -> Both<{Laws.olds(hs, a) == True{} : Bool}, {b == List.append(&2, R.Line, out, Laws.splice(hs, a, cur)) : List<&2, R.Line>}>:
  match hs:
    case Nil{}:
      +e = Equal.sym(List<&2, R.Line>, List.append(&2, R.Line, out, r), b, done_inj(R.AErr, List<&2, R.Line>, List.append(&2, R.Line, out, r), b, h))
      %hr : Both<{True{} == True{} : Bool}, {b == List.append(&2, R.Line, out, _) : List<&2, R.Line>}>
      Both{{==}, e}
    case Con{R.Hunk{+os, +ol, +ns, +nl, +ls}, +t}:
      -L = List<&2, R.Line>
      -RA = Result<&2, &2, R.AErr, R.ASt>
      -RB = Result<&2, &2, R.AErr, L>
      +F = Laws.first_or0(os, ol)
      +G = List.take(&2, R.Line, List.drop(&2, R.Line, a, cur), Nat.sub(F, cur))
      +NS = Laws.new_side(ls)
      +O = List.append(&2, R.Line, List.append(&2, R.Line, out, G), NS)
      +C = Nat.add(ol, F)
      -AS = {R.ASt{O, List.drop(&2, R.Line, a, C), C} : R.ASt}
      -P1 = {Laws.olds_lines(ls, a) == True{} : Bool}
      +x = R.hunk_first(R.side_first(os, ol), ol, ls, out, r, cur)
      +hx = done_of_apply(t, x, b, h)
      +y = rval(R.AErr, R.ASt, x, ast0)
      +hi = hf1(R.side_first(os, ol), os, ol, ls, out, r, cur, a, y, {==}, hr, hx)
      +e1 = Equal.trans(RA, x, Done{y}, Done{AS}, hx, Equal.cong(R.ASt, RA, w => Done{w}, y, AS, snd(P1, {y == AS : R.ASt}, hi)))
      +h2 = Equal.trans(RB, R.apply_finish(R.apply_go(t, Done{AS})), R.apply_finish(R.apply_go(t, x)), Done{b}, Equal.sym(RB, R.apply_finish(R.apply_go(t, x)), R.apply_finish(R.apply_go(t, Done{AS})), Equal.cong(RA, RB, w => R.apply_finish(R.apply_go(t, w)), x, Done{AS}, e1)), h)
      +ih = apply_sound(t, a, O, List.drop(&2, R.Line, a, C), C, b, {==}, h2)
      +SP = Laws.splice(t, a, C)
      -Q1 = {Laws.olds(t, a) == True{} : Bool}
      -Q2 = {b == List.append(&2, R.Line, O, SP) : L}
      +i1 = Equal.sym(Bool, Laws.olds_lines(ls, a), True{}, fst(P1, {y == AS : R.ASt}, hi))
      +j1 = Equal.sym(Bool, Laws.olds(t, a), True{}, fst(Q1, Q2, ih))
      +a1 = append_assoc(R.Line, out, G, List.append(&2, R.Line, NS, SP))
      +a2 = append_assoc(R.Line, List.append(&2, R.Line, out, G), NS, SP)
      %i1 : Both<{Bool.and(_, Laws.olds(t, a)) == True{} : Bool}, {b == List.append(&2, R.Line, out, List.append(&2, R.Line, G, List.append(&2, R.Line, NS, SP))) : L}>
      %j1 : Both<{_ == True{} : Bool}, {b == List.append(&2, R.Line, out, List.append(&2, R.Line, G, List.append(&2, R.Line, NS, SP))) : L}>
      %a1 : Both<{True{} == True{} : Bool}, {b == _ : L}>
      %a2 : Both<{True{} == True{} : Bool}, {b == _ : L}>
      Both{{==}, snd(Q1, Q2, ih)}

def Laws.law1_apply_sound(hs, a, b, h):
  -L = List<&2, R.Line>
  -P1 = {Laws.olds(hs, a) == True{} : Bool}
  -P2 = {b == List.append(&2, R.Line, [], Laws.splice(hs, a, 0n)) : L}
  +s = apply_sound(hs, a, [], a, 0n, b, Equal.sym(L, List.drop(&2, R.Line, a, 0n), a, drop_zero(R.Line, a)), h)
  +e1 = Equal.sym(Bool, Laws.olds(hs, a), True{}, fst(P1, P2, s))
  +e2 = Equal.sym(L, b, Laws.splice(hs, a, 0n), snd(P1, P2, s))
  %e1 : {Bool.and(_, R.lines_eq(b, Laws.splice(hs, a, 0n))) == True{} : Bool}
  %e2 : {R.lines_eq(_, Laws.splice(hs, a, 0n)) == True{} : Bool}
  lines_eq_refl(Laws.splice(hs, a, 0n))

# ================================================================ law 7

def Laws.law7_patch_result_sound(dir, src, hs, ms, ps, r, e, h1, h2, h3):
  -L = List<&2, R.Line>
  +sh = R.sel_hunks(dir, hs, ms)
  +er = Equal.sym(L, r, e, lines_eq_true(r, e, h3))
  %er : {Bool.and(Laws.olds(sh, src), R.lines_eq(_, Laws.splice(sh, src, 0n))) == True{} : Bool}
  Laws.law1_apply_sound(sh, src, e, h2)

# ================================================================ law 3

def guard_inv(-A: Data, c: Bool, +code: Nat, +k: Result<&2, &2, Nat, A>, +x: A, +h: {R.guard(A, c, code, k) == Done{x} : Result<&2, &2, Nat, A>}) -> Both<{c == True{} : Bool}, {k == Done{x} : Result<&2, &2, Nat, A>}>:
  match c:
    case False{}:
      absurd(Both<{False{} == True{} : Bool}, {k == Done{x} : Result<&2, &2, Nat, A>}>, fail_ne_done(Nat, A, code, x, h))
    case True{}:
      Both{{==}, h}

def no_is_inv(m: Maybe<&2, Nat>, +want: Nat, +h: {R.no_is(m, want) == True{} : Bool}) -> {m == Some{want} : Maybe<&2, Nat>}:
  match m:
    case None{}:
      absurd({None{} == Some{want} : Maybe<&2, Nat>}, false_ne_true(h))
    case Some{+v}:
      +e = nat_eq_true(v, want, h)
      %e : {Some{v} == Some{_} : Maybe<&2, Nat>}
      {==}

def no_none_inv(m: Maybe<&2, Nat>, +h: {R.no_none(m) == True{} : Bool}) -> {m == None{} : Maybe<&2, Nat>}:
  match m:
    case None{}:
      {==}
    case Some{+v}:
      absurd({Some{v} == None{} : Maybe<&2, Nat>}, false_ne_true(h))

# The head of `xs = drop(a, c)` is `l`: line c+1 of `a` is `l`, and the
# tail is drop(a, c+1).
def head_is_inv(xs: List<&2, R.Line>, +l: R.Line, +a: List<&2, R.Line>, +c: Nat, +hx: {xs == List.drop(&2, R.Line, a, c) : List<&2, R.Line>}, +h: {R.head_is(xs, l) == True{} : Bool}) -> Both<{Laws.old_at(Some{1n+c}, l, a) == True{} : Bool}, {List.tail(&2, R.Line, xs) == List.drop(&2, R.Line, a, 1n+c) : List<&2, R.Line>}>:
  match xs:
    case Nil{}:
      absurd(Both<{Laws.old_at(Some{1n+c}, l, a) == True{} : Bool}, {[] == List.drop(&2, R.Line, a, 1n+c) : List<&2, R.Line>}>, false_ne_true(h))
    case Con{+hd, +tl}:
      -D1 = {List.drop(&2, R.Line, a, 1n+c) == tl : List<&2, R.Line>}
      -D2 = {Laws.nth(a, c) == Some{hd} : Maybe<&2, R.Line>}
      +dr = nth_drop(a, c, hd, tl, hx)
      +d2 = Equal.sym(Maybe<&2, R.Line>, Laws.nth(a, c), Some{hd}, snd(D1, D2, dr))
      %d2 : Both<{Laws.at_is(_, l) == True{} : Bool}, {tl == List.drop(&2, R.Line, a, 1n+c) : List<&2, R.Line>}>
      Both{h, Equal.sym(List<&2, R.Line>, List.drop(&2, R.Line, a, 1n+c), tl, fst(D1, D2, dr))}

def or_true_r(+x: Bool) -> {Bool.or(x, True{}) == True{} : Bool}:
  match x:
    case False{}:
      {==}
    case True{}:
      {==}

def or_false_r(+x: Bool) -> {Bool.or(x, False{}) == x : Bool}:
  match x:
    case False{}:
      {==}
    case True{}:
      {==}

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

type Three<-P: Data, -Q: Data, -S: Data> is Data:
  Three{p: P, q: Q, s: S}

def t1(-P: Data, -Q: Data, -S: Data, x: Three<P, Q, S>) -> P:
  match x:
    case Three{a, _, _}:
      a

def t2(-P: Data, -Q: Data, -S: Data, x: Three<P, Q, S>) -> Q:
  match x:
    case Three{_, b, _}:
      b

def t3(-P: Data, -Q: Data, -S: Data, x: Three<P, Q, S>) -> S:
  match x:
    case Three{_, _, c}:
      c

def kst0() -> R.KSt:
  R.KSt{[], [], 0n, 0n, 0n, 0n, 0n, 0n, False{}}

def cst0() -> R.CSt:
  R.CSt{[], [], 0n, 0n, 0n, 0n}

def klines_fail(ls: List<&2, R.DLine>, +e: Nat) -> {R.klines(ls, Fail{e}) == Fail{e} : Result<&2, &2, Nat, R.KSt>}:
  match ls:
    case Nil{}:
      {==}
    case Con{_, t}:
      klines_fail(t, e)

def khunks_fail(hs: List<&2, R.Hunk>, +e: Nat) -> {R.khunks(hs, Fail{e}) == Fail{e} : Result<&2, &2, Nat, R.CSt>}:
  match hs:
    case Nil{}:
      {==}
    case Con{_, t}:
      khunks_fail(t, e)

def done_of_klines(+t: List<&2, R.DLine>, +x: Result<&2, &2, Nat, R.KSt>, +s: R.KSt, +h: {R.klines(t, x) == Done{s} : Result<&2, &2, Nat, R.KSt>}) -> {x == Done{rval(Nat, R.KSt, x, kst0)} : Result<&2, &2, Nat, R.KSt>}:
  match x:
    case Fail{+e}:
      +f = Equal.trans(Result<&2, &2, Nat, R.KSt>, Fail{e}, R.klines(t, Fail{e}), Done{s}, Equal.sym(Result<&2, &2, Nat, R.KSt>, R.klines(t, Fail{e}), Fail{e}, klines_fail(t, e)), h)
      absurd({Fail{e} == Done{kst0} : Result<&2, &2, Nat, R.KSt>}, fail_ne_done(Nat, R.KSt, e, s, f))
    case Done{_}:
      {==}

def done_of_khunks(+t: List<&2, R.Hunk>, +x: Result<&2, &2, Nat, R.CSt>, +ad: Nat, +rm: Nat, +h: {R.kend(R.khunks(t, x), ad, rm) == Done{Unit{}} : Result<&2, &2, Nat, Unit>}) -> {x == Done{rval(Nat, R.CSt, x, cst0)} : Result<&2, &2, Nat, R.CSt>}:
  match x:
    case Fail{+e}:
      +c = Equal.cong(Result<&2, &2, Nat, R.CSt>, Result<&2, &2, Nat, Unit>, z => R.kend(z, ad, rm), R.khunks(t, Fail{e}), Fail{e}, khunks_fail(t, e))
      +f = Equal.trans(Result<&2, &2, Nat, Unit>, Fail{e}, R.kend(R.khunks(t, Fail{e}), ad, rm), Done{Unit{}}, Equal.sym(Result<&2, &2, Nat, Unit>, R.kend(R.khunks(t, Fail{e}), ad, rm), Fail{e}, c), h)
      absurd({Fail{e} == Done{cst0} : Result<&2, &2, Nat, R.CSt>}, fail_ne_done(Nat, Unit, e, Unit{}, f))
    case Done{_}:
      {==}

def kinv_ctx(+ono: Maybe<&2, Nat>, +nno: Maybe<&2, Nat>, +l: R.Line, +ra: List<&2, R.Line>, +rb: List<&2, R.Line>, +oc: Nat, +nc: Nat, +ok: Nat, +nk: Nat, +ad: Nat, +rm: Nat, +ch: Bool, +a: List<&2, R.Line>, +b: List<&2, R.Line>, +y: R.KSt, +hra: {ra == List.drop(&2, R.Line, a, oc) : List<&2, R.Line>}, +hrb: {rb == List.drop(&2, R.Line, b, nc) : List<&2, R.Line>}, +h: {R.kline(Done{R.KSt{ra, rb, oc, nc, ok, nk, ad, rm, ch}}, R.DLine{R.Ctx{}, ono, nno, l}) == Done{y} : Result<&2, &2, Nat, R.KSt>}) -> Three<{Laws.old_at(ono, l, a) == True{} : Bool}, {Laws.old_at(nno, l, b) == True{} : Bool}, {y == R.KSt{List.drop(&2, R.Line, a, 1n+oc), List.drop(&2, R.Line, b, 1n+nc), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch} : R.KSt}>:
  +g1 = guard_inv(R.KSt, R.no_is(ono, 1n+oc), 7n, R.guard(R.KSt, R.no_is(nno, 1n+nc), 8n, R.guard(R.KSt, R.head_is(ra, l), 9n, R.guard(R.KSt, R.head_is(rb, l), 10n, Done{R.KSt{List.tail(&2, R.Line, ra), List.tail(&2, R.Line, rb), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch}}))), y, h)
  +k2 = snd({R.no_is(ono, 1n+oc) == True{} : Bool}, {R.guard(R.KSt, R.no_is(nno, 1n+nc), 8n, R.guard(R.KSt, R.head_is(ra, l), 9n, R.guard(R.KSt, R.head_is(rb, l), 10n, Done{R.KSt{List.tail(&2, R.Line, ra), List.tail(&2, R.Line, rb), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch}}))) == Done{y} : Result<&2, &2, Nat, R.KSt>}, g1)
  +g2 = guard_inv(R.KSt, R.no_is(nno, 1n+nc), 8n, R.guard(R.KSt, R.head_is(ra, l), 9n, R.guard(R.KSt, R.head_is(rb, l), 10n, Done{R.KSt{List.tail(&2, R.Line, ra), List.tail(&2, R.Line, rb), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch}})), y, k2)
  +k3 = snd({R.no_is(nno, 1n+nc) == True{} : Bool}, {R.guard(R.KSt, R.head_is(ra, l), 9n, R.guard(R.KSt, R.head_is(rb, l), 10n, Done{R.KSt{List.tail(&2, R.Line, ra), List.tail(&2, R.Line, rb), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch}})) == Done{y} : Result<&2, &2, Nat, R.KSt>}, g2)
  +g3 = guard_inv(R.KSt, R.head_is(ra, l), 9n, R.guard(R.KSt, R.head_is(rb, l), 10n, Done{R.KSt{List.tail(&2, R.Line, ra), List.tail(&2, R.Line, rb), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch}}), y, k3)
  +k4 = snd({R.head_is(ra, l) == True{} : Bool}, {R.guard(R.KSt, R.head_is(rb, l), 10n, Done{R.KSt{List.tail(&2, R.Line, ra), List.tail(&2, R.Line, rb), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch}}) == Done{y} : Result<&2, &2, Nat, R.KSt>}, g3)
  +g4 = guard_inv(R.KSt, R.head_is(rb, l), 10n, Done{R.KSt{List.tail(&2, R.Line, ra), List.tail(&2, R.Line, rb), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch}}, y, k4)
  +k5 = snd({R.head_is(rb, l) == True{} : Bool}, {Done{R.KSt{List.tail(&2, R.Line, ra), List.tail(&2, R.Line, rb), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch}} == Done{y} : Result<&2, &2, Nat, R.KSt>}, g4)
  +eo = Equal.sym(Maybe<&2, Nat>, ono, Some{1n+oc}, no_is_inv(ono, 1n+oc, fst({R.no_is(ono, 1n+oc) == True{} : Bool}, {R.guard(R.KSt, R.no_is(nno, 1n+nc), 8n, R.guard(R.KSt, R.head_is(ra, l), 9n, R.guard(R.KSt, R.head_is(rb, l), 10n, Done{R.KSt{List.tail(&2, R.Line, ra), List.tail(&2, R.Line, rb), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch}}))) == Done{y} : Result<&2, &2, Nat, R.KSt>}, g1)))
  +en = Equal.sym(Maybe<&2, Nat>, nno, Some{1n+nc}, no_is_inv(nno, 1n+nc, fst({R.no_is(nno, 1n+nc) == True{} : Bool}, {R.guard(R.KSt, R.head_is(ra, l), 9n, R.guard(R.KSt, R.head_is(rb, l), 10n, Done{R.KSt{List.tail(&2, R.Line, ra), List.tail(&2, R.Line, rb), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch}})) == Done{y} : Result<&2, &2, Nat, R.KSt>}, g2)))
  +ha = head_is_inv(ra, l, a, oc, hra, fst({R.head_is(ra, l) == True{} : Bool}, {R.guard(R.KSt, R.head_is(rb, l), 10n, Done{R.KSt{List.tail(&2, R.Line, ra), List.tail(&2, R.Line, rb), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch}}) == Done{y} : Result<&2, &2, Nat, R.KSt>}, g3))
  +hb = head_is_inv(rb, l, b, nc, hrb, fst({R.head_is(rb, l) == True{} : Bool}, {Done{R.KSt{List.tail(&2, R.Line, ra), List.tail(&2, R.Line, rb), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch}} == Done{y} : Result<&2, &2, Nat, R.KSt>}, g4))
  -A1 = {Laws.old_at(Some{1n+oc}, l, a) == True{} : Bool}
  -A2 = {List.tail(&2, R.Line, ra) == List.drop(&2, R.Line, a, 1n+oc) : List<&2, R.Line>}
  -B1 = {Laws.old_at(Some{1n+nc}, l, b) == True{} : Bool}
  -B2 = {List.tail(&2, R.Line, rb) == List.drop(&2, R.Line, b, 1n+nc) : List<&2, R.Line>}
  +ta = snd(A1, A2, ha)
  +tb = snd(B1, B2, hb)
  %eo : Three<{Laws.old_at(_, l, a) == True{} : Bool}, {Laws.old_at(nno, l, b) == True{} : Bool}, {y == R.KSt{List.drop(&2, R.Line, a, 1n+oc), List.drop(&2, R.Line, b, 1n+nc), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch} : R.KSt}>
  %en : Three<{Laws.old_at(Some{1n+oc}, l, a) == True{} : Bool}, {Laws.old_at(_, l, b) == True{} : Bool}, {y == R.KSt{List.drop(&2, R.Line, a, 1n+oc), List.drop(&2, R.Line, b, 1n+nc), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch} : R.KSt}>
  %ta : Three<A1, B1, {y == R.KSt{_, List.drop(&2, R.Line, b, 1n+nc), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch} : R.KSt}>
  %tb : Three<A1, B1, {y == R.KSt{List.tail(&2, R.Line, ra), _, 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch} : R.KSt}>
  Three{fst(A1, A2, ha), fst(B1, B2, hb), Equal.sym(R.KSt, R.KSt{List.tail(&2, R.Line, ra), List.tail(&2, R.Line, rb), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch}, y, done_inj(Nat, R.KSt, R.KSt{List.tail(&2, R.Line, ra), List.tail(&2, R.Line, rb), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch}, y, k5))}

def kinv_rem(+ono: Maybe<&2, Nat>, +nno: Maybe<&2, Nat>, +l: R.Line, +ra: List<&2, R.Line>, +rb: List<&2, R.Line>, +oc: Nat, +nc: Nat, +ok: Nat, +nk: Nat, +ad: Nat, +rm: Nat, +ch: Bool, +a: List<&2, R.Line>, +b: List<&2, R.Line>, +y: R.KSt, +hra: {ra == List.drop(&2, R.Line, a, oc) : List<&2, R.Line>}, +hrb: {rb == List.drop(&2, R.Line, b, nc) : List<&2, R.Line>}, +h: {R.kline(Done{R.KSt{ra, rb, oc, nc, ok, nk, ad, rm, ch}}, R.DLine{R.Rem{}, ono, nno, l}) == Done{y} : Result<&2, &2, Nat, R.KSt>}) -> Both<{Laws.old_at(ono, l, a) == True{} : Bool}, {y == R.KSt{List.drop(&2, R.Line, a, 1n+oc), rb, 1n+oc, nc, 1n+ok, nk, ad, 1n+rm, True{}} : R.KSt}>:
  +g1 = guard_inv(R.KSt, R.no_is(ono, 1n+oc), 7n, R.guard(R.KSt, R.no_none(nno), 8n, R.guard(R.KSt, R.head_is(ra, l), 9n, Done{R.KSt{List.tail(&2, R.Line, ra), rb, 1n+oc, nc, 1n+ok, nk, ad, 1n+rm, True{}}})), y, h)
  +k2 = snd({R.no_is(ono, 1n+oc) == True{} : Bool}, {R.guard(R.KSt, R.no_none(nno), 8n, R.guard(R.KSt, R.head_is(ra, l), 9n, Done{R.KSt{List.tail(&2, R.Line, ra), rb, 1n+oc, nc, 1n+ok, nk, ad, 1n+rm, True{}}})) == Done{y} : Result<&2, &2, Nat, R.KSt>}, g1)
  +g2 = guard_inv(R.KSt, R.no_none(nno), 8n, R.guard(R.KSt, R.head_is(ra, l), 9n, Done{R.KSt{List.tail(&2, R.Line, ra), rb, 1n+oc, nc, 1n+ok, nk, ad, 1n+rm, True{}}}), y, k2)
  +k3 = snd({R.no_none(nno) == True{} : Bool}, {R.guard(R.KSt, R.head_is(ra, l), 9n, Done{R.KSt{List.tail(&2, R.Line, ra), rb, 1n+oc, nc, 1n+ok, nk, ad, 1n+rm, True{}}}) == Done{y} : Result<&2, &2, Nat, R.KSt>}, g2)
  +g3 = guard_inv(R.KSt, R.head_is(ra, l), 9n, Done{R.KSt{List.tail(&2, R.Line, ra), rb, 1n+oc, nc, 1n+ok, nk, ad, 1n+rm, True{}}}, y, k3)
  +k4 = snd({R.head_is(ra, l) == True{} : Bool}, {Done{R.KSt{List.tail(&2, R.Line, ra), rb, 1n+oc, nc, 1n+ok, nk, ad, 1n+rm, True{}}} == Done{y} : Result<&2, &2, Nat, R.KSt>}, g3)
  +eo = Equal.sym(Maybe<&2, Nat>, ono, Some{1n+oc}, no_is_inv(ono, 1n+oc, fst({R.no_is(ono, 1n+oc) == True{} : Bool}, {R.guard(R.KSt, R.no_none(nno), 8n, R.guard(R.KSt, R.head_is(ra, l), 9n, Done{R.KSt{List.tail(&2, R.Line, ra), rb, 1n+oc, nc, 1n+ok, nk, ad, 1n+rm, True{}}})) == Done{y} : Result<&2, &2, Nat, R.KSt>}, g1)))
  +ha = head_is_inv(ra, l, a, oc, hra, fst({R.head_is(ra, l) == True{} : Bool}, {Done{R.KSt{List.tail(&2, R.Line, ra), rb, 1n+oc, nc, 1n+ok, nk, ad, 1n+rm, True{}}} == Done{y} : Result<&2, &2, Nat, R.KSt>}, g3))
  -A1 = {Laws.old_at(Some{1n+oc}, l, a) == True{} : Bool}
  -A2 = {List.tail(&2, R.Line, ra) == List.drop(&2, R.Line, a, 1n+oc) : List<&2, R.Line>}
  +ta = snd(A1, A2, ha)
  %eo : Both<{Laws.old_at(_, l, a) == True{} : Bool}, {y == R.KSt{List.drop(&2, R.Line, a, 1n+oc), rb, 1n+oc, nc, 1n+ok, nk, ad, 1n+rm, True{}} : R.KSt}>
  %ta : Both<A1, {y == R.KSt{_, rb, 1n+oc, nc, 1n+ok, nk, ad, 1n+rm, True{}} : R.KSt}>
  Both{fst(A1, A2, ha), Equal.sym(R.KSt, R.KSt{List.tail(&2, R.Line, ra), rb, 1n+oc, nc, 1n+ok, nk, ad, 1n+rm, True{}}, y, done_inj(Nat, R.KSt, R.KSt{List.tail(&2, R.Line, ra), rb, 1n+oc, nc, 1n+ok, nk, ad, 1n+rm, True{}}, y, k4))}

def kinv_add(+ono: Maybe<&2, Nat>, +nno: Maybe<&2, Nat>, +l: R.Line, +ra: List<&2, R.Line>, +rb: List<&2, R.Line>, +oc: Nat, +nc: Nat, +ok: Nat, +nk: Nat, +ad: Nat, +rm: Nat, +ch: Bool, +a: List<&2, R.Line>, +b: List<&2, R.Line>, +y: R.KSt, +hra: {ra == List.drop(&2, R.Line, a, oc) : List<&2, R.Line>}, +hrb: {rb == List.drop(&2, R.Line, b, nc) : List<&2, R.Line>}, +h: {R.kline(Done{R.KSt{ra, rb, oc, nc, ok, nk, ad, rm, ch}}, R.DLine{R.Add{}, ono, nno, l}) == Done{y} : Result<&2, &2, Nat, R.KSt>}) -> Both<{Laws.old_at(nno, l, b) == True{} : Bool}, {y == R.KSt{ra, List.drop(&2, R.Line, b, 1n+nc), oc, 1n+nc, ok, 1n+nk, 1n+ad, rm, True{}} : R.KSt}>:
  +g1 = guard_inv(R.KSt, R.no_none(ono), 7n, R.guard(R.KSt, R.no_is(nno, 1n+nc), 8n, R.guard(R.KSt, R.head_is(rb, l), 10n, Done{R.KSt{ra, List.tail(&2, R.Line, rb), oc, 1n+nc, ok, 1n+nk, 1n+ad, rm, True{}}})), y, h)
  +k2 = snd({R.no_none(ono) == True{} : Bool}, {R.guard(R.KSt, R.no_is(nno, 1n+nc), 8n, R.guard(R.KSt, R.head_is(rb, l), 10n, Done{R.KSt{ra, List.tail(&2, R.Line, rb), oc, 1n+nc, ok, 1n+nk, 1n+ad, rm, True{}}})) == Done{y} : Result<&2, &2, Nat, R.KSt>}, g1)
  +g2 = guard_inv(R.KSt, R.no_is(nno, 1n+nc), 8n, R.guard(R.KSt, R.head_is(rb, l), 10n, Done{R.KSt{ra, List.tail(&2, R.Line, rb), oc, 1n+nc, ok, 1n+nk, 1n+ad, rm, True{}}}), y, k2)
  +k3 = snd({R.no_is(nno, 1n+nc) == True{} : Bool}, {R.guard(R.KSt, R.head_is(rb, l), 10n, Done{R.KSt{ra, List.tail(&2, R.Line, rb), oc, 1n+nc, ok, 1n+nk, 1n+ad, rm, True{}}}) == Done{y} : Result<&2, &2, Nat, R.KSt>}, g2)
  +g3 = guard_inv(R.KSt, R.head_is(rb, l), 10n, Done{R.KSt{ra, List.tail(&2, R.Line, rb), oc, 1n+nc, ok, 1n+nk, 1n+ad, rm, True{}}}, y, k3)
  +k4 = snd({R.head_is(rb, l) == True{} : Bool}, {Done{R.KSt{ra, List.tail(&2, R.Line, rb), oc, 1n+nc, ok, 1n+nk, 1n+ad, rm, True{}}} == Done{y} : Result<&2, &2, Nat, R.KSt>}, g3)
  +en = Equal.sym(Maybe<&2, Nat>, nno, Some{1n+nc}, no_is_inv(nno, 1n+nc, fst({R.no_is(nno, 1n+nc) == True{} : Bool}, {R.guard(R.KSt, R.head_is(rb, l), 10n, Done{R.KSt{ra, List.tail(&2, R.Line, rb), oc, 1n+nc, ok, 1n+nk, 1n+ad, rm, True{}}}) == Done{y} : Result<&2, &2, Nat, R.KSt>}, g2)))
  +hb = head_is_inv(rb, l, b, nc, hrb, fst({R.head_is(rb, l) == True{} : Bool}, {Done{R.KSt{ra, List.tail(&2, R.Line, rb), oc, 1n+nc, ok, 1n+nk, 1n+ad, rm, True{}}} == Done{y} : Result<&2, &2, Nat, R.KSt>}, g3))
  -B1 = {Laws.old_at(Some{1n+nc}, l, b) == True{} : Bool}
  -B2 = {List.tail(&2, R.Line, rb) == List.drop(&2, R.Line, b, 1n+nc) : List<&2, R.Line>}
  +tb = snd(B1, B2, hb)
  %en : Both<{Laws.old_at(_, l, b) == True{} : Bool}, {y == R.KSt{ra, List.drop(&2, R.Line, b, 1n+nc), oc, 1n+nc, ok, 1n+nk, 1n+ad, rm, True{}} : R.KSt}>
  %tb : Both<B1, {y == R.KSt{ra, _, oc, 1n+nc, ok, 1n+nk, 1n+ad, rm, True{}} : R.KSt}>
  Both{fst(B1, B2, hb), Equal.sym(R.KSt, R.KSt{ra, List.tail(&2, R.Line, rb), oc, 1n+nc, ok, 1n+nk, 1n+ad, rm, True{}}, y, done_inj(Nat, R.KSt, R.KSt{ra, List.tail(&2, R.Line, rb), oc, 1n+nc, ok, 1n+nk, 1n+ad, rm, True{}}, y, k4))}

def klines_sound(ls: List<&2, R.DLine>, +a: List<&2, R.Line>, +b: List<&2, R.Line>, +ra: List<&2, R.Line>, +rb: List<&2, R.Line>, +oc: Nat, +nc: Nat, +ok: Nat, +nk: Nat, +ad: Nat, +rm: Nat, +ch: Bool, +s: R.KSt, +hra: {ra == List.drop(&2, R.Line, a, oc) : List<&2, R.Line>}, +hrb: {rb == List.drop(&2, R.Line, b, nc) : List<&2, R.Line>}, +h: {R.klines(ls, Done{R.KSt{ra, rb, oc, nc, ok, nk, ad, rm, ch}}) == Done{s} : Result<&2, &2, Nat, R.KSt>}) -> Three<{Laws.olds_lines(ls, a) == True{} : Bool}, {Laws.news_lines(ls, b) == True{} : Bool}, {s == R.KSt{List.drop(&2, R.Line, a, Nat.add(R.count_old(ls), oc)), List.drop(&2, R.Line, b, Nat.add(R.count_new(ls), nc)), Nat.add(R.count_old(ls), oc), Nat.add(R.count_new(ls), nc), Nat.add(R.count_old(ls), ok), Nat.add(R.count_new(ls), nk), Nat.add(Laws.count_add(ls), ad), Nat.add(Laws.count_rem(ls), rm), Bool.or(Laws.has_change(ls), ch)} : R.KSt}>:
  match ls:
    case Nil{}:
      +e = Equal.sym(R.KSt, R.KSt{ra, rb, oc, nc, ok, nk, ad, rm, ch}, s, done_inj(Nat, R.KSt, R.KSt{ra, rb, oc, nc, ok, nk, ad, rm, ch}, s, h))
      %hra : Three<{True{} == True{} : Bool}, {True{} == True{} : Bool}, {s == R.KSt{_, List.drop(&2, R.Line, b, nc), oc, nc, ok, nk, ad, rm, ch} : R.KSt}>
      %hrb : Three<{True{} == True{} : Bool}, {True{} == True{} : Bool}, {s == R.KSt{ra, _, oc, nc, ok, nk, ad, rm, ch} : R.KSt}>
      Three{{==}, {==}, e}
    case Con{R.DLine{kd, +ono, +nno, +l}, +t}:
      match kd:
        case R.Ctx{}:
          +co = R.count_old(t)
          +cn = R.count_new(t)
          +ca = Laws.count_add(t)
          +cr = Laws.count_rem(t)
          +hc = Laws.has_change(t)
          -RS = Result<&2, &2, Nat, R.KSt>
          -P1 = {Laws.olds_lines(t, a) == True{} : Bool}
          -P2 = {Laws.news_lines(t, b) == True{} : Bool}
          -Y = {R.KSt{List.drop(&2, R.Line, a, 1n+oc), List.drop(&2, R.Line, b, 1n+nc), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch} : R.KSt}
          -A = {Laws.old_at(ono, l, a) == True{} : Bool}
          -B = {Laws.old_at(nno, l, b) == True{} : Bool}
          +x = R.kline(Done{R.KSt{ra, rb, oc, nc, ok, nk, ad, rm, ch}}, R.DLine{R.Ctx{}, ono, nno, l})
          +hx = done_of_klines(t, x, s, h)
          +y = rval(Nat, R.KSt, x, kst0)
          +iv = kinv_ctx(ono, nno, l, ra, rb, oc, nc, ok, nk, ad, rm, ch, a, b, y, hra, hrb, hx)
          +e1 = Equal.trans(RS, x, Done{y}, Done{Y}, hx, Equal.cong(R.KSt, RS, z => Done{z}, y, Y, t3(A, B, {y == Y : R.KSt}, iv)))
          +h2 = Equal.trans(RS, R.klines(t, Done{Y}), R.klines(t, x), Done{s}, Equal.sym(RS, R.klines(t, x), R.klines(t, Done{Y}), Equal.cong(RS, RS, z => R.klines(t, z), x, Done{Y}, e1)), h)
          +ih = klines_sound(t, a, b, List.drop(&2, R.Line, a, 1n+oc), List.drop(&2, R.Line, b, 1n+nc), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch, s, {==}, {==}, h2)
          -P3 = {s == R.KSt{List.drop(&2, R.Line, a, Nat.add(co, 1n+oc)), List.drop(&2, R.Line, b, Nat.add(cn, 1n+nc)), Nat.add(co, 1n+oc), Nat.add(cn, 1n+nc), Nat.add(co, 1n+ok), Nat.add(cn, 1n+nk), Nat.add(ca, ad), Nat.add(cr, rm), Bool.or(hc, ch)} : R.KSt}
          +sa = Equal.sym(Bool, Laws.old_at(ono, l, a), True{}, t1(A, B, {y == Y : R.KSt}, iv))
          +sb = Equal.sym(Bool, Laws.old_at(nno, l, b), True{}, t2(A, B, {y == Y : R.KSt}, iv))
          +r1 = add_succ_r(co, oc)
          +r2 = add_succ_r(cn, nc)
          +r3 = add_succ_r(co, ok)
          +r4 = add_succ_r(cn, nk)
          %sa : Three<{Bool.and(_, Laws.olds_lines(t, a)) == True{} : Bool}, {Bool.and(Laws.old_at(nno, l, b), Laws.news_lines(t, b)) == True{} : Bool}, {s == R.KSt{List.drop(&2, R.Line, a, 1n+Nat.add(co, oc)), List.drop(&2, R.Line, b, 1n+Nat.add(cn, nc)), 1n+Nat.add(co, oc), 1n+Nat.add(cn, nc), 1n+Nat.add(co, ok), 1n+Nat.add(cn, nk), Nat.add(ca, ad), Nat.add(cr, rm), Bool.or(hc, ch)} : R.KSt}>
          %sb : Three<P1, {Bool.and(_, Laws.news_lines(t, b)) == True{} : Bool}, {s == R.KSt{List.drop(&2, R.Line, a, 1n+Nat.add(co, oc)), List.drop(&2, R.Line, b, 1n+Nat.add(cn, nc)), 1n+Nat.add(co, oc), 1n+Nat.add(cn, nc), 1n+Nat.add(co, ok), 1n+Nat.add(cn, nk), Nat.add(ca, ad), Nat.add(cr, rm), Bool.or(hc, ch)} : R.KSt}>
          %r1 : Three<P1, P2, {s == R.KSt{List.drop(&2, R.Line, a, _), List.drop(&2, R.Line, b, 1n+Nat.add(cn, nc)), _, 1n+Nat.add(cn, nc), 1n+Nat.add(co, ok), 1n+Nat.add(cn, nk), Nat.add(ca, ad), Nat.add(cr, rm), Bool.or(hc, ch)} : R.KSt}>
          %r2 : Three<P1, P2, {s == R.KSt{List.drop(&2, R.Line, a, Nat.add(co, 1n+oc)), List.drop(&2, R.Line, b, _), Nat.add(co, 1n+oc), _, 1n+Nat.add(co, ok), 1n+Nat.add(cn, nk), Nat.add(ca, ad), Nat.add(cr, rm), Bool.or(hc, ch)} : R.KSt}>
          %r3 : Three<P1, P2, {s == R.KSt{List.drop(&2, R.Line, a, Nat.add(co, 1n+oc)), List.drop(&2, R.Line, b, Nat.add(cn, 1n+nc)), Nat.add(co, 1n+oc), Nat.add(cn, 1n+nc), _, 1n+Nat.add(cn, nk), Nat.add(ca, ad), Nat.add(cr, rm), Bool.or(hc, ch)} : R.KSt}>
          %r4 : Three<P1, P2, {s == R.KSt{List.drop(&2, R.Line, a, Nat.add(co, 1n+oc)), List.drop(&2, R.Line, b, Nat.add(cn, 1n+nc)), Nat.add(co, 1n+oc), Nat.add(cn, 1n+nc), Nat.add(co, 1n+ok), _, Nat.add(ca, ad), Nat.add(cr, rm), Bool.or(hc, ch)} : R.KSt}>
          ih
        case R.Rem{}:
          +co = R.count_old(t)
          +cn = R.count_new(t)
          +ca = Laws.count_add(t)
          +cr = Laws.count_rem(t)
          +hc = Laws.has_change(t)
          -RS = Result<&2, &2, Nat, R.KSt>
          -P1 = {Laws.olds_lines(t, a) == True{} : Bool}
          -P2 = {Laws.news_lines(t, b) == True{} : Bool}
          -Y = {R.KSt{List.drop(&2, R.Line, a, 1n+oc), rb, 1n+oc, nc, 1n+ok, nk, ad, 1n+rm, True{}} : R.KSt}
          -A = {Laws.old_at(ono, l, a) == True{} : Bool}
          +x = R.kline(Done{R.KSt{ra, rb, oc, nc, ok, nk, ad, rm, ch}}, R.DLine{R.Rem{}, ono, nno, l})
          +hx = done_of_klines(t, x, s, h)
          +y = rval(Nat, R.KSt, x, kst0)
          +iv = kinv_rem(ono, nno, l, ra, rb, oc, nc, ok, nk, ad, rm, ch, a, b, y, hra, hrb, hx)
          +e1 = Equal.trans(RS, x, Done{y}, Done{Y}, hx, Equal.cong(R.KSt, RS, z => Done{z}, y, Y, snd(A, {y == Y : R.KSt}, iv)))
          +h2 = Equal.trans(RS, R.klines(t, Done{Y}), R.klines(t, x), Done{s}, Equal.sym(RS, R.klines(t, x), R.klines(t, Done{Y}), Equal.cong(RS, RS, z => R.klines(t, z), x, Done{Y}, e1)), h)
          +ih = klines_sound(t, a, b, List.drop(&2, R.Line, a, 1n+oc), rb, 1n+oc, nc, 1n+ok, nk, ad, 1n+rm, True{}, s, {==}, hrb, h2)
          +sa = Equal.sym(Bool, Laws.old_at(ono, l, a), True{}, fst(A, {y == Y : R.KSt}, iv))
          +r1 = add_succ_r(co, oc)
          +r3 = add_succ_r(co, ok)
          +r5 = add_succ_r(cr, rm)
          +o1 = or_true_r(hc)
          %sa : Three<{Bool.and(_, Laws.olds_lines(t, a)) == True{} : Bool}, P2, {s == R.KSt{List.drop(&2, R.Line, a, 1n+Nat.add(co, oc)), List.drop(&2, R.Line, b, Nat.add(cn, nc)), 1n+Nat.add(co, oc), Nat.add(cn, nc), 1n+Nat.add(co, ok), Nat.add(cn, nk), Nat.add(ca, ad), 1n+Nat.add(cr, rm), True{}} : R.KSt}>
          %r1 : Three<P1, P2, {s == R.KSt{List.drop(&2, R.Line, a, _), List.drop(&2, R.Line, b, Nat.add(cn, nc)), _, Nat.add(cn, nc), 1n+Nat.add(co, ok), Nat.add(cn, nk), Nat.add(ca, ad), 1n+Nat.add(cr, rm), True{}} : R.KSt}>
          %r3 : Three<P1, P2, {s == R.KSt{List.drop(&2, R.Line, a, Nat.add(co, 1n+oc)), List.drop(&2, R.Line, b, Nat.add(cn, nc)), Nat.add(co, 1n+oc), Nat.add(cn, nc), _, Nat.add(cn, nk), Nat.add(ca, ad), 1n+Nat.add(cr, rm), True{}} : R.KSt}>
          %r5 : Three<P1, P2, {s == R.KSt{List.drop(&2, R.Line, a, Nat.add(co, 1n+oc)), List.drop(&2, R.Line, b, Nat.add(cn, nc)), Nat.add(co, 1n+oc), Nat.add(cn, nc), Nat.add(co, 1n+ok), Nat.add(cn, nk), Nat.add(ca, ad), _, True{}} : R.KSt}>
          %o1 : Three<P1, P2, {s == R.KSt{List.drop(&2, R.Line, a, Nat.add(co, 1n+oc)), List.drop(&2, R.Line, b, Nat.add(cn, nc)), Nat.add(co, 1n+oc), Nat.add(cn, nc), Nat.add(co, 1n+ok), Nat.add(cn, nk), Nat.add(ca, ad), Nat.add(cr, 1n+rm), _} : R.KSt}>
          ih
        case R.Add{}:
          +co = R.count_old(t)
          +cn = R.count_new(t)
          +ca = Laws.count_add(t)
          +cr = Laws.count_rem(t)
          +hc = Laws.has_change(t)
          -RS = Result<&2, &2, Nat, R.KSt>
          -P1 = {Laws.olds_lines(t, a) == True{} : Bool}
          -P2 = {Laws.news_lines(t, b) == True{} : Bool}
          -Y = {R.KSt{ra, List.drop(&2, R.Line, b, 1n+nc), oc, 1n+nc, ok, 1n+nk, 1n+ad, rm, True{}} : R.KSt}
          -B = {Laws.old_at(nno, l, b) == True{} : Bool}
          +x = R.kline(Done{R.KSt{ra, rb, oc, nc, ok, nk, ad, rm, ch}}, R.DLine{R.Add{}, ono, nno, l})
          +hx = done_of_klines(t, x, s, h)
          +y = rval(Nat, R.KSt, x, kst0)
          +iv = kinv_add(ono, nno, l, ra, rb, oc, nc, ok, nk, ad, rm, ch, a, b, y, hra, hrb, hx)
          +e1 = Equal.trans(RS, x, Done{y}, Done{Y}, hx, Equal.cong(R.KSt, RS, z => Done{z}, y, Y, snd(B, {y == Y : R.KSt}, iv)))
          +h2 = Equal.trans(RS, R.klines(t, Done{Y}), R.klines(t, x), Done{s}, Equal.sym(RS, R.klines(t, x), R.klines(t, Done{Y}), Equal.cong(RS, RS, z => R.klines(t, z), x, Done{Y}, e1)), h)
          +ih = klines_sound(t, a, b, ra, List.drop(&2, R.Line, b, 1n+nc), oc, 1n+nc, ok, 1n+nk, 1n+ad, rm, True{}, s, hra, {==}, h2)
          +sb = Equal.sym(Bool, Laws.old_at(nno, l, b), True{}, fst(B, {y == Y : R.KSt}, iv))
          +r2 = add_succ_r(cn, nc)
          +r4 = add_succ_r(cn, nk)
          +r6 = add_succ_r(ca, ad)
          +o1 = or_true_r(hc)
          %sb : Three<P1, {Bool.and(_, Laws.news_lines(t, b)) == True{} : Bool}, {s == R.KSt{List.drop(&2, R.Line, a, Nat.add(co, oc)), List.drop(&2, R.Line, b, 1n+Nat.add(cn, nc)), Nat.add(co, oc), 1n+Nat.add(cn, nc), Nat.add(co, ok), 1n+Nat.add(cn, nk), 1n+Nat.add(ca, ad), Nat.add(cr, rm), True{}} : R.KSt}>
          %r2 : Three<P1, P2, {s == R.KSt{List.drop(&2, R.Line, a, Nat.add(co, oc)), List.drop(&2, R.Line, b, _), Nat.add(co, oc), _, Nat.add(co, ok), 1n+Nat.add(cn, nk), 1n+Nat.add(ca, ad), Nat.add(cr, rm), True{}} : R.KSt}>
          %r4 : Three<P1, P2, {s == R.KSt{List.drop(&2, R.Line, a, Nat.add(co, oc)), List.drop(&2, R.Line, b, Nat.add(cn, 1n+nc)), Nat.add(co, oc), Nat.add(cn, 1n+nc), Nat.add(co, ok), _, 1n+Nat.add(ca, ad), Nat.add(cr, rm), True{}} : R.KSt}>
          %r6 : Three<P1, P2, {s == R.KSt{List.drop(&2, R.Line, a, Nat.add(co, oc)), List.drop(&2, R.Line, b, Nat.add(cn, 1n+nc)), Nat.add(co, oc), Nat.add(cn, 1n+nc), Nat.add(co, ok), Nat.add(cn, 1n+nk), _, Nat.add(cr, rm), True{}} : R.KSt}>
          %o1 : Three<P1, P2, {s == R.KSt{List.drop(&2, R.Line, a, Nat.add(co, oc)), List.drop(&2, R.Line, b, Nat.add(cn, 1n+nc)), Nat.add(co, oc), Nat.add(cn, 1n+nc), Nat.add(co, ok), Nat.add(cn, 1n+nk), Nat.add(ca, 1n+ad), Nat.add(cr, rm), _} : R.KSt}>
          ih

def not_true_is_false(+b: Bool, +h: {Bool.not(b) == True{} : Bool}) -> {b == False{} : Bool}:
  match b:
    case False{}:
      {==}
    case True{}:
      absurd({True{} == False{} : Bool}, false_ne_true(h))

def kh_end(z: Result<&2, &2, Nat, R.KSt>, +ls: List<&2, R.DLine>, +a: List<&2, R.Line>, +b: List<&2, R.Line>, +r1: List<&2, R.Line>, +r2: List<&2, R.Line>, +fo: Nat, +fn: Nat, +ol: Nat, +nl: Nat, +ad: Nat, +rm: Nat, +y: R.CSt, +hr1: {r1 == List.drop(&2, R.Line, a, fo) : List<&2, R.Line>}, +hr2: {r2 == List.drop(&2, R.Line, b, fn) : List<&2, R.Line>}, +hz: {R.klines(ls, Done{R.KSt{r1, r2, fo, fn, 0n, 0n, ad, rm, False{}}}) == z : Result<&2, &2, Nat, R.KSt>}, +hx: {R.khunk_end(z, ol, nl) == Done{y} : Result<&2, &2, Nat, R.CSt>}) -> Both<{Bool.and(Laws.olds_lines(ls, a), Bool.and(Laws.news_lines(ls, b), Laws.has_change(ls))) == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(ol, fo)), List.drop(&2, R.Line, b, Nat.add(nl, fn)), Nat.add(ol, fo), Nat.add(nl, fn), Nat.add(Laws.count_add(ls), ad), Nat.add(Laws.count_rem(ls), rm)} : R.CSt}>:
  match z:
    case Fail{+e}:
      absurd(Both<{Bool.and(Laws.olds_lines(ls, a), Bool.and(Laws.news_lines(ls, b), Laws.has_change(ls))) == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(ol, fo)), List.drop(&2, R.Line, b, Nat.add(nl, fn)), Nat.add(ol, fo), Nat.add(nl, fn), Nat.add(Laws.count_add(ls), ad), Nat.add(Laws.count_rem(ls), rm)} : R.CSt}>, fail_ne_done(Nat, R.CSt, e, y, hx))
    case Done{+s}:
      +co = R.count_old(ls)
      +cn = R.count_new(ls)
      +ca = Laws.count_add(ls)
      +cr = Laws.count_rem(ls)
      +hc = Laws.has_change(ls)
      -RC = Result<&2, &2, Nat, R.CSt>
      -KS = {R.KSt{List.drop(&2, R.Line, a, Nat.add(co, fo)), List.drop(&2, R.Line, b, Nat.add(cn, fn)), Nat.add(co, fo), Nat.add(cn, fn), Nat.add(co, 0n), Nat.add(cn, 0n), Nat.add(ca, ad), Nat.add(cr, rm), Bool.or(hc, False{})} : R.KSt}
      -P1 = {Laws.olds_lines(ls, a) == True{} : Bool}
      -P2 = {Laws.news_lines(ls, b) == True{} : Bool}
      +ks = klines_sound(ls, a, b, r1, r2, fo, fn, 0n, 0n, ad, rm, False{}, s, hr1, hr2, hz)
      +hx2 = Equal.trans(RC, R.khunk_end(Done{KS}, ol, nl), R.khunk_end(Done{s}, ol, nl), Done{y}, Equal.sym(RC, R.khunk_end(Done{s}, ol, nl), R.khunk_end(Done{KS}, ol, nl), Equal.cong(R.KSt, RC, w => R.khunk_end(Done{w}, ol, nl), s, KS, t3(P1, P2, {s == KS : R.KSt}, ks))), hx)
      +C = {R.CSt{List.drop(&2, R.Line, a, Nat.add(co, fo)), List.drop(&2, R.Line, b, Nat.add(cn, fn)), Nat.add(co, fo), Nat.add(cn, fn), Nat.add(ca, ad), Nat.add(cr, rm)} : R.CSt}
      +K2 = {R.guard(R.CSt, Nat.is_eq(Nat.add(cn, 0n), nl), 12n, R.guard(R.CSt, Bool.or(hc, False{}), 13n, Done{C})) : RC}
      +K3 = {R.guard(R.CSt, Bool.or(hc, False{}), 13n, Done{C}) : RC}
      +g1 = guard_inv(R.CSt, Nat.is_eq(Nat.add(co, 0n), ol), 11n, K2, y, hx2)
      +g2 = guard_inv(R.CSt, Nat.is_eq(Nat.add(cn, 0n), nl), 12n, K3, y, snd({Nat.is_eq(Nat.add(co, 0n), ol) == True{} : Bool}, {K2 == Done{y} : RC}, g1))
      +g3 = guard_inv(R.CSt, Bool.or(hc, False{}), 13n, Done{C}, y, snd({Nat.is_eq(Nat.add(cn, 0n), nl) == True{} : Bool}, {K3 == Done{y} : RC}, g2))
      +eo = Equal.trans(Nat, co, Nat.add(co, 0n), ol, Equal.sym(Nat, Nat.add(co, 0n), co, add_zero_r(co)), nat_eq_true(Nat.add(co, 0n), ol, fst({Nat.is_eq(Nat.add(co, 0n), ol) == True{} : Bool}, {K2 == Done{y} : RC}, g1)))
      +en = Equal.trans(Nat, cn, Nat.add(cn, 0n), nl, Equal.sym(Nat, Nat.add(cn, 0n), cn, add_zero_r(cn)), nat_eq_true(Nat.add(cn, 0n), nl, fst({Nat.is_eq(Nat.add(cn, 0n), nl) == True{} : Bool}, {K3 == Done{y} : RC}, g2)))
      +ehc = Equal.trans(Bool, hc, Bool.or(hc, False{}), True{}, Equal.sym(Bool, Bool.or(hc, False{}), hc, or_false_r(hc)), fst({Bool.or(hc, False{}) == True{} : Bool}, {Done{C} == Done{y} : RC}, g3))
      +ey = Equal.sym(R.CSt, C, y, done_inj(Nat, R.CSt, C, y, snd({Bool.or(hc, False{}) == True{} : Bool}, {Done{C} == Done{y} : RC}, g3)))
      +s1 = Equal.sym(Bool, Laws.olds_lines(ls, a), True{}, t1(P1, P2, {s == KS : R.KSt}, ks))
      +s2 = Equal.sym(Bool, Laws.news_lines(ls, b), True{}, t2(P1, P2, {s == KS : R.KSt}, ks))
      +s3 = Equal.sym(Bool, hc, True{}, ehc)
      %s1 : Both<{Bool.and(_, Bool.and(Laws.news_lines(ls, b), hc)) == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(ol, fo)), List.drop(&2, R.Line, b, Nat.add(nl, fn)), Nat.add(ol, fo), Nat.add(nl, fn), Nat.add(ca, ad), Nat.add(cr, rm)} : R.CSt}>
      %s2 : Both<{Bool.and(_, hc) == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(ol, fo)), List.drop(&2, R.Line, b, Nat.add(nl, fn)), Nat.add(ol, fo), Nat.add(nl, fn), Nat.add(ca, ad), Nat.add(cr, rm)} : R.CSt}>
      %s3 : Both<{_ == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(ol, fo)), List.drop(&2, R.Line, b, Nat.add(nl, fn)), Nat.add(ol, fo), Nat.add(nl, fn), Nat.add(ca, ad), Nat.add(cr, rm)} : R.CSt}>
      %eo : Both<{True{} == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(_, fo)), List.drop(&2, R.Line, b, Nat.add(nl, fn)), Nat.add(_, fo), Nat.add(nl, fn), Nat.add(ca, ad), Nat.add(cr, rm)} : R.CSt}>
      %en : Both<{True{} == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(co, fo)), List.drop(&2, R.Line, b, Nat.add(_, fn)), Nat.add(co, fo), Nat.add(_, fn), Nat.add(ca, ad), Nat.add(cr, rm)} : R.CSt}>
      Both{{==}, ey}

def drop_gap(+a: List<&2, R.Line>, +cur: Nat, +f: Nat, +r: List<&2, R.Line>, +hb: {Nat.is_lt(f, cur) == False{} : Bool}, +hr: {r == List.drop(&2, R.Line, a, cur) : List<&2, R.Line>}) -> {List.drop(&2, R.Line, r, Nat.sub(f, cur)) == List.drop(&2, R.Line, a, f) : List<&2, R.Line>}:
  -L = List<&2, R.Line>
  +SB = Nat.sub(f, cur)
  +d1 = Equal.cong(L, L, w => List.drop(&2, R.Line, w, Nat.sub(f, cur)), r, List.drop(&2, R.Line, a, cur), hr)
  +d2 = drop_drop(R.Line, a, cur, Nat.sub(f, cur))
  +d3 = Equal.cong(Nat, L, w => List.drop(&2, R.Line, a, w), Nat.add(Nat.sub(f, cur), cur), f, sub_add(f, cur, hb))
  Equal.trans(L, List.drop(&2, R.Line, r, SB), List.drop(&2, R.Line, List.drop(&2, R.Line, a, cur), SB), List.drop(&2, R.Line, a, f), d1, Equal.trans(L, List.drop(&2, R.Line, List.drop(&2, R.Line, a, cur), SB), List.drop(&2, R.Line, a, Nat.add(SB, cur)), List.drop(&2, R.Line, a, f), d2, d3))

def kh_gap(ga: Maybe<&2, R.LL>, gb: Maybe<&2, R.LL>, +ls: List<&2, R.DLine>, +a: List<&2, R.Line>, +b: List<&2, R.Line>, +ra: List<&2, R.Line>, +rb: List<&2, R.Line>, +oc: Nat, +nc: Nat, +fo: Nat, +fn: Nat, +ol: Nat, +nl: Nat, +ad: Nat, +rm: Nat, +y: R.CSt, +hra: {ra == List.drop(&2, R.Line, a, oc) : List<&2, R.Line>}, +hrb: {rb == List.drop(&2, R.Line, b, nc) : List<&2, R.Line>}, +lt1: {Nat.is_lt(fo, oc) == False{} : Bool}, +lt2: {Nat.is_lt(fn, nc) == False{} : Bool}, +hga: {R.split(Nat.sub(fo, oc), ra) == ga : Maybe<&2, R.LL>}, +hgb: {R.split(Nat.sub(fn, nc), rb) == gb : Maybe<&2, R.LL>}, +hx: {R.kgap(ga, gb, fo, fn, ol, nl, ls, ad, rm) == Done{y} : Result<&2, &2, Nat, R.CSt>}) -> Both<{Bool.and(Laws.olds_lines(ls, a), Bool.and(Laws.news_lines(ls, b), Bool.and(R.lines_eq(List.take(&2, R.Line, ra, Nat.sub(fo, oc)), List.take(&2, R.Line, rb, Nat.sub(fn, nc))), Laws.has_change(ls)))) == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(ol, fo)), List.drop(&2, R.Line, b, Nat.add(nl, fn)), Nat.add(ol, fo), Nat.add(nl, fn), Nat.add(Laws.count_add(ls), ad), Nat.add(Laws.count_rem(ls), rm)} : R.CSt}>:
  match ga:
    case None{}:
      absurd(Both<{Bool.and(Laws.olds_lines(ls, a), Bool.and(Laws.news_lines(ls, b), Bool.and(R.lines_eq(List.take(&2, R.Line, ra, Nat.sub(fo, oc)), List.take(&2, R.Line, rb, Nat.sub(fn, nc))), Laws.has_change(ls)))) == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(ol, fo)), List.drop(&2, R.Line, b, Nat.add(nl, fn)), Nat.add(ol, fo), Nat.add(nl, fn), Nat.add(Laws.count_add(ls), ad), Nat.add(Laws.count_rem(ls), rm)} : R.CSt}>, fail_ne_done(Nat, R.CSt, 5n, y, hx))
    case Some{R.LL{+g1, +r1}}:
      match gb:
        case None{}:
          absurd(Both<{Bool.and(Laws.olds_lines(ls, a), Bool.and(Laws.news_lines(ls, b), Bool.and(R.lines_eq(List.take(&2, R.Line, ra, Nat.sub(fo, oc)), List.take(&2, R.Line, rb, Nat.sub(fn, nc))), Laws.has_change(ls)))) == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(ol, fo)), List.drop(&2, R.Line, b, Nat.add(nl, fn)), Nat.add(ol, fo), Nat.add(nl, fn), Nat.add(Laws.count_add(ls), ad), Nat.add(Laws.count_rem(ls), rm)} : R.CSt}>, fail_ne_done(Nat, R.CSt, 5n, y, hx))
        case Some{R.LL{+g2, +r2}}:
          -L = List<&2, R.Line>
          -RC = Result<&2, &2, Nat, R.CSt>
          +K = R.khunk_end(R.klines(ls, Done{R.KSt{r1, r2, fo, fn, 0n, 0n, ad, rm, False{}}}), ol, nl)
          +gi = guard_inv(R.CSt, R.lines_eq(g1, g2), 6n, K, y, hx)
          -SA1 = {g1 == List.take(&2, R.Line, ra, Nat.sub(fo, oc)) : L}
          -SA2 = {r1 == List.drop(&2, R.Line, ra, Nat.sub(fo, oc)) : L}
          -SB1 = {g2 == List.take(&2, R.Line, rb, Nat.sub(fn, nc)) : L}
          -SB2 = {r2 == List.drop(&2, R.Line, rb, Nat.sub(fn, nc)) : L}
          +ssa = split_sound(Nat.sub(fo, oc), ra, g1, r1, hga)
          +ssb = split_sound(Nat.sub(fn, nc), rb, g2, r2, hgb)
          +hr1 = Equal.trans(L, r1, List.drop(&2, R.Line, ra, Nat.sub(fo, oc)), List.drop(&2, R.Line, a, fo), snd(SA1, SA2, ssa), drop_gap(a, oc, fo, ra, lt1, hra))
          +hr2 = Equal.trans(L, r2, List.drop(&2, R.Line, rb, Nat.sub(fn, nc)), List.drop(&2, R.Line, b, fn), snd(SB1, SB2, ssb), drop_gap(b, nc, fn, rb, lt2, hrb))
          +ke = kh_end(R.klines(ls, Done{R.KSt{r1, r2, fo, fn, 0n, 0n, ad, rm, False{}}}), ls, a, b, r1, r2, fo, fn, ol, nl, ad, rm, y, hr1, hr2, {==}, snd({R.lines_eq(g1, g2) == True{} : Bool}, {K == Done{y} : RC}, gi))
          +e1 = fst(SA1, SA2, ssa)
          +e2 = fst(SB1, SB2, ssb)
          +e3 = Equal.sym(Bool, R.lines_eq(g1, g2), True{}, fst({R.lines_eq(g1, g2) == True{} : Bool}, {K == Done{y} : RC}, gi))
          %e1 : Both<{Bool.and(Laws.olds_lines(ls, a), Bool.and(Laws.news_lines(ls, b), Bool.and(R.lines_eq(_, List.take(&2, R.Line, rb, Nat.sub(fn, nc))), Laws.has_change(ls)))) == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(ol, fo)), List.drop(&2, R.Line, b, Nat.add(nl, fn)), Nat.add(ol, fo), Nat.add(nl, fn), Nat.add(Laws.count_add(ls), ad), Nat.add(Laws.count_rem(ls), rm)} : R.CSt}>
          %e2 : Both<{Bool.and(Laws.olds_lines(ls, a), Bool.and(Laws.news_lines(ls, b), Bool.and(R.lines_eq(g1, _), Laws.has_change(ls)))) == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(ol, fo)), List.drop(&2, R.Line, b, Nat.add(nl, fn)), Nat.add(ol, fo), Nat.add(nl, fn), Nat.add(Laws.count_add(ls), ad), Nat.add(Laws.count_rem(ls), rm)} : R.CSt}>
          %e3 : Both<{Bool.and(Laws.olds_lines(ls, a), Bool.and(Laws.news_lines(ls, b), Bool.and(_, Laws.has_change(ls)))) == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(ol, fo)), List.drop(&2, R.Line, b, Nat.add(nl, fn)), Nat.add(ol, fo), Nat.add(nl, fn), Nat.add(Laws.count_add(ls), ad), Nat.add(Laws.count_rem(ls), rm)} : R.CSt}>
          ke

def kh_first(mo: Maybe<&2, Nat>, mn: Maybe<&2, Nat>, +os: Nat, +ol: Nat, +ns: Nat, +nl: Nat, +ls: List<&2, R.DLine>, +a: List<&2, R.Line>, +b: List<&2, R.Line>, +ra: List<&2, R.Line>, +rb: List<&2, R.Line>, +oc: Nat, +nc: Nat, +ad: Nat, +rm: Nat, +y: R.CSt, +hmo: {R.side_first(os, ol) == mo : Maybe<&2, Nat>}, +hmn: {R.side_first(ns, nl) == mn : Maybe<&2, Nat>}, +hra: {ra == List.drop(&2, R.Line, a, oc) : List<&2, R.Line>}, +hrb: {rb == List.drop(&2, R.Line, b, nc) : List<&2, R.Line>}, +hx: {R.kfirst(mo, mn, ol, nl, ls, ra, rb, oc, nc, ad, rm) == Done{y} : Result<&2, &2, Nat, R.CSt>}) -> Both<{Bool.and(Laws.olds_lines(ls, a), Bool.and(Laws.news_lines(ls, b), Bool.and(R.lines_eq(List.take(&2, R.Line, List.drop(&2, R.Line, a, oc), Nat.sub(Laws.first_or0(os, ol), oc)), List.take(&2, R.Line, List.drop(&2, R.Line, b, nc), Nat.sub(Laws.first_or0(ns, nl), nc))), Laws.has_change(ls)))) == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(ol, Laws.first_or0(os, ol))), List.drop(&2, R.Line, b, Nat.add(nl, Laws.first_or0(ns, nl))), Nat.add(ol, Laws.first_or0(os, ol)), Nat.add(nl, Laws.first_or0(ns, nl)), Nat.add(Laws.count_add(ls), ad), Nat.add(Laws.count_rem(ls), rm)} : R.CSt}>:
  match mo:
    case None{}:
      absurd(Both<{Bool.and(Laws.olds_lines(ls, a), Bool.and(Laws.news_lines(ls, b), Bool.and(R.lines_eq(List.take(&2, R.Line, List.drop(&2, R.Line, a, oc), Nat.sub(Laws.first_or0(os, ol), oc)), List.take(&2, R.Line, List.drop(&2, R.Line, b, nc), Nat.sub(Laws.first_or0(ns, nl), nc))), Laws.has_change(ls)))) == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(ol, Laws.first_or0(os, ol))), List.drop(&2, R.Line, b, Nat.add(nl, Laws.first_or0(ns, nl))), Nat.add(ol, Laws.first_or0(os, ol)), Nat.add(nl, Laws.first_or0(ns, nl)), Nat.add(Laws.count_add(ls), ad), Nat.add(Laws.count_rem(ls), rm)} : R.CSt}>, fail_ne_done(Nat, R.CSt, 1n, y, hx))
    case Some{+fo}:
      match mn:
        case None{}:
          absurd(Both<{Bool.and(Laws.olds_lines(ls, a), Bool.and(Laws.news_lines(ls, b), Bool.and(R.lines_eq(List.take(&2, R.Line, List.drop(&2, R.Line, a, oc), Nat.sub(Laws.first_or0(os, ol), oc)), List.take(&2, R.Line, List.drop(&2, R.Line, b, nc), Nat.sub(Laws.first_or0(ns, nl), nc))), Laws.has_change(ls)))) == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(ol, Laws.first_or0(os, ol))), List.drop(&2, R.Line, b, Nat.add(nl, Laws.first_or0(ns, nl))), Nat.add(ol, Laws.first_or0(os, ol)), Nat.add(nl, Laws.first_or0(ns, nl)), Nat.add(Laws.count_add(ls), ad), Nat.add(Laws.count_rem(ls), rm)} : R.CSt}>, fail_ne_done(Nat, R.CSt, 2n, y, hx))
        case Some{+fn}:
          -RC = Result<&2, &2, Nat, R.CSt>
          +C1 = Bool.and(Bool.not(Nat.is_lt(fo, oc)), Bool.not(Nat.is_lt(fn, nc)))
          +KG = R.kgap(R.split(Nat.sub(fo, oc), ra), R.split(Nat.sub(fn, nc), rb), fo, fn, ol, nl, ls, ad, rm)
          +K1 = {R.guard(R.CSt, Nat.is_eq(Nat.sub(fo, oc), Nat.sub(fn, nc)), 4n, KG) : RC}
          +g1 = guard_inv(R.CSt, C1, 3n, K1, y, hx)
          +c1 = fst({C1 == True{} : Bool}, {K1 == Done{y} : RC}, g1)
          +g2 = guard_inv(R.CSt, Nat.is_eq(Nat.sub(fo, oc), Nat.sub(fn, nc)), 4n, KG, y, snd({C1 == True{} : Bool}, {K1 == Done{y} : RC}, g1))
          +lt1 = not_true_is_false(Nat.is_lt(fo, oc), and_l(Bool.not(Nat.is_lt(fo, oc)), Bool.not(Nat.is_lt(fn, nc)), c1))
          +lt2 = not_true_is_false(Nat.is_lt(fn, nc), and_r(Bool.not(Nat.is_lt(fo, oc)), Bool.not(Nat.is_lt(fn, nc)), c1))
          +kg = kh_gap(R.split(Nat.sub(fo, oc), ra), R.split(Nat.sub(fn, nc), rb), ls, a, b, ra, rb, oc, nc, fo, fn, ol, nl, ad, rm, y, hra, hrb, lt1, lt2, {==}, {==}, snd({Nat.is_eq(Nat.sub(fo, oc), Nat.sub(fn, nc)) == True{} : Bool}, {KG == Done{y} : RC}, g2))
          +smo = Equal.sym(Maybe<&2, Nat>, R.side_first(os, ol), Some{fo}, hmo)
          +smn = Equal.sym(Maybe<&2, Nat>, R.side_first(ns, nl), Some{fn}, hmn)
          %smo : Both<{Bool.and(Laws.olds_lines(ls, a), Bool.and(Laws.news_lines(ls, b), Bool.and(R.lines_eq(List.take(&2, R.Line, List.drop(&2, R.Line, a, oc), Nat.sub(Maybe.default(&2, Nat, _, 0n), oc)), List.take(&2, R.Line, List.drop(&2, R.Line, b, nc), Nat.sub(Maybe.default(&2, Nat, R.side_first(ns, nl), 0n), nc))), Laws.has_change(ls)))) == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(ol, Maybe.default(&2, Nat, _, 0n))), List.drop(&2, R.Line, b, Nat.add(nl, Maybe.default(&2, Nat, R.side_first(ns, nl), 0n))), Nat.add(ol, Maybe.default(&2, Nat, _, 0n)), Nat.add(nl, Maybe.default(&2, Nat, R.side_first(ns, nl), 0n)), Nat.add(Laws.count_add(ls), ad), Nat.add(Laws.count_rem(ls), rm)} : R.CSt}>
          %smn : Both<{Bool.and(Laws.olds_lines(ls, a), Bool.and(Laws.news_lines(ls, b), Bool.and(R.lines_eq(List.take(&2, R.Line, List.drop(&2, R.Line, a, oc), Nat.sub(fo, oc)), List.take(&2, R.Line, List.drop(&2, R.Line, b, nc), Nat.sub(Maybe.default(&2, Nat, _, 0n), nc))), Laws.has_change(ls)))) == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(ol, fo)), List.drop(&2, R.Line, b, Nat.add(nl, Maybe.default(&2, Nat, _, 0n))), Nat.add(ol, fo), Nat.add(nl, Maybe.default(&2, Nat, _, 0n)), Nat.add(Laws.count_add(ls), ad), Nat.add(Laws.count_rem(ls), rm)} : R.CSt}>
          %hra : Both<{Bool.and(Laws.olds_lines(ls, a), Bool.and(Laws.news_lines(ls, b), Bool.and(R.lines_eq(List.take(&2, R.Line, _, Nat.sub(fo, oc)), List.take(&2, R.Line, List.drop(&2, R.Line, b, nc), Nat.sub(fn, nc))), Laws.has_change(ls)))) == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(ol, fo)), List.drop(&2, R.Line, b, Nat.add(nl, fn)), Nat.add(ol, fo), Nat.add(nl, fn), Nat.add(Laws.count_add(ls), ad), Nat.add(Laws.count_rem(ls), rm)} : R.CSt}>
          %hrb : Both<{Bool.and(Laws.olds_lines(ls, a), Bool.and(Laws.news_lines(ls, b), Bool.and(R.lines_eq(List.take(&2, R.Line, ra, Nat.sub(fo, oc)), List.take(&2, R.Line, _, Nat.sub(fn, nc))), Laws.has_change(ls)))) == True{} : Bool}, {y == R.CSt{List.drop(&2, R.Line, a, Nat.add(ol, fo)), List.drop(&2, R.Line, b, Nat.add(nl, fn)), Nat.add(ol, fo), Nat.add(nl, fn), Nat.add(Laws.count_add(ls), ad), Nat.add(Laws.count_rem(ls), rm)} : R.CSt}>
          kg

def check_sound(hs: List<&2, R.Hunk>, +a: List<&2, R.Line>, +b: List<&2, R.Line>, +ra: List<&2, R.Line>, +rb: List<&2, R.Line>, +oc: Nat, +nc: Nat, +ad: Nat, +rm: Nat, +added: Nat, +removed: Nat, +hra: {ra == List.drop(&2, R.Line, a, oc) : List<&2, R.Line>}, +hrb: {rb == List.drop(&2, R.Line, b, nc) : List<&2, R.Line>}, +h: {R.kend(R.khunks(hs, Done{R.CSt{ra, rb, oc, nc, ad, rm}}), added, removed) == Done{Unit{}} : Result<&2, &2, Nat, Unit>}) -> {Bool.and(Laws.olds(hs, a), Bool.and(Laws.news(hs, b), Bool.and(Laws.gaps(hs, a, b, oc, nc), Bool.and(Laws.all_changed(hs), Bool.and(Nat.is_eq(Laws.hunks_add(hs, ad), added), Nat.is_eq(Laws.hunks_rem(hs, rm), removed)))))) == True{} : Bool}:
  match hs:
    case Nil{}:
      -RU = Result<&2, &2, Nat, Unit>
      +C2 = Bool.and(Nat.is_eq(ad, added), Nat.is_eq(rm, removed))
      +K = {R.guard(Unit, C2, 15n, Done{Unit{}}) : RU}
      +g1 = guard_inv(Unit, R.lines_eq(ra, rb), 14n, K, Unit{}, h)
      +g2 = guard_inv(Unit, C2, 15n, Done{Unit{}}, Unit{}, snd({R.lines_eq(ra, rb) == True{} : Bool}, {K == Done{Unit{}} : RU}, g1))
      +e = Equal.sym(Bool, R.lines_eq(ra, rb), True{}, fst({R.lines_eq(ra, rb) == True{} : Bool}, {K == Done{Unit{}} : RU}, g1))
      %hra : {Bool.and(R.lines_eq(_, List.drop(&2, R.Line, b, nc)), C2) == True{} : Bool}
      %hrb : {Bool.and(R.lines_eq(ra, _), C2) == True{} : Bool}
      %e : {Bool.and(_, C2) == True{} : Bool}
      fst({C2 == True{} : Bool}, {Done{Unit{}} == Done{Unit{}} : RU}, g2)
    case Con{R.Hunk{+os, +ol, +ns, +nl, +ls}, +t}:
      -RC = Result<&2, &2, Nat, R.CSt>
      -RU = Result<&2, &2, Nat, Unit>
      +CS = {R.CSt{List.drop(&2, R.Line, a, Nat.add(ol, Laws.first_or0(os, ol))), List.drop(&2, R.Line, b, Nat.add(nl, Laws.first_or0(ns, nl))), Nat.add(ol, Laws.first_or0(os, ol)), Nat.add(nl, Laws.first_or0(ns, nl)), Nat.add(Laws.count_add(ls), ad), Nat.add(Laws.count_rem(ls), rm)} : R.CSt}
      +x = R.kfirst(R.side_first(os, ol), R.side_first(ns, nl), ol, nl, ls, ra, rb, oc, nc, ad, rm)
      +hx = done_of_khunks(t, x, added, removed, h)
      +y = rval(Nat, R.CSt, x, cst0)
      +hi = kh_first(R.side_first(os, ol), R.side_first(ns, nl), os, ol, ns, nl, ls, a, b, ra, rb, oc, nc, ad, rm, y, {==}, {==}, hra, hrb, hx)
      -FT = {Bool.and(Laws.olds_lines(ls, a), Bool.and(Laws.news_lines(ls, b), Bool.and(R.lines_eq(List.take(&2, R.Line, List.drop(&2, R.Line, a, oc), Nat.sub(Laws.first_or0(os, ol), oc)), List.take(&2, R.Line, List.drop(&2, R.Line, b, nc), Nat.sub(Laws.first_or0(ns, nl), nc))), Laws.has_change(ls)))) == True{} : Bool}
      +e1 = Equal.trans(RC, x, Done{y}, Done{CS}, hx, Equal.cong(R.CSt, RC, z => Done{z}, y, CS, snd(FT, {y == CS : R.CSt}, hi)))
      +h2 = Equal.trans(RU, R.kend(R.khunks(t, Done{CS}), added, removed), R.kend(R.khunks(t, x), added, removed), Done{Unit{}}, Equal.sym(RU, R.kend(R.khunks(t, x), added, removed), R.kend(R.khunks(t, Done{CS}), added, removed), Equal.cong(RC, RU, z => R.kend(R.khunks(t, z), added, removed), x, Done{CS}, e1)), h)
      +ih = check_sound(t, a, b, List.drop(&2, R.Line, a, Nat.add(ol, Laws.first_or0(os, ol))), List.drop(&2, R.Line, b, Nat.add(nl, Laws.first_or0(ns, nl))), Nat.add(ol, Laws.first_or0(os, ol)), Nat.add(nl, Laws.first_or0(ns, nl)), Nat.add(Laws.count_add(ls), ad), Nat.add(Laws.count_rem(ls), rm), added, removed, {==}, {==}, h2)
      +f = fst(FT, {y == CS : R.CSt}, hi)
      +GP = R.lines_eq(List.take(&2, R.Line, List.drop(&2, R.Line, a, oc), Nat.sub(Laws.first_or0(os, ol), oc)), List.take(&2, R.Line, List.drop(&2, R.Line, b, nc), Nat.sub(Laws.first_or0(ns, nl), nc)))
      +q1 = Equal.sym(Bool, Laws.olds_lines(ls, a), True{}, and_l(Laws.olds_lines(ls, a), Bool.and(Laws.news_lines(ls, b), Bool.and(GP, Laws.has_change(ls))), f))
      +f2 = and_r(Laws.olds_lines(ls, a), Bool.and(Laws.news_lines(ls, b), Bool.and(GP, Laws.has_change(ls))), f)
      +q2 = Equal.sym(Bool, Laws.news_lines(ls, b), True{}, and_l(Laws.news_lines(ls, b), Bool.and(GP, Laws.has_change(ls)), f2))
      +f3 = and_r(Laws.news_lines(ls, b), Bool.and(GP, Laws.has_change(ls)), f2)
      +q3 = Equal.sym(Bool, GP, True{}, and_l(GP, Laws.has_change(ls), f3))
      +q4 = Equal.sym(Bool, Laws.has_change(ls), True{}, and_r(GP, Laws.has_change(ls), f3))
      %q1 : {Bool.and(Bool.and(_, Laws.olds(t, a)), Bool.and(Bool.and(Laws.news_lines(ls, b), Laws.news(t, b)), Bool.and(Bool.and(GP, Laws.gaps(t, a, b, Nat.add(ol, Laws.first_or0(os, ol)), Nat.add(nl, Laws.first_or0(ns, nl)))), Bool.and(Bool.and(Laws.has_change(ls), Laws.all_changed(t)), Bool.and(Nat.is_eq(Laws.hunks_add(t, Nat.add(Laws.count_add(ls), ad)), added), Nat.is_eq(Laws.hunks_rem(t, Nat.add(Laws.count_rem(ls), rm)), removed)))))) == True{} : Bool}
      %q2 : {Bool.and(Bool.and(True{}, Laws.olds(t, a)), Bool.and(Bool.and(_, Laws.news(t, b)), Bool.and(Bool.and(GP, Laws.gaps(t, a, b, Nat.add(ol, Laws.first_or0(os, ol)), Nat.add(nl, Laws.first_or0(ns, nl)))), Bool.and(Bool.and(Laws.has_change(ls), Laws.all_changed(t)), Bool.and(Nat.is_eq(Laws.hunks_add(t, Nat.add(Laws.count_add(ls), ad)), added), Nat.is_eq(Laws.hunks_rem(t, Nat.add(Laws.count_rem(ls), rm)), removed)))))) == True{} : Bool}
      %q3 : {Bool.and(Bool.and(True{}, Laws.olds(t, a)), Bool.and(Bool.and(True{}, Laws.news(t, b)), Bool.and(Bool.and(_, Laws.gaps(t, a, b, Nat.add(ol, Laws.first_or0(os, ol)), Nat.add(nl, Laws.first_or0(ns, nl)))), Bool.and(Bool.and(Laws.has_change(ls), Laws.all_changed(t)), Bool.and(Nat.is_eq(Laws.hunks_add(t, Nat.add(Laws.count_add(ls), ad)), added), Nat.is_eq(Laws.hunks_rem(t, Nat.add(Laws.count_rem(ls), rm)), removed)))))) == True{} : Bool}
      %q4 : {Bool.and(Bool.and(True{}, Laws.olds(t, a)), Bool.and(Bool.and(True{}, Laws.news(t, b)), Bool.and(Bool.and(True{}, Laws.gaps(t, a, b, Nat.add(ol, Laws.first_or0(os, ol)), Nat.add(nl, Laws.first_or0(ns, nl)))), Bool.and(Bool.and(_, Laws.all_changed(t)), Bool.and(Nat.is_eq(Laws.hunks_add(t, Nat.add(Laws.count_add(ls), ad)), added), Nat.is_eq(Laws.hunks_rem(t, Nat.add(Laws.count_rem(ls), rm)), removed)))))) == True{} : Bool}
      ih

def Laws.law3_check_hunks_sound(a, b, hs, added, removed, h):
  -L = List<&2, R.Line>
  check_sound(hs, a, b, a, b, 0n, 0n, 0n, 0n, added, removed, Equal.sym(L, List.drop(&2, R.Line, a, 0n), a, drop_zero(R.Line, a)), Equal.sym(L, List.drop(&2, R.Line, b, 0n), b, drop_zero(R.Line, b)), h)

# ================================================================ witnesses (law 1 & law 3)

def add_assoc(+a: Nat, +b: Nat, +c: Nat) -> {Nat.add(Nat.add(a, b), c) == Nat.add(a, Nat.add(b, c)) : Nat}:
  match a:
    case 0n:
      {==}
    case 1n+p:
      +ih = add_assoc(p, b, c)
      %ih : {1n+Nat.add(Nat.add(p, b), c) == 1n+_ : Nat}
      {==}

def add_comm(+a: Nat, +b: Nat) -> {Nat.add(a, b) == Nat.add(b, a) : Nat}:
  match a:
    case 0n:
      Equal.sym(Nat, Nat.add(b, 0n), b, add_zero_r(b))
    case 1n+p:
      +ih = add_comm(p, b)
      +sr = Equal.sym(Nat, Nat.add(b, 1n+p), 1n+Nat.add(b, p), add_succ_r(b, p))
      %sr : {1n+Nat.add(p, b) == _ : Nat}
      %ih : {1n+Nat.add(p, b) == 1n+_ : Nat}
      {==}

def take_drop_app(-A: Data, +xs: List<&2, A>, +k: Nat) -> {List.append(&2, A, List.take(&2, A, xs, k), List.drop(&2, A, xs, k)) == xs : List<&2, A>}:
  match xs:
    case Nil{}:
      match k:
        case 0n:
          {==}
        case 1n+_:
          {==}
    case Con{+h, +t}:
      match k:
        case 0n:
          {==}
        case 1n+p:
          +ih = take_drop_app(A, t, p)
          %ih : {h <> List.append(&2, A, List.take(&2, A, t, p), List.drop(&2, A, t, p)) == h <> _ : List<&2, A>}
          {==}

def rev_append(+xs: List<&2, R.Line>, +ys: List<&2, R.Line>) -> {R.rev(List.append(&2, R.Line, xs, ys)) == List.append(&2, R.Line, R.rev(ys), R.rev(xs)) : List<&2, R.Line>}:
  match xs:
    case Nil{}:
      -L = List<&2, R.Line>
      Equal.sym(L, List.append(&2, R.Line, R.rev(ys), []), R.rev(ys), append_nil(R.Line, R.rev(ys)))
    case Con{+h, +t}:
      -L = List<&2, R.Line>
      +ih = rev_append(t, ys)
      +s1 = Equal.cong(L, L, z => List.append(&2, R.Line, z, [h]), R.rev(List.append(&2, R.Line, t, ys)), List.append(&2, R.Line, R.rev(ys), R.rev(t)), ih)
      +s2 = append_assoc(R.Line, R.rev(ys), R.rev(t), [h])
      Equal.trans(L, List.append(&2, R.Line, R.rev(List.append(&2, R.Line, t, ys)), [h]), List.append(&2, R.Line, List.append(&2, R.Line, R.rev(ys), R.rev(t)), [h]), List.append(&2, R.Line, R.rev(ys), List.append(&2, R.Line, R.rev(t), [h])), s1, s2)

def rev_rev(+xs: List<&2, R.Line>) -> {R.rev(R.rev(xs)) == xs : List<&2, R.Line>}:
  match xs:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      -L = List<&2, R.Line>
      +s1 = rev_append(R.rev(t), [h])
      +ih = rev_rev(t)
      +s2 = Equal.cong(L, L, z => h <> z, R.rev(R.rev(t)), t, ih)
      Equal.trans(L, R.rev(List.append(&2, R.Line, R.rev(t), [h])), h <> R.rev(R.rev(t)), h <> t, s1, s2)

def split_append(+xs: List<&2, R.Line>, +ys: List<&2, R.Line>) -> {R.split(List.length(&2, R.Line, xs), List.append(&2, R.Line, xs, ys)) == Some{R.LL{xs, ys}} : Maybe<&2, R.LL>}:
  match xs:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      +ih = split_append(t, ys)
      Equal.cong(Maybe<&2, R.LL>, Maybe<&2, R.LL>, z => R.split.cons(h, z), R.split(List.length(&2, R.Line, t), List.append(&2, R.Line, t, ys)), Some{R.LL{t, ys}}, ih)

def side_first_header(+n: Nat, +len: Nat) -> {R.side_first(R.header_start(n, len), len) == Some{n} : Maybe<&2, Nat>}:
  match n len:
    case 0n 0n:
      {==}
    case 1n+_ 0n:
      {==}
    case _ 1n+_:
      {==}

def p_split(+p: List<&2, R.Line>, +ctx: Nat) -> {List.append(&2, R.Line, R.rev(List.drop(&2, R.Line, R.rev(p), ctx)), R.rev(List.take(&2, R.Line, R.rev(p), ctx))) == p : List<&2, R.Line>}:
  -L = List<&2, R.Line>
  +d = List.drop(&2, R.Line, R.rev(p), ctx)
  +t = List.take(&2, R.Line, R.rev(p), ctx)
  +s1 = Equal.sym(L, R.rev(List.append(&2, R.Line, t, d)), List.append(&2, R.Line, R.rev(d), R.rev(t)), rev_append(t, d))
  +s2 = Equal.cong(L, L, z => R.rev(z), List.append(&2, R.Line, t, d), R.rev(p), take_drop_app(R.Line, R.rev(p), ctx))
  Equal.trans(L, List.append(&2, R.Line, R.rev(d), R.rev(t)), R.rev(List.append(&2, R.Line, t, d)), p, s1, Equal.trans(L, R.rev(List.append(&2, R.Line, t, d)), R.rev(R.rev(p)), p, s2, rev_rev(p)))

def sp_pre(s: R.Pre3) -> List<&2, R.Line>:
  match s:
    case R.Pre3{p, _, _}:
      p

def sp_ra(s: R.Pre3) -> List<&2, R.Line>:
  match s:
    case R.Pre3{_, r1, _}:
      r1

def sp_rb(s: R.Pre3) -> List<&2, R.Line>:
  match s:
    case R.Pre3{_, _, r2}:
      r2

def strip_pre_step_eq(+eq: Bool, +x: R.Line, +y: R.Line, +at: List<&2, R.Line>, +bt: List<&2, R.Line>, +rec: R.Pre3, +heq: {R.line_eq(x, y) == eq : Bool}, +ha: {at == List.append(&2, R.Line, sp_pre(rec), sp_ra(rec)) : List<&2, R.Line>}, +hb: {bt == List.append(&2, R.Line, sp_pre(rec), sp_rb(rec)) : List<&2, R.Line>}) -> Both<{x <> at == List.append(&2, R.Line, sp_pre(R.strip_pre.step(eq, x, y, at, bt, rec)), sp_ra(R.strip_pre.step(eq, x, y, at, bt, rec))) : List<&2, R.Line>}, {y <> bt == List.append(&2, R.Line, sp_pre(R.strip_pre.step(eq, x, y, at, bt, rec)), sp_rb(R.strip_pre.step(eq, x, y, at, bt, rec))) : List<&2, R.Line>}>:
  match eq:
    case False{}:
      Both{{==}, {==}}
    case True{}:
      match rec:
        case R.Pre3{+p, +r1, +r2}:
          -L = List<&2, R.Line>
          +ex = Equal.sym(R.Line, x, y, line_eq_true(x, y, heq))
          +ea = Equal.cong(L, L, z => x <> z, at, List.append(&2, R.Line, p, r1), ha)
          +eb1 = Equal.cong(L, L, z => y <> z, bt, List.append(&2, R.Line, p, r2), hb)
          +eb2 = Equal.cong(R.Line, L, z => z <> List.append(&2, R.Line, p, r2), y, x, ex)
          Both{ea, Equal.trans(L, y <> bt, y <> List.append(&2, R.Line, p, r2), x <> List.append(&2, R.Line, p, r2), eb1, eb2)}

def strip_pre_eq(+a: List<&2, R.Line>, +b: List<&2, R.Line>) -> Both<{a == List.append(&2, R.Line, sp_pre(R.strip_pre(a, b)), sp_ra(R.strip_pre(a, b))) : List<&2, R.Line>}, {b == List.append(&2, R.Line, sp_pre(R.strip_pre(a, b)), sp_rb(R.strip_pre(a, b))) : List<&2, R.Line>}>:
  match a b:
    case Nil{} Nil{}:
      Both{{==}, {==}}
    case Nil{} Con{_, _}:
      Both{{==}, {==}}
    case Con{_, _} Nil{}:
      Both{{==}, {==}}
    case Con{+x, +at} Con{+y, +bt}:
      -L = List<&2, R.Line>
      +ih = strip_pre_eq(at, bt)
      -P = {at == List.append(&2, R.Line, sp_pre(R.strip_pre(at, bt)), sp_ra(R.strip_pre(at, bt))) : L}
      -Q = {bt == List.append(&2, R.Line, sp_pre(R.strip_pre(at, bt)), sp_rb(R.strip_pre(at, bt))) : L}
      strip_pre_step_eq(R.line_eq(x, y), x, y, at, bt, R.strip_pre(at, bt), {==}, fst(P, Q, ih), snd(P, Q, ih))

def lines_eq_false_ne(+x: List<&2, R.Line>, +y: List<&2, R.Line>, +h: {R.lines_eq(x, y) == False{} : Bool}, +eq: {x == y : List<&2, R.Line>}) -> Empty:
  +s = Equal.cong(List<&2, R.Line>, Bool, z => R.lines_eq(x, z), x, y, eq)
  +t = Equal.trans(Bool, True{}, R.lines_eq(x, x), False{}, Equal.sym(Bool, R.lines_eq(x, x), True{}, lines_eq_refl(x)), Equal.trans(Bool, R.lines_eq(x, x), R.lines_eq(x, y), False{}, s, h))
  true_ne_false(t)

def lines_eq_false_mid(+b: Bool, +p: List<&2, R.Line>, +q: List<&2, R.Line>, +ra: List<&2, R.Line>, +rb: List<&2, R.Line>, +xr: List<&2, R.Line>, +yr: List<&2, R.Line>, +hb: {R.lines_eq(R.rev(xr), R.rev(yr)) == b : Bool}, +hne: {R.lines_eq(List.append(&2, R.Line, p, ra), List.append(&2, R.Line, p, rb)) == False{} : Bool}, +da: {ra == List.append(&2, R.Line, R.rev(xr), R.rev(q)) : List<&2, R.Line>}, +db: {rb == List.append(&2, R.Line, R.rev(yr), R.rev(q)) : List<&2, R.Line>}) -> {R.lines_eq(R.rev(xr), R.rev(yr)) == False{} : Bool}:
  match b:
    case False{}:
      hb
    case True{}:
      -L = List<&2, R.Line>
      +eq = lines_eq_true(R.rev(xr), R.rev(yr), hb)
      +eb = Equal.sym(L, rb, List.append(&2, R.Line, R.rev(yr), R.rev(q)), db)
      +eqab = Equal.trans(L, List.append(&2, R.Line, p, ra), List.append(&2, R.Line, p, List.append(&2, R.Line, R.rev(xr), R.rev(q))), List.append(&2, R.Line, p, rb), Equal.cong(L, L, z => List.append(&2, R.Line, p, z), ra, List.append(&2, R.Line, R.rev(xr), R.rev(q)), da), Equal.trans(L, List.append(&2, R.Line, p, List.append(&2, R.Line, R.rev(xr), R.rev(q))), List.append(&2, R.Line, p, List.append(&2, R.Line, R.rev(yr), R.rev(q))), List.append(&2, R.Line, p, rb), Equal.cong(L, L, z => List.append(&2, R.Line, p, List.append(&2, R.Line, z, R.rev(q))), R.rev(xr), R.rev(yr), eq), Equal.cong(L, L, z => List.append(&2, R.Line, p, z), List.append(&2, R.Line, R.rev(yr), R.rev(q)), rb, eb)))
      absurd({R.lines_eq(R.rev(xr), R.rev(yr)) == False{} : Bool}, lines_eq_false_ne(List.append(&2, R.Line, p, ra), List.append(&2, R.Line, p, rb), hne, eqab))

def not_both_nil(+x: List<&2, R.Line>, +y: List<&2, R.Line>, +h: {R.lines_eq(x, y) == False{} : Bool}) -> {Bool.or(R.nonempty(R.Line, x), R.nonempty(R.Line, y)) == True{} : Bool}:
  match x y:
    case Nil{} Nil{}:
      absurd({False{} == True{} : Bool}, true_ne_false(h))
    case Nil{} Con{_, _}:
      {==}
    case Con{_, _} Nil{}:
      {==}
    case Con{_, _} Con{_, _}:
      {==}

def count_old_app(+xs: List<&2, R.DLine>, +ys: List<&2, R.DLine>) -> {R.count_old(List.append(&2, R.DLine, xs, ys)) == Nat.add(R.count_old(xs), R.count_old(ys)) : Nat}:
  match xs:
    case Nil{}:
      {==}
    case Con{R.DLine{k, _, _, _}, +t}:
      match k:
        case R.Add{}:
          count_old_app(t, ys)
        case R.Ctx{}:
          +ih = count_old_app(t, ys)
          %ih : {1n+R.count_old(List.append(&2, R.DLine, t, ys)) == 1n+_ : Nat}
          {==}
        case R.Rem{}:
          +ih = count_old_app(t, ys)
          %ih : {1n+R.count_old(List.append(&2, R.DLine, t, ys)) == 1n+_ : Nat}
          {==}

def count_new_app(+xs: List<&2, R.DLine>, +ys: List<&2, R.DLine>) -> {R.count_new(List.append(&2, R.DLine, xs, ys)) == Nat.add(R.count_new(xs), R.count_new(ys)) : Nat}:
  match xs:
    case Nil{}:
      {==}
    case Con{R.DLine{k, _, _, _}, +t}:
      match k:
        case R.Rem{}:
          count_new_app(t, ys)
        case R.Ctx{}:
          +ih = count_new_app(t, ys)
          %ih : {1n+R.count_new(List.append(&2, R.DLine, t, ys)) == 1n+_ : Nat}
          {==}
        case R.Add{}:
          +ih = count_new_app(t, ys)
          %ih : {1n+R.count_new(List.append(&2, R.DLine, t, ys)) == 1n+_ : Nat}
          {==}

def count_old_ctx(+u: List<&2, R.Line>, +o: Nat, +n: Nat) -> {R.count_old(R.mk_ctx(u, o, n)) == List.length(&2, R.Line, u) : Nat}:
  match u:
    case Nil{}:
      {==}
    case Con{_, +t}:
      +ih = count_old_ctx(t, 1n+o, 1n+n)
      %ih : {1n+R.count_old(R.mk_ctx(t, 1n+o, 1n+n)) == 1n+_ : Nat}
      {==}

def count_old_rem(+u: List<&2, R.Line>, +o: Nat) -> {R.count_old(R.mk_rem(u, o)) == List.length(&2, R.Line, u) : Nat}:
  match u:
    case Nil{}:
      {==}
    case Con{_, +t}:
      +ih = count_old_rem(t, 1n+o)
      %ih : {1n+R.count_old(R.mk_rem(t, 1n+o)) == 1n+_ : Nat}
      {==}

def count_old_add(+u: List<&2, R.Line>, +n: Nat) -> {R.count_old(R.mk_add(u, n)) == 0n : Nat}:
  match u:
    case Nil{}:
      {==}
    case Con{_, +t}:
      count_old_add(t, 1n+n)

def count_new_ctx(+u: List<&2, R.Line>, +o: Nat, +n: Nat) -> {R.count_new(R.mk_ctx(u, o, n)) == List.length(&2, R.Line, u) : Nat}:
  match u:
    case Nil{}:
      {==}
    case Con{_, +t}:
      +ih = count_new_ctx(t, 1n+o, 1n+n)
      %ih : {1n+R.count_new(R.mk_ctx(t, 1n+o, 1n+n)) == 1n+_ : Nat}
      {==}

def count_new_rem(+u: List<&2, R.Line>, +o: Nat) -> {R.count_new(R.mk_rem(u, o)) == 0n : Nat}:
  match u:
    case Nil{}:
      {==}
    case Con{_, +t}:
      count_new_rem(t, 1n+o)

def count_new_add(+u: List<&2, R.Line>, +n: Nat) -> {R.count_new(R.mk_add(u, n)) == List.length(&2, R.Line, u) : Nat}:
  match u:
    case Nil{}:
      {==}
    case Con{_, +t}:
      +ih = count_new_add(t, 1n+n)
      %ih : {1n+R.count_new(R.mk_add(t, 1n+n)) == 1n+_ : Nat}
      {==}

def lines_go_app(+xs: List<&2, R.DLine>, +ys: List<&2, R.DLine>, +st: Result<&2, &2, R.AErr, R.LSt>) -> {R.lines_go(List.append(&2, R.DLine, xs, ys), st) == R.lines_go(ys, R.lines_go(xs, st)) : Result<&2, &2, R.AErr, R.LSt>}:
  match xs:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      lines_go_app(t, ys, R.line_step(st, h))

def lines_go_ctx(+u: List<&2, R.Line>, +o: Nat, +n: Nat, +out: List<&2, R.Line>, +r: List<&2, R.Line>, +cons: Nat) -> {R.lines_go(R.mk_ctx(u, o, n), Done{R.LSt{out, List.append(&2, R.Line, u, r), o, cons}}) == Done{R.LSt{List.append(&2, R.Line, out, u), r, Nat.add(List.length(&2, R.Line, u), o), Nat.add(List.length(&2, R.Line, u), cons)}} : Result<&2, &2, R.AErr, R.LSt>}:
  match u:
    case Nil{}:
      -M = Result<&2, &2, R.AErr, R.LSt>
      -L = List<&2, R.Line>
      +eo = Equal.sym(L, List.append(&2, R.Line, out, []), out, append_nil(R.Line, out))
      %eo : {Done{R.LSt{out, r, o, cons}} == Done{R.LSt{_, r, o, cons}} : M}
      {==}
    case Con{+h, +t}:
      -M = Result<&2, &2, R.AErr, R.LSt>
      -L = List<&2, R.Line>
      +eq1 = Equal.sym(Bool, Nat.is_eq(1n+o, 1n+o), True{}, nat_eq_refl(1n+o))
      +eq2 = Equal.sym(Bool, R.line_eq(h, h), True{}, line_eq_refl(h))
      +ih = lines_go_ctx(t, 1n+o, 1n+n, List.append(&2, R.Line, out, [h]), r, 1n+cons)
      +ao = append_assoc(R.Line, out, [h], t)
      +so = add_succ_r(List.length(&2, R.Line, t), o)
      +sc = add_succ_r(List.length(&2, R.Line, t), cons)
      +s2 = Equal.cong(L, M, z => Done{R.LSt{z, r, Nat.add(List.length(&2, R.Line, t), 1n+o), Nat.add(List.length(&2, R.Line, t), 1n+cons)}}, List.append(&2, R.Line, List.append(&2, R.Line, out, [h]), t), List.append(&2, R.Line, out, h <> t), ao)
      +s3 = Equal.cong(Nat, M, z => Done{R.LSt{List.append(&2, R.Line, out, h <> t), r, z, Nat.add(List.length(&2, R.Line, t), 1n+cons)}}, Nat.add(List.length(&2, R.Line, t), 1n+o), 1n+Nat.add(List.length(&2, R.Line, t), o), so)
      +s4 = Equal.cong(Nat, M, z => Done{R.LSt{List.append(&2, R.Line, out, h <> t), r, 1n+Nat.add(List.length(&2, R.Line, t), o), z}}, Nat.add(List.length(&2, R.Line, t), 1n+cons), 1n+Nat.add(List.length(&2, R.Line, t), cons), sc)
      +rhs = Equal.trans(M, R.lines_go(R.mk_ctx(t, 1n+o, 1n+n), Done{R.LSt{List.append(&2, R.Line, out, [h]), List.append(&2, R.Line, t, r), 1n+o, 1n+cons}}), Done{R.LSt{List.append(&2, R.Line, List.append(&2, R.Line, out, [h]), t), r, Nat.add(List.length(&2, R.Line, t), 1n+o), Nat.add(List.length(&2, R.Line, t), 1n+cons)}}, Done{R.LSt{List.append(&2, R.Line, out, h <> t), r, 1n+Nat.add(List.length(&2, R.Line, t), o), 1n+Nat.add(List.length(&2, R.Line, t), cons)}}, ih, Equal.trans(M, Done{R.LSt{List.append(&2, R.Line, List.append(&2, R.Line, out, [h]), t), r, Nat.add(List.length(&2, R.Line, t), 1n+o), Nat.add(List.length(&2, R.Line, t), 1n+cons)}}, Done{R.LSt{List.append(&2, R.Line, out, h <> t), r, Nat.add(List.length(&2, R.Line, t), 1n+o), Nat.add(List.length(&2, R.Line, t), 1n+cons)}}, Done{R.LSt{List.append(&2, R.Line, out, h <> t), r, 1n+Nat.add(List.length(&2, R.Line, t), o), 1n+Nat.add(List.length(&2, R.Line, t), cons)}}, s2, Equal.trans(M, Done{R.LSt{List.append(&2, R.Line, out, h <> t), r, Nat.add(List.length(&2, R.Line, t), 1n+o), Nat.add(List.length(&2, R.Line, t), 1n+cons)}}, Done{R.LSt{List.append(&2, R.Line, out, h <> t), r, 1n+Nat.add(List.length(&2, R.Line, t), o), Nat.add(List.length(&2, R.Line, t), 1n+cons)}}, Done{R.LSt{List.append(&2, R.Line, out, h <> t), r, 1n+Nat.add(List.length(&2, R.Line, t), o), 1n+Nat.add(List.length(&2, R.Line, t), cons)}}, s3, s4)))
      %eq1 : {R.lines_go(R.mk_ctx(t, 1n+o, 1n+n), R.old_no_ok(_, True{}, h, out, h <> List.append(&2, R.Line, t, r), o, cons)) == Done{R.LSt{List.append(&2, R.Line, out, h <> t), r, 1n+Nat.add(List.length(&2, R.Line, t), o), 1n+Nat.add(List.length(&2, R.Line, t), cons)}} : M}
      %eq2 : {R.lines_go(R.mk_ctx(t, 1n+o, 1n+n), R.old_eq(_, True{}, h, out, List.append(&2, R.Line, t, r), o, cons)) == Done{R.LSt{List.append(&2, R.Line, out, h <> t), r, 1n+Nat.add(List.length(&2, R.Line, t), o), 1n+Nat.add(List.length(&2, R.Line, t), cons)}} : M}
      rhs

def lines_go_rem(+x: List<&2, R.Line>, +o: Nat, +out: List<&2, R.Line>, +r: List<&2, R.Line>, +cons: Nat) -> {R.lines_go(R.mk_rem(x, o), Done{R.LSt{out, List.append(&2, R.Line, x, r), o, cons}}) == Done{R.LSt{out, r, Nat.add(List.length(&2, R.Line, x), o), Nat.add(List.length(&2, R.Line, x), cons)}} : Result<&2, &2, R.AErr, R.LSt>}:
  match x:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      -M = Result<&2, &2, R.AErr, R.LSt>
      +eq1 = Equal.sym(Bool, Nat.is_eq(1n+o, 1n+o), True{}, nat_eq_refl(1n+o))
      +eq2 = Equal.sym(Bool, R.line_eq(h, h), True{}, line_eq_refl(h))
      +ih = lines_go_rem(t, 1n+o, out, r, 1n+cons)
      +so = add_succ_r(List.length(&2, R.Line, t), o)
      +sc = add_succ_r(List.length(&2, R.Line, t), cons)
      +s2 = Equal.cong(Nat, M, z => Done{R.LSt{out, r, z, Nat.add(List.length(&2, R.Line, t), 1n+cons)}}, Nat.add(List.length(&2, R.Line, t), 1n+o), 1n+Nat.add(List.length(&2, R.Line, t), o), so)
      +s3 = Equal.cong(Nat, M, z => Done{R.LSt{out, r, 1n+Nat.add(List.length(&2, R.Line, t), o), z}}, Nat.add(List.length(&2, R.Line, t), 1n+cons), 1n+Nat.add(List.length(&2, R.Line, t), cons), sc)
      +rhs = Equal.trans(M, R.lines_go(R.mk_rem(t, 1n+o), Done{R.LSt{out, List.append(&2, R.Line, t, r), 1n+o, 1n+cons}}), Done{R.LSt{out, r, Nat.add(List.length(&2, R.Line, t), 1n+o), Nat.add(List.length(&2, R.Line, t), 1n+cons)}}, Done{R.LSt{out, r, 1n+Nat.add(List.length(&2, R.Line, t), o), 1n+Nat.add(List.length(&2, R.Line, t), cons)}}, ih, Equal.trans(M, Done{R.LSt{out, r, Nat.add(List.length(&2, R.Line, t), 1n+o), Nat.add(List.length(&2, R.Line, t), 1n+cons)}}, Done{R.LSt{out, r, 1n+Nat.add(List.length(&2, R.Line, t), o), Nat.add(List.length(&2, R.Line, t), 1n+cons)}}, Done{R.LSt{out, r, 1n+Nat.add(List.length(&2, R.Line, t), o), 1n+Nat.add(List.length(&2, R.Line, t), cons)}}, s2, s3))
      %eq1 : {R.lines_go(R.mk_rem(t, 1n+o), R.old_no_ok(_, False{}, h, out, h <> List.append(&2, R.Line, t, r), o, cons)) == Done{R.LSt{out, r, 1n+Nat.add(List.length(&2, R.Line, t), o), 1n+Nat.add(List.length(&2, R.Line, t), cons)}} : M}
      %eq2 : {R.lines_go(R.mk_rem(t, 1n+o), R.old_eq(_, False{}, h, out, List.append(&2, R.Line, t, r), o, cons)) == Done{R.LSt{out, r, 1n+Nat.add(List.length(&2, R.Line, t), o), 1n+Nat.add(List.length(&2, R.Line, t), cons)}} : M}
      rhs

def lines_go_add(+y: List<&2, R.Line>, +n: Nat, +out: List<&2, R.Line>, +r: List<&2, R.Line>, +cur: Nat, +cons: Nat) -> {R.lines_go(R.mk_add(y, n), Done{R.LSt{out, r, cur, cons}}) == Done{R.LSt{List.append(&2, R.Line, out, y), r, cur, cons}} : Result<&2, &2, R.AErr, R.LSt>}:
  match y:
    case Nil{}:
      -M = Result<&2, &2, R.AErr, R.LSt>
      -L = List<&2, R.Line>
      +eo = Equal.sym(L, List.append(&2, R.Line, out, []), out, append_nil(R.Line, out))
      %eo : {Done{R.LSt{out, r, cur, cons}} == Done{R.LSt{_, r, cur, cons}} : M}
      {==}
    case Con{+h, +t}:
      -M = Result<&2, &2, R.AErr, R.LSt>
      -L = List<&2, R.Line>
      +ih = lines_go_add(t, 1n+n, List.append(&2, R.Line, out, [h]), r, cur, cons)
      +ao = append_assoc(R.Line, out, [h], t)
      +s2 = Equal.cong(L, M, z => Done{R.LSt{z, r, cur, cons}}, List.append(&2, R.Line, List.append(&2, R.Line, out, [h]), t), List.append(&2, R.Line, out, h <> t), ao)
      Equal.trans(M, R.lines_go(R.mk_add(t, 1n+n), Done{R.LSt{List.append(&2, R.Line, out, [h]), r, cur, cons}}), Done{R.LSt{List.append(&2, R.Line, List.append(&2, R.Line, out, [h]), t), r, cur, cons}}, Done{R.LSt{List.append(&2, R.Line, out, h <> t), r, cur, cons}}, ih, s2)

def one_hunk_count_old(+p2: List<&2, R.Line>, +x: List<&2, R.Line>, +y: List<&2, R.Line>, +t2: List<&2, R.Line>, +n1: Nat, +np: Nat) -> {R.count_old(List.append(&2, R.DLine, R.mk_ctx(p2, n1, n1), List.append(&2, R.DLine, R.mk_rem(x, np), List.append(&2, R.DLine, R.mk_add(y, np), R.mk_ctx(t2, Nat.add(List.length(&2, R.Line, x), np), Nat.add(List.length(&2, R.Line, y), np)))))) == Nat.add(List.length(&2, R.Line, t2), Nat.add(List.length(&2, R.Line, x), Nat.add(List.length(&2, R.Line, p2), 0n))) : Nat}:
  +c1 = R.mk_ctx(p2, n1, n1)
  +c2 = R.mk_rem(x, np)
  +c3 = R.mk_add(y, np)
  +c4 = R.mk_ctx(t2, Nat.add(List.length(&2, R.Line, x), np), Nat.add(List.length(&2, R.Line, y), np))
  +lp = List.length(&2, R.Line, p2)
  +lx = List.length(&2, R.Line, x)
  +lt = List.length(&2, R.Line, t2)
  +a1 = count_old_app(c1, List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)))
  +a2 = count_old_app(c2, List.append(&2, R.DLine, c3, c4))
  +a3 = count_old_app(c3, c4)
  +b1 = count_old_ctx(p2, n1, n1)
  +b2 = count_old_rem(x, np)
  +b3 = count_old_add(y, np)
  +b4 = count_old_ctx(t2, Nat.add(lx, np), Nat.add(List.length(&2, R.Line, y), np))
  +e3 = Equal.trans(Nat, R.count_old(List.append(&2, R.DLine, c3, c4)), Nat.add(R.count_old(c3), R.count_old(c4)), lt, a3, Equal.trans(Nat, Nat.add(R.count_old(c3), R.count_old(c4)), Nat.add(0n, R.count_old(c4)), lt, Equal.cong(Nat, Nat, z => Nat.add(z, R.count_old(c4)), R.count_old(c3), 0n, b3), b4))
  +e2 = Equal.trans(Nat, R.count_old(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4))), Nat.add(R.count_old(c2), R.count_old(List.append(&2, R.DLine, c3, c4))), Nat.add(lx, lt), a2, Equal.trans(Nat, Nat.add(R.count_old(c2), R.count_old(List.append(&2, R.DLine, c3, c4))), Nat.add(lx, R.count_old(List.append(&2, R.DLine, c3, c4))), Nat.add(lx, lt), Equal.cong(Nat, Nat, z => Nat.add(z, R.count_old(List.append(&2, R.DLine, c3, c4))), R.count_old(c2), lx, b2), Equal.cong(Nat, Nat, z => Nat.add(lx, z), R.count_old(List.append(&2, R.DLine, c3, c4)), lt, e3)))
  +e1 = Equal.trans(Nat, R.count_old(List.append(&2, R.DLine, c1, List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)))), Nat.add(R.count_old(c1), R.count_old(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)))), Nat.add(lp, Nat.add(lx, lt)), a1, Equal.trans(Nat, Nat.add(R.count_old(c1), R.count_old(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)))), Nat.add(lp, R.count_old(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)))), Nat.add(lp, Nat.add(lx, lt)), Equal.cong(Nat, Nat, z => Nat.add(z, R.count_old(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)))), R.count_old(c1), lp, b1), Equal.cong(Nat, Nat, z => Nat.add(lp, z), R.count_old(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4))), Nat.add(lx, lt), e2)))
  # Reorder lp + (lx + lt) == lt + (lx + (lp + 0))
  +r1 = Equal.cong(Nat, Nat, z => Nat.add(lp, z), Nat.add(lx, lt), Nat.add(lt, lx), add_comm(lx, lt))
  +r2 = Equal.sym(Nat, Nat.add(Nat.add(lp, lt), lx), Nat.add(lp, Nat.add(lt, lx)), add_assoc(lp, lt, lx))
  +r3 = Equal.cong(Nat, Nat, z => Nat.add(z, lx), Nat.add(lp, lt), Nat.add(lt, lp), add_comm(lp, lt))
  +r4 = add_assoc(lt, lp, lx)
  +r5 = Equal.cong(Nat, Nat, z => Nat.add(lt, z), Nat.add(lp, lx), Nat.add(lx, lp), add_comm(lp, lx))
  +r6 = Equal.cong(Nat, Nat, z => Nat.add(lt, Nat.add(lx, z)), lp, Nat.add(lp, 0n), Equal.sym(Nat, Nat.add(lp, 0n), lp, add_zero_r(lp)))
  +rr = Equal.trans(Nat, Nat.add(lp, Nat.add(lx, lt)), Nat.add(lp, Nat.add(lt, lx)), Nat.add(lt, Nat.add(lx, Nat.add(lp, 0n))), r1, Equal.trans(Nat, Nat.add(lp, Nat.add(lt, lx)), Nat.add(Nat.add(lp, lt), lx), Nat.add(lt, Nat.add(lx, Nat.add(lp, 0n))), r2, Equal.trans(Nat, Nat.add(Nat.add(lp, lt), lx), Nat.add(Nat.add(lt, lp), lx), Nat.add(lt, Nat.add(lx, Nat.add(lp, 0n))), r3, Equal.trans(Nat, Nat.add(Nat.add(lt, lp), lx), Nat.add(lt, Nat.add(lp, lx)), Nat.add(lt, Nat.add(lx, Nat.add(lp, 0n))), r4, Equal.trans(Nat, Nat.add(lt, Nat.add(lp, lx)), Nat.add(lt, Nat.add(lx, lp)), Nat.add(lt, Nat.add(lx, Nat.add(lp, 0n))), r5, r6)))))
  Equal.trans(Nat, R.count_old(List.append(&2, R.DLine, c1, List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)))), Nat.add(lp, Nat.add(lx, lt)), Nat.add(lt, Nat.add(lx, Nat.add(lp, 0n))), e1, rr)

def one_hunk_count_new(+p2: List<&2, R.Line>, +x: List<&2, R.Line>, +y: List<&2, R.Line>, +t2: List<&2, R.Line>, +n1: Nat, +np: Nat) -> {R.count_new(List.append(&2, R.DLine, R.mk_ctx(p2, n1, n1), List.append(&2, R.DLine, R.mk_rem(x, np), List.append(&2, R.DLine, R.mk_add(y, np), R.mk_ctx(t2, Nat.add(List.length(&2, R.Line, x), np), Nat.add(List.length(&2, R.Line, y), np)))))) == Nat.add(List.length(&2, R.Line, t2), Nat.add(List.length(&2, R.Line, y), Nat.add(List.length(&2, R.Line, p2), 0n))) : Nat}:
  +c1 = R.mk_ctx(p2, n1, n1)
  +c2 = R.mk_rem(x, np)
  +c3 = R.mk_add(y, np)
  +c4 = R.mk_ctx(t2, Nat.add(List.length(&2, R.Line, x), np), Nat.add(List.length(&2, R.Line, y), np))
  +lp = List.length(&2, R.Line, p2)
  +ly = List.length(&2, R.Line, y)
  +lt = List.length(&2, R.Line, t2)
  +a1 = count_new_app(c1, List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)))
  +a2 = count_new_app(c2, List.append(&2, R.DLine, c3, c4))
  +a3 = count_new_app(c3, c4)
  +b1 = count_new_ctx(p2, n1, n1)
  +b2 = count_new_rem(x, np)
  +b3 = count_new_add(y, np)
  +b4 = count_new_ctx(t2, Nat.add(List.length(&2, R.Line, x), np), Nat.add(ly, np))
  +e3 = Equal.trans(Nat, R.count_new(List.append(&2, R.DLine, c3, c4)), Nat.add(R.count_new(c3), R.count_new(c4)), Nat.add(ly, lt), a3, Equal.trans(Nat, Nat.add(R.count_new(c3), R.count_new(c4)), Nat.add(ly, R.count_new(c4)), Nat.add(ly, lt), Equal.cong(Nat, Nat, z => Nat.add(z, R.count_new(c4)), R.count_new(c3), ly, b3), Equal.cong(Nat, Nat, z => Nat.add(ly, z), R.count_new(c4), lt, b4)))
  +e2 = Equal.trans(Nat, R.count_new(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4))), Nat.add(R.count_new(c2), R.count_new(List.append(&2, R.DLine, c3, c4))), Nat.add(ly, lt), a2, Equal.trans(Nat, Nat.add(R.count_new(c2), R.count_new(List.append(&2, R.DLine, c3, c4))), Nat.add(0n, R.count_new(List.append(&2, R.DLine, c3, c4))), Nat.add(ly, lt), Equal.cong(Nat, Nat, z => Nat.add(z, R.count_new(List.append(&2, R.DLine, c3, c4))), R.count_new(c2), 0n, b2), e3))
  +e1 = Equal.trans(Nat, R.count_new(List.append(&2, R.DLine, c1, List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)))), Nat.add(R.count_new(c1), R.count_new(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)))), Nat.add(lp, Nat.add(ly, lt)), a1, Equal.trans(Nat, Nat.add(R.count_new(c1), R.count_new(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)))), Nat.add(lp, R.count_new(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)))), Nat.add(lp, Nat.add(ly, lt)), Equal.cong(Nat, Nat, z => Nat.add(z, R.count_new(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)))), R.count_new(c1), lp, b1), Equal.cong(Nat, Nat, z => Nat.add(lp, z), R.count_new(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4))), Nat.add(ly, lt), e2)))
  +r1 = Equal.cong(Nat, Nat, z => Nat.add(lp, z), Nat.add(ly, lt), Nat.add(lt, ly), add_comm(ly, lt))
  +r2 = Equal.sym(Nat, Nat.add(Nat.add(lp, lt), ly), Nat.add(lp, Nat.add(lt, ly)), add_assoc(lp, lt, ly))
  +r3 = Equal.cong(Nat, Nat, z => Nat.add(z, ly), Nat.add(lp, lt), Nat.add(lt, lp), add_comm(lp, lt))
  +r4 = add_assoc(lt, lp, ly)
  +r5 = Equal.cong(Nat, Nat, z => Nat.add(lt, z), Nat.add(lp, ly), Nat.add(ly, lp), add_comm(lp, ly))
  +r6 = Equal.cong(Nat, Nat, z => Nat.add(lt, Nat.add(ly, z)), lp, Nat.add(lp, 0n), Equal.sym(Nat, Nat.add(lp, 0n), lp, add_zero_r(lp)))
  +rr = Equal.trans(Nat, Nat.add(lp, Nat.add(ly, lt)), Nat.add(lp, Nat.add(lt, ly)), Nat.add(lt, Nat.add(ly, Nat.add(lp, 0n))), r1, Equal.trans(Nat, Nat.add(lp, Nat.add(lt, ly)), Nat.add(Nat.add(lp, lt), ly), Nat.add(lt, Nat.add(ly, Nat.add(lp, 0n))), r2, Equal.trans(Nat, Nat.add(Nat.add(lp, lt), ly), Nat.add(Nat.add(lt, lp), ly), Nat.add(lt, Nat.add(ly, Nat.add(lp, 0n))), r3, Equal.trans(Nat, Nat.add(Nat.add(lt, lp), ly), Nat.add(lt, Nat.add(lp, ly)), Nat.add(lt, Nat.add(ly, Nat.add(lp, 0n))), r4, Equal.trans(Nat, Nat.add(lt, Nat.add(lp, ly)), Nat.add(lt, Nat.add(ly, lp)), Nat.add(lt, Nat.add(ly, Nat.add(lp, 0n))), r5, r6)))))
  Equal.trans(Nat, R.count_new(List.append(&2, R.DLine, c1, List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)))), Nat.add(lp, Nat.add(ly, lt)), Nat.add(lt, Nat.add(ly, Nat.add(lp, 0n))), e1, rr)

def mk_one_ls(+p2: List<&2, R.Line>, +x: List<&2, R.Line>, +y: List<&2, R.Line>, +t2: List<&2, R.Line>, +n1: Nat, +np: Nat) -> List<&2, R.DLine>:
  List.append(&2, R.DLine, R.mk_ctx(p2, n1, n1), List.append(&2, R.DLine, R.mk_rem(x, np), List.append(&2, R.DLine, R.mk_add(y, np), R.mk_ctx(t2, Nat.add(List.length(&2, R.Line, x), np), Nat.add(List.length(&2, R.Line, y), np)))))

def mk_one_hunk(+p1: List<&2, R.Line>, +p2: List<&2, R.Line>, +x: List<&2, R.Line>, +y: List<&2, R.Line>, +t2: List<&2, R.Line>) -> R.Hunk:
  +n1 = List.length(&2, R.Line, p1)
  +np = Nat.add(List.length(&2, R.Line, p2), n1)
  +ls = mk_one_ls(p2, x, y, t2, n1, np)
  R.Hunk{R.header_start(n1, R.count_old(ls)), R.count_old(ls), R.header_start(n1, R.count_new(ls)), R.count_new(ls), ls}

def apply_one_hunk_parts(+p1: List<&2, R.Line>, +p2: List<&2, R.Line>, +x: List<&2, R.Line>, +y: List<&2, R.Line>, +t2: List<&2, R.Line>, +t3: List<&2, R.Line>) -> {R.apply([mk_one_hunk(p1, p2, x, y, t2)], List.append(&2, R.Line, p1, List.append(&2, R.Line, p2, List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3))))) == Done{List.append(&2, R.Line, List.append(&2, R.Line, List.append(&2, R.Line, List.append(&2, R.Line, p1, p2), y), t2), t3)} : Result<&2, &2, R.AErr, List<&2, R.Line>>}:
  -L = List<&2, R.Line>
  -M = Result<&2, &2, R.AErr, R.LSt>
  -O = Result<&2, &2, R.AErr, L>
  +n1 = List.length(&2, R.Line, p1)
  +lp = List.length(&2, R.Line, p2)
  +lx = List.length(&2, R.Line, x)
  +ly = List.length(&2, R.Line, y)
  +lt = List.length(&2, R.Line, t2)
  +np = Nat.add(lp, n1)
  +c1 = R.mk_ctx(p2, n1, n1)
  +c2 = R.mk_rem(x, np)
  +c3 = R.mk_add(y, np)
  +c4 = R.mk_ctx(t2, Nat.add(lx, np), Nat.add(ly, np))
  +ls = List.append(&2, R.DLine, c1, List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)))
  +ol = R.count_old(ls)
  +r = List.append(&2, R.Line, p2, List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3)))
  +k1 = Nat.add(lp, 0n)
  +k2 = Nat.add(lx, k1)
  +k3 = Nat.add(lt, k2)
  +out1 = List.append(&2, R.Line, p1, p2)
  +out2 = List.append(&2, R.Line, out1, y)
  +out3 = List.append(&2, R.Line, out2, t2)
  +st0: M = Done{R.LSt{p1, r, n1, 0n}}
  +st1: M = Done{R.LSt{out1, List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3)), np, k1}}
  +st2: M = Done{R.LSt{out1, List.append(&2, R.Line, t2, t3), Nat.add(lx, np), k2}}
  +st3: M = Done{R.LSt{out2, List.append(&2, R.Line, t2, t3), Nat.add(lx, np), k2}}
  +st4: M = Done{R.LSt{out3, t3, Nat.add(lt, Nat.add(lx, np)), k3}}
  +g1 = lines_go_app(c1, List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)), st0)
  +g2 = Equal.cong(M, M, z => R.lines_go(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)), z), R.lines_go(c1, st0), st1, lines_go_ctx(p2, n1, n1, p1, List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3)), 0n))
  +g3 = lines_go_app(c2, List.append(&2, R.DLine, c3, c4), st1)
  +g4 = Equal.cong(M, M, z => R.lines_go(List.append(&2, R.DLine, c3, c4), z), R.lines_go(c2, st1), st2, lines_go_rem(x, np, out1, List.append(&2, R.Line, t2, t3), k1))
  +g5 = lines_go_app(c3, c4, st2)
  +g6 = Equal.cong(M, M, z => R.lines_go(c4, z), R.lines_go(c3, st2), st3, lines_go_add(y, np, out1, List.append(&2, R.Line, t2, t3), Nat.add(lx, np), k2))
  +g7 = lines_go_ctx(t2, Nat.add(lx, np), Nat.add(ly, np), out2, t3, k2)
  +gall = Equal.trans(M, R.lines_go(ls, st0), R.lines_go(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)), R.lines_go(c1, st0)), st4, g1, Equal.trans(M, R.lines_go(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)), R.lines_go(c1, st0)), R.lines_go(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)), st1), st4, g2, Equal.trans(M, R.lines_go(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)), st1), R.lines_go(List.append(&2, R.DLine, c3, c4), R.lines_go(c2, st1)), st4, g3, Equal.trans(M, R.lines_go(List.append(&2, R.DLine, c3, c4), R.lines_go(c2, st1)), R.lines_go(List.append(&2, R.DLine, c3, c4), st2), st4, g4, Equal.trans(M, R.lines_go(List.append(&2, R.DLine, c3, c4), st2), R.lines_go(c4, R.lines_go(c3, st2)), st4, g5, Equal.trans(M, R.lines_go(c4, R.lines_go(c3, st2)), R.lines_go(c4, st3), st4, g6, g7))))))
  +sf = Equal.sym(Maybe<&2, Nat>, R.side_first(R.header_start(n1, ol), ol), Some{n1}, side_first_header(n1, ol))
  +lt0 = Equal.sym(Bool, Nat.is_lt(n1, 0n), False{}, lt_zero(n1))
  +sz = Equal.sym(Nat, Nat.sub(n1, 0n), n1, sub_zero(n1))
  +sp = Equal.sym(Maybe<&2, R.LL>, R.split(n1, List.append(&2, R.Line, p1, r)), Some{R.LL{p1, r}}, split_append(p1, r))
  +eo = Equal.sym(Nat, ol, k3, one_hunk_count_old(p2, x, y, t2, n1, np))
  +ek = Equal.sym(Bool, Nat.is_eq(k3, k3), True{}, nat_eq_refl(k3))
  +gfin = Equal.sym(M, R.lines_go(ls, st0), st4, gall)
  %sf : {R.apply_finish(R.hunk_first(_, ol, ls, [], List.append(&2, R.Line, p1, r), 0n)) == Done{List.append(&2, R.Line, out3, t3)} : O}
  %lt0 : {R.apply_finish(R.hunk_gap(_, n1, ol, ls, [], List.append(&2, R.Line, p1, r), 0n)) == Done{List.append(&2, R.Line, out3, t3)} : O}
  %sz : {R.apply_finish(R.hunk_split(R.split(_, List.append(&2, R.Line, p1, r)), n1, ol, ls, [])) == Done{List.append(&2, R.Line, out3, t3)} : O}
  %sp : {R.apply_finish(R.hunk_split(_, n1, ol, ls, [])) == Done{List.append(&2, R.Line, out3, t3)} : O}
  %gfin : {R.apply_finish(R.hunk_end(_, ol)) == Done{List.append(&2, R.Line, out3, t3)} : O}
  %eo : {R.apply_finish(R.hunk_cons(Nat.is_eq(k3, _), out3, t3, Nat.add(lt, Nat.add(lx, np)))) == Done{List.append(&2, R.Line, out3, t3)} : O}
  %ek : {R.apply_finish(R.hunk_cons(_, out3, t3, Nat.add(lt, Nat.add(lx, np)))) == Done{List.append(&2, R.Line, out3, t3)} : O}
  {==}

def reassoc5_l(+a: List<&2, R.Line>, +b: List<&2, R.Line>, +c: List<&2, R.Line>, +d: List<&2, R.Line>, +e: List<&2, R.Line>) -> {List.append(&2, R.Line, List.append(&2, R.Line, List.append(&2, R.Line, List.append(&2, R.Line, a, b), c), d), e) == List.append(&2, R.Line, List.append(&2, R.Line, a, b), List.append(&2, R.Line, c, List.append(&2, R.Line, d, e))) : List<&2, R.Line>}:
  -L = List<&2, R.Line>
  +ab = List.append(&2, R.Line, a, b)
  +s1 = append_assoc(R.Line, List.append(&2, R.Line, ab, c), d, e)
  +s2 = append_assoc(R.Line, ab, c, List.append(&2, R.Line, d, e))
  Equal.trans(L, List.append(&2, R.Line, List.append(&2, R.Line, List.append(&2, R.Line, ab, c), d), e), List.append(&2, R.Line, List.append(&2, R.Line, ab, c), List.append(&2, R.Line, d, e)), List.append(&2, R.Line, ab, List.append(&2, R.Line, c, List.append(&2, R.Line, d, e))), s1, s2)

def reassoc5_r(+a: List<&2, R.Line>, +b: List<&2, R.Line>, +c: List<&2, R.Line>, +d: List<&2, R.Line>, +e: List<&2, R.Line>) -> {List.append(&2, R.Line, a, List.append(&2, R.Line, b, List.append(&2, R.Line, c, List.append(&2, R.Line, d, e)))) == List.append(&2, R.Line, List.append(&2, R.Line, a, b), List.append(&2, R.Line, c, List.append(&2, R.Line, d, e))) : List<&2, R.Line>}:
  Equal.sym(List<&2, R.Line>, List.append(&2, R.Line, List.append(&2, R.Line, a, b), List.append(&2, R.Line, c, List.append(&2, R.Line, d, e))), List.append(&2, R.Line, a, List.append(&2, R.Line, b, List.append(&2, R.Line, c, List.append(&2, R.Line, d, e)))), append_assoc(R.Line, a, b, List.append(&2, R.Line, c, List.append(&2, R.Line, d, e))))

def apply_one_hunk(+p: List<&2, R.Line>, +x: List<&2, R.Line>, +y: List<&2, R.Line>, +s: List<&2, R.Line>, +ctx: Nat) -> {R.apply([R.one_hunk(p, x, y, s, ctx)], List.append(&2, R.Line, p, List.append(&2, R.Line, x, s))) == Done{List.append(&2, R.Line, p, List.append(&2, R.Line, y, s))} : Result<&2, &2, R.AErr, List<&2, R.Line>>}:
  -L = List<&2, R.Line>
  -O = Result<&2, &2, R.AErr, L>
  +p1 = R.rev(List.drop(&2, R.Line, R.rev(p), ctx))
  +p2 = R.rev(List.take(&2, R.Line, R.rev(p), ctx))
  +t2 = List.take(&2, R.Line, s, ctx)
  +t3 = List.drop(&2, R.Line, s, ctx)
  +ep = p_split(p, ctx)
  +es = take_drop_app(R.Line, s, ctx)
  +ea1 = reassoc5_r(p1, p2, x, t2, t3)
  +ea2 = Equal.cong(L, L, z => List.append(&2, R.Line, z, List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3))), List.append(&2, R.Line, p1, p2), p, ep)
  +ea3 = Equal.cong(L, L, z => List.append(&2, R.Line, p, List.append(&2, R.Line, x, z)), List.append(&2, R.Line, t2, t3), s, es)
  +ea = Equal.trans(L, List.append(&2, R.Line, p1, List.append(&2, R.Line, p2, List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3)))), List.append(&2, R.Line, List.append(&2, R.Line, p1, p2), List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3))), List.append(&2, R.Line, p, List.append(&2, R.Line, x, s)), ea1, Equal.trans(L, List.append(&2, R.Line, List.append(&2, R.Line, p1, p2), List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3))), List.append(&2, R.Line, p, List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3))), List.append(&2, R.Line, p, List.append(&2, R.Line, x, s)), ea2, ea3))
  +eb1 = reassoc5_l(p1, p2, y, t2, t3)
  +eb2 = Equal.cong(L, L, z => List.append(&2, R.Line, z, List.append(&2, R.Line, y, List.append(&2, R.Line, t2, t3))), List.append(&2, R.Line, p1, p2), p, ep)
  +eb3 = Equal.cong(L, L, z => List.append(&2, R.Line, p, List.append(&2, R.Line, y, z)), List.append(&2, R.Line, t2, t3), s, es)
  +eb = Equal.trans(L, List.append(&2, R.Line, List.append(&2, R.Line, List.append(&2, R.Line, List.append(&2, R.Line, p1, p2), y), t2), t3), List.append(&2, R.Line, List.append(&2, R.Line, p1, p2), List.append(&2, R.Line, y, List.append(&2, R.Line, t2, t3))), List.append(&2, R.Line, p, List.append(&2, R.Line, y, s)), eb1, Equal.trans(L, List.append(&2, R.Line, List.append(&2, R.Line, p1, p2), List.append(&2, R.Line, y, List.append(&2, R.Line, t2, t3))), List.append(&2, R.Line, p, List.append(&2, R.Line, y, List.append(&2, R.Line, t2, t3))), List.append(&2, R.Line, p, List.append(&2, R.Line, y, s)), eb2, eb3))
  +core = apply_one_hunk_parts(p1, p2, x, y, t2, t3)
  %ea : {R.apply([R.one_hunk(p, x, y, s, ctx)], _) == Done{List.append(&2, R.Line, p, List.append(&2, R.Line, y, s))} : O}
  %eb : {R.apply([R.one_hunk(p, x, y, s, ctx)], List.append(&2, R.Line, p1, List.append(&2, R.Line, p2, List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3))))) == Done{_} : O}
  core

def rev_strip_decomp(+r: List<&2, R.Line>, +q: List<&2, R.Line>, +xr: List<&2, R.Line>, +h: {R.rev(r) == List.append(&2, R.Line, q, xr) : List<&2, R.Line>}) -> {r == List.append(&2, R.Line, R.rev(xr), R.rev(q)) : List<&2, R.Line>}:
  -L = List<&2, R.Line>
  +s1 = Equal.sym(L, R.rev(R.rev(r)), r, rev_rev(r))
  +s2 = Equal.cong(L, L, z => R.rev(z), R.rev(r), List.append(&2, R.Line, q, xr), h)
  +s3 = rev_append(q, xr)
  Equal.trans(L, r, R.rev(R.rev(r)), List.append(&2, R.Line, R.rev(xr), R.rev(q)), s1, Equal.trans(L, R.rev(R.rev(r)), R.rev(List.append(&2, R.Line, q, xr)), List.append(&2, R.Line, R.rev(xr), R.rev(q)), s2, s3))

def witness1_mid(+sp: R.Pre3, +p: List<&2, R.Line>, +ra: List<&2, R.Line>, +rb: List<&2, R.Line>, +ctx: Nat, +ha: {R.rev(ra) == List.append(&2, R.Line, sp_pre(sp), sp_ra(sp)) : List<&2, R.Line>}, +hb: {R.rev(rb) == List.append(&2, R.Line, sp_pre(sp), sp_rb(sp)) : List<&2, R.Line>}) -> {R.apply(R.Diff.hunks(R.ref_diff.mid(sp, p, ctx)), List.append(&2, R.Line, p, ra)) == Done{List.append(&2, R.Line, p, rb)} : Result<&2, &2, R.AErr, List<&2, R.Line>>}:
  match sp:
    case R.Pre3{+q, +xr, +yr}:
      -L = List<&2, R.Line>
      -O = Result<&2, &2, R.AErr, L>
      +ea = Equal.sym(L, ra, List.append(&2, R.Line, R.rev(xr), R.rev(q)), rev_strip_decomp(ra, q, xr, ha))
      +eb = Equal.sym(L, rb, List.append(&2, R.Line, R.rev(yr), R.rev(q)), rev_strip_decomp(rb, q, yr, hb))
      %ea : {R.apply([R.one_hunk(p, R.rev(xr), R.rev(yr), R.rev(q), ctx)], List.append(&2, R.Line, p, _)) == Done{List.append(&2, R.Line, p, rb)} : O}
      %eb : {R.apply([R.one_hunk(p, R.rev(xr), R.rev(yr), R.rev(q), ctx)], List.append(&2, R.Line, p, List.append(&2, R.Line, R.rev(xr), R.rev(q)))) == Done{List.append(&2, R.Line, p, _)} : O}
      apply_one_hunk(p, R.rev(xr), R.rev(yr), R.rev(q), ctx)

def witness1_split(+sp: R.Pre3, +a: List<&2, R.Line>, +b: List<&2, R.Line>, +ctx: Nat, +ha: {a == List.append(&2, R.Line, sp_pre(sp), sp_ra(sp)) : List<&2, R.Line>}, +hb: {b == List.append(&2, R.Line, sp_pre(sp), sp_rb(sp)) : List<&2, R.Line>}) -> {R.apply(R.Diff.hunks(R.ref_diff.split(sp, ctx)), a) == Done{b} : Result<&2, &2, R.AErr, List<&2, R.Line>>}:
  match sp:
    case R.Pre3{+p, +ra, +rb}:
      -L = List<&2, R.Line>
      -O = Result<&2, &2, R.AErr, L>
      +ea = Equal.sym(L, a, List.append(&2, R.Line, p, ra), ha)
      +eb = Equal.sym(L, b, List.append(&2, R.Line, p, rb), hb)
      +sr = strip_pre_eq(R.rev(ra), R.rev(rb))
      -P = {R.rev(ra) == List.append(&2, R.Line, sp_pre(R.strip_pre(R.rev(ra), R.rev(rb))), sp_ra(R.strip_pre(R.rev(ra), R.rev(rb)))) : L}
      -Q = {R.rev(rb) == List.append(&2, R.Line, sp_pre(R.strip_pre(R.rev(ra), R.rev(rb))), sp_rb(R.strip_pre(R.rev(ra), R.rev(rb)))) : L}
      %ea : {R.apply(R.Diff.hunks(R.ref_diff.mid(R.strip_pre(R.rev(ra), R.rev(rb)), p, ctx)), _) == Done{b} : O}
      %eb : {R.apply(R.Diff.hunks(R.ref_diff.mid(R.strip_pre(R.rev(ra), R.rev(rb)), p, ctx)), List.append(&2, R.Line, p, ra)) == Done{_} : O}
      witness1_mid(R.strip_pre(R.rev(ra), R.rev(rb)), p, ra, rb, ctx, fst(P, Q, sr), snd(P, Q, sr))

def witness1_budget(+over: Bool, +a: List<&2, R.Line>, +b: List<&2, R.Line>, +ctx: Nat) -> {R.apply(R.Diff.hunks(R.ref_diff.budget(over, a, b, ctx)), a) == Done{b} : Result<&2, &2, R.AErr, List<&2, R.Line>>}:
  match over:
    case True{}:
      -L = List<&2, R.Line>
      -O = Result<&2, &2, R.AErr, L>
      +ea = append_nil(R.Line, a)
      +eb = append_nil(R.Line, b)
      %ea : {R.apply([R.one_hunk([], a, b, [], ctx)], _) == Done{b} : O}
      %eb : {R.apply([R.one_hunk([], a, b, [], ctx)], List.append(&2, R.Line, a, [])) == Done{_} : O}
      apply_one_hunk([], a, b, [], ctx)
    case False{}:
      -L = List<&2, R.Line>
      +sp = strip_pre_eq(a, b)
      -P = {a == List.append(&2, R.Line, sp_pre(R.strip_pre(a, b)), sp_ra(R.strip_pre(a, b))) : L}
      -Q = {b == List.append(&2, R.Line, sp_pre(R.strip_pre(a, b)), sp_rb(R.strip_pre(a, b))) : L}
      witness1_split(R.strip_pre(a, b), a, b, ctx, fst(P, Q, sp), snd(P, Q, sp))

def witness1_eq(+same: Bool, +a: List<&2, R.Line>, +b: List<&2, R.Line>, +ctx: Nat, +max_work: Nat, +hs: {R.lines_eq(a, b) == same : Bool}) -> {R.apply(R.Diff.hunks(R.ref_diff.eq(same, a, b, ctx, max_work)), a) == Done{b} : Result<&2, &2, R.AErr, List<&2, R.Line>>}:
  match same:
    case True{}:
      +e = lines_eq_true(a, b, hs)
      %e : {Done{a} == Done{_} : Result<&2, &2, R.AErr, List<&2, R.Line>>}
      {==}
    case False{}:
      witness1_budget(Nat.is_gt(Nat.add(List.length(&2, R.Line, a), List.length(&2, R.Line, b)), max_work), a, b, ctx)

def Laws.law1_ref_diff_witness(a, b, ctx, max_work):
  witness1_eq(R.lines_eq(a, b), a, b, ctx, max_work, {==})

# ---------------------------------------------------------------- law 3 witness

def klines_app(+xs: List<&2, R.DLine>, +ys: List<&2, R.DLine>, +st: Result<&2, &2, Nat, R.KSt>) -> {R.klines(List.append(&2, R.DLine, xs, ys), st) == R.klines(ys, R.klines(xs, st)) : Result<&2, &2, Nat, R.KSt>}:
  match xs:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      klines_app(t, ys, R.kline(st, h))

def klines_ctx(+u: List<&2, R.Line>, +oc: Nat, +nc: Nat, +ra: List<&2, R.Line>, +rb: List<&2, R.Line>, +ok: Nat, +nk: Nat, +ad: Nat, +rm: Nat, +ch: Bool) -> {R.klines(R.mk_ctx(u, oc, nc), Done{R.KSt{List.append(&2, R.Line, u, ra), List.append(&2, R.Line, u, rb), oc, nc, ok, nk, ad, rm, ch}}) == Done{R.KSt{ra, rb, Nat.add(List.length(&2, R.Line, u), oc), Nat.add(List.length(&2, R.Line, u), nc), Nat.add(List.length(&2, R.Line, u), ok), Nat.add(List.length(&2, R.Line, u), nk), ad, rm, ch}} : Result<&2, &2, Nat, R.KSt>}:
  match u:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      -M = Result<&2, &2, Nat, R.KSt>
      +lu = List.length(&2, R.Line, t)
      +eo = Equal.sym(Bool, Nat.is_eq(1n+oc, 1n+oc), True{}, nat_eq_refl(1n+oc))
      +en = Equal.sym(Bool, Nat.is_eq(1n+nc, 1n+nc), True{}, nat_eq_refl(1n+nc))
      +el = Equal.sym(Bool, R.line_eq(h, h), True{}, line_eq_refl(h))
      +ih = klines_ctx(t, 1n+oc, 1n+nc, ra, rb, 1n+ok, 1n+nk, ad, rm, ch)
      +s1 = Equal.cong(Nat, M, z => Done{R.KSt{ra, rb, z, Nat.add(lu, 1n+nc), Nat.add(lu, 1n+ok), Nat.add(lu, 1n+nk), ad, rm, ch}}, Nat.add(lu, 1n+oc), 1n+Nat.add(lu, oc), add_succ_r(lu, oc))
      +s2 = Equal.cong(Nat, M, z => Done{R.KSt{ra, rb, 1n+Nat.add(lu, oc), z, Nat.add(lu, 1n+ok), Nat.add(lu, 1n+nk), ad, rm, ch}}, Nat.add(lu, 1n+nc), 1n+Nat.add(lu, nc), add_succ_r(lu, nc))
      +s3 = Equal.cong(Nat, M, z => Done{R.KSt{ra, rb, 1n+Nat.add(lu, oc), 1n+Nat.add(lu, nc), z, Nat.add(lu, 1n+nk), ad, rm, ch}}, Nat.add(lu, 1n+ok), 1n+Nat.add(lu, ok), add_succ_r(lu, ok))
      +s4 = Equal.cong(Nat, M, z => Done{R.KSt{ra, rb, 1n+Nat.add(lu, oc), 1n+Nat.add(lu, nc), 1n+Nat.add(lu, ok), z, ad, rm, ch}}, Nat.add(lu, 1n+nk), 1n+Nat.add(lu, nk), add_succ_r(lu, nk))
      +rhs = Equal.trans(M, R.klines(R.mk_ctx(t, 1n+oc, 1n+nc), Done{R.KSt{List.append(&2, R.Line, t, ra), List.append(&2, R.Line, t, rb), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch}}), Done{R.KSt{ra, rb, Nat.add(lu, 1n+oc), Nat.add(lu, 1n+nc), Nat.add(lu, 1n+ok), Nat.add(lu, 1n+nk), ad, rm, ch}}, Done{R.KSt{ra, rb, 1n+Nat.add(lu, oc), 1n+Nat.add(lu, nc), 1n+Nat.add(lu, ok), 1n+Nat.add(lu, nk), ad, rm, ch}}, ih, Equal.trans(M, Done{R.KSt{ra, rb, Nat.add(lu, 1n+oc), Nat.add(lu, 1n+nc), Nat.add(lu, 1n+ok), Nat.add(lu, 1n+nk), ad, rm, ch}}, Done{R.KSt{ra, rb, 1n+Nat.add(lu, oc), Nat.add(lu, 1n+nc), Nat.add(lu, 1n+ok), Nat.add(lu, 1n+nk), ad, rm, ch}}, Done{R.KSt{ra, rb, 1n+Nat.add(lu, oc), 1n+Nat.add(lu, nc), 1n+Nat.add(lu, ok), 1n+Nat.add(lu, nk), ad, rm, ch}}, s1, Equal.trans(M, Done{R.KSt{ra, rb, 1n+Nat.add(lu, oc), Nat.add(lu, 1n+nc), Nat.add(lu, 1n+ok), Nat.add(lu, 1n+nk), ad, rm, ch}}, Done{R.KSt{ra, rb, 1n+Nat.add(lu, oc), 1n+Nat.add(lu, nc), Nat.add(lu, 1n+ok), Nat.add(lu, 1n+nk), ad, rm, ch}}, Done{R.KSt{ra, rb, 1n+Nat.add(lu, oc), 1n+Nat.add(lu, nc), 1n+Nat.add(lu, ok), 1n+Nat.add(lu, nk), ad, rm, ch}}, s2, Equal.trans(M, Done{R.KSt{ra, rb, 1n+Nat.add(lu, oc), 1n+Nat.add(lu, nc), Nat.add(lu, 1n+ok), Nat.add(lu, 1n+nk), ad, rm, ch}}, Done{R.KSt{ra, rb, 1n+Nat.add(lu, oc), 1n+Nat.add(lu, nc), 1n+Nat.add(lu, ok), Nat.add(lu, 1n+nk), ad, rm, ch}}, Done{R.KSt{ra, rb, 1n+Nat.add(lu, oc), 1n+Nat.add(lu, nc), 1n+Nat.add(lu, ok), 1n+Nat.add(lu, nk), ad, rm, ch}}, s3, s4))))
      %eo : {R.klines(R.mk_ctx(t, 1n+oc, 1n+nc), R.guard(R.KSt, _, 7n, R.guard(R.KSt, Nat.is_eq(1n+nc, 1n+nc), 8n, R.guard(R.KSt, R.line_eq(h, h), 9n, R.guard(R.KSt, R.line_eq(h, h), 10n, Done{R.KSt{List.append(&2, R.Line, t, ra), List.append(&2, R.Line, t, rb), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch}}))))) == Done{R.KSt{ra, rb, 1n+Nat.add(lu, oc), 1n+Nat.add(lu, nc), 1n+Nat.add(lu, ok), 1n+Nat.add(lu, nk), ad, rm, ch}} : M}
      %en : {R.klines(R.mk_ctx(t, 1n+oc, 1n+nc), R.guard(R.KSt, _, 8n, R.guard(R.KSt, R.line_eq(h, h), 9n, R.guard(R.KSt, R.line_eq(h, h), 10n, Done{R.KSt{List.append(&2, R.Line, t, ra), List.append(&2, R.Line, t, rb), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch}})))) == Done{R.KSt{ra, rb, 1n+Nat.add(lu, oc), 1n+Nat.add(lu, nc), 1n+Nat.add(lu, ok), 1n+Nat.add(lu, nk), ad, rm, ch}} : M}
      %el : {R.klines(R.mk_ctx(t, 1n+oc, 1n+nc), R.guard(R.KSt, _, 9n, R.guard(R.KSt, _, 10n, Done{R.KSt{List.append(&2, R.Line, t, ra), List.append(&2, R.Line, t, rb), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch}}))) == Done{R.KSt{ra, rb, 1n+Nat.add(lu, oc), 1n+Nat.add(lu, nc), 1n+Nat.add(lu, ok), 1n+Nat.add(lu, nk), ad, rm, ch}} : M}
      rhs

def klines_rem(+x: List<&2, R.Line>, +oc: Nat, +nc: Nat, +ra: List<&2, R.Line>, +rb: List<&2, R.Line>, +ok: Nat, +nk: Nat, +ad: Nat, +rm: Nat, +ch: Bool) -> {R.klines(R.mk_rem(x, oc), Done{R.KSt{List.append(&2, R.Line, x, ra), rb, oc, nc, ok, nk, ad, rm, ch}}) == Done{R.KSt{ra, rb, Nat.add(List.length(&2, R.Line, x), oc), nc, Nat.add(List.length(&2, R.Line, x), ok), nk, ad, Nat.add(List.length(&2, R.Line, x), rm), Bool.or(R.nonempty(R.Line, x), ch)}} : Result<&2, &2, Nat, R.KSt>}:
  match x:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      -M = Result<&2, &2, Nat, R.KSt>
      +lt = List.length(&2, R.Line, t)
      +eo = Equal.sym(Bool, Nat.is_eq(1n+oc, 1n+oc), True{}, nat_eq_refl(1n+oc))
      +el = Equal.sym(Bool, R.line_eq(h, h), True{}, line_eq_refl(h))
      +ih = klines_rem(t, 1n+oc, nc, ra, rb, 1n+ok, nk, ad, 1n+rm, True{})
      +s1 = Equal.cong(Nat, M, z => Done{R.KSt{ra, rb, z, nc, Nat.add(lt, 1n+ok), nk, ad, Nat.add(lt, 1n+rm), Bool.or(R.nonempty(R.Line, t), True{})}}, Nat.add(lt, 1n+oc), 1n+Nat.add(lt, oc), add_succ_r(lt, oc))
      +s2 = Equal.cong(Nat, M, z => Done{R.KSt{ra, rb, 1n+Nat.add(lt, oc), nc, z, nk, ad, Nat.add(lt, 1n+rm), Bool.or(R.nonempty(R.Line, t), True{})}}, Nat.add(lt, 1n+ok), 1n+Nat.add(lt, ok), add_succ_r(lt, ok))
      +s3 = Equal.cong(Nat, M, z => Done{R.KSt{ra, rb, 1n+Nat.add(lt, oc), nc, 1n+Nat.add(lt, ok), nk, ad, z, Bool.or(R.nonempty(R.Line, t), True{})}}, Nat.add(lt, 1n+rm), 1n+Nat.add(lt, rm), add_succ_r(lt, rm))
      +s4 = Equal.cong(Bool, M, z => Done{R.KSt{ra, rb, 1n+Nat.add(lt, oc), nc, 1n+Nat.add(lt, ok), nk, ad, 1n+Nat.add(lt, rm), z}}, Bool.or(R.nonempty(R.Line, t), True{}), True{}, or_true_r(R.nonempty(R.Line, t)))
      +rhs = Equal.trans(M, R.klines(R.mk_rem(t, 1n+oc), Done{R.KSt{List.append(&2, R.Line, t, ra), rb, 1n+oc, nc, 1n+ok, nk, ad, 1n+rm, True{}}}), Done{R.KSt{ra, rb, Nat.add(lt, 1n+oc), nc, Nat.add(lt, 1n+ok), nk, ad, Nat.add(lt, 1n+rm), Bool.or(R.nonempty(R.Line, t), True{})}}, Done{R.KSt{ra, rb, 1n+Nat.add(lt, oc), nc, 1n+Nat.add(lt, ok), nk, ad, 1n+Nat.add(lt, rm), True{}}}, ih, Equal.trans(M, Done{R.KSt{ra, rb, Nat.add(lt, 1n+oc), nc, Nat.add(lt, 1n+ok), nk, ad, Nat.add(lt, 1n+rm), Bool.or(R.nonempty(R.Line, t), True{})}}, Done{R.KSt{ra, rb, 1n+Nat.add(lt, oc), nc, Nat.add(lt, 1n+ok), nk, ad, Nat.add(lt, 1n+rm), Bool.or(R.nonempty(R.Line, t), True{})}}, Done{R.KSt{ra, rb, 1n+Nat.add(lt, oc), nc, 1n+Nat.add(lt, ok), nk, ad, 1n+Nat.add(lt, rm), True{}}}, s1, Equal.trans(M, Done{R.KSt{ra, rb, 1n+Nat.add(lt, oc), nc, Nat.add(lt, 1n+ok), nk, ad, Nat.add(lt, 1n+rm), Bool.or(R.nonempty(R.Line, t), True{})}}, Done{R.KSt{ra, rb, 1n+Nat.add(lt, oc), nc, 1n+Nat.add(lt, ok), nk, ad, Nat.add(lt, 1n+rm), Bool.or(R.nonempty(R.Line, t), True{})}}, Done{R.KSt{ra, rb, 1n+Nat.add(lt, oc), nc, 1n+Nat.add(lt, ok), nk, ad, 1n+Nat.add(lt, rm), True{}}}, s2, Equal.trans(M, Done{R.KSt{ra, rb, 1n+Nat.add(lt, oc), nc, 1n+Nat.add(lt, ok), nk, ad, Nat.add(lt, 1n+rm), Bool.or(R.nonempty(R.Line, t), True{})}}, Done{R.KSt{ra, rb, 1n+Nat.add(lt, oc), nc, 1n+Nat.add(lt, ok), nk, ad, 1n+Nat.add(lt, rm), Bool.or(R.nonempty(R.Line, t), True{})}}, Done{R.KSt{ra, rb, 1n+Nat.add(lt, oc), nc, 1n+Nat.add(lt, ok), nk, ad, 1n+Nat.add(lt, rm), True{}}}, s3, s4))))
      %eo : {R.klines(R.mk_rem(t, 1n+oc), R.guard(R.KSt, _, 7n, R.guard(R.KSt, R.line_eq(h, h), 9n, Done{R.KSt{List.append(&2, R.Line, t, ra), rb, 1n+oc, nc, 1n+ok, nk, ad, 1n+rm, True{}}}))) == Done{R.KSt{ra, rb, 1n+Nat.add(lt, oc), nc, 1n+Nat.add(lt, ok), nk, ad, 1n+Nat.add(lt, rm), True{}}} : M}
      %el : {R.klines(R.mk_rem(t, 1n+oc), R.guard(R.KSt, _, 9n, Done{R.KSt{List.append(&2, R.Line, t, ra), rb, 1n+oc, nc, 1n+ok, nk, ad, 1n+rm, True{}}})) == Done{R.KSt{ra, rb, 1n+Nat.add(lt, oc), nc, 1n+Nat.add(lt, ok), nk, ad, 1n+Nat.add(lt, rm), True{}}} : M}
      rhs

def klines_add(+y: List<&2, R.Line>, +oc: Nat, +nc: Nat, +ra: List<&2, R.Line>, +rb: List<&2, R.Line>, +ok: Nat, +nk: Nat, +ad: Nat, +rm: Nat, +ch: Bool) -> {R.klines(R.mk_add(y, nc), Done{R.KSt{ra, List.append(&2, R.Line, y, rb), oc, nc, ok, nk, ad, rm, ch}}) == Done{R.KSt{ra, rb, oc, Nat.add(List.length(&2, R.Line, y), nc), ok, Nat.add(List.length(&2, R.Line, y), nk), Nat.add(List.length(&2, R.Line, y), ad), rm, Bool.or(R.nonempty(R.Line, y), ch)}} : Result<&2, &2, Nat, R.KSt>}:
  match y:
    case Nil{}:
      {==}
    case Con{+h, +t}:
      -M = Result<&2, &2, Nat, R.KSt>
      +lt = List.length(&2, R.Line, t)
      +en = Equal.sym(Bool, Nat.is_eq(1n+nc, 1n+nc), True{}, nat_eq_refl(1n+nc))
      +el = Equal.sym(Bool, R.line_eq(h, h), True{}, line_eq_refl(h))
      +ih = klines_add(t, oc, 1n+nc, ra, rb, ok, 1n+nk, 1n+ad, rm, True{})
      +s1 = Equal.cong(Nat, M, z => Done{R.KSt{ra, rb, oc, z, ok, Nat.add(lt, 1n+nk), Nat.add(lt, 1n+ad), rm, Bool.or(R.nonempty(R.Line, t), True{})}}, Nat.add(lt, 1n+nc), 1n+Nat.add(lt, nc), add_succ_r(lt, nc))
      +s2 = Equal.cong(Nat, M, z => Done{R.KSt{ra, rb, oc, 1n+Nat.add(lt, nc), ok, z, Nat.add(lt, 1n+ad), rm, Bool.or(R.nonempty(R.Line, t), True{})}}, Nat.add(lt, 1n+nk), 1n+Nat.add(lt, nk), add_succ_r(lt, nk))
      +s3 = Equal.cong(Nat, M, z => Done{R.KSt{ra, rb, oc, 1n+Nat.add(lt, nc), ok, 1n+Nat.add(lt, nk), z, rm, Bool.or(R.nonempty(R.Line, t), True{})}}, Nat.add(lt, 1n+ad), 1n+Nat.add(lt, ad), add_succ_r(lt, ad))
      +s4 = Equal.cong(Bool, M, z => Done{R.KSt{ra, rb, oc, 1n+Nat.add(lt, nc), ok, 1n+Nat.add(lt, nk), 1n+Nat.add(lt, ad), rm, z}}, Bool.or(R.nonempty(R.Line, t), True{}), True{}, or_true_r(R.nonempty(R.Line, t)))
      +rhs = Equal.trans(M, R.klines(R.mk_add(t, 1n+nc), Done{R.KSt{ra, List.append(&2, R.Line, t, rb), oc, 1n+nc, ok, 1n+nk, 1n+ad, rm, True{}}}), Done{R.KSt{ra, rb, oc, Nat.add(lt, 1n+nc), ok, Nat.add(lt, 1n+nk), Nat.add(lt, 1n+ad), rm, Bool.or(R.nonempty(R.Line, t), True{})}}, Done{R.KSt{ra, rb, oc, 1n+Nat.add(lt, nc), ok, 1n+Nat.add(lt, nk), 1n+Nat.add(lt, ad), rm, True{}}}, ih, Equal.trans(M, Done{R.KSt{ra, rb, oc, Nat.add(lt, 1n+nc), ok, Nat.add(lt, 1n+nk), Nat.add(lt, 1n+ad), rm, Bool.or(R.nonempty(R.Line, t), True{})}}, Done{R.KSt{ra, rb, oc, 1n+Nat.add(lt, nc), ok, Nat.add(lt, 1n+nk), Nat.add(lt, 1n+ad), rm, Bool.or(R.nonempty(R.Line, t), True{})}}, Done{R.KSt{ra, rb, oc, 1n+Nat.add(lt, nc), ok, 1n+Nat.add(lt, nk), 1n+Nat.add(lt, ad), rm, True{}}}, s1, Equal.trans(M, Done{R.KSt{ra, rb, oc, 1n+Nat.add(lt, nc), ok, Nat.add(lt, 1n+nk), Nat.add(lt, 1n+ad), rm, Bool.or(R.nonempty(R.Line, t), True{})}}, Done{R.KSt{ra, rb, oc, 1n+Nat.add(lt, nc), ok, 1n+Nat.add(lt, nk), Nat.add(lt, 1n+ad), rm, Bool.or(R.nonempty(R.Line, t), True{})}}, Done{R.KSt{ra, rb, oc, 1n+Nat.add(lt, nc), ok, 1n+Nat.add(lt, nk), 1n+Nat.add(lt, ad), rm, True{}}}, s2, Equal.trans(M, Done{R.KSt{ra, rb, oc, 1n+Nat.add(lt, nc), ok, 1n+Nat.add(lt, nk), Nat.add(lt, 1n+ad), rm, Bool.or(R.nonempty(R.Line, t), True{})}}, Done{R.KSt{ra, rb, oc, 1n+Nat.add(lt, nc), ok, 1n+Nat.add(lt, nk), 1n+Nat.add(lt, ad), rm, Bool.or(R.nonempty(R.Line, t), True{})}}, Done{R.KSt{ra, rb, oc, 1n+Nat.add(lt, nc), ok, 1n+Nat.add(lt, nk), 1n+Nat.add(lt, ad), rm, True{}}}, s3, s4))))
      %en : {R.klines(R.mk_add(t, 1n+nc), R.guard(R.KSt, _, 8n, R.guard(R.KSt, R.line_eq(h, h), 10n, Done{R.KSt{ra, List.append(&2, R.Line, t, rb), oc, 1n+nc, ok, 1n+nk, 1n+ad, rm, True{}}}))) == Done{R.KSt{ra, rb, oc, 1n+Nat.add(lt, nc), ok, 1n+Nat.add(lt, nk), 1n+Nat.add(lt, ad), rm, True{}}} : M}
      %el : {R.klines(R.mk_add(t, 1n+nc), R.guard(R.KSt, _, 10n, Done{R.KSt{ra, List.append(&2, R.Line, t, rb), oc, 1n+nc, ok, 1n+nk, 1n+ad, rm, True{}}})) == Done{R.KSt{ra, rb, oc, 1n+Nat.add(lt, nc), ok, 1n+Nat.add(lt, nk), 1n+Nat.add(lt, ad), rm, True{}}} : M}
      rhs

def or_comm(+a: Bool, +b: Bool) -> {Bool.or(a, b) == Bool.or(b, a) : Bool}:
  match a b:
    case False{} False{}:
      {==}
    case False{} True{}:
      {==}
    case True{} False{}:
      {==}
    case True{} True{}:
      {==}

def check_one_hunk_parts(+p1: List<&2, R.Line>, +p2: List<&2, R.Line>, +x: List<&2, R.Line>, +y: List<&2, R.Line>, +t2: List<&2, R.Line>, +t3: List<&2, R.Line>, +hne: {Bool.or(R.nonempty(R.Line, x), R.nonempty(R.Line, y)) == True{} : Bool}) -> {R.check_hunks(List.append(&2, R.Line, p1, List.append(&2, R.Line, p2, List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3)))), List.append(&2, R.Line, p1, List.append(&2, R.Line, p2, List.append(&2, R.Line, y, List.append(&2, R.Line, t2, t3)))), [mk_one_hunk(p1, p2, x, y, t2)], List.length(&2, R.Line, y), List.length(&2, R.Line, x)) == Done{Unit{}} : Result<&2, &2, Nat, Unit>}:
  -L = List<&2, R.Line>
  -M = Result<&2, &2, Nat, R.KSt>
  -U = Result<&2, &2, Nat, Unit>
  +n1 = List.length(&2, R.Line, p1)
  +lp = List.length(&2, R.Line, p2)
  +lx = List.length(&2, R.Line, x)
  +ly = List.length(&2, R.Line, y)
  +lt = List.length(&2, R.Line, t2)
  +np = Nat.add(lp, n1)
  +c1 = R.mk_ctx(p2, n1, n1)
  +c2 = R.mk_rem(x, np)
  +c3 = R.mk_add(y, np)
  +c4 = R.mk_ctx(t2, Nat.add(lx, np), Nat.add(ly, np))
  +ls = List.append(&2, R.DLine, c1, List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)))
  +ol = R.count_old(ls)
  +nl = R.count_new(ls)
  +ra0 = List.append(&2, R.Line, p2, List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3)))
  +rb0 = List.append(&2, R.Line, p2, List.append(&2, R.Line, y, List.append(&2, R.Line, t2, t3)))
  +ok1 = Nat.add(lp, 0n)
  +ok2 = Nat.add(lx, ok1)
  +ok3 = Nat.add(lt, ok2)
  +nk1 = Nat.add(lp, 0n)
  +nk2 = Nat.add(ly, nk1)
  +nk3 = Nat.add(lt, nk2)
  +rm1 = Nat.add(lx, 0n)
  +ad1 = Nat.add(ly, 0n)
  +ch1 = Bool.or(R.nonempty(R.Line, x), False{})
  +ch2 = Bool.or(R.nonempty(R.Line, y), ch1)
  +st0: M = Done{R.KSt{ra0, rb0, n1, n1, 0n, 0n, 0n, 0n, False{}}}
  +st1: M = Done{R.KSt{List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3)), List.append(&2, R.Line, y, List.append(&2, R.Line, t2, t3)), np, np, ok1, nk1, 0n, 0n, False{}}}
  +st2: M = Done{R.KSt{List.append(&2, R.Line, t2, t3), List.append(&2, R.Line, y, List.append(&2, R.Line, t2, t3)), Nat.add(lx, np), np, ok2, nk1, 0n, rm1, ch1}}
  +st3: M = Done{R.KSt{List.append(&2, R.Line, t2, t3), List.append(&2, R.Line, t2, t3), Nat.add(lx, np), Nat.add(ly, np), ok2, nk2, ad1, rm1, ch2}}
  +st4: M = Done{R.KSt{t3, t3, Nat.add(lt, Nat.add(lx, np)), Nat.add(lt, Nat.add(ly, np)), ok3, nk3, ad1, rm1, ch2}}
  +g1 = klines_app(c1, List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)), st0)
  +g2 = Equal.cong(M, M, z => R.klines(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)), z), R.klines(c1, st0), st1, klines_ctx(p2, n1, n1, List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3)), List.append(&2, R.Line, y, List.append(&2, R.Line, t2, t3)), 0n, 0n, 0n, 0n, False{}))
  +g3 = klines_app(c2, List.append(&2, R.DLine, c3, c4), st1)
  +g4 = Equal.cong(M, M, z => R.klines(List.append(&2, R.DLine, c3, c4), z), R.klines(c2, st1), st2, klines_rem(x, np, np, List.append(&2, R.Line, t2, t3), List.append(&2, R.Line, y, List.append(&2, R.Line, t2, t3)), ok1, nk1, 0n, 0n, False{}))
  +g5 = klines_app(c3, c4, st2)
  +g6 = Equal.cong(M, M, z => R.klines(c4, z), R.klines(c3, st2), st3, klines_add(y, Nat.add(lx, np), np, List.append(&2, R.Line, t2, t3), List.append(&2, R.Line, t2, t3), ok2, nk1, 0n, rm1, ch1))
  +g7 = klines_ctx(t2, Nat.add(lx, np), Nat.add(ly, np), t3, t3, ok2, nk2, ad1, rm1, ch2)
  +gall = Equal.trans(M, R.klines(ls, st0), R.klines(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)), R.klines(c1, st0)), st4, g1, Equal.trans(M, R.klines(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)), R.klines(c1, st0)), R.klines(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)), st1), st4, g2, Equal.trans(M, R.klines(List.append(&2, R.DLine, c2, List.append(&2, R.DLine, c3, c4)), st1), R.klines(List.append(&2, R.DLine, c3, c4), R.klines(c2, st1)), st4, g3, Equal.trans(M, R.klines(List.append(&2, R.DLine, c3, c4), R.klines(c2, st1)), R.klines(List.append(&2, R.DLine, c3, c4), st2), st4, g4, Equal.trans(M, R.klines(List.append(&2, R.DLine, c3, c4), st2), R.klines(c4, R.klines(c3, st2)), st4, g5, Equal.trans(M, R.klines(c4, R.klines(c3, st2)), R.klines(c4, st3), st4, g6, g7))))))
  +sfo = Equal.sym(Maybe<&2, Nat>, R.side_first(R.header_start(n1, ol), ol), Some{n1}, side_first_header(n1, ol))
  +sfn = Equal.sym(Maybe<&2, Nat>, R.side_first(R.header_start(n1, nl), nl), Some{n1}, side_first_header(n1, nl))
  +lt0 = Equal.sym(Bool, Nat.is_lt(n1, 0n), False{}, lt_zero(n1))
  +sz = Equal.sym(Nat, Nat.sub(n1, 0n), n1, sub_zero(n1))
  +eqn1 = Equal.sym(Bool, Nat.is_eq(n1, n1), True{}, nat_eq_refl(n1))
  +spa = Equal.sym(Maybe<&2, R.LL>, R.split(n1, List.append(&2, R.Line, p1, ra0)), Some{R.LL{p1, ra0}}, split_append(p1, ra0))
  +spb = Equal.sym(Maybe<&2, R.LL>, R.split(n1, List.append(&2, R.Line, p1, rb0)), Some{R.LL{p1, rb0}}, split_append(p1, rb0))
  +ep1 = Equal.sym(Bool, R.lines_eq(p1, p1), True{}, lines_eq_refl(p1))
  +gfin = Equal.sym(M, R.klines(ls, st0), st4, gall)
  +eol = Equal.sym(Nat, ol, ok3, one_hunk_count_old(p2, x, y, t2, n1, np))
  +enl = Equal.sym(Nat, nl, nk3, one_hunk_count_new(p2, x, y, t2, n1, np))
  +eok = Equal.sym(Bool, Nat.is_eq(ok3, ok3), True{}, nat_eq_refl(ok3))
  +enk = Equal.sym(Bool, Nat.is_eq(nk3, nk3), True{}, nat_eq_refl(nk3))
  +ech_f = Equal.cong(Bool, Bool, z => Bool.or(R.nonempty(R.Line, y), z), ch1, R.nonempty(R.Line, x), or_false_r(R.nonempty(R.Line, x)))
  +ech_c = or_comm(R.nonempty(R.Line, y), R.nonempty(R.Line, x))
  +ech = Equal.sym(Bool, ch2, True{}, Equal.trans(Bool, ch2, Bool.or(R.nonempty(R.Line, y), R.nonempty(R.Line, x)), True{}, ech_f, Equal.trans(Bool, Bool.or(R.nonempty(R.Line, y), R.nonempty(R.Line, x)), Bool.or(R.nonempty(R.Line, x), R.nonempty(R.Line, y)), True{}, ech_c, hne)))
  +et3 = Equal.sym(Bool, R.lines_eq(t3, t3), True{}, lines_eq_refl(t3))
  +ead0 = Equal.sym(Nat, ad1, ly, add_zero_r(ly))
  +erm0 = Equal.sym(Nat, rm1, lx, add_zero_r(lx))
  +ead = Equal.sym(Bool, Nat.is_eq(ly, ly), True{}, nat_eq_refl(ly))
  +erm = Equal.sym(Bool, Nat.is_eq(lx, lx), True{}, nat_eq_refl(lx))
  %sfo : {R.kend(R.kfirst(_, R.side_first(R.header_start(n1, nl), nl), ol, nl, ls, List.append(&2, R.Line, p1, ra0), List.append(&2, R.Line, p1, rb0), 0n, 0n, 0n, 0n), ly, lx) == Done{Unit{}} : U}
  %sfn : {R.kend(R.kfirst(Some{n1}, _, ol, nl, ls, List.append(&2, R.Line, p1, ra0), List.append(&2, R.Line, p1, rb0), 0n, 0n, 0n, 0n), ly, lx) == Done{Unit{}} : U}
  %lt0 : {R.kend(R.guard(R.CSt, Bool.and(Bool.not(_), Bool.not(_)), 3n, R.guard(R.CSt, Nat.is_eq(Nat.sub(n1, 0n), Nat.sub(n1, 0n)), 4n, R.kgap(R.split(Nat.sub(n1, 0n), List.append(&2, R.Line, p1, ra0)), R.split(Nat.sub(n1, 0n), List.append(&2, R.Line, p1, rb0)), n1, n1, ol, nl, ls, 0n, 0n))), ly, lx) == Done{Unit{}} : U}
  %sz : {R.kend(R.guard(R.CSt, Nat.is_eq(_, _), 4n, R.kgap(R.split(_, List.append(&2, R.Line, p1, ra0)), R.split(_, List.append(&2, R.Line, p1, rb0)), n1, n1, ol, nl, ls, 0n, 0n)), ly, lx) == Done{Unit{}} : U}
  %eqn1 : {R.kend(R.guard(R.CSt, _, 4n, R.kgap(R.split(n1, List.append(&2, R.Line, p1, ra0)), R.split(n1, List.append(&2, R.Line, p1, rb0)), n1, n1, ol, nl, ls, 0n, 0n)), ly, lx) == Done{Unit{}} : U}
  %spa : {R.kend(R.kgap(_, R.split(n1, List.append(&2, R.Line, p1, rb0)), n1, n1, ol, nl, ls, 0n, 0n), ly, lx) == Done{Unit{}} : U}
  %spb : {R.kend(R.kgap(Some{R.LL{p1, ra0}}, _, n1, n1, ol, nl, ls, 0n, 0n), ly, lx) == Done{Unit{}} : U}
  %ep1 : {R.kend(R.guard(R.CSt, _, 6n, R.khunk_end(R.klines(ls, st0), ol, nl)), ly, lx) == Done{Unit{}} : U}
  %gfin : {R.kend(R.khunk_end(_, ol, nl), ly, lx) == Done{Unit{}} : U}
  %eol : {R.kend(R.guard(R.CSt, Nat.is_eq(ok3, _), 11n, R.guard(R.CSt, Nat.is_eq(nk3, nl), 12n, R.guard(R.CSt, ch2, 13n, Done{R.CSt{t3, t3, Nat.add(lt, Nat.add(lx, np)), Nat.add(lt, Nat.add(ly, np)), ad1, rm1}}))), ly, lx) == Done{Unit{}} : U}
  %eok : {R.kend(R.guard(R.CSt, _, 11n, R.guard(R.CSt, Nat.is_eq(nk3, nl), 12n, R.guard(R.CSt, ch2, 13n, Done{R.CSt{t3, t3, Nat.add(lt, Nat.add(lx, np)), Nat.add(lt, Nat.add(ly, np)), ad1, rm1}}))), ly, lx) == Done{Unit{}} : U}
  %enl : {R.kend(R.guard(R.CSt, Nat.is_eq(nk3, _), 12n, R.guard(R.CSt, ch2, 13n, Done{R.CSt{t3, t3, Nat.add(lt, Nat.add(lx, np)), Nat.add(lt, Nat.add(ly, np)), ad1, rm1}})), ly, lx) == Done{Unit{}} : U}
  %enk : {R.kend(R.guard(R.CSt, _, 12n, R.guard(R.CSt, ch2, 13n, Done{R.CSt{t3, t3, Nat.add(lt, Nat.add(lx, np)), Nat.add(lt, Nat.add(ly, np)), ad1, rm1}})), ly, lx) == Done{Unit{}} : U}
  %ech : {R.kend(R.guard(R.CSt, _, 13n, Done{R.CSt{t3, t3, Nat.add(lt, Nat.add(lx, np)), Nat.add(lt, Nat.add(ly, np)), ad1, rm1}}), ly, lx) == Done{Unit{}} : U}
  %et3 : {R.guard(Unit, _, 14n, R.guard(Unit, Bool.and(Nat.is_eq(ad1, ly), Nat.is_eq(rm1, lx)), 15n, Done{Unit{}})) == Done{Unit{}} : U}
  %ead0 : {R.guard(Unit, Bool.and(Nat.is_eq(_, ly), Nat.is_eq(rm1, lx)), 15n, Done{Unit{}}) == Done{Unit{}} : U}
  %erm0 : {R.guard(Unit, Bool.and(Nat.is_eq(ly, ly), Nat.is_eq(_, lx)), 15n, Done{Unit{}}) == Done{Unit{}} : U}
  %ead : {R.guard(Unit, Bool.and(_, Nat.is_eq(lx, lx)), 15n, Done{Unit{}}) == Done{Unit{}} : U}
  %erm : {R.guard(Unit, _, 15n, Done{Unit{}}) == Done{Unit{}} : U}
  {==}

def check_one_hunk(+p: List<&2, R.Line>, +x: List<&2, R.Line>, +y: List<&2, R.Line>, +s: List<&2, R.Line>, +ctx: Nat, +hne: {Bool.or(R.nonempty(R.Line, x), R.nonempty(R.Line, y)) == True{} : Bool}) -> {R.check_hunks(List.append(&2, R.Line, p, List.append(&2, R.Line, x, s)), List.append(&2, R.Line, p, List.append(&2, R.Line, y, s)), [R.one_hunk(p, x, y, s, ctx)], List.length(&2, R.Line, y), List.length(&2, R.Line, x)) == Done{Unit{}} : Result<&2, &2, Nat, Unit>}:
  -L = List<&2, R.Line>
  -U = Result<&2, &2, Nat, Unit>
  +p1 = R.rev(List.drop(&2, R.Line, R.rev(p), ctx))
  +p2 = R.rev(List.take(&2, R.Line, R.rev(p), ctx))
  +t2 = List.take(&2, R.Line, s, ctx)
  +t3 = List.drop(&2, R.Line, s, ctx)
  +ep = p_split(p, ctx)
  +es = take_drop_app(R.Line, s, ctx)
  +ea = Equal.trans(L, List.append(&2, R.Line, p1, List.append(&2, R.Line, p2, List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3)))), List.append(&2, R.Line, List.append(&2, R.Line, p1, p2), List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3))), List.append(&2, R.Line, p, List.append(&2, R.Line, x, s)), reassoc5_r(p1, p2, x, t2, t3), Equal.trans(L, List.append(&2, R.Line, List.append(&2, R.Line, p1, p2), List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3))), List.append(&2, R.Line, p, List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3))), List.append(&2, R.Line, p, List.append(&2, R.Line, x, s)), Equal.cong(L, L, z => List.append(&2, R.Line, z, List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3))), List.append(&2, R.Line, p1, p2), p, ep), Equal.cong(L, L, z => List.append(&2, R.Line, p, List.append(&2, R.Line, x, z)), List.append(&2, R.Line, t2, t3), s, es)))
  +eb = Equal.trans(L, List.append(&2, R.Line, p1, List.append(&2, R.Line, p2, List.append(&2, R.Line, y, List.append(&2, R.Line, t2, t3)))), List.append(&2, R.Line, List.append(&2, R.Line, p1, p2), List.append(&2, R.Line, y, List.append(&2, R.Line, t2, t3))), List.append(&2, R.Line, p, List.append(&2, R.Line, y, s)), reassoc5_r(p1, p2, y, t2, t3), Equal.trans(L, List.append(&2, R.Line, List.append(&2, R.Line, p1, p2), List.append(&2, R.Line, y, List.append(&2, R.Line, t2, t3))), List.append(&2, R.Line, p, List.append(&2, R.Line, y, List.append(&2, R.Line, t2, t3))), List.append(&2, R.Line, p, List.append(&2, R.Line, y, s)), Equal.cong(L, L, z => List.append(&2, R.Line, z, List.append(&2, R.Line, y, List.append(&2, R.Line, t2, t3))), List.append(&2, R.Line, p1, p2), p, ep), Equal.cong(L, L, z => List.append(&2, R.Line, p, List.append(&2, R.Line, y, z)), List.append(&2, R.Line, t2, t3), s, es)))
  +core = check_one_hunk_parts(p1, p2, x, y, t2, t3, hne)
  %ea : {R.check_hunks(_, List.append(&2, R.Line, p, List.append(&2, R.Line, y, s)), [R.one_hunk(p, x, y, s, ctx)], List.length(&2, R.Line, y), List.length(&2, R.Line, x)) == Done{Unit{}} : U}
  %eb : {R.check_hunks(List.append(&2, R.Line, p1, List.append(&2, R.Line, p2, List.append(&2, R.Line, x, List.append(&2, R.Line, t2, t3)))), _, [R.one_hunk(p, x, y, s, ctx)], List.length(&2, R.Line, y), List.length(&2, R.Line, x)) == Done{Unit{}} : U}
  core

def witness3_mid(+sp: R.Pre3, +p: List<&2, R.Line>, +ra: List<&2, R.Line>, +rb: List<&2, R.Line>, +ctx: Nat, +hne: {R.lines_eq(List.append(&2, R.Line, p, ra), List.append(&2, R.Line, p, rb)) == False{} : Bool}, +ha: {R.rev(ra) == List.append(&2, R.Line, sp_pre(sp), sp_ra(sp)) : List<&2, R.Line>}, +hb: {R.rev(rb) == List.append(&2, R.Line, sp_pre(sp), sp_rb(sp)) : List<&2, R.Line>}) -> {Laws.check_diff(List.append(&2, R.Line, p, ra), List.append(&2, R.Line, p, rb), R.ref_diff.mid(sp, p, ctx)) == Done{Unit{}} : Result<&2, &2, Nat, Unit>}:
  match sp:
    case R.Pre3{+q, +xr, +yr}:
      -L = List<&2, R.Line>
      -U = Result<&2, &2, Nat, Unit>
      +da = rev_strip_decomp(ra, q, xr, ha)
      +db = rev_strip_decomp(rb, q, yr, hb)
      +ea = Equal.sym(L, ra, List.append(&2, R.Line, R.rev(xr), R.rev(q)), da)
      +eb = Equal.sym(L, rb, List.append(&2, R.Line, R.rev(yr), R.rev(q)), db)
      +hf = lines_eq_false_mid(R.lines_eq(R.rev(xr), R.rev(yr)), p, q, ra, rb, xr, yr, {==}, hne, da, db)
      %ea : {R.check_hunks(List.append(&2, R.Line, p, _), List.append(&2, R.Line, p, rb), [R.one_hunk(p, R.rev(xr), R.rev(yr), R.rev(q), ctx)], List.length(&2, R.Line, R.rev(yr)), List.length(&2, R.Line, R.rev(xr))) == Done{Unit{}} : U}
      %eb : {R.check_hunks(List.append(&2, R.Line, p, List.append(&2, R.Line, R.rev(xr), R.rev(q))), List.append(&2, R.Line, p, _), [R.one_hunk(p, R.rev(xr), R.rev(yr), R.rev(q), ctx)], List.length(&2, R.Line, R.rev(yr)), List.length(&2, R.Line, R.rev(xr))) == Done{Unit{}} : U}
      check_one_hunk(p, R.rev(xr), R.rev(yr), R.rev(q), ctx, not_both_nil(R.rev(xr), R.rev(yr), hf))

def witness3_split(+sp: R.Pre3, +a: List<&2, R.Line>, +b: List<&2, R.Line>, +ctx: Nat, +hne: {R.lines_eq(a, b) == False{} : Bool}, +ha: {a == List.append(&2, R.Line, sp_pre(sp), sp_ra(sp)) : List<&2, R.Line>}, +hb: {b == List.append(&2, R.Line, sp_pre(sp), sp_rb(sp)) : List<&2, R.Line>}) -> {Laws.check_diff(a, b, R.ref_diff.split(sp, ctx)) == Done{Unit{}} : Result<&2, &2, Nat, Unit>}:
  match sp:
    case R.Pre3{+p, +ra, +rb}:
      -L = List<&2, R.Line>
      -U = Result<&2, &2, Nat, Unit>
      +ea = Equal.sym(L, a, List.append(&2, R.Line, p, ra), ha)
      +eb = Equal.sym(L, b, List.append(&2, R.Line, p, rb), hb)
      +hn1 = Equal.trans(Bool, R.lines_eq(List.append(&2, R.Line, p, ra), List.append(&2, R.Line, p, rb)), R.lines_eq(a, List.append(&2, R.Line, p, rb)), False{}, Equal.cong(L, Bool, z => R.lines_eq(z, List.append(&2, R.Line, p, rb)), List.append(&2, R.Line, p, ra), a, ea), Equal.trans(Bool, R.lines_eq(a, List.append(&2, R.Line, p, rb)), R.lines_eq(a, b), False{}, Equal.cong(L, Bool, z => R.lines_eq(a, z), List.append(&2, R.Line, p, rb), b, eb), hne))
      +sr = strip_pre_eq(R.rev(ra), R.rev(rb))
      -P = {R.rev(ra) == List.append(&2, R.Line, sp_pre(R.strip_pre(R.rev(ra), R.rev(rb))), sp_ra(R.strip_pre(R.rev(ra), R.rev(rb)))) : L}
      -Q = {R.rev(rb) == List.append(&2, R.Line, sp_pre(R.strip_pre(R.rev(ra), R.rev(rb))), sp_rb(R.strip_pre(R.rev(ra), R.rev(rb)))) : L}
      %ea : {Laws.check_diff(_, b, R.ref_diff.mid(R.strip_pre(R.rev(ra), R.rev(rb)), p, ctx)) == Done{Unit{}} : U}
      %eb : {Laws.check_diff(List.append(&2, R.Line, p, ra), _, R.ref_diff.mid(R.strip_pre(R.rev(ra), R.rev(rb)), p, ctx)) == Done{Unit{}} : U}
      witness3_mid(R.strip_pre(R.rev(ra), R.rev(rb)), p, ra, rb, ctx, hn1, fst(P, Q, sr), snd(P, Q, sr))

def witness3_budget(+over: Bool, +a: List<&2, R.Line>, +b: List<&2, R.Line>, +ctx: Nat, +hne: {R.lines_eq(a, b) == False{} : Bool}) -> {Laws.check_diff(a, b, R.ref_diff.budget(over, a, b, ctx)) == Done{Unit{}} : Result<&2, &2, Nat, Unit>}:
  match over:
    case True{}:
      -L = List<&2, R.Line>
      -U = Result<&2, &2, Nat, Unit>
      +ea = append_nil(R.Line, a)
      +eb = append_nil(R.Line, b)
      %ea : {R.check_hunks(_, b, [R.one_hunk([], a, b, [], ctx)], List.length(&2, R.Line, b), List.length(&2, R.Line, a)) == Done{Unit{}} : U}
      %eb : {R.check_hunks(List.append(&2, R.Line, a, []), _, [R.one_hunk([], a, b, [], ctx)], List.length(&2, R.Line, b), List.length(&2, R.Line, a)) == Done{Unit{}} : U}
      check_one_hunk([], a, b, [], ctx, not_both_nil(a, b, hne))
    case False{}:
      -L = List<&2, R.Line>
      +sp = strip_pre_eq(a, b)
      -P = {a == List.append(&2, R.Line, sp_pre(R.strip_pre(a, b)), sp_ra(R.strip_pre(a, b))) : L}
      -Q = {b == List.append(&2, R.Line, sp_pre(R.strip_pre(a, b)), sp_rb(R.strip_pre(a, b))) : L}
      witness3_split(R.strip_pre(a, b), a, b, ctx, hne, fst(P, Q, sp), snd(P, Q, sp))

def witness3_eq(+same: Bool, +a: List<&2, R.Line>, +b: List<&2, R.Line>, +ctx: Nat, +max_work: Nat, +hs: {R.lines_eq(a, b) == same : Bool}) -> {Laws.check_diff(a, b, R.ref_diff.eq(same, a, b, ctx, max_work)) == Done{Unit{}} : Result<&2, &2, Nat, Unit>}:
  match same:
    case True{}:
      -U = Result<&2, &2, Nat, Unit>
      +e = Equal.sym(Bool, R.lines_eq(a, b), True{}, hs)
      %e : {R.guard(Unit, _, 14n, Done{Unit{}}) == Done{Unit{}} : U}
      {==}
    case False{}:
      witness3_budget(Nat.is_gt(Nat.add(List.length(&2, R.Line, a), List.length(&2, R.Line, b)), max_work), a, b, ctx, hs)

def Laws.law3_ref_diff_witness(a, b, ctx, max_work):
  witness3_eq(R.lines_eq(a, b), a, b, ctx, max_work, {==})

# ================================================================ R30

def implies_refl(+m: Bool) -> {Laws.implies(m, m) == True{} : Bool}:
  match m:
    case False{}:
      {==}
    case True{}:
      {==}

def and_not_self(+m: Bool) -> {Bool.and(Bool.not(m), m) == False{} : Bool}:
  match m:
    case False{}:
      {==}
    case True{}:
      {==}

def implies_true_r(+a: Bool) -> {Laws.implies(a, True{}) == True{} : Bool}:
  match a:
    case False{}:
      {==}
    case True{}:
      {==}

def impl_or_false(+a: Bool) -> {Laws.implies(Bool.or(a, False{}), a) == True{} : Bool}:
  match a:
    case False{}:
      {==}
    case True{}:
      {==}

def bcons_inv(+m: Bool, r: Maybe<&2, List<&2, Bool>>, +ws: List<&2, Bool>, +h: {R.bcons(m, r) == Some{ws} : Maybe<&2, List<&2, Bool>>}) -> Both<{r == Some{List.tail(&2, Bool, ws)} : Maybe<&2, List<&2, Bool>>}, {ws == m <> List.tail(&2, Bool, ws) : List<&2, Bool>}>:
  match r:
    case None{}:
      absurd(Both<{None{} == Some{List.tail(&2, Bool, ws)} : Maybe<&2, List<&2, Bool>>}, {ws == m <> List.tail(&2, Bool, ws) : List<&2, Bool>}>, none_ne_some(List<&2, Bool>, ws, h))
    case Some{+w}:
      +e = some_inj(List<&2, Bool>, m <> w, ws, h)
      %e : Both<{Some{w} == Some{List.tail(&2, Bool, _)} : Maybe<&2, List<&2, Bool>>}, {_ == m <> List.tail(&2, Bool, _) : List<&2, Bool>}>
      Both{{==}, {==}}

def only_adds_refl(ls: List<&2, R.DLine>, +ms: List<&2, Bool>, +x: Nat) -> {Laws.only_adds_with(ls, ms, ms, x) == True{} : Bool}:
  match ls:
    case Nil{}:
      {==}
    case Con{+dl, +t}:
      match ms:
        case Nil{}:
          {==}
        case Con{+m, +mt}:
          +e1 = Equal.sym(Bool, Laws.implies(m, m), True{}, implies_refl(m))
          +e2 = Equal.sym(Bool, Bool.and(Bool.not(m), m), False{}, and_not_self(m))
          %e1 : {Bool.and(_, Bool.and(Laws.implies(Bool.and(Bool.not(m), m), Bool.and(R.is_add(dl), Nat.is_eq(R.line_text(dl), x))), Laws.only_adds_with(t, mt, mt, x))) == True{} : Bool}
          %e2 : {Bool.and(Laws.implies(_, Bool.and(R.is_add(dl), Nat.is_eq(R.line_text(dl), x))), Laws.only_adds_with(t, mt, mt, x)) == True{} : Bool}
          only_adds_refl(t, mt, x)

def stage_ok_refl(ls: List<&2, R.DLine>, +ms: List<&2, Bool>) -> {Laws.stage_ok(ls, ms, ms) == True{} : Bool}:
  match ls:
    case Nil{}:
      {==}
    case Con{+dl, +t}:
      match ms:
        case Nil{}:
          {==}
        case Con{+m, +mt}:
          +X = Bool.and(R.is_rem_no_eol(dl), Bool.and(Laws.sel_twin(t, mt, R.line_text(dl)), Laws.only_adds_with(t, mt, mt, R.line_text(dl))))
          +e1 = Equal.sym(Bool, Laws.implies(m, m), True{}, implies_refl(m))
          +e2 = Equal.sym(Bool, Bool.and(Bool.not(m), m), False{}, and_not_self(m))
          %e1 : {Bool.and(_, Bool.pick(Bool, Bool.and(Bool.not(m), m), X, Laws.stage_ok(t, mt, mt))) == True{} : Bool}
          %e2 : {Bool.pick(Bool, _, X, Laws.stage_ok(t, mt, mt)) == True{} : Bool}
          stage_ok_refl(t, mt)

def adds_only_refl(ls: List<&2, R.DLine>, +ms: List<&2, Bool>) -> {Laws.adds_only(ls, ms, ms) == True{} : Bool}:
  match ls:
    case Nil{}:
      {==}
    case Con{+dl, +t}:
      match ms:
        case Nil{}:
          {==}
        case Con{+m, +mt}:
          +e1 = Equal.sym(Bool, Laws.implies(m, m), True{}, implies_refl(m))
          +e2 = Equal.sym(Bool, Bool.and(Bool.not(m), m), False{}, and_not_self(m))
          %e1 : {Bool.and(_, Bool.and(Laws.implies(Bool.and(Bool.not(m), m), R.is_add(dl)), Laws.adds_only(t, mt, mt))) == True{} : Bool}
          %e2 : {Bool.and(Laws.implies(_, R.is_add(dl)), Laws.adds_only(t, mt, mt)) == True{} : Bool}
          adds_only_refl(t, mt)

def twin_at(b: Bool, +dl: R.DLine, +t: List<&2, R.DLine>, +m: Bool, +mt: List<&2, Bool>, +x: Nat, +ws: List<&2, Bool>, +hb: {Bool.and(R.is_add(dl), Nat.is_eq(R.line_text(dl), x)) == b : Bool}, ih: @w: List<&2, Bool> -> {R.twin(t, mt, x) == Some{w} : Maybe<&2, List<&2, Bool>>} -> Both<{Laws.sel_twin(t, w, x) == True{} : Bool}, {Laws.only_adds_with(t, mt, w, x) == True{} : Bool}>, +h: {Bool.pick(Maybe<&2, List<&2, Bool>>, b, Some{True{} <> mt}, R.bcons(m, R.twin(t, mt, x))) == Some{ws} : Maybe<&2, List<&2, Bool>>}) -> Both<{Laws.sel_twin(dl <> t, ws, x) == True{} : Bool}, {Laws.only_adds_with(dl <> t, m <> mt, ws, x) == True{} : Bool}>:
  match b:
    case True{}:
      +C = Bool.and(R.is_add(dl), Nat.is_eq(R.line_text(dl), x))
      +ew = some_inj(List<&2, Bool>, True{} <> mt, ws, h)
      +sc = Equal.sym(Bool, C, True{}, hb)
      +i1 = Equal.sym(Bool, Laws.implies(m, True{}), True{}, implies_true_r(m))
      +i2 = Equal.sym(Bool, Laws.implies(Bool.and(Bool.not(m), True{}), True{}), True{}, implies_true_r(Bool.and(Bool.not(m), True{})))
      %ew : Both<{Laws.sel_twin(dl <> t, _, x) == True{} : Bool}, {Laws.only_adds_with(dl <> t, m <> mt, _, x) == True{} : Bool}>
      %sc : Both<{Bool.or(_, Laws.sel_twin(t, mt, x)) == True{} : Bool}, {Bool.and(Laws.implies(m, True{}), Bool.and(Laws.implies(Bool.and(Bool.not(m), True{}), _), Laws.only_adds_with(t, mt, mt, x))) == True{} : Bool}>
      %i1 : Both<{True{} == True{} : Bool}, {Bool.and(_, Bool.and(Laws.implies(Bool.and(Bool.not(m), True{}), True{}), Laws.only_adds_with(t, mt, mt, x))) == True{} : Bool}>
      %i2 : Both<{True{} == True{} : Bool}, {Bool.and(_, Laws.only_adds_with(t, mt, mt, x)) == True{} : Bool}>
      Both{{==}, only_adds_refl(t, mt, x)}
    case False{}:
      +tw = List.tail(&2, Bool, ws)
      -B1 = {R.twin(t, mt, x) == Some{tw} : Maybe<&2, List<&2, Bool>>}
      -B2 = {ws == m <> tw : List<&2, Bool>}
      +bi = bcons_inv(m, R.twin(t, mt, x), ws, h)
      +r = ih(tw, fst(B1, B2, bi))
      -S1 = {Laws.sel_twin(t, tw, x) == True{} : Bool}
      -S2 = {Laws.only_adds_with(t, mt, tw, x) == True{} : Bool}
      +C = Bool.and(R.is_add(dl), Nat.is_eq(R.line_text(dl), x))
      +ew = Equal.sym(List<&2, Bool>, ws, m <> tw, snd(B1, B2, bi))
      +s1 = Equal.sym(Bool, Laws.sel_twin(t, tw, x), True{}, fst(S1, S2, r))
      +e1 = Equal.sym(Bool, Laws.implies(m, m), True{}, implies_refl(m))
      +e2 = Equal.sym(Bool, Bool.and(Bool.not(m), m), False{}, and_not_self(m))
      +o = or_true_r(Bool.and(m, C))
      %ew : Both<{Laws.sel_twin(dl <> t, _, x) == True{} : Bool}, {Laws.only_adds_with(dl <> t, m <> mt, _, x) == True{} : Bool}>
      %s1 : Both<{Bool.or(Bool.and(m, C), _) == True{} : Bool}, {Bool.and(Laws.implies(m, m), Bool.and(Laws.implies(Bool.and(Bool.not(m), m), C), Laws.only_adds_with(t, mt, tw, x))) == True{} : Bool}>
      %e1 : Both<{Bool.or(Bool.and(m, C), True{}) == True{} : Bool}, {Bool.and(_, Bool.and(Laws.implies(Bool.and(Bool.not(m), m), C), Laws.only_adds_with(t, mt, tw, x))) == True{} : Bool}>
      %e2 : Both<{Bool.or(Bool.and(m, C), True{}) == True{} : Bool}, {Bool.and(Laws.implies(_, C), Laws.only_adds_with(t, mt, tw, x)) == True{} : Bool}>
      Both{o, snd(S1, S2, r)}

def twin_ok(ls: List<&2, R.DLine>, ms: List<&2, Bool>, +x: Nat, +ws: List<&2, Bool>, +h: {R.twin(ls, ms, x) == Some{ws} : Maybe<&2, List<&2, Bool>>}) -> Both<{Laws.sel_twin(ls, ws, x) == True{} : Bool}, {Laws.only_adds_with(ls, ms, ws, x) == True{} : Bool}>:
  match ls:
    case Nil{}:
      absurd(Both<{Laws.sel_twin([], ws, x) == True{} : Bool}, {Laws.only_adds_with([], ms, ws, x) == True{} : Bool}>, none_ne_some(List<&2, Bool>, ws, h))
    case Con{+dl, +t}:
      match ms:
        case Nil{}:
          absurd(Both<{Laws.sel_twin(dl <> t, ws, x) == True{} : Bool}, {Laws.only_adds_with(dl <> t, [], ws, x) == True{} : Bool}>, none_ne_some(List<&2, Bool>, ws, h))
        case Con{+m, +mt}:
          twin_at(Bool.and(R.is_add(dl), Nat.is_eq(R.line_text(dl), x)), dl, t, m, mt, x, ws, {==}, w => hw => twin_ok(t, mt, x, w, hw), h)

def sw_rule(b2: Bool, +dl: R.DLine, +t: List<&2, R.DLine>, +m: Bool, +mt: List<&2, Bool>, +ws: List<&2, Bool>, +hb: {R.is_rem_no_eol(dl) == True{} : Bool}, +hb2: {Bool.and(Bool.not(m), R.any_added_on(t, mt)) == b2 : Bool}, +h: {Bool.pick(Maybe<&2, List<&2, Bool>>, b2, R.bcons(True{}, R.twin(t, mt, R.line_text(dl))), Some{m <> mt}) == Some{ws} : Maybe<&2, List<&2, Bool>>}) -> {Laws.stage_ok(dl <> t, m <> mt, ws) == True{} : Bool}:
  match b2:
    case False{}:
      +ew = some_inj(List<&2, Bool>, m <> mt, ws, h)
      %ew : {Laws.stage_ok(dl <> t, m <> mt, _) == True{} : Bool}
      stage_ok_refl(dl <> t, m <> mt)
    case True{}:
      +x = R.line_text(dl)
      +tw = List.tail(&2, Bool, ws)
      -B1 = {R.twin(t, mt, x) == Some{tw} : Maybe<&2, List<&2, Bool>>}
      -B2 = {ws == True{} <> tw : List<&2, Bool>}
      +bi = bcons_inv(True{}, R.twin(t, mt, x), ws, h)
      -S1 = {Laws.sel_twin(t, tw, x) == True{} : Bool}
      -S2 = {Laws.only_adds_with(t, mt, tw, x) == True{} : Bool}
      +tk = twin_ok(t, mt, x, tw, fst(B1, B2, bi))
      +em = Equal.sym(Bool, m, False{}, not_true_is_false(m, and_l(Bool.not(m), R.any_added_on(t, mt), hb2)))
      +ew = Equal.sym(List<&2, Bool>, ws, True{} <> tw, snd(B1, B2, bi))
      +er = Equal.sym(Bool, R.is_rem_no_eol(dl), True{}, hb)
      +e1 = Equal.sym(Bool, Laws.sel_twin(t, tw, x), True{}, fst(S1, S2, tk))
      +e2 = Equal.sym(Bool, Laws.only_adds_with(t, mt, tw, x), True{}, snd(S1, S2, tk))
      %ew : {Laws.stage_ok(dl <> t, m <> mt, _) == True{} : Bool}
      %em : {Laws.stage_ok(dl <> t, _ <> mt, True{} <> tw) == True{} : Bool}
      %er : {Bool.and(_, Bool.and(Laws.sel_twin(t, tw, x), Laws.only_adds_with(t, mt, tw, x))) == True{} : Bool}
      %e1 : {Bool.and(_, Laws.only_adds_with(t, mt, tw, x)) == True{} : Bool}
      %e2 : {_ == True{} : Bool}
      {==}

def sw_at(b: Bool, +dl: R.DLine, +t: List<&2, R.DLine>, +m: Bool, +mt: List<&2, Bool>, +ws: List<&2, Bool>, +hb: {R.is_rem_no_eol(dl) == b : Bool}, ih: @w: List<&2, Bool> -> {R.widen(R.Stage{}, t, mt) == Some{w} : Maybe<&2, List<&2, Bool>>} -> {Laws.stage_ok(t, mt, w) == True{} : Bool}, +h: {Bool.pick(Maybe<&2, List<&2, Bool>>, b, R.widen.rule(R.Stage{}, dl, m, t, mt), R.bcons(m, R.widen(R.Stage{}, t, mt))) == Some{ws} : Maybe<&2, List<&2, Bool>>}) -> {Laws.stage_ok(dl <> t, m <> mt, ws) == True{} : Bool}:
  match b:
    case True{}:
      sw_rule(Bool.and(Bool.not(m), R.any_added_on(t, mt)), dl, t, m, mt, ws, hb, {==}, h)
    case False{}:
      +tw = List.tail(&2, Bool, ws)
      -B1 = {R.widen(R.Stage{}, t, mt) == Some{tw} : Maybe<&2, List<&2, Bool>>}
      -B2 = {ws == m <> tw : List<&2, Bool>}
      +bi = bcons_inv(m, R.widen(R.Stage{}, t, mt), ws, h)
      +X = Bool.and(R.is_rem_no_eol(dl), Bool.and(Laws.sel_twin(t, tw, R.line_text(dl)), Laws.only_adds_with(t, mt, tw, R.line_text(dl))))
      +ew = Equal.sym(List<&2, Bool>, ws, m <> tw, snd(B1, B2, bi))
      +e1 = Equal.sym(Bool, Laws.implies(m, m), True{}, implies_refl(m))
      +e2 = Equal.sym(Bool, Bool.and(Bool.not(m), m), False{}, and_not_self(m))
      %ew : {Laws.stage_ok(dl <> t, m <> mt, _) == True{} : Bool}
      %e1 : {Bool.and(_, Bool.pick(Bool, Bool.and(Bool.not(m), m), X, Laws.stage_ok(t, mt, tw))) == True{} : Bool}
      %e2 : {Bool.pick(Bool, _, X, Laws.stage_ok(t, mt, tw)) == True{} : Bool}
      ih(tw, fst(B1, B2, bi))

def stage_widen(ls: List<&2, R.DLine>, ms: List<&2, Bool>, +ws: List<&2, Bool>, +h: {R.widen(R.Stage{}, ls, ms) == Some{ws} : Maybe<&2, List<&2, Bool>>}) -> {Laws.stage_ok(ls, ms, ws) == True{} : Bool}:
  match ls:
    case Nil{}:
      {==}
    case Con{+dl, +t}:
      match ms:
        case Nil{}:
          {==}
        case Con{+m, +mt}:
          sw_at(R.is_rem_no_eol(dl), dl, t, m, mt, ws, {==}, w => hw => stage_widen(t, mt, w, hw), h)

def Laws.r30_stage_widen_keeps_text(ls, ms, ws, h):
  stage_widen(ls, ms, ws, h)

def all_added_ok(ls: List<&2, R.DLine>, ms: List<&2, Bool>) -> {Laws.adds_only(ls, ms, R.all_added(ls, ms)) == True{} : Bool}:
  match ls:
    case Nil{}:
      {==}
    case Con{+dl, +t}:
      match ms:
        case Nil{}:
          {==}
        case Con{+m, +mt}:
          match m:
            case True{}:
              +A = R.is_add(dl)
              +o = Equal.sym(Bool, Bool.or(A, True{}), True{}, or_true_r(A))
              %o : {Bool.and(_, Laws.adds_only(t, mt, R.all_added(t, mt))) == True{} : Bool}
              all_added_ok(t, mt)
            case False{}:
              +A = R.is_add(dl)
              +o = Equal.sym(Bool, Laws.implies(Bool.or(A, False{}), A), True{}, impl_or_false(A))
              %o : {Bool.and(_, Laws.adds_only(t, mt, R.all_added(t, mt))) == True{} : Bool}
              all_added_ok(t, mt)

def uw_rule(m: Bool, +dl: R.DLine, +t: List<&2, R.DLine>, +mt: List<&2, Bool>, +ws: List<&2, Bool>, +h: {R.widen.rule(R.Unstage{}, dl, m, t, mt) == Some{ws} : Maybe<&2, List<&2, Bool>>}) -> {Laws.adds_only(dl <> t, m <> mt, ws) == True{} : Bool}:
  match m:
    case False{}:
      +ew = some_inj(List<&2, Bool>, False{} <> mt, ws, h)
      %ew : {Laws.adds_only(dl <> t, False{} <> mt, _) == True{} : Bool}
      adds_only_refl(dl <> t, False{} <> mt)
    case True{}:
      +ew = some_inj(List<&2, Bool>, True{} <> R.all_added(t, mt), ws, h)
      %ew : {Laws.adds_only(dl <> t, True{} <> mt, _) == True{} : Bool}
      all_added_ok(t, mt)

def uw_at(b: Bool, +dl: R.DLine, +t: List<&2, R.DLine>, +m: Bool, +mt: List<&2, Bool>, +ws: List<&2, Bool>, ih: @w: List<&2, Bool> -> {R.widen(R.Unstage{}, t, mt) == Some{w} : Maybe<&2, List<&2, Bool>>} -> {Laws.adds_only(t, mt, w) == True{} : Bool}, +h: {Bool.pick(Maybe<&2, List<&2, Bool>>, b, R.widen.rule(R.Unstage{}, dl, m, t, mt), R.bcons(m, R.widen(R.Unstage{}, t, mt))) == Some{ws} : Maybe<&2, List<&2, Bool>>}) -> {Laws.adds_only(dl <> t, m <> mt, ws) == True{} : Bool}:
  match b:
    case True{}:
      uw_rule(m, dl, t, mt, ws, h)
    case False{}:
      +tw = List.tail(&2, Bool, ws)
      -B1 = {R.widen(R.Unstage{}, t, mt) == Some{tw} : Maybe<&2, List<&2, Bool>>}
      -B2 = {ws == m <> tw : List<&2, Bool>}
      +bi = bcons_inv(m, R.widen(R.Unstage{}, t, mt), ws, h)
      +ew = Equal.sym(List<&2, Bool>, ws, m <> tw, snd(B1, B2, bi))
      +e1 = Equal.sym(Bool, Laws.implies(m, m), True{}, implies_refl(m))
      +e2 = Equal.sym(Bool, Bool.and(Bool.not(m), m), False{}, and_not_self(m))
      %ew : {Laws.adds_only(dl <> t, m <> mt, _) == True{} : Bool}
      %e1 : {Bool.and(_, Bool.and(Laws.implies(Bool.and(Bool.not(m), m), R.is_add(dl)), Laws.adds_only(t, mt, tw))) == True{} : Bool}
      %e2 : {Bool.and(Laws.implies(_, R.is_add(dl)), Laws.adds_only(t, mt, tw)) == True{} : Bool}
      ih(tw, fst(B1, B2, bi))

def unstage_widen(ls: List<&2, R.DLine>, ms: List<&2, Bool>, +ws: List<&2, Bool>, +h: {R.widen(R.Unstage{}, ls, ms) == Some{ws} : Maybe<&2, List<&2, Bool>>}) -> {Laws.adds_only(ls, ms, ws) == True{} : Bool}:
  match ls:
    case Nil{}:
      {==}
    case Con{+dl, +t}:
      match ms:
        case Nil{}:
          {==}
        case Con{+m, +mt}:
          uw_at(R.is_rem_no_eol(dl), dl, t, m, mt, ws, w => hw => unstage_widen(t, mt, w, hw), h)

def Laws.r30_unstage_widen_only_adds(ls, ms, ws, h):
  unstage_widen(ls, ms, ws, h)

def bcons_some(+m: Bool, r: Maybe<&2, List<&2, Bool>>, +h: {Maybe.is_some(&2, List<&2, Bool>, r) == True{} : Bool}) -> {Maybe.is_some(&2, List<&2, Bool>, R.bcons(m, r)) == True{} : Bool}:
  match r:
    case None{}:
      absurd({False{} == True{} : Bool}, false_ne_true(h))
    case Some{_}:
      {==}

def un_at(b: Bool, +dl: R.DLine, +t: List<&2, R.DLine>, m: Bool, +mt: List<&2, Bool>, +ih: {Maybe.is_some(&2, List<&2, Bool>, R.widen(R.Unstage{}, t, mt)) == True{} : Bool}) -> {Maybe.is_some(&2, List<&2, Bool>, Bool.pick(Maybe<&2, List<&2, Bool>>, b, R.widen.rule(R.Unstage{}, dl, m, t, mt), R.bcons(m, R.widen(R.Unstage{}, t, mt)))) == True{} : Bool}:
  match b:
    case True{}:
      match m:
        case True{}:
          {==}
        case False{}:
          {==}
    case False{}:
      bcons_some(m, R.widen(R.Unstage{}, t, mt), ih)

def Laws.r30_unstage_never_refuses(ls, ms):
  match ls:
    case Nil{}:
      {==}
    case Con{+dl, +t}:
      match ms:
        case Nil{}:
          {==}
        case Con{+m, +mt}:
          un_at(R.is_rem_no_eol(dl), dl, t, m, mt, Laws.r30_unstage_never_refuses(t, mt))

def ndisc(n: Nat) -> Type:
  match n:
    case 0n:
      Unit
    case 1n+_:
      Empty

def zero_ne_succ(+n: Nat, +h: {0n == 1n+n : Nat}) -> Empty:
  %h : ndisc(_)
  Unit{}

def succ_ne_zero(+n: Nat, +h: {1n+n == 0n : Nat}) -> Empty:
  zero_ne_succ(n, Equal.sym(Nat, 1n+n, 0n, h))

def npred(n: Nat) -> Nat:
  match n:
    case 0n:
      0n
    case 1n+p:
      p

def succ_inj(+a: Nat, +b: Nat, +h: {1n+a == 1n+b : Nat}) -> {a == b : Nat}:
  Equal.cong(Nat, Nat, x => npred(x), 1n+a, 1n+b, h)

def twin_len_at(b: Bool, +m: Bool, +mt: List<&2, Bool>, +t: List<&2, R.DLine>, +x: Nat, +ws: List<&2, Bool>, ih: @w: List<&2, Bool> -> {R.twin(t, mt, x) == Some{w} : Maybe<&2, List<&2, Bool>>} -> {List.length(&2, Bool, w) == List.length(&2, Bool, mt) : Nat}, +h: {Bool.pick(Maybe<&2, List<&2, Bool>>, b, Some{True{} <> mt}, R.bcons(m, R.twin(t, mt, x))) == Some{ws} : Maybe<&2, List<&2, Bool>>}) -> {List.length(&2, Bool, ws) == 1n+List.length(&2, Bool, mt) : Nat}:
  match b:
    case True{}:
      +ew = some_inj(List<&2, Bool>, True{} <> mt, ws, h)
      %ew : {List.length(&2, Bool, _) == 1n+List.length(&2, Bool, mt) : Nat}
      {==}
    case False{}:
      +tw = List.tail(&2, Bool, ws)
      -B1 = {R.twin(t, mt, x) == Some{tw} : Maybe<&2, List<&2, Bool>>}
      -B2 = {ws == m <> tw : List<&2, Bool>}
      +bi = bcons_inv(m, R.twin(t, mt, x), ws, h)
      +ew = Equal.sym(List<&2, Bool>, ws, m <> tw, snd(B1, B2, bi))
      %ew : {List.length(&2, Bool, _) == 1n+List.length(&2, Bool, mt) : Nat}
      Equal.cong(Nat, Nat, n => 1n+n, List.length(&2, Bool, tw), List.length(&2, Bool, mt), ih(tw, fst(B1, B2, bi)))

def twin_len(ls: List<&2, R.DLine>, ms: List<&2, Bool>, +x: Nat, +ws: List<&2, Bool>, +h: {R.twin(ls, ms, x) == Some{ws} : Maybe<&2, List<&2, Bool>>}) -> {List.length(&2, Bool, ws) == List.length(&2, Bool, ms) : Nat}:
  match ls:
    case Nil{}:
      absurd({List.length(&2, Bool, ws) == List.length(&2, Bool, ms) : Nat}, none_ne_some(List<&2, Bool>, ws, h))
    case Con{+dl, +t}:
      match ms:
        case Nil{}:
          absurd({List.length(&2, Bool, ws) == 0n : Nat}, none_ne_some(List<&2, Bool>, ws, h))
        case Con{+m, +mt}:
          twin_len_at(Bool.and(R.is_add(dl), Nat.is_eq(R.line_text(dl), x)), m, mt, t, x, ws, w => hw => twin_len(t, mt, x, w, hw), h)

def all_added_len(ls: List<&2, R.DLine>, ms: List<&2, Bool>, +hl: {List.length(&2, R.DLine, ls) == List.length(&2, Bool, ms) : Nat}) -> {List.length(&2, Bool, R.all_added(ls, ms)) == List.length(&2, R.DLine, ls) : Nat}:
  match ls:
    case Nil{}:
      match ms:
        case Nil{}:
          {==}
        case Con{_, +mt}:
          absurd({0n == 0n : Nat}, zero_ne_succ(List.length(&2, Bool, mt), hl))
    case Con{_, +t}:
      match ms:
        case Nil{}:
          absurd({0n == 1n+List.length(&2, R.DLine, t) : Nat}, succ_ne_zero(List.length(&2, R.DLine, t), hl))
        case Con{_, +mt}:
          +ht = succ_inj(List.length(&2, R.DLine, t), List.length(&2, Bool, mt), hl)
          Equal.cong(Nat, Nat, n => 1n+n, List.length(&2, Bool, R.all_added(t, mt)), List.length(&2, R.DLine, t), all_added_len(t, mt, ht))

def wl_stage_rule(b2: Bool, +dl: R.DLine, +t: List<&2, R.DLine>, +m: Bool, +mt: List<&2, Bool>, +ws: List<&2, Bool>, +ht: {List.length(&2, R.DLine, t) == List.length(&2, Bool, mt) : Nat}, +h: {Bool.pick(Maybe<&2, List<&2, Bool>>, b2, R.bcons(True{}, R.twin(t, mt, R.line_text(dl))), Some{m <> mt}) == Some{ws} : Maybe<&2, List<&2, Bool>>}) -> {List.length(&2, Bool, ws) == 1n+List.length(&2, R.DLine, t) : Nat}:
  match b2:
    case False{}:
      +ew = some_inj(List<&2, Bool>, m <> mt, ws, h)
      %ew : {List.length(&2, Bool, _) == 1n+List.length(&2, R.DLine, t) : Nat}
      Equal.cong(Nat, Nat, n => 1n+n, List.length(&2, Bool, mt), List.length(&2, R.DLine, t), Equal.sym(Nat, List.length(&2, R.DLine, t), List.length(&2, Bool, mt), ht))
    case True{}:
      +tw = List.tail(&2, Bool, ws)
      -B1 = {R.twin(t, mt, R.line_text(dl)) == Some{tw} : Maybe<&2, List<&2, Bool>>}
      -B2 = {ws == True{} <> tw : List<&2, Bool>}
      +bi = bcons_inv(True{}, R.twin(t, mt, R.line_text(dl)), ws, h)
      +ew = Equal.sym(List<&2, Bool>, ws, True{} <> tw, snd(B1, B2, bi))
      +etw = Equal.trans(Nat, List.length(&2, Bool, tw), List.length(&2, Bool, mt), List.length(&2, R.DLine, t), twin_len(t, mt, R.line_text(dl), tw, fst(B1, B2, bi)), Equal.sym(Nat, List.length(&2, R.DLine, t), List.length(&2, Bool, mt), ht))
      %ew : {List.length(&2, Bool, _) == 1n+List.length(&2, R.DLine, t) : Nat}
      Equal.cong(Nat, Nat, n => 1n+n, List.length(&2, Bool, tw), List.length(&2, R.DLine, t), etw)

def wl_rule(dir: R.Dir, +dl: R.DLine, +t: List<&2, R.DLine>, +m: Bool, +mt: List<&2, Bool>, +ws: List<&2, Bool>, +ht: {List.length(&2, R.DLine, t) == List.length(&2, Bool, mt) : Nat}, +h: {R.widen.rule(dir, dl, m, t, mt) == Some{ws} : Maybe<&2, List<&2, Bool>>}) -> {List.length(&2, Bool, ws) == 1n+List.length(&2, R.DLine, t) : Nat}:
  match dir:
    case R.Stage{}:
      wl_stage_rule(Bool.and(Bool.not(m), R.any_added_on(t, mt)), dl, t, m, mt, ws, ht, h)
    case R.Unstage{}:
      match m:
        case False{}:
          +ew = some_inj(List<&2, Bool>, False{} <> mt, ws, h)
          %ew : {List.length(&2, Bool, _) == 1n+List.length(&2, R.DLine, t) : Nat}
          Equal.cong(Nat, Nat, n => 1n+n, List.length(&2, Bool, mt), List.length(&2, R.DLine, t), Equal.sym(Nat, List.length(&2, R.DLine, t), List.length(&2, Bool, mt), ht))
        case True{}:
          +ew = some_inj(List<&2, Bool>, True{} <> R.all_added(t, mt), ws, h)
          %ew : {List.length(&2, Bool, _) == 1n+List.length(&2, R.DLine, t) : Nat}
          Equal.cong(Nat, Nat, n => 1n+n, List.length(&2, Bool, R.all_added(t, mt)), List.length(&2, R.DLine, t), all_added_len(t, mt, ht))
    case R.Discard{}:
      +ew = some_inj(List<&2, Bool>, m <> mt, ws, h)
      %ew : {List.length(&2, Bool, _) == 1n+List.length(&2, R.DLine, t) : Nat}
      Equal.cong(Nat, Nat, n => 1n+n, List.length(&2, Bool, mt), List.length(&2, R.DLine, t), Equal.sym(Nat, List.length(&2, R.DLine, t), List.length(&2, Bool, mt), ht))

def wl_at(b: Bool, +dir: R.Dir, +dl: R.DLine, +t: List<&2, R.DLine>, +m: Bool, +mt: List<&2, Bool>, +ws: List<&2, Bool>, +ht: {List.length(&2, R.DLine, t) == List.length(&2, Bool, mt) : Nat}, ih: @w: List<&2, Bool> -> {R.widen(dir, t, mt) == Some{w} : Maybe<&2, List<&2, Bool>>} -> {List.length(&2, Bool, w) == List.length(&2, R.DLine, t) : Nat}, +h: {Bool.pick(Maybe<&2, List<&2, Bool>>, b, R.widen.rule(dir, dl, m, t, mt), R.bcons(m, R.widen(dir, t, mt))) == Some{ws} : Maybe<&2, List<&2, Bool>>}) -> {List.length(&2, Bool, ws) == 1n+List.length(&2, R.DLine, t) : Nat}:
  match b:
    case True{}:
      wl_rule(dir, dl, t, m, mt, ws, ht, h)
    case False{}:
      +tw = List.tail(&2, Bool, ws)
      -B1 = {R.widen(dir, t, mt) == Some{tw} : Maybe<&2, List<&2, Bool>>}
      -B2 = {ws == m <> tw : List<&2, Bool>}
      +bi = bcons_inv(m, R.widen(dir, t, mt), ws, h)
      +ew = Equal.sym(List<&2, Bool>, ws, m <> tw, snd(B1, B2, bi))
      %ew : {List.length(&2, Bool, _) == 1n+List.length(&2, R.DLine, t) : Nat}
      Equal.cong(Nat, Nat, n => 1n+n, List.length(&2, Bool, tw), List.length(&2, R.DLine, t), ih(tw, fst(B1, B2, bi)))

def widen_len(+dir: R.Dir, ls: List<&2, R.DLine>, ms: List<&2, Bool>, +ws: List<&2, Bool>, +hl: {List.length(&2, R.DLine, ls) == List.length(&2, Bool, ms) : Nat}, +h: {R.widen(dir, ls, ms) == Some{ws} : Maybe<&2, List<&2, Bool>>}) -> {List.length(&2, Bool, ws) == List.length(&2, R.DLine, ls) : Nat}:
  match ls:
    case Nil{}:
      match ms:
        case Nil{}:
          +ew = some_inj(List<&2, Bool>, [], ws, h)
          %ew : {List.length(&2, Bool, _) == 0n : Nat}
          {==}
        case Con{_, +mt}:
          absurd({List.length(&2, Bool, ws) == 0n : Nat}, zero_ne_succ(List.length(&2, Bool, mt), hl))
    case Con{+dl, +t}:
      match ms:
        case Nil{}:
          absurd({List.length(&2, Bool, ws) == 1n+List.length(&2, R.DLine, t) : Nat}, succ_ne_zero(List.length(&2, R.DLine, t), hl))
        case Con{+m, +mt}:
          +ht = succ_inj(List.length(&2, R.DLine, t), List.length(&2, Bool, mt), hl)
          wl_at(R.is_rem_no_eol(dl), dir, dl, t, m, mt, ws, ht, w => hw => widen_len(dir, t, mt, w, ht, hw), h)

def Laws.r30_widen_keeps_length(dir, ls, ms, ws, hl, h):
  widen_len(dir, ls, ms, ws, hl, h)
