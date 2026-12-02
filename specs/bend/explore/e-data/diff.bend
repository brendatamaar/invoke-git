# Reference for area E (F1): diff engine, hunk building, apply, and staging patch builder.
#
# covers: crates/diff/src/model.rs (Eol, Whitespace, LineKind, DiffOptions,
#           DiffNote, DiffLine, Hunk, TextDiff),
#         crates/diff/src/lines.rs (key, intern),
#         crates/diff/src/hunks.rs (Buffers::line, Buffers::is_blank_change,
#           build_hunks),
#         crates/diff/src/lib.rs (diff_text, run budget check and TooExpensive
#           whole-file fallback),
#         crates/diff/src/apply.rs (TextDiff::apply),
#         crates/diff/src/patch.rs (Direction, widen, rewrite, build_patch
#           hunk recount and header_start)
# sync: unconfirmed
#
# Abstractions:
# - Each line is `Line{text: Nat, ws: Nat, eol: Eol}`: `text` is the
#   whitespace-stripped content id (`0n` denotes a blank line), `ws` is a
#   whitespace-variation tag, and `eol` is `Lf | CrLf | NoEol`.
# - `Whitespace::Exact` compares `(text, ws, eol)`; `Whitespace::IgnoreChange`
#   and `Whitespace::IgnoreAll` compare `text` only (matching `lines.rs:54`
#   `line.trim_end()`, which strips `\n` and `\r\n`).
# - Inside budget, `diff_text` models common-prefix and common-suffix stripping
#   followed by a single middle change region (sufficient for equal-text Law 2,
#   single-hunk Law 1/3, whitespace/EOF interactions, and `ignore_blank_lines`);
#   Myers middle-snake and Histogram anchor recursion are abstracted.
# - Unified patch lines are structured `OutLine{sign, line}` rather than flat
#   formatted strings; `\ No newline at end of file` corresponds to `NoEol`.
import Base

# ---------------------------------------------------------------- model types

# crates/diff/src/model.rs Eol
type Eol is Data:
  Lf{}
  CrLf{}
  NoEol{}

# crates/diff/src/model.rs Whitespace
type Whitespace is Data:
  Exact{}
  IgnoreChange{}
  IgnoreAll{}

# crates/diff/src/model.rs LineKind
type LineKind is Data:
  Context{}
  Added{}
  Removed{}

# crates/diff/src/model.rs DiffNote
type DiffNote is Data:
  TooExpensive{}

# A single text line (content id, whitespace tag, line ending).
# `text == 0n` represents a blank line (`line.trim().is_empty()`).
type Line is Data:
  Line{text: Nat, ws: Nat, eol: Eol}

# crates/diff/src/model.rs DiffLine
type DiffLine is Data:
  DiffLine{kind: LineKind, old_no: Maybe<&2, Nat>, new_no: Maybe<&2, Nat>, line: Line}

# crates/diff/src/model.rs Hunk
type Hunk is Data:
  Hunk{
    old_start: Nat,
    old_len: Nat,
    new_start: Nat,
    new_len: Nat,
    lines: List<&2, DiffLine>
  }

# crates/diff/src/model.rs DiffOptions (subset relevant to pure data laws)
type DiffOptions is Data:
  DiffOptions{
    whitespace: Whitespace,
    ignore_blank_lines: Bool,
    context: Nat,
    max_work: Nat
  }

# crates/diff/src/model.rs TextDiff
type TextDiff is Data:
  TextDiff{
    old: List<&2, Line>,
    new: List<&2, Line>,
    hunks: List<&2, Hunk>,
    note: Maybe<&2, DiffNote>
  }

# crates/diff/src/apply.rs ApplyError
type ApplyError is Data:
  OutOfOrder{}
  Mismatch{}
  BadHeader{}

# crates/diff/src/patch.rs Direction
type Direction is Data:
  Stage{}
  Unstage{}
  Discard{}

# Unified patch line prefix (`' '`, `'+'`, `'-'`), `patch.rs:265-269`.
type Sign is Data:
  Ctx{}
  Add{}
  Rem{}

# crates/diff/src/patch.rs Out
type OutLine is Data:
  OutLine{sign: Sign, line: Line}

# Structured unified patch hunk emitted by `build_patch` (`patch.rs:110-146`).
type PatchHunk is Data:
  PatchHunk{
    old_start: Nat,
    old_len: Nat,
    new_start: Nat,
    new_len: Nat,
    lines: List<&2, OutLine>
  }

# ---------------------------------------------------------------- equality helpers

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

def line_text_eq(a: Line, b: Line) -> Bool:
  match a b:
    case Line{t1, w1, _} Line{t2, w2, _}:
      Bool.and(Nat.is_eq(t1, t2), Nat.is_eq(w1, w2))

