# Reference for the diff area (F3): apply, hunk checker, reference diff,
# expected selection results, patch reader and patch applier.
#
# covers: crates/diff/src/model.rs (Eol, LineKind, DiffLine, Hunk, Stats,
#           DiffNote, TextDiff),
#         crates/diff/src/apply.rs (TextDiff::apply),
#         crates/diff/src/hunks.rs (build_hunks: old_start/new_start
#           convention, line numbers, stats),
#         crates/diff/src/lib.rs (diff_text: `*old == *new` early return,
#           TooExpensive whole-file fallback),
#         crates/diff/src/patch.rs (Direction, Pick, mask, widen, rewrite
#           table, build_patch header kinds, hunk headers, header_start)
# sync: unconfirmed
#
# Abstractions (see specs/bend/README.md and docs/phases/F3-*.md, "Desain"):
# - A line is `Line{text, eol}`: `text` is a per-case id of the line's bytes
#   without its ending (equal ids <=> equal bytes, interned by the Rust test
#   with its own splitter), `eol` is `Lf | CrLf | NoEol`.
# - Only exact diffs (`Whitespace::Exact`, `!ignore_blank_lines`) are judged,
#   so `apply` checks Context and Removed lines byte for byte (R29).
# - Which edit script Rust picks (Myers, histogram, slide) is not modelled:
#   `check_hunks` judges any script; `ref_diff` is a simple witness.
# - Checkers return `Done{Unit{}}` or `Fail{code}`; RUN.bend prints the code.
import Base

# ================================================================ model

# crates/diff/src/model.rs Eol
type Eol is Data:
  Lf{}
  CrLf{}
  NoEol{}

type Line is Data:
  Line{text: Nat, eol: Eol}

# crates/diff/src/model.rs LineKind
type LKind is Data:
  Ctx{}
  Add{}
  Rem{}

# crates/diff/src/model.rs DiffLine (text range + eol become `line`)
type DLine is Data:
  DLine{kind: LKind, old_no: Maybe<&2, Nat>, new_no: Maybe<&2, Nat>, line: Line}

# crates/diff/src/model.rs Hunk
type Hunk is Data:
  Hunk{old_start: Nat, old_len: Nat, new_start: Nat, new_len: Nat, lines: List<&2, DLine>}

# crates/diff/src/model.rs DiffNote (None is NoNote)
type Note is Data:
  NoNote{}
  TooExpensive{}
  InputTooLarge{}

# crates/diff/src/model.rs TextDiff without its buffers: note, stats, hunks.
type Diff is Data:
  Diff{note: Note, added: Nat, removed: Nat, hunks: List<&2, Hunk>}

def Diff.hunks(d: Diff) -> List<&2, Hunk>:
  match d:
    case Diff{_, _, _, hs}:
      hs

# ================================================================ equality

def eol_eq(a: Eol, b: Eol) -> Bool:
  match a b:
    case Lf{} Lf{}:
      True{}
    case Lf{} CrLf{}:
      False{}
    case Lf{} NoEol{}:
      False{}
    case CrLf{} Lf{}:
      False{}
    case CrLf{} CrLf{}:
      True{}
    case CrLf{} NoEol{}:
      False{}
    case NoEol{} Lf{}:
      False{}
    case NoEol{} CrLf{}:
      False{}
    case NoEol{} NoEol{}:
      True{}

def line_eq(a: Line, b: Line) -> Bool:
  match a b:
    case Line{t1, e1} Line{t2, e2}:
      Bool.and(Nat.is_eq(t1, t2), eol_eq(e1, e2))

def lines_eq(xs: List<&2, Line>, ys: List<&2, Line>) -> Bool:
  match xs ys:
    case Nil{} Nil{}:
      True{}
    case Nil{} Con{_, _}:
      False{}
    case Con{_, _} Nil{}:
      False{}
    case Con{x, xt} Con{y, yt}:
      Bool.and(line_eq(x, y), lines_eq(xt, yt))

def Line.eol(l: Line) -> Eol:
  match l:
    case Line{_, e}:
      e

def is_no_eol(e: Eol) -> Bool:
  match e:
    case Lf{}:
      False{}
    case CrLf{}:
      False{}
    case NoEol{}:
      True{}

# A text is valid when only its last line may lack a newline.
def well_formed(xs: List<&2, Line>) -> Bool:
  match xs:
    case Nil{}:
      True{}
    case Con{Line{_, e}, t}:
      match t:
        case Nil{}:
          True{}
        case Con{h2, t2}:
          Bool.and(Bool.not(is_no_eol(e)), well_formed(h2 <> t2))

# ================================================================ list helpers

type LL is Data:
  LL{fst: List<&2, Line>, snd: List<&2, Line>}

def split.cons(+h: Line, m: Maybe<&2, LL>) -> Maybe<&2, LL>:
  match m:
    case None{}:
      None{}
    case Some{LL{g, r}}:
      Some{LL{h <> g, r}}

# The first `k` lines and the rest, or None when there are fewer than `k`.
def split(k: Nat, xs: List<&2, Line>) -> Maybe<&2, LL>:
  match k:
    case 0n:
      Some{LL{[], xs}}
    case 1n+p:
      match xs:
        case Nil{}:
          None{}
        case Con{h, t}:
          split.cons(h, split(p, t))

def rev(xs: List<&2, Line>) -> List<&2, Line>:
  match xs:
    case Nil{}:
      []
    case Con{h, t}:
      List.append(&2, Line, rev(t), [h])

# Lines before a hunk on one side (0-based): git's convention is that a
# hunk with length 0 names the line before it. A non-empty hunk at 0 has no
# such line: Rust's `wrapping_sub` makes it OutOfOrder.
def side_first(start: Nat, len: Nat) -> Maybe<&2, Nat>:
  match start len:
    case 0n 0n:
      Some{0n}
    case 0n 1n+_:
      None{}
    case 1n+p 0n:
      Some{1n+p}
    case 1n+p 1n+_:
      Some{p}

# crates/diff/src/patch.rs header_start, crates/diff/src/hunks.rs:135-145
def header_start(+before: Nat, len: Nat) -> Nat:
  match len:
    case 0n:
      before
    case 1n+_:
      1n+before

