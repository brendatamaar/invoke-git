# Spec — Verification

The shared brief for all verification work is `specs/BRIEF.md`; this document is the reference that the phases F0–F6 (`docs/PLAN.md`) keep up to date.

## Layers

The app is Rust. Five layers check it; Quint and Bend never run the app, and the conformance and integration tests are never removed or weakened in the name of formal verification.

**Quint (models, `specs/quint/`).** Models the policies and interleavings: when a decision function is called, the order between actors (user, watcher, outside git process, write queue), retry, cancel, rebase and conflict flows, and notices. `quint run` simulates random executions against each model's invariants; `quint verify` checks them exhaustively. A model says nothing about data functions (diff, patch, lanes) or about what git writes to disk, and it only covers the Rust code its coverage record names.

**Bend (laws, proofs, references, `specs/bend/`).** Holds the invariants: data functions with a sharp specification (diff, patch, hunk, end-of-file marker, lane placement) and one-step decision functions (for every input, the decision meets the invariant, for example "a write is accepted only when the expected state equals disk and no foreign lock is held"). Laws live in `LAWS.bend`, proofs in `PROOF.bend`, and references are Bend functions run as the source of truth by the conformance tests. A guarantee comes only from `bend PROOF.bend --verdict`. Bend says nothing about interleavings, and runs on Linux only.

**Function-level conformance test.** A Rust function and its Bend reference get the same inputs and must give the same output. It checks that the shipped code is the function that was proved; it does not check sequences, IO, or git.

**Sequence-level conformance test (`crates/harness`).** Generated sequences of user and outside actions run on the real core and shell. Repo contents (index, worktree, refs, objects) are compared with a plain-git twin, the oracle; the app's decisions (`R01`–`R06`, `R10`, and Law 15 partial staging) are compared with the Bend reference (`specs/bend/decisions/`, Linux only); the abstract trace is checked against the Quint models through `quint compile --target tlaplus` + TLC `v1.8.0` (`cargo xtask trace-check`, F5); and rare interleaving traces extracted from the Quint models (`specs/quint/replay/traces/`, 20 regression traces across Models 1–5) are replayed back onto the real core and shell (`cargo test -p harness --test model_replay`, F6) using the opt-in `trace-probe` `StepHook` seam and judged simultaneously by the twin git oracle, the Bend reference, and per-step ITF model state comparison. It does not cover the UI, forge APIs, or git's own internals.

**Integration test.** Specific scenarios in a real environment: git, the filesystem, the watcher, outside processes, cancel at chosen points, and mock servers (local bare remotes, forge HTTP). It checks what the other layers cannot reach, one scenario at a time.

## Vocabulary

| Term | Meaning |
| --- | --- |
| model | A Quint spec |
| law | A behaviour rule. Prose in the PRD, formal in `LAWS.bend` |
| proof | A proof in `PROOF.bend` |
| reference | A Bend function run as the source of truth |
| oracle | Real git as the source of truth for concrete repo contents |
| twin | A plain git repo that receives the same actions |
| conformance test | Real code checked against a reference, oracle or model, at function level or sequence level |
| integration test | A specific scenario in a real environment |
| rule | An architecture rule in `AGENTS.md` |
| invariant | A rule that almost never changes, proved in Bend |
| policy | Behaviour that can still change, modelled in Quint |

Crate names such as `crates/harness` appear only as names or paths, never as a verification term.

## Laws mapped to tests

Each of the PRD's 15 laws has exactly one owning test (or a `Pending` placeholder naming its target phase); a law is done when its test runs in CI and has caught at least one planted bug.

| Law | Property | Test kind | Module |
| --- | --- | --- | --- |
| 1 | `apply(diff(a, b), a) == b` | Bend proof + function-level conformance (incl. `apply` parity, R29) | diff |
| 2 | `diff(a, a)` is empty | Bend proof + function-level conformance (incl. over-budget E1) | diff |
| 3 | Hunk line numbers map to real lines | Bend proof + function-level conformance (incl. `hunks_with_context`) | diff |
| 4 | Staging never changes the worktree file | sequence-level conformance, twin git + Bend write-guard reference (`R01`, `R02`) | core + shell |
| 5 | Staging every hunk makes index = worktree | sequence-level conformance, twin git + Bend write-guard reference (`R01`, `R02`) | core + shell |
| 6 | Stage then unstage restores the index | sequence-level conformance, twin git + Bend write-guard reference (`R01`, `R02`) | core + shell |
| 7 | Discard changes only selected lines | Bend proof + function-level conformance (diff) + real git proptest (shell) + Bend discard guard (`R01e`) | diff + shell |
| 8 | Undo restores refs and index exactly | sequence-level conformance, twin git (contents) + Bend decision reference (`R02`, `R03`, `R04`) | core + shell |
| 9 | No untargeted branch moves | sequence-level conformance, twin git (contents) + Bend decision reference (`R01e`, `R03`, `R05`) | core + shell |
| 10 | Force push only with lease on last fetched value | unit test on command building + integration test with a local bare remote + Bend decision reference (`R06`) | core + shell |
| 11 | App state = state derived from disk | sequence-level conformance, with external git commands mixed in | core + shell |
| 12 | No write while another process holds `index.lock` | integration test + Bend decision reference (`R01`, `R02`) + Quint model | core + shell |
| 13 | Cancel leaves repo unchanged or resumable | integration test + Bend decision reference (`R04`, `R10`) + Quint model | core + shell |
| 14 | Every commit placed once, edges point down | Bend proof + function-level conformance, random DAGs | graph |
| 15 | Partial staging changes only selected lines in the index, never deleting unselected lines | Bend proof + sequence-level conformance owner (`decision_conformance.rs`) + function-level conformance (`also`, F3) + twin git | diff + core + shell |

