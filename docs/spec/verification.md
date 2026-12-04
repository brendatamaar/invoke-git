# Spec — Verification

The shared brief for all verification work is `specs/BRIEF.md`; this document is the reference that the phases F0–F6 (`docs/PLAN.md`) keep up to date.

## Layers

The app is Rust. Five layers check it; Quint and Bend never run the app, and the conformance and integration tests are never removed or weakened in the name of formal verification.

**Quint (models, `specs/quint/`).** Models the policies and interleavings: when a decision function is called, the order between actors (user, watcher, outside git process, write queue), retry, cancel, rebase and conflict flows, and notices. `quint run` simulates random executions against each model's invariants; `quint verify` checks them exhaustively. A model says nothing about data functions (diff, patch, lanes) or about what git writes to disk, and it only covers the Rust code its coverage record names.

**Bend (laws, proofs, references, `specs/bend/`).** Holds the invariants: data functions with a sharp specification (diff, patch, hunk, end-of-file marker, lane placement) and one-step decision functions (for every input, the decision meets the invariant, for example "a write is accepted only when the expected state equals disk and no foreign lock is held"). Laws live in `LAWS.bend`, proofs in `PROOF.bend`, and references are Bend functions run as the source of truth by the conformance tests. A guarantee comes only from `bend PROOF.bend --verdict`. Bend says nothing about interleavings, and runs on Linux only.

**Function-level conformance test.** A Rust function and its Bend reference get the same inputs and must give the same output. It checks that the shipped code is the function that was proved; it does not check sequences, IO, or git.

**Sequence-level conformance test (`crates/harness`).** Generated sequences of user and outside actions run on the real core and shell. Repo contents (index, worktree, refs, objects) are compared with a plain-git twin, the oracle; the app's decisions (`R01`–`R06`, `R10`, and Law 15 partial staging) are compared with the Bend reference (`specs/bend/decisions/`, Linux only); the abstract trace is checked against the Quint models (target, F5). It does not cover the UI, forge APIs, or git's own internals.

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

What each law is checked against (`specs/BRIEF.md`, "Acuan"): a Bend reference for data functions and decisions, the git oracle (twin) for concrete repo contents, and the Quint models through trace validation for ordering and policy. "Now" is the state after F4 (`specs/bend/{diff,graph,decisions}/` proven and wired into CI); "target" is reached in the phase named.

