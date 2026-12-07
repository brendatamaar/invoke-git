# Laws of the diff area (F3): PRD laws 1, 2, 3, the diff side of law 7, and
# R30 (Law 15), stated over the reference in ./REF.bend and the wire format
# in ./WIRE.bend. Each law is proven by a def of the same name in
# ./PROOF.bend; `bend PROOF.bend --verdict` is the guarantee.
#
# covers: crates/diff/src/apply.rs (TextDiff::apply),
#         crates/diff/src/hunks.rs (build_hunks: numbers, starts, stats),
#         crates/diff/src/lib.rs (diff_text: equal texts, TooExpensive),
#         crates/diff/src/patch.rs (build_patch, widen, rewrite table),
#         crates/diff/tests/conformance.rs (wire encoder)
#   through ./REF.bend and ./WIRE.bend
# sync: 49f3492
#
# Checkers are judged by separate semantic statements (by line index, not
# by walking), so a checker that accepted too much would fail its law.
import Base
import ./REF.bend as R
import ./WIRE.bend as W

# The wire codec: decoding an encoded frame gives the frame back.
law wire_decode_encode:
  for +f: W.Frame
  {W.decode(W.encode(f)) == Some{f} : Maybe<&2, W.Frame>}

# ---------------------------------------------------------------- law 2

# Law 2 (R27): the reference diff of a text with itself is empty with no
# note, for every context and every budget, also one smaller than the text.
law law2_ref_diff_of_same_text_is_empty:
  for +a: List<&2, R.Line>
  for +ctx: Nat
  for +max_work: Nat
  {R.ref_diff(a, a, ctx, max_work) == R.Diff{R.NoNote{}, 0n, 0n, []} : R.Diff}

# The law 2 check compares Rust's diff with the reference by `diff_eq`;
# it accepts only the very same diff.
law law2_diff_eq_is_equality:
  for +x: R.Diff
  for +y: R.Diff
  for +h: {R.diff_eq(x, y) == True{} : Bool}
  {x == y : R.Diff}

# ---------------------------------------------------------------- law 1

# Semantic reading of a diff against a base text, by line index (not by
# walking): `nth(a, i)` is line i (0-based) of `a`.
def nth(xs: List<&2, R.Line>, i: Nat) -> Maybe<&2, R.Line>:
  match xs:
    case Nil{}:
      None{}
    case Con{h, t}:
      match i:
        case 0n:
          Some{h}
        case 1n+p:
          nth(t, p)

def at_is(m: Maybe<&2, R.Line>, +l: R.Line) -> Bool:
  match m:
    case None{}:
      False{}
    case Some{x}:
      R.line_eq(x, l)

# Line number `no` (1-based) names a line of `a` with the bytes of `l`.
def old_at(no: Maybe<&2, Nat>, +l: R.Line, +a: List<&2, R.Line>) -> Bool:
  match no:
    case None{}:
      False{}
    case Some{n}:
      match n:
        case 0n:
          False{}
        case 1n+i:
          at_is(nth(a, i), l)

def olds_lines(ls: List<&2, R.DLine>, +a: List<&2, R.Line>) -> Bool:
  match ls:
    case Nil{}:
      True{}
    case Con{R.DLine{k, o, _, +l}, t}:
      match k:
        case R.Add{}:
          olds_lines(t, a)
        case R.Ctx{}:
          Bool.and(old_at(o, l, a), olds_lines(t, a))
        case R.Rem{}:
          Bool.and(old_at(o, l, a), olds_lines(t, a))

# Every context and removed line of every hunk is the line of `a` its old
# line number names.
def olds(hs: List<&2, R.Hunk>, +a: List<&2, R.Line>) -> Bool:
  match hs:
    case Nil{}:
      True{}
    case Con{R.Hunk{_, _, _, _, ls}, t}:
      Bool.and(olds_lines(ls, a), olds(t, a))

# The new side of a hunk: its context and added lines.
def new_side(ls: List<&2, R.DLine>) -> List<&2, R.Line>:
  match ls:
    case Nil{}:
      []
    case Con{R.DLine{k, _, _, l}, t}:
      match k:
        case R.Add{}:
          l <> new_side(t)
        case R.Ctx{}:
          l <> new_side(t)
        case R.Rem{}:
          new_side(t)

def first_or0(+os: Nat, +ol: Nat) -> Nat:
  Maybe.default(&2, Nat, R.side_first(os, ol), 0n)

