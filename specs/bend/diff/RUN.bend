# Runner for the diff conformance tests (F3): reads one frame from stdin and
# prints one verdict line per case: `<i> ok`, `<i> fail <code>` or
# `<i> pre <code>` (a precondition of the case does not hold). Mode echo
# prints `echo <hex>`: the frame read typed and written back.
#
# covers: crates/diff/tests/conformance.rs (law_1_*, law_2_*, law_3_*,
#           law_7_*, law_15_*, echo_round_trips_every_batch)
#   through ./REF.bend and ./WIRE.bend (imported, never copied)
# sync: unconfirmed
#
# Only this file does IO. The verdict functions below glue the proven
# reference functions together; they decide nothing on their own.
import Base
import ./REF.bend as R
import ./WIRE.bend as W

type V is Data:
  VOk{}
  VFail{code: String}
  VPre{code: String}

def guardv(c: Bool, +code: String, k: V) -> V:
  match c:
    case False{}:
      VFail{code}
    case True{}:
      k

def prev(c: Bool, +code: String, k: V) -> V:
  match c:
    case False{}:
      VPre{code}
    case True{}:
      k

def code(+p: String, n: Nat) -> String:
  p ++ Nat.show(n)

def is_done(-A: Data, r: Result<&2, &2, Nat, A>) -> Bool:
  match r:
    case Fail{_}:
      False{}
    case Done{_}:
      True{}

def not_too_large(n: R.Note) -> Bool:
  match n:
    case R.InputTooLarge{}:
      False{}
    case R.NoNote{}:
      True{}
    case R.TooExpensive{}:
      True{}

def is_no_note(n: R.Note) -> Bool:
  match n:
    case R.NoNote{}:
      True{}
    case R.TooExpensive{}:
      False{}
    case R.InputTooLarge{}:
      False{}

def diff_note(d: R.Diff) -> R.Note:
  match d:
    case R.Diff{n, _, _, _}:
      n

def diff_added(d: R.Diff) -> Nat:
  match d:
    case R.Diff{_, a, _, _}:
      a

def diff_removed(d: R.Diff) -> Nat:
  match d:
    case R.Diff{_, _, r, _}:
      r

# ================================================================ law 1

def same_result(bend: Result<&2, &2, R.AErr, List<&2, R.Line>>, rust: Maybe<&2, List<&2, R.Line>>) -> Bool:
  match bend:
    case Fail{_}:
      match rust:
        case None{}:
          True{}
        case Some{_}:
          False{}
    case Done{out}:
      match rust:
        case None{}:
          False{}
        case Some{ls}:
          R.lines_eq(out, ls)

def parity(+hs: List<&2, R.Hunk>, ms: List<&2, W.Mut>) -> Bool:
  match ms:
    case Nil{}:
      True{}
    case Con{W.Mut{base, res}, t}:
      Bool.and(same_result(R.apply(hs, base), res), parity(hs, t))

def law1.applied(r: Result<&2, &2, R.AErr, List<&2, R.Line>>, +b: List<&2, R.Line>, +hs: List<&2, R.Hunk>, +ms: List<&2, W.Mut>) -> V:
  match r:
    case Fail{_}:
      VFail{"apply-refused"}
    case Done{out}:
      guardv(R.lines_eq(out, b), "apply-result", guardv(parity(hs, ms), "apply-parity", VOk{}))

# apply(rust_diff, a) == b, and on mutated bases Bend's apply agrees with
# Rust's (Ok and the same text, or both Err): R29.
def law1(c: W.Case1) -> V:
  match c:
    case W.Case1{+a, +b, +d, +ms}:
      prev(not_too_large(diff_note(d)), "note", law1.applied(R.apply(R.Diff.hunks(d), a), b, R.Diff.hunks(d), ms))

# ================================================================ law 2

def law2(c: W.Case2) -> V:
  match c:
    case W.Case2{+a, +ctx, +mw, +d}:
      guardv(R.diff_eq(d, R.ref_diff(a, a, ctx, mw)), "not-the-empty-diff", VOk{})

# ================================================================ law 3

def law3.wider(r: Result<&2, &2, Nat, Unit>) -> V:
  match r:
    case Fail{n}:
      VFail{code("wider-c", n)}
    case Done{_}:
      VOk{}

def law3.first(r: Result<&2, &2, Nat, Unit>, k: V) -> V:
  match r:
    case Fail{n}:
      VFail{code("c", n)}
    case Done{_}:
      k

