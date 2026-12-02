# P19 - Diff & patch data fixes (bug)
Status: in-progress
Depends on: F2
Parallel-safe with: P13, P14, P15a, P15b, P16, P17, P18, P20

## Goal
Fix F1 Area E findings `E1`, `E2`, `E3`, `E4`, `E5`, and `InputTooLarge` per F2 decisions (`R27`–`R31`, Laws 1, 2, 3, 7, and 15) before F3 locks them into Bend conformance tests.

## Tasks
- [ ] Short-circuit `diff_text(a, a, opts)` before `cx.spend` (or in `Err(TooExpensive)`) in `crates/diff/src/lib.rs:69-110` so PRD Law 2 holds even when `2 * len(a) > max_work` (`E1`, `R27`).
- [ ] Replace silent empty hunks for >4 GiB inputs (`DiffNote::InputTooLarge`, `crates/diff/src/lib.rs:41-51`) with an explicit error/unrenderable result so changes are never hidden from pre-push review (`R28`).
- [ ] Record `whitespace` on `TextDiff` and make `build_patch` reject non-exact diffs (`Whitespace != Exact` or `ignore_blank_lines == true`), preventing `Eol::None`/`Eol::Lf` corruption and unapplicable patches (`E3`, `R28`).
- [ ] Make `TextDiff::apply` (`crates/diff/src/apply.rs:54-65`) verify `Context` lines byte-per-byte against base text on exact diffs and align `:11` / `:20-21` comments (`E2`, `R29`).
- [ ] Fix `widen(Stage)` (`crates/diff/src/patch.rs:234-254`) when no same-text twin exists so staging an appended line never deletes an unselected `Eol::None` line (`E4`, Law 15, `R30`).
- [ ] Enforce literal PRD Law 7 in `widen(Discard)` (`crates/diff/src/patch.rs:255-261`, F2 decision `R31`): refuse partial `Eol::None` discard selections that have no valid result without discarding unselected lines (`E5`), and update `docs/spec/diff-engine.md:79` to match.
- [ ] Add regression tests reproducing `E1`, `E2`, `E3`, `E4`, `E5`, and `InputTooLarge` (proven to fail without the fix).

## Definition of Done
- Regression tests for `E1`–`E5` and `InputTooLarge` fail without the fix and pass with it (`cargo test -p diff -p shell`).
- `cargo xtask check --core` passes.

## Out of scope
Graph duplicate-parent visual artifact `E7` (`R33`, dropped). Full Bend reference proofs & function-level conformance (`F3`).

## Handoff notes
- Registered during F2 (`specs/FINDINGS.md`, `specs/CLASSIFICATION.md`: `R27`–`R31`; `docs/DECISIONS.md` 2026-12-02 Law 7 literal, Law 15 new, `R29` `apply` context check).
- Not parallel-safe with `F3` because both work directly on `crates/diff`; ideally completed before `F3`.