# `a` with the old range of each hunk (`old_len` lines from the line its
# header names) replaced by the hunk's new side.
def splice(hs: List<&2, R.Hunk>, +a: List<&2, R.Line>, +cur: Nat) -> List<&2, R.Line>:
  match hs:
    case Nil{}:
      List.drop(&2, R.Line, a, cur)
    case Con{R.Hunk{+os, +ol, _, _, ls}, t}:
      List.append(&2, R.Line, List.take(&2, R.Line, List.drop(&2, R.Line, a, cur), Nat.sub(first_or0(os, ol), cur)), List.append(&2, R.Line, new_side(ls), splice(t, a, Nat.add(ol, first_or0(os, ol)))))

# Law 1, soundness of `apply`: when it accepts, the old side of the diff
# is in `a` where the line numbers say, and the result is `a` with each
# hunk's range replaced by its new side.
law law1_apply_sound:
  for +hs: List<&2, R.Hunk>
  for +a: List<&2, R.Line>
  for +b: List<&2, R.Line>
  for +h: {R.apply(hs, a) == Done{b} : Result<&2, &2, R.AErr, List<&2, R.Line>>}
  {Bool.and(olds(hs, a), R.lines_eq(b, splice(hs, a, 0n))) == True{} : Bool}

# Law 1, witness: `apply` accepts `ref_diff(a, b, ctx, max_work)` and
# returns `b`, for all inputs, contexts and budgets.
law law1_ref_diff_witness:
  for +a: List<&2, R.Line>
  for +b: List<&2, R.Line>
  for +ctx: Nat
  for +max_work: Nat
  {R.apply(R.Diff.hunks(R.ref_diff(a, b, ctx, max_work)), a) == Done{b} : Result<&2, &2, R.AErr, List<&2, R.Line>>}

# ---------------------------------------------------------------- law 3

def news_lines(ls: List<&2, R.DLine>, +b: List<&2, R.Line>) -> Bool:
  match ls:
    case Nil{}:
      True{}
    case Con{R.DLine{k, _, n, +l}, t}:
      match k:
        case R.Rem{}:
          news_lines(t, b)
        case R.Ctx{}:
          Bool.and(old_at(n, l, b), news_lines(t, b))
        case R.Add{}:
          Bool.and(old_at(n, l, b), news_lines(t, b))

# Every context and added line of every hunk is the line of `b` its new
# line number names.
def news(hs: List<&2, R.Hunk>, +b: List<&2, R.Line>) -> Bool:
  match hs:
    case Nil{}:
      True{}
    case Con{R.Hunk{_, _, _, _, ls}, t}:
      Bool.and(news_lines(ls, b), news(t, b))

def has_change(ls: List<&2, R.DLine>) -> Bool:
  match ls:
    case Nil{}:
      False{}
    case Con{R.DLine{k, _, _, _}, t}:
      match k:
        case R.Ctx{}:
          has_change(t)
        case R.Add{}:
          True{}
        case R.Rem{}:
          True{}

def all_changed(hs: List<&2, R.Hunk>) -> Bool:
  match hs:
    case Nil{}:
      True{}
    case Con{R.Hunk{_, _, _, _, ls}, t}:
      Bool.and(has_change(ls), all_changed(t))

def count_add(ls: List<&2, R.DLine>) -> Nat:
  match ls:
    case Nil{}:
      0n
    case Con{R.DLine{k, _, _, _}, t}:
      match k:
        case R.Add{}:
          1n+count_add(t)
        case R.Ctx{}:
          count_add(t)
        case R.Rem{}:
          count_add(t)

def count_rem(ls: List<&2, R.DLine>) -> Nat:
  match ls:
    case Nil{}:
      0n
    case Con{R.DLine{k, _, _, _}, t}:
      match k:
        case R.Rem{}:
          1n+count_rem(t)
        case R.Ctx{}:
          count_rem(t)
        case R.Add{}:
          count_rem(t)

def hunks_add(hs: List<&2, R.Hunk>, +acc: Nat) -> Nat:
  match hs:
    case Nil{}:
      acc
    case Con{R.Hunk{_, _, _, _, ls}, t}:
      hunks_add(t, Nat.add(count_add(ls), acc))

def hunks_rem(hs: List<&2, R.Hunk>, +acc: Nat) -> Nat:
  match hs:
    case Nil{}:
      acc
    case Con{R.Hunk{_, _, _, _, ls}, t}:
      hunks_rem(t, Nat.add(count_rem(ls), acc))

