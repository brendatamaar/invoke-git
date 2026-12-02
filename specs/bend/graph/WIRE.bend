# Wire codec between crates/graph/tests/conformance.rs and RUN.bend (F3).
#
# covers: crates/graph/tests/conformance.rs (encoder: frame, case, commit,
#           row, edge and lane-target layout), crates/graph/tests/common/bend.rs
#           (leb128)
# sync: unconfirmed
#
# Two layers, both proved round-trip in PROOF.bend (`wire_round_trip`):
# - bytes <-> tokens: every token is an unsigned LEB128 number (low 7-bit
#   group first, high bit set on all but the last byte; 0 is one byte 0).
#   Bytes are Nat values 0..255 (RUN.bend converts the U32 bytes it reads).
# - tokens <-> frame:
#     frame  = 73 71 67 70 ("IGCF") 1 (version) mode count case*
#     case   = n commit* m row* k lane*      (all `layout.rows()`, all lanes)
#     commit = id n parent* truncated
#     row    = column color merge truncated width
#              n edge* (edges_in) n edge* (edges_out) n edge* (passing)
#     edge   = column color
#     lane   = 0 (free) | 1 target            (`lane_targets()`)
#   Booleans are 0/1. Modes: 0 echo, 14 law14.
import Base
import ./REF.bend as R

# ================================================================ bytes <-> tokens

# Base-128 digits, least significant first, with no trailing zero digit.
def inc.k(carry: Bool, +d: Nat, hs: List<&2, Nat>, ihs: List<&2, Nat>) -> List<&2, Nat>:
  match carry:
    case True{}:
      0n <> ihs
    case False{}:
      (1n+d) <> hs

def inc(ds: List<&2, Nat>) -> List<&2, Nat>:
  match ds:
    case Nil{}:
      [1n]
    case Con{+d, +hs}:
      inc.k(Nat.is_eq(d, 127n), d, hs, inc(hs))

def digits(n: Nat) -> List<&2, Nat>:
  match n:
    case 0n:
      []
    case 1n+p:
      inc(digits(p))

def value(ds: List<&2, Nat>) -> Nat:
  match ds:
    case Nil{}:
      0n
    case Con{d, t}:
      Nat.add(d, Nat.mul(value(t), 128n))

def emit.go(tl: List<&2, Nat>, d: Nat, rest: List<&2, Nat>) -> List<&2, Nat>:
  match tl:
    case Nil{}:
      d <> rest
    case Con{h, t}:
      Nat.add(128n, d) <> emit.go(t, h, rest)

def emit(ds: List<&2, Nat>, rest: List<&2, Nat>) -> List<&2, Nat>:
  match ds:
    case Nil{}:
      0n <> rest
    case Con{d, tl}:
      emit.go(tl, d, rest)

# LEB128 bytes of `n`, in front of `rest`.
def enc_nat(n: Nat, rest: List<&2, Nat>) -> List<&2, Nat>:
  emit(digits(n), rest)

# The bytes of the tokens `ts`, in front of `rest` (specification).
def bytes_of(ts: List<&2, Nat>, rest: List<&2, Nat>) -> List<&2, Nat>:
  match ts:
    case Nil{}:
      rest
    case Con{t, tt}:
      enc_nat(t, bytes_of(tt, rest))

# Tail-recursive twin of `bytes_of` over the reversed tokens (a batch has
# millions of bytes; Bend's runtime has a bounded stack).
def bytes_rev(rts: List<&2, Nat>, acc: List<&2, Nat>) -> List<&2, Nat>:
  match rts:
    case Nil{}:
      acc
    case Con{t, tt}:
      bytes_rev(tt, enc_nat(t, acc))

def bytes(ts: List<&2, Nat>) -> List<&2, Nat>:
  bytes_rev(List.reverse(&2, Nat, ts), [])

def cons_m(+n: Nat, m: Maybe<&2, List<&2, Nat>>) -> Maybe<&2, List<&2, Nat>>:
  match m:
    case None{}:
      None{}
    case Some{ts}:
      Some{n <> ts}

def step.cont(lo: Nat, ts: List<&2, Nat>) -> Maybe<&2, List<&2, Nat>>:
  match ts:
    case Nil{}:
      None{}
    case Con{h, t}:
      Some{Nat.add(lo, Nat.mul(h, 128n)) <> t}

