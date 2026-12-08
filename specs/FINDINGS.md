# F1 Exploratory Formalization — Consolidated Findings

Exploratory formalization report for phase **F1** (`docs/phases/F1-exploratory-formalization.md`). Read-only toward product code (`git diff --stat 3acd572 -- crates` is empty). Every finding below is linked to its exploratory model/proof under `specs/quint/explore/` or `specs/bend/explore/`, its exact Rust `file:line`, and its replay status against real Rust code.

## Scope, Tools & Provenance

- **Tools (pinned):** Bend `2.0.40` (`BEND_NO_TELEMETRY=1`), Lean `4.34.0` (BendTT `--verdict` kernel), Quint `0.25.1`, Apalache `0.47.2`, OpenJDK `17.0.21.1`, system `git 2.43.0` (headless Linux VPS; `ui`/`app`/`spike-*` never built or run).
- **Codebase baseline:** checked against `2c212fa` (Areas A–D) and `903affa` (Area E; identical `crates/` to phase start `3acd572`).
- **Area provenance:**
  - **Area A** (`specs/quint/explore/a-queue/`): Claude Opus 5.5 (`claude-opus-5-5`, high); merged `903affa`.
  - **Area B** (`specs/quint/explore/b-phases/`): models and replays by Claude Opus 5.5; final 36-run sweep synthesis and re-verification of all 5 replays by Gemini 4 Neon (`gemini-4-neon`, high) after Claude rate limit; merged `33277de`.
  - **Area C** (`specs/quint/explore/c-notices/`): model, core replay, and sweeps by Claude Opus 5.5; final sweep results, C4 directed witness (`hoverOverwrittenWitnessTest`), and core replay re-verification by Gemini 4 Neon; merged `7bacb7f`.
  - **Area D** (`specs/bend/explore/d-decisions/`): Claude Opus 5.5; merged `d1d5b7b`; BendTT `--verdict` kernel recheck of all 6 proved laws + 7 `refute_*` facts completed by Gemini 4 Neon once Lean `4.34.0` was installed (`ALL PROOFS CHECK`).
  - **Area E** (`specs/bend/explore/e-data/`): Gemini 4 Neon (`gemini-4-neon`, high; `routing.md` Fallback 1 during Claude rate limit); merged `88674d7`; `--verdict` re-verified (`ALL PROOFS CHECK` on the 13 proved laws + 10 `refute_*` facts).
  - **Model 2 audit & consolidation:** Gemini 4 Neon.

## Executive Summary

