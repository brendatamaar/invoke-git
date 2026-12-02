// Coverage record (docs/spec/verification.md, "Coverage records"):
// covers:
//   crates/core/src/step.rs: step (Event::FilesRequested, StageRequested,
//     CommitRequested, CancelRequested for a queued op, RemoveStaleLockRequested,
//     DiskChanged, StateRead, OpFinished), enqueue, enqueue_front,
//     retries_after_collision, request_read, apply_read, dispatch (based_on
//     checks and the `state.ops.retry` exemption), cancel (queued branch),
//     remove_stale_lock
//   crates/core/src/state.rs: OpQueue (running, queued, retry), Freshness,
//     RepoState::fresh_disk
//   crates/shell/src/precondition.rs: current, index_id (as an opaque id),
//     check, check_values, IndexLock::acquire, IndexLock::verify,
//     IndexLock::replace, Drop for IndexLock, remove_index_lock
//   crates/shell/src/runner.rs: GitRunner execute (precondition::check, then
//     the git run), run_one
//   crates/shell/src/staging.rs: StagingRunner::write_paths (whole-file),
//     StagingRunner::apply_outcome (patch)
//   crates/shell/src/read.rs: read_state (head and index first, lock last)
//   crates/app/src/repo_view.rs: the file-toggle gate (`settled`) before
//     `files_request`; crates/app/src/session.rs: exec of RemoveStaleLock on
//     the background executor
// sync: unconfirmed (written against 2c212fa)
//
// F1 exploratory model, area A: op queue, guard and retry. Not a CI model.
//
// Abstractions (each one a stated gap, not a silent merge):
//   * The index is an id (`ver`, the trailer checksum `index_id` returns) and
//     two paths: `a` (the path the user stages) and `b` (any other path).
//     Each path has a content version and whether its last real change came
//     from an outside process. A rewrite with the same content (an editor's
//     `git status` refresh) changes `ver` only.
//   * A read is two steps, as `read_state` reads HEAD and the index first and
//     `index.lock` last; the `StateRead` event is applied in the same step as
//     the lock read (the event channel is FIFO and the core is the only
//     consumer).
//   * `IndexLock::acquire` is `create_new` then `check_values`; between the two
//     only lock-honouring writers exist and they are all blocked by our lock,
//     so it is one step. The same holds for `write_paths` after the lock is
//     taken: git on the private copy, `lock.verify`, `lock.replace` is one step
//     (`shInstall`), except that it looks at who holds `index.lock` when it
//     renames, because `remove_index_lock` can delete our lock.
//   * `check_values` reads HEAD and then the index (two reads); any outside
//     write between them changes the index, so the outcome equals one of the
//     two orderings. One step.
//   * The undo snapshot gate (`SnapshotForUndo` before `RunGit`) and
//     `check_refs` are not modelled; they add delay only, which the model's
//     interleaving already allows.
//   * Outside processes always honour `index.lock` (all git writers do).
module queue_guard {
  // ---- bounds ---------------------------------------------------------------
  pure val MaxRequests = 2
  pure val MaxOutside = 4 // outside lock events (take, release, crash)

