# Area E (F1, exploratory): candidate invariants of the pure data functions in
# `crates/diff` and `crates/graph`.
# Laws say what SHOULD hold by intent (PRD laws 1, 2, 3, diff side of 7, 14;
# docs/spec/diff-engine.md; docs/spec/commit-graph.md; docs/spec/verification.md
# Bend targets), not what the code happens to do. A disproved law stays as
# written; see FINDINGS.md.
#
# covers: crates/diff/src/model.rs (Eol, Whitespace, LineKind, DiffOptions,
#           DiffNote, DiffLine, Hunk, TextDiff),
#         crates/diff/src/lines.rs (key, intern),
#         crates/diff/src/hunks.rs (Buffers::line, Buffers::is_blank_change,
#           build_hunks),
#         crates/diff/src/lib.rs (diff_text, run budget check and TooExpensive
#           fallback),
#         crates/diff/src/apply.rs (TextDiff::apply),
#         crates/diff/src/patch.rs (Direction, widen, rewrite, build_patch
#           hunk recount and header_start),
#         crates/graph/src/layout.rs (Layout::place, Layout::push_page,
#           Layout::apply)
#   through the references in ./diff.bend and ./graph.bend.
# sync: unconfirmed
import Base
import ./diff.bend as D
import ./graph.bend as G

# ================================================================ diff engine (PRD laws 1, 2, 3)

# E-D1 (PRD law 2): `diff(a, a)` is empty for any text `a` and any `DiffOptions`.
law diff_same_is_empty:
  for +a: List<&2, D.Line>
  for +opts: D.DiffOptions
  {D.TextDiff.hunks(D.diff_text(a, a, opts)) == [] : List<&2, D.Hunk>}

# E-D1b (PRD law 2, within work budget): when `2 * len(a) <= max_work`,
# `diff(a, a)` is empty for any text `a` and any whitespace/context/blank options.
law diff_same_is_empty_within_budget:
  for +a: List<&2, D.Line>
  for +ws: D.Whitespace
  for +ig: Bool
  for +ctx: Nat
  for +max_w: Nat
  for +ok: {Nat.is_gt(Nat.add(List.length(&2, D.Line, a), List.length(&2, D.Line, a)), max_w) == False{} : Bool}
  {D.TextDiff.hunks(D.diff_text(a, a, D.DiffOptions{ws, ig, ctx, max_w})) == [] : List<&2, D.Hunk>}

# E-D2 (PRD law 1): `apply(diff(a, b), a) == b` for any two texts `a` and `b`
# and any `DiffOptions`.
law diff_apply_roundtrip:
  for +a: List<&2, D.Line>
  for +b: List<&2, D.Line>
  for +opts: D.DiffOptions
  {D.apply_diff(D.diff_text(a, b, opts), a) == Done{b} : Result<&2, &2, D.ApplyError, List<&2, D.Line>>}

# E-D2b (apply.rs:1-2, :11 contract): if `TextDiff::apply` accepts `base`,
# every context line in its hunks actually matches `base` at its `old_no`.
def ctx_matches_base_lines(ls: List<&2, D.DiffLine>, +base: List<&2, D.Line>) -> Bool:
  match ls:
    case Nil{}:
      True{}
    case Con{D.DiffLine{kind, old_no, _, +l}, rest}:
      match kind:
        case D.Context{}:
          match old_no:
            case None{}:
              False{}
            case Some{ono}:
              Bool.and(D.ctx_match_one(D.line_get(base, Nat.sub(ono, 1n)), l), ctx_matches_base_lines(rest, base))
        case D.Added{}:
          ctx_matches_base_lines(rest, base)
        case D.Removed{}:
          ctx_matches_base_lines(rest, base)

def hunks_ctx_match_base(hs: List<&2, D.Hunk>, +base: List<&2, D.Line>) -> Bool:
  match hs:
    case Nil{}:
      True{}
    case Con{D.Hunk{_, _, _, _, ls}, rest}:
      Bool.and(ctx_matches_base_lines(ls, base), hunks_ctx_match_base(rest, base))

law diff_apply_checks_context:
  for +d: D.TextDiff
  for +base: List<&2, D.Line>
  for +out: List<&2, D.Line>
  for +h: {D.apply_diff(d, base) == Done{out} : Result<&2, &2, D.ApplyError, List<&2, D.Line>>}
  {hunks_ctx_match_base(D.TextDiff.hunks(d), base) == True{} : Bool}

# E-D3 (PRD law 3): every context line in every hunk of `diff_text(a, b, opts)`
# maps to the exact line (text and EOL) on both the old and new side.
law hunk_context_matches_both_sides:
  for +a: List<&2, D.Line>
  for +b: List<&2, D.Line>
  for +opts: D.DiffOptions
  {D.hunks_ctx_match_both(D.TextDiff.hunks(D.diff_text(a, b, opts)), a, b) == True{} : Bool}

# ================================================================ patch builder (Bend targets 1-3, Law 7)

