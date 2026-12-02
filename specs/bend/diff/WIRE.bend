# Wire format for the diff conformance tests (F3): LEB128 numbers, the
# batch frame, and the typed cases inside it.
#
# covers: crates/diff/tests/conformance.rs (the encoder this decodes),
#         crates/diff/tests/common/bend.rs (leb128)
# sync: unconfirmed
#
# Bytes are Nats (0..255). Every number is unsigned LEB128, low digit first.
# A frame is the numbers `73 71 67 70` ("IGCF"), version `1`, mode, the case
# count, then each case as its length and its numbers. WIRE proves
# `decode(encode(f)) == Some{f}` for every frame (LAWS.bend); the typed
# readers below sit on top of it and are checked by the echo mode instead.
import Base
import ./REF.bend as R

# ================================================================ LEB128

def mul128(n: Nat) -> Nat:
  match n:
    case 0n:
      0n
    case 1n+p:
      128n+mul128(p)

# Base-128 digits, low first.
def from_digits(ds: List<&2, Nat>) -> Nat:
  match ds:
    case Nil{}:
      0n
    case Con{d, t}:
      Nat.add(d, mul128(from_digits(t)))

def inc.step(top: Bool, +d: Nat, +t: List<&2, Nat>, rec: List<&2, Nat>) -> List<&2, Nat>:
  match top:
    case True{}:
      0n <> rec
    case False{}:
      (1n+d) <> t

def inc(ds: List<&2, Nat>) -> List<&2, Nat>:
  match ds:
    case Nil{}:
      [1n]
    case Con{+d, +t}:
      inc.step(Nat.is_eq(d, 127n), d, t, inc(t))

def digits(n: Nat) -> List<&2, Nat>:
  match n:
    case 0n:
      []
    case 1n+p:
      inc(digits(p))

# Every digit but the last carries the continuation bit.
def enc_digits(ds: List<&2, Nat>) -> List<&2, Nat>:
  match ds:
    case Nil{}:
      [0n]
    case Con{d, t}:
      match t:
        case Nil{}:
          [d]
        case Con{d2, t2}:
          (128n+d) <> enc_digits(d2 <> t2)

def leb(n: Nat) -> List<&2, Nat>:
  enc_digits(digits(n))

def enc_nats(xs: List<&2, Nat>) -> List<&2, Nat>:
  match xs:
    case Nil{}:
      []
    case Con{x, t}:
      List.append(&2, Nat, leb(x), enc_nats(t))

def dec_cur(last: Bool, +b: Nat, +cur: List<&2, Nat>) -> List<&2, Nat>:
  match last:
    case True{}:
      []
    case False{}:
      List.append(&2, Nat, cur, [Nat.sub(b, 128n)])

def dec_out(last: Bool, +b: Nat, +cur: List<&2, Nat>, +out: List<&2, Nat>) -> List<&2, Nat>:
  match last:
    case True{}:
      from_digits(List.append(&2, Nat, cur, [b])) <> out
    case False{}:
      out

def dec_end(cur: List<&2, Nat>, +out: List<&2, Nat>) -> Maybe<&2, List<&2, Nat>>:
  match cur:
    case Nil{}:
      Some{List.reverse(&2, Nat, out)}
    case Con{_, _}:
      None{}

# Tail-recursive over the bytes: `cur` holds the digits of the number being
# read, `out` the numbers read so far, newest first.
def dec_go(bs: List<&2, Nat>, +cur: List<&2, Nat>, +out: List<&2, Nat>) -> Maybe<&2, List<&2, Nat>>:
  match bs:
    case Nil{}:
      dec_end(cur, out)
    case Con{+b, t}:
      dec_go(t, dec_cur(Nat.is_lt(b, 128n), b, cur), dec_out(Nat.is_lt(b, 128n), b, cur, out))

def dec_nats(bs: List<&2, Nat>) -> Maybe<&2, List<&2, Nat>>:
  dec_go(bs, [], [])

# ================================================================ frame

type Frame is Data:
  Frame{mode: Nat, cases: List<&2, List<&2, Nat>>}