def step.k(last: Bool, +b: Nat, ts: List<&2, Nat>) -> Maybe<&2, List<&2, Nat>>:
  match last:
    case True{}:
      Some{b <> ts}
    case False{}:
      step.cont(Nat.sub(b, 128n), ts)

# Read byte `b` in front of the tokens `m` of the bytes after it: a byte
# below 128 ends a token, a byte from 128 up continues the token after it.
def step(+b: Nat, m: Maybe<&2, List<&2, Nat>>) -> Maybe<&2, List<&2, Nat>>:
  match m:
    case None{}:
      None{}
    case Some{ts}:
      step.k(Nat.is_lt(b, 128n), b, ts)

# The tokens of the byte stream `bs` in front of the tokens `m` of what
# follows it (specification); None if a token is cut off.
def tokens_of(bs: List<&2, Nat>, m: Maybe<&2, List<&2, Nat>>) -> Maybe<&2, List<&2, Nat>>:
  match bs:
    case Nil{}:
      m
    case Con{b, t}:
      step(b, tokens_of(t, m))

# Tail-recursive twin of `tokens_of` over the reversed bytes.
def tokens_rev(rbs: List<&2, Nat>, m: Maybe<&2, List<&2, Nat>>) -> Maybe<&2, List<&2, Nat>>:
  match rbs m:
    case Nil{} _:
      m
    case Con{_, _} None{}:
      None{}
    case Con{+b, t} Some{ts}:
      tokens_rev(t, step.k(Nat.is_lt(b, 128n), b, ts))

def tokens(bs: List<&2, Nat>) -> Maybe<&2, List<&2, Nat>>:
  tokens_rev(List.reverse(&2, Nat, bs), Some{[]})

# ================================================================ frame

type Frame is Data:
  Frame{mode: Nat, cases: List<&2, R.Case>}

# A parse result: value, tokens left, and whether every token was there and
# well formed (a parser never fails half way; it reports `ok = False`).
type Pr<-A: Data> is Data:
  Pr{val: A, rest: List<&2, Nat>, ok: Bool}

def Pr.val(-A: Data, p: Pr<A>) -> A:
  match p:
    case Pr{v, _, _}:
      v

def Pr.rest(-A: Data, p: Pr<A>) -> List<&2, Nat>:
  match p:
    case Pr{_, r, _}:
      r

def Pr.ok(-A: Data, p: Pr<A>) -> Bool:
  match p:
    case Pr{_, _, ok}:
      ok

# ---- Nat

def p_nat(ts: List<&2, Nat>) -> Pr<Nat>:
  match ts:
    case Nil{}:
      Pr{0n, [], False{}}
    case Con{h, t}:
      Pr{h, t, True{}}

# ---- Bool

def s_bool(b: Bool, rest: List<&2, Nat>) -> List<&2, Nat>:
  match b:
    case True{}:
      1n <> rest
    case False{}:
      0n <> rest

def nat_bool(n: Nat) -> Bool:
  match n:
    case 0n:
      False{}
    case 1n+_:
      True{}

def p_bool(ts: List<&2, Nat>) -> Pr<Bool>:
  +n = p_nat(ts)
  Pr{nat_bool(Pr.val(Nat, n)), Pr.rest(Nat, n), Bool.and(Pr.ok(Nat, n), Nat.is_lt(Pr.val(Nat, n), 2n))}

# ---- list of Nat (parents)

def s_nat(n: Nat, rest: List<&2, Nat>) -> List<&2, Nat>:
  n <> rest

def s_nats.go(xs: List<&2, Nat>, rest: List<&2, Nat>) -> List<&2, Nat>:
  match xs:
    case Nil{}:
      rest
    case Con{x, t}:
      s_nat(x, s_nats.go(t, rest))

def s_nats(+xs: List<&2, Nat>, rest: List<&2, Nat>) -> List<&2, Nat>:
  List.length(&2, Nat, xs) <> s_nats.go(xs, rest)

def p_nats.cons(+x: Pr<Nat>, +r: Pr<List<&2, Nat>>) -> Pr<List<&2, Nat>>:
  Pr{Pr.val(Nat, x) <> Pr.val(List<&2, Nat>, r), Pr.rest(List<&2, Nat>, r), Bool.and(Pr.ok(Nat, x), Pr.ok(List<&2, Nat>, r))}