"Caught a planted bug" means: break the code on purpose (for example drop the end-of-file marker in patch building) and confirm the test fails. This proves each test can fail. The owning tests are registered in `crates/harness/src/laws.rs` and checked by `cargo test -p harness --test laws_registry`.

## Reference per law

What each law is checked against (`specs/BRIEF.md`, "Acuan"): a Bend reference for data functions and decisions, the git oracle (twin) for concrete repo contents, and the Quint models through bidirectional trace validation (F5) and model-to-code replay (F6) for ordering and policy. "Now" is the state after F6 (all 4 verification layers active end-to-end); "target" is reached in the phase named.

| Law | Now | Target |
| --- | --- | --- |
| Law 1 | Bend proof (`specs/bend/diff/PROOF.bend`: `law1_apply_sound`, `law1_ref_diff_witness`) + function-level conformance (`crates/diff/tests/conformance.rs::law_1_apply_diff_gives_new_text_per_bend`, incl. `TextDiff::apply` parity R29); direct proptest removed in F3; `InputTooLarge` (>4 GiB) unit-tested in `crates/diff/src/lib.rs::p19_input_too_large_is_not_silently_empty` | Reached (F3) |
| Law 2 | Bend proof (`specs/bend/diff/PROOF.bend`: `law2_ref_diff_of_same_text_is_empty`, `law2_diff_eq_is_equality`) + function-level conformance (`crates/diff/tests/conformance.rs::law_2_diff_of_same_text_is_empty_per_bend`, incl. `max_work` smaller than input, R27); direct proptest removed in F3 | Reached (F3) |
| Law 3 | Bend proof (`specs/bend/diff/PROOF.bend`: `law3_check_hunks_sound`, `law3_ref_diff_witness`) + function-level conformance (`crates/diff/tests/conformance.rs::law_3_hunk_numbers_map_to_real_lines_per_bend`, incl. `hunks_with_context` and `TooExpensive`); direct proptest removed in F3; non-exact `build_patch` refusal unit-tested in P19 | Reached (F3) |
| Law 4 | twin git oracle (contents) + Bend decision reference for the write guard (`specs/bend/decisions/`: `R01`, `R02`) and staging patch (`R30`, F3/F4) | Reached (F4) |
| Law 5 | twin git oracle (contents) + Bend decision reference for the write guard (`R01`, `R02`) and staging patch (`R30`, F3/F4) | Reached (F4) |
| Law 6 | twin git oracle (contents) + Bend decision reference for the write guard (`R01`, `R02`) and stage/unstage patch (`R30`, `R31`, F3/F4) | Reached (F4) |
| Law 7 | Diff side: Bend proof (`specs/bend/diff/PROOF.bend`: `law7_patch_result_sound`) + function-level conformance (`crates/diff/tests/conformance.rs::law_7_discard_patch_matches_the_bend_reference`, literal Law 7 `UnexpressibleSelection` parity R31); shell side: real git (`crates/shell/tests/discard.rs`) + twin + Bend discard guard (`R01e`); `patch.rs` unit proptests kept for fast cross-platform coverage | Reached (F3/F4) |
| Law 8 | twin git oracle (contents, byte+mtime undo restore and entry flags) + Bend proof and decision reference (`specs/bend/decisions/`: `R02` `index_id`, `R03a/b/c/d` `undo_plan`/`undo_replay`/`entry_ok`/`next_after_index`, `R04a/b` `shell_report`/`finish_undo`); hand-written undo decision model removed from `crates/harness/src/world.rs` in F4 | Reached (F4) |
| Law 9 | twin git oracle (contents) + Bend proof and decision reference (`specs/bend/decisions/`: `R01e` `refs_ok`, `R03a` `undo_restores_recorded`, `R05a/b` `plan_control`/`rebase_check`) | Reached (F4) |
| Law 10 | unit test on push argument building (`crates/shell/src/git.rs`) + integration test with local bare remote + Bend proof and decision reference (`specs/bend/decisions/`: `R06a/b/c` `request_push`/`dispatch_push`/`push_argv`) + Model 2 (`fetch_vs_local`, `R07`, aligned to PRD) simulated, verified (10 steps) and trace-validated (F5) | Reached (F5) |
| Law 11 | fresh read from disk compared with the app's `RepoState` after every step + Model 1 (`refresh_vs_user`), `explore/rebase_flow`, and Model 5 (`notices_core`) trace-validated (F5) and replayed (`model_replay`, F6, incl. split-read lock appearance) | Reached (F6) |
| Law 12 | integration test + Bend decision reference (`specs/bend/decisions/`: `R01a–e` `execute_prechecks`, `R02` `index_id`) + Model 1 (`refresh_vs_user`, `R09`, `R12`, `R13`) simulated, verified (2 steps), trace-validated (F5), and replayed (`model_replay`, F6, incl. check-to-acquire outside writes & stale-lock serialization) | Reached (F6) |
| Law 13 | integration test (`crates/shell/tests/runner.rs`) + Bend decision reference (`specs/bend/decisions/`: `R10` `may_kill`/`cancel`, `R04a/b` `shell_report`/`finish_undo`) + Model 3 (`cancel`, `R11`: lost-race completion reports `Succeeded`) simulated, verified (10 steps), trace-validated (F5), and replayed (`model_replay`, F6, Unix hooks) | Reached (F6) |
| Law 14 | Bend proof (`specs/bend/graph/PROOF.bend`: `check_layout_is_sound`, `reference_is_accepted`, `wire_round_trip`) + function-level conformance (`crates/graph/tests/conformance.rs::law_14_every_commit_placed_once_edges_point_down_per_bend`, with column & colour canaries, distinct-colour coverage, and Rust frame read-back); direct proptest removed in F3 | Reached (F3) |
| Law 15 | Sequence-level conformance owner (`crates/harness/tests/decision_conformance.rs::law_15_partial_staging_changes_only_selected_lines`, judged by `specs/bend/diff/REF.bend` `expected` via `specs/bend/decisions/RUN.bend` + twin git) + function-level conformance (`crates/diff/tests/conformance.rs::law_15_stage_and_unstage_patches_match_the_bend_reference`, `also`) | Reached (F4) |

