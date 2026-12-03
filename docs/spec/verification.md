# Spec — Verification

The shared brief for all verification work is `specs/BRIEF.md`; this document is the reference that the phases F0–F6 (`docs/PLAN.md`) keep up to date.

## Layers

The app is Rust. Five layers check it; Quint and Bend never run the app, and the conformance and integration tests are never removed or weakened in the name of formal verification.

**Quint (models, `specs/quint/`).** Models the policies and interleavings: when a decision function is called, the order between actors (user, watcher, outside git process, write queue), retry, cancel, rebase and conflict flows, and notices. `quint run` simulates random executions against each model's invariants; `quint verify` checks them exhaustively. A model says nothing about data functions (diff, patch, lanes) or about what git writes to disk, and it only covers the Rust code its coverage record names.

**Bend (laws, proofs, references, `specs/bend/`).** Holds the invariants: data functions with a sharp specification (diff, patch, hunk, end-of-file marker, lane placement) and one-step decision functions (for every input, the decision meets the invariant, for example "a write is accepted only when the expected state equals disk and no foreign lock is held"). Laws live in `LAWS.bend`, proofs in `PROOF.bend`, and references are Bend functions run as the source of truth by the conformance tests. A guarantee comes only from `bend PROOF.bend --verdict`. Bend says nothing about interleavings, and runs on Linux only.

**Function-level conformance test.** A Rust function and its Bend reference get the same inputs and must give the same output. It checks that the shipped code is the function that was proved; it does not check sequences, IO, or git.

**Sequence-level conformance test (`crates/harness`).** Generated sequences of user and outside actions run on the real core and shell. Repo contents (index, worktree, refs, objects) are compared with a plain-git twin, the oracle; the app's decisions are compared with the Bend reference (target, F4); the abstract trace is checked against the Quint models (target, F5). It does not cover the UI, forge APIs, or git's own internals.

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
| 4 | Staging never changes the worktree file | sequence-level conformance, twin git | core + shell |
| 5 | Staging every hunk makes index = worktree | sequence-level conformance, twin git | core + shell |
| 6 | Stage then unstage restores the index | sequence-level conformance, twin git | core + shell |
| 7 | Discard changes only selected lines | Bend proof + function-level conformance (diff) + real git proptest (shell) | diff + shell |
| 8 | Undo restores refs and index exactly | sequence-level conformance, twin git | core + shell |
| 9 | No untargeted branch moves | sequence-level conformance, twin git | core |
| 10 | Force push only with lease on last fetched value | unit test on command building + integration test with a local bare remote | shell |
| 11 | App state = state derived from disk | sequence-level conformance, with external git commands mixed in | core + shell |
| 12 | No write while another process holds `index.lock` | integration test + Quint model | shell |
| 13 | Cancel leaves repo unchanged or resumable | integration test, cancel at random points | shell |
| 14 | Every commit placed once, edges point down | Bend proof + function-level conformance, random DAGs | graph |
| 15 | Partial staging changes only selected lines in the index, never deleting unselected lines | pending (F4): Bend proof + function-level conformance (`also` in F3) + twin git owner (F4) | diff + core + shell |

"Caught a planted bug" means: break the code on purpose (for example drop the end-of-file marker in patch building) and confirm the test fails. This proves each test can fail. The owning tests are registered in `crates/harness/src/laws.rs` and checked by `cargo test -p harness --test laws_registry`.

## Reference per law

What each law is checked against (`specs/BRIEF.md`, "Acuan"): a Bend reference for data functions and decisions, the git oracle (twin) for concrete repo contents, and the Quint models through trace validation for ordering and policy. "Now" is the state after F3 (`specs/bend/{diff,graph}/` proven and wired into CI); "target" is reached in the phase named.