def p_nats.go(k: Nat, ts: List<&2, Nat>) -> Pr<List<&2, Nat>>:
  match k:
    case 0n:
      Pr{[], ts, True{}}
    case 1n+j:
      +x = p_nat(ts)
      p_nats.cons(x, p_nats.go(j, Pr.rest(Nat, x)))

def p_nats.fin(ok: Bool, +r: Pr<List<&2, Nat>>) -> Pr<List<&2, Nat>>:
  Pr{Pr.val(List<&2, Nat>, r), Pr.rest(List<&2, Nat>, r), Bool.and(ok, Pr.ok(List<&2, Nat>, r))}

def p_nats.k(+n: Pr<Nat>) -> Pr<List<&2, Nat>>:
  p_nats.fin(Pr.ok(Nat, n), p_nats.go(Pr.val(Nat, n), Pr.rest(Nat, n)))

def p_nats(ts: List<&2, Nat>) -> Pr<List<&2, Nat>>:
  p_nats.k(p_nat(ts))

# ---- Edge and list of Edge

def s_edge(e: R.Edge, rest: List<&2, Nat>) -> List<&2, Nat>:
  match e:
    case R.Edge{c, k}:
      c <> (k <> rest)

def p_edge(ts: List<&2, Nat>) -> Pr<R.Edge>:
  +a = p_nat(ts)
  +b = p_nat(Pr.rest(Nat, a))
  Pr{R.Edge{Pr.val(Nat, a), Pr.val(Nat, b)}, Pr.rest(Nat, b), Bool.and(Pr.ok(Nat, a), Pr.ok(Nat, b))}

def s_edges.go(xs: List<&2, R.Edge>, rest: List<&2, Nat>) -> List<&2, Nat>:
  match xs:
    case Nil{}:
      rest
    case Con{x, t}:
      s_edge(x, s_edges.go(t, rest))

def s_edges(+xs: List<&2, R.Edge>, rest: List<&2, Nat>) -> List<&2, Nat>:
  List.length(&2, R.Edge, xs) <> s_edges.go(xs, rest)

def p_edges.cons(+x: Pr<R.Edge>, +r: Pr<List<&2, R.Edge>>) -> Pr<List<&2, R.Edge>>:
  Pr{Pr.val(R.Edge, x) <> Pr.val(List<&2, R.Edge>, r), Pr.rest(List<&2, R.Edge>, r), Bool.and(Pr.ok(R.Edge, x), Pr.ok(List<&2, R.Edge>, r))}

def p_edges.go(k: Nat, ts: List<&2, Nat>) -> Pr<List<&2, R.Edge>>:
  match k:
    case 0n:
      Pr{[], ts, True{}}
    case 1n+j:
      +x = p_edge(ts)
      p_edges.cons(x, p_edges.go(j, Pr.rest(R.Edge, x)))

def p_edges.fin(ok: Bool, +r: Pr<List<&2, R.Edge>>) -> Pr<List<&2, R.Edge>>:
  Pr{Pr.val(List<&2, R.Edge>, r), Pr.rest(List<&2, R.Edge>, r), Bool.and(ok, Pr.ok(List<&2, R.Edge>, r))}

def p_edges.k(+n: Pr<Nat>) -> Pr<List<&2, R.Edge>>:
  p_edges.fin(Pr.ok(Nat, n), p_edges.go(Pr.val(Nat, n), Pr.rest(Nat, n)))

def p_edges(ts: List<&2, Nat>) -> Pr<List<&2, R.Edge>>:
  p_edges.k(p_nat(ts))

# ---- Commit and list of Commit

def s_commit(c: R.Commit, rest: List<&2, Nat>) -> List<&2, Nat>:
  match c:
    case R.Commit{id, ps, tr}:
      id <> s_nats(ps, s_bool(tr, rest))

def p_commit.c(id: Nat, ps: List<&2, Nat>, ok: Bool, +c: Pr<Bool>) -> Pr<R.Commit>:
  Pr{R.Commit{id, ps, Pr.val(Bool, c)}, Pr.rest(Bool, c), Bool.and(ok, Pr.ok(Bool, c))}

