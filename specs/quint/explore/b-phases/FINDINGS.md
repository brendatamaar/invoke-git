# F1 area B: multi-step operations and repo phases (Quint)

Exploratory results for `docs/phases/F1-exploratory-formalization.md`, area B.
Written against commit `2c212fa`. Tools: Quint 0.25.1, Apalache 0.47.2
(own server on port 8833), OpenJDK 17, git 2.43.0 (Linux). Nothing under
`crates/` is changed; the replay test was a temporary
`crates/shell/tests/f1b_replay_tmp.rs`, run with
`cargo test -p shell --test f1b_replay_tmp` and then deleted.

Models:

| File | What it models |
|---|---|
| `cancel_updated.qnt` | Model 3 rebuilt from the code: core `cancel`, the shell's cancel flag, the wait loop (`try_wait`, then the cancel check, then SIGTERM/job kill), git's lock cleanup, the outcome rule and `finish_undo`; two git programs (`git commit`, fast-forward `git pull --no-rebase --ff`), Unix and Windows. |
| `rebase_flow.qnt` | The app's rebase lifecycle (`RebaseState`) with the op queue, `dispatch`, the shell's two checks and the git run as separate steps, reads (`apply_read`, `settle_rebase`), the watcher, a force push, and an outside git process (continue, skip, resolve, abort, start a rebase in two steps, start a merge). |

Saved traces are in `traces/` (ITF JSON). Step names below are the model's
action names; each action names its Rust function in a comment.

## Summary

| ID | Invariant | Status | Replay | Proposed class |
|---|---|---|---|---|
| B-C1 | law 13: a cancelled op is never half-written | disproved | confirmed in code | invariant → Bend (decision: which ops are killable) |
| B-C2 | law 8: an op that changed the repo keeps its undo point | disproved | confirmed in code | invariant → Bend (finish_undo decision) |
| B-C3 | Model 3: nothing of the write runs after the cancel | disproved | confirmed by B-C2's trace (code reading for the window) | policy → Quint (Model 3 must be updated) |
| B-C4 | law 13: cancelling `pull --rebase` leaves git's own resumable state | disproved (replay) | confirmed in code: `--continue` refused, only `--abort` recovers | invariant → Bend (same decision as B-C1) |
| B-C5 | no lock of the killed git is left behind | disproved | model-only (Windows; not replayable on Linux) | policy → Quint |
| B-C6 | git's own failure is not reported as Cancelled | disproved | model-only (timing window) | drop |
| B-C7 | no git or hook runs after the outcome is reported | proved within bound 14 (`quint verify`) | n/a | policy → Quint |
| B-R1 | conflict-flow controls land on the step and rebase the user saw (laws 9, 13) | disproved (`quint run` from paused starts) | confirmed in code (`replay_skip_lands_on_other_rebase`) | invariant → Bend (`check_operation` / origin) |
| B-R2 | an Abort from the conflict view aborts the paused operation | disproved (found by code reading, then modelled) | confirmed in code (`replay_abort_swallowed_by_rebase_draft`) | policy → Quint |
| B-R3 | law 10: a rebase or merge in progress is never pushed | disproved (`quint run` from `init`, `initEditing`) | model-only (check-then-spawn window, same as A1) | drop (covered by A1) |
| B-R4..R9 | law 11 phase = disk; Paused only if disk paused; no stuck `RebaseState` (3); abort-at-pause not lost | held across all 4 starts (`quint run` 2000 × 30) | n/a | policy → Quint |


## Cancel (`cancel_updated.qnt`)

Run: `quint run --invariant <inv> --max-samples 10000 --max-steps 30`
(simulator) and `quint verify --apalache-version 0.47.2 --max-steps 12`
(14 for the passing ones; every terminal state of both git programs is
reached within 12 steps). Shortest counterexamples are in
`traces/cancel_updated.<invariant>.itf.json`; the replayed ones are
`traces/cancel_updated.witness*.itf.json` (witness queries that pin the
platform and the step at which the signal lands to the replayed case).

