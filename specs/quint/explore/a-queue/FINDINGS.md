# F1 area A: op queue, guard and retry — findings

Model: `queue_guard.qnt` (Quint 0.25.1, Apalache 0.47.2), written against commit `2c212fa`, `sync: unconfirmed`.
Traces: `traces/<invariant>.itf.json` (from `quint run --seed 7 --mbt --out-itf`). The directed witness for A7 is `run clobberWitness` in the model (`quint test --match clobberWitness`).

What the model has that Model 1 does not: the guard check and the git run as separate steps (lock check, value check, `IndexLock::acquire`, install; or lock check, value check, `git apply --check`, `git apply`/`git commit`), `OpQueue::retry` and `enqueue_front`, the `based_on` checks in `dispatch`, reads in two steps (head and index first, lock last, as `read_state` does), outside processes that take, release or leave `index.lock` and write a same-content rewrite or a real change, the app's `settled` gate for file toggles, cancel of a queued op, and stale-lock removal on the background executor.

Every replay below drove the real code (core `step`, `shell::GitRunner`, `shell::StagingRunner`, `harness::app::App`) on a generated temp repo, from temporary tests in `crates/harness/tests/` (`tmp_f1_queue.rs`, `tmp_f1_clobber.rs`, `tmp_f1_class.rs`). All three were run with `cargo test -p harness --test <name>` and then deleted. To put an outside process exactly between the guard check and git's own lock, the shell was given a `git` wrapper script (`Git::detect(<wrapper>)`) that runs the outside git command once and then `exec`s `/usr/bin/git` (git 2.43.0, Linux).

## Summary

| # | Invariant | Status | Replay |
|---|---|---|---|
| A1 | `writesApplyOnExpectedState` (rule 4) | disproved (`quint run`) | confirmed (R3, R3b, R4) |
| A2 | `commitHasOnlySeenContent` | disproved (`quint run`) | confirmed (R3, R3b) |
| A3 | `noOverwriteOfUnseenChange` (retry) | disproved (`quint run`) | confirmed (R2); matches the 2026-12-01 decision |
| A4 | `progressIfQuiet` (conditional progress) | disproved (`quint run`) | confirmed (R1, R1b) |
| A5 | `collisionNeverClassedBug` | disproved (`quint run`) | confirmed (R7) |
| A6 | `neverRemovesLiveLock` (law 12, lock removal) | disproved (`quint run`) | confirmed in core and shell (R5) |
| A7 | `neverClobbersLock` | disproved by the directed witness `clobberWitness` (17 steps); `quint run` (20 000 × 30) and `quint verify` (5 steps) did not reach it | confirmed on Unix (R6), with the timing step simulated |
| A8 | `noWriteUnderForeignLock` (law 12) | held: `quint run` 20 000 × 30; `quint verify`: no violation within 5 steps | n/a; but A7 lands a write with someone else's lock file |
| A9 | `retryAtMostOnce` | held: `quint run` 20 000 × 30; `quint verify`: no violation within 5 steps | n/a |
| A10 | no stuck queue (deadlock check, `quiescent` stutter) | open: no deadlock within 5 steps (`quint verify`) | n/a |
| A11 | `runningMatches` (core and shell agree on the running op) | held: `quint run` 10 000 × 30; `quint verify`: no violation within 5 steps | n/a |

`quint verify --invariant heldInSimulation` covers A7, A8, A9, A11 and the deadlock check; see "Bounded verify" at the end.

## Findings

### A1. A write can run between the guard check and an outside process's write (rule 4)