def cases_nats(cs: List<&2, List<&2, Nat>>) -> List<&2, Nat>:
  match cs:
    case Nil{}:
      []
    case Con{+c, t}:
      List.length(&2, Nat, c) <> List.append(&2, Nat, c, cases_nats(t))

def frame_nats(f: Frame) -> List<&2, Nat>:
  match f:
    case Frame{m, +cs}:
      73n <> (71n <> (67n <> (70n <> (1n <> (m <> (List.length(&2, List<&2, Nat>, cs) <> cases_nats(cs)))))))

def encode(f: Frame) -> List<&2, Nat>:
  enc_nats(frame_nats(f))

def parse_cases.cons(ok: Bool, +c: List<&2, Nat>, rec: Maybe<&2, List<&2, List<&2, Nat>>>) -> Maybe<&2, List<&2, List<&2, Nat>>>:
  match ok:
    case False{}:
      None{}
    case True{}:
      match rec:
        case None{}:
          None{}
        case Some{cs}:
          Some{c <> cs}

def parse_cases(k: Nat, ns: List<&2, Nat>) -> Maybe<&2, List<&2, List<&2, Nat>>>:
  match k:
    case 0n:
      match ns:
        case Nil{}:
          Some{[]}
        case Con{_, _}:
          None{}
    case 1n+p:
      match ns:
        case Nil{}:
          None{}
        case Con{+len, +t}:
          parse_cases.cons(Nat.is_eq(List.length(&2, Nat, List.take(&2, Nat, t, len)), len), List.take(&2, Nat, t, len), parse_cases(p, List.drop(&2, Nat, t, len)))

def parse_frame.mk(+m: Nat, r: Maybe<&2, List<&2, List<&2, Nat>>>) -> Maybe<&2, Frame>:
  match r:
    case None{}:
      None{}
    case Some{cs}:
      Some{Frame{m, cs}}

def parse_frame.head(ok: Bool, +m: Nat, +k: Nat, +rest: List<&2, Nat>) -> Maybe<&2, Frame>:
  match ok:
    case False{}:
      None{}
    case True{}:
      parse_frame.mk(m, parse_cases(k, rest))

def parse_frame(ns: List<&2, Nat>) -> Maybe<&2, Frame>:
  match ns:
    case Con{+a, Con{+b, Con{+c, Con{+d, Con{+v, Con{+m, Con{+k, rest}}}}}}}:
      parse_frame.head(Bool.and(Nat.is_eq(a, 73n), Bool.and(Nat.is_eq(b, 71n), Bool.and(Nat.is_eq(c, 67n), Bool.and(Nat.is_eq(d, 70n), Nat.is_eq(v, 1n))))), m, k, rest)
    case _:
      None{}

def decode.go(m: Maybe<&2, List<&2, Nat>>) -> Maybe<&2, Frame>:
  match m:
    case None{}:
      None{}
    case Some{ns}:
      parse_frame(ns)

def decode(bs: List<&2, Nat>) -> Maybe<&2, Frame>:
  decode.go(dec_nats(bs))

# ================================================================ typed readers

type Got<-A: Data> is Data:
  Got{val: A, rest: List<&2, Nat>}

def pbind(-A: Data, -B: Data, m: Maybe<&2, Got<A>>, k: A -> List<&2, Nat> -> Maybe<&2, Got<B>>) -> Maybe<&2, Got<B>>:
  match m:
    case None{}:
      None{}
    case Some{Got{a, r}}:
      k(a, r)

def p_nat(ns: List<&2, Nat>) -> Maybe<&2, Got<Nat>>:
  match ns:
    case Nil{}:
      None{}
    case Con{h, t}:
      Some{Got{h, t}}

def p_bool(ns: List<&2, Nat>) -> Maybe<&2, Got<Bool>>:
  match ns:
    case Con{0n, t}:
      Some{Got{False{}, t}}
    case Con{1n, t}:
      Some{Got{True{}, t}}
    case _:
      None{}

def p_eol(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Eol>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.Lf{}, t}}
    case Con{1n, t}:
      Some{Got{R.CrLf{}, t}}
    case Con{2n, t}:
      Some{Got{R.NoEol{}, t}}
    case _:
      None{}

