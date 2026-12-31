// Coverage record (docs/spec/verification.md, "Coverage records"):
// covers:
//   crates/core/src/step.rs: step (Event::FileRequested, FilesRequested,
//     StageRequested, UnstageRequested, DiscardRequested, CommitRequested,
//     UndoRequested, the other *Requested events that enqueue a RunGit,
//     OpCancelRequested for a queued op (cancel), RemoveStaleLockRequested
//     (remove_stale_lock), StaleLockRemoved, UndoSnapshotTaken, DiskChanged,
//     RefreshRequested, StateRead (apply_read, settle_undo), ReadFailed,
//     OpFinished (finish_undo, retries_after_collision, enqueue_front)),
//     enqueue, request_read, dispatch (the refusal loop, the `based_on`
//     checks with the `ops.retry` exemption, SnapshotForUndo + write command)
//   crates/core/src/state.rs: OpQueue (running, queued, retry, lock_removal),
//     Freshness, RepoState::fresh_disk, RepoState::diff_is_current and
//     patch_is_current (as the `gated` ghost)
//   crates/shell/src/read.rs: read_state (HEAD and index first, lock last)
//   crates/shell/src/undo.rs: UndoRunner::try_snapshot, UndoRunner::replay
//     (replay_outcome)
//   crates/shell/src/precondition.rs: check, check_values, check_refs,
//     check_stash, IndexLock::{acquire, verify, still_holds,
//     still_expects, replace, ensure_ours}, Drop for IndexLock, remove_index_lock
//   crates/shell/src/runner.rs: Job::execute, run_commit, run_one_on (the
//     sequencer recheck, killed -> landed ? Succeeded : Cancelled)
//   crates/shell/src/staging.rs: StagingRunner::write_paths, write_patch
//   crates/shell/src/discard.rs: DiscardRunner::discard_path, apply_outcome
//   crates/shell/src/rebase.rs: check (sequencer arm only), is_sequencer
//   crates/app/src/session.rs: exec_all (the undo snapshot gates the write;
//     a failed snapshot skips it and reports OpFinished(PreconditionChanged))
// sync: 815faa7 (PatchStage HEAD guard in shAcquire and shVerify: written later,
//   from the code of 3d74ed5; the rest was not checked again)
//
// Model 1 of docs/spec/verification.md: refresh vs user action, written
// from main e5a0795 (after P15a, P15b, P17, P21) for F5 Bagian 2
// (docs/phases/F5-trace-validation.md §2, §8). It replaces the old one-step
// `shellRun` model and absorbs explore/a-queue/queue_guard.qnt.
//
// Actors: the user (through the core's events), the core (`step`, which
// always ends with `dispatch`), the shell (reads, the undo snapshot, the
// write's guard steps and git runs, stale-lock removal), the watcher, and
// outside git processes (take, release or leave `index.lock`; edit the
// worktree).
//
// Fidelity (specs/BRIEF.md): one model action per observed code step. Shell
// steps and core steps are always separate actions: a shell step changes
// `shell`/`reads`/`disk`, the core step that consumes its event changes
// `core` (shellReadIndex -> shellReadLock -> coreStateRead;
// shellReadFailed -> coreReadFailed; shUndoSnap -> coreUndoSnapshotTaken;
// the shell's last step -> coreOpFinished; shellRemoveLock ->
// coreStaleLockRemoved). The shell sequence per write kind follows the
// table in docs/phases/F5-trace-validation.md §2, with two refinements read
// from the code:
//   * `still_holds`/`verify` and `replace` are two steps (`shVerify`, then
//     `shInstall`), as they are two calls with their own probes (§3); a
//     failed git run under the lock is followed by `shVerify` (still_holds,
//     staging.rs `run`/`write_patch`) before the lock is dropped.
//   * A run can end without a further probed step where the code returns
//     early (a cancel seen before `precondition::check` or between two git
//     runs, an IO failure under the lock, which the lock's Drop follows):
//     `coreOpFinished` takes the outcome from `endings` and `shLockRelease`
//     from `earlyEndings`.
//
// Abstractions (each one a stated gap, not a silent merge):
//   * The index is an id (`ver`) plus two paths: `a` (the path the user
//     works on) and `b` (any other). A write chooses a fresh id or keeps the
//     old one (git may rewrite the same bytes); an undo or an outside
//     process may also return to an earlier id. `head` is an id the same
//     way. `wt` is the worktree version of `a` (discards).
//   * Refs other than HEAD, the stash list and the rebase phase are not in
//     the disk: `check_refs` compares HEAD; `check_stash`, `rebase::check`
//     and every plan refusal in `dispatch` (commit::plan, undo::plan,
//     branch/stash/tag plans, RepoBusy) are nondeterministic. Law 12 is
//     therefore checked for index and HEAD writes only; a ref-only git run
//     (branch create, fetch, update-ref of an undo) is not a modelled write.
//   * The rebase state is not modelled: whether a write takes an undo point
//     (none at a rebase pause) is chosen with the request (`takesUndo`).
//   * The core's cancel of a running op is not modelled (Model 3): a
//     killable run may end `Cancelled` where the code checks its cancel flag.
//   * Outside processes honour `index.lock` for the index and HEAD; worktree
//     edits do not take it.
//   * `RemoveStaleLock` never overlaps one of our writes (P15a serialises it
//     with `lock_removal`), so `held` implies the lock file is ours unless an
//     outside process could remove it, which none does; the `ensure_ours`
//     branches are kept as the code has them.
//
// Bounds: `MaxRequests`, `MaxOutside` and `MaxReads` are search bounds for
// `quint run`/`quint verify` and appear only in `step`, never in a named
// action, so long trace-validation runs are not cut short. Real policy
// limits (retry at most once, `lock_removal == Idle`) are inside the actions.
//
// Invariants (DECISIONS.md 2026-12-07, Q3 hybrid): `allInvariants` holds the
// invariants that must hold under the approved trade-offs (A3/D2 whole-file
// retry 2026-12-01, P15a lock confirmation 2026-12-03, P15b IndexLock
// boundary for FileStage/PatchStage/Commit 2026-12-03); the stricter
// properties those trade-offs give up are kept as `strict_*` and are not in
// `allInvariants`.
module refresh_vs_user {
  // ---- search bounds (only in `step`) ---------------------------------------
  pure val MaxRequests = 3
  pure val MaxOutside = 4
  pure val MaxReads = 3

