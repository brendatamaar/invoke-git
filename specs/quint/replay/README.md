# Model-to-code replay traces (F6)

Read `specs/BRIEF.md` first; the design is `docs/phases/F6-model-to-code-replay.md` (§1, §2, §4).
Traces are taken from the Quint models and replayed on the real code by `cargo test -p harness --test model_replay`.

## Layout

- `<model>_witnesses.qnt` — one witness module per model. It imports the model unchanged and adds two ghosts: `replayAction` (the model action of the step) and `replayIdx` (how far the case script got).
  - `act(name)` is the model's `step`, split by action name, with the guards `step` puts around each action (search bounds included). So every scripted step is a transition of `step`. `cargo test -p xtask` checks that `act` names exactly the actions of `step`.
  - Each case `<id>` has these parts:
    - `S_<id>`: the model actions in order.
    - `pre_<id>(k)`: a guard on the state before step `k`. It fixes the nondeterministic outcomes the scenario needs.
    - `stepW_<id>`: the scripted step.
    - `w_<id>`: the witness on the last state.
- `traces/<model>/<id>.itf.json` holds Quint's own ITF output, copied byte for byte. Nobody writes or edits these files by hand. Each file follows these rules:
  - `states[0].replayAction == "initW"`.
  - For every `states[k]` with `k >= 1`, `mbt::actionTaken == replayAction == S_<id>[k-1]`. That value names a model action, and never a stutter (`quiescent`, `coreOther`, `ended`).
  - `mbt::nondetPicks` records every nondeterministic value Quint chose.
  - The last state satisfies `w_<id>` (`#meta.status == "violation"` of `not(w_<id>)`).

## Why scripted and not searched

- **Random simulation:** `quint run` on the models never reached these witnesses. Case #1 got 0 hits across 15 seeds × 2000 samples on `refresh_vs_user`.
- **`quint verify`:** Apalache 0.47.2 did not finish depth 6 of `refresh_vs_user` in 7 minutes.
- **What scripting keeps:** each case fixes only the order of actions. Quint's simulator still evaluates every action's enabledness and effect. It picks every nondeterministic value and stops on the first trace that reaches the witness. Nothing in `specs/quint/*.qnt` changes.

Nondeterministic values that the state does not show are also checked on `mbt::nondetPicks` (`Pick` rules in `xtask/src/replay.rs`):

- **`refresh_vs_user`:** no plan refusals, and no request built from a stale diff.
- **`fetch_vs_local`:** the network works, and pushes are forced and accepted by the core.
- **`rebase_flow`:** the worktree is clean.
- **`notices_core`:** these values are limited to what the code can produce: `drops == 0`, `isLatest == true`, `seenLock == diskLock`.
- **`cancel`:** cancels happen only where a hook can pin them. That is `pre-commit` (pc 0, `landed == false`), `post-commit` (pc 4, `landed == true`), or a non-killable pull.

## Running

The commands run on Linux and need only the Quint CLI `0.25.1` (on `PATH` or `~/.local/node22/bin`). No Java, Apalache or TLC is needed. Every `quint` call runs under `timeout`. On other systems the commands print `SKIPPED` unless `INVOKE_TRACE=required` is set.

```bash
# Re-extract all 21 regression traces (about 3 minutes), one model, or one case.
cargo xtask replay-extract
cargo xtask replay-extract --model cancel
cargo xtask replay-extract --case m4_sequencer_recheck_catches_outside_change

# New random traces from the unmodified models (quint run --mbt --n-traces N
# --max-steps 30), written to a temp dir with the traces/ layout, then
# INVOKE_REPLAY_DIR=<dir> cargo test -p harness --test model_replay -- --nocapture.
cargo xtask replay-fresh
cargo xtask replay-fresh --model notices_core --samples 25
```

`replay-extract` tries the manifest seed (`CASES` in `xtask/src/replay.rs`) first. If a trace fails a pick rule, it tries the next seeds and prints the seed to record in the manifest.

`replay-fresh` prints its seed. Set `INVOKE_REPLAY_SEED=<seed>` to reproduce a run and `INVOKE_REPLAY_KEEP=1` to keep the directory. The directory is also kept when the replay fails. Fresh traces start with `mbt::actionTaken == "init"` and may contain stutters. They have no `replayAction`.

After changing a model or a witness module, run `cargo xtask replay-extract` and then `cargo test -p xtask`. The test checks the `act`/`step` parity and the committed traces against the contract above.

## The 21 regression cases

| # | Model | Case | Steps |
|---|---|---|---|
| 1 | `refresh_vs_user` | `m1_check_to_acquire_outside_index` | 9 |
| 2 | `refresh_vs_user` | `m1_commit_check_to_acquire_outside_head` | 9 |
| 3 | `refresh_vs_user` | `m1_patch_stage_stale_diff_refused_in_dispatch` | 14 |
| 4 | `refresh_vs_user` | `m1_stale_lock_removal_blocks_dispatch` | 13 |
| 5 | `refresh_vs_user` | `m1_second_remove_lock_while_pending_refused` | 14 |
| 6 | `refresh_vs_user` | `m1_whole_file_retry_once_then_collision` | 19 |
| 7 | `refresh_vs_user` | `m1_patch_stage_acquire_collision_not_bug` | 7 |
| 8 | `refresh_vs_user` | `m1_read_split_lock_appears_mid_read` | 6 |
| 9 | `refresh_vs_user` | `m1_undo_snapshot_fails_skips_write` | 5 |
| 10 | `fetch_vs_local` | `m2_remote_moves_force_push_rejected` | 8 |
| 11 | `fetch_vs_local` | `m2_outside_fetch_before_read_uses_snap_lease` | 8 |
| 12 | `fetch_vs_local` | `m2_fetch_never_moves_local` | 6 |
| 13 | `cancel` | `m3_cancel_killable_commit_in_hook` | 8 |
| 14 | `cancel` | `m3_cancel_lost_race_after_land_keeps_undo` | 12 |
| 15 | `cancel` | `m3_cancel_non_killable_pull_not_killed` | 10 |
| 16 | `rebase_flow` | `m4_queued_skip_refused_on_swapped_origin` | 16 |
| 17 | `rebase_flow` | `m4_conflict_abort_not_swallowed_by_draft` | 10 |
| 18 | `rebase_flow` | `m4_sequencer_recheck_catches_outside_change` | 15 |
| 19 | `notices_core` | `m5_read_failed_clears_on_fresh_keeps_other_errors` | 7 |
| 20 | `notices_core` | `m5_double_collision_surfaces_notice_no_third_try` | 8 |
| 21 | `refresh_vs_user` | `m1_patch_stage_acquire_outside_head` | 7 |

Each case's scenario is in the comment above its `S_<id>` in the witness module.

### Differences from the design table

- **Undo points in Model 1:** the writes take an undo point, as they do outside a rebase pause (`WriteRequest::takes_undo_point`). Their traces therefore include `shUndoSnap` and `coreUndoSnapshotTaken`.
- **#1, a silent retry:** the refused whole-file stage ends in a silent retry. The retry is queued, and the trace stops after `coreOpFinished`.
- **#2, no `shCheckRefs`:** the trace has no `shCheckRefs`. `run_commit` has no ref check because `expected_refs()` is empty for `Commit` (`refresh_vs_user.qnt` `afterValues`).
- **#7, only one variant:** the trace covers only the `outsideLock` → `outsideRelease` variant.
- **#16, an extra `watcherEvent`:** the read that holds the queued Skip back is the watcher's read after the paused rebase.
