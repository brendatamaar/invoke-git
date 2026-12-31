# Spec — Core design

How Invoke Git works, written to code from. This file covers the core; `diff-engine.md`, `commit-graph.md` and `verification.md` cover the rest.

## Crate layout

Nine crates in one Cargo workspace; the dependency rule is that nothing under `core` may do IO, so `diff`, `graph`, `highlight` and `core` are testable without a disk.

```mermaid
flowchart TB
  app["app<br/>binary crate; wires ui, core, shell"]
  ui["ui<br/>GPUI views and component layer"]
  shell["shell<br/>gix, git CLI, notify, SQLite store, keyring"]
  tokens["tokens<br/>design tokens, JSON to Rust consts"]
  core["core<br/>pure step(), state, events, commands"]
  askpass["askpass<br/>tiny binary git runs for auth prompts"]
  diff["diff<br/>diff engine, patch building, staging"]
  graph["graph<br/>lane layout, row records"]
  highlight["highlight<br/>tree-sitter parse, theme mapping"]
  app --> ui
  app --> shell
  ui --> tokens
  ui --> core
  shell --> core
  shell -. named pipe .- askpass
  core --> diff
  core --> graph
  core --> highlight
```

Arrows point from a crate to what it depends on. `ui` also reads `diff`, `graph` and `highlight` output types to render them (not drawn). `askpass` is not linked into the app: git launches it, and it talks to `shell` over a named pipe.

## Core types

The core is one pure function per repo: `step(state, event) -> (state, commands)`. It never touches the disk, the network or the clock; the shell does, and reports back with events.

```rust
pub struct RepoState {
    pub id: RepoId,                 // root commit id + normalized remote URL
    pub head: Head,                 // Branch(name) | Detached(oid) | Unborn(name)
    pub phase: Phase,               // what git itself is in the middle of
    pub status: StatusSnapshot,     // index + worktree changes, versioned
    pub refs: RefsSnapshot,         // branches, tags, remotes, upstream ahead/behind
    pub ops: OpQueue,               // running and queued long operations
    pub undo: UndoStack,
    pub lock: LockState,            // Free | HeldByUs | HeldByOther
}

pub enum Phase {
    Clean,
    Merging { conflicts: Conflicts },
    Rebasing { step: u32, total: u32, conflicts: Conflicts },
    CherryPicking { conflicts: Conflicts },
    Reverting { conflicts: Conflicts },
}

pub enum Event {
    // from the UI
    StageRequested(StageRequest),   // selection (for labels) + the patch the UI built + the HEAD and index id the diff was made against
    UnstageRequested(StageRequest),
    CommitRequested { message: String, amend: bool },
    PushRequested { force_with_lease: bool },
    OpCancelRequested(OpId),
    UndoRequested,
    // from the shell
    DiskChanged(ChangeSet),
    StateRead(DiskState),          // fresh read of .git + status
    OpProgress(OpId, Progress),
    OpFinished(OpId, OpResult),
    AuthNeeded(OpId, AuthPrompt),
}

pub enum Command {
    ReadState { scope: ReadScope },
    ApplyPatchToIndex { patch: Patch, expect_index: IndexId },
    RunGit { op: OpId, args: GitArgs },
    CancelOp(OpId),
    ShowAuthPrompt(OpId, AuthPrompt),
    SnapshotForUndo(UndoPoint),
}

pub fn step(state: RepoState, event: Event) -> (RepoState, Vec<Command>);
```

**Rules**

- Every write command carries what it expects to find (`expect_index`, the expected ref value), so the shell refuses a write when the disk changed underneath it. This enforces law 12 and the lease on force push.
- `DiskChanged` never updates state directly: it emits `ReadState`, and only `StateRead` replaces the snapshot (law 11).
- Phases are enums, not booleans, so impossible combinations (merging and rebasing at once) cannot be represented.
- Typestate is used at API edges where it pays off, for example a `PushPlan` can only be built from a phase of `Clean`.

## Repo state detection

State is read from `.git` in a fixed order, and the first matching rule decides the phase; the same function (`core::detect::detect_phase`) runs on open and after every watcher event. The shell only reads the markers (`Markers`); every decision is the core's.

