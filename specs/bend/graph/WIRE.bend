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

def s_nats.go(xs: List<&2, Nat>, rest: List<&2, Nat>) -> List<&2, Nat>:
  match xs:
    case Nil{}:
      rest
    case Con{x, t}:
      x <> s_nats.go(t, rest)

def s_nats(+xs: List<&2, Nat>, rest: List<&2, Nat>) -> List<&2, Nat>:
  List.length(&2, Nat, xs) <> s_nats.go(xs, rest)

def p_nats.go(k: Nat, ts: List<&2, Nat>) -> Pr<List<&2, Nat>>:
  match k:
    case 0n:
      Pr{[], ts, True{}}
    case 1n+j:
      +x = p_nat(ts)
      +r = p_nats.go(j, Pr.rest(Nat, x))
      Pr{Pr.val(Nat, x) <> Pr.val(List<&2, Nat>, r), Pr.rest(List<&2, Nat>, r), Bool.and(Pr.ok(Nat, x), Pr.ok(List<&2, Nat>, r))}

def p_nats(ts: List<&2, Nat>) -> Pr<List<&2, Nat>>:
  +n = p_nat(ts)
  +r = p_nats.go(Pr.val(Nat, n), Pr.rest(Nat, n))
  Pr{Pr.val(List<&2, Nat>, r), Pr.rest(List<&2, Nat>, r), Bool.and(Pr.ok(Nat, n), Pr.ok(List<&2, Nat>, r))}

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

def p_edges.go(k: Nat, ts: List<&2, Nat>) -> Pr<List<&2, R.Edge>>:
  match k:
    case 0n:
      Pr{[], ts, True{}}
    case 1n+j:
      +x = p_edge(ts)
      +r = p_edges.go(j, Pr.rest(R.Edge, x))
      Pr{Pr.val(R.Edge, x) <> Pr.val(List<&2, R.Edge>, r), Pr.rest(List<&2, R.Edge>, r), Bool.and(Pr.ok(R.Edge, x), Pr.ok(List<&2, R.Edge>, r))}

def p_edges(ts: List<&2, Nat>) -> Pr<List<&2, R.Edge>>:
  +n = p_nat(ts)
  +r = p_edges.go(Pr.val(Nat, n), Pr.rest(Nat, n))
  Pr{Pr.val(List<&2, R.Edge>, r), Pr.rest(List<&2, R.Edge>, r), Bool.and(Pr.ok(Nat, n), Pr.ok(List<&2, R.Edge>, r))}

# ---- Commit and list of Commit

def s_commit(c: R.Commit, rest: List<&2, Nat>) -> List<&2, Nat>:
  match c:
    case R.Commit{id, ps, tr}:
      id <> s_nats(ps, s_bool(tr, rest))

def p_commit(ts: List<&2, Nat>) -> Pr<R.Commit>:
  +a = p_nat(ts)
  +b = p_nats(Pr.rest(Nat, a))
  +c = p_bool(Pr.rest(List<&2, Nat>, b))
  Pr{R.Commit{Pr.val(Nat, a), Pr.val(List<&2, Nat>, b), Pr.val(Bool, c)}, Pr.rest(Bool, c), Bool.and(Pr.ok(Nat, a), Bool.and(Pr.ok(List<&2, Nat>, b), Pr.ok(Bool, c)))}

def s_commits.go(xs: List<&2, R.Commit>, rest: List<&2, Nat>) -> List<&2, Nat>:
  match xs:
    case Nil{}:
      rest
    case Con{x, t}:
      s_commit(x, s_commits.go(t, rest))

def s_commits(+xs: List<&2, R.Commit>, rest: List<&2, Nat>) -> List<&2, Nat>:
  List.length(&2, R.Commit, xs) <> s_commits.go(xs, rest)

def p_commits.go(k: Nat, ts: List<&2, Nat>) -> Pr<List<&2, R.Commit>>:
  match k:
    case 0n:
      Pr{[], ts, True{}}
    case 1n+j:
      +x = p_commit(ts)
      +r = p_commits.go(j, Pr.rest(R.Commit, x))
      Pr{Pr.val(R.Commit, x) <> Pr.val(List<&2, R.Commit>, r), Pr.rest(List<&2, R.Commit>, r), Bool.and(Pr.ok(R.Commit, x), Pr.ok(List<&2, R.Commit>, r))}