**Bend targets** (the functions where a bug corrupts data; before F0 they were planned as bounded proofs):

| Function | Property | Status |
| --- | --- | --- |
| Hunk header recount (`crates/diff/src/patch.rs`, `build_patch`) | Header lengths always equal the counted `+`, `-` and context lines (`R30`) | active (F3: `specs/bend/diff/`) |
| Selection → patch rewrite (`crates/diff/src/patch.rs`, `build_patch`) | Output patch applied to the source gives exactly the selected change (`R30`, `R31`, Laws 7 & 15) | active (F3: `specs/bend/diff/`) |
| End-of-file marker handling (`Eol` in `crates/diff/src/model.rs`) | `Eol::None` survives stage, unstage and discard without deleting unselected lines (`R30`, `R31`) | active (F3: `specs/bend/diff/`) |
| Exact diff, `InputTooLarge` & `TextDiff::apply` (`crates/diff/src/{lib,hunks,apply,patch}.rs`) | `diff(a, a)` empty past `max_work` (`R27`), explicit `InputTooLarge` & `build_patch` exact precondition (`R28`), `apply` checks `Context` (`R29`) | active (F3: `specs/bend/diff/`, `InputTooLarge` unit test) |
| Lane placement step (`crates/graph/src/layout.rs`, `place`, `apply`) | No lane holds two commits; every parent of a placed commit stays waited for until placed (`R32`, Law 14) | active (F3: `specs/bend/graph/`) |
| One-step decision invariants (`crates/core/src/{step,undo,conflict,ops}.rs`, `crates/shell/src/{precondition,undo,discard,runner,rebase,git}.rs`) | Write prechecks (`R01`), `index_id` soundness incl. `skipHash` (`R02`), undo plan/replay/decode and the index the next undo point expects after an undo (`R03`), cancel/undo retention (`R04`), conflict/rebase origin control (`R05`), force-with-lease push (`R06`), non-killable requests (`R10`) | active (F4: `specs/bend/decisions/`) |

## Bend ↔ Quint map

A Quint action that relies on a decision proved in Bend is listed here, so the two never model the same thing. Proofs landed in F4 (`specs/bend/decisions/PROOF.bend`); trace validation landed in F5 (`cargo xtask trace-check`).

