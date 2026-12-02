# P20 - Notice & banner lifecycle fixes (bug)
Status: todo
Depends on: F2
Parallel-safe with: P13, P14, P15a, P15b, P16, P17, P18, P19, F3

## Goal
Fix F1 Area C findings `C1`, `C2`, and `C3` (plus optional `C4`): clear `Notice::ReadFailed` when reads recover, scope each Dismiss button to its own banner, and ensure lasting read failures are not shadowed by a stuck error or cleared by unrelated panel actions.

## Tasks
- [ ] Clear `Notice::ReadFailed` on a successful newest read in `crates/core/src/step.rs::apply_read` (`:603-623`) so recovered transient read failures do not trigger a permanent error banner (`C1`, `R23`).
- [ ] Separate `RepoView::dismiss` (`crates/app/src/repo_view.rs:1316-1324`) so clicking Dismiss on the success banner (`:1702-1704`) only clears the success banner and never clears an unread `stuck` error (`C2`, `R24`).
- [ ] Define and implement banner precedence between `stuck` errors and lasting `ReadFailed` in `crates/app/src/repo_view.rs:1365-1380`, and stop `BranchPanel::deliver` / `CommitBox::commit` from wiping `Notice::ReadFailed` while `freshness == Failed` (`C3`, `R23`, `R24`).
- [ ] Optional: keep `success_hovered` in `show_success` when a second success banner replaces one under the pointer (`C4`, `crates/app/src/repo_view.rs:1278-1283`).
- [ ] Add core regression tests for `C1` (and core notice behavior of `C3`) proven to fail without the fix, plus a Windows verification checklist for `crates/app` UI banners (`C2`, `C3`, `C4`).

## Definition of Done
- Core regression tests for `C1` (and core half of `C3`) fail without the fix and pass with it (`cargo test -p invoke-core`).
- `cargo xtask check --core` passes.
- Windows manual verification checklist recorded in Handoff notes for `C2`, `C3`, `C4` (headless Linux cannot build `crates/app`).

## Out of scope
Hunk `StaleDiff` queue gating (`P15b`). Force-push confirmation (`M2-1`: PRD Law 10 kept as "last fetched" per F2 decision).

## Handoff notes
- Registered during F2 (`specs/FINDINGS.md`, `specs/CLASSIFICATION.md`: `R23`, `R24`).