| Law | Now | Target |
| --- | --- | --- |
| Law 1 | Bend proof (`specs/bend/diff/PROOF.bend`: `law1_apply_sound`, `law1_ref_diff_witness`) + function-level conformance (`crates/diff/tests/conformance.rs::law_1_apply_diff_gives_new_text_per_bend`, incl. `TextDiff::apply` parity R29); direct proptest removed in F3; `InputTooLarge` (>4 GiB) unit-tested in `crates/diff/src/lib.rs::p19_input_too_large_is_not_silently_empty` | Reached (F3) |
| Law 2 | Bend proof (`specs/bend/diff/PROOF.bend`: `law2_ref_diff_of_same_text_is_empty`, `law2_diff_eq_is_equality`) + function-level conformance (`crates/diff/tests/conformance.rs::law_2_diff_of_same_text_is_empty_per_bend`, incl. `max_work` smaller than input, R27); direct proptest removed in F3 | Reached (F3) |
| Law 3 | Bend proof (`specs/bend/diff/PROOF.bend`: `law3_check_hunks_sound`, `law3_ref_diff_witness`) + function-level conformance (`crates/diff/tests/conformance.rs::law_3_hunk_numbers_map_to_real_lines_per_bend`, incl. `hunks_with_context` and `TooExpensive`); direct proptest removed in F3; non-exact `build_patch` refusal unit-tested in P19 | Reached (F3) |
| Law 4 | twin git oracle in the sequence-level conformance test | twin git oracle (contents) + Bend reference for the write guard (`R01`, `R02`) and staging patch (`R30`) (F4) |
| Law 5 | twin git oracle | twin git oracle + Bend reference for the write guard (`R01`, `R02`) and staging patch (`R30`) (F4) |
| Law 6 | twin git oracle | twin git oracle + Bend reference for the write guard (`R01`, `R02`) and stage/unstage patch (`R30`, `R31`) (F4) |
| Law 7 | Diff side: Bend proof (`specs/bend/diff/PROOF.bend`: `law7_patch_result_sound`) + function-level conformance (`crates/diff/tests/conformance.rs::law_7_discard_patch_matches_the_bend_reference`, literal Law 7 `UnexpressibleSelection` parity R31); shell side: real git (`crates/shell/tests/discard.rs`) + twin | Reached on diff side (F3); shell side remains twin git oracle (proptests in `patch.rs` reviewed in F4) |
| Law 8 | twin git oracle + hand-written undo model in `crates/harness/src/world.rs` | twin git oracle for contents; Bend reference for `undo::plan`, `UndoEntry` decode (`R03`, `R02`), and `finish_undo` (`R04`) replaces the hand-written undo model (F4; after P15a, P16, P18) |
| Law 9 | twin git oracle | twin git oracle + Bend reference for conflict/rebase operation-origin check (`R05`: `conflict::check_operation` / `rebase::check`) (F4; after P17) |
| Law 10 | unit test on push argument building (`crates/shell/src/git.rs`) + integration test with a local bare remote; Model 2 simulated | Kept as "last fetched remote value" (F2 decision); Bend reference for the lease decision (`R06`: `request_push` + `GitArgs::Push`) (F4); Model 2 (`R07`, aligned to PRD) through trace validation (F5) |
| Law 11 | fresh read from disk compared with the app's `RepoState` after every step | Same (remains a PRD law, verified in Quint as an interleaving property `R08`), plus Model 1 / `rebase_flow` through trace validation (F5) and model-to-code replay (F6) |
| Law 12 | integration test + Model 1 simulated | Bend reference for the write-accept decision (`R01`, `R02`: `shell::precondition::check` + `index_id`) (F4; after P15a); Quint interleaving (`R09`, `R12`, `R13`) through trace validation (F5) and replay of rare interleavings (F6) |
| Law 13 | integration test (`crates/shell/tests/runner.rs`) + Model 3 simulated | Bend reference for coarse non-killable request decision (`R10`: `may_kill`) and undo retention (`R04`: `finish_undo`) (F4; after P16); Model 3 (`cancel_updated`, `R11`: lost-race completion reports `Succeeded`) through trace validation (F5) and replay (F6) |
| Law 14 | Bend proof (`specs/bend/graph/PROOF.bend`: `check_layout_is_sound`, `reference_is_accepted`, `wire_round_trip`) + function-level conformance (`crates/graph/tests/conformance.rs::law_14_every_commit_placed_once_edges_point_down_per_bend`, with column & colour canaries, distinct-colour coverage, and Rust frame read-back); direct proptest removed in F3 | Reached (F3) |
| Law 15 | Diff side: Bend proof (`specs/bend/diff/PROOF.bend`: `law7_patch_result_sound`, `r30_stage_widen_keeps_text`, `r30_unstage_widen_only_adds`, `r30_unstage_never_refuses`, `r30_widen_keeps_length`) + function-level conformance (`crates/diff/tests/conformance.rs::law_15_stage_and_unstage_patches_match_the_bend_reference`, `also` in F3); owner `Pending (F4)` in `crates/harness/src/laws.rs` | Decision/twin conformance owner (F4) |

**Bend targets** (the functions where a bug corrupts data; before F0 they were planned as bounded proofs):

| Function | Property | Status |
| --- | --- | --- |
| Hunk header recount (`crates/diff/src/patch.rs`, `build_patch`) | Header lengths always equal the counted `+`, `-` and context lines (`R30`) | active (F3: `specs/bend/diff/`) |
| Selection → patch rewrite (`crates/diff/src/patch.rs`, `build_patch`) | Output patch applied to the source gives exactly the selected change (`R30`, `R31`, Laws 7 & 15) | active (F3: `specs/bend/diff/`) |
| End-of-file marker handling (`Eol` in `crates/diff/src/model.rs`) | `Eol::None` survives stage, unstage and discard without deleting unselected lines (`R30`, `R31`) | active (F3: `specs/bend/diff/`) |
| Exact diff, `InputTooLarge` & `TextDiff::apply` (`crates/diff/src/{lib,hunks,apply,patch}.rs`) | `diff(a, a)` empty past `max_work` (`R27`), explicit `InputTooLarge` & `build_patch` exact precondition (`R28`), `apply` checks `Context` (`R29`) | active (F3: `specs/bend/diff/`, `InputTooLarge` unit test) |
| Lane placement step (`crates/graph/src/layout.rs`, `place`, `apply`) | No lane holds two commits; every parent of a placed commit stays waited for until placed (`R32`, Law 14) | active (F3: `specs/bend/graph/`) |