| Law | Now | Target |
| --- | --- | --- |
| Law 1 | Bend proof (`specs/bend/diff/PROOF.bend`: `law1_apply_sound`, `law1_ref_diff_witness`) + function-level conformance (`crates/diff/tests/conformance.rs::law_1_apply_diff_gives_new_text_per_bend`, incl. `TextDiff::apply` parity R29); direct proptest removed in F3; `InputTooLarge` (>4 GiB) unit-tested in `crates/diff/src/lib.rs::p19_input_too_large_is_not_silently_empty` | Reached (F3) |
| Law 2 | Bend proof (`specs/bend/diff/PROOF.bend`: `law2_ref_diff_of_same_text_is_empty`, `law2_diff_eq_is_equality`) + function-level conformance (`crates/diff/tests/conformance.rs::law_2_diff_of_same_text_is_empty_per_bend`, incl. `max_work` smaller than input, R27); direct proptest removed in F3 | Reached (F3) |
| Law 3 | Bend proof (`specs/bend/diff/PROOF.bend`: `law3_check_hunks_sound`, `law3_ref_diff_witness`) + function-level conformance (`crates/diff/tests/conformance.rs::law_3_hunk_numbers_map_to_real_lines_per_bend`, incl. `hunks_with_context` and `TooExpensive`); direct proptest removed in F3; non-exact `build_patch` refusal unit-tested in P19 | Reached (F3) |
| Law 4 | twin git oracle (contents) + Bend decision reference for the write guard (`specs/bend/decisions/`: `R01`, `R02`) and staging patch (`R30`, F3/F4) | Reached (F4) |
| Law 5 | twin git oracle (contents) + Bend decision reference for the write guard (`R01`, `R02`) and staging patch (`R30`, F3/F4) | Reached (F4) |
| Law 6 | twin git oracle (contents) + Bend decision reference for the write guard (`R01`, `R02`) and stage/unstage patch (`R30`, `R31`, F3/F4) | Reached (F4) |
| Law 7 | Diff side: Bend proof (`specs/bend/diff/PROOF.bend`: `law7_patch_result_sound`) + function-level conformance (`crates/diff/tests/conformance.rs::law_7_discard_patch_matches_the_bend_reference`, literal Law 7 `UnexpressibleSelection` parity R31); shell side: real git (`crates/shell/tests/discard.rs`) + twin + Bend discard guard (`R01e`); `patch.rs` unit proptests kept for fast cross-platform coverage | Reached (F3/F4) |
| Law 8 | twin git oracle (contents, byte+mtime undo restore and entry flags) + Bend proof and decision reference (`specs/bend/decisions/`: `R02` `index_id`, `R03a/b/c` `undo_plan`/`undo_replay`/`entry_ok`, `R04a/b` `shell_report`/`finish_undo`); hand-written undo decision model removed from `crates/harness/src/world.rs` in F4 | Reached (F4) |
| Law 9 | twin git oracle (contents) + Bend proof and decision reference (`specs/bend/decisions/`: `R01e` `refs_ok`, `R03a` `undo_restores_recorded`, `R05a/b` `plan_control`/`rebase_check`) | Reached (F4) |
| Law 10 | unit test on push argument building (`crates/shell/src/git.rs`) + integration test with local bare remote + Bend proof and decision reference (`specs/bend/decisions/`: `R06a/b/c` `request_push`/`dispatch_push`/`push_argv`); Model 2 simulated | Bend reached (F4); Model 2 (`R07`, aligned to PRD) through trace validation (F5) |
| Law 11 | fresh read from disk compared with the app's `RepoState` after every step | Same (remains a PRD law, verified in Quint as an interleaving property `R08`), plus Model 1 / `rebase_flow` through trace validation (F5) and model-to-code replay (F6) |
| Law 12 | integration test + Bend proof and decision reference (`specs/bend/decisions/`: `R01a–e` `execute_prechecks`, `R02` `index_id`) + Model 1 simulated | Bend reached (F4); Quint interleaving (`R09`, `R12`, `R13`) through trace validation (F5) and replay of rare interleavings (F6) |
| Law 13 | integration test (`crates/shell/tests/runner.rs`) + Bend proof and decision reference (`specs/bend/decisions/`: `R10` `may_kill`/`cancel`, `R04a/b` `shell_report`/`finish_undo`) + Model 3 simulated | Bend reached (F4); Model 3 (`cancel_updated`, `R11`: lost-race completion reports `Succeeded`) through trace validation (F5) and replay (F6) |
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
| One-step decision invariants (`crates/core/src/{step,undo,conflict,ops}.rs`, `crates/shell/src/{precondition,undo,discard,runner,rebase,git}.rs`) | Write prechecks (`R01`), `index_id` soundness incl. `skipHash` (`R02`), undo plan/replay/decode (`R03`), cancel/undo retention (`R04`), conflict/rebase origin control (`R05`), force-with-lease push (`R06`), non-killable requests (`R10`) | active (F4: `specs/bend/decisions/`) |

## Bend ↔ Quint map

A Quint action that relies on a decision proved in Bend is listed here, so the two never model the same thing. Proofs landed in F4 (`specs/bend/decisions/PROOF.bend`); trace validation lands in F5.