def p_line(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Line>>:
  pbind(Nat, R.Line, p_nat(ns), x => r => pbind(R.Eol, R.Line, p_eol(r), e => r2 => Some{Got{R.Line{x, e}, r2}}))

def p_lines.go(k: Nat, ns: List<&2, Nat>) -> Maybe<&2, Got<List<&2, R.Line>>>:
  match k:
    case 0n:
      Some{Got{[], ns}}
    case 1n+p:
      pbind(R.Line, List<&2, R.Line>, p_line(ns), l => r => pbind(List<&2, R.Line>, List<&2, R.Line>, p_lines.go(p, r), ls => r2 => Some{Got{l <> ls, r2}}))

def p_lines(ns: List<&2, Nat>) -> Maybe<&2, Got<List<&2, R.Line>>>:
  pbind(Nat, List<&2, R.Line>, p_nat(ns), k => r => p_lines.go(k, r))

def p_nats.go(k: Nat, ns: List<&2, Nat>) -> Maybe<&2, Got<List<&2, Nat>>>:
  match k:
    case 0n:
      Some{Got{[], ns}}
    case 1n+p:
      pbind(Nat, List<&2, Nat>, p_nat(ns), x => r => pbind(List<&2, Nat>, List<&2, Nat>, p_nats.go(p, r), xs => r2 => Some{Got{x <> xs, r2}}))

def p_nats(ns: List<&2, Nat>) -> Maybe<&2, Got<List<&2, Nat>>>:
  pbind(Nat, List<&2, Nat>, p_nat(ns), k => r => p_nats.go(k, r))

def p_mnat(ns: List<&2, Nat>) -> Maybe<&2, Got<Maybe<&2, Nat>>>:
  match ns:
    case Con{0n, t}:
      Some{Got{None{}, t}}
    case Con{1n, Con{v, t}}:
      Some{Got{Some{v}, t}}
    case _:
      None{}

def p_kind(ns: List<&2, Nat>) -> Maybe<&2, Got<R.LKind>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.Ctx{}, t}}
    case Con{1n, t}:
      Some{Got{R.Add{}, t}}
    case Con{2n, t}:
      Some{Got{R.Rem{}, t}}
    case _:
      None{}

def p_dline(ns: List<&2, Nat>) -> Maybe<&2, Got<R.DLine>>:
  pbind(R.LKind, R.DLine, p_kind(ns), k => r => pbind(Maybe<&2, Nat>, R.DLine, p_mnat(r), o => r2 => pbind(Maybe<&2, Nat>, R.DLine, p_mnat(r2), n => r3 => pbind(R.Line, R.DLine, p_line(r3), l => r4 => Some{Got{R.DLine{k, o, n, l}, r4}}))))

def p_dlines.go(k: Nat, ns: List<&2, Nat>) -> Maybe<&2, Got<List<&2, R.DLine>>>:
  match k:
    case 0n:
      Some{Got{[], ns}}
    case 1n+p:
      pbind(R.DLine, List<&2, R.DLine>, p_dline(ns), l => r => pbind(List<&2, R.DLine>, List<&2, R.DLine>, p_dlines.go(p, r), ls => r2 => Some{Got{l <> ls, r2}}))

def p_hunk(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Hunk>>:
  pbind(Nat, R.Hunk, p_nat(ns), os => r => pbind(Nat, R.Hunk, p_nat(r), ol => r2 => pbind(Nat, R.Hunk, p_nat(r2), ns2 => r3 => pbind(Nat, R.Hunk, p_nat(r3), nl => r4 => pbind(Nat, R.Hunk, p_nat(r4), k => r5 => pbind(List<&2, R.DLine>, R.Hunk, p_dlines.go(k, r5), ls => r6 => Some{Got{R.Hunk{os, ol, ns2, nl, ls}, r6}}))))))

def p_hunks.go(k: Nat, ns: List<&2, Nat>) -> Maybe<&2, Got<List<&2, R.Hunk>>>:
  match k:
    case 0n:
      Some{Got{[], ns}}
    case 1n+p:
      pbind(R.Hunk, List<&2, R.Hunk>, p_hunk(ns), h => r => pbind(List<&2, R.Hunk>, List<&2, R.Hunk>, p_hunks.go(p, r), hs => r2 => Some{Got{h <> hs, r2}}))

def p_hunks(ns: List<&2, Nat>) -> Maybe<&2, Got<List<&2, R.Hunk>>>:
  pbind(Nat, List<&2, R.Hunk>, p_nat(ns), k => r => p_hunks.go(k, r))

def p_note(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Note>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.NoNote{}, t}}
    case Con{1n, t}:
      Some{Got{R.TooExpensive{}, t}}
    case Con{2n, t}:
      Some{Got{R.InputTooLarge{}, t}}
    case _:
      None{}