def law3(c: W.Case3) -> V:
  match c:
    case W.Case3{+a, +b, +d, +w}:
      law3.first(R.check_hunks(a, b, R.Diff.hunks(d), diff_added(d), diff_removed(d)), law3.wider(R.check_hunks(a, b, w, diff_added(d), diff_removed(d))))

# ================================================================ law 7 and R30

def nat_lt(+a: Nat, +b: Nat) -> Bool:
  Nat.is_lt(a, b)

def all_lt(xs: List<&2, Nat>, +n: Nat) -> Bool:
  match xs:
    case Nil{}:
      True{}
    case Con{x, t}:
      Bool.and(Nat.is_lt(x, n), all_lt(t, n))

def hunk_len(hs: List<&2, R.Hunk>, +i: Nat) -> Maybe<&2, Nat>:
  match hs:
    case Nil{}:
      None{}
    case Con{R.Hunk{_, _, _, _, ls}, t}:
      match i:
        case 0n:
          Some{List.length(&2, R.DLine, ls)}
        case 1n+p:
          hunk_len(t, p)

def pick_ok.lines(m: Maybe<&2, Nat>, xs: List<&2, Nat>) -> Bool:
  match m:
    case None{}:
      False{}
    case Some{n}:
      all_lt(xs, n)

def pick_ok(p: R.Pick, +hs: List<&2, R.Hunk>) -> Bool:
  match p:
    case R.PickFile{}:
      True{}
    case R.PickHunk{h}:
      Maybe.is_some(&2, Nat, hunk_len(hs, h))
    case R.PickLines{h, xs}:
      pick_ok.lines(hunk_len(hs, h), xs)

def is_file(p: R.Pick) -> Bool:
  match p:
    case R.PickFile{}:
      True{}
    case R.PickHunk{_}:
      False{}
    case R.PickLines{_, _}:
      False{}

def dir_ok(+mode: Nat, d: R.Dir) -> Bool:
  match d:
    case R.Discard{}:
      Nat.is_eq(mode, 7n)
    case R.Stage{}:
      Nat.is_eq(mode, 15n)
    case R.Unstage{}:
      Nat.is_eq(mode, 15n)

def is_unexp(r: W.Res7) -> Bool:
  match r:
    case W.RUnexp{}:
      True{}
    case W.RNone{}:
      False{}
    case W.RSome{_}:
      False{}

def is_none(r: W.Res7) -> Bool:
  match r:
    case W.RUnexp{}:
      False{}
    case W.RNone{}:
      True{}
    case W.RSome{_}:
      False{}

# Everything a patch for `e` must satisfy (header, hunk count, recount,
# starts, result text, valid text).
type Want is Data:
  Want{src: List<&2, R.Line>, e: List<&2, R.Line>, head: R.PHead, hunks: Nat}

def patch.applied(r: Result<&2, &2, Nat, List<&2, R.Line>>, +e: List<&2, R.Line>) -> V:
  match r:
    case Fail{n}:
      VFail{code("patch-c", n)}
    case Done{+out}:
      guardv(R.lines_eq(out, e), "patch-result", guardv(R.well_formed(out), "patch-ill-formed", VOk{}))

def patch.parsed(m: Maybe<&2, R.Patch>, w: Want) -> V:
  match m:
    case None{}:
      VFail{"patch-tokens"}
    case Some{R.Patch{head, +phs}}:
      match w:
        case Want{+src, +e, +wh, +n}:
          guardv(R.head_eq(head, wh), "patch-header", guardv(Nat.is_eq(List.length(&2, R.PHunk, phs), n), "patch-hunk-count", patch.applied(R.apply_patch(phs, src), e)))

def patch.check(r: W.Res7, w: Want) -> V:
  match r:
    case W.RUnexp{}:
      VFail{"refused-an-expressible-selection"}
    case W.RNone{}:
      VFail{"no-patch-for-a-change"}
    case W.RSome{toks}:
      patch.parsed(R.parse_patch(toks), w)