def line_eq(a: Line, b: Line) -> Bool:
  match a b:
    case Line{t1, w1, e1} Line{t2, w2, e2}:
      Bool.and(Nat.is_eq(t1, t2), Bool.and(Nat.is_eq(w1, w2), eol_eq(e1, e2)))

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
    case Line{_, _, e}:
      e

def Line.is_blank(l: Line) -> Bool:
  match l:
    case Line{t, _, _}:
      Nat.is_eq(t, 0n)

def is_no_eol(e: Eol) -> Bool:
  match e:
    case Lf{}:
      False{}
    case CrLf{}:
      False{}
    case NoEol{}:
      True{}

# crates/diff/src/lines.rs key (Exact vs IgnoreChange / IgnoreAll)
def key_eq(ws: Whitespace, a: Line, b: Line) -> Bool:
  match ws:
    case Exact{}:
      line_eq(a, b)
    case IgnoreChange{}:
      match a b:
        case Line{t1, _, _} Line{t2, _, _}:
          Nat.is_eq(t1, t2)
    case IgnoreAll{}:
      match a b:
        case Line{t1, _, _} Line{t2, _, _}:
          Nat.is_eq(t1, t2)

def all_blank(xs: List<&2, Line>) -> Bool:
  match xs:
    case Nil{}:
      True{}
    case Con{h, t}:
      Bool.and(Line.is_blank(h), all_blank(t))

def line_get(xs: List<&2, Line>, idx: Nat) -> Maybe<&2, Line>:
  match xs idx:
    case Nil{} _:
      None{}
    case Con{h, _} 0n:
      Some{h}
    case Con{_, t} 1n+p:
      line_get(t, p)

# ---------------------------------------------------------------- diff_text & build_hunks

# crates/diff/src/myers.rs common_prefix
def common_prefix.step(eq: Bool, rec: Nat) -> Nat:
  match eq:
    case True{}:
      1n+rec
    case False{}:
      0n

def common_prefix(+ws: Whitespace, a: List<&2, Line>, b: List<&2, Line>) -> Nat:
  match a b:
    case Nil{} _:
      0n
    case Con{_, _} Nil{}:
      0n
    case Con{ah, at} Con{bh, bt}:
      common_prefix.step(key_eq(ws, ah, bh), common_prefix(ws, at, bt))

# crates/diff/src/myers.rs common_suffix
def common_suffix(+ws: Whitespace, a: List<&2, Line>, b: List<&2, Line>) -> Nat:
  common_prefix(ws, List.reverse(&2, Line, a), List.reverse(&2, Line, b))

# crates/diff/src/hunks.rs Buffers::line (Context pulls text+eol from `new`!)
def mk_ctx_lines(
  old_s: List<&2, Line>,
  new_s: List<&2, Line>,
  +oi: Nat,
  +ni: Nat
) -> List<&2, DiffLine>:
  match old_s new_s:
    case Nil{} _:
      []
    case Con{_, _} Nil{}:
      []
    case Con{_, ot} Con{nh, nt}:
      DiffLine{Context{}, Some{1n+oi}, Some{1n+ni}, nh} <> mk_ctx_lines(ot, nt, 1n+oi, 1n+ni)

def mk_rem_lines(old_s: List<&2, Line>, +oi: Nat) -> List<&2, DiffLine>:
  match old_s:
    case Nil{}:
      []
    case Con{h, t}:
      DiffLine{Removed{}, Some{1n+oi}, None{}, h} <> mk_rem_lines(t, 1n+oi)

def mk_add_lines(new_s: List<&2, Line>, +ni: Nat) -> List<&2, DiffLine>:
  match new_s:
    case Nil{}:
      []
    case Con{h, t}:
      DiffLine{Added{}, None{}, Some{1n+ni}, h} <> mk_add_lines(t, 1n+ni)

# crates/diff/src/patch.rs header_start and hunks.rs:135-145
def header_start(+before: Nat, len: Nat) -> Nat:
  match len:
    case 0n:
      before
    case 1n+_:
      1n+before