def p_diff(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Diff>>:
  pbind(R.Note, R.Diff, p_note(ns), n => r => pbind(Nat, R.Diff, p_nat(r), ad => r2 => pbind(Nat, R.Diff, p_nat(r2), rm => r3 => pbind(List<&2, R.Hunk>, R.Diff, p_hunks(r3), hs => r4 => Some{Got{R.Diff{n, ad, rm, hs}, r4}}))))

def p_dir(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Dir>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.Stage{}, t}}
    case Con{1n, t}:
      Some{Got{R.Unstage{}, t}}
    case Con{2n, t}:
      Some{Got{R.Discard{}, t}}
    case _:
      None{}

def p_pick(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Pick>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.PickFile{}, t}}
    case Con{1n, Con{h, t}}:
      Some{Got{R.PickHunk{h}, t}}
    case Con{2n, Con{h, t}}:
      pbind(List<&2, Nat>, R.Pick, p_nats(t), xs => r => Some{Got{R.PickLines{h, xs}, r}})
    case _:
      None{}

def p_sign(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Sign>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.SCtx{}, t}}
    case Con{1n, t}:
      Some{Got{R.SRem{}, t}}
    case Con{2n, t}:
      Some{Got{R.SAdd{}, t}}
    case _:
      None{}

def p_tok(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Tok>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.TDiffGit{}, t}}
    case Con{1n, Con{m, t}}:
      Some{Got{R.TNewMode{m}, t}}
    case Con{2n, Con{m, t}}:
      Some{Got{R.TDelMode{m}, t}}
    case Con{3n, t}:
      Some{Got{R.TMinusA{}, t}}
    case Con{4n, t}:
      Some{Got{R.TMinusNull{}, t}}
    case Con{5n, t}:
      Some{Got{R.TPlusB{}, t}}
    case Con{6n, t}:
      Some{Got{R.TPlusNull{}, t}}
    case Con{7n, Con{a, Con{b, Con{c, Con{d, t}}}}}:
      Some{Got{R.THunk{a, b, c, d}, t}}
    case Con{8n, t}:
      pbind(R.Sign, R.Tok, p_sign(t), s => r => pbind(Nat, R.Tok, p_nat(r), x => r2 => pbind(R.Eol, R.Tok, p_eol(r2), e => r3 => Some{Got{R.TBody{s, x, e}, r3}})))
    case Con{9n, t}:
      Some{Got{R.TMarker{}, t}}
    case _:
      None{}

def p_toks.go(k: Nat, ns: List<&2, Nat>) -> Maybe<&2, Got<List<&2, R.Tok>>>:
  match k:
    case 0n:
      Some{Got{[], ns}}
    case 1n+p:
      pbind(R.Tok, List<&2, R.Tok>, p_tok(ns), x => r => pbind(List<&2, R.Tok>, List<&2, R.Tok>, p_toks.go(p, r), xs => r2 => Some{Got{x <> xs, r2}}))

# Rust's build_patch result: Err(UnexpressibleSelection), Ok(None) or the
# patch as raw tokens.
type Res7 is Data:
  RUnexp{}
  RNone{}
  RSome{toks: List<&2, R.Tok>}

def p_res7(ns: List<&2, Nat>) -> Maybe<&2, Got<Res7>>:
  match ns:
    case Con{0n, t}:
      Some{Got{RUnexp{}, t}}
    case Con{1n, t}:
      Some{Got{RNone{}, t}}
    case Con{2n, Con{k, t}}:
      pbind(List<&2, R.Tok>, Res7, p_toks.go(k, t), xs => r => Some{Got{RSome{xs}, r}})
    case _:
      None{}

