# Area E findings (F1): pure data functions (Bend)

Model that ran this area: Gemini 4 Neon (High). Tools: Bend 2.0.40, Lean 4.34.0 (BendTT `--verdict` kernel), git 2.43.0. Code checked against `903affa`.

## Files

- `diff.bend`: reference for `crates/diff` — `Eol`, `Whitespace`, `LineKind`, `DiffOptions`, `DiffNote`, `TextDiff` (`model.rs`), whitespace key normalization (`lines.rs`), hunk building with `Buffers::line` pulling `Context` from `new` and `ignore_blank_lines` (`hunks.rs`), work-budget check and `TooExpensive` whole-file fallback (`lib.rs`), `TextDiff::apply` (`apply.rs`), and the staging/unstaging/discard patch builder (`widen`, `rewrite` + `-`-before-`+` run sort, header `old_len`/`new_len` recount, `header_start`, and multi-hunk delta tracking in `patch.rs`).
- `graph.bend`: reference for `crates/graph/src/layout.rs` — `Layout::place` (steps 1–6), `Layout::set_lane`, `Layout::free_column`, `Layout::fresh_color`, `Layout::open_colors`, `Layout::lane_targets`, `Layout::apply` (checkpoint replay), and `Layout::push_page`.
- `LAWS.bend`: 22 exploratory laws (12 diff/patch covering PRD laws 1, 2, 3, diff side of 7, and `verification.md` Bend targets 1–3; 10 graph covering PRD law 14 and `verification.md` Bend target 4).
- `PROOF.bend`: 13 universal proofs for the holding laws, plus 10 concrete `refute_*` counterexample facts covering all 9 disproved laws (two counterexamples for E-G9).

## Status

| Law | Meaning | Status |
|---|---|---|
| E-D1 `diff_same_is_empty` | PRD law 2: `diff(a, a)` is empty for any text and options | **disproved** (E1) |
| E-D1b `diff_same_is_empty_within_budget` | PRD law 2 when `2 * len(a) <= max_work` (any whitespace/blank/context) | proved (`--verdict`) |
| E-D2 `diff_apply_roundtrip` | PRD law 1: `apply(diff(a, b, opts), a) == b` for any `opts` | **disproved** (E3) |
| E-D2b `diff_apply_checks_context` | `apply(d, base) == Ok` ⇒ every context line matches `base` | **disproved** (E2) |
| E-D3 `hunk_context_matches_both_sides` | PRD law 3: every context line matches both `old` and `new` (text + EOL) | **disproved** (E3) |
| E-P1 `patch_header_counts_match_body` | Bend target 1: header `old_len`/`new_len` equal counted source/result lines | proved (`--verdict`) |
| E-P2 `patch_sort_runs_preserves_semantics` | `-`-before-`+` run sort preserves matched source lines and result lines | proved (`--verdict`) |
| E-P3 `patch_stage_selection_is_exact` | Bend target 2 (Stage): patch result equals direct spec-table selection | **disproved** (E4) |
| E-P4 `patch_discard_changes_only_selected` | PRD law 7 (diff side): Discard changes only selected lines | **disproved** (E5) |
| E-P5 `patch_unwidened_selection_is_exact` | Bend target 2 / Law 7 when no `Removed` line has `Eol::None` (all directions) | proved (`--verdict`) |
| E-P6 `patch_eof_well_formed_after_widen` | Bend target 3: single-change EOF hunk never yields `Eol::None` before another line | proved (`--verdict`) |
| E-P7 `patch_header_start_tracks_hunks` | `header_start` and multi-hunk `delta` track emitted line counts | proved (`--verdict`) |
| E-G1 `place_preserves_waiting_parents` | Bend target 4: any `q != c.id` waited for before `place` stays waited for after | proved (`--verdict`) |
| E-G2 `place_waits_for_all_parents` | Bend target 4: every effective parent of `c` is waited for after `place` | proved (`--verdict`) |
| E-G3 `place_clears_placed_commit` | Bend target 4: after `place(st, c)`, no lane waits for `c.id` | **disproved** (E6) |
| E-G3b `place_clears_placed_commit_acyclic` | E-G3 when `c.id` is not in `eff_parents(c)` | proved (`--verdict`) |
| E-G4 `place_dot_never_collides` | Bend target 4: dot column is free or waiting for `c.id` (no lane holds two commits) | proved (`--verdict`) |
| E-G5 `place_trims_right_end` | Step 5: lane list never ends with `None` after `place` | proved (`--verdict`) |
| E-G6 `place_apply_checkpoint_equiv` | Checkpoint replay `Layout::apply` equals `open_colors` of `Layout::place` | proved (`--verdict`) |
| E-G7 `place_paging_invariant` | `push_page(xs ++ ys, st) == push_page(ys, push_page(xs, st))` | proved (`--verdict`) |
| E-G8 `place_outs_have_no_duplicate_columns` | Leaving edges of a row never target the same column twice | **disproved** (E7) |
| E-G9 `layout_walk_valid_unconditional` | PRD law 14 without caller contract (no duplicate placement, no dangling placed parent) | **disproved** (E8) |