### B-C1. A cancelled fast-forward pull is half-written (law 13)

- **Invariant:** once an op has ended, the repo is unchanged or the whole
  write is there (`law13NeverHalfWritten`).
- **Tool, status:** `quint run` disproved; `quint verify` bound 12 disproved.
- **Counterexample (replayed trace `witnessUnixPullRefLocked`, Unix):**
  1. `git pull --no-rebase --ff` runs (`GitArgs::Pull`, `PullMode::Merge`);
     the user cancels (`step.rs` `cancel`: the op becomes Cancelling, `CancelOp`).
  2. git keeps running until the shell's next poll: fetch, tracking ref,
     worktree files rewritten under `index.lock`, index published, branch
     ref locked (`gitStep` x4).
  3. `wait()` sees the flag and sends SIGTERM to the group (`shellTryWait`,
     `shellCancel`, `shellCheckCancel`).
  4. git dies; its handler removes `refs/heads/main.lock` (`gitDies`).
  5. `run_one`: `killed && !success` → `OpOutcome::Cancelled`; the core drops
     the undo point (`finish_undo`).
  End: index and worktree hold the pulled tree, the branch still points at
  the old commit. The shortest trace (Windows, `pc = 2`) stops even earlier:
  worktree files rewritten, index not yet published.
- **Rust:** `crates/core/src/step.rs:531` (`cancel`: Pull is killable),
  `crates/shell/src/runner.rs:635` and `:740` (`wait`),
  `crates/shell/src/git.rs:305` (`GitArgs::Pull`).
- **Replay: confirmed in code.** Temporary test
  `replay_pull_ff_cancel_between_index_and_ref`: an upstream repo one commit
  ahead, a `reference-transaction` hook that sleeps in state `prepared` when
  `refs/heads/main` is updated, `GitRunner::run(GitArgs::Pull{Merge})`, then
  `GitRunner::cancel` once the hook started. Result: outcome `Cancelled`,
  HEAD = old commit, `git write-tree` = the new commit's tree,
  `a.txt` = new content, `git status` = `M  a.txt` (staged), no lock left.
- **User impact:** after cancelling a pull the user sees staged changes that
  are really the upstream commit, with no undo point, and a later commit
  would duplicate upstream's change.
- **Proposed class:** invariant → Bend. The one-step decision "may this
  request be killed" (`step.rs` `cancel`) is the place to prove that every
  killable request is one atomic git write (or one network step before it);
  `Pull` is not. Quint keeps the interleaving (cancel arrives at any step).

### B-C2. A cancelled commit that already landed loses its undo (law 8)

- **Invariant:** when an op of ours changed the repo, its undo point is kept
  (`law8ChangedKeepsUndo`). The strict law 13 reading
  (`law13CancelledMeansUnchanged`: Cancelled ⇒ unchanged) fails on the same
  trace; Model 3 accepted "Published" for a cancel, so which reading law 13
  means is a spec question (see "What was missed").
- **Tool, status:** `quint run` and `quint verify` (bound 12) disproved.
- **Counterexample (replayed trace `witnessCommitPublishedThenCancelled`):**
  1. `git commit` runs; objects written, ref locked (`gitStep` x2).
  2. the user cancels; the core marks it Cancelling (`userCancel`), the shell
     sets the flag (`shellCancel`), the wait loop is between `try_wait` and
     the flag check.
  3. git renames the lock over the ref: the commit is published (`gitStep`).
  4. SIGTERM arrives (during the post-commit hook, or just before git exits).
  5. `killed && !success` → `Cancelled`; `finish_undo` prunes the point.
- **Rust:** `crates/shell/src/runner.rs:635`, `crates/core/src/step.rs:797`
  (`finish_undo`, arm "Failed or cancelled": line 817).
