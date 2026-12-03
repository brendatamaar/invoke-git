# P20 - Notice & banner lifecycle fixes (bug)
Status: review
Depends on: F2
Parallel-safe with: P13, P14, P15a, P15b, P16, P17, P18, P19, F3

## Goal
Fix F1 Area C findings `C1`, `C2`, and `C3` (plus optional `C4`): clear `Notice::ReadFailed` when reads recover, scope each Dismiss button to its own banner, and ensure lasting read failures are not shadowed by a stuck error or cleared by unrelated panel actions.

## Tasks
- [x] Clear `Notice::ReadFailed` on a successful newest read in `crates/core/src/step.rs::apply_read` (`:603-623`) so recovered transient read failures do not trigger a permanent error banner (`C1`, `R23`).
- [x] Separate `RepoView::dismiss` (`crates/app/src/repo_view.rs:1316-1324`) so clicking Dismiss on the success banner (`:1702-1704`) only clears the success banner and never clears an unread `stuck` error (`C2`, `R24`).
- [x] Define and implement banner precedence between `stuck` errors and lasting `ReadFailed` in `crates/app/src/repo_view.rs:1365-1380`, and stop `BranchPanel::deliver` / `CommitBox::commit` from wiping `Notice::ReadFailed` while `freshness == Failed` (`C3`, `R23`, `R24`).
- [x] Optional: keep `success_hovered` in `show_success` when a second success banner replaces one under the pointer (`C4`, `crates/app/src/repo_view.rs:1278-1283`).
- [x] Add core regression tests for `C1` (and core notice behavior of `C3`) proven to fail without the fix, plus a Windows verification checklist for `crates/app` UI banners (`C2`, `C3`, `C4`).

## Definition of Done
- Core regression tests for `C1` (and core half of `C3`) fail without the fix and pass with it (`cargo test -p invoke-core`).
- `cargo xtask check --core` passes.
- Windows manual verification checklist recorded in Handoff notes for `C2`, `C3`, `C4` (headless Linux cannot build `crates/app`).

## Out of scope
Hunk `StaleDiff` queue gating (`P15b`). Force-push confirmation (`M2-1`: PRD Law 10 kept as "last fetched" per F2 decision).

## Handoff notes
- Registered during F2 (`specs/FINDINGS.md`, `specs/CLASSIFICATION.md`: `R23`, `R24`).
- **2026-12-03 (fixed → `review`):**
  - `C1` (`crates/core/src/step.rs::apply_read`): when `read >= latest` marks `freshness = Freshness::Fresh`, `Notice::ReadFailed` is cleared while unrelated notices (`Refused`, `OpEnded`) stay untouched.
  - `C2` (`crates/app/src/repo_view.rs`): split `RepoView::dismiss` into `dismiss_stuck`, `dismiss_read_failed`, and `dismiss_success`; clicking `"success-dismiss"` only clears the success banner and never touches `stuck` or `read_failed_notice`.
  - `C3` (`crates/app/src/{repo_view,branch_panel,commit_box,reflog_pane}.rs`): tracked `read_failed_notice` + `read_failed_details` separately from `stuck` and rendered the lasting read-failure banner in its own slot above `stuck` (cleared on `Freshness::Fresh` or `"dismiss-read-failed"`); stopped `BranchPanel::deliver`, `CommitBox::commit`, and `ReflogPane::confirm_recovery` from sending `Event::NoticeDismissed` while `freshness == Failed` or `notice == ReadFailed`.
  - `C4` (`crates/app/src/repo_view.rs::show_success`): preserved `success_hovered` and kept `success_timer = None` when a new success banner replaces one already hovered under the pointer.
  - Core regression tests in `crates/core/tests/step_props.rs`: `read_failed_notice_clears_on_recovery_and_survives_pending_retry` and proptest `fresh_state_never_keeps_read_failed_notice` (both proven to fail on planted revert of `apply_read` and pass with the fix).
  - **Cross-family review (Claude Opus 5.5, read-only):** verdict `minor`, zero Windows compile blockers across combined `crates/app` changes (`P15a`+`P15b`+`P17`+`P20`). Fixed both minor findings: (1) narrowed the `NoticeDismissed` guard in `branch_panel.rs`/`commit_box.rs`/`reflog_pane.rs` to check only `Notice::ReadFailed` so repeated non-`ReadFailed` refusals while reads fail still re-trigger `stuck`; (2) added a dedicated `"dismiss-local-notice"` button on `local_notice` in `repo_view.rs`.
  - **Windows manual verification checklist (`crates/app`, not built on headless Linux):**
    - [ ] `cargo check -p app` / `cargo xtask check` builds cleanly on Windows with zero warnings (check `repo_view.rs`, `branch_panel.rs`, `commit_box.rs`, `reflog_pane.rs`).
    - [ ] `C1`: trigger a brief read failure that recovers within 2 s (e.g. momentary permission/lock); confirm no permanent "repository could not be read" banner appears after recovery.
    - [ ] `C2`: trigger a refusal (`stuck` error banner) while a Fetch succeeds (both banners visible); click Dismiss on the success banner and confirm the unread refusal banner remains on screen.
    - [ ] `C3`: keep reads failing for > 2 s while a `stuck` refusal is on screen; confirm the lasting read-failure banner appears above `stuck` (not hidden), and clicking a branch/commit/reflog action does not clear it; dismissing either banner leaves the other intact.
    - [ ] `C4`: hover the pointer over a success banner and trigger a second network op that finishes within 5 s; confirm the updated success banner stays visible while the pointer remains over it and dismisses 5 s after the pointer leaves.