Totals: **13 proved, 9 disproved, 0 open.**

**`--verdict` results (Bend 2.0.40 + Lean 4.34.0 kernel):**
- `timeout 600 bend specs/bend/explore/e-data/PROOF.bend --verdict` finishes in ~2 s and prints `SOME PROOFS FAIL / Error: 9 TODOs found.` — the 9 TODOs are exactly the 9 disproved laws above.
- In a scratch copy in `/tmp/f1_e_verdict_check/` with those 9 disproved `law` declarations stripped from `LAWS.bend` (keeping all helpers, all 13 proved laws, and all 10 `refute_*` counterexample facts), `timeout 600 bend /tmp/f1_e_verdict_check/PROOF.bend --verdict` prints **`ALL PROOFS CHECK`** in 1.28 s, confirming Lean 4.34.0's BendTT kernel genuinely accepts every proved law and every `refute_*` fact.

**How checks were proven able to fail (scratch runs in `/tmp`):**
- Planted bug 1 (`diff.bend` `count_old`: dropped `1n+` on `Rem{}`) → failed `count_old_eq_src_len` (E-P1).
- Planted bug 2 (`diff.bend` `widen`: replaced body with `xs`) → failed `widen_noop` / E-P5 & E-P6.
- Planted bug 3 (`graph.bend` `place_parents`: dropped `trim_right` on `Nil{}`) → failed `place_parents_trims` (E-G5).
- Planted bug 4 (`graph.bend` `place_one.pick`: wrote `{0n : Nat}` instead of `free_column(ls)`) → failed `waits_after_place_one.pick` (E-G1).
- Wrong counterexample 1 (`cx_d1` with `max_work = 100n`) → failed `refute_d1` (`expected False{}, observed True{}`).
- Wrong counterexample 2 (`cx_g3` with acyclic parent `[1n]`) → failed `refute_g3` (`expected False{}, observed True{}`).

**Replays against real Rust code:**
- Temporary tests `crates/diff/tests/f1_e_replay_tmp.rs` (5 tests: E1–E5 + `ignore_blank_lines` expansion) and `crates/graph/tests/f1_e_replay_tmp.rs` (3 tests: E6–E8) ran via `cargo test -p diff --test f1_e_replay_tmp -- --nocapture` and `cargo test -p graph --test f1_e_replay_tmp -- --nocapture`. All 8 passed and confirmed exact outputs.
- In `/tmp`, `git apply --check` on the E3 `Whitespace::IgnoreChange` patch exited 1 (`error: patch failed: f.txt:1 / patch does not apply`).
- Both temporary test files were deleted; `git diff --stat HEAD -- crates` is empty.

## Findings