| Order | Check (paths relative to the worktree's own git dir) | Result |
| --- | --- | --- |
| 1 | `rebase-merge/` exists | `Rebasing`; step and total from `msgnum` and `end` |
| 2 | `rebase-apply/` exists and `rebase-apply/applying` is a file | `Applying` (`git am`); step and total from `next` and `last` |
| 3 | `rebase-apply/` exists without `applying` | `Rebasing` (`git rebase --apply`, or the moment git created the directory); step and total from `next` and `last` |
| 4 | `MERGE_HEAD` exists | `Merging` |
| 5 | `CHERRY_PICK_HEAD` exists | `CherryPicking`, with the sequence from `sequencer/todo` when it parses |
| 6 | `REVERT_HEAD` exists | `Reverting`, with the sequence from `sequencer/todo` when it parses |
| 7 | `sequencer/todo` parses and its first command is `pick` | `CherryPicking` with that sequence (the resolution was committed by hand; `--continue` is still pending, as `git status` reports) |
| 8 | `sequencer/todo` parses and its first command is `revert` | `Reverting` with that sequence |
| 9 | `BISECT_START` or `BISECT_LOG` exists | `Bisecting` |
| 10 | none of the above | `Clean` (the worktree may still be dirty) |

- **Counters:** a missing or unreadable `msgnum`/`end`/`next`/`last` reads as 0 (git creates the directory a moment before it writes them).
- **Sequence:** `sequencer/todo` is split on `\n` (a trailing `\r` is trimmed); blank lines and lines starting with `#` are skipped; every other line must start with `pick`/`p` or `revert`/`r` followed by whitespace or the end of the line, or the whole file is not trusted (no sequence, and rules 7–8 do not fire). The sequence's `remaining` is the number of commands, including the one git is paused on (git keeps it at the top of the todo); zero commands is no sequence. git records no total, so none is shown. A single-commit cherry-pick or revert writes no todo.
- **Bisect is lowest** because it is a session, not a paused write: a merge or cherry-pick started during a bisect still shows its own phase and conflict flow. `Bisecting` carries no conflicts and has no Continue, Skip or Abort.

- **Head:** `HEAD` holding `ref: refs/heads/x` is a branch; a bare object id is detached; a branch that does not exist yet is unborn.
- **Conflicts:** files with index stages 1–3, read through gix.
- **Lock:** `index.lock` present and not created by us → `HeldByOther`; all writes wait and the UI shows "another git process is running".
- **Worktrees:** resolve the git dir and common dir first (`.git` may be a file pointing elsewhere); in-progress markers live in the worktree's own git dir.
- **Watcher scope:** watch the worktree (respecting ignore rules) and the git dir; changes inside `objects/` are ignored, changes to `HEAD`, `index`, `refs/`, `packed-refs` and the in-progress markers (`MERGE_HEAD`, `CHERRY_PICK_HEAD`, `REVERT_HEAD`, `rebase-merge/`, `rebase-apply/`, `sequencer/`, `BISECT_START`, `BISECT_LOG`) trigger a read.
- **Debounce:** coalesce events for 50 ms after the last one, then issue one `ReadState` with the narrowest scope that covers the changes.

## Phase FSM

`Phase` is one enum, so impossible states cannot be built: `Clean`, `Bisecting`, `Merging { conflicts }`, `Rebasing { step, total, conflicts, pause, origin }`, `Applying { step, total, conflicts }`, `CherryPicking { conflicts, sequence }` and `Reverting { conflicts, sequence }`, where `sequence: Option<Sequence>` and `Sequence { remaining: NonZeroU32 }`. Every phase except `Clean` and `Bisecting` carries the index's conflicts untouched.

The conflict flow acts on `Phase::operation()`: `Merge`, `Rebase { step, total }`, `Apply { step, total }`, `CherryPick`, `Revert` (none for `Clean` and `Bisecting`). The step of a rebase or `git am` is part of the identity, so a Continue or Skip meant for patch 2 never lands on patch 3. Skip exists for `Rebase` and `Apply`. The shell runs `git <merge|rebase|am|cherry-pick|revert> <--continue|--skip|--abort>`; rebase and am steps defer cancellation and are re-checked against the step on disk just before git runs.

`Phase::allows_local_writes()` is true for `Clean` and `Bisecting` only. It guards discard, commit, amend, fetch and push; every other write keeps its "phase must be `Clean`" guard, so a bisect refuses them (conservative). The matrix, as `step` decides it:

| Request | Clean | Bisecting | Merging | Rebasing / Applying | CherryPicking / Reverting |
| --- | --- | --- | --- | --- | --- |
| Stage / unstage (file, hunk, line) | ✓ | ✓ | ✓ | ✓ | ✓ |
| Discard (file, hunk, line) | ✓ | ✓ | RepoBusy | RepoBusy | RepoBusy |
| Commit | ✓ | ✓ | concludes the merge | Rebasing: amend at an edit stop only; Applying: RepoBusy | RepoBusy |
| Amend | ✓ | ✓ | AmendDuringMerge | Rebasing: edit stop only; Applying: RepoBusy | RepoBusy |
| Fetch, push | ✓ | ✓ | RepoBusy | RepoBusy | RepoBusy |
| Pull; branch create, switch, rename, delete; tags (create, delete, push, delete remote); stash save, apply, pop; cherry-pick; revert; reset; interactive rebase and plan edit; PR checkout; worktrees, submodules, LFS; undo | ✓ | RepoBusy | RepoBusy | RepoBusy | RepoBusy |
| Set upstream; stash drop | ✓ | ✓ | ✓ | ✓ | ✓ |
| Resolve, continue, abort | NotInProgress | NotInProgress | ✓ | ✓ | ✓ |
| Skip | NotInProgress | NotInProgress | SkipNotAvailable | ✓ | SkipNotAvailable |

Set upstream and stash drop touch only config and the stash list and were never phase-guarded; that is kept, as is the undo of a stash drop (it only puts the stash back with `git stash store`). A commit made during a bisect gets an undo point, but its undo is refused (RepoBusy) until the bisect ends. The sequence-only cherry-pick and revert (rules 7–8) behave exactly like their head-marker versions. The owning tests are `core::detect` (detection, F1–F6) and `crates/core/tests/phase_guard_props.rs` (this matrix, F7).

## Shell and command runner

The shell executes commands and turns every outcome into an event; it holds no business logic.

- **Reads** (status, refs, log pages, blobs) run on a background executor through gix and return `StateRead` or data events. Reads never take `index.lock`.
- **Writes and network** run the system git as a child process: `git -c core.quotepath=false -c color.ui=false <args>`, with `GIT_TERMINAL_PROMPT=0` so git never blocks on a hidden terminal.
- **Index writes from staging** go through `git apply --cached` with the generated patch, the same machinery `git add -p` uses, so whitespace and line-ending handling match the CLI.
- **Progress:** pass `--progress` and parse stderr lines (`Receiving objects: 45% (…)`) into `OpProgress`.
- **Cancel:** kill the child process tree; on Windows use a job object so grandchildren (ssh, credential helpers) die too. After a cancel the shell always issues `ReadState` (law 13).
- **Auth:** set `GIT_ASKPASS` and `SSH_ASKPASS` to a small helper binary shipped with the app. The helper connects back over a local named pipe, the core emits `AuthNeeded`, the UI shows the dialog, and the answer flows back to the helper. Nothing is written to disk.
- **Concurrency:** one write at a time per repo (a queue in `OpQueue`); reads run freely alongside.
- **Environment:** inherit the user's environment and git config; never pass `-c` options that change behaviour (only output formatting). Three additions, none of which changes what git does:
  - `GIT_TERMINAL_PROMPT=0`, so git never blocks on a hidden terminal.
  - `LANGUAGE=en`, so git's messages are English and the classifier can match them. It changes message text only (git has no `en` catalogue and prints its built-in English).
  - `GIT_EDITOR=true`, for the operations that would open an editor (continue a merge or rebase, `commit --no-edit` flows), so git never waits for one.
- **Git config in reads:** reads through gix honour the user's and the system's git config, like git itself (`core.autocrlf`, `core.excludesFile`, `.gitattributes` filters). The app switches this on at start-up (`shell::use_user_config`); tests leave it off so they do not depend on the machine. The text a diff shows for a worktree file is that file after the same to-git filters `git add` applies, so a CRLF checkout of an LF blob shows only its real edits; the blob id kept for discard is that of the file's raw bytes.
- **Stale lock files after a cancel:** terminating git hard (a Windows job object) can leave a `*.lock` it could not remove, which would look like "another git process is running" for ever. The shell never deletes a lock on its own. The user may remove an `index.lock` another process holds (a leftover of a cancelled or crashed git) only after confirming, and the core accepts it only on a fresh snapshot, with none of our operations running or queued and no earlier removal still out; the removal is serialized like an operation, so no write starts until the shell reports `StaleLockRemoved` and a fresh read lands (`docs/DECISIONS.md`, 2026-12-03, P15a). Leftover `<ref>.lock` files are not handled yet.

## Undo design

Undo restores refs and the index to their exact values before an operation (law 8); it never rewrites working-tree files except to reverse a discard or a branch switch.

**What an undo point records** (taken by `SnapshotForUndo` before every write)

- Every ref the operation may move, with its old object id (HEAD, the current branch, branches named in the op)
- The index. An operation that rewrites it (commit, amend, stage, switch, mixed reset) saves the index file's bytes, its timestamp and any shared index, plus the tree it makes, in one tree object, so intent-to-add, skip-worktree and assume-unchanged entries survive (P18). Other operations save the tree the index makes (`git write-tree`). Either way the saved tree is kept in the object store
- For discards only: the discarded content, stored as blobs, plus file paths and modes
- The operation's label ("Commit 'Fix login'", "Discard 3 lines in auth.rs") for the UI

**Replaying an undo**

1. Check each recorded ref still points where the operation left it, and that `HEAD` is where the operation left it; if anything else moved them since, refuse and explain (never undo over someone else's change). This includes the index: an undo after the index changed for another reason (an outside `git add`, or a refresh that rewrote it) is refused, and the UI says the repo changed.
   - The same holds for the undo after that one. An undo never moves the index the next point expects to whatever is on disk, so a change made outside between two operations refuses the second undo (law 8). `undo::next_after_index` moves it only when the undone operation had started on the index the next point left, and only to an index the app made: the one left by an operation that keeps every staged entry (`git switch` on the same commit rewrites the file), or the one rebuilt for a point saved before P18. The undo of such an operation normally leaves the index file alone. Going back to a detached `HEAD` is a checkout (`git switch --detach`), which may refresh the file when a tracked file was saved again unchanged; the next undo is then refused, although nothing was staged outside. That is safe: nothing is overwritten.
2. Restore refs with `git update-ref` using the old value as the expected value, so it is atomic against races. When the operation moved `HEAD` (switch, rename, create and switch), move `HEAD` back first.
3. Restore the index file's saved bytes through Git's lock-and-rename protocol (`index.lock`, held from the expected-state check when `HEAD` does not move). A point saved before P18 holds only a tree: it is restored with `git read-tree`, and refused while the index holds an entry a tree cannot represent.
4. For a discard, write the saved blobs back to their paths.
5. Undoing a branch switch also puts the old branch's files back in the worktree (it is a checkout), because the user asked for the files to change.

**Scope and limits**

- The stack keeps the last 50 points per repo, in memory and in the app's SQLite store so it survives a restart (task 22). Undo refs are named by op id, so on start-up the stored points are checked against `refs/invoke-git/undo/*` (a point whose saved tree is gone is left out; refs of ops that are not kept are deleted), and the core continues numbering ops after the highest restored id. No new snapshot is taken before that check is done, and points are taken only while nothing has been recorded in the new run.
- Push is not undoable (it changed the remote); the UI says so in the push confirmation instead.
- Saved trees and blobs are referenced from `refs/invoke-git/undo/*` so `git gc` keeps them; the oldest are pruned with their points.

## Errors

Every failure is classified once, in the shell, and the core decides what the user sees; raw git stderr is shown only behind a "Details" toggle.

| Class | Examples | What the user sees |
| --- | --- | --- |
| Expected outcome | Push rejected (non-fast-forward), merge conflict, nothing to commit | A state change, not an error: the push flow offers fetch + rebase, the conflict flow opens |
| Precondition changed | Index or ref moved since we read it, `index.lock` held | State re-read. A whole-file stage or unstage runs once more on the fresh read without a banner (it does not depend on what the index held); anything else, or a second collision, shows "The repo changed" banner, which stays until dismissed |
| Auth | Bad credentials, unknown host key, expired token | Auth dialog again with the reason; never a silent retry loop |
| Environment | git missing or below 2.40, path too long on Windows | Blocking setup screen with the fix |
| Network | Timeout, DNS, TLS | Inline error on the operation with Retry |
| Bug | Unexpected git output, a broken invariant | Error card with a copyable report; the operation is aborted and state re-read |

- The core never panics on bad input from the shell; unparseable output becomes a `Bug`-class event.
- A broken law detected at runtime (for example a stage that changed the working tree) aborts the operation and logs everything needed to reproduce it.