- **Replay: confirmed in code.** Temporary test
  `replay_commit_cancel_in_post_commit_hook` (real `step()` + `GitRunner` +
  `UndoRunner` + `read_event`): staged change, a `post-commit` hook that
  sleeps 5 s, `CommitRequested`, `OpCancelRequested` once the hook started.
  Result: shell outcome `Cancelled`; notice `OpEnded { Cancelled }`; HEAD
  moved to the new commit; `undo.entries` empty; `UndoRequested` →
  `Refused(NothingToUndo)`. (The replay lands the signal in the hook, step 4
  of the trace; the trace shows the same end without any hook, through the
  20 ms poll window of B-C3.)
- **User impact:** the user is told the commit was cancelled, but it exists
  and the app cannot undo it.
- **Proposed class:** invariant → Bend: the decision in `finish_undo` (keep
  or drop the point given the outcome and what the next read finds) is a
  one-step decision. The fix could be to decide on what disk shows rather
  than on `Cancelled`.

### B-C3. Git keeps writing after the user's cancel (Model 3 fidelity)

- **Invariant:** no git step of the write after the cancel reached the core
  (`noGitStepAfterCancel`; Model 3's comment "Nothing else runs afterwards").
- **Tool, status:** disproved by both (trace: `userCancel`, then `gitStep`).
- **Counterexample:** the cancel is three steps in code: core `cancel` →
  `GitRunner::cancel` sets the flag → `wait()` notices it on its next 20 ms
  poll and only then signals. Git runs freely in between.
- **Rust:** `crates/shell/src/runner.rs:740-759` (`wait`, `POLL` = 20 ms),
  `crates/shell/src/runner.rs:164` (`GitRunner::cancel`).
- **Replay:** confirmed by the B-C2 replay (the commit was published after
  `OpCancelRequested` reached the core). The window itself is by design.
- **User impact:** none by itself; it is what makes B-C1 and B-C2 reachable.
- **Proposed class:** policy → Quint. Model 3 must model the cancel as these
  steps (this file does). Drop as a bug.

### B-C4. A cancelled `pull --rebase` leaves a rebase git cannot continue (law 13)

- **Invariant:** a cancelled op leaves the repo unchanged or in git's own
  resumable state.
- **Tool, status:** found while modelling B-C1 (the cancel model's
  `PullMerge` program does not cover the rebase mode); disproved by replay.
  Open in the model.
- **Counterexample:** `GitArgs::Pull { mode: Rebase }` is cancellable in the
  core and is not a sequencer for the shell (`rebase::is_sequencer` lists
  only rebase/am controls), so its cancel is not deferred, although the
  shell defers exactly this case for an app rebase ("killing git between two
  replayed commits ... leaves a half-written state directory").
- **Rust:** `crates/shell/src/rebase.rs:33` (`is_sequencer`),
  `crates/core/src/step.rs:531` (`cancel`), `crates/shell/src/git.rs:314`.
- **Replay: confirmed in code.** Temporary test
  `replay_pull_rebase_cancel_mid_replay`: two local commits, one upstream
  commit, a `reference-transaction` hook that sleeps when `HEAD` is updated
  with `rebase-merge/msgnum` = 2; cancel. Result: outcome `Cancelled`;
  `read_state` phase `Rebasing { step: 2, total: 2, pause: Other,
  conflicts: [] }`, HEAD detached, `l2.txt` staged. `git rebase --continue`
  (on a copy) fails: "you have staged changes in your working tree";
  `git rebase --abort` restores the old tip cleanly.
- **User impact:** after cancelling a pull the app shows a paused rebase
  whose Continue (offered: no conflicts) fails; only Abort works, and Skip
  would drop the local commit from the result.
- **Proposed class:** invariant → Bend, together with B-C1 (which requests
  are killable).

### B-C5. A hard kill leaves git's locks behind (Windows)

- **Invariant:** once the op has ended, no lock of the killed git remains
  (`noLeftoverLock`; Model 3's `leftoverLockIsOurs` + `cleanUp`).
- **Tool, status:** disproved by both (trace: Windows, killed while
  `index.lock` is held).
- **Counterexample:** on Windows `ProcessTree::terminate` terminates the job
  object, so git's lock cleanup never runs. Nothing in the app removes the
  lock: the shell only ever reports `LockState::Free` or `HeldByOther`
  (never `HeldByUs`), so a leftover `index.lock` blocks every write until
  the user confirms `RemoveStaleLockRequested`, and a leftover
  `refs/heads/<b>.lock` is not shown at all (later ref updates fail).
- **Rust:** `crates/shell/src/tree.rs:47` (`terminate`),
  `crates/shell/src/read.rs:74-78`, `crates/core/src/step.rs:448`
  (`remove_stale_lock`).
- **Replay: model-only.** Not replayable on Linux (SIGTERM lets git clean
  up; SIGKILL only after a 2 s grace git never needs). Windows checklist:
  cancel a fast-forward pull with a sleeping `reference-transaction` hook;
  check for `.git/index.lock` and `.git/refs/heads/main.lock` afterwards.
- **User impact (if confirmed):** after a cancel on Windows the repo stays
  blocked ("another git process") or a branch cannot be updated.
- **Proposed class:** policy → Quint (which leftovers the app clears is
  policy).

### B-C6. Git's own failure can be reported as Cancelled

- **Invariant:** `ownFailureNotMasked`.
- **Tool, status:** disproved by both (trace: `try_wait` returns None, the
  pre-commit hook fails and git exits, then the cancel check sends SIGTERM to
  the exited group; next `try_wait` → `killed && !success` → Cancelled).
- **Rust:** `crates/shell/src/runner.rs:740-759`.
- **Replay: model-only** (a sub-millisecond window between two statements).
- **User impact:** the hook's error is replaced by "Cancelled" for an op the
  user asked to cancel anyway; the repo is unchanged.
- **Proposed class:** drop.

### B-C7. Nothing of the killed process runs after the outcome

- **Invariant:** `nothingRunsAfterOutcome` (outcome reported ⇒ no git or hook
  alive). **Proved within bound 14** (`quint verify`), no violation in 10000
  simulations. `wait()` returns only after the group leader exited, and the
  whole group is signalled. Model 3's own invariants (`neverHalfWritten` on
  one ref, `cancelledMeansUnchangedOrPublished`) also hold in this model
  (bound 14): they do not see the index, the worktree or the undo point.
- **Proposed class:** policy → Quint (keep in Model 3).

## Rebase and repo phases (`rebase_flow.qnt`)

Run: `quint run --init <init> --invariant <inv> --max-samples 2000
--max-steps 30` for four initial states: `init` (the repo just opened,
`open()`'s read in flight), `initEditing` (rebase editor open on a clean
repo), `initPausedEdit` and `initPausedConflict` (the app's own rebase
paused at step 1/2). The three later starts are reached from `init` by the
`run` tests in the file (`quint test --main rebase_flow rebase_flow.qnt`:
`pausedEditReachableTest`, `pausedConflictReachableTest`,
`abortAtPauseTest`, all pass); random walks from `init` alone never reached a
paused app rebase in 5000 runs of 50 steps (witness `witnessGuardedRan`),
which is why the deeper starts exist. `quint verify` was not run on this
model: the machine (2 CPUs, 3 GB) and the model's lists and sets of
records make a useful bound (> 16 steps to a guarded continue) out of reach;
recorded as open.

### B-R1. A Skip (or Continue, Abort) can land on another rebase (law 9)

- **Invariant:** a git run of ours moves only the branch the request was
  planned for (`law9OnlyTargetMoves`); conflict-flow controls land on the
  rebase the user saw (`controlOnSeenStep`).
- **Tool, status:** `quint run` disproved (from `initPausedEdit`; trace
  `traces/rebase_flow.initPausedEdit.law9OnlyTargetMoves.itf.json`).
- **Counterexample (code terms):**
  1. A rebase of branch `a` is paused at step 1/2; the snapshot shows it.
  2. A watcher event requests a read (`DiskChanged` → `request_read`); the
     snapshot is not fresh, so nothing dispatches.
  3. The user clicks Skip: `request_conflict` queues
     `Skip { operation: Rebase { step: 1, total: 2 } }` — the operation has
     no origin.
  4. Outside: `git rebase --abort`, `git switch b`, `git rebase main`, which
     stops at step 1/2 as well.
  5. The read lands (`apply_read`); `settle_rebase` leaves the app's
     RebaseState `Idle` (or turns an app rebase `Paused` → `Idle`).
  6. `dispatch` → `conflict::plan_skip` → `check_operation` compares
     `Rebase { step, total }` only: equal. `resume_rebase` guards only an
     app rebase in `Paused`, so the args stay an unguarded `Skip`.
  7. `rebase::check` without an expected origin checks `origin.branch` at
     `origin.tip` read from the same disk: it always passes. `git rebase
     --skip` runs on `b`'s rebase.
  In the model trace the app's own rebase was paused; its guarded Abort
  failed the re-check, the app went `Idle`, and a Skip queued earlier ran on
  an outside rebase of branch 2.
- **Rust:** `crates/core/src/conflict.rs:21` (`Operation` has no origin),
  `:294` (`check_operation`), `crates/core/src/step.rs:1632`
  (`request_conflict`), `:715` (`resume_rebase`),
  `crates/shell/src/rebase.rs:123` (unguarded origin check).
- **Replay: confirmed in code.** Temporary test
  `replay_skip_lands_on_other_rebase` (real `step()` + shell, steps 1-7
  above, the held read executed after the outside commands). Result: the
  Skip dispatched, outcome `Succeeded`, branch `b` moved from `214d3cc` to
  `8e50211`, `b`'s log is `b2 clean, main, base`: commit `b1` was dropped from
  a branch the user never acted on.
- **User impact:** a click on one paused rebase can drop a commit from, or
  finish, a rebase of another branch started meanwhile by another tool.
- **Proposed class:** invariant → Bend. "A conflict-flow request runs only
  on the operation it was planned for" is a one-step decision
  (`check_operation` / `rebase::check`); the operation identity should carry
  the origin (as `GuardedRebase` already does for the app's own rebase).

### B-R2. An Abort is swallowed by an open rebase draft

- **Invariant (intent):** an Abort from the conflict view aborts the paused
  operation, or tells the user why not.
- **Tool, status:** found by code reading while writing `userAbort`
  (mirrors `step.rs:147-155`); not stated as a model invariant (no ghost);
  open in the model.
- **Counterexample:** the rebase editor is open (`RebaseState::Editing`); an
  outside `git merge` stops on a conflict; the conflict view's Abort sends
  `Event::AbortRequested`, which `step` first matches on `state.rebase`:
  `Editing` → `Aborted`. No request, no notice; the merge stays.
- **Rust:** `crates/core/src/step.rs:147-148`;
  `crates/app/src/conflict_view.rs:467` and `crates/app/src/rebase_view.rs`
  send the same event.
- **Replay: confirmed in code.** Temporary test
  `replay_abort_swallowed_by_rebase_draft`: after `RebasePlanEdited`, an
  outside conflicting `git merge` and a read, `AbortRequested` gives
  `rebase: Aborted`, no command, no queued op, notice `None`,
  `MERGE_HEAD` still present; a second `AbortRequested` runs the abort.
- **User impact:** the first Abort click does nothing visible.
- **Proposed class:** policy → Quint (event routing between two views).

### B-R3. A force push can run while an outside rebase or merge starts in the check-then-spawn window (law 10)

- **Invariant:** a paused (or starting) rebase or merge is never pushed (`law10NoPushWhileRebasing`).
- **Tool, status:** `quint run` disproved from `init` (14 steps, `traces/rebase_flow.init.law10NoPushWhileRebasing.itf.json`) and from `initEditing` (11 steps, `traces/rebase_flow.initEditing.law10NoPushWhileRebasing.itf.json`). Held from `initPausedEdit` and `initPausedConflict` (the core already refuses pushes while `disk.phase` is not clean/bisecting).
- **Counterexample (code terms):**
  1. Repo is clean; the user requests a force push (`userForcePush`).
  2. `dispatch` passes `disk.phase.allows_local_writes()` and spawns `RunGit(Push)`.
  3. The shell runs `precondition::check` (`shellCheck`) and passes (`shellRecheck` is a no-op for non-rebase ops).
  4. In the check-then-spawn window, an outside process starts a rebase (`outsideRebaseDir`, trace from `init`) or a conflicting merge (`outsideMerge`, trace from `initEditing`).
  5. `git push` runs (`gitRun`) while the repo is mid-rebase or mid-merge.
- **Rust:** `crates/core/src/step.rs:1130` (`disk.phase.allows_local_writes()`), `crates/shell/src/runner.rs:277` (`precondition::check`) vs `:415` (`run_one`).
- **Replay: model-only.** Same check-then-spawn window already confirmed in code by Area A (A1/A2); not replayed separately.
- **User impact:** only happens if another git process starts a rebase/merge in the milliseconds between `precondition::check` and `git push`; `git push` still enforces `--force-with-lease`.
- **Proposed class:** drop as a separate finding (covered by A1's check-then-spawn window).

### Rebase model results (B-R4..B-R9)

Full `quint run --init <init> --invariant <inv> --max-samples 2000 --max-steps 30` sweep across all four reachable starts (models and replays authored by Claude Opus 5.5; sweep results collected and all 5 replays re-verified by Gemini 4 Neon):

| Invariant | `init` | `initEditing` | `initPausedEdit` | `initPausedConflict` |
|---|---|---|---|---|
| `law11PhaseIsDisk` (B-R4) | ok | ok | ok | ok |
| `pausedOnlyIfDiskPaused` (B-R5) | ok | ok | ok | ok |
| `runningHasOp` (B-R6) | ok | ok | ok | ok |
| `readingHasRead` (B-R7) | ok | ok | ok | ok |
| `queuedHasRequest` (B-R8) | ok | ok | ok | ok |
| `abortNotLost` (B-R9) | ok | ok | ok | ok |
| `controlOnSeenStep` (B-R1) | ok | ok | **violation** (10 steps) | **violation** (19 steps) |
| `law9OnlyTargetMoves` (B-R1) | ok | ok | **violation** (22 steps) | **violation** (18 steps) |
| `law10NoPushWhileRebasing` (B-R3) | **violation** (14 steps) | **violation** (11 steps) | ok | ok |

Note: `controlOnSeenStep` from `initPausedEdit` also hits the check-then-spawn window (`userContinue` passes `shellCheck` and `shellRecheck`, then an outside continue + outside merge land before `gitRun`), in addition to the missing-origin bug confirmed in `replay_skip_lands_on_other_rebase` (B-R1). All six phase-tracking and abort-at-pause invariants (`B-R4..B-R9`) held with no violations across all four starting states.

## What was missed (unwritten rules)

1. **Which requests may be killed is a rule nobody wrote down.** `step.rs`
   `cancel` keeps a deny-list (stash, conflict flow, cherry-pick, revert,
   interactive rebase, discard, file staging, reset) with a reason each, and
   the shell keeps a second list (`rebase::is_sequencer`). Pull (both
   modes), commit, branch switch, fetch, push, tags, worktree, submodule and
   LFS remain killable. B-C1 and B-C4 show the rule should be "killable only
   while nothing local has been written yet" (fetch half of a pull, network
   half of a push), not a list of request kinds.
2. **"Cancelled" vs "what disk shows".** The outcome is decided by
   `killed && !success`; the undo point follows the outcome, not the disk.
   Law 13 does not say whether an op that completed despite the cancel may
   be reported as Cancelled (Model 3 allowed it, `law13CancelledMeansUnchanged`
   does not). Spec question for the user: should a cancel that lost the race
   be reported as Succeeded (and keep its undo), or as Cancelled with a
   "but it landed" note?
3. **Identity of a paused operation.** `Operation::Rebase { step, total }`
   is the identity for Continue/Skip/Abort; the origin (branch + orig-head)
   is only checked for the app's own rebase (`GuardedRebase`). Rule implied
   by law 9: every conflict-flow request carries the origin it was planned
   on. The same holds for `Applying` (git am has no origin at all) and for
   Merge/CherryPick/Revert (no step either: a Continue meant for one merge
   can conclude another).
4. **Leftover locks after a cancel.** Model 3 assumed the app clears the
   lock its own killed git left (`HeldByUs`). The code never reports
   `HeldByUs`, and ref locks are not read at all. Unwritten: who removes a
   leftover `<ref>.lock`.
5. **One event, two meanings.** `AbortRequested` means "close the rebase
   draft", "abort at the next pause" or "abort the paused operation"
   depending on `RebaseState` (B-R2).
6. **Pause kind "Other" offers Continue that git refuses** (B-C4 end state:
   `pause: Other`, no conflicts, `ContinueGate::Ready`, but `git rebase
   --continue` fails on staged changes). The continue gate looks only at
   conflicts.
7. **Bisecting has no way out in the app.** `Phase::Bisecting` has no
   operation (`Phase::operation` → None), so no Continue/Abort is offered
   and every write except the local ones is refused (`RepoBusy`) until
   `git bisect reset` is run elsewhere. This is a recorded decision
   (DECISIONS 2026-11-30, "`git bisect reset` dari UI di luar scope"), so
   not a finding, but it is the one phase the app offers no exit from.
8. **Check-then-spawn window.** Like Model 1's known gap, the shell's last
   check (`run_one`: `precondition::check`) and `run_child` are two steps;
   an outside git in between is not caught (B-R3).

## Model 3 (`specs/quint/cancel.qnt`) vs the code: **updated** (and **bug**)

Model 3 does not match the code:

- its `cancel` is one atomic step that stops git at once; in the code the
  cancel is three steps and git keeps running until the next 20 ms poll
  (B-C3), which is exactly why `lockRef`/`publish` stay enabled after
  `cancel` in the F1 handoff trace; that trace is real behaviour, not only
  a modelling slip;
- its `cleanUp` (the app removes the lock its killed process left) has no
  counterpart: on Unix git's signal handler removes the lock, on Windows
  nothing does (B-C5), and `LockState::HeldByUs` is never produced by
  `read.rs`;
- it models one ref; the code's cancellable writes include the index and
  the worktree (pull), and the undo point (B-C1, B-C2).

`explore/b-phases/cancel_updated.qnt` is the model rewritten from the code.
Model 3's own invariants still hold there (bound 14), but the stronger
invariants of laws 8 and 13 fail on code-confirmed traces (B-C1, B-C2,
B-C4). Status: **updated** model in `explore/`; the CI model's `sync:` must
not advance until B-C1/B-C2 are decided (fix or law change, user's call).

## Windows verification checklist

- B-C5: cancel a fast-forward pull (sleeping `reference-transaction` hook)
  and a commit (sleeping `post-commit` hook); look for `.git/index.lock`
  and `.git/refs/heads/main.lock` afterwards, and whether the app shows the
  stale-lock banner.
- B-C1, B-C2: the same replays as on Linux (job kill instead of SIGTERM).