| Quint action | Model | Bend decision function it relies on | Status |
| --- | --- | --- | --- |
| `shCheckLock`, `shCheckValues`, `shCheckRefs`, `shAcquire`, `shVerify`, `shInstall` | `specs/quint/refresh_vs_user.qnt` (Model 1) | `lock_free` (`R01a`), `values` (`R01b`), `acquire` (`R01c`), `refs_ok` (`R01e`), `index_id` (`R02`) | active (F4 + F5 + F6) |
| `coreOpFinished` (retry) | `specs/quint/refresh_vs_user.qnt` (Model 1), `specs/quint/notices_core.qnt` (Model 5) | `execute_prechecks` (`R01`): second attempt still passes prechecks; retry ceiling itself is policy `R14` | active (F4 + F5 + F6) |
| `shRebaseCheck`, `shSequencerRecheck`, `shellCheck`, `shellRecheck` | `specs/quint/refresh_vs_user.qnt` (Model 1), `specs/quint/rebase_flow.qnt` (Model 4) | `lock_free`/`values` (`R01a/b`), `rebase_check` (`R05b`) | active (F4 + F5 + F6) |
| `userContinue`, `userSkip`, `userAbort`, `userRebaseCancel` | `specs/quint/rebase_flow.qnt` (Model 4) | `plan_control` (`R05a`: `check_operation` + gates) | active (F4 + F5 + F6) |
| `userRequestPush` / `userForcePush` | `specs/quint/fetch_vs_local.qnt` (Model 2), `specs/quint/rebase_flow.qnt` (Model 4) | `request_push` (`R06a`), `dispatch_push` (`R06b`), `push_argv` (`R06c`) | active (F4 + F5 + F6) |
| `userCancel`, `shellCheckCancel` | `specs/quint/cancel.qnt` (Model 3) | `may_kill`, `cancel` (`R10`) | active (F4 + F5) |
| `shellOutcome`, `coreOpFinished` (undo `UPruned`/`UKept`) | `specs/quint/cancel.qnt` (Model 3) | `shell_report` (`R04a`) + `finish_undo` (`R04b`) | active (F4 + F5) |
| — (no Quint action) | sequence-level conformance undo step (`crates/harness`) | `undo_plan`, `undo_replay`, `entry_ok`, `next_after_index` (`R03a/b/c/d`), `index_id` (`R02`) | active (F4; `R03d` 2026-12-31) |

## Change control

- A law in Bend and a law in the PRD change only with the user's explicit approval. `docs/DECISIONS.md` records the old wording, the new wording, the reason, and the evidence (commit, test, or discussion).
- A Quint model may be updated to match the code again, but its invariants change only when their intent changes on purpose, with evidence and a `docs/DECISIONS.md` entry.
- Every Quint model and every Bend law carries a coverage record at the head of its file (next section).
- Every phase that changes covered code runs maintenance for that coverage: read the changes since the sync commit, update from the code, re-run, then give the status `in sync`, `updated`, `bug`, or `blocked`. The sync commit moves only after the match is confirmed.
- Changes to models, laws, and references are committed separately from product code changes.
- Never weaken a law, a model, or a reference to make a check pass; a finding stays a finding, reported with its counterexample after it has been replayed step by step on the real code.

## Coverage records

Format, as a comment at the head of each `specs/quint/*.qnt` and each Bend law file:

```text
covers: <Rust file> (<function or type>), ...
sync: <commit at which the model or reference was confirmed to match the code> | unconfirmed
```

| Spec | covers | sync | Maintenance status (P22) |
| --- | --- | --- | --- |
| `specs/bend/diff/` (F3) | `crates/diff/src/{lib,lines,hunks,apply,patch,model}.rs` (`diff_text`, `TextDiff::apply`, `hunks_with_context`, `build_patch`, `Eol`) | `6f0774d` | `in sync` (`PROOF.bend --verdict`: `ALL PROOFS CHECK`) |
| `specs/bend/graph/` (F3) | `crates/graph/src/layout.rs` (`Layout::place`, `Layout::apply`) | `6f0774d` | `in sync` (`PROOF.bend --verdict`: `ALL PROOFS CHECK`) |
| `specs/bend/decisions/` (F4) | `crates/core/src/{step,undo,undo_codec,conflict,ops}.rs`, `crates/shell/src/{precondition,undo,discard,runner,rebase,git}.rs` (`R01`–`R06`, `R10`, Law 15) | `6f0774d` | `in sync` (`PROOF.bend --verdict`: `ALL PROOFS CHECK`). `R03d` (`undo.rs` `next_after_index`, `step.rs` `settle_undo`) added on 2026-12-31 from the code of that change; `R01` `prechecks_patch_index` also requires `HEAD` since `3d74ed5`; the sync commit of the rest is not moved by either |
| `specs/quint/refresh_vs_user.qnt` (Model 1) | `crates/core/src/{step,state}.rs`, `crates/shell/src/{read,undo,precondition,runner,staging,discard,rebase}.rs`, `crates/app/src/session.rs` | `6f0774d` | `in sync` (`F5-1` closed in P22; `DiscardPatch` promoted into `collisionNeverClassedBug`). The `PatchStage` `HEAD` guard (`shAcquire`, `shVerify`) follows `3d74ed5`; the sync commit of the rest is not moved by it |
| `specs/quint/fetch_vs_local.qnt` (Model 2) | `crates/core/src/{step,ops}.rs` (`request_push`, `Fetch`, `Lease`), `crates/shell/src/git.rs` (`--force-with-lease`), `crates/shell/src/runner.rs` | `6f0774d` | `in sync` |
| `specs/quint/cancel.qnt` (Model 3) | `crates/core/src/{step,ops}.rs` (`cancel`, `may_kill`, `finish_undo`), `crates/shell/src/{runner,tree}.rs` (`Control::cancel`, `wait`, `landed`) | `6f0774d` | `in sync` (Unix; `F5-3` & `B-C5` code closed in P22; Windows native check on P12 checklist) |
| `specs/quint/rebase_flow.qnt` (Model 4, CI) | `crates/core/src/{step,conflict,state}.rs` (`RebaseState`, `Operation::Rebase.origin`, `RebaseCancelRequested`), `crates/shell/src/{rebase,runner,read}.rs` | `6f0774d` | `in sync` (promoted to CI in P22 per `DECISIONS.md` 2026-12-08; `strict_law10NoPushWhileRebasing` kept) |
| `specs/quint/notices_core.qnt` (Model 5 core) | `crates/core/src/{step,state}.rs` (`Notice`, `OpQueue::retry`, `lock_removal`, `ReadFailed` recovery) | `6f0774d` | `in sync` |
| `specs/quint/notices.qnt` (Model 5 full) | `crates/core/src/{step,state}.rs` + `crates/app/src/{repo_view,sync}.rs` (P20 `C1`–`C4` banner & hover lifecycle) | unconfirmed (UI on Windows) | `blocked` (GPUI `crates/app` cannot build/run on headless Linux; 10k×30 sim passes) |