### E1. `diff_text(a, a, opts)` violates PRD Law 2 when `2 * len(a) > max_work`
- **Law:** E-D1 (`diff_same_is_empty`, PRD law 2: "`diff(a, a)` is empty for any text `a`"). Holds within budget (E-D1b, proved).
- **Tool, status:** Bend, disproved (`refute_d1`).
- **Counterexample:**
  1. `a = "x\ny\n"` (2 lines), `opts = DiffOptions { max_work: 3, ..default }`.
  2. `diff_text(a, a, &opts)` calls `run()`, which immediately executes `cx.spend((a.len() + b.len()) as u64)?` (4 > 3) before `common_prefix` or equality check.
  3. `run()` returns `Err(TooExpensive)`, and `diff_text` constructs a whole-file replace hunk deleting all 2 lines and re-adding all 2 identical lines.
- **Rust:** `crates/diff/src/lib.rs:110` (`cx.spend`), `crates/diff/src/lib.rs:69-78` (`Err(TooExpensive)` whole-file fallback). Missed by `crates/diff/tests/laws.rs:212-233` (uses default `max_work = 10_000_000` on `<40` lines; `out_of_budget_is_still_correct` at `:271` uses `max_work: 3` but checks only Laws 1 and 3).
- **Replay:** confirmed in Rust. Output: `is_empty=false, hunks=1, stats=Stats { added: 2, removed: 2 }, note=Some(TooExpensive)`.
- **User impact:** With default `max_work = 10_000_000`, any identical file over 5M lines (or smaller with a tighter budget) is shown as 100% deleted and 100% added instead of empty. Easy fix: short-circuit `if a == b` (or strip common prefix/suffix) before `cx.spend` or in the `TooExpensive` branch.
- **Proposed classification:** invariant → Bend (PRD law 2; real bug in `lib.rs`).

### E2. `TextDiff::apply` never verifies `Context` lines against the target base text
- **Law:** E-D2b (`diff_apply_checks_context`; `apply.rs:1-2` "a check that a diff still fits the text it will be applied to", `apply.rs:11` `ApplyError::Mismatch`: "A context or removed line is not where the diff says it is").
- **Tool, status:** Bend, disproved (`refute_d2b`).
- **Counterexample:**
  1. Compute `d = diff_text("a\nb\nc\n", "a\nX\nc\n", &DiffOptions::default())`.
  2. Call `d.apply("WRONG1\nb\nWRONG2\n")`.
  3. `apply` checks `old_no` and checks `Removed` line 2 (`"b\n"`), but for `Context` lines 1 and 3 it copies `actual` verbatim without comparing against the hunk's text/EOL.
  4. On a pure-addition hunk (`"a\nb\n"` → `"a\nX\nb\n"`), there are no `Removed` lines at all, so `d.apply("FOO\nBAR\n")` succeeds with `Ok("FOO\nX\nBAR\n")`.
- **Rust:** `crates/diff/src/apply.rs:11` (doc comment), `crates/diff/src/apply.rs:54-65` (`if line.kind == LineKind::Removed` only).
- **Replay:** confirmed in Rust. `d.apply("WRONG1\nb\nWRONG2\n") == Ok("WRONG1\nX\nWRONG2\n")`, `d_add.apply("FOO\nBAR\n") == Ok("FOO\nX\nBAR\n")`, while changing the removed line (`"a\nWRONG\nc\n"`) returns `Err(ApplyError::Mismatch { hunk: 0, old_no: 2 })`.
- **User impact:** Low today (currently used in tests/checks rather than writing user files), but violates `TextDiff::apply`'s documented safety guarantee if reused to validate or apply diffs in-memory.
- **Proposed classification:** invariant → Bend (soundness of `TextDiff::apply` for exact diffs; note interaction with E3 if whitespace-ignored diffs are ever passed to `apply`).