  // ---- types ------------------------------------------------------------------
  type Kind = FileStage | PatchStage | Commit | DiscardPatch | DiscardPath | UndoReplay | RunGitPlain
  // Who holds `index.lock`. `Stale`: a process that died with the lock held.
  type Lock = Free | Ours | Foreign | Stale
  type Index = { ver: int, aVer: int, aOut: bool, bVer: int, bOut: bool }
  // `hiVer`/`hiHead`: the highest id handed out (a fresh id is hi + 1);
  // `vers`/`heads`: sets of all ids handed out (0..hi) for Apalache-safe `oneOf`.
  type Disk = {
    idx: Index, head: int, lock: Lock, wt: int, wtOut: bool,
    hiVer: int, hiHead: int, vers: Set[int], heads: Set[int],
  }
  // `DiskState` as the core keeps it, plus ghosts the request copies.
  type Snap = { ver: int, head: int, locked: bool, aVer: int, bVer: int, wt: int, outAt: int }
  // A queued op. Ghosts: `origin`/`attempt` follow a request through its
  // retry; `seenA`/`seenB`/`seenWt` are what the user saw; `outAtRequest`
  // counts outside events up to the read the request's snapshot came from;
  // `gated` is RepoState::patch_is_current / the app's `settled` gate at
  // request time. The rest is what the request asks the shell to do.
  type Op = {
    id: int, origin: int, attempt: int, kind: Kind,
    basedOn: int, seenA: int, seenB: int, seenWt: int, outAtRequest: int, gated: bool,
    takesUndo: bool, hasRefs: bool, sequencer: bool, stash: bool, writesIndex: bool, movesHead: bool,
    killable: bool, maxRuns: int,
  }
  type Class = PreconditionChanged | Expected | Bug | Environment
  type Outcome = Succeeded | Failed(Class) | Cancelled
  // The shell's place in a write. `Verify(afterFail)`: still_holds/verify,
  // after a failed git run when true. `Release(o)`: the lock is about to be
  // dropped (Drop), the run then ends with `o`. `UBody`: an undo replay
  // after its checks (git runs, lock, install in the code's order).
  type Phase =
    | UndoSnap | CheckLock | CheckValues | CheckRefs | CheckStash | RebaseCheck | SeqRecheck
    | Acquire | GitCheck | GitRun | Verify(bool) | Install | WtInstall | UBody
    | Release(Outcome) | Done(Outcome)
  // The core's `RunningOp` plus the `Expect` dispatch put on its command.
  type Running = { op: Op, expVer: int, expHead: int }
  // The shell's half of the running write. `curVer`/`curHead`: the expected
  // state moved on by our own writes; `held`: our IndexLock is held;
  // `runs`: git runs so far; `undoEvt`: UndoSnapshotTaken sent, not yet
  // applied by the core (events reach the core in order).
  type Run = {
    op: Op, expVer: int, expHead: int, curVer: int, curHead: int,
    phase: Phase, held: bool, runs: int, undoEvt: bool,
  }
  type Result = StaleDiff | PlanRefused | QCancelled | Ended(Outcome)
  type Verdict = Go | Refuse(Result)
  type EndRec = { op: Op, result: Result, outAtEnd: int }
  type Freshness = Fresh | Pending(int) | ReadFail(int)
  type LockRemoval = LIdle | Removing
  type UndoPending = UIdle | URecording | UTaken | USettling | UReplaying | URewinding
  type RemoveCmd = RNone | RPending | RDone
  // A ReadState in flight. stage 0: requested; 1: HEAD and index read;
  // 2: lock read (the StateRead event is waiting); 3: failed (ReadFailed).
  type Read = {
    id: int, stage: int, head: int, ver: int, aVer: int, bVer: int, wt: int,
    locked: bool, outAt: int,
  }
  // One write that reached disk, with what it found there.
  type Applied = {
    kind: Kind,
    expVer: int, foundVer: int, expHead: int, foundHead: int, expWt: int, foundWt: int,
    locked: bool,            // written while our IndexLock was held
    lockOther: bool,         // a lock other than ours was held when it applied
    overwritesUnseen: bool,  // replaced an outside change the request never saw
    includesUnseen: bool,    // a commit that took an outside change the user never saw
    clobbersLock: bool,      // renamed another process's index.lock over the index
  }
  type Core = {
    snap: Snap, snapRead: int, readsNext: int, fresh: Freshness,
    queue: List[Op], running: List[Running], retry: int, nextId: int,
    lockRemoval: LockRemoval, undo: UndoPending, ended: List[EndRec],
  }
  // Ghost observations of the last step, for trace validation (§8):
  // `ok` (and `free`) of the last shell step, the outcome a run ended with,
  // the read the last read step was about, and the last request's choices.
  type Obs = { ok: bool, outcome: str, readId: int, takesUndo: bool, isSequencer: bool }

  // ---- state ------------------------------------------------------------------
  var disk: Disk
  var core: Core
  var shell: List[Run]   // the shell's half of the running write (0 or 1)
  var reads: List[Read]  // ReadState commands in flight
  var watch: bool        // a watcher event is pending (disk changed)
  var removeCmd: RemoveCmd
  var removedLive: bool  // ghost: remove_index_lock deleted a live process's lock
  var outEvents: int     // ghost: outside events so far
  var requests: int      // ghost: user requests so far
  var log: List[Applied] // ghost
  var obs: Obs           // ghost

  pure val idx0 = { ver: 0, aVer: 0, aOut: false, bVer: 0, bOut: false }
  pure val disk0 = {
    idx: idx0, head: 0, lock: Free, wt: 0, wtOut: false,
    hiVer: 0, hiHead: 0, vers: Set(0), heads: Set(0),
  }
  pure val snap0 = { ver: 0, head: 0, locked: false, aVer: 0, bVer: 0, wt: 0, outAt: 0 }
  pure val obs0 = { ok: true, outcome: "", readId: 0, takesUndo: false, isSequencer: false }