def count_old(ls: List<&2, DLine>) -> Nat:
  match ls:
    case Nil{}:
      0n
    case Con{DLine{k, _, _, _}, t}:
      match k:
        case Add{}:
          count_old(t)
        case Ctx{}:
          1n+count_old(t)
        case Rem{}:
          1n+count_old(t)

def count_new(ls: List<&2, DLine>) -> Nat:
  match ls:
    case Nil{}:
      0n
    case Con{DLine{k, _, _, _}, t}:
      match k:
        case Rem{}:
          count_new(t)
        case Ctx{}:
          1n+count_new(t)
        case Add{}:
          1n+count_new(t)

# ================================================================ apply (law 1, R29)

# crates/diff/src/apply.rs ApplyError (InputTooLarge is outside F3)
type AErr is Data:
  OutOfOrder{}
  Mismatch{}
  BadHeader{}

# Inside a hunk: output so far, lines of `a` not yet read, cursor, consumed.
type LSt is Data:
  LSt{out: List<&2, Line>, rest: List<&2, Line>, cur: Nat, cons: Nat}

# Between hunks: output so far, lines of `a` not yet read, cursor.
type ASt is Data:
  ASt{out: List<&2, Line>, rest: List<&2, Line>, cur: Nat}

def old_eq(ok: Bool, keep: Bool, +h: Line, +out: List<&2, Line>, +t: List<&2, Line>, +cur: Nat, +cons: Nat) -> Result<&2, &2, AErr, LSt>:
  match ok:
    case False{}:
      Fail{Mismatch{}}
    case True{}:
      match keep:
        case True{}:
          Done{LSt{List.append(&2, Line, out, [h]), t, 1n+cur, 1n+cons}}
        case False{}:
          Done{LSt{out, t, 1n+cur, 1n+cons}}

def old_no_ok(ok: Bool, keep: Bool, +l: Line, +out: List<&2, Line>, rest: List<&2, Line>, +cur: Nat, +cons: Nat) -> Result<&2, &2, AErr, LSt>:
  match ok:
    case False{}:
      Fail{Mismatch{}}
    case True{}:
      match rest:
        case Nil{}:
          Fail{Mismatch{}}
        case Con{+h, t}:
          old_eq(line_eq(h, l), keep, h, out, t, cur, cons)

# crates/diff/src/apply.rs:52-71 for a Context (keep) or Removed line.
def old_line(keep: Bool, ono: Maybe<&2, Nat>, +l: Line, +out: List<&2, Line>, +rest: List<&2, Line>, +cur: Nat, +cons: Nat) -> Result<&2, &2, AErr, LSt>:
  match ono:
    case None{}:
      Fail{BadHeader{}}
    case Some{o}:
      old_no_ok(Nat.is_eq(o, 1n+cur), keep, l, out, rest, cur, cons)

def line_step(st: Result<&2, &2, AErr, LSt>, dl: DLine) -> Result<&2, &2, AErr, LSt>:
  match st:
    case Fail{e}:
      Fail{e}
    case Done{LSt{+out, +rest, +cur, +cons}}:
      match dl:
        case DLine{k, ono, _, +l}:
          match k:
            case Add{}:
              Done{LSt{List.append(&2, Line, out, [l]), rest, cur, cons}}
            case Ctx{}:
              old_line(True{}, ono, l, out, rest, cur, cons)
            case Rem{}:
              old_line(False{}, ono, l, out, rest, cur, cons)

def lines_go(ls: List<&2, DLine>, st: Result<&2, &2, AErr, LSt>) -> Result<&2, &2, AErr, LSt>:
  match ls:
    case Nil{}:
      st
    case Con{dl, t}:
      lines_go(t, line_step(st, dl))

def hunk_cons(ok: Bool, +o: List<&2, Line>, +r: List<&2, Line>, +c: Nat) -> Result<&2, &2, AErr, ASt>:
  match ok:
    case False{}:
      Fail{BadHeader{}}
    case True{}:
      Done{ASt{o, r, c}}

def hunk_end(res: Result<&2, &2, AErr, LSt>, +ol: Nat) -> Result<&2, &2, AErr, ASt>:
  match res:
    case Fail{e}:
      Fail{e}
    case Done{LSt{+o, +r, +c, +k}}:
      hunk_cons(Nat.is_eq(k, ol), o, r, c)

def hunk_split(m: Maybe<&2, LL>, +f: Nat, +ol: Nat, ls: List<&2, DLine>, +out: List<&2, Line>) -> Result<&2, &2, AErr, ASt>:
  match m:
    case None{}:
      Fail{OutOfOrder{}}
    case Some{LL{+g, +r}}:
      hunk_end(lines_go(ls, Done{LSt{List.append(&2, Line, out, g), r, f, 0n}}), ol)

def hunk_gap(bad: Bool, +f: Nat, +ol: Nat, ls: List<&2, DLine>, +out: List<&2, Line>, +rest: List<&2, Line>, +cur: Nat) -> Result<&2, &2, AErr, ASt>:
  match bad:
    case True{}:
      Fail{OutOfOrder{}}
    case False{}:
      hunk_split(split(Nat.sub(f, cur), rest), f, ol, ls, out)

def hunk_first(mf: Maybe<&2, Nat>, +ol: Nat, ls: List<&2, DLine>, +out: List<&2, Line>, +rest: List<&2, Line>, +cur: Nat) -> Result<&2, &2, AErr, ASt>:
  match mf:
    case None{}:
      Fail{OutOfOrder{}}
    case Some{+f}:
      hunk_gap(Nat.is_lt(f, cur), f, ol, ls, out, rest, cur)

def hunk_step(st: Result<&2, &2, AErr, ASt>, h: Hunk) -> Result<&2, &2, AErr, ASt>:
  match st:
    case Fail{e}:
      Fail{e}
    case Done{ASt{+out, +rest, +cur}}:
      match h:
        case Hunk{+os, +ol, _, _, ls}:
          hunk_first(side_first(os, ol), ol, ls, out, rest, cur)

def apply_go(hs: List<&2, Hunk>, st: Result<&2, &2, AErr, ASt>) -> Result<&2, &2, AErr, ASt>:
  match hs:
    case Nil{}:
      st
    case Con{h, t}:
      apply_go(t, hunk_step(st, h))