def p_commit.b(id: Nat, ok: Bool, +b: Pr<List<&2, Nat>>) -> Pr<R.Commit>:
  p_commit.c(id, Pr.val(List<&2, Nat>, b), Bool.and(ok, Pr.ok(List<&2, Nat>, b)), p_bool(Pr.rest(List<&2, Nat>, b)))

def p_commit(ts: List<&2, Nat>) -> Pr<R.Commit>:
  +a = p_nat(ts)
  p_commit.b(Pr.val(Nat, a), Pr.ok(Nat, a), p_nats(Pr.rest(Nat, a)))

def s_commits.go(xs: List<&2, R.Commit>, rest: List<&2, Nat>) -> List<&2, Nat>:
  match xs:
    case Nil{}:
      rest
    case Con{x, t}:
      s_commit(x, s_commits.go(t, rest))

def s_commits(+xs: List<&2, R.Commit>, rest: List<&2, Nat>) -> List<&2, Nat>:
  List.length(&2, R.Commit, xs) <> s_commits.go(xs, rest)

def p_commits.cons(+x: Pr<R.Commit>, +r: Pr<List<&2, R.Commit>>) -> Pr<List<&2, R.Commit>>:
  Pr{Pr.val(R.Commit, x) <> Pr.val(List<&2, R.Commit>, r), Pr.rest(List<&2, R.Commit>, r), Bool.and(Pr.ok(R.Commit, x), Pr.ok(List<&2, R.Commit>, r))}

def p_commits.go(k: Nat, ts: List<&2, Nat>) -> Pr<List<&2, R.Commit>>:
  match k:
    case 0n:
      Pr{[], ts, True{}}
    case 1n+j:
      +x = p_commit(ts)
      p_commits.cons(x, p_commits.go(j, Pr.rest(R.Commit, x)))

def p_commits.fin(ok: Bool, +r: Pr<List<&2, R.Commit>>) -> Pr<List<&2, R.Commit>>:
  Pr{Pr.val(List<&2, R.Commit>, r), Pr.rest(List<&2, R.Commit>, r), Bool.and(ok, Pr.ok(List<&2, R.Commit>, r))}

def p_commits.k(+n: Pr<Nat>) -> Pr<List<&2, R.Commit>>:
  p_commits.fin(Pr.ok(Nat, n), p_commits.go(Pr.val(Nat, n), Pr.rest(Nat, n)))

def p_commits(ts: List<&2, Nat>) -> Pr<List<&2, R.Commit>>:
  p_commits.k(p_nat(ts))

# ---- Row and list of Row

def s_row(r: R.Row, rest: List<&2, Nat>) -> List<&2, Nat>:
  match r:
    case R.Row{col, color, merge, tr, w, ins, outs, ps}:
      col <> (color <> s_bool(merge, s_bool(tr, w <> s_edges(ins, s_edges(outs, s_edges(ps, rest))))))

def p_row.h(col: Nat, color: Nat, merge: Bool, tr: Bool, w: Nat, ins: List<&2, R.Edge>, outs: List<&2, R.Edge>, ok: Bool, +h: Pr<List<&2, R.Edge>>) -> Pr<R.Row>:
  Pr{R.Row{col, color, merge, tr, w, ins, outs, Pr.val(List<&2, R.Edge>, h)}, Pr.rest(List<&2, R.Edge>, h), Bool.and(ok, Pr.ok(List<&2, R.Edge>, h))}

def p_row.g(col: Nat, color: Nat, merge: Bool, tr: Bool, w: Nat, ins: List<&2, R.Edge>, ok: Bool, +g: Pr<List<&2, R.Edge>>) -> Pr<R.Row>:
  p_row.h(col, color, merge, tr, w, ins, Pr.val(List<&2, R.Edge>, g), Bool.and(ok, Pr.ok(List<&2, R.Edge>, g)), p_edges(Pr.rest(List<&2, R.Edge>, g)))

def p_row.f(col: Nat, color: Nat, merge: Bool, tr: Bool, w: Nat, ok: Bool, +f: Pr<List<&2, R.Edge>>) -> Pr<R.Row>:
  p_row.g(col, color, merge, tr, w, Pr.val(List<&2, R.Edge>, f), Bool.and(ok, Pr.ok(List<&2, R.Edge>, f)), p_edges(Pr.rest(List<&2, R.Edge>, f)))