### E3. `Whitespace::IgnoreChange` / `IgnoreAll` treat `Eol::None` as equal to `Eol::Lf`, breaking Laws 1 & 3, corrupting `apply`, and letting `build_patch` emit unapplicable patches
- **Law:** E-D2 (PRD law 1) and E-D3 (PRD law 3).
- **Tool, status:** Bend, disproved (`refute_d2`, `refute_d3`).
- **Counterexample:**
  1. `old = "a\nb"` (line 2 has `Eol::None`), `new = "a\nb\nc\n"` (line 2 has `Eol::Lf`).
  2. `opts = DiffOptions { whitespace: Whitespace::IgnoreChange, ..default }`.
  3. `lines.rs:54` runs `line.trim_end()`, which strips `\n` and `\r\n`, so `"b"` and `"b\n"` get the same key `"b"`.
  4. `hunks.rs:54-58` builds `Context` line 2 from `self.new`, storing `eol = Eol::Lf` even though `old` line 2 has `Eol::None` (violating Law 3).
  5. `d.apply(old)` copies `actual = "b"` (no newline) from `old` and appends `"c\n"`, returning `Ok("a\nbc\n")` — merging two lines into one (neither `old` nor `new`, violating Law 1).
  6. `build_patch(&d, ...)` does not reject non-exact diffs (`TextDiff` does not even store `whitespace`), and emits context `" b\n"` without `\ No newline at end of file`, which `git apply` rejects.
  7. Separately, `ignore_blank_lines: true` drops blank-only hunks (violating Law 1 for non-exact options), and `hunks_with_context(3)` resurrects a blank-line change that was dropped at `context = 1` when widening merges it with a nearby real change (`stats.added = 1`, expanded hunk has 2 added lines).
- **Rust:** `crates/diff/src/lines.rs:47-68` (`key`), `crates/diff/src/hunks.rs:54-68` (`Buffers::line`), `:91-93` (`ignore_blank_lines`), `crates/diff/src/apply.rs:62-64`, `crates/diff/src/patch.rs:12-14, 94-175`.
- **Replay:** confirmed in Rust + real git. Context line 2: `old_no=Some(2), new_no=Some(2), text="b", eol=Lf`. `d.apply("a\nb") == Ok("a\nbc\n")`. `build_patch` emitted `@@ -1,2 +1,3 @@\n a\n b\n+c\n` (no EOF marker); `git apply --check` exited 1 (`patch does not apply`).
- **User impact:** Currently mitigated because the UI does not yet expose the whitespace-ignore toggle (PRD planned feature). Once the viewer exposes whitespace-ignore (or `ignore_blank_lines`), staging/discarding from the displayed diff (`crates/app/src/staging.rs:90, 113`: "from the diff as it is shown") will silently build broken patches unless `TextDiff` records `whitespace` and `build_patch` refuses non-exact diffs (or `staging.rs` recomputes an exact diff).
- **Proposed classification:** invariant → Bend (enforce `Whitespace::Exact` & `!ignore_blank_lines` as explicit type/error precondition on `build_patch` and `apply`, or scope Laws 1 & 3 explicitly to exact diffs in `DECISIONS.md`).

### E4. `build_patch` (`Stage`) silently deletes an unselected `Eol::None` line when no same-text twin exists
- **Law:** E-P3 (`patch_stage_selection_is_exact`, `verification.md` Bend target 2). Holds when no `Removed` line has `Eol::None` (E-P5, proved), and `widen` always keeps the output EOF-well-formed (E-P6, proved).
- **Tool, status:** Bend, disproved (`refute_p3`).
- **Counterexample:**
  1. `old = "a\nb"` (`b` has `Eol::None`), `new = "a\nc\nd\n"` (`b` edited to `c\n`, plus `d\n` added).
  2. Hunk lines: `[0: Ctx "a\n", 1: Rem "b" (NoEol), 2: Add "c\n", 3: Add "d\n"]`.
  3. User stages ONLY line 3 (`+d\n`), leaving `-b` unselected.
  4. `widen(Stage)` sets `selected[1] = true` (`-b`) and searches for an `Added` twin with text `"b"`. None exists (`twin = None`), so `-b` stays selected with no replacement.
  5. Patch emits `-b\n\ No newline at end of file\n+d\n`; applying to `old` gives `"a\nd\n"` — line `b` is silently deleted from the index.