def p_commits(ts: List<&2, Nat>) -> Pr<List<&2, R.Commit>>:
  +n = p_nat(ts)
  +r = p_commits.go(Pr.val(Nat, n), Pr.rest(Nat, n))
  Pr{Pr.val(List<&2, R.Commit>, r), Pr.rest(List<&2, R.Commit>, r), Bool.and(Pr.ok(Nat, n), Pr.ok(List<&2, R.Commit>, r))}

# ---- Row and list of Row

def s_row(r: R.Row, rest: List<&2, Nat>) -> List<&2, Nat>:
  match r:
    case R.Row{col, color, merge, tr, w, ins, outs, ps}:
      col <> (color <> s_bool(merge, s_bool(tr, w <> s_edges(ins, s_edges(outs, s_edges(ps, rest))))))

def p_row(ts: List<&2, Nat>) -> Pr<R.Row>:
  +a = p_nat(ts)
  +b = p_nat(Pr.rest(Nat, a))
  +c = p_bool(Pr.rest(Nat, b))
  +d = p_bool(Pr.rest(Bool, c))
  +e = p_nat(Pr.rest(Bool, d))
  +f = p_edges(Pr.rest(Nat, e))
  +g = p_edges(Pr.rest(List<&2, R.Edge>, f))
  +h = p_edges(Pr.rest(List<&2, R.Edge>, g))
  +ok = Bool.and(Pr.ok(Nat, a), Bool.and(Pr.ok(Nat, b), Bool.and(Pr.ok(Bool, c), Bool.and(Pr.ok(Bool, d), Bool.and(Pr.ok(Nat, e), Bool.and(Pr.ok(List<&2, R.Edge>, f), Bool.and(Pr.ok(List<&2, R.Edge>, g), Pr.ok(List<&2, R.Edge>, h))))))))
  Pr{R.Row{Pr.val(Nat, a), Pr.val(Nat, b), Pr.val(Bool, c), Pr.val(Bool, d), Pr.val(Nat, e), Pr.val(List<&2, R.Edge>, f), Pr.val(List<&2, R.Edge>, g), Pr.val(List<&2, R.Edge>, h)}, Pr.rest(List<&2, R.Edge>, h), ok}

def s_rows.go(xs: List<&2, R.Row>, rest: List<&2, Nat>) -> List<&2, Nat>:
  match xs:
    case Nil{}:
      rest
    case Con{x, t}:
      s_row(x, s_rows.go(t, rest))

def s_rows(+xs: List<&2, R.Row>, rest: List<&2, Nat>) -> List<&2, Nat>:
  List.length(&2, R.Row, xs) <> s_rows.go(xs, rest)

def p_rows.go(k: Nat, ts: List<&2, Nat>) -> Pr<List<&2, R.Row>>:
  match k:
    case 0n:
      Pr{[], ts, True{}}
    case 1n+j:
      +x = p_row(ts)
      +r = p_rows.go(j, Pr.rest(R.Row, x))
      Pr{Pr.val(R.Row, x) <> Pr.val(List<&2, R.Row>, r), Pr.rest(List<&2, R.Row>, r), Bool.and(Pr.ok(R.Row, x), Pr.ok(List<&2, R.Row>, r))}

def p_rows(ts: List<&2, Nat>) -> Pr<List<&2, R.Row>>:
  +n = p_nat(ts)
  +r = p_rows.go(Pr.val(Nat, n), Pr.rest(Nat, n))
  Pr{Pr.val(List<&2, R.Row>, r), Pr.rest(List<&2, R.Row>, r), Bool.and(Pr.ok(Nat, n), Pr.ok(List<&2, R.Row>, r))}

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

def p_lanes.go(k: Nat, ts: List<&2, Nat>) -> Pr<List<&2, Maybe<&2, Nat>>>:
  match k:
    case 0n:
      Pr{[], ts, True{}}
    case 1n+j:
      +x = p_lane(ts)
      +r = p_lanes.go(j, Pr.rest(Maybe<&2, Nat>, x))
      Pr{Pr.val(Maybe<&2, Nat>, x) <> Pr.val(List<&2, Maybe<&2, Nat>>, r), Pr.rest(List<&2, Maybe<&2, Nat>>, r), Bool.and(Pr.ok(Maybe<&2, Nat>, x), Pr.ok(List<&2, Maybe<&2, Nat>>, r))}