def p_row.e(col: Nat, color: Nat, merge: Bool, tr: Bool, ok: Bool, +e: Pr<Nat>) -> Pr<R.Row>:
  p_row.f(col, color, merge, tr, Pr.val(Nat, e), Bool.and(ok, Pr.ok(Nat, e)), p_edges(Pr.rest(Nat, e)))

def p_row.d(col: Nat, color: Nat, merge: Bool, ok: Bool, +d: Pr<Bool>) -> Pr<R.Row>:
  p_row.e(col, color, merge, Pr.val(Bool, d), Bool.and(ok, Pr.ok(Bool, d)), p_nat(Pr.rest(Bool, d)))

def p_row.c(col: Nat, color: Nat, ok: Bool, +c: Pr<Bool>) -> Pr<R.Row>:
  p_row.d(col, color, Pr.val(Bool, c), Bool.and(ok, Pr.ok(Bool, c)), p_bool(Pr.rest(Bool, c)))

def p_row(ts: List<&2, Nat>) -> Pr<R.Row>:
  +a = p_nat(ts)
  +b = p_nat(Pr.rest(Nat, a))
  p_row.c(Pr.val(Nat, a), Pr.val(Nat, b), Bool.and(Pr.ok(Nat, a), Pr.ok(Nat, b)), p_bool(Pr.rest(Nat, b)))

def s_rows.go(xs: List<&2, R.Row>, rest: List<&2, Nat>) -> List<&2, Nat>:
  match xs:
    case Nil{}:
      rest
    case Con{x, t}:
      s_row(x, s_rows.go(t, rest))

def s_rows(+xs: List<&2, R.Row>, rest: List<&2, Nat>) -> List<&2, Nat>:
  List.length(&2, R.Row, xs) <> s_rows.go(xs, rest)

def p_rows.cons(+x: Pr<R.Row>, +r: Pr<List<&2, R.Row>>) -> Pr<List<&2, R.Row>>:
  Pr{Pr.val(R.Row, x) <> Pr.val(List<&2, R.Row>, r), Pr.rest(List<&2, R.Row>, r), Bool.and(Pr.ok(R.Row, x), Pr.ok(List<&2, R.Row>, r))}

def p_rows.go(k: Nat, ts: List<&2, Nat>) -> Pr<List<&2, R.Row>>:
  match k:
    case 0n:
      Pr{[], ts, True{}}
    case 1n+j:
      +x = p_row(ts)
      p_rows.cons(x, p_rows.go(j, Pr.rest(R.Row, x)))

def p_rows.fin(ok: Bool, +r: Pr<List<&2, R.Row>>) -> Pr<List<&2, R.Row>>:
  Pr{Pr.val(List<&2, R.Row>, r), Pr.rest(List<&2, R.Row>, r), Bool.and(ok, Pr.ok(List<&2, R.Row>, r))}

def p_rows.k(+n: Pr<Nat>) -> Pr<List<&2, R.Row>>:
  p_rows.fin(Pr.ok(Nat, n), p_rows.go(Pr.val(Nat, n), Pr.rest(Nat, n)))

def p_rows(ts: List<&2, Nat>) -> Pr<List<&2, R.Row>>:
  p_rows.k(p_nat(ts))

# ---- lane target and list of lane targets

def s_lane(m: Maybe<&2, Nat>, rest: List<&2, Nat>) -> List<&2, Nat>:
  match m:
    case None{}:
      0n <> rest
    case Some{t}:
      1n <> (t <> rest)

def p_lane.k(tag: Nat, ts: List<&2, Nat>) -> Pr<Maybe<&2, Nat>>:
  match tag:
    case 0n:
      Pr{None{}, ts, True{}}
    case 1n+j:
      +t = p_nat(ts)
      Pr{Some{Pr.val(Nat, t)}, Pr.rest(Nat, t), Bool.and(Nat.is_eq(j, 0n), Pr.ok(Nat, t))}

