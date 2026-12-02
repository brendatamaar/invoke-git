# Area D findings (F1): one-step decision functions (Bend)

Model that ran this area: Claude Opus 5.5 (`claude-opus-5-5`). Tools: Bend 2.0.40, git 2.43.0. Code checked against `2c212fa`.

## Files

- `decisions.bend`: the reference. The write guard (`precondition.rs` `index_id`, `check`, `check_values`, `IndexLock::acquire`), the whole-file stage path (`step.rs` dispatch `based_on` plus retry, then `runner.rs` and `staging.rs`), the undo decision (`undo.rs` `top`, `plan`, `head_restore`, `current_value`), and what the shell puts back (`shell/src/undo.rs` write-tree, read-tree, byte restore). Every def names its Rust file and function. The checks run in the same order as in the code.
- `LAWS.bend`: 13 laws. `PROOF.bend`: the proofs, plus one `refute_*` fact per disproved law. Each fact is the concrete counterexample, evaluated by the checker.
- Abstractions: ids, paths and blobs are `Nat`. The SHA trailer is collision-free (a checksum id *is* the file's bytes). The index length is its number of entries (in git, restaging a tracked path keeps the size). The shell's check and the acquire that follows see the same disk; the window between them is area A (Quint).

## Status

| Law | Meaning | Status |
|---|---|---|
| G1 `guard_accepts_only_the_expected_disk` | accepted ⇒ no `index.lock`, HEAD and index id as expected | proved |
| G2 `guard_accepts_only_the_planned_index` | accepted ⇒ the index content is the one the write was planned on | **disproved** (D3) |
| G2c `…_checksum` | G2 with the default index format | proved |
| G3 `guard_ignores_a_refresh` | a rewrite with the same content is not refused | **disproved** (D4) |
| G4 `acquire_decides_as_check` | `acquire` decides like `check` | proved |
| W1 `stage_keeps_changes_to_its_path` | a whole-file stage never runs over someone else's change to that path, retry or not | **disproved** (D2) |
| W1n `…_first_attempt` | W1 without a retry, default format | proved |
| U1 `undo_restores_exactly_the_recorded_refs` | accepted undo restores exactly the recorded refs (laws 8, 9) | **disproved** (D5) |
| U2 `undo_overwrites_no_index_change` | accepted undo that rewrites the index finds the content the op left | **disproved** (D3) |
| U2c `…_checksum` | U2 with the default index format | proved |
| U3 `undo_restores_the_index_exactly` | an index-rewriting undo restores the saved index content (law 8) | **disproved** (D1) |
| U3b `undo_restore_bytes_is_exact` | the byte restore is exact | proved |
| U4 `undo_ignores_a_refresh` | a refresh after an op does not take its undo away | **disproved** (D4) |

Totals: 6 proved, 7 disproved, 0 open.

**How each status was checked.** `timeout 600 bend PROOF.bend --verdict` ends in under 1 s. It prints `SOME PROOFS FAIL … 7 TODOs`, and the 7 are exactly the disproved laws, which have no proof def. In a scratch copy with those 7 laws removed, `bend PROOF.bend` prints `ALL PROOFS CHECK` (6 proofs and 7 `refute_*` facts). Initially blocked on Lean v4.34.0; after Lean v4.34.0 was installed on the VPS, the orchestrator re-ran `timeout 600 bend PROOF.bend --verdict` on that scratch copy and confirmed `ALL PROOFS CHECK` via the BendTT kernel.

**Can each check fail?**
- A wrong counterexample (`cx_g2` with equal blobs) fails `refute_g2`.
- Planted reference bugs break the proofs: ignoring `index.lock` breaks G1, G2c and W1n; dropping the `based_on` refusal breaks W1n; dropping the undo index check breaks U2c.

**Replays.** Each one ran in a temporary `crates/shell/tests/f1_d_replay_tmp.rs`, driving the real core `step` and the real shell runners. The driver was copied from `crates/shell/tests/undo.rs`, and each replay used a generated temp repo. Command: `cargo test -p shell --test f1_d_replay_tmp`. All 5 counterexamples reproduced. The file was then deleted; `git diff 3acd572 -- crates` is empty.

## Findings

### D1. Undoing a commit or a hunk stage drops intent-to-add entries (law 8)
- **Law:** U3. An undo that rewrites the index puts back exactly the index content its point saved.
- **Tool, status:** Bend, disproved (`refute_u3`).
- **Counterexample:**
  1. `git add -N c.txt`, then stage `a.txt`.
  2. The app commits: the point is `IndexEffect::Rewrites`, and `try_snapshot` runs `git write-tree` on a copy. write-tree leaves intent-to-add entries out.
  3. Undo: `replay_outcome` runs `git read-tree <tree>`.
  4. `c.txt` is gone from the index and shows as `??`.
- **Rust:**
  - `crates/shell/src/undo.rs:140` (write-tree) and `:329` (read-tree);
  - Rewrites points at `crates/core/src/step.rs:872` (commit) and `:908` (hunk stage/unstage), plus branch, stash, pull and reset points.
- **Replay:** confirmed in code. Index before the commit: `a.txt`, `c.txt (e69de29)`. After the undo: `a.txt` only, and status shows `?? c.txt`. The undo reported `Succeeded`.
- **User impact:** an undo silently turns a `git add -N` file back into an untracked file. By the same mechanism (not replayed), skip-worktree and assume-unchanged bits are lost, which matters in sparse checkouts.
- **Proposed class:** invariant → Bend (law 8 exactness). Possible fixes: restore bytes (as whole-file stage already does), or refuse the snapshot when the index holds entries a tree cannot carry.

### D2. A retried whole-file stage overwrites someone else's staging of the same file
- **Law:** W1. A whole-file stage or unstage of path p never runs over a change to p's entry made by someone else since `based_on`.
- **Tool, status:** Bend, disproved (`refute_w1`). It holds without a retry (W1n, proved).
- **Counterexample:**
  1. The worktree has `a.txt = two`. The user stages the whole file with `based_on = I0`.
  2. Dispatch passes the `based_on` check and sends `RunGit` with `expect = I0`.
  3. Before the shell runs, another process stages a different version of `a.txt` (`git add -p`, here `update-index --cacheinfo`), giving index I1.
  4. The shell refuses with `PreconditionChanged`, and `retries_after_collision` queues a retry.
  5. A fresh read finds I1. The dispatch skips `based_on` because `state.ops.retry == Some(id)`. The shell checks against I1 and accepts.
  6. `git add a.txt` replaces the other process's staged version. The op ends `Succeeded` with no notice.
- **Rust:**
  - `crates/core/src/step.rs:404-413` (retry), `:981` and `:1027` (skip of `based_on`), `:507` (`retries_after_collision`);
  - `crates/core/src/state.rs` (`OpQueue::retry`).
- **Replay:** confirmed in code. Staged by the other process: `06d10a5`. After the app's stage: `f719efd` (the worktree content). Notice: `OpEnded Succeeded`.
- **Control:** the same outside change landing before the dispatch is refused (`Refused { Stage, StaleDiff }`), and the outside version stays. So the outcome depends on timing.
- **User impact:** partial staging done in a terminal or another tool, made while the app's stage was in flight, is replaced without any message.
- **Proposed class:** policy → Quint. DECISIONS 2026-12-01 chose the retry on purpose. The open question is whether a retry may override a change to the same path. Per-entry blob ids (named in that decision as missing) would let the core tell a refresh from a real change.

### D3. With `index.skipHash`, the guard and undo accept over a real index change
- **Law:** G2 / U2. An accepted write or undo finds the index content it was planned on.
- **Tool, status:** Bend, disproved (`refute_g2`, `refute_u2`). Both laws hold for the default format (G2c, U2c, proved).
- **Counterexample:**
  1. `index.skipHash=true` (also set by `feature.manyFiles`), so `index_id` is `size + mtime`.
  2. The app stages `a.txt = two` as a whole file. This is a RestoreBytes undo point.
  3. Another process restages `a.txt = TWO`: same size, and in the same mtime tick.
  4. `index_id` is unchanged, so `precondition::check` returns `Ok`.
  5. Undo is accepted, and `restore_index_bytes` puts back the old index. The other process's staged `TWO` is gone.
- **Rust:**
  - `crates/shell/src/precondition.rs:120-131` (`index_id` fallback), `:172` (index compare);
  - `crates/core/src/undo.rs:283`.
- **Replay:** confirmed in code, with one stand-in. The same tick was produced by resetting the index mtime with `set_modified`. On this ext4 VPS, 0 of 200 back-to-back `git add` pairs shared an mtime, so a natural collision needs coarse timestamps: FAT32 (2 s), exFAT (10 ms), or some network shares.
- **Results:** the guard returned `Ok(())`. The undo `Succeeded`. `a.txt` went from `6333d30` (the other process's) to `5626abf`.
- **User impact:** rare. It needs skipHash plus a coarse-mtime filesystem (for example a repo on a USB stick on Windows). Then someone else's staged change can be overwritten by an app write or an undo.
- **Proposed class:** invariant → Bend (G2 is the guard's core law). Possible fix: when the trailer is zero, hash the bytes, or add ctime and inode to the id.

### D4. A same-content index rewrite (`git status` refresh) is a false refusal
- **Law:** G3 / U4. A rewrite that keeps the index content is not a change.
- **Tool, status:** Bend, disproved (`refute_g3`, `refute_u4`). It is safe, though: G2c and U2c prove there is no false *acceptance*.
- **Counterexample:**
  1. Commit Second, then commit Third, then undo Third. `read-tree` leaves entries without stat data.
  2. `git status` refreshes the index: same `ls-files -s`, new checksum.
  3. `check` refuses with `PreconditionChanged`.
  4. Undo of Second is refused with `Changed(Index)`.
- **Rust:**
  - `crates/shell/src/precondition.rs:172`;
  - `crates/core/src/undo.rs:283`;
  - `crates/core/src/step.rs:781-784` (Rewinding re-bases `after_index`).
- **Replay:** confirmed in code. The id went `da5fb47…` → `18b5937…` with identical entries. Guard result: `Err(PreconditionChanged)`. Second undo: `Changed(Index)`. This matches tasks/024 finding 1.
- **User impact:** after an undo, any editor or terminal `git status` removes the next undo; the user sees a refusal although nothing changed. For stages, the retry hides it for whole files, and hunks get `StaleDiff`.
- **Proposed class:** drop as an invariant; it is a policy and design choice for the user (tasks/024 question 1). Soundness (G2c, U2c) is the invariant to keep. Caveat: see "What was missed" 5 before adopting the tree compare.

### D5. Undo pairs recorded refs with their after values by position, and `zip` drops the extras silently
- **Law:** U1. An accepted undo restores exactly the recorded refs, each to its recorded value.
- **Tool, status:** Bend, disproved (`refute_u1`).
- **Counterexample:**
  1. Build an entry whose `point.refs` is `[main, dev]` and whose `after_refs` is `[main]`.
  2. `undo_codec::decode` accepts it: refs and after_refs are decoded independently.
  3. `dev` is moved by someone else.
  4. `plan` returns `Ok` with one `RestoreRef` (main). `dev` is neither checked nor restored.
- **Rust:**
  - `crates/core/src/undo.rs:268` (`zip`, names never compared);
  - `crates/core/src/undo_codec.rs:248` and `:267`.
- **Replay:** confirmed in code on a decoded entry. Decode: `ok`. Plan: `Ok([RestoreRef main])`. The live path (`settle_undo`) always builds equal lists, so this needs a malformed or hand-edited store row, or a future format bug.
- **User impact:** low likelihood. An undo can report success while leaving a recorded ref unrestored (law 8). It never moves an unrecorded ref, so law 9 holds.
- **Proposed class:** invariant → Bend, as well-formedness of `UndoEntry` (see below). Enforce it in `decode`.

## What was missed (unwritten rules)

1. **`UndoEntry` well-formedness**, relied on but never checked by `decode`:
   - `after_refs` names equal `point.refs` names, in order;
   - `Reversal::Never` / `StashKept` ⇔ `Reversible::No` (a decoded `never`+`yes` goes down the refs path of `plan`);
   - `IndexEffect::RestoreBytes` ⇒ no refs and no head restore (`shell/src/undo.rs:263` returns before restoring refs or head).
2. **What an index id stands for.** It identifies the index content only with a real trailer. With skipHash it is (size, mtime), and the app writes mtimes itself (`staging.rs` `lock.replace(.., Some(modified))`, `restore_index_bytes`). "An id never repeats for different content" is assumed, not stated.
3. **The retry trigger is wider than a collision.**
   - `staging.rs:74` (`invalid`) and `:191` (a failed git child) report every path problem and every git failure in `write_paths` as `PreconditionChanged`, so `retries_after_collision` also retries, for example, `git add` of an ignored path.
   - This is harmless: it fails again and is reported. But DECISIONS 2026-12-01 describes only index or lock changes.
4. **A whole-file stage checks the index only (`based_on`), never the worktree file.** It stages whatever the file holds at run time, even if an editor saved after the user looked. This looks intended, but it is not written down.
5. **tasks/024 question 1 (compare trees instead of checksums)** would fix D4. But write-tree ignores intent-to-add and skip-worktree, so those changes would become invisible to the undo check: a new false acceptance on top of D1. The compare must include entry flags.
6. **Not modelled:**
   - `plan_stash_store` and `plan_discard` beyond their outcome;
   - `check_refs` and `check_stash`;
   - the hunk-stage guard (`staging.rs` `apply_outcome`: lock and index id only);
   - the check-then-spawn window (area A).
   - `crates/shell/src/resolve_undo.rs` reads the index REUC extension for conflict "Resolved" state. It takes no part in the undo decision, so it is not covered.