# ---------------------------------------------------------------- cases

# Law 1: `a`, `b`, the Rust diff, then mutated bases with Rust's apply
# result on each (None = Err).
type Mut is Data:
  Mut{base: List<&2, R.Line>, res: Maybe<&2, List<&2, R.Line>>}

type Case1 is Data:
  Case1{a: List<&2, R.Line>, b: List<&2, R.Line>, d: R.Diff, muts: List<&2, Mut>}

# Law 2: `a`, context, max_work (capped by the test), the Rust diff of (a, a).
type Case2 is Data:
  Case2{a: List<&2, R.Line>, ctx: Nat, max_work: Nat, d: R.Diff}

# Law 3: `a`, `b`, the Rust diff, and its hunks with wider context.
type Case3 is Data:
  Case3{a: List<&2, R.Line>, b: List<&2, R.Line>, d: R.Diff, wider: List<&2, R.Hunk>}

# Law 7 and R30: direction, old, new, the Rust diff, PatchSpec, pick, result.
type Case7 is Data:
  Case7{dir: R.Dir, old: List<&2, R.Line>, new: List<&2, R.Line>, d: R.Diff, old_exists: Bool, new_exists: Bool, mode: Nat, pick: R.Pick, res: Res7}

def p_mres(ns: List<&2, Nat>) -> Maybe<&2, Got<Maybe<&2, List<&2, R.Line>>>>:
  match ns:
    case Con{0n, t}:
      Some{Got{None{}, t}}
    case Con{1n, t}:
      pbind(List<&2, R.Line>, Maybe<&2, List<&2, R.Line>>, p_lines(t), ls => r => Some{Got{Some{ls}, r}})
    case _:
      None{}

def p_mut(ns: List<&2, Nat>) -> Maybe<&2, Got<Mut>>:
  pbind(List<&2, R.Line>, Mut, p_lines(ns), a => r => pbind(Maybe<&2, List<&2, R.Line>>, Mut, p_mres(r), m => r2 => Some{Got{Mut{a, m}, r2}}))

def p_muts.go(k: Nat, ns: List<&2, Nat>) -> Maybe<&2, Got<List<&2, Mut>>>:
  match k:
    case 0n:
      Some{Got{[], ns}}
    case 1n+p:
      pbind(Mut, List<&2, Mut>, p_mut(ns), x => r => pbind(List<&2, Mut>, List<&2, Mut>, p_muts.go(p, r), xs => r2 => Some{Got{x <> xs, r2}}))

def p_case1(ns: List<&2, Nat>) -> Maybe<&2, Got<Case1>>:
  pbind(List<&2, R.Line>, Case1, p_lines(ns), a => r => pbind(List<&2, R.Line>, Case1, p_lines(r), b => r2 => pbind(R.Diff, Case1, p_diff(r2), d => r3 => pbind(Nat, Case1, p_nat(r3), k => r4 => pbind(List<&2, Mut>, Case1, p_muts.go(k, r4), ms => r5 => Some{Got{Case1{a, b, d, ms}, r5}})))))

def p_case2(ns: List<&2, Nat>) -> Maybe<&2, Got<Case2>>:
  pbind(List<&2, R.Line>, Case2, p_lines(ns), a => r => pbind(Nat, Case2, p_nat(r), c => r2 => pbind(Nat, Case2, p_nat(r2), w => r3 => pbind(R.Diff, Case2, p_diff(r3), d => r4 => Some{Got{Case2{a, c, w, d}, r4}}))))

def p_case3(ns: List<&2, Nat>) -> Maybe<&2, Got<Case3>>:
  pbind(List<&2, R.Line>, Case3, p_lines(ns), a => r => pbind(List<&2, R.Line>, Case3, p_lines(r), b => r2 => pbind(R.Diff, Case3, p_diff(r2), d => r3 => pbind(List<&2, R.Hunk>, Case3, p_hunks(r3), w => r4 => Some{Got{Case3{a, b, d, w}, r4}}))))