def p_lane(ts: List<&2, Nat>) -> Pr<Maybe<&2, Nat>>:
  +n = p_nat(ts)
  +r = p_lane.k(Pr.val(Nat, n), Pr.rest(Nat, n))
  Pr{Pr.val(Maybe<&2, Nat>, r), Pr.rest(Maybe<&2, Nat>, r), Bool.and(Pr.ok(Nat, n), Pr.ok(Maybe<&2, Nat>, r))}

def s_lanes.go(xs: List<&2, Maybe<&2, Nat>>, rest: List<&2, Nat>) -> List<&2, Nat>:
  match xs:
    case Nil{}:
      rest
    case Con{x, t}:
      s_lane(x, s_lanes.go(t, rest))

def s_lanes(+xs: List<&2, Maybe<&2, Nat>>, rest: List<&2, Nat>) -> List<&2, Nat>:
  List.length(&2, Maybe<&2, Nat>, xs) <> s_lanes.go(xs, rest)

def p_lanes.cons(+x: Pr<Maybe<&2, Nat>>, +r: Pr<List<&2, Maybe<&2, Nat>>>) -> Pr<List<&2, Maybe<&2, Nat>>>:
  Pr{Pr.val(Maybe<&2, Nat>, x) <> Pr.val(List<&2, Maybe<&2, Nat>>, r), Pr.rest(List<&2, Maybe<&2, Nat>>, r), Bool.and(Pr.ok(Maybe<&2, Nat>, x), Pr.ok(List<&2, Maybe<&2, Nat>>, r))}

def p_lanes.go(k: Nat, ts: List<&2, Nat>) -> Pr<List<&2, Maybe<&2, Nat>>>:
  match k:
    case 0n:
      Pr{[], ts, True{}}
    case 1n+j:
      +x = p_lane(ts)
      p_lanes.cons(x, p_lanes.go(j, Pr.rest(Maybe<&2, Nat>, x)))

def p_lanes.fin(ok: Bool, +r: Pr<List<&2, Maybe<&2, Nat>>>) -> Pr<List<&2, Maybe<&2, Nat>>>:
  Pr{Pr.val(List<&2, Maybe<&2, Nat>>, r), Pr.rest(List<&2, Maybe<&2, Nat>>, r), Bool.and(ok, Pr.ok(List<&2, Maybe<&2, Nat>>, r))}

def p_lanes.k(+n: Pr<Nat>) -> Pr<List<&2, Maybe<&2, Nat>>>:
  p_lanes.fin(Pr.ok(Nat, n), p_lanes.go(Pr.val(Nat, n), Pr.rest(Nat, n)))

def p_lanes(ts: List<&2, Nat>) -> Pr<List<&2, Maybe<&2, Nat>>>:
  p_lanes.k(p_nat(ts))

# ---- Case and list of Case

def s_case(k: R.Case, rest: List<&2, Nat>) -> List<&2, Nat>:
  match k:
    case R.Case{cs, rows, lanes}:
      s_commits(cs, s_rows(rows, s_lanes(lanes, rest)))

def p_case.c(cs: List<&2, R.Commit>, rows: List<&2, R.Row>, ok: Bool, +c: Pr<List<&2, Maybe<&2, Nat>>>) -> Pr<R.Case>:
  Pr{R.Case{cs, rows, Pr.val(List<&2, Maybe<&2, Nat>>, c)}, Pr.rest(List<&2, Maybe<&2, Nat>>, c), Bool.and(ok, Pr.ok(List<&2, Maybe<&2, Nat>>, c))}

def p_case.b(cs: List<&2, R.Commit>, ok: Bool, +b: Pr<List<&2, R.Row>>) -> Pr<R.Case>:
  p_case.c(cs, Pr.val(List<&2, R.Row>, b), Bool.and(ok, Pr.ok(List<&2, R.Row>, b)), p_lanes(Pr.rest(List<&2, R.Row>, b)))

def p_case.a(+a: Pr<List<&2, R.Commit>>) -> Pr<R.Case>:
  p_case.b(Pr.val(List<&2, R.Commit>, a), Pr.ok(List<&2, R.Commit>, a), p_rows(Pr.rest(List<&2, R.Commit>, a)))

def p_case(ts: List<&2, Nat>) -> Pr<R.Case>:
  p_case.a(p_commits(ts))