# Build one hunk from a single change region `(a0..a1, b0..b1)` with `context`.
# crates/diff/src/hunks.rs build_hunks
def build_single_hunk.emit(
  drop: Bool,
  +old: List<&2, Line>,
  +new: List<&2, Line>,
  +a0: Nat,
  +a1: Nat,
  +b0: Nat,
  +b1: Nat,
  +context: Nat,
  rem_slice: List<&2, Line>,
  add_slice: List<&2, Line>
) -> List<&2, Hunk>:
  match drop:
    case True{}:
      []
    case False{}:
      +old_total = List.length(&2, Line, old)
      +lead = Nat.min(context, a0)
      +trail = Nat.min(context, Nat.sub(old_total, a1))
      +oi0 = Nat.sub(a0, lead)
      +ni0 = Nat.sub(b0, lead)
      +lead_old = List.take(&2, Line, List.drop(&2, Line, old, oi0), lead)
      +lead_new = List.take(&2, Line, List.drop(&2, Line, new, ni0), lead)
      +trail_old = List.take(&2, Line, List.drop(&2, Line, old, a1), trail)
      +trail_new = List.take(&2, Line, List.drop(&2, Line, new, b1), trail)
      +lead_lines = mk_ctx_lines(lead_old, lead_new, oi0, ni0)
      +rem_lines = mk_rem_lines(rem_slice, a0)
      +add_lines = mk_add_lines(add_slice, b0)
      +trail_lines = mk_ctx_lines(trail_old, trail_new, a1, b1)
      +body = List.append(&2, DiffLine, lead_lines, List.append(&2, DiffLine, rem_lines, List.append(&2, DiffLine, add_lines, trail_lines)))
      +olen = Nat.add(lead, Nat.add(Nat.sub(a1, a0), trail))
      +nlen = Nat.add(lead, Nat.add(Nat.sub(b1, b0), trail))
      [Hunk{header_start(oi0, olen), olen, header_start(ni0, nlen), nlen, body}]

def build_single_hunk(
  +old: List<&2, Line>,
  +new: List<&2, Line>,
  +a0: Nat,
  +a1: Nat,
  +b0: Nat,
  +b1: Nat,
  +context: Nat,
  +ignore_blank: Bool
) -> List<&2, Hunk>:
  +rem_slice = List.take(&2, Line, List.drop(&2, Line, old, a0), Nat.sub(a1, a0))
  +add_slice = List.take(&2, Line, List.drop(&2, Line, new, b0), Nat.sub(b1, b0))
  +drop_blank = Bool.and(ignore_blank, Bool.and(all_blank(rem_slice), all_blank(add_slice)))
  build_single_hunk.emit(drop_blank, old, new, a0, a1, b0, b1, context, rem_slice, add_slice)

def diff_text.after_prefix(
  no_diff: Bool,
  +old: List<&2, Line>,
  +new: List<&2, Line>,
  +a0: Nat,
  +a1: Nat,
  +b0: Nat,
  +b1: Nat,
  +context: Nat,
  +ignore_blank: Bool
) -> TextDiff:
  match no_diff:
    case True{}:
      TextDiff{old, new, [], None{}}
    case False{}:
      TextDiff{old, new, build_single_hunk(old, new, a0, a1, b0, b1, context, ignore_blank), None{}}

def diff_text.too_expensive(
  both_empty: Bool,
  +old: List<&2, Line>,
  +new: List<&2, Line>,
  +n: Nat,
  +m: Nat,
  +context: Nat,
  +ignore_blank: Bool
) -> TextDiff:
  match both_empty:
    case True{}:
      TextDiff{old, new, [], Some{TooExpensive{}}}
    case False{}:
      TextDiff{old, new, build_single_hunk(old, new, 0n, n, 0n, m, context, ignore_blank), Some{TooExpensive{}}}

def diff_text.budget(
  over: Bool,
  +old: List<&2, Line>,
  +new: List<&2, Line>,
  +n: Nat,
  +m: Nat,
  +ws: Whitespace,
  +context: Nat,
  +ignore_blank: Bool
) -> TextDiff:
  match over:
    case True{}:
      diff_text.too_expensive(Nat.is_eq(Nat.add(n, m), 0n), old, new, n, m, context, ignore_blank)
    case False{}:
      +pre = common_prefix(ws, old, new)
      +old_mid = List.drop(&2, Line, old, pre)
      +new_mid = List.drop(&2, Line, new, pre)
      +suf = common_suffix(ws, old_mid, new_mid)
      +a1 = Nat.sub(n, suf)
      +b1 = Nat.sub(m, suf)
      +no_diff = Bool.and(Nat.is_eq(pre, a1), Nat.is_eq(pre, b1))
      diff_text.after_prefix(no_diff, old, new, pre, a1, pre, b1, context, ignore_blank)

# crates/diff/src/lib.rs diff_text + run (budget checked at lib.rs:110 before prefix/suffix)
def diff_text(+old: List<&2, Line>, +new: List<&2, Line>, opts: DiffOptions) -> TextDiff:
  match opts:
    case DiffOptions{ws, ig, ctx, max_w}:
      +n = List.length(&2, Line, old)
      +m = List.length(&2, Line, new)
      diff_text.budget(Nat.is_gt(Nat.add(n, m), max_w), old, new, n, m, ws, ctx, ig)