## Bend ↔ Quint map

A Quint action that relies on a decision proved in Bend is listed here, so the two never model the same thing. Populated from F2 decisions (`specs/CLASSIFICATION.md`); proofs land in F4 and trace validation in F5.

| Quint action | Bend law it relies on | Status |
| --- | --- | --- |
| Model 1 / `queue_guard`: `shCheckLock`, `shCheckValues`, `shAcquire`; `rebase_flow`: `shellCheck`, `shellRecheck` | `R01` (write guard: lock free + expected `HEAD`/index) & `R02` (`index_id` soundness incl. `index.skipHash`) | classified (F2); proof in F4 |
| Sequence-level conformance undo step (`crates/harness/src/world.rs`, F4) | `R03` (`undo::plan`, `UndoEntry` decode, exact byte restore) & `R02` (`index_id` soundness) | classified (F2); proof in F4 |
| Model 3 / `cancel_updated`: `opFinished` (undo retention after cancel) | `R04` (`finish_undo`: prune undo only when disk is confirmed unchanged) | classified (F2); proof in F4 |
| `rebase_flow`: `userControl`, `shellCheck` | `R05` (`conflict::check_operation` / `rebase::check` origin match; Law 9) | classified (F2); proof in F4 |
| Model 2 / `fetch_vs_local`: `userForcePush` | `R06` (`request_push` + `GitArgs::Push`: `--force-with-lease=<ref>:<expected>` only; Law 10) | classified (F2); proof in F4 |
| Model 3 / `cancel_updated`: `userCancel`, `shellCheckCancel` | `R10` (`may_kill`: non-atomic local-mutation requests such as `Pull` are never `Killable`; Law 13) | classified (F2); proof in F4 |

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
- Stage / unstage / discard a random selection (file, hunk or lines)
- Commit, amend, create / switch / delete branch, stash save / pop
- Undo the last operation (on the twin, undo restores a copy of the twin's refs and index saved before that step)
- Cherry-pick and revert commits, resolving and continuing or aborting when Git pauses
- Interactive rebase of linear commit ranges, including reordered commits, squash, fixup, edit and drop. Compare every Git pause, drive continue/skip/abort, and undo successful rebases
- "Outside" actions run by plain git or the filesystem behind the app's back: `git commit -am`, `git checkout`, holding `index.lock` for a while

**After every step, compare**

- Index tree id, HEAD, every branch ref, worktree file contents (app repo vs twin repo)
- The app's `RepoState` against a fresh state read from disk (law 11)
- That every refused action was refused for a stated reason (precondition changed, lock held), not silently dropped

**Shrinking:** when a sequence fails, proptest shrinks it to the shortest reproducing sequence, and the failure is written out as a plain list of git commands so the bug can be replayed by hand.

**Runtime budget:** 256 sequences of up to 40 steps on every CI run (32 on Windows). A longer run is started by hand when needed, e.g. `INVOKE_HARNESS_CASES=1000 cargo test -p harness --test model_based`; there is no scheduled job.

**Now.** The twin is the oracle for repo contents. Laws 4, 5, 6, 8, 9 and 11 are checked directly inside `model_based_sequences` and found by their message markers (`law 4:` and so on in `crates/harness/src/world.rs`). Whether an undo must be accepted or refused is decided by a hand-written undo model in `world.rs`, built from the twin only.

**Target.** After F4, the app's decisions (accept, refuse, undo allowed) are compared with the Bend reference and the hand-written undo model is removed. After F5, each sequence also writes an abstract trace that is checked against the Quint models. After F6, traces produced by the Quint model checker are replayed on the real code, to reach interleavings that random generation rarely hits.

**Known gaps** (`tasks/024.DONE.md`)

- Any plain git command after an undo rewrites the index checksum, so a later undo may be refused with `Changed(Index)`; the sequence-level test accepts either outcome after an outside git process (finding 1, question 1).
- Renaming a branch to a name nested with the old one (`topic` → `topic/x`) is refused by `crates/core/src/branch.rs` (`conflicting`) although git allows it; such pairs are not generated (finding 2, question 2).
- Not generated: push, fetch, pull, merge, ignored files, symlinks, submodules, executable-bit changes, binary files, config such as `core.autocrlf`, shallow clones, linked worktrees.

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
| Bend proofs + function-level conformance | Linux | `bend PROOF.bend --verdict` (`diff`, `graph`), Rust against Bend references (`INVOKE_BEND=required` in Linux Core job) | Every push |
| Trace validation + `quint verify` | Linux | Sequence-level traces against Models 1–3, exhaustive model checking | planned (F5) |

Bend runs on Linux only. A check that needs Bend fails (never skips silently) on Linux CI when Bend is missing, and skips with a clear message on Windows.