# Lines outside every hunk are the same on both sides: each gap before a
# hunk (from the end of the previous one to the line its header names) and
# the tail after the last hunk.
def gaps(hs: List<&2, R.Hunk>, +a: List<&2, R.Line>, +b: List<&2, R.Line>, +oc: Nat, +nc: Nat) -> Bool:
  match hs:
    case Nil{}:
      R.lines_eq(List.drop(&2, R.Line, a, oc), List.drop(&2, R.Line, b, nc))
    case Con{R.Hunk{+os, +ol, +ns, +nl, _}, t}:
      Bool.and(R.lines_eq(List.take(&2, R.Line, List.drop(&2, R.Line, a, oc), Nat.sub(first_or0(os, ol), oc)), List.take(&2, R.Line, List.drop(&2, R.Line, b, nc), Nat.sub(first_or0(ns, nl), nc))), gaps(t, a, b, Nat.add(ol, first_or0(os, ol)), Nat.add(nl, first_or0(ns, nl))))

# Law 3, soundness of `check_hunks`: when it accepts, every old number
# names a line of `a` and every new number a line of `b` with the same
# bytes and ending, the lines outside hunks are the same on both sides,
# every hunk has a change, and the stats count the changed lines.
law law3_check_hunks_sound:
  for +a: List<&2, R.Line>
  for +b: List<&2, R.Line>
  for +hs: List<&2, R.Hunk>
  for +added: Nat
  for +removed: Nat
  for +h: {R.check_hunks(a, b, hs, added, removed) == Done{Unit{}} : Result<&2, &2, Nat, Unit>}
  {Bool.and(olds(hs, a), Bool.and(news(hs, b), Bool.and(gaps(hs, a, b, 0n, 0n), Bool.and(all_changed(hs), Bool.and(Nat.is_eq(hunks_add(hs, 0n), added), Nat.is_eq(hunks_rem(hs, 0n), removed)))))) == True{} : Bool}

def check_diff(a: List<&2, R.Line>, b: List<&2, R.Line>, d: R.Diff) -> Result<&2, &2, Nat, Unit>:
  match d:
    case R.Diff{_, ad, rm, hs}:
      R.check_hunks(a, b, hs, ad, rm)

# Law 3, witness: `check_hunks` accepts `ref_diff(a, b, ctx, max_work)`
# for all inputs, contexts and budgets.
law law3_ref_diff_witness:
  for +a: List<&2, R.Line>
  for +b: List<&2, R.Line>
  for +ctx: Nat
  for +max_work: Nat
  {check_diff(a, b, R.ref_diff(a, b, ctx, max_work)) == Done{Unit{}} : Result<&2, &2, Nat, Unit>}

# ---------------------------------------------------------------- law 7, R30

# Law 7 (diff side) and R30, soundness of the patch check: when the text a
# patch gives (`r`) equals Bend's expected text for the selection, then
# `r` is the source with exactly the selected changes of the spec table
# applied: every line the selection keeps is the source line its number
# names, and every other source line is copied unchanged.
law law7_patch_result_sound:
  for +dir: R.Dir
  for +src: List<&2, R.Line>
  for +hs: List<&2, R.Hunk>
  for +ms: List<&2, List<&2, Bool>>
  for +ps: List<&2, R.PHunk>
  for +r: List<&2, R.Line>
  for +e: List<&2, R.Line>
  for +h1: {R.apply_patch(ps, src) == Done{r} : Result<&2, &2, Nat, List<&2, R.Line>>}
  for +h2: {R.expected(dir, src, hs, ms) == Done{e} : Result<&2, &2, R.AErr, List<&2, R.Line>>}
  for +h3: {R.lines_eq(r, e) == True{} : Bool}
  {Bool.and(olds(R.sel_hunks(dir, hs, ms), src), R.lines_eq(r, splice(R.sel_hunks(dir, hs, ms), src, 0n))) == True{} : Bool}
# (h1 is the patch applied by RUN.bend; the conclusion already follows from
# h2 and h3, so the law holds whatever patch produced `r`.)

# R30 (Law 15, owned by F4): widening a Stage or Unstage selection, by
# position: `ms` is the user's selection of a hunk's lines, `ws` the
# selection after `widen`.

def implies(a: Bool, b: Bool) -> Bool:
  Bool.or(Bool.not(a), b)