def apply_finish(st: Result<&2, &2, AErr, ASt>) -> Result<&2, &2, AErr, List<&2, Line>>:
  match st:
    case Fail{e}:
      Fail{e}
    case Done{ASt{o, r, _}}:
      Done{List.append(&2, Line, o, r)}

# crates/diff/src/apply.rs TextDiff::apply on an exact diff.
def apply(hs: List<&2, Hunk>, a: List<&2, Line>) -> Result<&2, &2, AErr, List<&2, Line>>:
  apply_finish(apply_go(hs, Done{ASt{[], a, 0n}}))

# ================================================================ check_hunks (law 3)

# Failure codes (printed as `fail c<n>` by RUN.bend):
#   1 old start   2 new start   3 overlap   4 gap sizes differ   5 gap too long
#   6 gap content 7 old_no      8 new_no    9 old content       10 new content
#  11 old_len    12 new_len    13 no change 14 tail differs     15 stats

type CSt is Data:
  CSt{ra: List<&2, Line>, rb: List<&2, Line>, oc: Nat, nc: Nat, add: Nat, rem: Nat}

# Inside a hunk; `ok`/`nk` count lines read on each side, `ch` = saw a change.
type KSt is Data:
  KSt{ra: List<&2, Line>, rb: List<&2, Line>, oc: Nat, nc: Nat, ok: Nat, nk: Nat, add: Nat, rem: Nat, ch: Bool}

def guard(-A: Data, c: Bool, +code: Nat, k: Result<&2, &2, Nat, A>) -> Result<&2, &2, Nat, A>:
  match c:
    case False{}:
      Fail{code}
    case True{}:
      k

def no_is(m: Maybe<&2, Nat>, +want: Nat) -> Bool:
  match m:
    case None{}:
      False{}
    case Some{v}:
      Nat.is_eq(v, want)

def no_none(m: Maybe<&2, Nat>) -> Bool:
  match m:
    case None{}:
      True{}
    case Some{_}:
      False{}

def head_is(xs: List<&2, Line>, +l: Line) -> Bool:
  match xs:
    case Nil{}:
      False{}
    case Con{h, _}:
      line_eq(h, l)

def kline(st: Result<&2, &2, Nat, KSt>, dl: DLine) -> Result<&2, &2, Nat, KSt>:
  match st:
    case Fail{e}:
      Fail{e}
    case Done{KSt{+ra, +rb, +oc, +nc, +ok, +nk, +ad, +rm, +ch}}:
      match dl:
        case DLine{k, ono, nno, +l}:
          match k:
            case Ctx{}:
              guard(KSt, no_is(ono, 1n+oc), 7n, guard(KSt, no_is(nno, 1n+nc), 8n, guard(KSt, head_is(ra, l), 9n, guard(KSt, head_is(rb, l), 10n, Done{KSt{List.tail(&2, Line, ra), List.tail(&2, Line, rb), 1n+oc, 1n+nc, 1n+ok, 1n+nk, ad, rm, ch}}))))
            case Rem{}:
              guard(KSt, no_is(ono, 1n+oc), 7n, guard(KSt, no_none(nno), 8n, guard(KSt, head_is(ra, l), 9n, Done{KSt{List.tail(&2, Line, ra), rb, 1n+oc, nc, 1n+ok, nk, ad, 1n+rm, True{}}})))
            case Add{}:
              guard(KSt, no_none(ono), 7n, guard(KSt, no_is(nno, 1n+nc), 8n, guard(KSt, head_is(rb, l), 10n, Done{KSt{ra, List.tail(&2, Line, rb), oc, 1n+nc, ok, 1n+nk, 1n+ad, rm, True{}}})))

def klines(ls: List<&2, DLine>, st: Result<&2, &2, Nat, KSt>) -> Result<&2, &2, Nat, KSt>:
  match ls:
    case Nil{}:
      st
    case Con{dl, t}:
      klines(t, kline(st, dl))

def khunk_end(r: Result<&2, &2, Nat, KSt>, +ol: Nat, +nl: Nat) -> Result<&2, &2, Nat, CSt>:
  match r:
    case Fail{e}:
      Fail{e}
    case Done{KSt{+ra, +rb, +oc, +nc, +ok, +nk, +ad, +rm, +ch}}:
      guard(CSt, Nat.is_eq(ok, ol), 11n, guard(CSt, Nat.is_eq(nk, nl), 12n, guard(CSt, ch, 13n, Done{CSt{ra, rb, oc, nc, ad, rm}})))

def kgap(ga: Maybe<&2, LL>, gb: Maybe<&2, LL>, +fo: Nat, +fn: Nat, +ol: Nat, +nl: Nat, ls: List<&2, DLine>, +ad: Nat, +rm: Nat) -> Result<&2, &2, Nat, CSt>:
  match ga:
    case None{}:
      Fail{5n}
    case Some{LL{+g1, +r1}}:
      match gb:
        case None{}:
          Fail{5n}
        case Some{LL{+g2, +r2}}:
          guard(CSt, lines_eq(g1, g2), 6n, khunk_end(klines(ls, Done{KSt{r1, r2, fo, fn, 0n, 0n, ad, rm, False{}}}), ol, nl))

def kfirst(mo: Maybe<&2, Nat>, mn: Maybe<&2, Nat>, +ol: Nat, +nl: Nat, ls: List<&2, DLine>, +ra: List<&2, Line>, +rb: List<&2, Line>, +oc: Nat, +nc: Nat, +ad: Nat, +rm: Nat) -> Result<&2, &2, Nat, CSt>:
  match mo:
    case None{}:
      Fail{1n}
    case Some{+fo}:
      match mn:
        case None{}:
          Fail{2n}
        case Some{+fn}:
          guard(CSt, Bool.and(Bool.not(Nat.is_lt(fo, oc)), Bool.not(Nat.is_lt(fn, nc))), 3n, guard(CSt, Nat.is_eq(Nat.sub(fo, oc), Nat.sub(fn, nc)), 4n, kgap(split(Nat.sub(fo, oc), ra), split(Nat.sub(fn, nc), rb), fo, fn, ol, nl, ls, ad, rm)))

