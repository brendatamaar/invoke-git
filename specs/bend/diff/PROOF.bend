# Proofs of ./LAWS.bend (F3, diff area), one def per law with the law's
# name, plus the lemmas they use. No @unsafe, no `def f?`, no foreign code.
#
# covers: see ./LAWS.bend
# sync: unconfirmed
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