All three Bend proof areas and all five core/shell Quint models (`refresh_vs_user`, `fetch_vs_local`, `cancel`, `rebase_flow`, `notices_core`) are confirmed `in sync` at `6f0774d` in P22. `notices.qnt` stays `unconfirmed` (`blocked`) until its `crates/app` banner UI is verified on Windows.

## Quint models

Quint models the concurrent policies and interleavings (`specs/CLASSIFICATION.md`). CI simulates every `specs/quint/*.qnt` model on push (`.github/workflows/quint.yml`, `quint run --max-samples 10000 --max-steps 30`), and `cargo xtask quint-check` (Linux; in CI on pull requests, `.github/workflows/quint-check.yml`) runs both TLC trace validation (`cargo xtask trace-check`) and bounded exhaustive `quint verify` (`cargo xtask quint-verify`, Apalache `0.47.2`, OpenJDK 17). Approved `docs/DECISIONS.md` trade-offs are reflected in `allInvariants` while stricter properties remain named `strict_*`; unapproved bugs are never weakened (`docs/DECISIONS.md` 2026-12-07 Q3).

**Model 1 — refresh vs user action** (`specs/quint/refresh_vs_user.qnt`, wrapper `RefreshTrace.tla`)

- Actors: user (per-kind write requests, cancel queued, stale-lock removal, refresh), watcher, core (`step` + `dispatch`), shell (2-step read, undo snapshot, per-kind precondition/lock/git/verify/install/release steps), outside git & editor
- Invariants (`allInvariants`): Law 12 (`noWriteUnderForeignLock` for `.git` writes), `neverClobbersLock`, `retryAtMostOnce`, `runningMatches`, Law 11 (`snapshotIsDisk`), P15b `collisionNeverClassedBug` (`FileStage`/`PatchStage`), `lockedWritesApplyOnExpectedState`, `progressIfQuietGated`
- Verified: `quint run` 10,000 × 30, `quint verify` 2 steps, TLC trace validation (`trace-check`)

**Model 2 — fetch vs local writes** (`specs/quint/fetch_vs_local.qnt`, wrapper `FetchTrace.tla`)

- Actors: user (local commits, fetch, plain/force push), remote updates, outside fetch, core, shell
- Invariants (`allInvariants`): `fetchNeverMovesLocal`, Law 10 (`forcePushUsesSnapshotLease` on the last fetched value, aligned with PRD per `docs/DECISIONS.md` 2026-12-02)
- Verified: `quint run` 10,000 × 30, `quint verify` 10 steps, TLC trace validation (`trace-check`)

**Model 3 — cancel** (`specs/quint/cancel.qnt`, wrapper `CancelTrace.tla`)

- Actors: user cancel, core (`may_kill` / `R10`, `finish_undo` / `R04`), shell 3-step cancel (`CancelFlagSet`, `CancelPoll`, `CancelSignalled`, `landed()` / `R11`), git child
- Invariants (`allInvariants`, Unix `init`): Law 13 (`law13NeverHalfWritten`), Law 8 (`law8ChangedKeepsUndo`), `nonKillableNotKilled`, `noLeftoverLock`, `nothingRunsAfterOutcome`
- Verified: `quint run` 10,000 × 30, `quint verify` 10 steps, TLC trace validation (`trace-check`)

**Model 4 — rebase & conflict flow** (`specs/quint/rebase_flow.qnt`, wrapper `RebaseFlowTrace.tla`)