def p_case7(ns: List<&2, Nat>) -> Maybe<&2, Got<Case7>>:
  pbind(R.Dir, Case7, p_dir(ns), dir => r => pbind(List<&2, R.Line>, Case7, p_lines(r), o => r2 => pbind(List<&2, R.Line>, Case7, p_lines(r2), n => r3 => pbind(R.Diff, Case7, p_diff(r3), d => r4 => pbind(Bool, Case7, p_bool(r4), oe => r5 => pbind(Bool, Case7, p_bool(r5), ne => r6 => pbind(Nat, Case7, p_nat(r6), m => r7 => pbind(R.Pick, Case7, p_pick(r7), pk => r8 => pbind(Res7, Case7, p_res7(r8), res => r9 => Some{Got{Case7{dir, o, n, d, oe, ne, m, pk, res}, r9}})))))))))

# A whole case: the reader must use every number.
def whole(-A: Data, m: Maybe<&2, Got<A>>) -> Maybe<&2, A>:
  match m:
    case Some{Got{v, Nil{}}}:
      Some{v}
    case _:
      None{}

# ================================================================ typed writers (echo)

def w_bool(b: Bool) -> Nat:
  match b:
    case False{}:
      0n
    case True{}:
      1n

def w_eol(e: R.Eol) -> Nat:
  match e:
    case R.Lf{}:
      0n
    case R.CrLf{}:
      1n
    case R.NoEol{}:
      2n

def w_line(l: R.Line) -> List<&2, Nat>:
  match l:
    case R.Line{x, e}:
      [x, w_eol(e)]

def w_lines.go(ls: List<&2, R.Line>) -> List<&2, Nat>:
  match ls:
    case Nil{}:
      []
    case Con{l, t}:
      List.append(&2, Nat, w_line(l), w_lines.go(t))

def w_lines(+ls: List<&2, R.Line>) -> List<&2, Nat>:
  List.length(&2, R.Line, ls) <> w_lines.go(ls)

def w_mnat(m: Maybe<&2, Nat>) -> List<&2, Nat>:
  match m:
    case None{}:
      [0n]
    case Some{v}:
      [1n, v]

def w_kind(k: R.LKind) -> Nat:
  match k:
    case R.Ctx{}:
      0n
    case R.Add{}:
      1n
    case R.Rem{}:
      2n

def w_dlines(ls: List<&2, R.DLine>) -> List<&2, Nat>:
  match ls:
    case Nil{}:
      []
    case Con{R.DLine{k, o, n, l}, t}:
      w_kind(k) <> List.append(&2, Nat, w_mnat(o), List.append(&2, Nat, w_mnat(n), List.append(&2, Nat, w_line(l), w_dlines(t))))

def w_hunks.go(hs: List<&2, R.Hunk>) -> List<&2, Nat>:
  match hs:
    case Nil{}:
      []
    case Con{R.Hunk{os, ol, ns, nl, +ls}, t}:
      List.append(&2, Nat, [os, ol, ns, nl, List.length(&2, R.DLine, ls)], List.append(&2, Nat, w_dlines(ls), w_hunks.go(t)))

def w_hunks(+hs: List<&2, R.Hunk>) -> List<&2, Nat>:
  List.length(&2, R.Hunk, hs) <> w_hunks.go(hs)

def w_note(n: R.Note) -> Nat:
  match n:
    case R.NoNote{}:
      0n
    case R.TooExpensive{}:
      1n
    case R.InputTooLarge{}:
      2n

def w_diff(d: R.Diff) -> List<&2, Nat>:
  match d:
    case R.Diff{n, ad, rm, hs}:
      w_note(n) <> (ad <> (rm <> w_hunks(hs)))

def w_dir(d: R.Dir) -> Nat:
  match d:
    case R.Stage{}:
      0n
    case R.Unstage{}:
      1n
    case R.Discard{}:
      2n

def w_pick(p: R.Pick) -> List<&2, Nat>:
  match p:
    case R.PickFile{}:
      [0n]
    case R.PickHunk{h}:
      [1n, h]
    case R.PickLines{h, +xs}:
      2n <> (h <> (List.length(&2, Nat, xs) <> xs))