- **Invariant:** every write applies on the index id and HEAD it carried in its `Expect`.
- **Tool and status:** `quint run`: disproved (trace `traces/writesApplyOnExpectedState.itf.json`, 20 steps).
- **Counterexample, in code terms:** a hunk stage is dispatched with `Expect` = index I0 (`step.rs` `dispatch`). `StagingRunner::apply_outcome` finds no `index.lock` and index id I0 (`staging.rs:253`), then runs `git apply --cached --check`. An outside process commits and stages `b` (index I2, HEAD moved). `git apply --cached` (`staging.rs:270`) takes the lock itself and applies the patch to I2: `OpFinished(Succeeded)`. The same window exists for every `RunGit` write that is not a whole-file stage: `runner.rs:277` (`precondition::check`) runs before `run_one` (`runner.rs:415`) and nothing holds the lock in between. Only `staging.rs` `write_paths` (whole-file stage) holds `IndexLock` from check to install, so it does not have the window.
- **Rust:** `crates/shell/src/staging.rs:253`, `:270`; `crates/shell/src/runner.rs:277`, `:415`.
- **Replay:** confirmed. R4: a hunk patch with an outside `git add b.txt` between the index check and `git apply --cached` ends `Succeeded`; the index then holds both `a.txt` and `b.txt`, and its id differs from `Expect`. R3/R3b (commit) below.
- **User impact:** a stage or commit lands on an index or HEAD the user never saw, and the app reports plain success.
- **Proposed classification:** policy → Quint (where the check sits relative to the git run is an interleaving question; the one-step "accept iff expected = disk and no foreign lock" decision is already Bend's).

### A2. A commit can take content (and a parent) the user never saw

- **Invariant:** a commit records only content the user saw staged when asking (apart from the user's own queued writes).
- **Tool and status:** `quint run`: disproved (trace `traces/commitHasOnlySeenContent.itf.json`, 17 steps).
- **Counterexample, in code terms:** `CommitRequested` → `dispatch` emits `RunGit { Commit, expect: (H0, I0) }`. `GitRunner::execute` passes `precondition::check` (`runner.rs:277`), `check_refs` and `rebase::check`. An outside process commits, then runs `git add b`. `git commit` (`run_one`) commits the outside `b` on top of the outside commit. `OpFinished(Succeeded)`.
- **Rust:** `crates/shell/src/runner.rs:277` to `:415`.
- **Replay:** confirmed. R3: an outside `git add b.txt` in the window; the app's commit contains `b.txt` and `c.txt`, `Succeeded`. R3b: an outside `git commit --allow-empty` in the window; the app's commit's parent is the outside commit, not the HEAD in `Expect`, and it still ends `Succeeded`.
- **User impact:** in a client built around reviewing before push, a commit can include a file the user never reviewed, or sit on a parent the user never saw.
- **Proposed classification:** policy → Quint (same window as A1; candidate fix in a later phase: hold the lock or re-check inside git's lock, e.g. commit from a tree built under `IndexLock`).

### A3. The retry replaces a real outside change to the same path

- **Invariant:** a retry (or any write) never replaces a real change that another process made to the path, if the user's request never saw that change.
- **Tool and status:** `quint run`: disproved (trace `traces/noOverwriteOfUnseenChange.itf.json`, 22 steps).
- **Counterexample, in code terms:** the user stages `a` whole (`FilesRequested`, `based_on` = I0). An outside process stages its own version of `a` (index I1) before the watcher's debounce fires. `dispatch` runs the request against the still-fresh I0 snapshot; `precondition::check` refuses with `PreconditionChanged`. `OpFinished` sees `retries_after_collision` and queues the request again at the front (`step.rs:413`, `ops.retry`). After the next read, `dispatch` skips the `based_on` check for the retry (`step.rs:1027`), and `write_paths` replaces the outside version of `a` with the worktree's. No notice is shown.
- **Rust:** `crates/core/src/step.rs:413`, `:507`, `:981`, `:1027`.
- **Replay:** confirmed. R2: the outside process runs `git update-index --cacheinfo` with a blob "theirs" for `a.txt`, then `FilesRequested(based_on = I0)` is sent. The outcome is `Succeeded` with no refusal notice; the index entry is now the worktree blob ("mine") and "theirs" is gone from the index.
- **User impact:** someone else's staged version of the file the user stages is replaced silently. The user's intent (stage the worktree file) is met, but rule 4 says a moved index refuses.
- **Proposed classification:** policy → Quint. This is the deliberate trade-off recorded in DECISIONS 2026-12-01 ("does not depend on what the index held"). The model shows its exact cost: it is safe for same-content rewrites and for changes to other paths, and loses an outside change to the same path. A per-entry blob id in `DiskState` (the decision's own note) would let the retry check only the paths it writes.

### A4. A request is refused although no outside process did anything

- **Invariant:** if no outside process took, released or left `index.lock` after the read the request was based on, the request is accepted.
- **Tool and status:** `quint run`: disproved (trace `traces/progressIfQuiet.itf.json`, 9 steps).
- **Counterexample, in code terms:** the user commits; while the commit is running they stage a hunk from the diff on screen (`based_on` = I0; hunk clicks are not gated by `settled`). The commit rewrites the index (I1). After the read, `dispatch` finds `stage.based_on != expect.index` (`step.rs:895`) and refuses with `StaleDiff`. Two quick hunk clicks on one diff behave the same way.
- **Rust:** `crates/core/src/step.rs:895`; `crates/app/src/repo_view.rs` (hunk clicks call `deliver` directly, file toggles wait for `settled`).
- **Replay:** confirmed. R1 is the exact trace: a commit (index id `a441…` → `c3a6…`), then a hunk stage `based_on` the old id → `Refused(StaleDiff)`. R1b: two hunks staged from one diff → the second is `Refused(StaleDiff)`.
- **User impact:** quick successive hunk stages, or a hunk stage while a commit runs, show "the diff is stale" even though only the user's own writes happened.
- **Proposed classification:** policy → Quint. The core cannot tell its own index writes from outside ones. Options for a later phase: gate hunk clicks like file toggles (app), or rebase a patch whose `based_on` is the index the previous op of ours produced.

### A5. An outside change in the window is reported as a bug of ours

- **Invariant:** a write that collides with an outside process ends `PreconditionChanged`, never `ErrorClass::Bug`.
- **Tool and status:** `quint run`: disproved (trace `traces/collisionNeverClassedBug.itf.json`).
- **Counterexample, in code terms:** a hunk stage passes the index-id check in `apply_outcome`. An outside `git add a.txt` lands before `git apply --cached --check` (or before the real apply). git says "patch does not apply"; `staging.rs:297` maps any output without "index.lock" to `ErrorClass::Bug` ("one we built wrong").
- **Rust:** `crates/shell/src/staging.rs:297`.
- **Replay:** confirmed. R7: `Failed(Failure { class: Bug, details: "error: patch failed: a.txt:1 … patch does not apply" })`.
- **User impact:** the user sees an internal-error message ("bug") for an ordinary collision, and it is not handled as "The repo changed".
- **Proposed classification:** policy → Quint (error classification after a collision; the fix is to re-check the index id after a failed apply before choosing the class).

### A6. Stale-lock removal can delete a live process's lock

- **Invariant:** the app never deletes an `index.lock` that a live process holds (law 12).
- **Tool and status:** `quint run`: disproved (trace `traces/neverRemovesLiveLock.itf.json`).
- **Counterexample, in code terms:** a lock is left by a crashed git; the snapshot shows `HeldByOther`; the user removes it (`remove_stale_lock` → `RemoveStaleLock` → `remove_index_lock`). The DiskChanged read is still pending, so the core still shows the old snapshot. `remove_stale_lock` checks `state.snapshot`, not `fresh_disk()` (`step.rs:453`), so a second click emits `RemoveStaleLock` again. A live git takes the lock; the background task deletes it. More generally, `lock_to_offer` (`app/src/sync.rs:208`) offers removal for any `HeldByOther` lock lasting two seconds, for example a terminal `git commit` waiting in its editor.
- **Rust:** `crates/core/src/step.rs:448`–`:455`; `crates/shell/src/precondition.rs:466`; `crates/app/src/session.rs:353`; `crates/app/src/sync.rs:208`.
- **Replay:** confirmed. R5 used real `step` and real `remove_index_lock`. A second `RemoveStaleLockRequested` while freshness is `Pending` emits `RemoveStaleLock`, and `remove_index_lock` then deletes a freshly created (live) `index.lock`.
- **User impact:** after the user agrees to "remove the lock", another git (terminal commit, editor) loses its lock, and its index write races ours.
- **Proposed classification:** policy → Quint. `docs/spec/core-design.md` says removal is offered "after a cancel … only when it is not newer than the kill". The code implements neither condition (see "What was missed").

### A7. Our own index install can rename someone else's lock file over the index

- **Invariant:** `IndexLock::replace` never renames a lock file that is not ours over `index`.
- **Tool and status:** `quint run` (20 000 × 30) did not reach it. The directed witness `run clobberWitness` (17 steps) passes, so the state is reachable in the model.
- **Counterexample, in code terms:** the user removes a lock that a live outside git holds. `RemoveStaleLock` waits on the background executor (`session.rs:353`). The outside git releases; a read shows `Free`; the user stages a file. `write_paths` takes `IndexLock`. Only then does the background task run `remove_index_lock`, which deletes **our** lock. An outside git creates its own `index.lock`. `lock.verify` passes (the index has not changed), and `replace` writes to our (now unlinked) file and renames the path `index.lock`, which is the outside file, over `index` (`precondition.rs:237`).
- **Rust:** `crates/shell/src/precondition.rs:226`–`:240`; `crates/core/src/step.rs:448`; `crates/app/src/session.rs:353`.
- **Replay:** confirmed on Linux for the shell half. R6 ran a real `GitRunner` with `AddPaths`; while git ran on the private index, the wrapper did what the pending task and the outside git do (`rm index.lock`, the same single `remove_file` as `remove_index_lock`, then create a new `index.lock`). The outcome was `Succeeded`, the index file now holds the outside lock's bytes, and `git status` fails with "index file smaller than expected". Not replayed: the delay of the background task past a full read and a new dispatch. That step is timing only, and nothing in the core prevents it. On Windows, deleting a file we hold open behaves differently; this needs a Windows check.
- **User impact:** rare (it needs a slow background task), but the index is corrupted while the app reports success.
- **Proposed classification:** policy → Quint for the ordering: no dispatch while a `RemoveStaleLock` is outstanding, or the core records the removal as an op. Also a candidate Bend decision: `replace` accepts only a lock it still owns (compare the file identity before renaming).

### Held invariants

- **A8 `noWriteUnderForeignLock` (law 12):** no write of ours lands while another process holds `index.lock`. It holds because every write path either creates the lock itself with `create_new` (`IndexLock::acquire`) or lets git take it (git fails on a held lock and `classify.rs` maps that to `PreconditionChanged`). A7 is the one way around it: the lock is ours by name only.
- **A9 `retryAtMostOnce`:** a request is retried at most once.
- **A10 no stuck queue:** with cancel of queued ops modelled, `quint verify` finds no deadlock within 5 steps (a weak bound). A stale lock with a write queued is left only through cancel, because `remove_stale_lock` refuses while anything is queued. That is by design but unwritten: the user must cancel the queued write before the lock can be removed.

## What was missed (unwritten rules found)

1. **`LockState::HeldByUs` is never produced.** `read.rs:74` reports every `index.lock` as `HeldByOther`, including our own `IndexLock` during a whole-file stage. `core-design.md` says "present and not created by us → HeldByOther". The core's `remove_stale_lock` and `lock_to_offer` rely on "nothing of ours runs or is queued, so the lock is not ours". A7 shows that this misses the `RemoveStaleLock` task still pending on the background executor.
2. **Stale-lock removal rules in `core-design.md` are not implemented.** The spec says "after a cancel" and "not newer than the kill". The code offers removal for any foreign lock that lasts two seconds and does not require a fresh snapshot (A6).
3. **The guard protects only the window from dispatch to run, and only whole-file staging closes it.** `Expect` is the fresh snapshot at dispatch, not what the user saw at request time. A commit has no request-time `based_on`, so an outside `git add` that lands while the commit waits in the queue (or before the watcher read) is committed without any check (model `commitHasOnlySeenContent`; only the window variant was replayed). Rule 4 as written ("refuses if disk changed") holds only for `write_paths`. Every other write is check-then-run.
4. **The core cannot tell its own index writes from outside ones,** which gives A4. The app works around this for file toggles (`settled` gate) but not for hunks, lines or discards.
5. **Undo after a write in the window** (not modelled; area D): the undo snapshot is taken before the guard check, and `after_index` is read after the write. After R4, undoing the hunk stage would restore the pre-window index and drop the outside `b.txt` as well. Worth a replay in area D.
6. **`ops.retry` stays set after its op is cancelled from the queue.** This is harmless because op ids are unique, but it is a stale field `OpQueue`'s comment does not mention.
7. **`ReadFailed`** (`Freshness::Failed`) was not modelled. The queue waits until the next `DiskChanged` or `RefreshRequested`. This is by design and documented in `step.rs`.

## Model 1 (`specs/quint/refresh_vs_user.qnt`) against the code

Status: **bug** (and out of sync). An up-to-date model of the same area is `explore/a-queue/queue_guard.qnt`; the CI model was not edited.

- **Check/run split:** `shellRun` checks and writes in one step (the known gap). With the split, Model 1's own invariant `writesApplyOnExpectedValues` is violated by the code (A1, replayed R3/R3b/R4). The CI model stays green only because of the merge.
- **Retry:** missing. There is no `OpQueue::retry`, `enqueue_front` or skipped `based_on`; a failed write simply ends. A3 is outside its reach.
- **Expect source:** Model 1 puts `expectIndex`/`expectHead` on the command at request time. In the code, `Expect` is taken from the fresh snapshot at dispatch, and only patch, discard and whole-file requests carry a request-time `based_on`, which is checked in `dispatch`.
- **Dispatch lock check:** Model 1's `dispatch` reads `disk.locked` (the real disk); the code reads the snapshot's `lock` (`dispatch` → `fresh_disk().lock`). The model is therefore stronger than the code.
- **Reads:** one atomic step, where the code reads head and index, then the lock. This did not matter for any finding here.

## Bounded verify

`timeout 1800 quint verify --apalache-version 0.47.2 --invariant heldInSimulation --max-steps 10 queue_guard.qnt` (A8 `noWriteUnderForeignLock`, A7 `neverClobbersLock`, A9, A11, plus the deadlock check): **open; no violation and no deadlock within 5 steps.** Apalache took about 5 minutes per step from step 4 and hit the 30-minute `timeout` while checking step 6 (the last log line is `State 5: state invariant 4 holds`). The Apalache server was then stopped. The model's actions did not change after this run started; only `collisionNeverClassedBug` and `run clobberWitness` were added afterwards.

The findings above need 9 to 22 steps, so a 10-step bound is weak for this model. The simulation and the directed witness carry most of the weight. No check in this model has yet been seen to fail on a planted bug in the real code (BRIEF fidelity rule); that remains open for F3/F4.