  // step.rs `open` (RepoState::new: read ids and op ids start at 0, nothing
  // read yet, then `request_read`), or the same app once that first read
  // has landed (a trace may start at either point).
  action init = {
    nondet settled = Bool.oneOf()
    all {
      disk' = disk0,
      core' = {
        snap: snap0, snapRead: if (settled) 0 else -1, readsNext: 1,
        fresh: if (settled) Fresh else Pending(0),
        queue: [], running: [], retry: -1, nextId: 0,
        lockRemoval: LIdle, undo: UIdle, ended: [],
      },
      shell' = [],
      reads' = if (settled) [] else [{ id: 0, stage: 0, head: 0, ver: 0, aVer: 0, bVer: 0, wt: 0, locked: false, outAt: 0 }],
      watch' = false, removeCmd' = RNone, removedLive' = false,
      outEvents' = 0, requests' = 0, log' = [], obs' = obs0,
    }
  }

  // ---- helpers ------------------------------------------------------------------

  pure def outcomeName(o: Outcome): str = match o {
    | Succeeded => "Succeeded"
    | Failed(c) => match c {
        | PreconditionChanged => "PreconditionChanged"
        | Expected => "Expected"
        | Bug => "Bug"
        | Environment => "Environment"
      }
    | Cancelled => "Cancelled"
  }
  pure val pc = Failed(PreconditionChanged)

  // A fresh id, or (`same`) the id that is there.
  pure def setVer(d: Disk, v: int): Disk = {
    ...d,
    idx: { ...d.idx, ver: v },
    hiVer: if (v > d.hiVer) v else d.hiVer,
    vers: d.vers.union(Set(v)),
  }
  pure def setHead(d: Disk, h: int): Disk = {
    ...d,
    head: h,
    hiHead: if (h > d.hiHead) h else d.hiHead,
    heads: d.heads.union(Set(h)),
  }
  pure def newHead(d: Disk): Disk = setHead(d, d.hiHead + 1)

  // step.rs `request_read`.
  pure def requestRead(c: Core): (Core, Read) =
    ({ ...c, readsNext: c.readsNext + 1, fresh: Pending(c.readsNext) },
     { id: c.readsNext, stage: 0, head: 0, ver: 0, aVer: 0, bVer: 0, wt: 0, locked: false, outAt: 0 })

  // step.rs `settle_undo`, on the read that makes the snapshot fresh.
  pure def settleUndo(u: UndoPending): UndoPending = match u {
    | USettling => UIdle
    | URewinding => UIdle
    | _ => u
  }

  // step.rs `apply_read`.
  pure def applyRead(c: Core, r: Read): Core =
    if (r.id >= c.readsNext or r.id <= c.snapRead) c
    else {
      val c1 = { ...c,
        snap: { ver: r.ver, head: r.head, locked: r.locked, aVer: r.aVer, bVer: r.bVer, wt: r.wt, outAt: r.outAt },
        snapRead: r.id }
      val latest = match c.fresh { | Fresh => -1 | Pending(l) => l | ReadFail(l) => l }
      if (c.fresh == Fresh) c1
      else if (r.id >= latest) { ...c1, fresh: Fresh, undo: settleUndo(c1.undo) }
      else c1
    }

  // dispatch, the checks for one popped op (step.rs `dispatch` arms).
  // `refuse`: the ops whose plan (commit::plan, undo::plan, the branch,
  // stash, tag, push/pull plans, Discard's RepoBusy) refuses on this disk.
  pure def verdict(c: Core, op: Op, refuse: Set[int]): Verdict = {
    val stale = op.basedOn != c.snap.ver
    match op.kind {
      | PatchStage => if (stale) Refuse(StaleDiff) else Go
      | FileStage => if (stale and c.retry != op.id) Refuse(StaleDiff) else Go
      | DiscardPath =>
        if (refuse.contains(op.id)) Refuse(PlanRefused)
        else if (stale and c.retry != op.id) Refuse(StaleDiff) else Go
      | DiscardPatch =>
        if (refuse.contains(op.id)) Refuse(PlanRefused)
        else if (stale) Refuse(StaleDiff) else Go
      | _ => if (refuse.contains(op.id)) Refuse(PlanRefused) else Go
    }
  }

  // step.rs `dispatch`: while nothing runs, no stale-lock removal is out,
  // the snapshot is fresh and its lock Free, pop the front; a refused op
  // ends and the loop goes on; otherwise it runs with `Expect` from the
  // snapshot and its undo point is recorded.
  pure def dispatch(c: Core, outNow: int, refuse: Set[int]): Core =
    if (c.running.length() > 0 or c.lockRemoval != LIdle or c.fresh != Fresh or c.snap.locked)
      c
    else
      c.queue.foldl({ ...c, queue: [] }, (acc, op) =>
        if (acc.running.length() > 0) { ...acc, queue: acc.queue.append(op) }
        else match verdict(c, op, refuse) {
          | Refuse(res) => { ...acc, ended: acc.ended.append({ op: op, result: res, outAtEnd: outNow }) }
          | Go => { ...acc,
              running: [{ op: op, expVer: c.snap.ver, expHead: c.snap.head }],
              undo: if (op.takesUndo) URecording else if (op.kind == UndoReplay) UReplaying else acc.undo }
        })

  // The ops a plan may refuse (all but the staging requests).
  pure def refusable(c: Core): Set[int] =
    c.queue.foldl(Set(), (s, op) =>
      if (op.kind == FileStage or op.kind == PatchStage) s else s.union(Set(op.id)))

  // The first shell step of a write after its undo snapshot (or without one).
  pure def firstPhase(k: Kind): Phase = match k {
    | PatchStage => Acquire     // staging.rs write_patch: no precondition::check
    | _ => CheckLock
  }

  // The command dispatch emitted starts the shell run.
  pure def started(before: Core, after: Core, sh: List[Run]): List[Run] =
    if (before.running.length() == 0 and after.running.length() == 1) {
      val r = after.running[0]
      [{ op: r.op, expVer: r.expVer, expHead: r.expHead, curVer: r.expVer, curHead: r.expHead,
         phase: if (r.op.takesUndo) UndoSnap else firstPhase(r.op.kind),
         held: false, runs: 0, undoEvt: false }]
    } else sh

  // Every core event ends with `dispatch` (step.rs `step`, last lines).
  action coreDoneSh(c1: Core, newReads: List[Read], baseShell: List[Run]): bool = {
    nondet refuse = refusable(c1).powerset().oneOf()
    val c2 = dispatch(c1, outEvents, refuse)
    all {
      core' = c2,
      shell' = started(c1, c2, baseShell),
      reads' = reads.concat(newReads),
    }
  }
  action coreDone(c1: Core, newReads: List[Read]): bool = coreDoneSh(c1, newReads, shell)

  // ---- the user, through the core's events -------------------------------------------

  // step.rs `enqueue` of one write request. The choices are what the
  // request is (git args) and what the core decides later from state this
  // model does not hold (rebase pause: no undo point).
  action userReq(k: Kind): bool = {
    nondet stale = (if (k.in(Set(FileStage, PatchStage, DiscardPatch, DiscardPath))) Bool else Set(false)).oneOf()
    nondet takesUndo = (if (k == DiscardPatch) Set(true) else if (k == UndoReplay) Set(false) else Bool).oneOf()
    nondet hasRefs = (if (k == RunGitPlain) Bool else Set(false)).oneOf()
    nondet seq = (if (k == RunGitPlain) Bool else Set(false)).oneOf()
    nondet stash = (if (k == RunGitPlain and not(seq)) Bool else Set(false)).oneOf()
    nondet writesIndex = (if (k == RunGitPlain) Bool else Set(true)).oneOf()
    nondet movesHead = (if (k == RunGitPlain and writesIndex) Bool else Set(false)).oneOf()
    // ops.rs may_kill: commits yes; sequencers never; staging, discard and
    // undo runs are not run by GitRunner's cancellable control.
    nondet killable = (if (k == Commit) Set(true) else if (k == RunGitPlain and not(seq)) Bool else Set(false)).oneOf()
    nondet maxRuns = (if (k == FileStage or k == RunGitPlain) Set(1, 2) else Set(1)).oneOf()
    val c = core
    // A request built from an older diff than the snapshot (`stale`) only
    // matters for the requests that carry `based_on`.
    val basedOn = if (stale and k.in(Set(FileStage, PatchStage, DiscardPatch, DiscardPath))) -1 else c.snap.ver
    val gated = k.in(Set(FileStage, PatchStage)) and not(stale)
      and c.running.length() == 0 and c.queue.length() == 0 and c.fresh == Fresh
    val op = {
      id: c.nextId, origin: c.nextId, attempt: 1, kind: k,
      basedOn: basedOn, seenA: c.snap.aVer, seenB: c.snap.bVer, seenWt: c.snap.wt,
      outAtRequest: c.snap.outAt, gated: gated,
      takesUndo: takesUndo, hasRefs: hasRefs, sequencer: seq, stash: stash, writesIndex: writesIndex,
      movesHead: movesHead, killable: killable, maxRuns: maxRuns,
    }
    all {
      coreDone({ ...c, queue: c.queue.append(op), nextId: c.nextId + 1 }, []),
      requests' = requests + 1,
      obs' = { ...obs, takesUndo: takesUndo, isSequencer: seq },
      disk' = disk, watch' = watch, removeCmd' = removeCmd,
      removedLive' = removedLive, outEvents' = outEvents, log' = log,
    }
  }

  // FileRequested/FilesRequested (Stage, Unstage): RunGit AddPaths/RestoreStagedPaths.
  action userFileStage = userReq(FileStage)
  // StageRequested/UnstageRequested: ApplyPatchToIndex.
  action userPatchStage = userReq(PatchStage)
  // CommitRequested: RunGit Commit.
  action userCommit = userReq(Commit)
  // DiscardRequested: ApplyPatchToWorktree.
  action userDiscardPatch = userReq(DiscardPatch)
  // FileRequested (Discard): RunGit DiscardPath.
  action userDiscardPath = userReq(DiscardPath)
  // UndoRequested with a non-empty stack: ReplayUndo.
  action userUndo = userReq(UndoReplay)
  // Any other request that enqueues a RunGit (branch, stash, tag, fetch,
  // push, pull, reset, cherry-pick, revert, rebase and conflict controls).
  action userRunGitPlain = userReq(RunGitPlain)

  // step.rs `cancel`, queued branch: the op leaves the queue, Cancelled.
  action userCancelQueued = all {
    core.queue.length() > 0,
    nondet i = core.queue.indices().oneOf()
    val op = core.queue[i]
    coreDone({ ...core,
      queue: core.queue.slice(0, i).concat(core.queue.slice(i + 1, core.queue.length())),
      ended: core.ended.append({ op: op, result: QCancelled, outAtEnd: outEvents }) }, []),
    requests' = requests, obs' = obs,
    disk' = disk, watch' = watch, removeCmd' = removeCmd,
    removedLive' = removedLive, outEvents' = outEvents, log' = log,
  }

  // step.rs `remove_stale_lock` (P15a): only on a fresh snapshot that shows
  // a lock, nothing of ours running or queued, no removal out. Otherwise
  // refused (a notice only).
  action userRemoveStaleLock = {
    val accept = core.fresh == Fresh and core.snap.locked and core.running.length() == 0
      and core.queue.length() == 0 and core.lockRemoval == LIdle
    all {
      coreDone(if (accept) { ...core, lockRemoval: Removing } else core, []),
      removeCmd' = if (accept) RPending else removeCmd,
      requests' = requests, obs' = obs,
      disk' = disk, watch' = watch,
      removedLive' = removedLive, outEvents' = outEvents, log' = log,
    }
  }

  // Event::RefreshRequested.
  action userRefresh = {
    val rr = requestRead(core)
    all {
      coreDone(rr._1, [rr._2]),
      obs' = { ...obs, readId: rr._2.id },
      requests' = requests, disk' = disk, watch' = watch, removeCmd' = removeCmd,
      removedLive' = removedLive, outEvents' = outEvents, log' = log,
    }
  }

  // Event::DiskChanged from the watcher (shell/src/watch.rs). The driver may
  // also send one with nothing changed, so it is not gated on `watch`.
  action watcherFire = {
    val rr = requestRead(core)
    all {
      coreDone(rr._1, [rr._2]),
      watch' = false,
      obs' = { ...obs, readId: rr._2.id },
      requests' = requests, disk' = disk, removeCmd' = removeCmd,
      removedLive' = removedLive, outEvents' = outEvents, log' = log,
    }
  }

  // ---- reads: shell then core ---------------------------------------------------------

  action readsOnly(rs: List[Read], id: int): bool = all {
    reads' = rs, obs' = { ...obs, readId: id },
    disk' = disk, core' = core, shell' = shell, watch' = watch, removeCmd' = removeCmd,
    removedLive' = removedLive, outEvents' = outEvents, requests' = requests, log' = log,
  }

  // read.rs `read_state`, up to the lock: HEAD, index id (markers, refs,
  // status, stashes).
  action shellReadIndex = all {
    reads.length() > 0,
    nondet i = reads.indices().oneOf()
    val r = reads[i]
    all {
      r.stage == 0,
      readsOnly(reads.replaceAt(i, { ...r, stage: 1, head: disk.head, ver: disk.idx.ver,
        aVer: disk.idx.aVer, bVer: disk.idx.bVer, wt: disk.wt, outAt: outEvents }), r.id),
    },
  }

  // read.rs `read_state`, last: does `index.lock` exist? The StateRead
  // event is then on its way to the core.
  action shellReadLock = all {
    reads.length() > 0,
    nondet i = reads.indices().oneOf()
    val r = reads[i]
    all {
      r.stage == 1,
      readsOnly(reads.replaceAt(i, { ...r, stage: 2, locked: disk.lock != Free }), r.id),
    },
  }

  // read.rs `read_event`: the read fails (ReadFailed).
  action shellReadFailed = all {
    reads.length() > 0,
    nondet i = reads.indices().oneOf()
    val r = reads[i]
    all {
      r.stage == 0 or r.stage == 1,
      readsOnly(reads.replaceAt(i, { ...r, stage: 3 }), r.id),
    },
  }

  // step.rs Event::StateRead -> `apply_read` -> `dispatch`.
  action coreStateRead = all {
    reads.length() > 0,
    nondet i = reads.indices().oneOf()
    val r = reads[i]
    val rest = reads.slice(0, i).concat(reads.slice(i + 1, reads.length()))
    all {
      r.stage == 2,
      val c1 = applyRead(core, r)
      nondet refuse = refusable(c1).powerset().oneOf()
      val c2 = dispatch(c1, outEvents, refuse)
      all {
        core' = c2,
        shell' = started(c1, c2, shell),
        reads' = rest,
      },
      obs' = { ...obs, readId: r.id },
      requests' = requests, disk' = disk, watch' = watch, removeCmd' = removeCmd,
      removedLive' = removedLive, outEvents' = outEvents, log' = log,
    },
  }

  // step.rs Event::ReadFailed: the newest read failed -> Freshness::Failed.
  action coreReadFailed = all {
    reads.length() > 0,
    nondet i = reads.indices().oneOf()
    val r = reads[i]
    val rest = reads.slice(0, i).concat(reads.slice(i + 1, reads.length()))
    all {
      r.stage == 3,
      val c1 = if (core.fresh == Pending(r.id)) { ...core, fresh: ReadFail(r.id) } else core
      nondet refuse = refusable(c1).powerset().oneOf()
      val c2 = dispatch(c1, outEvents, refuse)
      all {
        core' = c2,
        shell' = started(c1, c2, shell),
        reads' = rest,
      },
      obs' = { ...obs, readId: r.id },
      requests' = requests, disk' = disk, watch' = watch, removeCmd' = removeCmd,
      removedLive' = removedLive, outEvents' = outEvents, log' = log,
    },
  }

  // ---- the core reacting to the running write ------------------------------------------

  // step.rs Event::UndoSnapshotTaken: Recording -> Taken for the running op.
  action coreUndoSnapshotTaken = all {
    shell.length() == 1, shell[0].undoEvt,
    val c1 = { ...core, undo: if (core.undo == URecording) UTaken else core.undo }
    coreDoneSh(c1, [], [{ ...shell[0], undoEvt: false }]),
    requests' = requests, obs' = obs,
    disk' = disk, watch' = watch, removeCmd' = removeCmd,
    removedLive' = removedLive, outEvents' = outEvents, log' = log,
  }

  // The outcomes the shell can report from where the run stands: its
  // `Done`, or an early return the code takes without another probed step.
  pure def endings(r: Run): Set[Outcome] = match r.phase {
    | Done(o) => Set(o)
    // runner.rs execute/run_one loop: `if self.cancelled()` before the
    // checks and before each git run (including the first, `r.runs == 0`).
    | CheckLock => if (r.op.killable) Set(Cancelled) else Set()
    | GitRun => if (r.op.kind == RunGitPlain and r.op.killable) Set(Cancelled) else Set()
    // undo.rs replay_outcome without the lock: a stash restore, no-op replay
    // (`r.runs == 0`), or `read-tree` that succeeded, or a saved index it
    // could not read.
    | UBody =>
      if (r.held) Set()
      else Set(Succeeded, Failed(Bug), Failed(Expected))
    | _ => Set()
  }

  // step.rs `finish_undo` (the rebase arm is Model 4's).
  pure def finishUndo(u: UndoPending, op: Op, succeeded: bool): UndoPending = match u {
    | UTaken => if (succeeded and op.takesUndo) USettling else UIdle
    | URecording => UIdle
    | UReplaying => if (succeeded) URewinding else UIdle
    | _ => u
  }

  // step.rs Event::OpFinished. A whole-file stage that failed with
  // PreconditionChanged and is not itself the retry is queued once more at
  // the front (`enqueue_front`, `ops.retry`, DECISIONS 2026-12-01);
  // otherwise the outcome ends the request. A read is requested either way
  // (law 13); `dispatch` then waits for it.
  action coreOpFinished = all {
    shell.length() == 1,
    not(shell[0].undoEvt),
    endings(shell[0]).size() > 0,
    nondet o = endings(shell[0]).oneOf()
    val op = shell[0].op
    val wasRetry = core.retry == op.id
    val c0 = { ...core, running: [], retry: if (wasRetry) -1 else core.retry,
               undo: finishUndo(core.undo, op, o == Succeeded) }
    val retries = not(wasRetry) and op.kind == FileStage and o == pc
    val c1 =
      if (retries)
        { ...c0,
          queue: [{ ...op, id: c0.nextId, attempt: op.attempt + 1 }].concat(c0.queue),
          retry: c0.nextId, nextId: c0.nextId + 1 }
      else
        { ...c0, ended: c0.ended.append({ op: op, result: Ended(o), outAtEnd: outEvents }) }
    val rr = requestRead(c1)
    all {
      coreDoneSh(rr._1, [rr._2], []),
      obs' = { ...obs, outcome: outcomeName(o), readId: rr._2.id },
      requests' = requests, disk' = disk, watch' = watch, removeCmd' = removeCmd,
      removedLive' = removedLive, outEvents' = outEvents, log' = log,
    },
  }

  // ---- the shell running a write -------------------------------------------------------

  // Leaves everything but the shell run, disk, watch, log and the step's ok.
  action shellOnly(r2: Run, d: Disk, w: bool, l: List[Applied], ok: bool): bool = all {
    shell' = [r2], disk' = d, watch' = w, log' = l,
    obs' = { ...obs, ok: ok,
             outcome: match r2.phase { | Done(o) => outcomeName(o) | _ => obs.outcome } },
    core' = core, reads' = reads, requests' = requests,
    removeCmd' = removeCmd, removedLive' = removedLive, outEvents' = outEvents,
  }
  pure def at(r: Run, p: Phase): Run = { ...r, phase: p }

  // One write as it landed, with the state it found.
  pure def applied(r: Run, d: Disk, locked: bool, unseen: bool, includes: bool, expWt: int): Applied =
    { kind: r.op.kind, expVer: r.curVer, foundVer: d.idx.ver, expHead: r.curHead, foundHead: d.head,
      expWt: expWt, foundWt: d.wt, locked: locked,
      lockOther: d.lock == Foreign or d.lock == Stale,
      overwritesUnseen: unseen, includesUnseen: includes,
      clobbersLock: locked and d.lock != Ours }

  // undo.rs `try_snapshot` (with the IndexLock it takes and drops inside
  // when it saves index bytes or a discarded file): HEAD target, refs and
  // index as expected and no `index.lock`. Taken: UndoSnapshotTaken is
  // sent and the write's gate opens. Failed: the write is skipped and
  // OpFinished(PreconditionChanged) is sent instead (P21, session.rs).
  action shUndoSnap = all {
    shell.length() == 1, shell[0].phase == UndoSnap,
    val r = shell[0]
    // `undo.rs:117-124`: checks lock, index id, HeadTarget (branch name) and
    // `point.refs` (branch OID only for ops that name HEAD's ref).
    val checksHeadOid = r.op.kind == Commit or r.op.movesHead or r.op.hasRefs
    val ok = disk.lock == Free and disk.idx.ver == r.expVer and
      (not(checksHeadOid) or disk.head == r.expHead)
    if (ok) shellOnly({ ...r, phase: firstPhase(r.op.kind), undoEvt: true }, disk, watch, log, true)
    else shellOnly(at(r, Done(pc)), disk, watch, log, false),
  }

  // precondition.rs `check`, first half (and discard.rs `apply_outcome`'s
  // inline check): `index.lock` exists?
  action shCheckLock = all {
    shell.length() == 1, shell[0].phase == CheckLock,
    val r = shell[0]
    if (disk.lock == Free) shellOnly(at(r, CheckValues), disk, watch, log, true)
    else shellOnly(at(r, Done(pc)), disk, watch, log, false),
  }

  // What follows a passed value check. `precondition::check_refs` returns
  // early without checking when `expected_refs()` is empty (`Commit`, `Fetch`,
  // `Pull`, `Stash*`, etc.), so only `op.hasRefs` visits `CheckRefs`.
  pure def afterValues(op: Op): Phase = match op.kind {
    | FileStage => Acquire     // staging.rs write_paths
    | DiscardPath => Acquire   // discard.rs discard_path
    | DiscardPatch => GitCheck // discard.rs apply_outcome
    | UndoReplay => UBody      // undo.rs replay_outcome
    | Commit => Acquire        // runner.rs run_commit (expected_refs is empty)
    | _ => if (op.hasRefs) CheckRefs else afterRefs(op)
  }

  // precondition.rs `check_values` (HEAD and index id against the Expect);
  // discard.rs `apply_outcome`: index id, the file against `expect_file`
  // and the file the undo snapshot saved.
  action shCheckValues = all {
    shell.length() == 1, shell[0].phase == CheckValues,
    val r = shell[0]
    val ok =
      if (r.op.kind == DiscardPatch) disk.idx.ver == r.curVer and disk.wt == r.op.seenWt
      else disk.idx.ver == r.curVer and disk.head == r.curHead
    if (ok) shellOnly(at(r, afterValues(r.op)), disk, watch, log, true)
    else shellOnly(at(r, Done(pc)), disk, watch, log, false),
  }

  // What follows the ref check of a RunGit that is not staged or discarded.
  pure def afterRefs(op: Op): Phase =
    if (op.kind == Commit) Acquire          // runner.rs run_commit
    else if (op.stash) CheckStash
    else if (op.sequencer) RebaseCheck
    else GitRun

  // precondition.rs `check_refs` (the refs this model holds: HEAD's).
  action shCheckRefs = all {
    shell.length() == 1, shell[0].phase == CheckRefs,
    val r = shell[0]
    if (disk.head == r.curHead) shellOnly(at(r, afterRefs(r.op)), disk, watch, log, true)
    else shellOnly(at(r, Done(pc)), disk, watch, log, false),
  }

  // precondition.rs `check_stash` (the stash list is not modelled).
  action shCheckStash = all {
    shell.length() == 1, shell[0].phase == CheckStash,
    val r = shell[0]
    nondet ok = Bool.oneOf()
    if (ok) shellOnly(at(r, if (r.op.sequencer) RebaseCheck else GitRun), disk, watch, log, true)
    else shellOnly(at(r, Done(pc)), disk, watch, log, false),
  }

  // rebase.rs `check`, sequencer arm (the rebase phase is Model 4's).
  action shRebaseCheck = all {
    shell.length() == 1, shell[0].phase == RebaseCheck,
    val r = shell[0]
    nondet ok = Bool.oneOf()
    if (ok) shellOnly(at(r, SeqRecheck), disk, watch, log, true)
    else shellOnly(at(r, Done(pc)), disk, watch, log, false),
  }

  // runner.rs run_one_on: a sequencer runs precondition::check again just
  // before git starts.
  action shSequencerRecheck = all {
    shell.length() == 1, shell[0].phase == SeqRecheck,
    val r = shell[0]
    val ok = disk.lock == Free and disk.idx.ver == r.curVer and disk.head == r.curHead
    if (ok) shellOnly(at(r, GitRun), disk, watch, log, true)
    else shellOnly(at(r, Done(pc)), disk, watch, log, false),
  }

  // What runs under the lock first.
  pure def afterAcquire(k: Kind): Phase = match k {
    | PatchStage => GitCheck
    | UndoReplay => UBody
    | _ => GitRun   // FileStage, Commit, DiscardPath
  }

  // precondition.rs `IndexLock::acquire` (write_paths,
  // write_patch, run_commit, discard_path, replay): `create_new`
  // index.lock (AlreadyExists -> PreconditionChanged, nothing held), then
  // the value check (HEAD and index); a mismatch drops the lock.
  action shAcquire = all {
    shell.length() == 1,
    val r = shell[0]
    all {
      r.phase == Acquire or (r.phase == UBody and not(r.held)),
      if (disk.lock != Free) shellOnly(at(r, Done(pc)), disk, watch, log, false)
      else {
        val d = { ...disk, lock: Ours }
        val ok = disk.idx.ver == r.curVer and disk.head == r.curHead
        if (ok) shellOnly({ ...r, phase: afterAcquire(r.op.kind), held: true }, d, true, log, true)
        else shellOnly(at(r, Done(pc)), disk, true, log, false)
      },
    },
  }

  // `git apply --check` (staging.rs write_patch on the private copy under
  // our lock; discard.rs apply_outcome on the worktree, no lock). A patch
  // fails only on content that moved under it.
  action shGitCheck = all {
    shell.length() == 1, shell[0].phase == GitCheck,
    val r = shell[0]
    val fits =
      if (r.op.kind == DiscardPatch) disk.wt == r.op.seenWt
      else disk.lock == Ours and disk.idx.ver == r.curVer
    nondet applies = (if (fits) Set(true) else Bool).oneOf()
    if (applies) shellOnly(at(r, GitRun), disk, watch, log, true)
    else if (r.op.kind == DiscardPatch)
      // P22 (F5-1): `discard.rs:356` re-checks `version_on_disk` on both `--check`
      // and apply failure; folded here because the post-failure re-check is unprobed.
      if (disk.wt != r.op.seenWt) shellOnly(at(r, Done(pc)), disk, watch, log, false)
      else shellOnly(at(r, Done(Failed(Bug))), disk, watch, log, false)
    else shellOnly(at(r, Verify(true)), disk, watch, log, false),
  }

  // One git run (`run_child`). Per kind:
  //   FileStage: `git add`/`restore --staged` (or `update-index
  //     --force-remove`) on the private copy, 1 or 2 runs.
  //   PatchStage: `git apply --cached` on the private copy.
  //   Commit: `git commit` on the private copy; when it lands HEAD moves.
  //   DiscardPatch: `git apply` on the worktree (no lock).
  //   DiscardPath: checkout of the indexed file to scratch (if tracked).
  //   RunGitPlain: the git command; one that writes the index takes
  //     `index.lock` itself and fails on a held one (classify ->
  //     PreconditionChanged). 1 or 2 runs.
  //   UndoReplay: `update-ref` (under our lock it moves HEAD's branch), or
  //     `git switch` (takes `index.lock` itself), or a verify-only run.
  action shGitRun = all {
    shell.length() == 1,
    val r = shell[0]
    val k = r.op.kind
    all {
      r.phase == GitRun or (r.phase == UBody and r.runs < 3),
      nondet success = Bool.oneOf()
      nondet same = (if (k == UndoReplay and success) Bool else Set(false)).oneOf()
      nondet more = (if (k.in(Set(FileStage, RunGitPlain)) and success and r.runs + 1 < r.op.maxRuns) Bool else Set(false)).oneOf()
      nondet cancelled = (if (not(success) and r.op.killable) Bool else Set(false)).oneOf()
      nondet switch = (if (k == UndoReplay and not(r.held)) Bool else Set(false)).oneOf()
      val r1 = { ...r, runs: r.runs + 1 }
      if (k == FileStage) {
        if (success) shellOnly(at(r1, if (more and r1.runs < r.op.maxRuns) GitRun else Verify(false)), disk, watch, log, true)
        else shellOnly(at(r1, Verify(true)), disk, watch, log, false)
      } else if (k == PatchStage) {
        val fits = disk.lock == Ours and disk.idx.ver == r.curVer
        if (fits or success) shellOnly(at(r1, Verify(false)), disk, watch, log, true)
        else shellOnly(at(r1, Verify(true)), disk, watch, log, false)
      } else if (k == Commit) {
        nondet landedOnCancel = (if (not(success) and cancelled) Bool else Set(false)).oneOf()
        nondet commitH = (if (success or (cancelled and landedOnCancel)) disk.heads.union(Set(disk.hiHead + 1)) else Set(disk.head)).oneOf()
        if (success or (cancelled and landedOnCancel)) {
          val d = setHead(disk, commitH)
          val rec = applied(r, disk, true, false,
            (disk.idx.aOut and disk.idx.aVer != r.op.seenA) or (disk.idx.bOut and disk.idx.bVer != r.op.seenB),
            disk.wt)
          shellOnly({ ...at(r1, Verify(false)), curHead: d.head }, d, true, log.append(rec), success)
        } else shellOnly(at(r1, Release(if (cancelled) Cancelled else Failed(Expected))), disk, watch, log, false)
      } else if (k == DiscardPatch) {
        val fits = disk.wt == r.op.seenWt
        if (fits or success) {
          val rec = applied(r, disk, false, disk.wtOut and disk.wt != r.op.seenWt, false, r.op.seenWt)
          shellOnly(at(r1, Done(Succeeded)), { ...disk, wt: disk.wt + 1, wtOut: false }, true, log.append(rec), true)
        } else if (disk.wt != r.op.seenWt) {
          // P22 (F5-1): `discard.rs:356` re-checks `version_on_disk` on apply failure
          // and reports PreconditionChanged when a concurrent editor edit changed the file.
          // Folded into `shGitRun` because the post-failure re-check is unprobed.
          shellOnly(at(r1, Done(pc)), disk, watch, log, false)
        } else shellOnly(at(r1, Done(Failed(Bug))), disk, watch, log, false)
      } else if (k == DiscardPath) {
        all {
          r.runs == 0,
          if (success) shellOnly(at(r1, Verify(false)), disk, watch, log, true)
          else shellOnly(at(r1, Release(Failed(Environment))), disk, watch, log, false),
        }
      } else if (k == RunGitPlain) {
        if (r.op.writesIndex and disk.lock != Free) shellOnly(at(r1, Done(pc)), disk, watch, log, false)
        else if (success) {
          nondet nextH = (if (r.op.movesHead) disk.heads.union(Set(disk.hiHead + 1)) else Set(disk.head)).oneOf()
          nondet nextV = (if (r.op.writesIndex) disk.vers.union(Set(disk.hiVer + 1)) else Set(disk.idx.ver)).oneOf()
          val willMore = more and r1.runs < r.op.maxRuns
          // `runner.rs:757` `classify_stash_save`: `git stash push` exits 0
          // ("No local changes to save", even if git refreshed index stat data)
          // and is classified `ErrorClass::Expected`.
          nondet stashNoop = (if (not(willMore) and not(r.op.sequencer)) Bool else Set(false)).oneOf()
          val d0 = if (r.op.writesIndex) setVer(disk, nextV) else disk
          val d = if (r.op.movesHead) setHead(d0, nextH) else d0
          val l = if (r.op.writesIndex) log.append(applied(r, disk, false, false, false, disk.wt)) else log
          val nextPhase = if (willMore) GitRun else if (stashNoop) Done(Failed(Expected)) else Done(Succeeded)
          shellOnly({ ...at(r1, nextPhase), curVer: d.idx.ver, curHead: d.head },
                    d, r.op.writesIndex or watch, l, true)
        } else {
          // A sequencer or merge that exits non-zero (e.g. conflict pause) may
          // still have moved HEAD and/or written conflict markers to the index.
          nondet movedOnFail = (if (r.op.movesHead) Bool else Set(false)).oneOf()
          nondet wroteOnFail = (if (r.op.writesIndex) Bool else Set(false)).oneOf()
          nondet nextH = (if (movedOnFail) disk.heads.union(Set(disk.hiHead + 1)) else Set(disk.head)).oneOf()
          nondet nextV = (if (wroteOnFail) disk.vers.union(Set(disk.hiVer + 1)) else Set(disk.idx.ver)).oneOf()
          val d0 = if (wroteOnFail) setVer(disk, nextV) else disk
          val d = if (movedOnFail) setHead(d0, nextH) else d0
          val l = if (wroteOnFail) log.append(applied(r, disk, false, false, false, disk.wt)) else log
          shellOnly(at(r1, Done(if (cancelled and r.op.killable) Cancelled else Failed(Expected))),
                    d, wroteOnFail or movedOnFail or watch, l, false)
        }
      } else {
        // UndoReplay: restoring HEAD may return to an earlier head id (0..hiHead).
        nondet backHead = disk.heads.union(Set(disk.hiHead + 1)).oneOf()
        nondet undoFail = (if (not(success)) Set(PreconditionChanged, Expected) else Set(PreconditionChanged)).oneOf()
        val dHead = setHead(disk, backHead)
        if (r.held) {
          if (success) {
            val d = if (same) disk else dHead
            val l = if (same) log else log.append(applied(r, disk, true, false, false, disk.wt))
            shellOnly({ ...r1, curHead: d.head }, d, watch or not(same), l, true)
          } else shellOnly(at(r1, Release(Failed(undoFail))), disk, watch, log, false)
        } else if (switch) {
          if (disk.lock != Free) shellOnly(at(r1, Done(pc)), disk, watch, log, false)
          else if (not(success)) shellOnly(at(r1, Done(Failed(undoFail))), disk, watch, log, false)
          else {
            nondet back = disk.vers.oneOf()
            val d = setVer(dHead, back)
            shellOnly({ ...r1, curHead: d.head, curVer: back }, d, true,
                      log.append(applied(r, disk, false, false, false, disk.wt)), true)
          }
        } else {
          if (success) shellOnly(r1, disk, watch, log, true)
          else shellOnly(at(r1, Done(Failed(undoFail))), disk, watch, log, false)
        }
      },
    },
  }

  // precondition.rs `IndexLock::verify` (= check_values: HEAD and index;
  // write_paths, discard_path), `still_holds` (our lock file still at
  // `index.lock`, index id unchanged; run_commit, and after a failed git run
  // in write_paths) or `still_expects` (`still_holds` and HEAD unchanged;
  // write_patch, also after a failed git run). discard_path also runs
  // `locate`, which is part of `shWorktreeInstall` here.
  action shVerify = all {
    shell.length() == 1,
    val r = shell[0]
    val k = r.op.kind
    val ours = disk.lock == Ours
    val moved = disk.idx.ver != r.curVer
    // DiscardPath may skip its checkout (an untracked file): verify follows the lock.
    val afterFail = match r.phase { | Verify(f) => f | _ => false }
    all {
      match r.phase {
        | Verify(_) => true
        | GitRun => k == DiscardPath and r.runs == 0
        | _ => false
      },
      if (k == FileStage and not(afterFail)) {
        if (not(moved) and disk.head == r.curHead) shellOnly(at(r, Install), disk, watch, log, true)
        else shellOnly(at(r, Release(pc)), disk, watch, log, false)
      } else if (k == DiscardPath) {
        if (not(moved) and disk.head == r.curHead) shellOnly(at(r, WtInstall), disk, watch, log, true)
        else shellOnly(at(r, Release(pc)), disk, watch, log, false)
      } else if (k == Commit) {
        // The commit landed: whatever happens to the install, Succeeded.
        if (not(ours)) shellOnly(at(r, Done(Succeeded)), disk, watch, log, false)
        else if (moved) shellOnly(at(r, Release(Succeeded)), disk, watch, log, false)
        else shellOnly(at(r, Install), disk, watch, log, true)
      } else {
        // still_holds: FileStage after a failed run; still_expects: PatchStage.
        nondet env = Bool.oneOf()
        if (not(ours)) shellOnly(at(r, Done(pc)), disk, watch, log, false)
        else if (moved or (k == PatchStage and disk.head != r.curHead)) shellOnly(at(r, Release(pc)), disk, watch, log, false)
        else if (not(afterFail)) shellOnly(at(r, Install), disk, watch, log, true)
        else if (k == PatchStage) shellOnly(at(r, Release(Failed(Bug))), disk, watch, log, true)
        else shellOnly(at(r, Release(Failed(if (env) Environment else Expected))), disk, watch, log, true)
      },
    },
  }

  // precondition.rs `IndexLock::replace`: refuses (nothing renamed) unless
  // `index.lock` is still our file; else writes the bytes and renames
  // `index.lock` over `index`, which also releases the lock.
  action shInstall = all {
    shell.length() == 1,
    val r = shell[0]
    val k = r.op.kind
    all {
      r.phase == Install or (r.phase == UBody and r.held),
      nondet nextV = disk.vers.union(Set(disk.hiVer + 1)).oneOf()
      if (disk.lock != Ours)
        shellOnly(at(r, Done(if (k == Commit) Succeeded else pc)), disk, watch, log, false)
      else {
        val staged = k == FileStage or k == PatchStage
        val i0 = disk.idx
        val idx1 =
          if (staged) { ...i0, ver: nextV, aVer: i0.aVer + 1, aOut: false }
          else { ...i0, ver: nextV }
        val d = { ...disk, idx: idx1, lock: Free,
                  hiVer: if (nextV > disk.hiVer) nextV else disk.hiVer,
                  vers: disk.vers.union(Set(nextV)) }
        val rec = applied(r, disk, true, staged and disk.idx.aOut and disk.idx.aVer != r.op.seenA, false, disk.wt)
        shellOnly({ ...at(r, Done(Succeeded)), held: false }, d, true, log.append(rec), true)
      },
    },
  }

  // discard.rs `locate` + `install_file` (discard_path) or the undo of a
  // discard writing the saved file back (undo.rs restore_discard): the
  // worktree file is replaced while our IndexLock is held; `install_file`
  // refuses a file that changed since the request. The lock is then
  // dropped (Drop).
  action shWorktreeInstall = all {
    shell.length() == 1,
    val r = shell[0]
    all {
      r.phase == WtInstall or (r.phase == UBody and r.held),
      val expWt = if (r.op.kind == DiscardPath) r.op.seenWt else disk.wt
      if (disk.wt == expWt) {
        val rec = applied(r, disk, true, false, false, expWt)
        shellOnly(at(r, Release(Succeeded)), { ...disk, wt: disk.wt + 1, wtOut: false }, true, log.append(rec), true)
      } else shellOnly(at(r, Release(pc)), disk, watch, log, false),
    },
  }

  // What can fail under the lock before the first git run without a probed
  // step (write_paths: worktree reads, index-shape refusals, scratch dir,
  // `locate`/`leaf`; write_patch: scratch dir; run_commit: scratch dir, a
  // cancel; discard_path: the file check, scratch dir; replay: restore).
  pure def earlyEndings(k: Kind): Set[Outcome] = match k {
    | FileStage => Set(Failed(Expected), Failed(Environment), pc)
    | PatchStage => Set(Failed(Environment))
    | Commit => Set(Failed(Environment), Cancelled)
    | DiscardPath => Set(pc, Failed(Bug), Failed(Environment))
    | UndoReplay => Set(pc, Failed(Bug), Failed(Environment))
    | _ => Set()
  }

  // Drop for IndexLock: our lock file is deleted (a lock that is no longer
  // ours is left alone). The run then reports its outcome.
  action shLockRelease = all {
    shell.length() == 1,
    val r = shell[0]
    val early = r.held and r.runs == 0 and match r.phase {
      | GitRun => r.op.kind != RunGitPlain
      | GitCheck => r.op.kind == PatchStage
      | UBody => true
      | _ => false
    }
    val fixed = match r.phase { | Release(_) => true | _ => false }
    all {
      fixed or early,
      nondet e = (if (fixed) Set(Succeeded) else earlyEndings(r.op.kind)).oneOf()
      val o = match r.phase { | Release(x) => x | _ => e }
      val d = if (disk.lock == Ours) { ...disk, lock: Free } else disk
      shellOnly({ ...at(r, Done(o)), held: false }, d, true, log, o == Succeeded),
    },
  }

  // ---- stale-lock removal: shell then core -----------------------------------------------

  // app session.rs RemoveStaleLock on the background executor:
  // precondition.rs `remove_index_lock` deletes whatever `index.lock` is
  // there; the session then sends StaleLockRemoved.
  action shellRemoveLock = all {
    removeCmd == RPending,
    removeCmd' = RDone,
    disk' = { ...disk, lock: Free },
    removedLive' = (removedLive or disk.lock == Foreign or disk.lock == Ours),
    watch' = true,
    obs' = obs,
    core' = core, shell' = shell, reads' = reads, requests' = requests,
    outEvents' = outEvents, log' = log,
  }

  // step.rs Event::StaleLockRemoved: lock_removal Idle, then a full read.
  action coreStaleLockRemoved = all {
    removeCmd == RDone,
    removeCmd' = RNone,
    val rr = requestRead({ ...core, lockRemoval: LIdle })
    all {
      coreDone(rr._1, [rr._2]),
      obs' = { ...obs, readId: rr._2.id },
    },
    requests' = requests, disk' = disk, watch' = watch,
    removedLive' = removedLive, outEvents' = outEvents, log' = log,
  }

  // ---- outside git processes and editors -----------------------------------------------

  action outsideOnly(d: Disk): bool = all {
    disk' = d, watch' = true, outEvents' = outEvents + 1,
    core' = core, shell' = shell, reads' = reads, requests' = requests,
    removeCmd' = removeCmd, removedLive' = removedLive, log' = log, obs' = obs,
  }

  // Any git that writes the index (an editor's `git status`, a terminal
  // `git add`/`commit`) first creates `index.lock`.
  action outsideLock = all {
    disk.lock == Free,
    outsideOnly({ ...disk, lock: Foreign }),
  }

  // ... and renames it over the index: a refresh with the same content, a
  // real change to `a` or to `b`, a commit, a HEAD-only change (allow-empty /
  // checkout onto same tree / HEAD restore), a return to an earlier index
  // (`git reset`), or nothing (the lock is removed).
  action outsideRelease = all {
    disk.lock == Foreign,
    nondet change = Set("rewrite", "realA", "realB", "commit", "headOnly", "headAndIndex", "back", "none").oneOf()
    nondet back = (if (change == "back") disk.vers else Set(0)).oneOf()
    nondet backHead = (if (change == "headOnly" or change == "headAndIndex" or change == "back") disk.heads.union(Set(disk.hiHead + 1)) else Set(0)).oneOf()
    val i = disk.idx
    val fresh = disk.hiVer + 1
    val idx2 =
      if (change == "rewrite") { ...i, ver: fresh }
      else if (change == "realA") { ...i, ver: fresh, aVer: i.aVer + 1, aOut: true }
      else if (change == "realB") { ...i, ver: fresh, bVer: i.bVer + 1, bOut: true }
      else if (change == "commit" or change == "headAndIndex") { ...i, ver: fresh }
      else if (change == "back") { ...i, ver: back }
      else i
    val keepsVer = change == "back" or change == "none" or change == "headOnly"
    val d1 = { ...disk, idx: idx2, lock: Free,
               hiVer: if (keepsVer) disk.hiVer else fresh,
               vers: if (keepsVer) disk.vers else disk.vers.union(Set(fresh)) }
    val d2 =
      if (change == "commit") newHead(d1)
      else if (change == "headOnly" or change == "headAndIndex" or change == "back")
        setHead(d1, backHead)
      else d1
    outsideOnly(d2),
  }

  // A git that dies holding the lock leaves a stale `index.lock`.
  action outsideCrash = all {
    disk.lock == Foreign,
    outsideOnly({ ...disk, lock: Stale }),
  }

  // An editor saves path `a` (no `index.lock`).
  action outsideWorktreeEdit = outsideOnly({ ...disk, wt: disk.wt + 1, wtOut: true })

  // ---- stutters -------------------------------------------------------------------------

  // Every other core event (OpProgress, NoticeDismissed, AuthNeeded,
  // AuthAnswered, a request refused up front, OpCancelRequested for the
  // running op, UndoStackRestored, rebase-draft events): none changes the
  // queue, the running op, freshness, lock removal, the retry or anything
  // else this model holds.
  action coreOther = all {
    disk' = disk, core' = core, shell' = shell, reads' = reads, watch' = watch,
    removeCmd' = removeCmd, removedLive' = removedLive, outEvents' = outEvents,
    requests' = requests, log' = log, obs' = obs,
  }

  // Nothing in flight and nothing queued: the run may end here. A deadlock
  // report from `quint verify` therefore means a stuck queue.
  action quiescent = all {
    core.queue.length() == 0, shell.length() == 0, reads.length() == 0,
    not(watch), removeCmd == RNone,
    coreOther,
  }

  action step = any {
    all {
      requests < MaxRequests,
      any { userFileStage, userPatchStage, userCommit, userDiscardPatch,
            userDiscardPath, userUndo, userRunGitPlain },
    },
    userCancelQueued, userRemoveStaleLock,
    all { reads.length() < MaxReads, any { userRefresh, watcherFire } },
    shellReadIndex, shellReadLock, shellReadFailed, coreStateRead, coreReadFailed,
    coreUndoSnapshotTaken, coreOpFinished,
    shUndoSnap, shCheckLock, shCheckValues, shCheckRefs, shCheckStash, shRebaseCheck,
    shSequencerRecheck, shAcquire, shGitCheck, shGitRun, shVerify, shInstall,
    shWorktreeInstall, shLockRelease,
    shellRemoveLock, coreStaleLockRemoved,
    all {
      outEvents < MaxOutside,
      any { outsideLock, outsideRelease, outsideCrash, outsideWorktreeEdit },
    },
    quiescent,
  }

  // ---- observations for trace validation (specs/quint/trace/RefreshTrace.tla) ----------
  val obsHead = disk.head
  val obsIndexVer = disk.idx.ver
  val obsLocked = disk.lock != Free
  val obsFresh = match core.fresh { | Fresh => "Fresh" | Pending(_) => "Pending" | ReadFail(_) => "Failed" }
  val obsQueueLen = core.queue.length()
  val obsRunning = core.running.length() > 0
  val obsRetried = core.retry != -1
  val obsLockRemoval = match core.lockRemoval { | LIdle => "Idle" | Removing => "Removing" }
  val obsSnapHead = core.snap.head
  val obsSnapIndex = core.snap.ver
  val obsSnapLocked = core.snap.locked

  // ---- invariants -----------------------------------------------------------------------

  // Law 12 (PRD.md): no write to `.git` (index or HEAD) lands while another
  // process holds index.lock. `DiscardPatch` runs `git apply` on the worktree
  // only and never writes to `.git`.
  val noWriteUnderForeignLock =
    log.indices().forall(i => log[i].kind != DiscardPatch implies not(log[i].lockOther))

  // No rename of someone else's lock file over the index (F1 A7, P15a).
  val neverClobbersLock = log.indices().forall(i => not(log[i].clobbersLock))

  // A request is retried at most once (DECISIONS 2026-12-01).
  val retryAtMostOnce =
    core.queue.indices().forall(i => core.queue[i].attempt <= 2) and
    shell.indices().forall(i => shell[i].op.attempt <= 2)

  // The core and the shell agree on what runs.
  val runningMatches = core.running.length() == shell.length()

  // Law 11: with no watcher event pending, no read in flight and a fresh
  // snapshot, the snapshot is disk.
  val snapshotIsDisk =
    (not(watch) and reads.length() == 0 and core.fresh == Fresh) implies
      (core.snap.ver == disk.idx.ver and core.snap.head == disk.head and
       core.snap.locked == (disk.lock != Free))

  // A staging or patch-discard write (P15b / F1 A5 + P22 / F5-1) that collides
  // with an outside change ends PreconditionChanged, never ErrorClass::Bug.
  val collisionNeverClassedBug =
    core.ended.indices().forall(i =>
      core.ended[i].op.kind.in(Set(FileStage, PatchStage, DiscardPatch)) implies
        core.ended[i].result != Ended(Failed(Bug)))

  // Rule 4 inside the P15b boundary: every write made under our IndexLock
  // applies on the index id, HEAD (and file) it expected, moved on only by
  // our own writes.
  val lockedWritesApplyOnExpectedState =
    log.indices().forall(i => log[i].locked implies
      (log[i].expVer == log[i].foundVer and log[i].expHead == log[i].foundHead and
       log[i].expWt == log[i].foundWt))

  // Conditional progress for gated requests (P15b A4: hunk clicks and file
  // toggles are sent only when `diff_is_current`/`settled`): if no outside
  // event came after the read the request was based on, it is not refused
  // as stale and does not end PreconditionChanged.
  val progressIfQuietGated =
    core.ended.indices().forall(i =>
      val e = core.ended[i]
      (e.op.gated and (e.result == StaleDiff or e.result == Ended(pc))) implies
        e.outAtEnd > e.op.outAtRequest)

  val allInvariants =
    noWriteUnderForeignLock and neverClobbersLock and retryAtMostOnce and runningMatches and
    snapshotIsDisk and collisionNeverClassedBug and lockedWritesApplyOnExpectedState and
    progressIfQuietGated

  // ---- stricter properties given up by approved trade-offs (not in allInvariants) ------

  // A3/D2 (DECISIONS 2026-12-01): the whole-file retry runs on whatever index
  // it finds, so it can replace an outside change to the same path.
  val strict_noOverwriteOfUnseenChange = log.indices().forall(i => not(log[i].overwritesUnseen))

  // P15b residual (3) (DECISIONS 2026-12-03): CommitRequested carries no
  // request-time `based_on`, so an outside `git add` read before dispatch is
  // committed.
  val strict_commitHasOnlySeenContent = log.indices().forall(i => not(log[i].includesUnseen))

  // P15b boundary (DECISIONS 2026-12-03): only FileStage, PatchStage, Commit
  // (and DiscardPath, undo installs) hold IndexLock from check to install;
  // a discard patch and the other RunGit writes are check-then-spawn (R12).
  val strict_allWritesApplyOnExpectedState =
    log.indices().forall(i =>
      log[i].expVer == log[i].foundVer and log[i].expHead == log[i].foundHead and
      log[i].expWt == log[i].foundWt)

  // P15a (DECISIONS 2026-12-03): removal is confirmed by the user on a fresh
  // snapshot; a live process may still hold the lock by then.
  val strict_neverRemovesLiveLock = not(removedLive)

  // P22 (F5-1 fixed in discard.rs:356): DiscardPatch is now also included in
  // `collisionNeverClassedBug` above; kept as an alias for compatibility.
  val strict_discardCollisionNeverClassedBug =
    core.ended.indices().forall(i =>
      core.ended[i].op.kind == DiscardPatch implies
        core.ended[i].result != Ended(Failed(Bug)))
}