- **Rust:** `crates/diff/src/patch.rs:234-254` (`widen`, `Direction::Stage`). Missed by `crates/diff/tests/patch.rs:360-364`, which skips asserting against `oracle` whenever `!well_formed(&expected)`.
- **Replay:** confirmed in Rust. `build_patch(Stage, Lines { hunk: 0, lines: &[3] })` produced `@@ -1,2 +1,2 @@\n a\n-b\n\ No newline at end of file\n+d\n`.
- **User impact:** Medium. If a file has no trailing newline, the user edits the last line and appends new lines, then stages only an appended line, the original last line is silently dropped from the staged index rather than given a newline or rejected.
- **Proposed classification:** invariant → Bend (bug in `widen` when `twin.is_none()`: instead of deleting `b`, `Stage` could synthesize `+b\n` to preserve `b` with a newline, or return an explicit widening/error rather than silently deleting an unselected line).

### E5. `build_patch` (`Discard` / `Unstage`) widens across unselected added lines, violating literal PRD Law 7 (and widening even when a valid result exists)
- **Law:** E-P4 (`patch_discard_changes_only_selected`, PRD law 7: "Discarding a selection changes only the selected lines"). Holds without `Removed` `Eol::None` (E-P5, proved); EOF-well-formedness holds universally (E-P6, proved).
- **Tool, status:** Bend, disproved (`refute_p4`).
- **Counterexample:**
  1. `old = "a\nb"` (`b` has `Eol::None`), `new = "a\nc\nb\n"` (`c\n` inserted before `b`, and `b` gained `\n`).
  2. Hunk lines: `[0: Ctx "a\n", 1: Rem "b" (NoEol), 2: Add "c\n", 3: Add "b\n"]`.
  3. User discards ONLY line 1 (`-b`).
  4. `widen(Discard)` selects EVERY `Added` line after `at = 1` (both `+c\n` and `+b\n`), emitting `-c\n-b\n+b\n\ No newline at end of file\n` and producing `"a\nb"` — discarding unselected `c\n` even though `"a\nc\nb"` is a completely valid file!
  5. Even when `new = "a\nb\nc\n"` (no valid text keeps `b` without newline before `c\n`), discarding `-b` silently discards unselected `+c\n`.