def khunk(st: Result<&2, &2, Nat, CSt>, h: Hunk) -> Result<&2, &2, Nat, CSt>:
  match st:
    case Fail{e}:
      Fail{e}
    case Done{CSt{+ra, +rb, +oc, +nc, +ad, +rm}}:
      match h:
        case Hunk{+os, +ol, +ns, +nl, ls}:
          kfirst(side_first(os, ol), side_first(ns, nl), ol, nl, ls, ra, rb, oc, nc, ad, rm)

def khunks(hs: List<&2, Hunk>, st: Result<&2, &2, Nat, CSt>) -> Result<&2, &2, Nat, CSt>:
  match hs:
    case Nil{}:
      st
    case Con{h, t}:
      khunks(t, khunk(st, h))

def kend(st: Result<&2, &2, Nat, CSt>, +added: Nat, +removed: Nat) -> Result<&2, &2, Nat, Unit>:
  match st:
    case Fail{e}:
      Fail{e}
    case Done{CSt{ra, rb, _, _, ad, rm}}:
      guard(Unit, lines_eq(ra, rb), 14n, guard(Unit, Bool.and(Nat.is_eq(ad, added), Nat.is_eq(rm, removed)), 15n, Done{Unit{}}))

# Law 3 checker: every hunk number points at a real line of `a` (old) or
# `b` (new) with the same bytes and ending, numbers run in sequence, headers
# follow git's convention and agree with their lines, hunks are ordered and
# each has a change, lines outside hunks are the same on both sides, and the
# stats count the changed lines.
def check_hunks(a: List<&2, Line>, b: List<&2, Line>, hs: List<&2, Hunk>, +added: Nat, +removed: Nat) -> Result<&2, &2, Nat, Unit>:
  kend(khunks(hs, Done{CSt{a, b, 0n, 0n, 0n, 0n}}), added, removed)

# ================================================================ reference diff (law 2 and witnesses)

type Pre3 is Data:
  Pre3{pre: List<&2, Line>, ra: List<&2, Line>, rb: List<&2, Line>}

def strip_pre.step(eq: Bool, +x: Line, +y: Line, +at: List<&2, Line>, +bt: List<&2, Line>, rec: Pre3) -> Pre3:
  match eq:
    case False{}:
      Pre3{[], x <> at, y <> bt}
    case True{}:
      match rec:
        case Pre3{p, r1, r2}:
          Pre3{x <> p, r1, r2}

# Common prefix, taken from `a`.
def strip_pre(a: List<&2, Line>, b: List<&2, Line>) -> Pre3:
  match a b:
    case Nil{} Nil{}:
      Pre3{[], [], []}
    case Nil{} Con{y, bt}:
      Pre3{[], [], y <> bt}
    case Con{x, at} Nil{}:
      Pre3{[], x <> at, []}
    case Con{+x, +at} Con{+y, +bt}:
      strip_pre.step(line_eq(x, y), x, y, at, bt, strip_pre(at, bt))

def mk_ctx(xs: List<&2, Line>, +o: Nat, +n: Nat) -> List<&2, DLine>:
  match xs:
    case Nil{}:
      []
    case Con{x, t}:
      DLine{Ctx{}, Some{1n+o}, Some{1n+n}, x} <> mk_ctx(t, 1n+o, 1n+n)

def mk_rem(xs: List<&2, Line>, +o: Nat) -> List<&2, DLine>:
  match xs:
    case Nil{}:
      []
    case Con{x, t}:
      DLine{Rem{}, Some{1n+o}, None{}, x} <> mk_rem(t, 1n+o)

def mk_add(ys: List<&2, Line>, +n: Nat) -> List<&2, DLine>:
  match ys:
    case Nil{}:
      []
    case Con{y, t}:
      DLine{Add{}, None{}, Some{1n+n}, y} <> mk_add(t, 1n+n)

# One hunk turning `P ++ X ++ S` into `P ++ Y ++ S`, with up to `ctx` lines
# of context taken from the end of `P` and the start of `S`.
def one_hunk(+p: List<&2, Line>, +x: List<&2, Line>, +y: List<&2, Line>, +s: List<&2, Line>, +ctx: Nat) -> Hunk:
  +p1 = rev(List.drop(&2, Line, rev(p), ctx))
  +p2 = rev(List.take(&2, Line, rev(p), ctx))
  +t2 = List.take(&2, Line, s, ctx)
  +n1 = List.length(&2, Line, p1)
  +np = Nat.add(List.length(&2, Line, p2), n1)
  +ls = List.append(&2, DLine, mk_ctx(p2, n1, n1), List.append(&2, DLine, mk_rem(x, np), List.append(&2, DLine, mk_add(y, np), mk_ctx(t2, Nat.add(List.length(&2, Line, x), np), Nat.add(List.length(&2, Line, y), np)))))
  Hunk{header_start(n1, count_old(ls)), count_old(ls), header_start(n1, count_new(ls)), count_new(ls), ls}

def one_diff(+note: Note, +p: List<&2, Line>, +x: List<&2, Line>, +y: List<&2, Line>, +s: List<&2, Line>, +ctx: Nat) -> Diff:
  Diff{note, List.length(&2, Line, y), List.length(&2, Line, x), [one_hunk(p, x, y, s, ctx)]}

def ref_diff.mid(sp: Pre3, +p: List<&2, Line>, +ctx: Nat) -> Diff:
  match sp:
    case Pre3{q, xr, yr}:
      one_diff(NoNote{}, p, rev(xr), rev(yr), rev(q), ctx)

def ref_diff.split(sp: Pre3, +ctx: Nat) -> Diff:
  match sp:
    case Pre3{+p, ra, rb}:
      ref_diff.mid(strip_pre(rev(ra), rev(rb)), p, ctx)

def ref_diff.budget(over: Bool, +a: List<&2, Line>, +b: List<&2, Line>, +ctx: Nat) -> Diff:
  match over:
    case True{}:
      one_diff(TooExpensive{}, [], a, b, [], ctx)
    case False{}:
      ref_diff.split(strip_pre(a, b), ctx)