| Quint action | Model | Bend decision function it relies on | Status |
| --- | --- | --- | --- |
| `shellRun` (`passes`) | `specs/quint/refresh_vs_user.qnt` (Model 1) | `lock_free`, `values` (`R01a/b`), `index_id` (`R02`) | proved (F4); trace validation in F5 |
| `shCheckLock`, `shCheckValues`, `shAcquire` | `specs/quint/explore/a-queue/queue_guard.qnt` | `lock_free` (`R01a`), `values` (`R01b`), `acquire` (`R01c`), `index_id` (`R02`) | proved (F4); trace validation in F5 |
| `coreOpFinished` (retry) | `queue_guard.qnt` | `execute_prechecks` (`R01`): second attempt still passes prechecks; retry itself is policy `R14` | proved (F4); trace validation in F5 |
| `shellCheck`, `shellRecheck` | `specs/quint/explore/b-phases/rebase_flow.qnt` | `lock_free`/`values` (`R01a/b`), `rebase_check` (`R05b`) | proved (F4); trace validation in F5 |
| `userControl` | `rebase_flow.qnt` | `plan_control` (`R05a`: `check_operation` + gates) | proved (F4); trace validation in F5 |
| `userForcePush` | `specs/quint/fetch_vs_local.qnt` (Model 2), `rebase_flow.qnt` | `request_push` (`R06a`), `dispatch_push` (`R06b`), `push_argv` (`R06c`) | proved (F4); trace validation in F5 |
| `cancel` | `specs/quint/cancel.qnt` (Model 3) | `may_kill`, `cancel` (`R10`) | proved (F4); trace validation in F5 |
| `userCancel`, `shellCheckCancel` | `specs/quint/explore/b-phases/cancel_updated.qnt` | `may_kill`, `cancel` (`R10`) | proved (F4); trace validation in F5 |
| `gitDies`/`ended` (undo `UPruned`/`UKept`) | `cancel_updated.qnt` | `shell_report` (`R04a`) + `finish_undo` (`R04b`) | proved (F4); trace validation in F5 |
| — (no Quint action) | sequence-level conformance undo step (`crates/harness`) | `undo_plan`, `undo_replay`, `entry_ok` (`R03a/b/c`), `index_id` (`R02`) | active (F4) |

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

| Model | covers | sync |
| --- | --- | --- |
| `specs/quint/refresh_vs_user.qnt` (Model 1) | `crates/core/src/step.rs` (`step`: `Event::DiskChanged`, `Event::OpFinished`, write queue), `crates/core/src/state.rs` (`OpQueue`), `crates/shell/src/precondition.rs` (`check`, `acquire`), `crates/shell/src/read.rs` (`read_state`), `crates/shell/src/watch.rs` (`start`) | unconfirmed |
| `specs/quint/fetch_vs_local.qnt` (Model 2) | `crates/core/src/ops.rs` (`Fetch`, `Lease`), `crates/shell/src/git.rs` (push argument building, `--force-with-lease`) | unconfirmed |
| `specs/quint/cancel.qnt` (Model 3) | `crates/core/src/step.rs` (`cancel`, `Event::OpCancelRequested`), `crates/shell/src/runner.rs` (`cancel`) | unconfirmed |

The records are confirmed against the code in F1.

## Quint models

Quint models only the concurrent parts, before they are coded; each model stays under a few hundred lines. CI simulates each one against its invariants (`.github/workflows/quint.yml`).

**Model 1 — refresh vs user action** (`specs/quint/refresh_vs_user.qnt`)

- Actors: the user (stage, commit), the file watcher, an outside git process, the shell's write queue
- State: disk (index, refs, lock), the app's snapshot, queued commands with their expected values
- Invariants: a write never applies when its expected value differs from disk; the app's snapshot equals disk whenever no event is in flight (laws 11, 12)

**Model 2 — background fetch vs local writes** (`specs/quint/fetch_vs_local.qnt`)

- Actors: a background fetch, the user committing and pushing
- Invariants: fetch never moves a local branch; push always leases against the remote value the user reviewed (law 10)

**Model 3 — cancel** (`specs/quint/cancel.qnt`)

- Actors: a running write, a cancel at any step
- Invariant: after cancel the repo is either unchanged or in git's own resumable state (law 13)

The Rust code mirrors the models' actions by name, so a reviewer can line them up.

**Known gaps**