  // ---- types ------------------------------------------------------------------
  type Kind = FileStage | PatchStage | Commit
  // Who holds `index.lock`. `Stale`: a process that died with the lock held.
  type Lock = Free | Ours | Foreign | Stale
  type Index = { ver: int, aVer: int, aOut: bool, bVer: int, bOut: bool }
  type Disk = { idx: Index, head: int, lock: Lock }
  // `DiskState` as the core keeps it: index id, head, and a lock seen or not.
  type Snap = { idx: Index, head: int, locked: bool, outAt: int }
  // A queued op. `seenA`/`seenB` are the path versions the user saw when the
  // request was made (ghost); `basedOn` is the index id the request carries;
  // `outAtRequest` counts outside lock events up to the read the request's
  // snapshot came from (ghost).
  // `origin` and `attempt` are ghosts that follow a request through a retry.
  type Op = {
    id: int, origin: int, attempt: int, kind: Kind,
    basedOn: int, seenA: int, seenB: int, outAtRequest: int
  }
  type Class = PreconditionChanged | Bug | Environment
  type Outcome = Succeeded | Failed(Class)
  type Phase = CheckLock | CheckValues | Acquire | Install | GitCheck | GitRun | Done(Outcome)
  // The core's `RunningOp` plus the `Expect` the dispatch put on its command.
  type Running = { op: Op, expectVer: int, expectHead: int }
  type Run = { op: Op, expectVer: int, expectHead: int, phase: Phase }
  type Result = StaleDiff | Cancelled | Ended(Outcome)
  type EndRec = { op: Op, result: Result, outAtEnd: int }
  type Freshness = Fresh | Pending(int)
  // stage 0: requested, nothing read yet; stage 1: head and index read.
  type Read = { id: int, stage: int, head: int, idx: Index, outAt: int }
  // One write that reached disk, with what it found there.
  type Applied = {
    kind: Kind, op: int,
    expectVer: int, foundVer: int, expectHead: int, foundHead: int,
    lockOther: bool,         // a lock other than ours was held when it applied
    overwritesUnseen: bool,  // replaced an outside change to `a` the request never saw
    includesUnseen: bool,    // a commit that took an outside change the user never saw
    clobbersLock: bool,      // renamed another process's index.lock over the index
  }
  type Core = {
    snap: Snap, snapRead: int, readsNext: int, fresh: Freshness,
    queue: List[Op], running: List[Running], retry: int, nextId: int,
    ended: List[EndRec],
  }

  // ---- state ------------------------------------------------------------------
  var disk: Disk
  var core: Core
  var shell: List[Run]   // the shell's half of the running write (0 or 1)
  var reads: List[Read]  // ReadState commands in flight
  var watch: bool        // a debounced watcher event is pending
  var removeCmd: bool    // a RemoveStaleLock command waits on the background executor
  var removedLive: bool  // ghost: remove_index_lock deleted a live process's lock
  var outEvents: int     // ghost: outside lock events so far
  var requests: int
  var log: List[Applied]

  pure val idx0 = { ver: 0, aVer: 0, aOut: false, bVer: 0, bOut: false }