- Actors: user (plan edit, start rebase, continue/skip/abort/cancel, resolve, cherry-pick/revert, force push), watcher, core (`RebaseState`, P17 `Operation::Rebase.origin`, `RebaseCancelRequested`, `RebasePause::NoCommit`), shell (`shellCheck` + sequencer `shellRecheck` + `gitRun`), outside git
- Promoted to CI (`specs/quint/rebase_flow.qnt`) in P22 per `docs/DECISIONS.md` 2026-12-08 (`B-R3` non-IndexLock `Push` window and `shellRecheck`/`KResolve` → `gitRun` `controlMismatch` window accepted as trade-offs, stricter invariants kept as `strict_law10NoPushWhileRebasing` and `strict_controlOnSeenStep`); verified via `quint run`, `quint verify` (3 steps), TLC trace validation (`trace-check`), and F6 replay (`model_replay`)
- Continuing a cherry-pick or revert whose resolution leaves nothing to commit may fail and stay paused, as git does; a merge continue still commits (`docs/DECISIONS.md` 2026-12-31). `crates/harness/tests/trace_empty_continue.rs` records all three cases on every `trace-check`

**Model 5 — notices & queue lifecycle** (`specs/quint/notices_core.qnt` + `specs/quint/notices.qnt`, wrapper `NoticesCoreTrace.tla`)

- Actors: user requests, collisions & single retry (`R14`), stale-lock removal, read failures & recovery (P20 `C1`–`C4`), plus UI banners & hover in `notices.qnt`
- Verified: `quint run` 10,000 × 30 and `quint verify` 6 steps on both; TLC trace validation on `notices_core`

**Known gaps** (`F5-1`, `F5-2`, `F5-3`, and `B-R3` closed in P22; `B-C5` classified as OS-level Windows limitation per Law 12; see "Open gaps after P22" below)

- **Windows native verification (`B-C5` & `notices.qnt`):** On Windows, `TerminateJobObject` cannot be trapped by `git` CLI to remove its own `.lock` files (`B-C5`); automatic lock deletion is rejected under Law 12 (`docs/DECISIONS.md` 2026-12-08) because `git` does not write PIDs to lock files, so safe recovery stays user-confirmed `RemoveStaleLockRequested` (`P15a`) and `cancel.qnt` keeps `initWindows` / `strict_windowsNoLeftoverLock` open. `notices.qnt` (`crates/app` banner & hover states) remains `sync: unconfirmed` until verified on Windows.
- **Model 1 `quint verify` bound:** Exhaustive Apalache verification on `refresh_vs_user.qnt` (82 symbolic transitions) runs at `--max-steps 2` (~4 min) in `cargo xtask quint-verify`, complemented by 10,000 × 30 `quint run` simulation, multi-hundred-step TLC trace validation, and F6 replay.
- **Model 1 multi-file staging:** `Event::FilesRequested` (`WriteRequest::Files`) maps to `FileStage` rather than a separate kind.

## Sequence-level conformance test

The sequence-level conformance test (`crates/harness`) generates random sequences of user and outside actions, runs each on Invoke Git's core + shell and on plain git CLI in a twin repo, and compares the two after every step.

**Actions generated** (`proptest-state-machine`)

- Edit, create, delete or rename files in the worktree (random content, CRLF and unicode included)
- Stage / unstage / discard a random selection (file, hunk or lines), plus partial-staging sequences for Law 15
- Commit, amend, create / switch / delete branch, stash save / apply / pop / drop
- Push (plain and `--force-with-lease`) to a local bare `origin` remote per repo, outside fetch, and remote advancement from a third clone
- Undo the last operation (on the twin, undo restores saved refs and a byte+mtime copy of `.git/index`, preserving intent-to-add and other entry flags)
- Cherry-pick and revert commits, resolving and continuing, aborting, or outside-aborting when Git pauses (plus force-push refusal checks while paused)
- Interactive rebase of linear commit ranges, including reordered commits, squash, fixup, edit and drop. Compare every Git pause, drive continue/skip/abort, and undo successful rebases
- "Outside" actions run by plain git or the filesystem behind the app's back: `git commit -am`, `git checkout`, `git add -N`, `git update-index --refresh`, holding `index.lock`
- In-window disturbances (`InWindow`, `UndoInWindow`: foreign lock, same-size restage, stat refresh, outside commit, intent-to-add) injected between the core's plan and the shell's prechecks (both before and after `SnapshotForUndo`), `CancelSoon` during running writes, and `index.skipHash=true` fixtures (25% of sequences)

**After every step, compare**

- Index tree id and entry flags (`ls-files --stage --debug`), HEAD, every local/remote branch ref, worktree file contents (app repo vs twin repo)
- The app's `RepoState` against a fresh state read from disk (law 11)
- That every refused action was refused for a stated reason (precondition changed, lock held), not silently dropped

**At the end of every sequence (teardown, Linux only):**