def TextDiff.hunks(d: TextDiff) -> List<&2, Hunk>:
  match d:
    case TextDiff{_, _, hs, _}:
      hs

# ---------------------------------------------------------------- TextDiff::apply

# crates/diff/src/apply.rs:42-69 (checks Removed against `a`, copies Context without checking!)
type ApplyStep is Data:
  ApplyStep{out: List<&2, Line>, cursor: Nat, consumed: Nat}

def apply_one.rem_check(
  ok: Bool,
  acc: List<&2, Line>,
  +cursor: Nat,
  +consumed: Nat
) -> Result<&2, &2, ApplyError, ApplyStep>:
  match ok:
    case True{}:
      Done{ApplyStep{acc, 1n+cursor, 1n+consumed}}
    case False{}:
      Fail{Mismatch{}}

def apply_one.fetch(
  got: Maybe<&2, Line>,
  kind: LineKind,
  +l: Line,
  acc: List<&2, Line>,
  +cursor: Nat,
  +consumed: Nat
) -> Result<&2, &2, ApplyError, ApplyStep>:
  match got:
    case None{}:
      Fail{Mismatch{}}
    case Some{+actual}:
      match kind:
        case Removed{}:
          apply_one.rem_check(line_eq(actual, l), acc, cursor, consumed)
        case Context{}:
          # Faithful to crates/diff/src/apply.rs:62-64: pushes `actual` without checking `line_eq`!
          Done{ApplyStep{List.append(&2, Line, acc, [actual]), 1n+cursor, 1n+consumed}}
        case Added{}:
          Done{ApplyStep{List.append(&2, Line, acc, [l]), cursor, consumed}}

def apply_one.old_check(
  ok: Bool,
  kind: LineKind,
  +l: Line,
  acc: List<&2, Line>,
  +cursor: Nat,
  +consumed: Nat,
  +a: List<&2, Line>
) -> Result<&2, &2, ApplyError, ApplyStep>:
  match ok:
    case False{}:
      Fail{Mismatch{}}
    case True{}:
      apply_one.fetch(line_get(a, cursor), kind, l, acc, cursor, consumed)

def apply_one_line(
  dl: DiffLine,
  +a: List<&2, Line>,
  +total: Nat,
  acc: List<&2, Line>,
  +cursor: Nat,
  +consumed: Nat
) -> Result<&2, &2, ApplyError, ApplyStep>:
  match dl:
    case DiffLine{kind, old_no, _, +l}:
      match kind:
        case Added{}:
          Done{ApplyStep{List.append(&2, Line, acc, [l]), cursor, consumed}}
        case Context{}:
          match old_no:
            case None{}:
              Fail{BadHeader{}}
            case Some{+ono}:
              apply_one.old_check(Bool.and(Nat.is_eq(ono, 1n+cursor), Nat.is_lt(cursor, total)), Context{}, l, acc, cursor, consumed, a)
        case Removed{}:
          match old_no:
            case None{}:
              Fail{BadHeader{}}
            case Some{+ono}:
              apply_one.old_check(Bool.and(Nat.is_eq(ono, 1n+cursor), Nat.is_lt(cursor, total)), Removed{}, l, acc, cursor, consumed, a)

def apply_lines.bind(
  st: Result<&2, &2, ApplyError, ApplyStep>,
  dl: DiffLine,
  +a: List<&2, Line>,
  +total: Nat
) -> Result<&2, &2, ApplyError, ApplyStep>:
  match st:
    case Fail{e}:
      Fail{e}
    case Done{ApplyStep{acc, cursor, consumed}}:
      apply_one_line(dl, a, total, acc, cursor, consumed)

def apply_lines(
  ls: List<&2, DiffLine>,
  +a: List<&2, Line>,
  +total: Nat,
  st: Result<&2, &2, ApplyError, ApplyStep>
) -> Result<&2, &2, ApplyError, ApplyStep>:
  match ls:
    case Nil{}:
      st
    case Con{dl, rest}:
      apply_lines(rest, a, total, apply_lines.bind(st, dl, a, total))

type HunkAcc is Data:
  HunkAcc{out: List<&2, Line>, cursor: Nat}

def apply_one_hunk.header(
  ok: Bool,
  out2: List<&2, Line>,
  cur2: Nat
) -> Result<&2, &2, ApplyError, HunkAcc>:
  match ok:
    case False{}:
      Fail{BadHeader{}}
    case True{}:
      Done{HunkAcc{out2, cur2}}