# Given the selection that must be applied (`m`, after any widening) and
# its expected text `e`.
def law7.target(+c: W.Case7, +m0: List<&2, List<&2, Bool>>, +src: List<&2, R.Line>, +src_exists: Bool, +res_exists: Bool, +e: List<&2, R.Line>) -> V:
  match c:
    case W.Case7{_, _, _, _, _, _, +mode, +pick, +res}:
      +emitted = R.any_mask(m0)
      +wfo = Bool.and(Bool.not(emitted), Bool.and(is_file(pick), Bool.not(R.bool_eq(src_exists, res_exists))))
      Bool.pick(V, Bool.or(emitted, wfo), patch.check(res, Want{src, e, R.ref_head(src_exists, res_exists, Bool.not(R.nonempty(R.Line, e)), wfo, emitted, mode), R.count_true(m0)}), guardv(is_none(res), "patch-for-no-change", VOk{}))

def law7.widened(r: Result<&2, &2, R.AErr, List<&2, R.Line>>, +c: W.Case7, +m0: List<&2, List<&2, Bool>>, +src: List<&2, R.Line>, +se: Bool, +re: Bool) -> V:
  match r:
    case Fail{_}:
      VFail{"widened-expected"}
    case Done{+e}:
      guardv(R.well_formed(e), "widened-ill-formed", law7.target(c, m0, src, se, re, e))

def law7.widen(m: Maybe<&2, List<&2, List<&2, Bool>>>, +dir: R.Dir, +hs: List<&2, R.Hunk>, +c: W.Case7, +m0: List<&2, List<&2, Bool>>, +src: List<&2, R.Line>, +se: Bool, +re: Bool, res: W.Res7) -> V:
  match m:
    case None{}:
      guardv(is_unexp(res), "must-refuse-no-twin", VOk{})
    case Some{m1}:
      law7.widened(R.expected(dir, src, hs, m1), c, m0, src, se, re)

def law7.ill(+dir: R.Dir, +hs: List<&2, R.Hunk>, +c: W.Case7, +m0: List<&2, List<&2, Bool>>, +src: List<&2, R.Line>, +se: Bool, +re: Bool, +res: W.Res7) -> V:
  match dir:
    case R.Discard{}:
      guardv(is_unexp(res), "must-refuse", VOk{})
    case R.Stage{}:
      law7.widen(R.widen_all(R.Stage{}, hs, m0), R.Stage{}, hs, c, m0, src, se, re, res)
    case R.Unstage{}:
      law7.widen(R.widen_all(R.Unstage{}, hs, m0), R.Unstage{}, hs, c, m0, src, se, re, res)

def law7.expected(r: Result<&2, &2, R.AErr, List<&2, R.Line>>, +dir: R.Dir, +hs: List<&2, R.Hunk>, +c: W.Case7, +m0: List<&2, List<&2, Bool>>, +src: List<&2, R.Line>, +se: Bool, +re: Bool, +res: W.Res7) -> V:
  match r:
    case Fail{_}:
      VPre{"expected"}
    case Done{+e0}:
      Bool.pick(V, R.well_formed(e0), law7.target(c, m0, src, se, re, e0), law7.ill(dir, hs, c, m0, src, se, re, res))

def law7.go(+mode: Nat, +c: W.Case7) -> V:
  match c:
    case W.Case7{+dir, +o, +n, +d, +oe, +ne, _, +pick, +res}:
      +hs = R.Diff.hunks(d)
      +rv = R.reverts(dir)
      +src = Bool.pick(List<&2, R.Line>, rv, n, o)
      +se = Bool.pick(Bool, rv, ne, oe)
      +re = Bool.pick(Bool, rv, oe, ne)
      +m0 = R.mask(hs, pick, 0n)
      prev(dir_ok(mode, dir), "direction", prev(is_no_note(diff_note(d)), "note", prev(is_done(Unit, R.check_hunks(o, n, hs, diff_added(d), diff_removed(d))), "diff", prev(pick_ok(pick, hs), "pick", law7.expected(R.expected(dir, src, hs, m0), dir, hs, c, m0, src, se, re, res)))))

# ================================================================ batch

def verdict.one(m: Maybe<&2, W.Case1>) -> V:
  match m:
    case None{}:
      VPre{"unreadable-case"}
    case Some{c}:
      law1(c)

def verdict.two(m: Maybe<&2, W.Case2>) -> V:
  match m:
    case None{}:
      VPre{"unreadable-case"}
    case Some{c}:
      law2(c)

def verdict.three(m: Maybe<&2, W.Case3>) -> V:
  match m:
    case None{}:
      VPre{"unreadable-case"}
    case Some{c}:
      law3(c)

