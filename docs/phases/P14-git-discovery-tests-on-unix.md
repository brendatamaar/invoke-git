# P14 - git_discovery tests with Windows paths fail on Unix (bug)
Status: review
Depends on: F0
Parallel-safe with: P13, F1, F3, P15a, P15b, P16, P17, P18, P19, P20

## Goal
`app_folder_match_ignores_case_when_asked` and `the_apps_own_mingit_on_path_is_not_a_system_git` (`crates/shell/tests/git_discovery.rs`) pass on Linux and macOS and keep checking the same behaviour on Windows.

## Tasks
- [x] Confirm the cause: `path_var` (`crates/shell/tests/git_discovery.rs:117`) calls `std::env::join_paths` on Windows paths such as `C:/Apps/Invoke Git`; on Unix `join_paths` rejects any entry containing `:`, so the test panics with `JoinPathsError` before checking anything.
- [x] Fix the tests so they check the same behaviour on every platform. For example, build the Windows-shaped paths only on Windows and use colon-free paths elsewhere, or build the PATH value without `join_paths` where the code under test allows it. Keep the case-insensitive match covered on Windows.
- [x] Check whether these tests have failed on Linux and macOS CI since `74fd451` (P11). If CI is green, explain the difference in Handoff notes.

## Definition of Done
- `cargo test -p shell --test git_discovery` passes on Linux.
- `cargo xtask check --core` passes (together with P13).
- Each changed test is shown to fail once on a planted bug in `crates/shell/src/git_discovery.rs`.

## Out of scope
Changing the discovery logic itself (P11), unless the confirmed cause requires it; the worktree pointer bug (P13).

## Handoff notes
- Found during F0 (`docs/phases/F0-verification-foundation.md`): fails on every Linux run on this VPS; test code unchanged since P11.
- **2026-12-03 (fixed → `review`):**
  - Confirmed `std::env::join_paths` panicked with `JoinPathsError` on Unix due to `:` in `C:/...` paths (`git_discovery.rs:117`).
  - Updated both tests in `crates/shell/tests/git_discovery.rs` to use `C:/...` paths under `#[cfg(windows)]` and colon-free `/Apps/Invoke Git` / `/APPS/INVOKE GIT/mingit/cmd` / `/usr/local/bin` paths under `#[cfg(not(windows))]`, keeping both case-insensitive (`true`) and case-sensitive (`false`) coverage active on every OS.
  - Planted bugs in `crates/shell/src/git_discovery.rs`: disabling the `app_key` filter failed `the_apps_own_mingit_on_path_is_not_a_system_git`; disabling `if case_insensitive` failed `app_folder_match_ignores_case_when_asked`; both reverted.
  - CI history: `Core (ubuntu-latest)` has been failing consistently on pushes since P10/P11 (cancelling `Core (macos-latest)` via fail-fast).