def ref_diff.eq(same: Bool, +a: List<&2, Line>, +b: List<&2, Line>, +ctx: Nat, +max_work: Nat) -> Diff:
  match same:
    case True{}:
      Diff{NoNote{}, 0n, 0n, []}
    case False{}:
      ref_diff.budget(Nat.is_gt(Nat.add(List.length(&2, Line, a), List.length(&2, Line, b)), max_work), a, b, ctx)

# Reference diff: empty for equal texts (lib.rs `*old == *new`, before any
# budget), a whole-file replace when over budget (lib.rs TooExpensive),
# otherwise one hunk after the common prefix and suffix.
def ref_diff(+a: List<&2, Line>, +b: List<&2, Line>, +ctx: Nat, +max_work: Nat) -> Diff:
  ref_diff.eq(lines_eq(a, b), a, b, ctx, max_work)

def note_eq(a: Note, b: Note) -> Bool:
  match a b:
    case NoNote{} NoNote{}:
      True{}
    case TooExpensive{} TooExpensive{}:
      True{}
    case InputTooLarge{} InputTooLarge{}:
      True{}
    case _ _:
      False{}

def maybe_nat_eq(a: Maybe<&2, Nat>, b: Maybe<&2, Nat>) -> Bool:
  match a b:
    case None{} None{}:
      True{}
    case Some{x} Some{y}:
      Nat.is_eq(x, y)
    case _ _:
      False{}

def kind_eq(a: LKind, b: LKind) -> Bool:
  match a b:
    case Ctx{} Ctx{}:
      True{}
    case Add{} Add{}:
      True{}
    case Rem{} Rem{}:
      True{}
    case _ _:
      False{}

def dlines_eq(xs: List<&2, DLine>, ys: List<&2, DLine>) -> Bool:
  match xs ys:
    case Nil{} Nil{}:
      True{}
    case Con{DLine{k1, o1, n1, l1}, xt} Con{DLine{k2, o2, n2, l2}, yt}:
      Bool.and(kind_eq(k1, k2), Bool.and(maybe_nat_eq(o1, o2), Bool.and(maybe_nat_eq(n1, n2), Bool.and(line_eq(l1, l2), dlines_eq(xt, yt)))))
    case _ _:
      False{}

def hunks_eq(xs: List<&2, Hunk>, ys: List<&2, Hunk>) -> Bool:
  match xs ys:
    case Nil{} Nil{}:
      True{}
    case Con{Hunk{a1, b1, c1, d1, l1}, xt} Con{Hunk{a2, b2, c2, d2, l2}, yt}:
      Bool.and(Nat.is_eq(a1, a2), Bool.and(Nat.is_eq(b1, b2), Bool.and(Nat.is_eq(c1, c2), Bool.and(Nat.is_eq(d1, d2), Bool.and(dlines_eq(l1, l2), hunks_eq(xt, yt))))))
    case _ _:
      False{}

def diff_eq(a: Diff, b: Diff) -> Bool:
  match a b:
    case Diff{n1, a1, r1, h1} Diff{n2, a2, r2, h2}:
      Bool.and(note_eq(n1, n2), Bool.and(Nat.is_eq(a1, a2), Bool.and(Nat.is_eq(r1, r2), hunks_eq(h1, h2))))

# ================================================================ selections (law 7, R30)

# crates/diff/src/patch.rs Direction
type Dir is Data:
  Stage{}
  Unstage{}
  Discard{}

# crates/diff/src/patch.rs Pick (line numbers are positions in Hunk::lines)
type Pick is Data:
  PickFile{}
  PickHunk{hunk: Nat}
  PickLines{hunk: Nat, lines: List<&2, Nat>}

def reverts(d: Dir) -> Bool:
  match d:
    case Stage{}:
      False{}
    case Unstage{}:
      True{}
    case Discard{}:
      True{}

def changed_mask(ls: List<&2, DLine>) -> List<&2, Bool>:
  match ls:
    case Nil{}:
      []
    case Con{DLine{k, _, _, _}, t}:
      match k:
        case Ctx{}:
          False{} <> changed_mask(t)
        case Add{}:
          True{} <> changed_mask(t)
        case Rem{}:
          True{} <> changed_mask(t)

def none_mask(ls: List<&2, DLine>) -> List<&2, Bool>:
  match ls:
    case Nil{}:
      []
    case Con{_, t}:
      False{} <> none_mask(t)

def nat_in(xs: List<&2, Nat>, +n: Nat) -> Bool:
  match xs:
    case Nil{}:
      False{}
    case Con{x, t}:
      Bool.or(Nat.is_eq(x, n), nat_in(t, n))

def lines_mask(ls: List<&2, DLine>, +picked: List<&2, Nat>, +i: Nat) -> List<&2, Bool>:
  match ls:
    case Nil{}:
      []
    case Con{DLine{k, _, _, _}, t}:
      match k:
        case Ctx{}:
          False{} <> lines_mask(t, picked, 1n+i)
        case Add{}:
          nat_in(picked, i) <> lines_mask(t, picked, 1n+i)
        case Rem{}:
          nat_in(picked, i) <> lines_mask(t, picked, 1n+i)

def mask.at(this: Bool, p: Pick, ls: List<&2, DLine>) -> List<&2, Bool>:
  match this:
    case False{}:
      none_mask(ls)
    case True{}:
      match p:
        case PickFile{}:
          changed_mask(ls)
        case PickHunk{_}:
          changed_mask(ls)
        case PickLines{_, picked}:
          lines_mask(ls, picked, 0n)

def pick_hunk(p: Pick, +h: Nat) -> Bool:
  match p:
    case PickFile{}:
      True{}
    case PickHunk{x}:
      Nat.is_eq(x, h)
    case PickLines{x, _}:
      Nat.is_eq(x, h)

# crates/diff/src/patch.rs mask: selected positions per hunk.
def mask(hs: List<&2, Hunk>, +p: Pick, +h: Nat) -> List<&2, List<&2, Bool>>:
  match hs:
    case Nil{}:
      []
    case Con{Hunk{_, _, _, _, ls}, t}:
      mask.at(pick_hunk(p, h), p, ls) <> mask(t, p, 1n+h)

def any_true(xs: List<&2, Bool>) -> Bool:
  match xs:
    case Nil{}:
      False{}
    case Con{x, t}:
      Bool.or(x, any_true(t))