- Every recorded decision point (`R01`–`R06`, `R10`, and Law 15 partial staging) — built from the recorder's own plain-git/filesystem observations rather than app state — is sent in one batch to `specs/bend/decisions/RUN.bend`. Any mismatch panics with `decision <code...>` so proptest shrinks the sequence. On Windows and macOS the recorder still runs its Rust-only abstraction checks and skips the Bend call once with `SKIPPED: decision check (Bend runs on Linux only)`.

**Shrinking:** when a sequence fails, proptest shrinks it to the shortest reproducing sequence, and the failure is written out as a plain list of git commands so the bug can be replayed by hand.

`cargo xtask check` runs in order: fmt, the `trace-probe` guard, clippy, the Windows UI check, fast tests, examples, doctests, `shell` integration tests, `harness`. It stops at the first failure; `--quick` ends after the fast tests (and leaves out the Windows UI check).

**Runtime budget:** 256 sequences of up to 40 steps on every CI run (32 on Windows). A longer run is started by hand when needed, e.g. `INVOKE_HARNESS_CASES=1000 cargo test -p harness --test model_based`; there is no scheduled job.

**Now (after F6).** The twin is the oracle for repo contents (index tree + flags, worktree, refs, remote refs, objects). The Bend reference (`specs/bend/decisions/RUN.bend`) is the source of truth for one-step decisions (`R01`–`R06`, `R10`) and Law 15 partial staging; the hand-written undo decision model and its "the model cannot see" tolerances in `crates/harness/src/world.rs` were removed in F4. In F5, `crates/harness` records abstract NDJSON traces (via the opt-in `crates/shell` `trace-probe` feature, verified absent from `crates/app` by `cargo xtask check`) and validates them against Quint Models 1–5 with `quint compile --target tlaplus` + TLC `v1.8.0` (`cargo xtask trace-check`, using 1:1 `OTHER -> FALSE` wrappers, bisimulation-preserving `VIEW TraceView` in `RefreshTrace.tla`, and a bounded unobserved-git closure `gitStep`/`gitFails`/`gitDies` in `CancelTrace.tla`). In F6, the reverse direction landed: 20 rare-interleaving ITF traces extracted from Quint Models 1–5 (`specs/quint/replay/traces/`, via `cargo xtask replay-extract` and parity-checked witness modules) are replayed back onto real `core` + `shell` on every push (`cargo test -p harness --test model_replay`) using a pure-Rust ITF parser (`crates/harness/src/itf.rs`, `proptest`-tested), a 1:1 action translator + explicit command scheduler (`ReplayDriver`), and the opt-in `StepHook` extension on `crates/shell/src/probe.rs` (unit-returning, re-entrancy-guarded, never blocking on `CancelFlagSet`, absent from `crates/app`). Every replayed trace is judged simultaneously by the twin git oracle, the Bend decision reference (Linux), and per-step ITF state comparison. Fresh random model traces can be sampled and replayed on demand on Linux via `cargo xtask replay-fresh`. Laws 4, 5, 6, 8, 9, 10, 11, 12, 13, and 15 are guarded by sequence-level conformance and/or model-to-code replay and registered in `crates/harness/src/laws.rs`.

**Open gaps after P22** (`tasks/024.DONE.md`, updated in F4–F6 & P22)

- **Resolved in P22 (`specs/FINDINGS.md`):** `F5-1` (`DiscardPatch` concurrent worktree edit → `PreconditionChanged`), `F5-2` (`status.rs` `intent-to-add` over `HEAD` → `'DA'`), `F5-3` (`Job::landed` for killable non-undo ops, hardened for relative worktree paths and unreadable disk), and `B-R3` (accepted trade-off in `DECISIONS.md` 2026-12-08; `rebase_flow.qnt` promoted to CI). `B-C5` (Windows `TerminateJobObject` leftover locks) is accepted as an OS-level limitation under Law 12 (`DECISIONS.md` 2026-12-08): auto-deleting `.lock` files risks removing a live foreign process's lock, so recovery stays user-confirmed `RemoveStaleLockRequested` (`P15a`) and `cancel.qnt` keeps `initWindows` / `strict_windowsNoLeftoverLock` open.
- **UI & Windows boundary (headless Linux):** `notices.qnt` (`RepoView::stuck` vs `success` banner lifecycle, P20 `C1`–`C4`), `crates/app/src/session.rs` (`exec_all` skip-after-failed-snapshot), Model 3 `#[cfg(unix)]` cancel replay, and Windows `TerminateJobObject` + `RemoveStaleLockRequested` recovery flow (`B-C5`) cannot run on headless Linux and remain on the Windows verification checklist (`P12`).
- **Model ↔ replay fidelity limits:**
  - Model 3 internal git sub-steps (`gitStep`, `pc`, `refLock`) cannot be observed or forced step-by-step inside a real `git` process; replay pins cancel points via `pre-commit`/`post-commit`/`reference-transaction` hooks and skips `pc`/`refLock` during state comparison.
  - `A7` shell-half lock-clobber (foreign process replacing our held `index.lock`) is outside `refresh_vs_user.qnt` (`outsideLock` requires `Free`) and stays covered by `crates/shell` integration tests rather than a model witness.
  - When a replay trace injects an outside mutation mid-run (between `CheckValues` and `LockAcquire`, or an `outsideFetch` before `StateRead`), the single-step F4 Bend `R01`/`R04`/`R06a` cases that assume an undisturbed disk are counted in `Report.disturbed_cases` while twin git and per-step ITF state still check every step.
  - Model 1 replay driver currently realises `FileStage`, `PatchStage`, and `Commit` (`DiscardPatch`/`DiscardPath`/`UndoReplay`/`RunGitPlain` remain outside the 21 regression witnesses).