# E-P1 (verification.md Bend target 1): hunk header old_len and new_len always
# equal the counted source (` ` + `-`) and result (` ` + `+`) lines in the body.
law patch_header_counts_match_body:
  for +dir: D.Direction
  for +before: Nat
  for +new_before: Nat
  for +xs: List<&2, D.SelLine>
  +ph = D.build_hunk_patch(dir, before, new_before, xs)
  +ls = D.PatchHunk.lines(ph)
  {Bool.and(Nat.is_eq(D.PatchHunk.old_len(ph), List.length(&2, D.Line, D.patch_source_lines(ls))), Nat.is_eq(D.PatchHunk.new_len(ph), List.length(&2, D.Line, D.patch_result_lines(ls)))) == True{} : Bool}

# E-P2 (patch.rs:297-309): sorting `-` before `+` inside non-context runs
# preserves both the matched source lines and the produced result lines.
law patch_sort_runs_preserves_semantics:
  for +outs: List<&2, D.OutLine>
  {Bool.and(D.lines_eq(D.patch_source_lines(D.sort_runs(outs)), D.patch_source_lines(outs)), D.lines_eq(D.patch_result_lines(D.sort_runs(outs)), D.patch_result_lines(outs))) == True{} : Bool}

# E-P3 (verification.md Bend target 2, Stage): staging a selection gives
# exactly the selected change from the spec table (no unselected line deleted
# or added).
law patch_stage_selection_is_exact:
  for +xs: List<&2, D.SelLine>
  {D.patch_result_lines(D.PatchHunk.lines(D.build_hunk_patch(D.Stage{}, 0n, 0n, xs))) == D.oracle_result(D.Stage{}, xs) : List<&2, D.Line>}

# E-P4 (PRD law 7, diff side): discarding a selection changes only the selected
# lines (the result matches the spec table directly).
law patch_discard_changes_only_selected:
  for +xs: List<&2, D.SelLine>
  {D.patch_result_lines(D.PatchHunk.lines(D.build_hunk_patch(D.Discard{}, 0n, 0n, xs))) == D.oracle_result(D.Discard{}, xs) : List<&2, D.Line>}

# E-P5 (Law 7 / Bend target 2, when no Removed line lacks a final newline):
# for any direction (Stage, Unstage, Discard), the rewritten patch produces
# the exact spec-table result, preserving every Eol byte for byte.
law patch_unwidened_selection_is_exact:
  for +dir: D.Direction
  for +before: Nat
  for +new_before: Nat
  for +xs: List<&2, D.SelLine>
  for +h: {D.no_rem_no_eol(xs) == True{} : Bool}
  {D.patch_result_lines(D.PatchHunk.lines(D.build_hunk_patch(dir, before, new_before, xs))) == D.oracle_result(dir, xs) : List<&2, D.Line>}

# Helper for E-P6: a single-change hunk with terminated prefix lines, one final
# Removed line (possibly `NoEol`), terminated Added prefix lines, and one final
# Added line (possibly `NoEol`).
def mk_term_rems(xs: List<&2, D.SelLine>) -> Bool:
  match xs:
    case Nil{}:
      True{}
    case Con{D.SelLine{kind, l, _}, rest}:
      match kind:
        case D.Removed{}:
          Bool.and(Bool.not(D.is_no_eol(D.Line.eol(l))), mk_term_rems(rest))
        case D.Context{}:
          Bool.and(Bool.not(D.is_no_eol(D.Line.eol(l))), mk_term_rems(rest))
        case D.Added{}:
          False{}

def mk_term_adds(xs: List<&2, D.SelLine>) -> Bool:
  match xs:
    case Nil{}:
      True{}
    case Con{D.SelLine{kind, l, _}, rest}:
      match kind:
        case D.Added{}:
          Bool.and(Bool.not(D.is_no_eol(D.Line.eol(l))), mk_term_adds(rest))
        case D.Removed{}:
          False{}
        case D.Context{}:
          False{}

def mk_eof_hunk(
  pre: List<&2, D.SelLine>,
  rem_last: D.SelLine,
  add_pre: List<&2, D.SelLine>,
  add_last: D.SelLine
) -> List<&2, D.SelLine>:
  List.append(&2, D.SelLine, pre, rem_last <> List.append(&2, D.SelLine, add_pre, [add_last]))

# E-P6 (verification.md Bend target 3): for a single-change hunk at EOF where
# `NoEol` may sit on the last Removed line and/or last Added line, `widen` +
# `rewrite` in any direction never leaves a `NoEol` line before another line.
law patch_eof_well_formed_after_widen:
  for +dir: D.Direction
  for +pre: List<&2, D.SelLine>
  for +r_last: D.Line
  for +r_on: Bool
  for +add_pre: List<&2, D.SelLine>
  for +a_last: D.Line
  for +a_on: Bool
  for +hp: {mk_term_rems(pre) == True{} : Bool}
  for +ha: {mk_term_adds(add_pre) == True{} : Bool}
  +hunk = mk_eof_hunk(pre, D.SelLine{D.Removed{}, r_last, r_on}, add_pre, D.SelLine{D.Added{}, a_last, a_on})
  {D.eof_well_formed(D.patch_result_lines(D.PatchHunk.lines(D.build_hunk_patch(dir, 0n, 0n, hunk)))) == True{} : Bool}