def any_mask(xs: List<&2, List<&2, Bool>>) -> Bool:
  match xs:
    case Nil{}:
      False{}
    case Con{x, t}:
      Bool.or(any_true(x), any_mask(t))

def count_true(xs: List<&2, List<&2, Bool>>) -> Nat:
  match xs:
    case Nil{}:
      0n
    case Con{x, +t}:
      Bool.pick(Nat, any_true(x), 1n+count_true(t), count_true(t))

# The spec table (docs/spec/diff-engine.md "Line staging") as a hunk that
# applies to the source side: the old side for Stage, the new side for
# Unstage and Discard. Unselected changes stay as they are on the source.
def sel_line(dir: Dir, k: LKind, on: Bool, ono: Maybe<&2, Nat>, nno: Maybe<&2, Nat>, +l: Line, rest: List<&2, DLine>) -> List<&2, DLine>:
  match dir k on:
    case Stage{} Ctx{} _:
      DLine{Ctx{}, ono, None{}, l} <> rest
    case Stage{} Rem{} True{}:
      DLine{Rem{}, ono, None{}, l} <> rest
    case Stage{} Rem{} False{}:
      DLine{Ctx{}, ono, None{}, l} <> rest
    case Stage{} Add{} True{}:
      DLine{Add{}, None{}, None{}, l} <> rest
    case Stage{} Add{} False{}:
      rest
    case Unstage{} Ctx{} _:
      DLine{Ctx{}, nno, None{}, l} <> rest
    case Unstage{} Add{} True{}:
      DLine{Rem{}, nno, None{}, l} <> rest
    case Unstage{} Add{} False{}:
      DLine{Ctx{}, nno, None{}, l} <> rest
    case Unstage{} Rem{} True{}:
      DLine{Add{}, None{}, None{}, l} <> rest
    case Unstage{} Rem{} False{}:
      rest
    case Discard{} Ctx{} _:
      DLine{Ctx{}, nno, None{}, l} <> rest
    case Discard{} Add{} True{}:
      DLine{Rem{}, nno, None{}, l} <> rest
    case Discard{} Add{} False{}:
      DLine{Ctx{}, nno, None{}, l} <> rest
    case Discard{} Rem{} True{}:
      DLine{Add{}, None{}, None{}, l} <> rest
    case Discard{} Rem{} False{}:
      rest

def sel_lines(+dir: Dir, ls: List<&2, DLine>, ms: List<&2, Bool>) -> List<&2, DLine>:
  match ls:
    case Nil{}:
      []
    case Con{DLine{k, ono, nno, l}, t}:
      match ms:
        case Nil{}:
          sel_line(dir, k, False{}, ono, nno, l, sel_lines(dir, t, []))
        case Con{m, mt}:
          sel_line(dir, k, m, ono, nno, l, sel_lines(dir, t, mt))

def sel_hunk(+dir: Dir, h: Hunk, ms: List<&2, Bool>) -> Hunk:
  match h:
    case Hunk{+os, +ol, +ns, +nl, ls}:
      +sl = sel_lines(dir, ls, ms)
      Bool.pick(Hunk, reverts(dir), Hunk{ns, nl, ns, count_new(sl), sl}, Hunk{os, ol, os, count_new(sl), sl})

def sel_hunks(+dir: Dir, hs: List<&2, Hunk>, ms: List<&2, List<&2, Bool>>) -> List<&2, Hunk>:
  match hs:
    case Nil{}:
      []
    case Con{h, t}:
      match ms:
        case Nil{}:
          sel_hunk(dir, h, []) <> sel_hunks(dir, t, [])
        case Con{m, mt}:
          sel_hunk(dir, h, m) <> sel_hunks(dir, t, mt)

# The source text with exactly the selected changes applied (law 7, R30).
def expected(+dir: Dir, src: List<&2, Line>, hs: List<&2, Hunk>, ms: List<&2, List<&2, Bool>>) -> Result<&2, &2, AErr, List<&2, Line>>:
  apply(sel_hunks(dir, hs, ms), src)

# ---------------------------------------------------------------- widen (R30)

def is_rem_no_eol(dl: DLine) -> Bool:
  match dl:
    case DLine{k, _, _, l}:
      match k:
        case Rem{}:
          is_no_eol(Line.eol(l))
        case Ctx{}:
          False{}
        case Add{}:
          False{}

def is_add(dl: DLine) -> Bool:
  match dl:
    case DLine{k, _, _, _}:
      match k:
        case Add{}:
          True{}
        case Ctx{}:
          False{}
        case Rem{}:
          False{}

def line_text(dl: DLine) -> Nat:
  match dl:
    case DLine{_, _, _, Line{t, _}}:
      t

def any_added_on(ls: List<&2, DLine>, ms: List<&2, Bool>) -> Bool:
  match ls ms:
    case Con{dl, t} Con{m, mt}:
      Bool.or(Bool.and(is_add(dl), m), any_added_on(t, mt))
    case _ _:
      False{}

# The first added line with the same text, selected; None without one.
def bcons(+b: Bool, m: Maybe<&2, List<&2, Bool>>) -> Maybe<&2, List<&2, Bool>>:
  match m:
    case None{}:
      None{}
    case Some{xs}:
      Some{b <> xs}

def twin(ls: List<&2, DLine>, ms: List<&2, Bool>, +text: Nat) -> Maybe<&2, List<&2, Bool>>:
  match ls ms:
    case Con{+dl, t} Con{+m, +mt}:
      Bool.pick(Maybe<&2, List<&2, Bool>>, Bool.and(is_add(dl), Nat.is_eq(line_text(dl), text)), Some{True{} <> mt}, bcons(m, twin(t, mt, text)))
    case _ _:
      None{}

def all_added(ls: List<&2, DLine>, ms: List<&2, Bool>) -> List<&2, Bool>:
  match ls ms:
    case Con{+dl, t} Con{m, mt}:
      Bool.or(is_add(dl), m) <> all_added(t, mt)
    case _ _:
      []