def verdict.seven(+mode: Nat, m: Maybe<&2, W.Case7>) -> V:
  match m:
    case None{}:
      VPre{"unreadable-case"}
    case Some{c}:
      law7.go(mode, c)

def verdict(+mode: Nat, +c: List<&2, Nat>) -> V:
  match mode:
    case 1n:
      verdict.one(W.whole(W.Case1, W.p_case1(c)))
    case 2n:
      verdict.two(W.whole(W.Case2, W.p_case2(c)))
    case 3n:
      verdict.three(W.whole(W.Case3, W.p_case3(c)))
    case _:
      verdict.seven(mode, W.whole(W.Case7, W.p_case7(c)))

def show_v(+i: Nat, v: V) -> String:
  match v:
    case VOk{}:
      Nat.show(i) ++ " ok"
    case VFail{c}:
      Nat.show(i) ++ " fail " ++ c
    case VPre{c}:
      Nat.show(i) ++ " pre " ++ c

def print_all(+mode: Nat, cs: List<&2, List<&2, Nat>>, +i: Nat) -> IO(Unit):
  match cs:
    case Nil{}:
      IO.pure(Unit, Unit{})
    case Con{c, t}:
      do IO<Unit>:
        IO.print(show_v(i, verdict(mode, c)))
        print_all(mode, t, 1n+i)

# ---------------------------------------------------------------- echo

def hex_digit(+n: Nat) -> Char:
  Bool.pick(Char, Nat.is_lt(n, 10n), Chr{U32.from_nat(Nat.add(48n, n))}, Chr{U32.from_nat(Nat.add(87n, n))})

def hex_pair(qr: Nat & Nat, acc: String) -> String:
  (q, r) = qr
  SCon{hex_digit(q), SCon{hex_digit(r), acc}}

def hex_byte(b: Nat, acc: String) -> String:
  hex_pair(Nat.divmod(b, 16n), acc)

def mcons_n(a: Maybe<&2, List<&2, Nat>>, b: Maybe<&2, List<&2, List<&2, Nat>>>) -> Maybe<&2, List<&2, List<&2, Nat>>>:
  match a:
    case None{}:
      None{}
    case Some{x}:
      match b:
        case None{}:
          None{}
        case Some{xs}:
          Some{x <> xs}

def hex_go(rev_bytes: List<&2, Nat>, acc: String) -> String:
  match rev_bytes:
    case Nil{}:
      acc
    case Con{b, t}:
      hex_go(t, hex_byte(b, acc))

def echo_all(cs: List<&2, List<&2, Nat>>) -> Maybe<&2, List<&2, List<&2, Nat>>>:
  match cs:
    case Nil{}:
      Some{[]}
    case Con{c, t}:
      mcons_n(W.echo_case(c), echo_all(t))

# ---------------------------------------------------------------- main

def to_nats(bs: List<&2, U32>, acc: List<&2, Nat>) -> List<&2, Nat>:
  match bs:
    case Nil{}:
      List.reverse(&2, Nat, acc)
    case Con{b, t}:
      to_nats(t, U32.to_nat(b) <> acc)

def run_echo(m: Maybe<&2, List<&2, List<&2, Nat>>>) -> IO(Unit):
  match m:
    case None{}:
      IO.die(Unit, 3, "echo: a case does not read")
    case Some{cs}:
      IO.print("echo " ++ hex_go(List.reverse(&2, Nat, W.encode(W.Frame{0n, cs})), ""))

def run_frame(m: Maybe<&2, W.Frame>) -> IO(Unit):
  match m:
    case None{}:
      IO.die(Unit, 2, "bad frame")
    case Some{W.Frame{+mode, cs}}:
      match mode:
        case 0n:
          run_echo(echo_all(cs))
        case 1n+_:
          print_all(mode, cs, 0n)

def finish(p: File & Result<&1, &1, U32 & String, List<&2, U32>>) -> IO(Unit):
  match p:
    case (f, r):
      do IO<Unit>:
        File.close(f)
        bs : List<&2, U32> <- IO.pass(List<&2, U32>, r)
        run_frame(W.decode(to_nats(bs, [])))

def main() -> IO(Unit):
  do IO<Unit>:
    f : File <- IO.try(File, File.open("/dev/stdin", "r"))
    p : File & Result<&1, &1, U32 & String, List<&2, U32>> <- File.read_bytes(f, 268435456)
    finish(p)