def w_sign(s: R.Sign) -> Nat:
  match s:
    case R.SCtx{}:
      0n
    case R.SRem{}:
      1n
    case R.SAdd{}:
      2n

def w_tok(t: R.Tok) -> List<&2, Nat>:
  match t:
    case R.TDiffGit{}:
      [0n]
    case R.TNewMode{m}:
      [1n, m]
    case R.TDelMode{m}:
      [2n, m]
    case R.TMinusA{}:
      [3n]
    case R.TMinusNull{}:
      [4n]
    case R.TPlusB{}:
      [5n]
    case R.TPlusNull{}:
      [6n]
    case R.THunk{a, b, c, d}:
      [7n, a, b, c, d]
    case R.TBody{s, x, e}:
      [8n, w_sign(s), x, w_eol(e)]
    case R.TMarker{}:
      [9n]

def w_toks(ts: List<&2, R.Tok>) -> List<&2, Nat>:
  match ts:
    case Nil{}:
      []
    case Con{t, rest}:
      List.append(&2, Nat, w_tok(t), w_toks(rest))

def w_res7(r: Res7) -> List<&2, Nat>:
  match r:
    case RUnexp{}:
      [0n]
    case RNone{}:
      [1n]
    case RSome{+ts}:
      2n <> (List.length(&2, R.Tok, ts) <> w_toks(ts))

def w_mres(m: Maybe<&2, List<&2, R.Line>>) -> List<&2, Nat>:
  match m:
    case None{}:
      [0n]
    case Some{ls}:
      1n <> w_lines(ls)

def w_muts(ms: List<&2, Mut>) -> List<&2, Nat>:
  match ms:
    case Nil{}:
      []
    case Con{Mut{a, m}, t}:
      List.append(&2, Nat, w_lines(a), List.append(&2, Nat, w_mres(m), w_muts(t)))

def w_case1(c: Case1) -> List<&2, Nat>:
  match c:
    case Case1{a, b, d, +ms}:
      List.append(&2, Nat, w_lines(a), List.append(&2, Nat, w_lines(b), List.append(&2, Nat, w_diff(d), List.length(&2, Mut, ms) <> w_muts(ms))))

def w_case2(c: Case2) -> List<&2, Nat>:
  match c:
    case Case2{a, x, w, d}:
      List.append(&2, Nat, w_lines(a), x <> (w <> w_diff(d)))

def w_case3(c: Case3) -> List<&2, Nat>:
  match c:
    case Case3{a, b, d, w}:
      List.append(&2, Nat, w_lines(a), List.append(&2, Nat, w_lines(b), List.append(&2, Nat, w_diff(d), w_hunks(w))))

def w_case7(c: Case7) -> List<&2, Nat>:
  match c:
    case Case7{dir, o, n, d, oe, ne, m, pk, res}:
      w_dir(dir) <> List.append(&2, Nat, w_lines(o), List.append(&2, Nat, w_lines(n), List.append(&2, Nat, w_diff(d), w_bool(oe) <> (w_bool(ne) <> (m <> List.append(&2, Nat, w_pick(pk), w_res7(res)))))))

# Echo: each case is its kind (1, 2, 3, 7) then that kind's numbers. Read it
# typed and write it back; None when it does not read.
def echo_case(ns: List<&2, Nat>) -> Maybe<&2, List<&2, Nat>>:
  match ns:
    case Con{1n, t}:
      Maybe.map(&2, Case1, List<&2, Nat>, c => 1n <> w_case1(c), whole(Case1, p_case1(t)))
    case Con{2n, t}:
      Maybe.map(&2, Case2, List<&2, Nat>, c => 2n <> w_case2(c), whole(Case2, p_case2(t)))
    case Con{3n, t}:
      Maybe.map(&2, Case3, List<&2, Nat>, c => 3n <> w_case3(c), whole(Case3, p_case3(t)))
    case Con{7n, t}:
      Maybe.map(&2, Case7, List<&2, Nat>, c => 7n <> w_case7(c), whole(Case7, p_case7(t)))
    case _:
      None{}