- **Rust:** `crates/diff/src/patch.rs:255-261` (`widen`, `Direction::Unstage | Direction::Discard`); documented as intended widening in `docs/spec/diff-engine.md:79`.
- **Replay:** confirmed in Rust. `build_patch(Discard, Lines { hunk: 0, lines: &[1] })` produced `@@ -1,3 +1,2 @@\n a\n-c\n-b\n+b\n\ No newline at end of file\n`.
- **User impact:** Medium. Discarding one removed line at EOF of an unterminated file can silently discard other added lines in the same change block (and `app/src/discard.rs` confirmation text counts only the user's pick, not the widened lines).
- **Proposed classification:** spec/policy decision (F2) + invariant → Bend once settled: either amend PRD Law 7 wording to reflect documented EOF widening (`diff-engine.md:79`) and report widened lines in confirmation UI, or refuse unwidenable selections.

### E6. `Layout::place` leaves a lane waiting for `c.id` if a commit lists itself as a parent
- **Law:** E-G3 (`place_clears_placed_commit`: after `place(st, c)`, no lane waits for `c.id`). Holds for all acyclic commits (E-G3b, proved).
- **Tool, status:** Bend, disproved (`refute_g3`).
- **Counterexample:** `place(State{[], 0}, Commit { id: 0, parents: [0], truncated: false })` clears arriving lanes for `0` in Step 2, then Step 3 writes `lanes[0] = Some(Lane { waits_for: 0, color: 0 })`.
- **Rust:** `crates/graph/src/layout.rs:129-174`.
- **Replay:** confirmed in Rust. `layout.lane_targets() == vec![Some(0)]`.
- **User impact:** Negligible in valid git DAGs (SHA-1/SHA-256 commit hashes cannot form cycles), but relevant as a formal precondition for F3 Bend proofs of `Layout::place`.
- **Proposed classification:** invariant → Bend (precondition `c.id ∉ eff_parents(c)` on E-G3b, explicitly documented as part of the DAG contract).

### E7. Duplicate parents in a commit emit duplicate leaving edges and mark a 1-parent commit as `merge = true`
- **Law:** E-G8 (`place_outs_have_no_duplicate_columns`).
- **Tool, status:** Bend, disproved (`refute_g8`).
- **Counterexample:**
  1. `Commit { id: 0, parents: [1, 1], truncated: false }` on empty lanes: Step 3 sets lane 0 to wait for `1` and pushes `Edge { col: 0, color: 0 }`; Step 4 finds lane 0 already waiting for `1` and pushes a second identical `Edge { col: 0, color: 0 }`, with `row.merge = true`.
  2. Furthermore, if `lanes = [Some(0), Some(1)]` before placing `Commit { id: 0, parents: [1, 1] }`, Step 3 sets lane 0 to `1`, so Step 4 joins lane 0 instead of `before`'s lane 1 (contradicting `layout_props.rs:161-165`'s assumption that extra parents join `before.position(p)`).
- **Rust:** `crates/graph/src/layout.rs:155-174` (Step 4 loop), `:188` (`merge: parents.len() > 1`); `crates/shell/src/history.rs:197, 288` passes `commit.parent_ids()` / `info.parent_ids` without deduplicating.
- **Replay:** confirmed in Rust. Both cases produced `merge=true, outs=[Edge { column: 0, color: 0 }, Edge { column: 0, color: 0 }]` (and in case 2 `lanes=[Some(1), Some(1)]`).
- **User impact:** Rare (requires a historical git commit with repeated `parent` headers, which git permits and some old repos contain). Causes duplicate curve drawing on the same column and hollow merge dot for a single distinct parent; does NOT break lane invariants E-G1/G2/G4/G5/G6 (all proved even with duplicate parents!).
- **Proposed classification:** policy / minor invariant → Bend or normalize at boundary (deduplicate `parents` in `Layout::place` or `shell/src/history.rs`, or accept duplicate edges explicitly).

### E8. `Layout` enforces neither uniqueness nor topological order; Law 14 relies on an unchecked caller contract
- **Law:** E-G9 (`layout_walk_valid_unconditional`, PRD law 14: "Every commit appears exactly once in the graph, and every parent edge points to a row below its child").
- **Tool, status:** Bend, disproved (`refute_g9_nontopo`, `refute_g9_dup`).
- **Counterexamples:**
  1. Non-topological input `[Commit(1, []), Commit(0, [1])]`: row 0 places `1`, row 1 places `0` and opens lane 0 waiting for `1` forever (edge points down away from already-placed parent `1`).
  2. Duplicate commit input `[Commit(0, []), Commit(0, [])]`: produces 2 rows for commit `0`.
- **Rust:** `crates/graph/src/layout.rs:98-105` (`push_page`, `place`), `crates/graph/src/lib.rs:8` ("Input contract: commits arrive children first, each id at most once").
- **Replay:** confirmed in Rust. Non-topological: `rows=2, lane_targets=[Some(1)]`. Duplicate: `rows=2`.
- **User impact:** None while `gix` `Sorting::TopoOrder` and `shallow_order` uphold the contract, though `shallow_order` (`crates/shell/src/history.rs:202-228`) relies on `known` being acyclic (a corrupt cyclic history would silently omit commits from `ordered`).
- **Proposed classification:** drop unconditional version; keep E-G1, E-G2, E-G3b, E-G4, E-G5, E-G6, E-G7 as the Bend single-step invariants (Law 14 follows by induction over any duplicate-free topological walk).