# E-P7 (patch.rs:125-133, :322-324): `header_start` and the multi-hunk `delta`
# shift keep every hunk's old/new start in sync with lines emitted so far.
law patch_header_start_tracks_hunks:
  for +hs: List<&2, D.HunkSpan>
  for +po: Nat
  for +pn: Nat
  {D.trace_starts.go(hs, po, pn) == True{} : Bool}

# ================================================================ graph lane layout (PRD law 14)

def lane_ok_for(m: Maybe<&2, G.Lane>, +id: Nat) -> Bool:
  match m:
    case None{}:
      True{}
    case Some{G.Lane{w, _}}:
      Nat.is_eq(w, id)

# E-G1 (verification.md Bend target 4): every commit `q != c.id` already waited
# for by some lane before `place(st, c)` stays waited for after `place(st, c)`.
law place_preserves_waiting_parents:
  for +st: G.State
  for +c: G.Commit
  for +q: Nat
  for +neq: {Nat.is_eq(q, G.Commit.id(c)) == False{} : Bool}
  for +was: {G.waits_for_any(G.State.lanes(st), q) == True{} : Bool}
  {G.waits_for_any(G.State.lanes(G.StepOut.state(G.place(st, c))), q) == True{} : Bool}

# E-G2 (verification.md Bend target 4): every effective parent of `c` is waited
# for by at least one lane right after `place(st, c)`.
law place_waits_for_all_parents:
  for +st: G.State
  for +c: G.Commit
  {G.all_waited(G.eff_parents(c), G.State.lanes(G.StepOut.state(G.place(st, c)))) == True{} : Bool}

# E-G3 (verification.md Bend target 4): after `place(st, c)`, no lane waits for `c.id`.
law place_clears_placed_commit:
  for +st: G.State
  for +c: G.Commit
  {G.waits_for_any(G.State.lanes(G.StepOut.state(G.place(st, c))), G.Commit.id(c)) == False{} : Bool}

# E-G3b: E-G3 when `c` is not its own parent (acyclic commit).
law place_clears_placed_commit_acyclic:
  for +st: G.State
  for +c: G.Commit
  for +acyc: {G.nat_in(G.eff_parents(c), G.Commit.id(c)) == False{} : Bool}
  {G.waits_for_any(G.State.lanes(G.StepOut.state(G.place(st, c))), G.Commit.id(c)) == False{} : Bool}

# E-G4 (verification.md Bend target 4, "no lane holds two commits"): the dot's
# column in `st.lanes` before `place(st, c)` is either free or waiting for `c.id`.
law place_dot_never_collides:
  for +st: G.State
  for +c: G.Commit
  {lane_ok_for(G.lane_at(G.State.lanes(st), G.Row.col(G.StepOut.row(G.place(st, c)))), G.Commit.id(c)) == True{} : Bool}

# E-G5 (commit-graph.md step 5): after `place(st, c)`, the lane list has no
# trailing free (`None`) entries.
law place_trims_right_end:
  for +st: G.State
  for +c: G.Commit
  {G.ends_with_none(G.Lane, G.State.lanes(G.StepOut.state(G.place(st, c)))) == False{} : Bool}

# E-G6 (layout.rs:284-298 checkpoint replay): replaying the emitted row with
# `Layout::apply` produces the exact same open lane colours as `Layout::place`.
law place_apply_checkpoint_equiv:
  for +st: G.State
  for +c: G.Commit
  +out = G.place(st, c)
  {G.apply_row(G.open_colors(G.State.lanes(st)), G.StepOut.row(out)) == G.open_colors(G.State.lanes(G.StepOut.state(out))) : List<&2, Maybe<&2, Nat>>}

# E-G7 (commit-graph.md:34 paging invariance): laying out two pages together
# gives the exact same lane state as laying out one page after the other.
law place_paging_invariant:
  for +xs: List<&2, G.Commit>
  for +ys: List<&2, G.Commit>
  for +st: G.State
  {G.push_page(List.append(&2, G.Commit, xs, ys), st) == G.push_page(ys, G.push_page(xs, st)) : G.State}

# E-G8 (duplicate parents): a commit's leaving edges never target the same
# column twice.
law place_outs_have_no_duplicate_columns:
  for +st: G.State
  for +c: G.Commit
  {G.has_dup_edge_col(G.Row.outs(G.StepOut.row(G.place(st, c)))) == False{} : Bool}

# E-G9 (PRD law 14, unconditional): for any input list of commits, no commit is
# placed twice and no lane is left waiting for an already-placed commit.
law layout_walk_valid_unconditional:
  for +cs: List<&2, G.Commit>
  {G.walk_valid(cs) == True{} : Bool}