  action init = all {
    disk' = { idx: idx0, head: 0, lock: Free },
    core' = {
      snap: { idx: idx0, head: 0, locked: false, outAt: 0 }, snapRead: 0, readsNext: 1,
      fresh: Fresh, queue: [], running: [], retry: -1, nextId: 0, ended: [],
    },
    shell' = [], reads' = [], watch' = false, removeCmd' = false,
    removedLive' = false, outEvents' = 0, requests' = 0, log' = [],
  }

  // ---- core helpers (pure, crates/core/src/step.rs) ----------------------------

  // step.rs `request_read`: next read id, freshness Pending, a ReadState command.
  pure def requestRead(c: Core): (Core, Read) =
    ({ ...c, readsNext: c.readsNext + 1, fresh: Pending(c.readsNext) },
     { id: c.readsNext, stage: 0, head: 0, idx: idx0, outAt: 0 })

  // state.rs `RepoState::fresh_disk` is Some.
  pure def isFresh(c: Core): bool = c.fresh == Fresh

  // step.rs `dispatch`: while nothing runs and the queue is not empty, the
  // snapshot is fresh and its lock Free, pop the front; a stale `based_on`
  // (PatchStage always; FileStage unless it is `ops.retry`) is refused and the
  // loop goes on; otherwise it becomes `running` with `Expect` from the snapshot.
  pure def dispatch(c: Core, outNow: int): Core =
    if (c.running.length() > 0 or c.queue.length() == 0 or not(isFresh(c)) or c.snap.locked) c
    else
      c.queue.foldl({ ...c, queue: [] }, (acc, op) =>
        if (acc.running.length() > 0) { ...acc, queue: acc.queue.append(op) }
        else {
          val stale = op.basedOn != c.snap.idx.ver
          val refused = match op.kind {
            | PatchStage => stale
            | FileStage => stale and c.retry != op.id
            | Commit => false
          }
          if (refused)
            { ...acc, ended: acc.ended.append({ op: op, result: StaleDiff, outAtEnd: outNow }) }
          else
            { ...acc, running: [{ op: op, expectVer: c.snap.idx.ver, expectHead: c.snap.head }] }
        })

  // The RunGit / ApplyPatchToIndex command a dispatch emits starts the shell run.
  pure def started(before: Core, after: Core, sh: List[Run]): List[Run] =
    if (before.running.length() == 0 and after.running.length() == 1)
      val r = after.running[0]
      [{ op: r.op, expectVer: r.expectVer, expectHead: r.expectHead, phase: CheckLock }]
    else sh

  // Every core event ends with `dispatch` (step.rs `step`, last lines).
  action coreDone(c1: Core, newReads: List[Read]): bool = {
    val c2 = dispatch(c1, outEvents)
    all {
      core' = c2,
      shell' = started(core, c2, shell),
      reads' = reads.concat(newReads),
    }
  }

  // ---- the user, through the app ------------------------------------------------

  pure def newOp(c: Core, kind: Kind, outNow: int): Op =
    { id: c.nextId, origin: c.nextId, attempt: 1, kind: kind,
      basedOn: c.snap.idx.ver, seenA: c.snap.idx.aVer, seenB: c.snap.idx.bVer,
      outAtRequest: c.snap.outAt }

  // step.rs `enqueue`.
  pure def enqueue(c: Core, op: Op): Core =
    { ...c, queue: c.queue.append(op), nextId: c.nextId + 1 }

  // app repo_view.rs file toggle: sent only when `settled` (nothing running or
  // queued, snapshot fresh), `based_on` = the fresh snapshot's index id; then
  // step.rs Event::FilesRequested -> `enqueue`.
  action userFileStage = all {
    requests < MaxRequests,
    core.running.length() == 0, core.queue.length() == 0, isFresh(core),
    requests' = requests + 1,
    coreDone(enqueue(core, newOp(core, FileStage, outEvents)), []),
    disk' = disk, watch' = watch, removeCmd' = removeCmd,
    removedLive' = removedLive, outEvents' = outEvents, log' = log,
  }

  // app repo_view.rs hunk/line click (not gated) -> Event::StageRequested ->
  // `enqueue_index_write`. `based_on` is the diff's index id; the diff is
  // reloaded after each read, so it is the snapshot's.
  action userPatchStage = all {
    requests < MaxRequests,
    requests' = requests + 1,
    coreDone(enqueue(core, newOp(core, PatchStage, outEvents)), []),
    disk' = disk, watch' = watch, removeCmd' = removeCmd,
    removedLive' = removedLive, outEvents' = outEvents, log' = log,
  }

  // app commit_box.rs -> Event::CommitRequested -> `enqueue`.
  action userCommit = all {
    requests < MaxRequests,
    requests' = requests + 1,
    coreDone(enqueue(core, newOp(core, Commit, outEvents)), []),
    disk' = disk, watch' = watch, removeCmd' = removeCmd,
    removedLive' = removedLive, outEvents' = outEvents, log' = log,
  }

  // step.rs `cancel`, queued branch: the op leaves the queue with Cancelled.
  // `ops.retry` is left as it is.
  action userCancelQueued = all {
    core.queue.length() > 0,
    nondet i = core.queue.indices().oneOf()
    val op = core.queue[i]
    coreDone({ ...core,
      queue: core.queue.slice(0, i).concat(core.queue.slice(i + 1, core.queue.length())),
      ended: core.ended.append({ op: op, result: Cancelled, outAtEnd: outEvents }) }, []),
    requests' = requests,
    disk' = disk, watch' = watch, removeCmd' = removeCmd,
    removedLive' = removedLive, outEvents' = outEvents, log' = log,
  }

  // step.rs `remove_stale_lock`: allowed when `state.snapshot` (fresh or not)
  // shows a lock and nothing of ours runs or waits; emits RemoveStaleLock.
  action userRemoveStaleLock = all {
    core.snap.locked, core.running.length() == 0, core.queue.length() == 0,
    not(removeCmd),
    removeCmd' = true,
    coreDone(core, []),
    requests' = requests,
    disk' = disk, watch' = watch,
    removedLive' = removedLive, outEvents' = outEvents, log' = log,
  }

  // ---- the core reacting to the shell -----------------------------------------------

  // step.rs Event::DiskChanged (from the debounced watcher, shell/src/watch.rs).
  action watcherFire = all {
    watch,
    watch' = false,
    val rr = requestRead(core)
    coreDone(rr._1, [rr._2]),
    requests' = requests,
    disk' = disk, removeCmd' = removeCmd,
    removedLive' = removedLive, outEvents' = outEvents, log' = log,
  }

  // shell/src/read.rs `read_state`, first part: HEAD, then the index id.
  action shellReadIndex = all {
    reads.length() > 0,
    nondet i = reads.indices().oneOf()
    all {
      reads[i].stage == 0,
      reads' = reads.replaceAt(i, { ...reads[i], stage: 1, head: disk.head, idx: disk.idx, outAt: outEvents }),
    },
    core' = core, shell' = shell, requests' = requests,
    disk' = disk, watch' = watch, removeCmd' = removeCmd,
    removedLive' = removedLive, outEvents' = outEvents, log' = log,
  }

  // step.rs `apply_read`.
  pure def applyRead(c: Core, r: Read, locked: bool): Core =
    if (r.id >= c.readsNext or r.id <= c.snapRead) c
    else {
      val c1 = { ...c, snap: { idx: r.idx, head: r.head, locked: locked, outAt: r.outAt }, snapRead: r.id }
      match c.fresh {
        | Fresh => c1
        | Pending(latest) => if (r.id >= latest) { ...c1, fresh: Fresh } else c1
      }
    }

  // shell/src/read.rs `read_state`, last part: `index.lock` exists? Then
  // Event::StateRead -> `apply_read` -> `dispatch`.
  action shellReadLock = all {
    reads.length() > 0,
    nondet i = reads.indices().oneOf()
    all {
      reads[i].stage == 1,
      val c1 = applyRead(core, reads[i], disk.lock != Free)
      val c2 = dispatch(c1, outEvents)
      all {
        core' = c2,
        shell' = started(core, c2, shell),
        reads' = reads.slice(0, i).concat(reads.slice(i + 1, reads.length())),
      },
    },
    requests' = requests,
    disk' = disk, watch' = watch, removeCmd' = removeCmd,
    removedLive' = removedLive, outEvents' = outEvents, log' = log,
  }

  pure def isDone(p: Phase): bool = match p { | Done(_) => true | _ => false }
  pure def outcomeOf(p: Phase): Outcome = match p { | Done(o) => o | _ => Succeeded }

  // step.rs Event::OpFinished: the running op ends. A whole-file stage that
  // failed with PreconditionChanged and is not itself the retry is queued
  // once more at the front (`enqueue_front`, `ops.retry`), a read is
  // requested and the step returns; otherwise the outcome becomes a notice
  // and a read is requested (law 13).
  action coreOpFinished = all {
    shell.length() == 1,
    isDone(shell[0].phase),
    {
        val outcome = outcomeOf(shell[0].phase)
        val op = shell[0].op
        val wasRetry = core.retry == op.id
        val c0 = { ...core, running: [], retry: if (wasRetry) -1 else core.retry }
        val retries = not(wasRetry) and op.kind == FileStage and outcome == Failed(PreconditionChanged)
        val c1 =
          if (retries)
            { ...c0,
              queue: [{ ...op, id: c0.nextId, attempt: op.attempt + 1 }].concat(c0.queue),
              retry: c0.nextId, nextId: c0.nextId + 1 }
          else
            { ...c0, ended: c0.ended.append({ op: op, result: Ended(outcome), outAtEnd: outEvents }) }
        val rr = requestRead(c1)
        val c2 = dispatch(rr._1, outEvents)
        all {
          core' = c2,
          shell' = started(core, c2, []),
          reads' = reads.append(rr._2),
        }
    },
    requests' = requests,
    disk' = disk, watch' = watch, removeCmd' = removeCmd,
    removedLive' = removedLive, outEvents' = outEvents, log' = log,
  }

  // ---- the shell running a write -------------------------------------------------------

  pure def done(r: Run, o: Outcome): List[Run] = [{ ...r, phase: Done(o) }]
  pure val pc = Failed(PreconditionChanged)

  // Leaves everything but the shell run, disk, watch and log as they are.
  action shellOnly(sh: List[Run], d: Disk, w: bool, l: List[Applied]): bool = all {
    shell' = sh, disk' = d, watch' = w, log' = l,
    core' = core, reads' = reads, requests' = requests,
    removeCmd' = removeCmd, removedLive' = removedLive, outEvents' = outEvents,
  }

  // precondition.rs `check`, first half (runner.rs `execute` for RunGit);
  // staging.rs `apply_outcome` first line for a patch: `index.lock` exists?
  action shCheckLock = all {
    shell.length() == 1, shell[0].phase == CheckLock,
    val r = shell[0]
    if (disk.lock != Free) shellOnly(done(r, pc), disk, watch, log)
    else shellOnly([{ ...r, phase: CheckValues }], disk, watch, log),
  }

  // precondition.rs `check_values` (`current`: HEAD and index id against the
  // Expect); staging.rs `apply_outcome` compares the index id only.
  action shCheckValues = all {
    shell.length() == 1, shell[0].phase == CheckValues,
    val r = shell[0]
    val headOk = r.op.kind == PatchStage or disk.head == r.expectHead
    val ok = headOk and disk.idx.ver == r.expectVer
    val nextPhase = match r.op.kind {
      | FileStage => Acquire
      | PatchStage => GitCheck
      | Commit => GitRun
    }
    if (not(ok)) shellOnly(done(r, pc), disk, watch, log)
    else shellOnly([{ ...r, phase: nextPhase }], disk, watch, log),
  }

  // precondition.rs `IndexLock::acquire` (from staging.rs `write_paths`):
  // `create_new` index.lock (AlreadyExists -> PreconditionChanged), then
  // `check_values`; on a mismatch the guard is dropped and removes the lock.
  action shAcquire = all {
    shell.length() == 1, shell[0].phase == Acquire,
    val r = shell[0]
    if (disk.lock != Free) shellOnly(done(r, pc), disk, watch, log)
    else if (disk.idx.ver != r.expectVer or disk.head != r.expectHead)
      shellOnly(done(r, pc), disk, true, log)
    else shellOnly([{ ...r, phase: Install }], { ...disk, lock: Ours }, true, log),
  }

  // staging.rs `write_paths` after the lock: git on a private copy of the
  // index, `lock.verify` (check_values), `lock.replace` (write our lock file
  // and rename `index.lock` over `index`), then Drop removes `index.lock` if
  // the rename did not happen. `index.lock` may no longer be ours if
  // `remove_index_lock` ran in between.
  action shInstall = all {
    shell.length() == 1, shell[0].phase == Install,
    val r = shell[0]
    val moved = disk.idx.ver != r.expectVer or disk.head != r.expectHead
    val staged = { ...disk.idx, ver: disk.idx.ver + 1, aVer: disk.idx.aVer + 1, aOut: false }
    val rec = {
      kind: FileStage, op: r.op.id,
      expectVer: r.expectVer, foundVer: disk.idx.ver,
      expectHead: r.expectHead, foundHead: disk.head,
      lockOther: disk.lock != Ours,
      overwritesUnseen: disk.idx.aOut and disk.idx.aVer != r.op.seenA,
      includesUnseen: false,
      clobbersLock: disk.lock != Ours,
    }
    if (moved)
      // verify fails; Drop removes whatever `index.lock` is there now.
      all {
        shellOnly(done(r, pc), { ...disk, lock: Free }, true, log),
      }
    else match disk.lock {
      | Ours => shellOnly(done(r, Succeeded), { ...disk, idx: staged, lock: Free }, true, log.append(rec))
      // our lock file was deleted: the rename finds nothing.
      | Free => shellOnly(done(r, Failed(Environment)), disk, watch, log)
      // someone else's lock file sits at the path: it is renamed over the index.
      | _ => shellOnly(done(r, Succeeded), { ...disk, idx: staged, lock: Free }, true, log.append(rec))
    },
  }

  // staging.rs `apply_outcome`: `git apply --cached --check` reads the index
  // (no lock). The patch's context is path `a`; if `a` changed since the diff
  // the check may fail (class Bug: the output has no "index.lock").
  action shGitCheck = all {
    shell.length() == 1, shell[0].phase == GitCheck,
    val r = shell[0]
    nondet applies = Set(true, false).oneOf()
    if (disk.idx.aVer != r.op.seenA and not(applies)) shellOnly(done(r, Failed(Bug)), disk, watch, log)
    else shellOnly([{ ...r, phase: GitRun }], disk, watch, log),
  }

  // The git run that writes: runner.rs `run_one` (`git commit`) or
  // staging.rs `apply_outcome` (`git apply --cached`). git takes
  // `index.lock` itself; a held lock fails with "index.lock': File exists",
  // which classify.rs maps to PreconditionChanged.
  action shGitRun = all {
    shell.length() == 1, shell[0].phase == GitRun,
    val r = shell[0]
    nondet applies = Set(true, false).oneOf()
    val rec = {
      kind: r.op.kind, op: r.op.id,
      expectVer: r.expectVer, foundVer: disk.idx.ver,
      expectHead: r.expectHead, foundHead: disk.head,
      lockOther: false,
      overwritesUnseen: false,
      includesUnseen: r.op.kind == Commit and (
        (disk.idx.aOut and disk.idx.aVer != r.op.seenA) or
        (disk.idx.bOut and disk.idx.bVer != r.op.seenB)),
      clobbersLock: false,
    }
    if (disk.lock != Free) shellOnly(done(r, pc), disk, watch, log)
    else match r.op.kind {
      | Commit =>
        shellOnly(done(r, Succeeded),
          { ...disk, head: disk.head + 1, idx: { ...disk.idx, ver: disk.idx.ver + 1 } }, true,
          log.append(rec))
      | _ =>
        if (disk.idx.aVer != r.op.seenA and not(applies)) shellOnly(done(r, Failed(Bug)), disk, watch, log)
        else shellOnly(done(r, Succeeded),
          { ...disk, idx: { ...disk.idx, ver: disk.idx.ver + 1, aVer: disk.idx.aVer + 1, aOut: false } },
          true, log.append(rec))
    },
  }

  // app session.rs RemoveStaleLock on the background executor:
  // precondition.rs `remove_index_lock` deletes whatever `index.lock` is
  // there, then a DiskChanged is sent.
  action shellRemoveLock = all {
    removeCmd,
    removeCmd' = false,
    disk' = { ...disk, lock: Free },
    removedLive' = (removedLive or disk.lock == Foreign or disk.lock == Ours),
    watch' = true,
    core' = core, shell' = shell, reads' = reads, requests' = requests,
    outEvents' = outEvents, log' = log,
  }

  // ---- outside git processes ----------------------------------------------------------

  action outsideOnly(d: Disk): bool = all {
    disk' = d, watch' = true, outEvents' = outEvents + 1,
    core' = core, shell' = shell, reads' = reads, requests' = requests,
    removeCmd' = removeCmd, removedLive' = removedLive, log' = log,
  }

  // Any git that writes the index (an editor's `git status`, a terminal
  // `git add`/`commit`) first creates `index.lock`.
  action outsideLock = all {
    outEvents < MaxOutside, disk.lock == Free,
    outsideOnly({ ...disk, lock: Foreign }),
  }

  // ... and renames it over the index: a refresh with the same content, a
  // real change to `a` or to `b`, a commit, or nothing (the lock is removed).
  action outsideRelease = all {
    outEvents < MaxOutside, disk.lock == Foreign,
    nondet change = Set("rewrite", "realA", "realB", "commit", "none").oneOf()
    val i = disk.idx
    val idx2 =
      if (change == "rewrite") { ...i, ver: i.ver + 1 }
      else if (change == "realA") { ...i, ver: i.ver + 1, aVer: i.aVer + 1, aOut: true }
      else if (change == "realB") { ...i, ver: i.ver + 1, bVer: i.bVer + 1, bOut: true }
      else if (change == "commit") { ...i, ver: i.ver + 1 }
      else i
    val head2 = if (change == "commit") disk.head + 1 else disk.head
    outsideOnly({ idx: idx2, head: head2, lock: Free }),
  }

  // A git that dies holding the lock leaves a stale `index.lock`.
  action outsideCrash = all {
    outEvents < MaxOutside, disk.lock == Foreign,
    outsideOnly({ ...disk, lock: Stale }),
  }

  // Nothing in flight and nothing queued: the run may end here. A deadlock
  // report from `quint verify` therefore means a stuck queue.
  action quiescent = all {
    core.queue.length() == 0, shell.length() == 0, reads.length() == 0,
    not(watch), not(removeCmd),
    disk' = disk, core' = core, shell' = shell, reads' = reads, watch' = watch,
    removeCmd' = removeCmd, removedLive' = removedLive, outEvents' = outEvents,
    requests' = requests, log' = log,
  }

  action step = any {
    userFileStage, userPatchStage, userCommit, userCancelQueued, userRemoveStaleLock,
    watcherFire, shellReadIndex, shellReadLock, coreOpFinished,
    shCheckLock, shCheckValues, shAcquire, shInstall, shGitCheck, shGitRun,
    shellRemoveLock,
    outsideLock, outsideRelease, outsideCrash,
    quiescent,
  }

  // ---- invariants (by intent) -------------------------------------------------------

  // Law 12: no write of ours lands while another process holds index.lock.
  val noWriteUnderForeignLock = log.indices().forall(i => not(log[i].lockOther))

  // Law 12 for the lock itself: we never delete a lock a live process holds
  // (or our own lock while our write holds it).
  val neverRemovesLiveLock = not(removedLive)

  // Rule 4 (AGENTS.md): every write applies on the index id and HEAD it
  // expected. Fails exactly when a write runs in the window between the guard
  // check and the git run.
  val writesApplyOnExpectedState =
    log.indices().forall(i =>
      log[i].expectVer == log[i].foundVer and log[i].expectHead == log[i].foundHead)

  // A retry (or any write) never replaces a real change another process made
  // to the path that the user's request never saw (DECISIONS 2026-12-01:
  // retry is safe because a whole-file stage does not depend on the index).
  val noOverwriteOfUnseenChange = log.indices().forall(i => not(log[i].overwritesUnseen))

  // A commit records only content the user saw staged when asking, apart
  // from changes of their own queued before it.
  val commitHasOnlySeenContent = log.indices().forall(i => not(log[i].includesUnseen))

  // No rename of someone else's lock file over the index.
  val neverClobbersLock = log.indices().forall(i => not(log[i].clobbersLock))

  // Conditional progress: if no outside process took, released or left
  // `index.lock` after the read the request was based on, the request is
  // accepted (it ends Succeeded, or the user cancelled it).
  val progressIfQuiet =
    core.ended.indices().forall(i =>
      val e = core.ended[i]
      (e.result != Ended(Succeeded) and e.result != Cancelled) implies e.outAtEnd > e.op.outAtRequest)

  // A request is retried at most once.
  val retryAtMostOnce =
    core.queue.indices().forall(i => core.queue[i].attempt <= 2) and
    shell.indices().forall(i => shell[i].op.attempt <= 2)

  // The core and the shell agree on what runs.
  val runningMatches = core.running.length() == shell.length()

  // A write that collides with an outside process is reported as
  // PreconditionChanged ("The repo changed"), never as Bug (ErrorClass::Bug
  // means a fault of ours). In this model every failure comes from a collision.
  val collisionNeverClassedBug =
    core.ended.indices().forall(i => core.ended[i].result != Ended(Failed(Bug)))

  // The invariants that held in simulation, checked together by `quint verify`.
  val heldInSimulation =
    noWriteUnderForeignLock and neverClobbersLock and retryAtMostOnce and runningMatches

  val allInvariants =
    noWriteUnderForeignLock and neverRemovesLiveLock and writesApplyOnExpectedState and
    noOverwriteOfUnseenChange and commitHasOnlySeenContent and neverClobbersLock and
    progressIfQuiet and retryAtMostOnce and runningMatches and collisionNeverClassedBug

  // ---- directed witness (quint test) ------------------------------------------------
  // The stale-lock removal the user asked for is still on the background
  // executor when our own whole-file stage takes `index.lock`; it deletes our
  // lock, an outside git takes the path, and `IndexLock::replace` renames the
  // outside lock file over the index. Too deep for random simulation.
  run clobberWitness =
    init
      .then(outsideLock).then(watcherFire).then(shellReadIndex).then(shellReadLock)
      .then(userRemoveStaleLock)
      .then(outsideRelease).then(watcherFire).then(shellReadIndex).then(shellReadLock)
      .then(userFileStage)
      .then(shCheckLock).then(shCheckValues).then(shAcquire)
      .then(shellRemoveLock).then(outsideLock).then(shInstall)
      .expect(removedLive and not(neverClobbersLock))
}