Across 5 areas and the 3 CI models, F1 proved **19 universal Bend laws** (kernel-verified by Lean `4.34.0` `--verdict`: 6 in Area D, 13 in Area E) and surfaced **34 findings** (33 across Areas A–E plus 1 from the Model 2 audit; note A3 and D2 describe the same retry trade-off from interleaving vs decision perspectives, and B-R3 shares A1's check-then-spawn window).

**Highest-impact confirmed bugs (replayed on real Rust + git):**

1. **A1 / A2 — Check-then-spawn window lets a commit include unseen staged files or sit on an unseen parent (Rule 4):** `precondition::check` runs before `git` is spawned with no lock held in between; outside `git add` or `git commit` lands silently and the app reports `Succeeded`.
2. **A7 — Pending stale-lock removal can cause `IndexLock::replace` to rename someone else's lock file over `.git/index`:** corrupts `.git/index` while reporting `Succeeded` (shell half replayed on Linux; core does not serialize `RemoveStaleLock` against dispatch).
3. **B-C1 / B-C4 — Cancelling `git pull` (fast-forward or `--rebase`) leaves the repo half-written or uncontinuable (Law 13):** fast-forward pull leaves the new tree in index + worktree with HEAD at the old commit and no undo; `pull --rebase` leaves a paused rebase whose `git rebase --continue` fails.
4. **B-C2 — Cancelling a commit that already published drops its undo point (Law 8 & Law 13):** `finish_undo` prunes on `OpOutcome::Cancelled` even when HEAD moved.
5. **B-R1 — Queued `Skip` (or `Continue`/`Abort`) can land on a different branch's rebase (Law 9):** `conflict::Operation::Rebase { step, total }` omits origin; a Skip clicked on branch `a` dropped commit `b1` from branch `b`.
6. **D1 — Undoing a commit or hunk stage silently drops `git add -N` (intent-to-add) entries (Law 8):** `write-tree`/`read-tree` cannot represent intent-to-add or skip-worktree bits.
7. **E4 — `build_patch(Stage)` silently deletes an unselected `Eol::None` line when no same-text twin exists:** staging one appended line on an unterminated file drops the edited original last line from the index.
8. **E1 / E3 — `diff_text(a, a)` violates Law 2 when `2 * len(a) > max_work`; `Whitespace::IgnoreChange`/`IgnoreAll` equate `Eol::None` with `Eol::Lf`, corrupting `apply` and letting `build_patch` emit patches `git apply` rejects.**
9. **C1 / C2 / C3 — Banner lifecycle bugs:** `ReadFailed` notice survives recovery so the error banner appears on a healthy repo and stays (C1); clicking Dismiss on a success banner also clears an unread stuck error (C2); a stuck error hides a lasting read failure (C3).

### Master Index

| ID | Area | Law / Invariant | Tool & Status | Replay | Proposed Class (F2) |
|---|---|---|---|---|---|
| A1 | A | `writesApplyOnExpectedState` (Rule 4) | Quint `run`: disproved | **confirmed** (R3, R3b, R4) | policy → Quint |
| A2 | A | `commitHasOnlySeenContent` (Rule 4) | Quint `run`: disproved | **confirmed** (R3, R3b) | policy → Quint |
| A3 | A | `noOverwriteOfUnseenChange` (retry; see D2) | Quint `run`: disproved | **confirmed** (R2; matches DECISIONS 2026-12-01) | policy → Quint |
| A4 | A | `progressIfQuiet` (conditional progress) | Quint `run`: disproved | **confirmed** (R1, R1b) | policy → Quint |
| A5 | A | `collisionNeverClassedBug` | Quint `run`: disproved | **confirmed** (R7) | policy → Quint |
| A6 | A | `neverRemovesLiveLock` (Law 12) | Quint `run`: disproved | **confirmed** (R5) | policy → Quint |
| A7 | A | `neverClobbersLock` (Law 12) | Quint witness: disproved (17 steps) | **confirmed** (R6, shell half; Linux) | policy → Quint + invariant → Bend |
| B-C1 | B | `law13NeverHalfWritten` (Law 13, pull ff) | Quint `run` + `verify` (12): disproved | **confirmed** | invariant → Bend (killable decision) |
| B-C2 | B | `law8ChangedKeepsUndo` (Laws 8, 13) | Quint `run` + `verify` (12): disproved | **confirmed** | invariant → Bend (`finish_undo`) |
| B-C3 | B | `noGitStepAfterCancel` (Model 3 fidelity) | Quint `run` + `verify` (12): disproved | **confirmed** (by B-C2) | policy → Quint (drop as bug; update Model 3) |
| B-C4 | B | Law 13 (`pull --rebase` cancel) | Code + replay: disproved | **confirmed** | invariant → Bend (killable decision) |
| B-C5 | B | `noLeftoverLock` (Windows hard kill) | Quint `run` + `verify` (12): disproved | model-only (Windows checklist) | policy → Quint |
| B-C6 | B | `ownFailureNotMasked` | Quint `run` + `verify` (12): disproved | model-only (sub-ms window) | drop |
| B-R1 | B | `law9OnlyTargetMoves` / `controlOnSeenStep` | Quint `run`: disproved | **confirmed** | invariant → Bend (`check_operation`) |
| B-R2 | B | Abort from conflict view aborts paused op | Code reading + replay: disproved | **confirmed** | policy → Quint |
| B-R3 | B | `law10NoPushWhileRebasing` (Law 10) | Quint `run`: disproved (11–14 steps) | model-only (A1 window) | drop (covered by A1) |
| C1 | C | `readBannerClearsOnRecovery` | Quint `run` + `verify` (6): disproved | **confirmed** (core run; app read) | policy → Quint |
| C2 | C | `errorStaysUntilDismissed` | Quint `run`: disproved (26 steps) | confirmed by reading (`crates/app`) | policy → Quint |
| C3 | C | `readBannerShownWhileFailing` | Quint `run` + `verify` (5): disproved | confirmed by reading (`crates/app`) | policy → Quint |
| C4 | C | `successStaysWhileHovered` | Quint witness: disproved (12 steps) | confirmed by reading (`crates/app`) | drop or low-priority policy → Quint |
| D1 | D | U3 `undo_restores_the_index_exactly` (Law 8) | Bend `refute_u3`: disproved | **confirmed** | invariant → Bend |
| D2 | D | W1 `stage_keeps_changes_to_its_path` (see A3) | Bend `refute_w1`: disproved | **confirmed** (matches DECISIONS 2026-12-01) | policy → Quint |
| D3 | D | G2 / U2 (`index.skipHash` guard & undo) | Bend `refute_g2`, `refute_u2`: disproved | **confirmed** (mtime stand-in) | invariant → Bend |
| D4 | D | G3 / U4 (same-content refresh false refusal) | Bend `refute_g3`, `refute_u4`: disproved | **confirmed** (`tasks/024` finding 1) | drop as invariant (policy choice) |
| D5 | D | U1 `undo_restores_exactly_the_recorded_refs` | Bend `refute_u1`: disproved | **confirmed** (decoded malformed row) | invariant → Bend (`UndoEntry` wf) |
| E1 | E | E-D1 `diff_same_is_empty` (Law 2) | Bend `refute_d1`: disproved | **confirmed** | invariant → Bend |
| E2 | E | E-D2b `diff_apply_checks_context` | Bend `refute_d2b`: disproved | **confirmed** | spec question (F2) + invariant → Bend |
| E3 | E | E-D2 / E-D3 (Laws 1 & 3, whitespace/blank) | Bend `refute_d2`, `refute_d3`: disproved | **confirmed** (Rust + `git apply --check`) | invariant → Bend (exact precondition) |
| E4 | E | E-P3 `patch_stage_selection_is_exact` | Bend `refute_p3`: disproved | **confirmed** | invariant → Bend |
| E5 | E | E-P4 `patch_discard_changes_only_selected` (Law 7) | Bend `refute_p4`: disproved | **confirmed** | spec/policy decision + invariant → Bend |
| E6 | E | E-G3 `place_clears_placed_commit` (self-parent) | Bend `refute_g3`: disproved | **confirmed** | invariant → Bend (acyclic precondition) |
| E7 | E | E-G8 `place_outs_have_no_duplicate_columns` | Bend `refute_g8`: disproved | **confirmed** | invariant → Bend (distinct-parents precondition) |
| E8 | E | E-G9 `layout_walk_valid_unconditional` (Law 14) | Bend `refute_g9_*`: disproved | **confirmed** | drop unconditional (keep step laws) |
| M2-1 | Model 2 | `forcePushLeasesOnTheReviewedValue` (Model 2 vs Law 10) | Code audit of Model 2 | confirmed by reading (`step.rs`, `sync_view.rs`) | policy → Quint (Model 2 / PRD alignment) |

---

## Findings by Area

### Area A — Op Queue, Guard & Retry (`specs/quint/explore/a-queue/`)

Source details & ITF traces: `specs/quint/explore/a-queue/FINDINGS.md`, `queue_guard.qnt`. Replayed with real core `step`, `GitRunner`, `StagingRunner`, and `harness::app::App` using a temporary git wrapper script on generated temp repos.

#### A1. A write can run between the guard check and an outside process's write (Rule 4)
- **Law / invariant:** `writesApplyOnExpectedState` — every write applies on the index id and HEAD it carried in `Expect` (Architecture Rule 4).
- **Tool & status:** Quint `run` (`queue_guard.qnt`): disproved (`traces/writesApplyOnExpectedState.itf.json`, 20 steps).
- **Counterexample (code terms):** A hunk stage passes `StagingRunner::apply_outcome`'s lock and index-id check (`I0`), then runs `git apply --cached --check`. An outside process commits and stages `b` (`I2`). `git apply --cached` then takes `index.lock` and applies onto `I2`, returning `OpFinished(Succeeded)`. Every `RunGit` write except whole-file `write_paths` has the same check-then-spawn window (`precondition::check` then `run_one`).
- **Rust:** `crates/shell/src/staging.rs:253`, `:270`; `crates/shell/src/runner.rs:277`, `:415`.
- **Replay:** **confirmed** (R4: outside `git add b.txt` in the window; hunk stage ends `Succeeded` with both `a.txt` and `b.txt` staged on a changed index id).
- **User impact:** A stage or commit lands on an index or HEAD the user never saw while the app reports plain success.
- **Proposed classification:** policy → Quint (interleaving of guard check vs write execution; the one-step accept decision belongs to Bend).

#### A2. A commit can take content (and a parent) the user never saw
- **Law / invariant:** `commitHasOnlySeenContent` — a commit records only content the user saw staged when asking (Rule 4).
- **Tool & status:** Quint `run`: disproved (`traces/commitHasOnlySeenContent.itf.json`, 17 steps).
- **Counterexample (code terms):** `CommitRequested` → `dispatch` emits `RunGit { Commit, expect: (H0, I0) }`. `GitRunner::execute` passes `precondition::check`, `check_refs`, and `rebase::check`. In the window before `run_one`, an outside process commits and stages `b.txt`; `git commit` records `b.txt` on top of the outside commit and returns `Succeeded`. (Even before dispatch, `CommitRequested` carries no request-time `based_on`.)
- **Rust:** `crates/shell/src/runner.rs:277`–`:415`.
- **Replay:** **confirmed** (R3: outside `git add b.txt` included in app commit, `Succeeded`; R3b: outside `git commit --allow-empty` becomes the app commit's parent, `Succeeded`).
- **User impact:** High — in a client centered on reviewing before push, a commit can silently include unreviewed files or sit on an unseen parent.
- **Proposed classification:** policy → Quint (same window as A1; candidate fix: build tree under `IndexLock` / pin commit parent).

#### A3. The retry replaces a real outside change to the same path *(see also D2)*
- **Law / invariant:** `noOverwriteOfUnseenChange` — a retry never replaces a real outside change to the same path that the request never saw.
- **Tool & status:** Quint `run`: disproved (`traces/noOverwriteOfUnseenChange.itf.json`, 22 steps).
- **Counterexample (code terms):** User stages `a` whole (`based_on = I0`). An outside process stages a different version of `a` (`I1`). `precondition::check` returns `PreconditionChanged`; `OpFinished` re-queues once at front (`ops.retry`). After the next read, `dispatch` skips `based_on` for `ops.retry`, and `write_paths` overwrites the outside staged version with the worktree file silently.
- **Rust:** `crates/core/src/step.rs:413`, `:507`, `:981`, `:1027`.
- **Replay:** **confirmed** (R2: outside `git update-index --cacheinfo` "theirs" is silently replaced by worktree "mine", `Succeeded`).
- **User impact:** Partial staging done in another tool during an in-flight stage is replaced without notice. Matches deliberate trade-off in `docs/DECISIONS.md` (2026-12-01).
- **Proposed classification:** policy → Quint (trade-off decision; per-entry blob ids in `DiskState` would close it if desired).

#### A4. A request is refused although no outside process did anything
- **Law / invariant:** `progressIfQuiet` — if no outside process touched `index.lock` since `based_on`, a request is not refused as stale.
- **Tool & status:** Quint `run`: disproved (`traces/progressIfQuiet.itf.json`, 9 steps).
- **Counterexample (code terms):** User commits; while it runs, user stages a hunk from the displayed diff (`based_on = I0`; hunk clicks are not gated by `settled`). Commit rewrites index (`I1`). After the read, `dispatch` sees `stage.based_on != expect.index` and refuses with `Refusal::StaleDiff`. Two rapid hunk clicks on the same diff behave identically.
- **Rust:** `crates/core/src/step.rs:895`; `crates/app/src/repo_view.rs`.
- **Replay:** **confirmed** (R1: commit then hunk stage → `Refused(StaleDiff)`; R1b: two hunk stages from one diff → second `Refused(StaleDiff)`).
- **User impact:** Rapid hunk stages or staging during a commit fail with "the diff is stale" even with zero external activity.
- **Proposed classification:** policy → Quint (app `settled` gating vs patch rebasing on our own index write).

#### A5. An outside change in the window is reported as a bug of ours
- **Law / invariant:** `collisionNeverClassedBug` — an outside collision ends `PreconditionChanged`, never `ErrorClass::Bug`.
- **Tool & status:** Quint `run`: disproved (`traces/collisionNeverClassedBug.itf.json`).
- **Counterexample (code terms):** A hunk stage passes `apply_outcome`'s index check; an outside `git add a.txt` lands before `git apply --cached --check` (or `git apply --cached`). Git prints "patch does not apply", which `staging.rs:297` maps to `ErrorClass::Bug` whenever output lacks `"index.lock"`.
- **Rust:** `crates/shell/src/staging.rs:297`.
- **Replay:** **confirmed** (R7: `Failed(Failure { class: Bug, details: "error: patch failed: a.txt:1 …" })`).
- **User impact:** Users see an internal-bug error instead of "The repo changed" on ordinary races.
- **Proposed classification:** policy → Quint (re-check index id after apply failure before classifying as `Bug`).

#### A6. Stale-lock removal can delete a live process's lock (Law 12)
- **Law / invariant:** `neverRemovesLiveLock` — the app never deletes an `index.lock` held by a live process (Law 12).
- **Tool & status:** Quint `run`: disproved (`traces/neverRemovesLiveLock.itf.json`).
- **Counterexample (code terms):** Snapshot shows `HeldByOther`; user clicks remove lock (`RemoveStaleLock`). While the post-removal read is `Pending`, `remove_stale_lock` checks `state.snapshot` (not `fresh_disk()`), allowing a second `RemoveStaleLock` that deletes a newly acquired live process's `index.lock`. Independently, `lock_to_offer` offers removal for any `HeldByOther` lock lasting 2 s (e.g. a terminal `git commit` waiting in an editor), ignoring `core-design.md`'s "after a cancel and not newer than the kill" rules.
- **Rust:** `crates/core/src/step.rs:448`–`:455`; `crates/shell/src/precondition.rs:466`; `crates/app/src/session.rs:353`; `crates/app/src/sync.rs:208`.
- **Replay:** **confirmed** (R5: second `RemoveStaleLockRequested` while `Pending` emits `RemoveStaleLock` and deletes a live `index.lock`).
- **User impact:** Another live git process loses its lock and races our writes.
- **Proposed classification:** policy → Quint (enforce freshness + lock-age / post-cancel policy).

#### A7. Our own index install can rename someone else's lock file over `.git/index`
- **Law / invariant:** `neverClobbersLock` — `IndexLock::replace` never renames a foreign lock file over `index`.
- **Tool & status:** Quint directed witness `clobberWitness` (17 steps): disproved (`quint run` 20 000 × 30 and `quint verify` 5 steps did not reach it).
- **Counterexample (code terms):** A `RemoveStaleLock` task waits on the background executor while the foreign lock clears, a fresh read sees `Free`, and a whole-file stage acquires `IndexLock`. Then the delayed `RemoveStaleLock` unlinks **our** `index.lock`; an outside process creates its own `index.lock`; `IndexLock::replace` writes to our unlinked fd and renames path `index.lock` (the foreign file) over `index`.
- **Rust:** `crates/shell/src/precondition.rs:226`–`:240`; `crates/core/src/step.rs:448`; `crates/app/src/session.rs:353`.
- **Replay:** **confirmed** on Linux for the shell half (R6: `AddPaths` ends `Succeeded`, `.git/index` contains the foreign lock's bytes, `git status` fails with "index file smaller than expected"). Background-task delay timing not replayed; Windows open-file delete semantics need Windows check.
- **User impact:** Rare (needs slow background task), but corrupts `.git/index` while reporting `Succeeded`.
- **Proposed classification:** policy → Quint (track `RemoveStaleLock` as a serialized op / block dispatch) + invariant → Bend (`replace` verifies lock file identity before rename).

---

### Area B — Multi-Step Operations & Repo Phases (`specs/quint/explore/b-phases/`)

Source details & ITF traces: `specs/quint/explore/b-phases/FINDINGS.md`, `cancel_updated.qnt`, `rebase_flow.qnt`. All 5 replays confirmed on real `core::step`, `GitRunner`, `UndoRunner`, and `shell::read_state` (re-verified by orchestrator).

#### B-C1. A cancelled fast-forward pull is half-written (Law 13)
- **Law / invariant:** `law13NeverHalfWritten` — once an op ends, the repo is unchanged or the whole write is there (Law 13).
- **Tool & status:** Quint `run` + `verify` (bound 12, `cancel_updated.qnt`): disproved (`traces/cancel_updated.law13NeverHalfWritten.itf.json`, `witnessUnixPullRefLocked.itf.json`).
- **Counterexample (code terms):** `GitArgs::Pull { mode: Merge }` is killable in `step.rs:531`. After `git pull` updates index and worktree and prepares `refs/heads/main`, `wait()` polls cancel and sends SIGTERM; git cleans up `main.lock` and exits. Outcome is `Cancelled` and undo is pruned, leaving index + worktree at the new tree while HEAD stays at the old commit.
- **Rust:** `crates/core/src/step.rs:531`; `crates/shell/src/runner.rs:635`, `:740`; `crates/shell/src/git.rs:305`.
- **Replay:** **confirmed** (`replay_pull_ff_cancel_between_index_and_ref`: outcome `Cancelled`, `HEAD == old_tip`, `write-tree == new_tree`, `git status` = `M  a.txt`, no lock left).
- **User impact:** Cancelled pull leaves upstream changes staged with no undo point; a later commit duplicates upstream changes.
- **Proposed classification:** invariant → Bend (one-step decision: which requests are safely killable).

#### B-C2. A cancelled commit that already landed loses its undo (Laws 8 & 13)
- **Law / invariant:** `law8ChangedKeepsUndo` (Law 8) and strict `law13CancelledMeansUnchanged` (Law 13).
- **Tool & status:** Quint `run` + `verify` (bound 12): disproved (`traces/cancel_updated.law8ChangedKeepsUndo.itf.json`, `witnessCommitPublishedThenCancelled.itf.json`).
- **Counterexample (code terms):** `git commit` publishes the commit to `refs/heads/main`. Cancel arrives in the 20 ms poll window or during `post-commit`. `run_one` sees `killed && !success` → `OpOutcome::Cancelled`; `finish_undo` drops the undo point.
- **Rust:** `crates/shell/src/runner.rs:635`; `crates/core/src/step.rs:797`, `:817` (`finish_undo`).
- **Replay:** **confirmed** (`replay_commit_cancel_in_post_commit_hook`: outcome `Cancelled`, HEAD moved to new commit, `undo.entries.len() == 0`, `UndoRequested` → `Refused(NothingToUndo)`).
- **User impact:** App reports "Cancelled", yet the commit exists and cannot be undone.
- **Proposed classification:** invariant → Bend (`finish_undo` decision: base undo retention on disk state / ref movement, not solely `OpOutcome::Cancelled`).

#### B-C3. Git keeps writing after the user's cancel (Model 3 fidelity)
- **Law / invariant:** `noGitStepAfterCancel` (Model 3's comment "Nothing else runs afterwards").
- **Tool & status:** Quint `run` + `verify` (bound 12): disproved (`traces/cancel_updated.noGitStepAfterCancel.itf.json`).
- **Counterexample (code terms):** Cancel is 3 steps (`core::cancel` → `GitRunner::cancel` flag → `wait()` 20 ms poll loop); git writes freely until polled.
- **Rust:** `crates/shell/src/runner.rs:164`, `:740`–`:759`.
- **Replay:** **confirmed** by B-C2's replay (commit published after `OpCancelRequested`).
- **User impact:** None directly; this window enables B-C1 and B-C2.
- **Proposed classification:** policy → Quint (drop as a bug; update Model 3 to model the 3 steps).

#### B-C4. A cancelled `pull --rebase` leaves a rebase git cannot continue (Law 13)
- **Law / invariant:** Law 13 — a cancelled op leaves the repo unchanged or in git's own resumable state.
- **Tool & status:** Found while modelling B-C1; disproved by code replay (open in `cancel_updated.qnt`).
- **Counterexample (code terms):** `GitArgs::Pull { mode: Rebase }` is killable in `step.rs:531` and absent from `rebase::is_sequencer`, so cancel kills git mid-replay instead of deferring to the next pause.
- **Rust:** `crates/shell/src/rebase.rs:33` (`is_sequencer`); `crates/core/src/step.rs:531`; `crates/shell/src/git.rs:314`.
- **Replay:** **confirmed** (`replay_pull_rebase_cancel_mid_replay`: outcome `Cancelled`; `read_state` shows `Rebasing { step: 2, total: 2, pause: Other, conflicts: [] }`; `git rebase --continue` fails with "you have staged changes in your working tree"; only `--abort` recovers).
- **User impact:** App shows a paused rebase and offers Continue (no conflicts), which fails; Skip silently drops the local commit.
- **Proposed classification:** invariant → Bend (same killable-request decision as B-C1).

#### B-C5. A hard kill leaves git's locks behind (Windows)
- **Law / invariant:** `noLeftoverLock` (Model 3's `cleanUp`).
- **Tool & status:** Quint `run` + `verify` (bound 12): disproved (`traces/cancel_updated.noLeftoverLock.itf.json`).
- **Counterexample (code terms):** On Windows, `ProcessTree::terminate` kills the job object immediately without running git's signal handler. `read.rs` never emits `LockState::HeldByUs`, nothing cleans up leftover locks automatically, and `<ref>.lock` is not surfaced in UI at all.
- **Rust:** `crates/shell/src/tree.rs:47`; `crates/shell/src/read.rs:74`–`:78`; `crates/core/src/step.rs:448`.
- **Replay:** model-only (Linux SIGTERM runs git's cleanup handler; see Windows verification checklist).
- **User impact (if confirmed):** Cancelled writes on Windows can leave the repo stuck on `index.lock` or un-updatable branch ref locks.
- **Proposed classification:** policy → Quint.

#### B-C6. Git's own failure can be reported as Cancelled
- **Law / invariant:** `ownFailureNotMasked`.
- **Tool & status:** Quint `run` + `verify` (bound 12): disproved (`traces/cancel_updated.ownFailureNotMasked.itf.json`).
- **Counterexample (code terms):** Between `try_wait() == None` and the cancel-flag check in `wait()`, git exits with its own error; `wait()` still signals the exited group and `killed && !success` reports `Cancelled`.
- **Rust:** `crates/shell/src/runner.rs:740`–`:759`.
- **Replay:** model-only (sub-millisecond window).
- **User impact:** Negligible (user asked to cancel anyway; repo unchanged).
- **Proposed classification:** drop.

#### B-R1. A queued `Skip` (or `Continue`/`Abort`) can land on another branch's rebase (Law 9)
- **Law / invariant:** `law9OnlyTargetMoves` (Law 9) and `controlOnSeenStep`.
- **Tool & status:** Quint `run` (`rebase_flow.qnt`): disproved from `initPausedEdit` (10–22 steps) and `initPausedConflict` (18–19 steps) (`traces/rebase_flow.initPaused*.{law9OnlyTargetMoves,controlOnSeenStep}.itf.json`).
- **Counterexample (code terms):** User clicks `Skip` on branch `a`'s rebase at step 1/2 while a watcher read is pending. `conflict::Operation::Rebase { step: 1, total: 2 }` carries no origin. Outside: `git rebase --abort`, `git switch b`, `git rebase main` (also pauses at step 1/2). The read lands; `check_operation` matches `{ step: 1, total: 2 }` without origin; `rebase::check` checks disk against disk; `git rebase --skip` runs on branch `b`.
- **Rust:** `crates/core/src/conflict.rs:21`, `:294`; `crates/core/src/step.rs:715`, `:1632`; `crates/shell/src/rebase.rs:123`.
- **Replay:** **confirmed** (`replay_skip_lands_on_other_rebase`: `Skip` dispatched and `Succeeded`, moving branch `b` and dropping commit `b1`).
- **User impact:** A conflict-flow click can silently drop a commit from or finish another branch's rebase.
- **Proposed classification:** invariant → Bend (one-step decision: conflict-flow requests carry and check operation origin, like `GuardedRebase`).

#### B-R2. An `Abort` from the conflict view is swallowed by an open rebase draft
- **Law / invariant:** An Abort from the conflict view aborts the paused operation or explains why not.
- **Tool & status:** Found by code reading while modelling `userAbort` (open in `rebase_flow.qnt` — no ghost).
- **Counterexample (code terms):** Interactive rebase editor is open (`RebaseState::Editing`); an outside `git merge` hits a conflict. Clicking Abort in conflict view sends `Event::AbortRequested`, which `step` matches against `state.rebase` first (`Editing` → `Aborted`), emitting no command and no notice while `MERGE_HEAD` remains.
- **Rust:** `crates/core/src/step.rs:147`–`:148`; `crates/app/src/conflict_view.rs:467`; `crates/app/src/rebase_view.rs`.
- **Replay:** **confirmed** (`replay_abort_swallowed_by_rebase_draft`: first `AbortRequested` sets `RebaseState::Aborted` with zero commands/notices and `MERGE_HEAD` intact; second click aborts the merge).
- **User impact:** First Abort click silently does nothing to the conflicted merge.
- **Proposed classification:** policy → Quint (disambiguate events from the two views).

#### B-R3. A force push can run while an outside rebase or merge starts in the check-then-spawn window (Law 10)
- **Law / invariant:** `law10NoPushWhileRebasing`.
- **Tool & status:** Quint `run` (`rebase_flow.qnt`): disproved from `init` (14 steps) and `initEditing` (11 steps) (`traces/rebase_flow.init*.law10NoPushWhileRebasing.itf.json`).
- **Counterexample (code terms):** Push passes `allows_local_writes()` and `precondition::check`; an outside `git rebase` or `git merge` starts in the check-then-spawn window before `git push` spawns.
- **Rust:** `crates/core/src/step.rs:1130`; `crates/shell/src/runner.rs:277`, `:415`.
- **Replay:** model-only (same check-then-spawn window already confirmed in A1/A2).
- **User impact:** Narrow race; `--force-with-lease` still protects the remote.
- **Proposed classification:** drop as a separate finding (covered by A1).

---

### Area C — Notices & Banners (`specs/quint/explore/c-notices/`)

Source details & ITF traces: `specs/quint/explore/c-notices/FINDINGS.md`, `notices.qnt`. Core half replayed in Rust (`invoke-core`, re-verified by orchestrator); `crates/app` half verified by code reading only (headless Linux).

#### C1. The "repository could not be read" banner appears after reads recover, and stays
- **Law / invariant:** `readBannerClearsOnRecovery` — once a read succeeds, the read-failed banner is gone (`repo_view.rs` comment; `DECISIONS 2026-12-01`).
- **Tool & status:** Quint `verify` (6 steps, `traces/verify-readBannerClearsOnRecovery.itf.json`) and `run` (10 steps): disproved.
- **Counterexample (code terms):** `Event::ReadFailed` sets `freshness = Failed` and `notice = Some(ReadFailed)`. `DiskChanged` starts a new read (`Pending`), and `RepoView::session_changed` arms the 2 s `Linger` timer because `failing = Failed || notice is ReadFailed`. `StateRead` succeeds (`freshness = Fresh`), but `apply_read` never clears `state.notice`, so `failing` stays true, the timer fires, and the error banner displays indefinitely on a healthy repo.
- **Rust:** `crates/core/src/step.rs:374`–`:381`, `:603`–`:623`; `crates/app/src/repo_view.rs:835`–`:842`, `:1365`–`:1380`; `crates/app/src/linger.rs:28`–`:54`.
- **Replay:** core half **confirmed by run** (`read_failed_notice_outlives_a_good_read`: `freshness == Fresh` while `notice == Some(ReadFailed)`); app half confirmed by reading.
- **User impact:** A brief transient read failure still flashes a permanent error banner after recovery, defeating the 2 s `Linger` grace period.
- **Proposed classification:** policy → Quint (notice lifecycle belongs to Quint per `specs/BRIEF.md`; avoid duplicating in Bend).

#### C2. Dismissing the success banner also removes an error the user has not dismissed
- **Law / invariant:** `errorStaysUntilDismissed` — errors/refusals/cancels stay until dismissed; later success does not remove them (`DECISIONS 2026-12-01`).
- **Tool & status:** Quint `run`: disproved (26 steps, `traces/run-errorStaysUntilDismissed.itf.json`); `verify --max-steps 10` timed out at 1200 s during step 9.
- **Counterexample (code terms):** A refusal becomes `RepoView::stuck`; an in-flight Fetch succeeds (`show_success`), showing both banners. Clicking Dismiss on `"success-dismiss"` calls `RepoView::dismiss`, which clears `self.stuck`, `success`, and sends `NoticeDismissed`, wiping the unread refusal.
- **Rust:** `crates/app/src/repo_view.rs:1316`–`:1324`, `:1702`–`:1704`.
- **Replay:** confirmed by reading (`crates/app` not run on headless Linux).
- **User impact:** Dismissing "Fetched origin" silently discards an unread error or refusal banner above it.
- **Proposed classification:** policy → Quint.

#### C3. A failed read that lasts is hidden while an error is stuck, or cleared by a branch/commit action
- **Law / invariant:** `readBannerShownWhileFailing` — lasting read failures stay visible after the 2 s grace unless dismissed (`DECISIONS 2026-12-01`).
- **Tool & status:** Quint `verify` (5 steps, `traces/verify-readBannerShownWhileFailing.itf.json`) and `run` (23 steps): disproved.
- **Counterexample (code terms):** (1) `RepoView::stuck` holds a refusal while reads fail and linger fires; `render` has one notice slot and `stuck` shadows `ReadFailed`. (2) `BranchPanel::deliver` and `CommitBox::commit` send `NoticeDismissed` before their action, clearing `Notice::ReadFailed` while `freshness` remains `Failed`.
- **Rust:** `crates/app/src/repo_view.rs:1365`–`:1380`; `crates/app/src/branch_panel.rs:268`–`:273`; `crates/app/src/commit_box.rs:247`; `crates/core/src/step.rs:353`.
- **Replay:** confirmed by reading.
- **User impact:** A repo that stopped updating shows a stale refusal (or nothing) instead of the read failure.
- **Proposed classification:** policy → Quint (needs banner precedence rule).

#### C4. A new success banner under a stationary pointer vanishes after 5 s while hovered
- **Law / invariant:** `successStaysWhileHovered` — hovering restarts/pauses the 5 s success timer (`DECISIONS 2026-12-01`).
- **Tool & status:** `quint run` (10 000 × 30) did not reach two consecutive successes under one hover (`ok`); disproved by directed witness `hoverOverwrittenWitnessTest` (12 steps, `quint test` passes).
- **Counterexample (code terms):** First network op succeeds → pointer enters (`success_hovered = true`, timer cleared). Second network op succeeds while pointer stays on `"success-banner"` → `show_success` resets `success_hovered = false` and arms the 5 s timer; GPUI sends no fresh `on_hover(true)` for a stationary pointer, so the timer clears the banner under the cursor.
- **Rust:** `crates/app/src/repo_view.rs:1278`–`:1283`.
- **Replay:** confirmed by reading (depends on GPUI hover semantics; see Windows checklist).
- **User impact:** Small (banner disappears under cursor if two network ops finish within 5 s).
- **Proposed classification:** drop or low-priority policy → Quint.

---

### Area D — One-Step Decision Functions (`specs/bend/explore/d-decisions/`)

Source details & proofs: `specs/bend/explore/d-decisions/FINDINGS.md`, `decisions.bend`, `LAWS.bend`, `PROOF.bend`. All 5 findings replayed on real `core::step`, `shell::precondition`, `shell::undo`, and `undo_codec`. All 6 holding laws + 7 `refute_*` facts kernel-verified via BendTT (`bend PROOF.bend --verdict` → `ALL PROOFS CHECK` on scratch copy without the 7 disproved TODO laws).

#### D1. Undoing a commit or hunk stage drops intent-to-add (`git add -N`) entries (Law 8)
- **Law / invariant:** U3 `undo_restores_the_index_exactly` (Law 8).
- **Tool & status:** Bend (`refute_u3`): disproved.
- **Counterexample (code terms):** User runs `git add -N c.txt` and stages `a.txt`, then commits (`IndexEffect::Rewrites`). `try_snapshot` saves `git write-tree` (which drops intent-to-add entries); undo runs `git read-tree`, removing `c.txt` from the index (`?? c.txt`). Same mechanism drops skip-worktree / assume-unchanged bits.
- **Rust:** `crates/shell/src/undo.rs:140`, `:329`; `crates/core/src/step.rs:872`, `:908`.
- **Replay:** **confirmed** (after undo, `c.txt` reverted to `?? c.txt` while undo reported `Succeeded`).
- **User impact:** Undo silently loses intent-to-add and sparse-checkout index flags.
- **Proposed classification:** invariant → Bend (Law 8 exactness; fix via byte restore or refusing tree snapshots when special index flags are present).

#### D2. A retried whole-file stage overwrites someone else's staging of the same file *(same root as A3)*
- **Law / invariant:** W1 `stage_keeps_changes_to_its_path` (holds without retry: W1n, proved `--verdict`).
- **Tool & status:** Bend (`refute_w1`): disproved.
- **Counterexample (code terms):** Whole-file stage (`based_on = I0`) collides with an outside `update-index --cacheinfo` on `a.txt` (`I1`). Retry skips `based_on` and overwrites `a.txt` silently. (Same outside change landing before dispatch is refused `StaleDiff`.)
- **Rust:** `crates/core/src/step.rs:404`–`:413`, `:507`, `:981`, `:1027`.
- **Replay:** **confirmed** (outside staged `06d10a5` overwritten with worktree `f719efd`, `OpEnded Succeeded`).
- **User impact:** Matches `DECISIONS 2026-12-01` trade-off; outcome depends on timing.
- **Proposed classification:** policy → Quint (see A3).

#### D3. With `index.skipHash=true`, guard and undo accept over a real index change
- **Law / invariant:** G2 `guard_accepts_only_the_planned_index` and U2 `undo_overwrites_no_index_change` (both hold with default checksum format: G2c, U2c, proved `--verdict`).
- **Tool & status:** Bend (`refute_g2`, `refute_u2`): disproved.
- **Counterexample (code terms):** When `index.skipHash=true` (also enabled by `feature.manyFiles`), the index SHA trailer is zero and `index_id` falls back to `(size, mtime)`. Another process restages a tracked file with same-size bytes within the same mtime tick; `index_id` is unchanged, so guard and undo accept and overwrite the outside staging.
- **Rust:** `crates/shell/src/precondition.rs:120`–`:131`, `:172`; `crates/core/src/undo.rs:283`.
- **Replay:** **confirmed** with mtime stand-in (`set_modified` to simulate coarse tick; natural collision needs FAT32/exFAT/network share).
- **User impact:** Rare (needs `skipHash` + coarse mtime, e.g. FAT32/exFAT USB stick on Windows), but silently breaks guard/undo soundness.
- **Proposed classification:** invariant → Bend (hash bytes when trailer is zero, or include ctime/inode).

#### D4. A same-content index rewrite (`git status` refresh) causes a false refusal
- **Law / invariant:** G3 `guard_ignores_a_refresh` and U4 `undo_ignores_a_refresh`.
- **Tool & status:** Bend (`refute_g3`, `refute_u4`): disproved.
- **Counterexample (code terms):** After an undo (`read-tree` strips stat data), `git status` refreshes stat metadata with identical entries, changing the index checksum; the next write gets `PreconditionChanged` and the next undo is refused with `Changed(Index)`.
- **Rust:** `crates/shell/src/precondition.rs:172`; `crates/core/src/undo.rs:283`; `crates/core/src/step.rs:781`–`:784`.
- **Replay:** **confirmed** (checksum changed `da5fb47…` → `18b5937…` with identical entries; matches `tasks/024` finding 1).
- **User impact:** External `git status` invalidates chained undos and triggers `StaleDiff` on hunks.
- **Proposed classification:** drop as an invariant (soundness G2c/U2c is the invariant; refresh tolerance is a design trade-off — note that comparing trees must include entry flags to avoid worsening D1).

#### D5. `undo::plan` pairs recorded refs with `after_refs` by position (`zip` silently drops extras)
- **Law / invariant:** U1 `undo_restores_exactly_the_recorded_refs` (Law 8).
- **Tool & status:** Bend (`refute_u1`): disproved.
- **Counterexample (code terms):** An `UndoEntry` decoded by `undo_codec::decode` with `point.refs = [main, dev]` and `after_refs = [main]` passes decode; `undo::plan` zips them and ignores `dev`, returning `Ok([RestoreRef main])` even if `dev` moved.
- **Rust:** `crates/core/src/undo.rs:268`; `crates/core/src/undo_codec.rs:248`, `:267`.
- **Replay:** **confirmed** on a decoded malformed row (`decode` succeeded; `plan` returned `Ok([RestoreRef main])`). Live `settle_undo` always builds matching lists.
- **User impact:** Low likelihood (requires malformed SQLite row or future codec bug), violates Law 8 if triggered.
- **Proposed classification:** invariant → Bend (`UndoEntry` well-formedness enforced at `undo_codec::decode`).

---

### Area E — Pure Data Functions (`specs/bend/explore/e-data/`)

Source details & proofs: `specs/bend/explore/e-data/FINDINGS.md`, `diff.bend`, `graph.bend`, `LAWS.bend`, `PROOF.bend`. All 8 findings replayed on real `crates/diff` and `crates/graph` (plus `git apply --check` for E3). All 13 holding laws + 10 `refute_*` facts kernel-verified via BendTT (`--verdict` → `ALL PROOFS CHECK`).

#### E1. `diff_text(a, a, opts)` violates PRD Law 2 when `2 * len(a) > max_work`
- **Law / invariant:** E-D1 `diff_same_is_empty` (PRD Law 2; holds when `2 * len(a) <= max_work`, E-D1b proved `--verdict`).
- **Tool & status:** Bend (`refute_d1`): disproved.
- **Counterexample (code terms):** `a = "x\ny\n"`, `opts.max_work = 3`. `run()` executes `cx.spend(a.len() + b.len())` (4 > 3) before checking equality or common prefix, returns `Err(TooExpensive)`, and `diff_text` emits a whole-file replace hunk deleting and re-adding every identical line.
- **Rust:** `crates/diff/src/lib.rs:69`–`:78`, `:110`.
- **Replay:** **confirmed** (`is_empty=false, hunks=1, stats={added: 2, removed: 2}, note=Some(TooExpensive)`).
- **User impact:** Identical files exceeding `max_work / 2` lines (5M lines at default) appear 100% replaced instead of empty.
- **Proposed classification:** invariant → Bend (PRD Law 2; trivial short-circuit `if a == b` fix).

#### E2. `TextDiff::apply` never verifies `Context` lines against the base text
- **Law / invariant:** E-D2b `diff_apply_checks_context` (`apply.rs:11` `ApplyError::Mismatch` doc says "A context or removed line is not where the diff says it is", whereas `apply.rs:20-21` on `apply()` itself says only "Removed lines are checked against `a` byte for byte").
- **Tool & status:** Bend (`refute_d2b`): disproved.
- **Counterexample (code terms):** `apply` only compares `actual` when `line.kind == LineKind::Removed`; `Context` lines copy `actual` verbatim without comparing text/EOL. A pure-addition diff applies cleanly to completely unrelated text of the same line count.
- **Rust:** `crates/diff/src/apply.rs:11`, `:20`–`:21`, `:54`–`:65`.
- **Replay:** **confirmed** (`d.apply("WRONG1\nb\nWRONG2\n") == Ok("WRONG1\nX\nWRONG2\n")`; pure-add diff applies to `"FOO\nBAR\n"`).
- **User impact:** Low today (test/validation helper); reflects a comment inconsistency between `:11` and `:20-21` rather than a confirmed user-facing bug.
- **Proposed classification:** spec question for F2 (either tighten the `:11` doc comment or check context lines on exact diffs) + invariant → Bend once decided.

#### E3. `Whitespace::IgnoreChange` / `IgnoreAll` equate `Eol::None` with `Eol::Lf`, breaking Laws 1 & 3 and emitting patches `git apply` rejects
- **Law / invariant:** E-D2 `diff_apply_roundtrip` (Law 1) and E-D3 `hunk_context_matches_both_sides` (Law 3).
- **Tool & status:** Bend (`refute_d2`, `refute_d3`): disproved.
- **Counterexample (code terms):** `old = "a\nb"` (`Eol::None`), `new = "a\nb\nc\n"` (`Eol::Lf`), `Whitespace::IgnoreChange`. `lines.rs:54` `trim_end()` strips `\n`, equating `"b"` and `"b\n"`. `hunks.rs:54-58` builds context from `new` (`eol = Lf`), violating Law 3. `d.apply(old)` merges lines into `"a\nbc\n"`, violating Law 1. `build_patch` neither checks nor knows `whitespace`, emitting `" b\n"` without `\ No newline at end of file`, which `git apply --check` rejects. Separately, `ignore_blank_lines: true` + `hunks_with_context` resurrects dropped blank-line changes while `diff.stats` stays stale.
- **Rust:** `crates/diff/src/lines.rs:47`–`:68`; `crates/diff/src/hunks.rs:54`–`:68`, `:91`–`:93`; `crates/diff/src/apply.rs:62`–`:64`; `crates/diff/src/patch.rs:12`–`:14`, `:94`–`:175`.
- **Replay:** **confirmed** in Rust + `git apply --check` (exit 1: `patch does not apply`).
- **User impact:** Mitigated while whitespace-ignore toggle is not yet wired in UI; once exposed, staging from the displayed diff (`app/src/staging.rs:90, 113`) will emit broken patches unless `TextDiff` enforces exactness.
- **Proposed classification:** invariant → Bend (enforce `Whitespace::Exact` & `!ignore_blank_lines` precondition on `build_patch`/`apply`, or scope Laws 1 & 3 explicitly to exact diffs).

#### E4. `build_patch(Stage)` silently deletes an unselected `Eol::None` line when no same-text twin exists
- **Law / invariant:** E-P3 `patch_stage_selection_is_exact` (`verification.md` Bend target 2; holds without `Removed` `Eol::None`, E-P5 proved `--verdict`).
- **Tool & status:** Bend (`refute_p3`): disproved.
- **Counterexample (code terms):** `old = "a\nb"` (`Eol::None`), `new = "a\nc\nd\n"`. User stages only `+d\n`. `widen(Stage)` selects `-b` and looks for an `Added` twin with text `"b"`; finding none, it emits `-b\n\ No newline at end of file\n+d\n`, producing `"a\nd\n"` — silently deleting `b` from the index.
- **Rust:** `crates/diff/src/patch.rs:234`–`:254`.
- **Replay:** **confirmed** (produced `-b\n\ No newline at end of file\n+d\n`).
- **User impact:** Medium — staging a newly appended line on a file without a trailing newline after editing the last line silently drops the original last line.
- **Proposed classification:** invariant → Bend (bug in `widen(Stage)`: synthesize `+b\n` or reject rather than deleting unselected line).

#### E5. `build_patch(Discard)` widens across unselected added lines, diverging from literal PRD Law 7
- **Law / invariant:** E-P4 `patch_discard_changes_only_selected` (PRD Law 7: "Discarding a selection changes only the selected lines"; holds without `Removed` `Eol::None`, E-P5 proved `--verdict`; EOF well-formedness E-P6 proved `--verdict`).
- **Tool & status:** Bend (`refute_p4`): disproved.
- **Counterexample (code terms):** `old = "a\nb"` (`Eol::None`), `new = "a\nc\nb\n"`. User discards only `-b`. At the line level, keeping `b` without a trailing newline while keeping unselected `+c\n` and `+b\n` has no well-formed result (even keeping `c\n` before unterminated `b` would still drop unselected `+b\n`). `widen(Discard)` resolves this by selecting every `Added` line after `at` (`+c\n` and `+b\n`), discarding both unselected lines without reflecting the widened count in `app/src/discard.rs`'s confirmation prompt.
- **Rust:** `crates/diff/src/patch.rs:255`–`:261`; `docs/spec/diff-engine.md:79`.
- **Replay:** **confirmed** (emitted `-c\n-b\n+b\n\ No newline at end of file\n`).
- **User impact:** Medium — discarding one removed EOF line also discards all trailing added lines in the block. The core discrepancy is between PRD Law 7's literal wording and the widening documented in `docs/spec/diff-engine.md:79`.
- **Proposed classification:** spec/policy decision (F2) + invariant → Bend: aligning PRD Law 7 with documented EOF widening requires explicit user approval and a `docs/DECISIONS.md` entry (per change control); alternatively, refuse unwidenable selections or surface widened lines in the confirmation UI.

#### E6. `Layout::place` leaves a lane waiting for `c.id` on a self-parent commit
- **Law / invariant:** E-G3 `place_clears_placed_commit` (holds for acyclic commits: E-G3b proved `--verdict`).
- **Tool & status:** Bend (`refute_g3`): disproved.
- **Counterexample (code terms):** `Commit { id: 0, parents: [0] }` clears lane `0` in Step 2, then Step 3 writes `waits_for: 0`.
- **Rust:** `crates/graph/src/layout.rs:129`–`:174`.
- **Replay:** **confirmed** (`lane_targets() == vec![Some(0)]`).
- **User impact:** Negligible in valid git DAGs (hash-acyclic); matters as an explicit precondition for F3 Bend proofs.
- **Proposed classification:** invariant → Bend (keep E-G3b with explicit precondition `c.id ∉ eff_parents(c)`).

#### E7. Duplicate parents emit duplicate leaving edges and set `merge = true`
- **Law / invariant:** E-G8 `place_outs_have_no_duplicate_columns`.
- **Tool & status:** Bend (`refute_g8`): disproved.
- **Counterexample (code terms):** `Commit { id: 0, parents: [1, 1] }` emits two identical `Edge { column: 0, color: 0 }` and sets `merge: true` (`parents.len() > 1`); `shell/src/history.rs` does not deduplicate parent IDs.
- **Rust:** `crates/graph/src/layout.rs:155`–`:188`; `crates/shell/src/history.rs:197`, `:288`.
- **Replay:** **confirmed** (`merge=true`, two identical edges to column 0).
- **User impact:** Rare (historical git commits with duplicate `parent` headers); visual artifact only — lane invariants E-G1/G2/G4/G5/G6 still hold.
- **Proposed classification:** invariant → Bend (add distinct-parents precondition or deduplicate parents at the `Layout::place` / `history.rs` boundary).

#### E8. `Layout` relies on an unchecked caller contract for topological order and unique commit IDs (Law 14)
- **Law / invariant:** E-G9 `layout_walk_valid_unconditional` (PRD Law 14).
- **Tool & status:** Bend (`refute_g9_nontopo`, `refute_g9_dup`): disproved.
- **Counterexample (code terms):** Non-topological `[1, 0(parent=1)]` leaves lane waiting for `1` forever; duplicate `[0, 0]` emits two rows for `0`.
- **Rust:** `crates/graph/src/layout.rs:98`–`:105`; `crates/graph/src/lib.rs:8`.
- **Replay:** **confirmed** (`rows=2, lane_targets=[Some(1)]`; `rows=2`).
- **User impact:** None while `gix` `Sorting::TopoOrder` and `shallow_order` uphold the contract.
- **Proposed classification:** drop unconditional form; keep single-step Bend laws E-G1, E-G2, E-G3b, E-G4, E-G5, E-G6, E-G7 (Law 14 follows by induction over valid topological walks).

---

### Model 2 Audit (`specs/quint/fetch_vs_local.qnt`)

#### M2-1. Mismatch between Model 2's `reviewed` lease invariant and PRD Law 10 / `confirm_force`
- **Law / invariant:** `forcePushLeasesOnTheReviewedValue` in `specs/quint/fetch_vs_local.qnt` (which leases against the earlier `reviewed` value) vs PRD Law 10 (`docs/PRD.md:267`: "`--force-with-lease` against the last fetched remote value").
- **Tool & status:** Code audit of `specs/quint/fetch_vs_local.qnt` against `core`/`shell`/`app` (not yet modelled in `explore/`).
- **Counterexample (code terms):** The code **satisfies PRD Law 10 as written** (`request_push` at `step.rs:1707-1715` takes the last fetched tracking ref from `disk.refs.refs.get(&tracking)`). However, `fetch_vs_local.qnt` enforces a stricter `reviewed` variable separated from `tracking`. In the app, `SyncStrip::confirm_force` (`sync_view.rs:446-461`) shows the remote branch name (not its commit id) and stays open across watcher `StateRead` updates (`apply_read` never clears `Notice::PushRejected`), and `PushRequested` carries `force_with_lease: bool` rather than an expected OID. Thus an outside `git fetch` + watcher refresh while `confirm_force` is open updates `tracking` and `request_push` leases against the newly fetched value rather than the value present when the rejection occurred.
- **Rust:** `crates/core/src/event.rs` (`PushRequested`), `crates/core/src/step.rs:603`–`:623` (`apply_read`), `:1699`–`:1728` (`request_push`), `crates/app/src/sync_view.rs:348`–`:352`, `:446`–`:461`.
- **Replay:** confirmed by reading (`crates/app` not run on headless Linux; `apply_read` + `request_push` verified directly in `step.rs`).
- **User impact:** Low/moderate: if an outside tool (or a future automatic background fetch) updates the remote-tracking ref while `confirm_force` is open, force push uses the new fetched value. Note that tightening PRD Law 10 to match Model 2's stricter "reviewed value" wording would require change control (user approval + `docs/DECISIONS.md` entry).
- **Proposed classification:** policy → Quint (decide in F2 whether to align Model 2 to PRD Law 10 or tighten `confirm_force` / `PushRequested` and PRD Law 10 via change control).

---

## Status of the Three CI Models

Baseline (Quint `0.25.1`, Apalache `0.47.2`, OpenJDK `17.0.21.1`): `quint run --invariant allInvariants --max-samples 10000 --max-steps 30` passes for all three CI models (`refresh_vs_user` 30 s, `fetch_vs_local` 21 s, `cancel` 4 s). `quint verify --max-steps 10` reports no violation for Models 1 and 2 (16 s, 23 s) and reports a deadlock on Model 3 (end state lacks a stutter step; trace also exposes real post-cancel activity).

| CI Model | Status | `sync:` advanced? | Reason & Updated Location |
|---|---|---|---|
| **Model 1** `specs/quint/refresh_vs_user.qnt` | **`bug`** (out of sync) | **No** (`unconfirmed`) | `shellRun` merges guard check and git run into one atomic step, hiding A1/A2; omits `OpQueue::retry` (A3), request-time `based_on` (A4), and snapshot-based lock check. Updated model: `specs/quint/explore/a-queue/queue_guard.qnt`. |
| **Model 2** `specs/quint/fetch_vs_local.qnt` | **out of sync** (partial match) | **No** (`unconfirmed`) | Wire-level `ops.rs`/`git.rs` matches (`Fetch` touches only tracking refs; `Lease` always emits `--force-with-lease=<ref>:<expected>` without `--force`/`+`). However, `userReviews` → `userForcePush` over-promises relative to `sync_view.rs` + `step.rs::request_push` (M2-1), and no automatic background fetch exists yet. |
| **Model 3** `specs/quint/cancel.qnt` | **`updated` / `bug`** | **No** (`unconfirmed`) | Models `cancel` as one atomic step (real code has 3 steps + 20 ms poll, B-C3), models `cleanUp` / `HeldByUs` which the code never implements (B-C5), and models only one ref (omitting pull index+worktree B-C1/B-C4 and undo pruning B-C2). Updated model: `specs/quint/explore/b-phases/cancel_updated.qnt`. |

None of the three CI models had its `sync:` advanced because none matches the code faithfully without exposing findings.

---

## Summary of Holding Laws & Invariants

- **Bend (`--verdict` kernel-verified via Lean `4.34.0`, 19 universal proofs):**
  - **Area D (6 proved):** `G1` guard accepts only when lock free + HEAD & index id match; `G2c` / `U2c` default-checksum guard and undo never accept over real index changes; `G4` `IndexLock::acquire` decides identically to `check`; `W1n` first-attempt whole-file stage never overwrites another process's change; `U3b` `restore_index_bytes` is exact.
  - **Area E (13 proved — 11 substantive + 2 structural sanity checks):** `E-D1b` Law 2 holds within `max_work` *for the prefix/suffix abstraction in `diff.bend`* (full Myers/Histogram/unique-line-filtering equivalence remains with proptest until F3); `E-P1` *(structural sanity check)* patch header lengths match body counts; `E-P2` `-`-before-`+` run sort preserves semantics; `E-P5` selection → patch is exact for all directions when no `Removed` line has `Eol::None`; `E-P6` `widen` keeps single-change EOF hunks well-formed; `E-P7` `header_start` and multi-hunk delta track emitted lines; `E-G1`, `E-G2`, `E-G3b`, `E-G4`, `E-G5`, `E-G6` core graph lane invariants and checkpoint replay equivalence hold universally; `E-G7` *(structural sanity check)* paging fold associativity.
- **Quint (held within explored bounds):**
  - **Area A:** `noWriteUnderForeignLock` (Law 12, except via A7's foreign-lock rename) and `retryAtMostOnce` (20 000 × 30 sim; 5-step verify); `runningMatches` (10 000 × 30 sim; 5-step verify).
  - **Area B:** `nothingRunsAfterOutcome` (`cancel_updated.qnt`, proved within bound 14); `law11PhaseIsDisk`, `pausedOnlyIfDiskPaused`, `runningHasOp`, `readingHasRead`, `queuedHasRequest`, `abortNotLost` (`rebase_flow.qnt`, held across all 4 starts at 2 000 × 30).
  - **Area C:** `dismissedStaysGone` (verified bound 8); `noticeOnlyForUserOps`, `successOnlyForSucceeded`, `firstCollisionQuiet`, `secondCollisionReported`, `retryNotStranded`, `lockBannerFollowsCondition`, `successCanLeave` (10 000 × 30 sim; verified through step 7 before 1500 s timeout in step 8).

---

## What Was Missed (Unwritten Rules & Spec Questions for F2)

1. **Which operations may be cancelled (B-C1, B-C4):** `step.rs::cancel` and `rebase::is_sequencer` use ad-hoc deny-lists rather than the underlying rule "killable only before local mutations begin" (network phase only, or deferred at pause).
2. **Law 13 meaning when cancel loses the race (B-C2):** Spec question for user — if a write finishes before the kill takes effect, should it be reported as `Succeeded` (keeping its undo) or `Cancelled` with a note that it landed?
3. **Rule 4 scope across write paths (A1, A2):** Currently only whole-file `write_paths` holds `IndexLock` from check through install; commits, hunk patches, discards, and other `RunGit` writes are check-then-spawn, and `CommitRequested` has no request-time `based_on`.
4. **Stale-lock removal & `LockState::HeldByUs` (A6, A7, B-C5):** `read.rs` never produces `HeldByUs`; `core-design.md`'s "after a cancel, not newer than the kill" rules are unimplemented; leftover `<ref>.lock` files are unread; `RemoveStaleLock` is not serialized as an op.
5. **Identity of paused operations (B-R1):** `conflict::Operation` omits branch/orig-head origin for `Rebase`, `Applying`, `Merge`, `CherryPick`, and `Revert`. Also `pause: Other` with zero conflicts offers `Continue` even when git refuses it (B-C4).
6. **Event & notice ownership (B-R2, C1–C3, M2-1):** `AbortRequested` is overloaded across rebase draft and conflict view; `RepoView::dismiss` clears every banner at once (including `PushRejected`); core keeps one "newest wins" notice while "stays until dismissed" lives only in `app` (`RepoView::stuck`), invisible to core-only trace validation; banner precedence (stuck error vs lasting read failure) and `ReadFailed` / `PushRejected` lifetimes are unstated; multiple `dispatch` refusals in one step keep only the last.
7. **`UndoEntry` well-formedness & index-id semantics (D1, D3, D4, D5):** `undo_codec::decode` does not enforce `after_refs` alignment, `Reversal::Never` ⇔ `Reversible::No`, or `RestoreBytes` ⇒ no refs/head restore. Any future tree-compare fix for D4 must include entry flags or worsen D1. Also `staging.rs:74, 191` classifies non-collision `write_paths` failures as `PreconditionChanged`, widening the retry trigger.
8. **Diff & graph undocumented boundaries (E3, E5, E7, E8):** `TextDiff` does not store `whitespace` or enforce exactness in `build_patch`; `hunks_with_context` under `ignore_blank_lines: true` desyncs `stats`; `app/src/discard.rs` confirmation counts omit EOF-widened lines (E5); 4 GiB inputs return empty diff silently (`InputTooLarge`); `Layout` saturates columns at `u16::MAX` and clears `row.merge` on truncated merge commits.

---

## Windows Verification Checklist

Because F1 ran on a headless Linux VPS, the following items require Windows verification when their corresponding fixes or UI checks are run:

- **B-C5 (leftover locks after hard kill):** cancel a fast-forward pull (sleeping `reference-transaction` hook) and a commit (sleeping `post-commit` hook) on Windows; check whether `.git/index.lock` and `.git/refs/heads/main.lock` remain after job-object termination and whether the stale-lock banner appears.
- **B-C1, B-C2:** repeat the pull and commit cancel replays on Windows (`ProcessTree::terminate`).
- **A7:** check whether Windows refuses `remove_index_lock` while `IndexLock` holds an open file handle (open-file sharing / delete-pending semantics differ from Unix unlink).
- **C2, C3, C4:** verify `RepoView::dismiss`, `ReadFailed` banner shadowing, and GPUI `on_hover` behavior across consecutive success banners and tab switches in the native Windows app.
- **D3:** confirm coarse-mtime `index.skipHash=true` behavior on FAT32 / exFAT if relevant.

---

## Cross-Review Summary

- **Areas A–D & consolidation (read-only cross-model review by Gemini 4 Neon `medium`, different family from Claude Opus 5.5 author of Areas A–D):**
  - Verdict: **minor issues only (no blockers)** — all 3 minor items fixed (`C1` narrowed to `policy → Quint` only to keep the Bend ↔ Quint boundary clean; `d-decisions/FINDINGS.md` corrected from "14 laws" to "13 laws" and updated with the completed Lean `4.34.0` `--verdict` recheck; `c-notices/notices.qnt` aligned to `sync: unconfirmed` and `runningMatches` sim count fixed to `10 000 × 30`).
  - Fidelity spot-checks across `core`, `shell`, and `app` confirmed atomic step splits match code, zero forbidden Bend constructs or weakened laws, and keeping `sync: unconfirmed` on CI Models 1–3 is justified.
  - Note for F2/F4: `A7`, `B-C1/B-C4`, `B-C2`, and `B-R1` have both a one-step decision (Bend) and an interleaving/policy surface (Quint) and should receive explicit entries in the "Bend ↔ Quint map" (`docs/spec/verification.md`).
- **Area E & Model 2 audit (read-only cross-model review by Claude Opus 5.5 `medium`, different family from Gemini 4 Neon author of Area E & consolidation):**
  - Verdict: **minor issues only (no blockers)** — E1–E8 confirmed as real Rust behaviors, zero forbidden Bend constructs, zero weakened laws. All 6 review items addressed:
    1. `M2-1` reframed accurately as a mismatch between Model 2's stricter `reviewed` invariant and PRD Law 10 (`docs/PRD.md:267` specifies "last fetched remote value", which `request_push` satisfies; tightening PRD Law 10 requires change control).
    2. `E-D1b` qualified as holding for `diff.bend`'s prefix/suffix abstraction within `max_work` (full Myers/Histogram guarantee stays with proptest).
    3. `E5` counterexample corrected (no valid un-widened line-level result exists; real issue is PRD Law 7 vs `diff-engine.md:79` widening, requiring user approval + `DECISIONS.md` entry if Law 7 is reworded).
    4. `E2` marked as a spec question for F2 due to the doc inconsistency between `apply.rs:11` and `apply.rs:20-21`.
    5. `E7` classification made crisp (`invariant → Bend`, distinct-parents precondition).
    6. `E-P1` and `E-G7` labelled as structural sanity checks (11 of 13 Area E proofs are substantive).

---

## F5 Trace Validation Update (`phase/F5`, baseline `b90712b`)

Phase F5 updated Models 1–3 (`refresh_vs_user`, `fetch_vs_local`, `cancel`) to match the post-P15a–P21 codebase, promoted `notices_core` and `notices` to `specs/quint/`, added the post-P17 `specs/quint/explore/rebase_flow.qnt`, and validated abstract traces from `crates/harness` via `quint compile --target tlaplus` + TLC `v1.8.0` (`rev: ee917f6`) alongside bounded exhaustive `quint verify` (Apalache `0.47.2`).

### New Finding (Open)

#### F5-1. `DiscardPatch` classifies a concurrent worktree edit as `ErrorClass::Bug`
- **Law / invariant:** `strict_discardCollisionNeverClassedBug` in `specs/quint/refresh_vs_user.qnt` (worktree-edit sibling of F1 `A5` / `R17`).
- **Tool & status:** Quint `run` (`refresh_vs_user.qnt`): disproved on `strict_discardCollisionNeverClassedBug`.
- **Counterexample (code terms):** `DiscardRunner::apply_outcome` (`crates/shell/src/discard.rs:245-360`) checks `index.lock`, the index id, and the target file bytes (`:296`), then runs `git apply --check` (`:339`) and `git apply` (`:350`) on the worktree with no lock held. If an editor modifies the file between `:296` and `:339`/`:350`, `git apply` rejects the patch and `discard.rs:355` classifies the failure as `ErrorClass::Bug` without re-checking the worktree file to map collisions to `ErrorClass::PreconditionChanged`.
- **Rust:** `crates/shell/src/discard.rs:296`, `:339`, `:351-356`.
- **User impact:** A concurrent editor save during a hunk/line discard surfaces an internal-bug notice instead of a precondition-changed notice.
- **Status:** Open (out of scope for F5 per `docs/phases/F5-trace-validation.md`; kept as `strict_discardCollisionNeverClassedBug` while `collisionNeverClassedBug` covers the P15b staging boundary `FileStage`/`PatchStage` per `docs/DECISIONS.md` 2026-12-07 Q3).

#### F5-2. `read_state` misclassifies an `intent-to-add` index entry as `' A'` instead of `'DA'` when `HEAD` already contains the path (Law 11)
- **Law / invariant:** Law 11 — app state equals state derived from `.git` on disk (`crates/harness/src/world.rs:2009`).
- **Tool & status:** Sequence-level conformance (`crates/harness/tests/model_based.rs::second_half::model_based_sequences_second_half`, proptest shrunk to 8 steps; pre-existing on `main` `e5a0795`, unrelated to F5's `trace-probe` seam).
- **Minimal reproducer (8 steps):** `WriteFile(0)` → `OutsideCommitAll` → `WriteFile(2)` → `OutsideIntentToAdd` (`git add -N -- ita.txt`) → `StageThenUnstage(2)` (saves index bytes `T1` holding `ita.txt` as `intent-to-add`) → `OutsideCommitAll` (`git commit -a` commits `ita.txt` into `HEAD`) → `InteractiveRebase(2, Squash, Continue)` → `Undo` (restores `T1.index` over the rebased `HEAD` that already contains `ita.txt`).
- **Observed mismatch:** `git status --porcelain` reports `("ita.txt", 'D', 'A', None)` (deleted from `HEAD`→index because index has an `intent-to-add` entry, added in index→worktree), whereas `crates/shell/src/read.rs::read_state` reports `("ita.txt", ' ', 'A', None)`.
- **Status:** Open (product bug in `crates/shell/src/read.rs` / `gix` status mapping, out of scope for F5).

#### F5-3. `Job::landed` returns `false` for killable non-undo ops (`Fetch`, `SetUpstream`, `Worktree*`, `Submodule`, `LfsPull`, `CheckoutPr`)
- **Law / invariant:** `law13CancelledMeansUnchanged` in `specs/quint/cancel.qnt` (clarification in `docs/DECISIONS.md` 2026-12-02: a lost-race write that already published reports `Succeeded`, not `Cancelled`).
- **Tool & status:** Spotted during F5 Model 3 modeling (`crates/shell/src/runner.rs:808-809` `_ => false`); model-only observation (not replayed on real git).
- **Counterexample (code terms):** A killable operation with `takes_undo_point() == false` (for example `Fetch` updating `refs/remotes/origin/main`) publishes its write and is killed before exit; `Job::landed` returns `false`, so `runner.rs` reports `OpOutcome::Cancelled` even though disk changed. Law 8 (no undo point to drop) and Law 13 resumability (repo is not half-written) still hold.
- **Rust:** `crates/shell/src/runner.rs:791-811`.
- **Status:** Open (minor reporting gap, out of scope for F5).

### Trace-Validation Model Notes (F5)

- **Fixed-timestamp repeat commit SHA (`refresh_vs_user.qnt:790`, commit `6a6ec35`):** Because `crates/harness` pins `GIT_AUTHOR_DATE`/`GIT_COMMITTER_DATE` to `2020-01-01T00:00:00 +0000`, a `Commit` after an undo/reset with identical tree, parent, and message produces the exact earlier SHA-1. `refresh_vs_user.qnt`'s `Commit` arm therefore chooses `commitH` from `disk.heads.union(Set(disk.hiHead + 1))` rather than strictly `hiHead + 1` (no invariant weakened; noted because `CheckRefs` in the model can observe a previously seen head id again).

### Status of Earlier Open Quint Findings in F5

- **B-R3 (`law10NoPushWhileRebasing`, check-then-spawn window on `Push`) — still open:** Re-confirmed on post-P17 `specs/quint/explore/rebase_flow.qnt`. While P17 resolved `B-R1` (`Operation::Rebase.origin`), `B-R2` (`RebaseCancelRequested` vs `AbortRequested`), and `R22` (`RebasePause::NoCommit` / `StagedChanges`), an outside process can still start a rebase between `KPush`'s `shellCheck` and `gitRun`, violating `law10NoPushWhileRebasing`. Additionally, an outside `git rebase --abort` between `shellRecheck` (`runner.rs:723`) and `gitRun` (`runner.rs:734`) reaches `controlMismatch` (`git` itself rejects on clean disk so `movedUntargeted` stays false). Per Q3 (`docs/DECISIONS.md` 2026-12-07), `rebase_flow.qnt` is kept in `specs/quint/explore/rebase_flow.qnt` (excluded from `.github/workflows/quint.yml` and `cargo xtask quint-verify`, while trace-validated by `cargo xtask trace-check`).
- **B-C5 (Windows hard-kill leftover locks) — still open (Windows-only):** `specs/quint/cancel.qnt` holds `allInvariants` under Unix `init` (`quint run` 10,000 × 30, `quint verify` 10 steps); Windows `initWindows` remains a known gap pending Windows verification (`B-C5`).
- **CI models `sync:` status:** `refresh_vs_user.qnt`, `fetch_vs_local.qnt`, `cancel.qnt`, `rebase_flow.qnt`, and `notices_core.qnt` are in `specs/quint/` (`sync: 815faa7`); `notices.qnt` remains `sync: unconfirmed` until the UI banner layer (`crates/app`) is verified on Windows.

---

## P22 Resolution Update (`phase/P22`, baseline `815faa7`)

Four F1/F5 findings were fixed or resolved in `P22`, and `B-C5` was formally classified as an OS-level Windows limitation governed by Law 12:
- **F5-2 — Fixed (`57c9cb3`, hardened `815faa7`):** `crates/shell/src/status.rs::read_status` checks `HEAD` tree (requiring blob or symlink mode) for any `EntryStatus::IntentToAdd` path and emits `FileChange::Deleted` for staged status (`DA`), matching `git status --porcelain` (regression test `read_state::f5_2_intent_to_add_over_head_path_reports_deleted_and_added`).
- **F5-1 — Fixed (`d2ccefd`):** `crates/shell/src/discard.rs::apply_outcome` re-checks `version_on_disk` when `git apply` fails and reports `ErrorClass::PreconditionChanged` on concurrent worktree edits (regression test `discard::f5_1_concurrent_worktree_edit_during_patch_discard_is_precondition_changed`; `DiscardPatch` promoted into `collisionNeverClassedBug` in `refresh_vs_user.qnt`).
- **F5-3 — Fixed (`b0319f9`, hardened `815faa7`):** `crates/shell/src/runner.rs::Job::landed` captures pre-run remote refs (`Fetch`), branch upstream (`SetUpstream`), and worktree `.git` file existence resolved against `paths.workdir` (`WorktreeAdd`/`WorktreeRemove`), plus `HEAD` check for `CheckoutPr`, falling back to `true` on unreadable disk (R04) and reporting `OpOutcome::Succeeded` on lost-race cancels (regression tests `runner::f5_3_fetch_cancelled_after_updating_tracking_ref_reports_succeeded` and `runner::f5_3_set_upstream_and_worktree_add_cancelled_after_landing_report_succeeded`).
- **B-R3 & `controlMismatch` check-then-spawn — Accepted trade-offs (`docs/DECISIONS.md` 2026-12-08):** `Push` does not hold `index.lock` over network operations (`--force-with-lease` protects the remote), and `shellRecheck`/`KResolve` → `gitRun` cannot hold `index.lock` across `git` spawn (`git` rejects safely on clean disk so `law9OnlyTargetMoves` holds); `rebase_flow.qnt` promoted to `specs/quint/rebase_flow.qnt` (CI `quint.yml` + `quint-verify`) with `strict_law10NoPushWhileRebasing` and `strict_controlOnSeenStep` preserved.
- **B-C5 — Accepted OS-level limitation (`docs/DECISIONS.md` 2026-12-08, Law 12):** Automatic lock-file cleanup after Windows `TerminateJobObject` was evaluated and rejected (`815faa7`) because `git` CLI does not record PIDs in `.lock` files, so heuristic deletion could remove a live foreign process's lock (violating Law 12). Safe recovery remains the user-confirmed `RemoveStaleLockRequested` flow (`P15a`). `specs/quint/cancel.qnt` keeps `initWindows` and `strict_windowsNoLeftoverLock` honestly open as a Windows-only gap.