def widen.rule(+dir: Dir, +dl: DLine, +m: Bool, +t: List<&2, DLine>, +mt: List<&2, Bool>) -> Maybe<&2, List<&2, Bool>>:
  match dir:
    case Stage{}:
      Bool.pick(Maybe<&2, List<&2, Bool>>, Bool.and(Bool.not(m), any_added_on(t, mt)), bcons(True{}, twin(t, mt, line_text(dl))), Some{m <> mt})
    case Unstage{}:
      match m:
        case False{}:
          Some{m <> mt}
        case True{}:
          Some{True{} <> all_added(t, mt)}
    case Discard{}:
      Some{m <> mt}

# crates/diff/src/patch.rs widen for one hunk: at the first Removed line
# without a newline, Stage selects it and its same-text twin (or refuses
# without one), Unstage selects every added line after it. Discard never
# widens; whether it may refuse is judged by `expressible` instead.
def widen(+dir: Dir, ls: List<&2, DLine>, ms: List<&2, Bool>) -> Maybe<&2, List<&2, Bool>>:
  match ls ms:
    case Con{+dl, +t} Con{+m, +mt}:
      Bool.pick(Maybe<&2, List<&2, Bool>>, is_rem_no_eol(dl), widen.rule(dir, dl, m, t, mt), bcons(m, widen(dir, t, mt)))
    case _ _:
      Some{ms}

def mcons(a: Maybe<&2, List<&2, Bool>>, b: Maybe<&2, List<&2, List<&2, Bool>>>) -> Maybe<&2, List<&2, List<&2, Bool>>>:
  match a:
    case None{}:
      None{}
    case Some{x}:
      match b:
        case None{}:
          None{}
        case Some{xs}:
          Some{x <> xs}

def widen_all(+dir: Dir, hs: List<&2, Hunk>, ms: List<&2, List<&2, Bool>>) -> Maybe<&2, List<&2, List<&2, Bool>>>:
  match hs ms:
    case Con{Hunk{_, _, _, _, ls}, t} Con{m, mt}:
      mcons(widen(dir, ls, m), widen_all(dir, t, mt))
    case _ _:
      Some{ms}

# ================================================================ patches (law 7, R30)

type Sign is Data:
  SCtx{}
  SRem{}
  SAdd{}

type PLine is Data:
  PLine{sign: Sign, line: Line}

type PHunk is Data:
  PHunk{old_start: Nat, old_len: Nat, new_start: Nat, new_len: Nat, body: List<&2, PLine>}

# File header kinds written by build_patch (patch.rs:160-180).
type PHead is Data:
  HNormal{}
  HCreate{mode: Nat, hunks: Bool}
  HDelete{mode: Nat, hunks: Bool}

type Patch is Data:
  Patch{head: PHead, hunks: List<&2, PHunk>}

# Raw tokens from the Rust tokenizer, numbers as written.
type Tok is Data:
  TDiffGit{}
  TNewMode{mode: Nat}
  TDelMode{mode: Nat}
  TMinusA{}
  TMinusNull{}
  TPlusB{}
  TPlusNull{}
  THunk{os: Nat, ol: Nat, ns: Nat, nl: Nat}
  TBody{sign: Sign, text: Nat, eol: Eol}
  TMarker{}

def body_old(ls: List<&2, PLine>) -> Nat:
  match ls:
    case Nil{}:
      0n
    case Con{PLine{s, _}, t}:
      match s:
        case SAdd{}:
          body_old(t)
        case SCtx{}:
          1n+body_old(t)
        case SRem{}:
          1n+body_old(t)

def body_new(ls: List<&2, PLine>) -> Nat:
  match ls:
    case Nil{}:
      0n
    case Con{PLine{s, _}, t}:
      match s:
        case SRem{}:
          body_new(t)
        case SCtx{}:
          1n+body_new(t)
        case SAdd{}:
          1n+body_new(t)

def hunk_push(cur: Maybe<&2, PHunk>, +done: List<&2, PHunk>) -> List<&2, PHunk>:
  match cur:
    case None{}:
      done
    case Some{h}:
      List.append(&2, PHunk, done, [h])

def body_push(cur: Maybe<&2, PHunk>, +pl: PLine) -> Maybe<&2, PHunk>:
  match cur:
    case None{}:
      None{}
    case Some{PHunk{a, b, c, d, ls}}:
      Some{PHunk{a, b, c, d, List.append(&2, PLine, ls, [pl])}}

# Groups hunk tokens. A body line without newline must be followed by the
# marker and the marker by nothing else; anything unknown fails.
def group(toks: List<&2, Tok>, +cur: Maybe<&2, PHunk>, +done: List<&2, PHunk>, +marker: Bool) -> Maybe<&2, List<&2, PHunk>>:
  match toks:
    case Nil{}:
      match marker:
        case True{}:
          None{}
        case False{}:
          Some{hunk_push(cur, done)}
    case Con{tk, t}:
      match tk:
        case THunk{os, ol, ns, nl}:
          match marker:
            case True{}:
              None{}
            case False{}:
              group(t, Some{PHunk{os, ol, ns, nl, []}}, hunk_push(cur, done), False{})
        case TBody{s, x, +e}:
          match cur:
            case None{}:
              None{}
            case Some{+h}:
              match marker:
                case True{}:
                  None{}
                case False{}:
                  group(t, body_push(Some{h}, PLine{s, Line{x, e}}), done, is_no_eol(e))
        case TMarker{}:
          match marker:
            case True{}:
              group(t, cur, done, False{})
            case False{}:
              None{}
        case _:
          None{}

def nonempty(-A: Data, xs: List<&2, A>) -> Bool:
  match xs:
    case Nil{}:
      False{}
    case Con{_, _}:
      True{}

def with_hunks(m: Maybe<&2, List<&2, PHunk>>, +head: PHead, +need: Bool) -> Maybe<&2, Patch>:
  match m:
    case None{}:
      None{}
    case Some{+hs}:
      Bool.pick(Maybe<&2, Patch>, Bool.and(need, Bool.not(nonempty(PHunk, hs))), None{}, Some{Patch{head, hs}})