def apply_one_hunk.after(
  res: Result<&2, &2, ApplyError, ApplyStep>,
  +olen: Nat
) -> Result<&2, &2, ApplyError, HunkAcc>:
  match res:
    case Fail{e}:
      Fail{e}
    case Done{ApplyStep{out2, cur2, cons}}:
      apply_one_hunk.header(Nat.is_eq(cons, olen), out2, cur2)

def apply_one_hunk.order(
  bad: Bool,
  +first: Nat,
  +olen: Nat,
  ls: List<&2, DiffLine>,
  +a: List<&2, Line>,
  +total: Nat,
  acc: List<&2, Line>,
  +cursor: Nat
) -> Result<&2, &2, ApplyError, HunkAcc>:
  match bad:
    case True{}:
      Fail{OutOfOrder{}}
    case False{}:
      +copied = List.take(&2, Line, List.drop(&2, Line, a, cursor), Nat.sub(first, cursor))
      +acc2 = List.append(&2, Line, acc, copied)
      apply_one_hunk.after(apply_lines(ls, a, total, Done{ApplyStep{acc2, first, 0n}}), olen)

def apply_one_hunk(
  h: Hunk,
  +a: List<&2, Line>,
  +total: Nat,
  acc: List<&2, Line>,
  +cursor: Nat
) -> Result<&2, &2, ApplyError, HunkAcc>:
  match h:
    case Hunk{+os, +ol, _, _, ls}:
      +first = Bool.pick(Nat, Nat.is_eq(ol, 0n), os, Nat.sub(os, 1n))
      +bad = Bool.or(Nat.is_lt(first, cursor), Nat.is_gt(first, total))
      apply_one_hunk.order(bad, first, ol, ls, a, total, acc, cursor)

def apply_hunks.bind(
  st: Result<&2, &2, ApplyError, HunkAcc>,
  h: Hunk,
  +a: List<&2, Line>,
  +total: Nat
) -> Result<&2, &2, ApplyError, HunkAcc>:
  match st:
    case Fail{e}:
      Fail{e}
    case Done{HunkAcc{acc, cursor}}:
      apply_one_hunk(h, a, total, acc, cursor)

def apply_hunks.go(
  hs: List<&2, Hunk>,
  +a: List<&2, Line>,
  +total: Nat,
  st: Result<&2, &2, ApplyError, HunkAcc>
) -> Result<&2, &2, ApplyError, HunkAcc>:
  match hs:
    case Nil{}:
      st
    case Con{h, rest}:
      apply_hunks.go(rest, a, total, apply_hunks.bind(st, h, a, total))

def apply_hunks.finish(
  st: Result<&2, &2, ApplyError, HunkAcc>,
  +a: List<&2, Line>
) -> Result<&2, &2, ApplyError, List<&2, Line>>:
  match st:
    case Fail{e}:
      Fail{e}
    case Done{HunkAcc{acc, cursor}}:
      Done{List.append(&2, Line, acc, List.drop(&2, Line, a, cursor))}

# crates/diff/src/apply.rs TextDiff::apply
def apply_diff(d: TextDiff, +a: List<&2, Line>) -> Result<&2, &2, ApplyError, List<&2, Line>>:
  match d:
    case TextDiff{_, _, hs, _}:
      apply_hunks.finish(apply_hunks.go(hs, a, List.length(&2, Line, a), Done{HunkAcc{[], 0n}}), a)

# ---------------------------------------------------------------- Law 3 checker (Context matches both sides)

def ctx_match_one(m: Maybe<&2, Line>, +l: Line) -> Bool:
  match m:
    case None{}:
      False{}
    case Some{actual}:
      line_eq(actual, l)

def ctx_lines_match_both(
  ls: List<&2, DiffLine>,
  +old: List<&2, Line>,
  +new: List<&2, Line>
) -> Bool:
  match ls:
    case Nil{}:
      True{}
    case Con{DiffLine{kind, old_no, new_no, +l}, rest}:
      match kind:
        case Context{}:
          match old_no new_no:
            case Some{ono} Some{nno}:
              +om = line_get(old, Nat.sub(ono, 1n))
              +nm = line_get(new, Nat.sub(nno, 1n))
              +ok_o = ctx_match_one(om, l)
              +ok_n = ctx_match_one(nm, l)
              Bool.and(ok_o, Bool.and(ok_n, ctx_lines_match_both(rest, old, new)))
            case _ _:
              False{}
        case Added{}:
          ctx_lines_match_both(rest, old, new)
        case Removed{}:
          ctx_lines_match_both(rest, old, new)