## What was missed (unwritten rules)

1. **`TextDiff` does not enforce or record the `build_patch` exact-diff precondition.** `patch.rs:12-14` states that `build_patch` requires `Whitespace::Exact` and `!ignore_blank_lines`, but `TextDiff` only stores `ignore_blank_lines` (not `whitespace`), and `build_patch` checks neither.
2. **Expanding context with `ignore_blank_lines: true` mutates the set of shown changes and desyncs `TextDiff::stats`.** `build_hunks` (`hunks.rs:91`) drops blank-only *groups*; increasing `context` via `hunks_with_context` merges a previously dropped blank change into a neighboring non-blank group, causing it to reappear while `diff.stats` stays fixed at the original `context`. (Replayed in `replay_e3`: `stats.added = 1`, expanded hunk has 2 added lines.)
3. **`app/src/discard.rs` confirmation counts ignore `widen`.** `discard::describe` counts selected lines from `Part`, while `build_patch` may widen a `Discard` selection across all trailing `Added` lines after an `Eol::None` removal (E5).
4. **4 GiB silent empty diff (`DiffNote::InputTooLarge`, `lib.rs:41-51`).** Buffers exceeding `u32::MAX` bytes return empty hunks without an error (so `apply` returns `old`, not `new`).
5. **`Layout` column saturation at `u16::MAX` (`to_column`, `layout.rs:77-80`) and `u32::MAX` edges (`to_u32`, `:82-84`).** Beyond 65,535 simultaneous open lanes, `to_column` saturates to `65535`, which would break E-G4 and E-G6 (`apply` would overwrite lane 65535 and `edges_in` could panic on out-of-bounds if `lanes.len() < 65536`). Unreachable in real repos, but an unwritten bound for F3 conformance.
6. **Truncated merge commits set `row.merge = false` (`layout.rs:141-145, 188`).** Because `parents` is replaced by `&[]` when `commit.truncated == true`, a merge commit sitting on a shallow boundary renders as a normal dot with stub rather than a hollow merge dot.
7. **Stage/Unstage/Discard `widen` order sensitivity.** Because unified hunks list all `Removed` lines before all `Added` lines, `widen` triggers even when a valid interleaving exists (e.g. `old = "a\nb"`, `new = "a\nc\nb\n"`, Discard `-b` or Stage `+c\n` where `"a\nc\nb"` is valid).

## Abstractions and limits

- **Diff algorithm abstraction (`diff.bend`):** Within budget, `diff_text` models common-prefix and common-suffix stripping with a single middle change region rather than full Myers O(ND) middle-snake recursion (`myers.rs`), Histogram anchor search (`histogram.rs`), or indent sliding (`slide.rs`). Full Myers/Histogram/slide equivalence is deferred to F3 or kept in proptest (`crates/diff/tests/laws.rs`).
- **Patch formatting & path quoting:** `diff.bend` models patches as structured `PatchHunk` / `OutLine` values rather than formatted UTF-8 strings; `header_name`, `quote` (`patch.rs:327-369`), and `new file mode` / `deleted file mode` header emission (`patch.rs:148-174`) are not formalized in `diff.bend` (reviewed manually: header emission logic matches `tests/patch.rs`, with no bugs found).
- **Graph arena & checkpoint indexing:** `graph.bend` stores `ins` and `outs` inline on `Row` rather than as `(edges_start, in_count, out_count)` offsets into a flat `Vec<Edge>`, and proves single-step checkpoint replay equivalence (E-G6) rather than `CHECKPOINT = 128` modulo indexing.
- **No `@unsafe`, `def f?`, or foreign code** was used anywhere in `diff.bend`, `graph.bend`, `LAWS.bend`, or `PROOF.bend`.