- Model 1: `shellRun` checks the expected values and runs git as one step. The real shell checks first and spawns git after, so an outside write in that window is not caught by the check (`tasks/024.DONE.md`, question 5).
- Model 1: the one-time retry of a whole-file stage or unstage after `PreconditionChanged` (`OpQueue::retry` in `crates/core/src/state.rs`, used in `crates/core/src/step.rs`; `docs/DECISIONS.md`, 2026-12-01) is not modelled.
- Model 1: several-file stage and unstage as one write (`Event::FilesRequested`, `WriteRequest::Files`; `docs/DECISIONS.md`, 2026-12-01) is not modelled separately from a single stage.
- Model 2: the sequence-level conformance test does not generate push or fetch yet, so `userCommit`, `fetch` and `userForcePush` have no mirrored actions.
- `quint verify` is not wired in; CI runs `quint run` simulation only (`tasks/024.DONE.md`, question 3). It runs Apalache, a JVM program Quint downloads itself, so it needs an installed Java (OpenJDK 17, the version Apalache recommends); both the Java and the Apalache versions are pinned. Planned for F5.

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

**Runtime budget:** 256 sequences of up to 40 steps on every CI run (32 on Windows). A longer run is started by hand when needed, e.g. `INVOKE_HARNESS_CASES=1000 cargo test -p harness --test model_based`; there is no scheduled job.

**Now.** The twin is the oracle for repo contents (index tree + flags, worktree, refs, remote refs, objects). The Bend reference (`specs/bend/decisions/RUN.bend`) is the source of truth for one-step decisions (`R01`–`R06`, `R10`) and Law 15 partial staging; the hand-written undo decision model and its "the model cannot see" tolerances in `crates/harness/src/world.rs` were removed in F4. Laws 4, 5, 6, 8, 9, 11 and 15 are checked by sequence-level conformance and registered in `crates/harness/src/laws.rs`.

**Target.** After F5, each sequence also writes an abstract trace that is checked against the Quint models. After F6, traces produced by the Quint model checker are replayed on the real code, to reach interleavings that random generation rarely hits.

**Known gaps** (`tasks/024.DONE.md`, updated in F4)

- Any plain git command that rewrites `.git/index` stat data (`git status` / `update-index --refresh`) changes the index checksum, so a later guard or undo refuses with `Changed(Index)`. Per `R01`/`R03` refusing over changed bytes is the right invariant decision; whether to tolerate stat-only refreshes is policy `R16` (Quint).
- Renaming a branch to a name nested with the old one (`topic` → `topic/x`) is refused by `crates/core/src/branch.rs` (`conflicting`) although git allows it; such pairs are not generated (finding 2, question 2).
- Not generated in random sequences: pull (covered by deterministic R10 test), merge, ignored files, symlinks, submodules, executable-bit changes, binary files, config such as `core.autocrlf`, shallow clones, linked worktrees.
- Product findings discovered during F4 (out of scope for F4; tracked in `docs/phases/F4-decision-invariants.md` Handoff notes for separate fix phases):
  - **Finding B (Law 8 bug, high priority):** `crates/app/src/session.rs` (`Command::ApplyPatchToIndex`) does not check `self.skip.remove(&op)` after a failed `SnapshotForUndo`, so a patch can still mutate `.git/index` without an undo point while the core already reported failure. Temporarily mirrored and counted via `stat("finding: ...")` in `crates/harness/src/{app,world}.rs` until fixed.
  - **Finding A (policy `R17`):** `git stash` over an intent-to-add entry fails with `"not uptodate. Cannot merge"`, currently classified as `ErrorClass::Bug` in `crates/shell/src/classify.rs` (data untouched; counted via `stat("finding: ...")` in `crates/harness/src/world.rs`).
  - **Finding C (ref leak):** `UndoRunner::prune` (`crates/shell/src/undo.rs`) returns early when `index.lock` exists, leaving orphaned `refs/invoke-git/undo/*` refs without retry.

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
| Core tests | Linux, macOS | Diff, graph, core, shell, sequence-level conformance test | Every push |
| Quint model checking | Linux | Models 1–3 | When a model or the shell changes |
| Bend proofs + conformance | Linux | `bend PROOF.bend --verdict` (`diff`, `graph`, `decisions`), Rust against Bend references (`INVOKE_BEND=required` in Linux Core job for `diff`, `graph`, and `harness`) | Every push |
| Trace validation + `quint verify` | Linux | Sequence-level traces against Models 1–3, exhaustive model checking | planned (F5) |

Bend runs on Linux only. A check that needs Bend fails (never skips silently) on Linux CI when Bend is missing, and skips with a clear message on Windows.