# Strict patch reader: `diff --git`, then one of the three header forms,
# then hunks. Tokens after a header-only patch fail.
def parse_patch(toks: List<&2, Tok>) -> Maybe<&2, Patch>:
  match toks:
    case Con{TDiffGit{}, rest}:
      match rest:
        case Con{TNewMode{m}, r2}:
          match r2:
            case Nil{}:
              Some{Patch{HCreate{m, False{}}, []}}
            case Con{TMinusNull{}, Con{TPlusB{}, hs}}:
              with_hunks(group(hs, None{}, [], False{}), HCreate{m, True{}}, True{})
            case _:
              None{}
        case Con{TDelMode{m}, r2}:
          match r2:
            case Nil{}:
              Some{Patch{HDelete{m, False{}}, []}}
            case Con{TMinusA{}, Con{TPlusNull{}, hs}}:
              with_hunks(group(hs, None{}, [], False{}), HDelete{m, True{}}, True{})
            case _:
              None{}
        case Con{TMinusA{}, Con{TPlusB{}, hs}}:
          with_hunks(group(hs, None{}, [], False{}), HNormal{}, True{})
        case _:
          None{}
    case _:
      None{}

def bool_eq(a: Bool, b: Bool) -> Bool:
  match a b:
    case True{} True{}:
      True{}
    case False{} False{}:
      True{}
    case _ _:
      False{}

def head_eq(a: PHead, b: PHead) -> Bool:
  match a b:
    case HNormal{} HNormal{}:
      True{}
    case HCreate{m1, e1} HCreate{m2, e2}:
      Bool.and(Nat.is_eq(m1, m2), bool_eq(e1, e2))
    case HDelete{m1, e1} HDelete{m2, e2}:
      Bool.and(Nat.is_eq(m1, m2), bool_eq(e1, e2))
    case _ _:
      False{}

# crates/diff/src/patch.rs:153-181: which header the patch must carry.
def ref_head(+src_exists: Bool, +res_exists: Bool, +res_empty: Bool, +whole_file_only: Bool, +emitted: Bool, +mode: Nat) -> PHead:
  match src_exists:
    case False{}:
      HCreate{mode, emitted}
    case True{}:
      Bool.pick(PHead, Bool.or(Bool.and(Bool.not(res_exists), res_empty), whole_file_only), HDelete{mode, emitted}, HNormal{})

def number(ls: List<&2, PLine>, +o: Nat, +n: Nat) -> List<&2, DLine>:
  match ls:
    case Nil{}:
      []
    case Con{PLine{s, l}, t}:
      match s:
        case SCtx{}:
          DLine{Ctx{}, Some{1n+o}, Some{1n+n}, l} <> number(t, 1n+o, 1n+n)
        case SRem{}:
          DLine{Rem{}, Some{1n+o}, None{}, l} <> number(t, 1n+o, n)
        case SAdd{}:
          DLine{Add{}, None{}, Some{1n+n}, l} <> number(t, o, 1n+n)

# Patch header failure codes: 21 old start, 22 new start, 23 old_len is not
# the counted body, 24 new_len is not the counted body, 25 new start does
# not match the lines produced before the hunk.
type PSt is Data:
  PSt{hs: List<&2, Hunk>, so: Nat, sn: Nat}

def phunk_first(mo: Maybe<&2, Nat>, mn: Maybe<&2, Nat>, +os: Nat, +ol: Nat, +ns: Nat, +nl: Nat, +body: List<&2, PLine>, +acc: List<&2, Hunk>, +so: Nat, +sn: Nat) -> Result<&2, &2, Nat, PSt>:
  match mo:
    case None{}:
      Fail{21n}
    case Some{+fo}:
      match mn:
        case None{}:
          Fail{22n}
        case Some{+fn}:
          guard(PSt, Nat.is_eq(ol, body_old(body)), 23n, guard(PSt, Nat.is_eq(nl, body_new(body)), 24n, guard(PSt, Nat.is_eq(Nat.add(fn, so), Nat.add(fo, sn)), 25n, Done{PSt{List.append(&2, Hunk, acc, [Hunk{os, ol, ns, nl, number(body, fo, fn)}]), Nat.add(ol, so), Nat.add(nl, sn)}})))

def phunk(st: Result<&2, &2, Nat, PSt>, ph: PHunk) -> Result<&2, &2, Nat, PSt>:
  match st:
    case Fail{e}:
      Fail{e}
    case Done{PSt{+acc, +so, +sn}}:
      match ph:
        case PHunk{+os, +ol, +ns, +nl, +body}:
          phunk_first(side_first(os, ol), side_first(ns, nl), os, ol, ns, nl, body, acc, so, sn)

def phunks(ps: List<&2, PHunk>, st: Result<&2, &2, Nat, PSt>) -> Result<&2, &2, Nat, PSt>:
  match ps:
    case Nil{}:
      st
    case Con{p, t}:
      phunks(t, phunk(st, p))

# Patch hunks as diff hunks: header counts must equal the counted body,
# each new start must equal the lines produced before it, and every body
# line gets its source line number from the header.
def to_hunks.end(r: Result<&2, &2, Nat, PSt>) -> Result<&2, &2, Nat, List<&2, Hunk>>:
  match r:
    case Fail{e}:
      Fail{e}
    case Done{PSt{hs, _, _}}:
      Done{hs}

def to_hunks(ps: List<&2, PHunk>) -> Result<&2, &2, Nat, List<&2, Hunk>>:
  to_hunks.end(phunks(ps, Done{PSt{[], 0n, 0n}}))

def apply_patch.res(r: Result<&2, &2, AErr, List<&2, Line>>) -> Result<&2, &2, Nat, List<&2, Line>>:
  match r:
    case Fail{_}:
      Fail{26n}
    case Done{out}:
      Done{out}

def apply_patch.go(r: Result<&2, &2, Nat, List<&2, Hunk>>, +src: List<&2, Line>) -> Result<&2, &2, Nat, List<&2, Line>>:
  match r:
    case Fail{e}:
      Fail{e}
    case Done{hs}:
      apply_patch.res(apply(hs, src))

# Applies patch hunks strictly to the source (code 26: a line does not
# match or a hunk is out of place).
def apply_patch(ps: List<&2, PHunk>, +src: List<&2, Line>) -> Result<&2, &2, Nat, List<&2, Line>>:
  apply_patch.go(to_hunks(ps), src)