def hunks_ctx_match_both(hs: List<&2, Hunk>, +old: List<&2, Line>, +new: List<&2, Line>) -> Bool:
  match hs:
    case Nil{}:
      True{}
    case Con{Hunk{_, _, _, _, ls}, rest}:
      Bool.and(ctx_lines_match_both(ls, old, new), hunks_ctx_match_both(rest, old, new))

# ---------------------------------------------------------------- patch builder (patch.rs)

# crates/diff/src/patch.rs Direction::reverts
def reverts(dir: Direction) -> Bool:
  match dir:
    case Stage{}:
      False{}
    case Unstage{}:
      True{}
    case Discard{}:
      True{}

# One hunk line paired with its selection bit.
type SelLine is Data:
  SelLine{kind: LineKind, line: Line, on: Bool}

def is_rem_no_eol(sl: SelLine) -> Bool:
  match sl:
    case SelLine{kind, l, _}:
      match kind:
        case Removed{}:
          is_no_eol(Line.eol(l))
        case Added{}:
          False{}
        case Context{}:
          False{}

def any_added_selected(xs: List<&2, SelLine>) -> Bool:
  match xs:
    case Nil{}:
      False{}
    case Con{SelLine{kind, _, on}, rest}:
      match kind:
        case Added{}:
          Bool.or(on, any_added_selected(rest))
        case Removed{}:
          any_added_selected(rest)
        case Context{}:
          any_added_selected(rest)

# Select the first `Added` line after `at` whose text matches `target` (`patch.rs:249-252`).
def select_first_twin.step(
  hit: Bool,
  +l: Line,
  on: Bool,
  rest: List<&2, SelLine>,
  rec: List<&2, SelLine>
) -> List<&2, SelLine>:
  match hit:
    case True{}:
      SelLine{Added{}, l, True{}} <> rest
    case False{}:
      SelLine{Added{}, l, on} <> rec

def select_first_twin(+target: Line, xs: List<&2, SelLine>) -> List<&2, SelLine>:
  match xs:
    case Nil{}:
      []
    case Con{SelLine{kind, +l, on}, +rest}:
      match kind:
        case Added{}:
          select_first_twin.step(line_text_eq(l, target), l, on, rest, select_first_twin(target, rest))
        case Removed{}:
          SelLine{Removed{}, l, on} <> select_first_twin(target, rest)
        case Context{}:
          SelLine{Context{}, l, on} <> select_first_twin(target, rest)

# Select every `Added` line after `at` (`patch.rs:257-259`).
def select_all_added(xs: List<&2, SelLine>) -> List<&2, SelLine>:
  match xs:
    case Nil{}:
      []
    case Con{SelLine{kind, l, on}, rest}:
      match kind:
        case Added{}:
          SelLine{Added{}, l, True{}} <> select_all_added(rest)
        case Removed{}:
          SelLine{Removed{}, l, on} <> select_all_added(rest)
        case Context{}:
          SelLine{Context{}, l, on} <> select_all_added(rest)

# crates/diff/src/patch.rs widen
def widen.stage_hit(
  trigger: Bool,
  +l: Line,
  on: Bool,
  +rest: List<&2, SelLine>
) -> List<&2, SelLine>:
  match trigger:
    case True{}:
      SelLine{Removed{}, l, True{}} <> select_first_twin(l, rest)
    case False{}:
      SelLine{Removed{}, l, on} <> rest

def widen.unstage_hit(
  on: Bool,
  l: Line,
  rest: List<&2, SelLine>
) -> List<&2, SelLine>:
  match on:
    case True{}:
      SelLine{Removed{}, l, True{}} <> select_all_added(rest)
    case False{}:
      SelLine{Removed{}, l, False{}} <> rest

def widen.at(
  hit: Bool,
  dir: Direction,
  kind: LineKind,
  +l: Line,
  +on: Bool,
  +rest: List<&2, SelLine>,
  rec: List<&2, SelLine>
) -> List<&2, SelLine>:
  match hit:
    case False{}:
      SelLine{kind, l, on} <> rec
    case True{}:
      match dir:
        case Stage{}:
          widen.stage_hit(Bool.and(Bool.not(on), any_added_selected(rest)), l, on, rest)
        case Unstage{}:
          widen.unstage_hit(on, l, rest)
        case Discard{}:
          widen.unstage_hit(on, l, rest)

def widen(+dir: Direction, xs: List<&2, SelLine>) -> List<&2, SelLine>:
  match xs:
    case Nil{}:
      []
    case Con{SelLine{+kind, +l, +on}, +rest}:
      widen.at(is_rem_no_eol(SelLine{kind, l, on}), dir, kind, l, on, rest, widen(dir, rest))