def p_lanes(ts: List<&2, Nat>) -> Pr<List<&2, Maybe<&2, Nat>>>:
  +n = p_nat(ts)
  +r = p_lanes.go(Pr.val(Nat, n), Pr.rest(Nat, n))
  Pr{Pr.val(List<&2, Maybe<&2, Nat>>, r), Pr.rest(List<&2, Maybe<&2, Nat>>, r), Bool.and(Pr.ok(Nat, n), Pr.ok(List<&2, Maybe<&2, Nat>>, r))}

# ---- Case and list of Case

def s_case(k: R.Case, rest: List<&2, Nat>) -> List<&2, Nat>:
  match k:
    case R.Case{cs, rows, lanes}:
      s_commits(cs, s_rows(rows, s_lanes(lanes, rest)))

def p_case(ts: List<&2, Nat>) -> Pr<R.Case>:
  +a = p_commits(ts)
  +b = p_rows(Pr.rest(List<&2, R.Commit>, a))
  +c = p_lanes(Pr.rest(List<&2, R.Row>, b))
  Pr{R.Case{Pr.val(List<&2, R.Commit>, a), Pr.val(List<&2, R.Row>, b), Pr.val(List<&2, Maybe<&2, Nat>>, c)}, Pr.rest(List<&2, Maybe<&2, Nat>>, c), Bool.and(Pr.ok(List<&2, R.Commit>, a), Bool.and(Pr.ok(List<&2, R.Row>, b), Pr.ok(List<&2, Maybe<&2, Nat>>, c)))}

def s_cases.go(xs: List<&2, R.Case>, rest: List<&2, Nat>) -> List<&2, Nat>:
  match xs:
    case Nil{}:
      rest
    case Con{x, t}:
      s_case(x, s_cases.go(t, rest))

def s_cases(+xs: List<&2, R.Case>, rest: List<&2, Nat>) -> List<&2, Nat>:
  List.length(&2, R.Case, xs) <> s_cases.go(xs, rest)

def p_cases.go(k: Nat, ts: List<&2, Nat>) -> Pr<List<&2, R.Case>>:
  match k:
    case 0n:
      Pr{[], ts, True{}}
    case 1n+j:
      +x = p_case(ts)
      +r = p_cases.go(j, Pr.rest(R.Case, x))
      Pr{Pr.val(R.Case, x) <> Pr.val(List<&2, R.Case>, r), Pr.rest(List<&2, R.Case>, r), Bool.and(Pr.ok(R.Case, x), Pr.ok(List<&2, R.Case>, r))}

def p_cases(ts: List<&2, Nat>) -> Pr<List<&2, R.Case>>:
  +n = p_nat(ts)
  +r = p_cases.go(Pr.val(Nat, n), Pr.rest(Nat, n))
  Pr{Pr.val(List<&2, R.Case>, r), Pr.rest(List<&2, R.Case>, r), Bool.and(Pr.ok(Nat, n), Pr.ok(List<&2, R.Case>, r))}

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

# Rejects a wrong magic or version, a short or malformed frame, and tokens
# left over after the last case.
def p_frame(ts: List<&2, Nat>) -> Maybe<&2, Frame>:
  +a = p_nat(ts)
  +b = p_nat(Pr.rest(Nat, a))
  +c = p_nat(Pr.rest(Nat, b))
  +d = p_nat(Pr.rest(Nat, c))
  +v = p_nat(Pr.rest(Nat, d))
  +m = p_nat(Pr.rest(Nat, v))
  +r = p_cases(Pr.rest(Nat, m))
  +head = Bool.and(Nat.is_eq(Pr.val(Nat, a), 73n), Bool.and(Nat.is_eq(Pr.val(Nat, b), 71n), Bool.and(Nat.is_eq(Pr.val(Nat, c), 67n), Bool.and(Nat.is_eq(Pr.val(Nat, d), 70n), Bool.and(Nat.is_eq(Pr.val(Nat, v), 1n), Pr.ok(Nat, m))))))
  +ok = Bool.and(head, Bool.and(Pr.ok(List<&2, R.Case>, r), is_nil(Pr.rest(List<&2, R.Case>, r))))
  frame_pick(ok, Frame{Pr.val(Nat, m), Pr.val(List<&2, R.Case>, r)})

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