def s_cases.go(xs: List<&2, R.Case>, rest: List<&2, Nat>) -> List<&2, Nat>:
  match xs:
    case Nil{}:
      rest
    case Con{x, t}:
      s_case(x, s_cases.go(t, rest))

def s_cases(+xs: List<&2, R.Case>, rest: List<&2, Nat>) -> List<&2, Nat>:
  List.length(&2, R.Case, xs) <> s_cases.go(xs, rest)

def p_cases.cons(+x: Pr<R.Case>, +r: Pr<List<&2, R.Case>>) -> Pr<List<&2, R.Case>>:
  Pr{Pr.val(R.Case, x) <> Pr.val(List<&2, R.Case>, r), Pr.rest(List<&2, R.Case>, r), Bool.and(Pr.ok(R.Case, x), Pr.ok(List<&2, R.Case>, r))}

def p_cases.go(k: Nat, ts: List<&2, Nat>) -> Pr<List<&2, R.Case>>:
  match k:
    case 0n:
      Pr{[], ts, True{}}
    case 1n+j:
      +x = p_case(ts)
      p_cases.cons(x, p_cases.go(j, Pr.rest(R.Case, x)))

def p_cases.fin(ok: Bool, +r: Pr<List<&2, R.Case>>) -> Pr<List<&2, R.Case>>:
  Pr{Pr.val(List<&2, R.Case>, r), Pr.rest(List<&2, R.Case>, r), Bool.and(ok, Pr.ok(List<&2, R.Case>, r))}

def p_cases.k(+n: Pr<Nat>) -> Pr<List<&2, R.Case>>:
  p_cases.fin(Pr.ok(Nat, n), p_cases.go(Pr.val(Nat, n), Pr.rest(Nat, n)))

def p_cases(ts: List<&2, Nat>) -> Pr<List<&2, R.Case>>:
  p_cases.k(p_nat(ts))

# ---- frame

def ser_frame(f: Frame) -> List<&2, Nat>:
  match f:
    case Frame{mode, cases}:
      73n <> (71n <> (67n <> (70n <> (1n <> (mode <> s_cases(cases, []))))))

def frame_pick(ok: Bool, f: Frame) -> Maybe<&2, Frame>:
  match ok:
    case True{}:
      Some{f}
    case False{}:
      None{}

def is_nil(ts: List<&2, Nat>) -> Bool:
  match ts:
    case Nil{}:
      True{}
    case Con{_, _}:
      False{}

def p_frame.c(ok: Bool, mode: Nat, +r: Pr<List<&2, R.Case>>) -> Maybe<&2, Frame>:
  frame_pick(Bool.and(ok, Bool.and(Pr.ok(List<&2, R.Case>, r), is_nil(Pr.rest(List<&2, R.Case>, r)))), Frame{mode, Pr.val(List<&2, R.Case>, r)})

# Rejects a wrong magic or version, a short or malformed frame, and tokens
# left over after the last case.
def p_frame(ts: List<&2, Nat>) -> Maybe<&2, Frame>:
  +a = p_nat(ts)
  +b = p_nat(Pr.rest(Nat, a))
  +c = p_nat(Pr.rest(Nat, b))
  +d = p_nat(Pr.rest(Nat, c))
  +v = p_nat(Pr.rest(Nat, d))
  +m = p_nat(Pr.rest(Nat, v))
  +head = Bool.and(Nat.is_eq(Pr.val(Nat, a), 73n), Bool.and(Nat.is_eq(Pr.val(Nat, b), 71n), Bool.and(Nat.is_eq(Pr.val(Nat, c), 67n), Bool.and(Nat.is_eq(Pr.val(Nat, d), 70n), Bool.and(Nat.is_eq(Pr.val(Nat, v), 1n), Pr.ok(Nat, m))))))
  p_frame.c(head, Pr.val(Nat, m), p_cases(Pr.rest(Nat, m)))

# ================================================================ codec

def encode(f: Frame) -> List<&2, Nat>:
  bytes(ser_frame(f))

def decode.k(m: Maybe<&2, List<&2, Nat>>) -> Maybe<&2, Frame>:
  match m:
    case None{}:
      None{}
    case Some{ts}:
      p_frame(ts)

def decode(bs: List<&2, Nat>) -> Maybe<&2, Frame>:
  decode.k(tokens(bs))