# crates/diff/src/patch.rs:281-291 rewrite table
def rewrite_sign(dir: Direction, kind: LineKind, on: Bool) -> Maybe<&2, Sign>:
  match dir kind on:
    case _ Context{} _:
      Some{Ctx{}}
    case Stage{} Added{} True{}:
      Some{Add{}}
    case Stage{} Added{} False{}:
      None{}
    case Stage{} Removed{} True{}:
      Some{Rem{}}
    case Stage{} Removed{} False{}:
      Some{Ctx{}}
    case Unstage{} Added{} True{}:
      Some{Rem{}}
    case Unstage{} Added{} False{}:
      Some{Ctx{}}
    case Unstage{} Removed{} True{}:
      Some{Add{}}
    case Unstage{} Removed{} False{}:
      None{}
    case Discard{} Added{} True{}:
      Some{Rem{}}
    case Discard{} Added{} False{}:
      Some{Ctx{}}
    case Discard{} Removed{} True{}:
      Some{Add{}}
    case Discard{} Removed{} False{}:
      None{}

def rewrite_raw.put(s: Maybe<&2, Sign>, l: Line, rest: List<&2, OutLine>) -> List<&2, OutLine>:
  match s:
    case None{}:
      rest
    case Some{sign}:
      OutLine{sign, l} <> rest

def rewrite_raw(+dir: Direction, xs: List<&2, SelLine>) -> List<&2, OutLine>:
  match xs:
    case Nil{}:
      []
    case Con{SelLine{kind, l, on}, rest}:
      rewrite_raw.put(rewrite_sign(dir, kind, on), l, rewrite_raw(dir, rest))

# crates/diff/src/patch.rs:297-309: inside each run without Ctx, emit Rem before Add.
def flush_run(rems: List<&2, OutLine>, adds: List<&2, OutLine>, tail: List<&2, OutLine>) -> List<&2, OutLine>:
  List.append(&2, OutLine, rems, List.append(&2, OutLine, adds, tail))

def sort_runs.go(
  xs: List<&2, OutLine>,
  rems: List<&2, OutLine>,
  adds: List<&2, OutLine>
) -> List<&2, OutLine>:
  match xs:
    case Nil{}:
      flush_run(rems, adds, [])
    case Con{OutLine{sign, l}, rest}:
      match sign:
        case Ctx{}:
          flush_run(rems, adds, OutLine{Ctx{}, l} <> sort_runs.go(rest, [], []))
        case Rem{}:
          sort_runs.go(rest, List.append(&2, OutLine, rems, [OutLine{Rem{}, l}]), adds)
        case Add{}:
          sort_runs.go(rest, rems, List.append(&2, OutLine, adds, [OutLine{Add{}, l}]))

def sort_runs(xs: List<&2, OutLine>) -> List<&2, OutLine>:
  sort_runs.go(xs, [], [])

# crates/diff/src/patch.rs rewrite (full: table + run sort)
def rewrite(+dir: Direction, xs: List<&2, SelLine>) -> List<&2, OutLine>:
  sort_runs(rewrite_raw(dir, xs))

# crates/diff/src/patch.rs:116-117 recount
def count_old(xs: List<&2, OutLine>) -> Nat:
  match xs:
    case Nil{}:
      0n
    case Con{OutLine{sign, _}, rest}:
      match sign:
        case Add{}:
          count_old(rest)
        case Ctx{}:
          1n+count_old(rest)
        case Rem{}:
          1n+count_old(rest)

def count_new(xs: List<&2, OutLine>) -> Nat:
  match xs:
    case Nil{}:
      0n
    case Con{OutLine{sign, _}, rest}:
      match sign:
        case Rem{}:
          count_new(rest)
        case Ctx{}:
          1n+count_new(rest)
        case Add{}:
          1n+count_new(rest)

# crates/diff/src/patch.rs:114-133 build one patch hunk (after widen)
def build_hunk_patch(
  +dir: Direction,
  +before: Nat,
  +new_before: Nat,
  xs: List<&2, SelLine>
) -> PatchHunk:
  +widened = widen(dir, xs)
  +outs = rewrite(dir, widened)
  +olen = count_old(outs)
  +nlen = count_new(outs)
  PatchHunk{header_start(before, olen), olen, header_start(new_before, nlen), nlen, outs}

def PatchHunk.old_len(p: PatchHunk) -> Nat:
  match p:
    case PatchHunk{_, ol, _, _, _}:
      ol

def PatchHunk.new_len(p: PatchHunk) -> Nat:
  match p:
    case PatchHunk{_, _, _, nl, _}:
      nl