# Nothing is deselected, and every line selected only after widening is an
# added line with text `x`.
def only_adds_with(ls: List<&2, R.DLine>, ms: List<&2, Bool>, ws: List<&2, Bool>, +x: Nat) -> Bool:
  match ls:
    case Con{+dl, t}:
      match ms:
        case Con{+m, mt}:
          match ws:
            case Con{+w, wt}:
              Bool.and(implies(m, w), Bool.and(implies(Bool.and(Bool.not(m), w), Bool.and(R.is_add(dl), Nat.is_eq(R.line_text(dl), x))), only_adds_with(t, mt, wt, x)))
            case Nil{}:
              True{}
        case Nil{}:
          True{}
    case Nil{}:
      True{}

# Some added line with text `x` is selected in `ws`.
def sel_twin(ls: List<&2, R.DLine>, ws: List<&2, Bool>, +x: Nat) -> Bool:
  match ls:
    case Con{+dl, t}:
      match ws:
        case Con{w, wt}:
          Bool.or(Bool.and(w, Bool.and(R.is_add(dl), Nat.is_eq(R.line_text(dl), x))), sel_twin(t, wt, x))
        case Nil{}:
          False{}
    case Nil{}:
      False{}

# Stage widening keeps every unselected line's text: nothing is
# deselected, and the only removal it adds is of a line without a final
# newline whose text an added line, selected too, puts back; every other
# line it adds is such an added line.
def stage_ok(ls: List<&2, R.DLine>, ms: List<&2, Bool>, ws: List<&2, Bool>) -> Bool:
  match ls:
    case Con{+dl, +t}:
      match ms:
        case Con{+m, +mt}:
          match ws:
            case Con{+w, +wt}:
              Bool.and(implies(m, w), Bool.pick(Bool, Bool.and(Bool.not(m), w), Bool.and(R.is_rem_no_eol(dl), Bool.and(sel_twin(t, wt, R.line_text(dl)), only_adds_with(t, mt, wt, R.line_text(dl)))), stage_ok(t, mt, wt)))
            case Nil{}:
              True{}
        case Nil{}:
          True{}
    case Nil{}:
      True{}

# Nothing is deselected and every line selected only after widening is an
# added line.
def adds_only(ls: List<&2, R.DLine>, ms: List<&2, Bool>, ws: List<&2, Bool>) -> Bool:
  match ls:
    case Con{+dl, t}:
      match ms:
        case Con{+m, mt}:
          match ws:
            case Con{+w, wt}:
              Bool.and(implies(m, w), Bool.and(implies(Bool.and(Bool.not(m), w), R.is_add(dl)), adds_only(t, mt, wt)))
            case Nil{}:
              True{}
        case Nil{}:
          True{}
    case Nil{}:
      True{}

# R30: Stage widening never deletes an unselected line without a final
# newline (it is removed only together with a selected same-text twin).
law r30_stage_widen_keeps_text:
  for +ls: List<&2, R.DLine>
  for +ms: List<&2, Bool>
  for +ws: List<&2, Bool>
  for +h: {R.widen(R.Stage{}, ls, ms) == Some{ws} : Maybe<&2, List<&2, Bool>>}
  {stage_ok(ls, ms, ws) == True{} : Bool}

# R30: Unstage widening only adds added lines to the selection.
law r30_unstage_widen_only_adds:
  for +ls: List<&2, R.DLine>
  for +ms: List<&2, Bool>
  for +ws: List<&2, Bool>
  for +h: {R.widen(R.Unstage{}, ls, ms) == Some{ws} : Maybe<&2, List<&2, Bool>>}
  {adds_only(ls, ms, ws) == True{} : Bool}

# R30: Unstage never refuses a selection.
law r30_unstage_never_refuses:
  for +ls: List<&2, R.DLine>
  for +ms: List<&2, Bool>
  {Maybe.is_some(&2, List<&2, Bool>, R.widen(R.Unstage{}, ls, ms)) == True{} : Bool}

# R30: widening keeps the selection the same length as the hunk (so the
# per-position laws above cannot hold vacuously on a shortened mask).
law r30_widen_keeps_length:
  for +dir: R.Dir
  for +ls: List<&2, R.DLine>
  for +ms: List<&2, Bool>
  for +ws: List<&2, Bool>
  for +hl: {List.length(&2, R.DLine, ls) == List.length(&2, Bool, ms) : Nat}
  for +h: {R.widen(dir, ls, ms) == Some{ws} : Maybe<&2, List<&2, Bool>>}
  {List.length(&2, Bool, ws) == List.length(&2, R.DLine, ls) : Nat}