- **Undo after an outside index change (`R03d`, law `undo_keeps_outside_index_change`):**
  - The law is about one step. A change made outside in the short time between a write of the app and the read that follows it is taken for the app's own, for every operation (`settle_undo`); that is an interleaving, and no Quint model covers it for undo.
  - Undo points saved before P18 (`RewritesTree`) are never produced by the generated sequences; `crates/core/tests/undo_props.rs` and `decision_conformance.rs::r03d_next_after_index_matches_the_reference` cover them.
  - The undo of an `Untouched` operation normally leaves the index file alone, but `git switch --detach` back to a detached `HEAD` may refresh it, and the next undo is then refused. `crates/harness/tests/regressions.rs` pins that nothing is lost.
- **Random sequence generator gaps (`crates/harness`):**
  - Any plain git command that rewrites `.git/index` stat data (`git status` / `update-index --refresh`) changes the index checksum, so a later guard or undo refuses with `Changed(Index)`. Per `R01`/`R03` refusing over changed bytes is the right invariant decision; whether to tolerate stat-only refreshes is policy `R16` (Quint).
  - Renaming a branch to a name nested with the old one (`topic` → `topic/x`) is refused by `crates/core/src/branch.rs` (`conflicting`) although git allows it; such pairs are not generated (finding 2, question 2).
  - Not generated in random sequences: pull (covered by deterministic R10 test & F6 Model 3 replay), merge (covered by F6 Model 4 replay #17), ignored files, symlinks, submodules, executable-bit changes, binary files, config such as `core.autocrlf`, shallow clones, linked worktrees.

## Fixtures and CI

Tests run against generated repos for correctness and real repos for speed; Windows is the primary platform, Linux and macOS run the core only.

**Generated fixtures** (built by a script in the repo, cached in CI)

- Deep history: 1M linear commits; wide: 200 branches with many merges, including octopus merges
- Wide tree: 100k files across 5k folders
- Content variety: CRLF and LF files, no trailing newline, unicode and emoji paths, very long paths (Windows), binary and lock files
- Shapes: shallow clone, multiple roots, submodule, a repo mid-rebase and mid-merge

**Real repos for benchmarks:** a pinned revision of the Linux kernel clone, used by the `criterion` benchmarks against the PRD's performance budgets.

| Job | Runner | Runs | When |
| --- | --- | --- | --- |
| Build + full tests + benchmarks | Windows | Everything, including UI smoke tests | Every push |
| Core tests + F6 replay | Linux, macOS | Diff, graph, core, shell, sequence-level conformance test, and 21 stored F6 model-to-code replay traces (`cargo test -p harness --test model_replay`, no Quint/Java needed in CI `core`) | Every push |
| Quint model checking | Linux | `specs/quint/*.qnt` (Models 1–3, 5; `quint run --max-samples 10000 --max-steps 30`) | When a model or the shell changes |
| Bend proofs + conformance | Linux | `bend PROOF.bend --verdict` (`diff`, `graph`, `decisions`), Rust against Bend references (`INVOKE_BEND=required` in Linux Core job for `diff`, `graph`, and `crates/harness`, including `model_replay`) | Every push |
| Trace validation + `quint verify` | Linux | `cargo xtask quint-check` (`trace-check` via TLC `v1.8.0` `ee917f6` + `CommunityModules-deps` `202611060952` against Models 1–5, followed by sequential `quint verify` with Apalache `0.47.2` + OpenJDK 17 on all CI models) | On pull requests that touch the models, `core`, `shell`, `harness` or their dependencies (`.github/workflows/quint-check.yml`, `docs/DECISIONS.md` 2026-12-30); no cron |
| Fresh model-to-code replay | Linux (manual) | `cargo xtask replay-fresh` (samples new `quint run --mbt` traces and replays them via `INVOKE_REPLAY_DIR`; `cargo xtask replay-extract` regenerates the 20 stored traces) | On demand (no cron / no extra GHA workflow, `docs/DECISIONS.md` 2026-12-07 F6 Q4) |

Bend runs on Linux only. A check that needs Bend fails (never skips silently) on Linux CI when Bend is missing, and skips with a clear message on Windows.