def PatchHunk.lines(p: PatchHunk) -> List<&2, OutLine>:
  match p:
    case PatchHunk{_, _, _, _, ls}:
      ls

# ---------------------------------------------------------------- independent patch applier & spec oracle

# The result lines produced by applying a patch hunk's `OutLine`s directly.
def patch_result_lines(xs: List<&2, OutLine>) -> List<&2, Line>:
  match xs:
    case Nil{}:
      []
    case Con{OutLine{sign, l}, rest}:
      match sign:
        case Rem{}:
          patch_result_lines(rest)
        case Ctx{}:
          l <> patch_result_lines(rest)
        case Add{}:
          l <> patch_result_lines(rest)

# The source lines consumed/matched by a patch hunk's `OutLine`s.
def patch_source_lines(xs: List<&2, OutLine>) -> List<&2, Line>:
  match xs:
    case Nil{}:
      []
    case Con{OutLine{sign, l}, rest}:
      match sign:
        case Add{}:
          patch_source_lines(rest)
        case Ctx{}:
          l <> patch_source_lines(rest)
        case Rem{}:
          l <> patch_source_lines(rest)

# Direct spec-table output (without `widen`), matching `crates/diff/tests/patch.rs:253-308`.
def oracle_keep(dir: Direction, kind: LineKind, on: Bool) -> Bool:
  match dir kind on:
    case _ Context{} _:
      True{}
    case Stage{} Removed{} True{}:
      False{}
    case Stage{} Removed{} False{}:
      True{}
    case Stage{} Added{} True{}:
      True{}
    case Stage{} Added{} False{}:
      False{}
    case Unstage{} Removed{} True{}:
      True{}
    case Unstage{} Removed{} False{}:
      False{}
    case Unstage{} Added{} True{}:
      False{}
    case Unstage{} Added{} False{}:
      True{}
    case Discard{} Removed{} True{}:
      True{}
    case Discard{} Removed{} False{}:
      False{}
    case Discard{} Added{} True{}:
      False{}
    case Discard{} Added{} False{}:
      True{}

def oracle_result.put(keep: Bool, l: Line, rest: List<&2, Line>) -> List<&2, Line>:
  match keep:
    case True{}:
      l <> rest
    case False{}:
      rest

def oracle_result(+dir: Direction, xs: List<&2, SelLine>) -> List<&2, Line>:
  match xs:
    case Nil{}:
      []
    case Con{SelLine{kind, l, on}, rest}:
      oracle_result.put(oracle_keep(dir, kind, on), l, oracle_result(dir, rest))

# Whether a list of lines is EOF-well-formed: no `NoEol` before the last line.
def eof_well_formed.go(t: List<&2, Line>, h: Line) -> Bool:
  match t:
    case Nil{}:
      True{}
    case Con{h2, t2}:
      Bool.and(Bool.not(is_no_eol(Line.eol(h))), eof_well_formed.go(t2, h2))

def eof_well_formed(xs: List<&2, Line>) -> Bool:
  match xs:
    case Nil{}:
      True{}
    case Con{h, t}:
      eof_well_formed.go(t, h)

# Whether a hunk has NO `Removed` line with `NoEol` (so `widen` is a no-op).
def no_rem_no_eol(xs: List<&2, SelLine>) -> Bool:
  match xs:
    case Nil{}:
      True{}
    case Con{h, t}:
      Bool.and(Bool.not(is_rem_no_eol(h)), no_rem_no_eol(t))

# Multi-hunk delta tracker (`patch.rs:107-146`):
# Each hunk is `(before_source, old_len, new_len)` where hunks are non-overlapping.
type HunkSpan is Data:
  HunkSpan{before: Nat, old_len: Nat, new_len: Nat}

def trace_starts.go(hs: List<&2, HunkSpan>, +prev_old_end: Nat, +prev_new_end: Nat) -> Bool:
  match hs:
    case Nil{}:
      True{}
    case Con{HunkSpan{+before, +ol, +nl}, rest}:
      +gap = Nat.sub(before, prev_old_end)
      +new_before = Nat.add(prev_new_end, gap)
      +hdr_old = header_start(before, ol)
      +hdr_new = header_start(new_before, nl)
      +ok_old = Bool.pick(Bool, Nat.is_eq(ol, 0n), Nat.is_eq(hdr_old, before), Nat.is_eq(hdr_old, 1n+before))
      +ok_new = Bool.pick(Bool, Nat.is_eq(nl, 0n), Nat.is_eq(hdr_new, new_before), Nat.is_eq(hdr_new, 1n+new_before))
      Bool.and(ok_old, Bool.and(ok_new, trace_starts.go(rest, Nat.add(before, ol), Nat.add(new_before, nl))))
