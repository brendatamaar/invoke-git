# P19 - Diff & patch data fixes (bug)
Status: review
Depends on: F2
Parallel-safe with: P13, P14, P15a, P15b, P16, P17, P18, P20

## Goal
Fix F1 Area E findings `E1`, `E2`, `E3`, `E4`, `E5`, and `InputTooLarge` per F2 decisions (`R27`–`R31`, Laws 1, 2, 3, 7, and 15) before F3 locks them into Bend conformance tests.

## Tasks
- [x] Short-circuit `diff_text(a, a, opts)` before `cx.spend` (or in `Err(TooExpensive)`) in `crates/diff/src/lib.rs:69-110` so PRD Law 2 holds even when `2 * len(a) > max_work` (`E1`, `R27`).
- [x] Replace silent empty hunks for >4 GiB inputs (`DiffNote::InputTooLarge`, `crates/diff/src/lib.rs:41-51`) with an explicit error/unrenderable result so changes are never hidden from pre-push review (`R28`).
- [x] Record `whitespace` on `TextDiff` and make `build_patch` reject non-exact diffs (`Whitespace != Exact` or `ignore_blank_lines == true`), preventing `Eol::None`/`Eol::Lf` corruption and unapplicable patches (`E3`, `R28`).
- [x] Make `TextDiff::apply` (`crates/diff/src/apply.rs:54-65`) verify `Context` lines byte-per-byte against base text on exact diffs and align `:11` / `:20-21` comments (`E2`, `R29`).
- [x] Fix `widen(Stage)` (`crates/diff/src/patch.rs:234-254`) when no same-text twin exists so staging an appended line never deletes an unselected `Eol::None` line (`E4`, Law 15, `R30`).
- [x] Enforce literal PRD Law 7 in `widen(Discard)` (`crates/diff/src/patch.rs:255-261`, F2 decision `R31`): refuse partial `Eol::None` discard selections that have no valid result without discarding unselected lines (`E5`), and update `docs/spec/diff-engine.md:79` to match.
- [x] Add regression tests reproducing `E1`, `E2`, `E3`, `E4`, `E5`, and `InputTooLarge` (proven to fail without the fix).

## Definition of Done
- Regression tests for `E1`–`E5` and `InputTooLarge` fail without the fix and pass with it (`cargo test -p diff -p shell`).
- `cargo xtask check --core` passes.

## Out of scope
Graph duplicate-parent visual artifact `E7` (`R33`, dropped). Full Bend reference proofs & function-level conformance (`F3`).

## Handoff notes
- Registered during F2 (`specs/FINDINGS.md`, `specs/CLASSIFICATION.md`: `R27`–`R31`; `docs/DECISIONS.md` 2026-12-02 Law 7 literal, Law 15 new, `R29` `apply` context check).
- **Pre-fix failure proof:** All 6 regression tests (`p19_input_too_large_is_not_silently_empty`, `p19_e1_identical_text_is_empty_even_above_max_work`, `p19_e2_apply_rejects_mismatched_context_line`, `p19_e3_build_patch_rejects_non_exact_diffs`, `p19_e4_staging_appended_line_without_twin_never_deletes_unselected_eof_line`, `p19_e5_discarding_eof_removal_with_unselected_additions_is_refused`) failed before the fixes and pass after (`cargo test -p diff`: 60/60; `cargo test -p shell --test staging --test discard`: 57/57).
- **Core verification:** `cargo xtask check --core` passed `fmt`, `clippy -D warnings`, `askpass`, `core`, `diff`, `graph`, `highlight`, and `harness` (including 256 `model_based_sequences`), stopping only at the pre-existing Linux `P13` test in `advanced_repos`. `cargo test -p shell -p tokens -p xtask --no-fail-fast` confirmed all remaining core tests pass except the 3 pre-existing Linux `P13`/`P14` failures (`linked_worktree_with_relative_git_file_pointer_is_discovered_independently`, `app_folder_match_ignores_case_when_asked`, `the_apps_own_mingit_on_path_is_not_a_system_git`).
- **Cross-review (Claude Opus 5.5, no blockers):** tightened `header_counts_match_the_body` to fail on any `PatchError` other than `UnexpressibleSelection`, and tightened the widened-stage Law 15 assertion in `line_selection_gives_exactly_the_selected_change` to compare byte-for-byte against the widened oracle.
- **Notes for F3 / follow-up (out of P19 scope):**
  - `try_diff_text` / `diff_text` check the `u32::MAX` byte limit before the `old == new` short-circuit (`R28` >4 GiB precondition on Law 2); match this order in F3 Bend reference models.
  - `Direction::Unstage` retains documented `Eol::None` widening (`docs/spec/diff-engine.md:81`, index-only, worktree untouched); Law 15 guards `Stage` and Law 7 guards `Discard`.
  - UX follow-up: `crates/app/src/staging.rs:90` currently maps `PatchError` to `None`, so refused E4/E5 line selections are safe (no data loss) but show no user notice in the UI (`crates/app/src/repo_view.rs:1096-1112`). Surface a local notice in a Windows UI follow-up (e.g., `P20` or UI pass).
- **Windows verification checklist (headless Linux did not compile `ui`/`app`):**
  - [ ] Run `cargo xtask check` on Windows to verify `crates/ui/src/diff_view.rs:1078` (`DiffNote::InputTooLarge` banner arm) and `crates/app` compile and pass all tests.
  - [ ] Confirm `DiffView` still shows the `TooExpensive` banner on budget-exceeded diffs and never shows `"No differences"` for `DiffNote::InputTooLarge`.
