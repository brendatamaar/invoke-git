// Coverage record (docs/spec/verification.md, "Coverage records"):
// covers:
//   crates/core/src/step.rs: Event::FetchRequested (:77, enqueue),
//     Event::PushRequested -> request_push (:72, :1696; the lease is the
//     snapshot's tracking ref, refused NotRead / NoBranch / NoRemoteValue),
//     dispatch (:820; Fetch :1061, Push :1109), Event::OpFinished (:415,
//     request_read), Event::StateRead -> apply_read (:589), request_read (:580);
//   crates/core/src/ops.rs: WriteRequest::Push { lease }, Lease;
//   crates/shell/src/git.rs: GitArgs::Fetch / GitArgs::Push invocation
//     (`--force-with-lease=<ref>:<expected>` for a lease);
//   crates/shell/src/runner.rs: Job::execute / run_one_on (the git run).
// sync: unconfirmed
//
// Model 2 of docs/spec/verification.md: background fetch vs local writes and
// force push (PRD law 10: "Force push only ever runs with --force-with-lease
// against the last fetched remote value"; DECISIONS 2026-12-02, M2-1 / R07).
//
// Actors: the user (commit, fetch, push), the core, the shell's git runs,
// someone else pushing to the remote, and another process fetching.
//
// Values: every commit has its own number. `nextId` hands out a new one for
// each commit made (by someone else on the remote, or locally); `-1` is "no
// value" (no tracking ref, or no snapshot of it). A trace numbers commits in
// the order they first appear on the remote, tracking or local branch.
//
// Steps, each one step of the code (core and shell steps are separate):
//   userRequestFetch  step.rs FetchRequested: enqueue, dispatch
//   shellFetchDone    the shell's `git fetch` ran: tracking = remote (or failed)
//   userRequestPush   step.rs request_push: lease = snapshot tracking when
//                     forced (refused up front when there is none), enqueue,
//                     dispatch
//   shellPushDone     the shell's `git push` ran: the remote takes it or not
//   coreOpFinished    step.rs OpFinished for the fetch/push: request_read
//   coreStateRead     step.rs StateRead: the snapshot's tracking ref
//   remoteMoves       someone else pushes to the remote
//   outsideFetch      another process fetches (tracking = remote)
//   userCommit        the local branch moves (a commit, a pull, ...)
//   coreOther         any other core event: remote, tracking, snapTracking
//                     and local do not change (it may request a read)
//   quiescent         nothing to do (for `quint verify`; not a code step)
//
// Not modelled: refusals inside dispatch (RepoBusy, BranchChanged: phases and
// branch switches are not in this model), a held index.lock, the shell's read
// steps (a read sees any tracking value since it was requested: `seen`).
//
// Invariants:
//   * fetchNeverMovesALocalBranch: only the user's commits move `local`;
//   * forcePushLeasesOnLastFetchedValue: every force push ran with the lease
//     the snapshot showed when the user asked (the last fetched value the app
//     knew), and the remote took it only when it still held that value.
module fetch_vs_local {
  // The queued and running requests.
  type Req = { kind: str, force: bool, lease: int, snapAtRequest: int }
  // A push as it ran (history, for the invariant).
  type PushRec = { force: bool, lease: int, snapAtRequest: int, remoteAtPush: int, accepted: bool }
  // What the last step saw (trace observations of the step itself).
  type Ev = { kind: str, force: bool, lease: int, accepted: bool, ok: bool }

  pure val NO_REQ: Req = { kind: "", force: false, lease: -1, snapAtRequest: -1 }
  pure val NO_EV: Ev = { kind: "", force: false, lease: -1, accepted: false, ok: false }
  pure val MAX_ID: int = 5
  pure val MAX_QUEUE: int = 2

  // disk
  var remote: int
  var tracking: int         // refs/remotes/origin/main, -1: none
  var local: int            // refs/heads/main
  var localHist: Set[int]   // commits reachable from `local` (non-forced pushes)
  var nextId: int
  var knownIds: Set[int]    // all commit ids issued so far (0..nextId-1)
  // core
  var snapRead: bool        // state.snapshot is Read
  var snapTracking: int     // the snapshot's tracking ref, -1: none
  var fresh: bool           // Freshness::Fresh
  var seen: Set[int]        // tracking values since the newest read was requested
  var queue: List[Req]
  var running: Req          // kind "": none
  var shellDone: bool       // the running op's git run has ended
  // history, for the invariants only
  var localByUser: int
  var pushes: List[PushRec]
  var ev: Ev

  // ------------------------------------------------------------ helpers

  // step.rs dispatch: start the head of the queue when nothing runs and the
  // snapshot is fresh.
  pure def startable(q: List[Req], r: Req, f: bool): bool =
    r.kind == "" and f and q.length() > 0

  // ---------------------------------------------------------------- init

  action init = {
    nondet t = Set(-1, 0).oneOf()
    nondet read = Set(true, false).oneOf()
    all {
      remote' = 0, tracking' = t, local' = 0, localHist' = Set(), nextId' = 1, knownIds' = Set(0),
      snapRead' = read, snapTracking' = if (read) t else -1,
      fresh' = read, seen' = Set(t),
      queue' = [], running' = NO_REQ, shellDone' = false,
      localByUser' = 0, pushes' = [], ev' = NO_EV,
    }
  }

  // ---------------------------------------------------------- environment

  // Someone else pushes a new commit on top of the remote.
  action remoteMoves = all {
    remote' = nextId, nextId' = nextId + 1, knownIds' = knownIds.union(Set(nextId)),
    tracking' = tracking, local' = local, localHist' = localHist,
    snapRead' = snapRead, snapTracking' = snapTracking, fresh' = fresh, seen' = seen,
    queue' = queue, running' = running, shellDone' = shellDone,
    localByUser' = localByUser, pushes' = pushes, ev' = NO_EV,
  }

  // Another process fetches: it updates the tracking ref and nothing else.
  action outsideFetch = all {
    tracking' = remote,
    seen' = if (fresh) Set(remote) else seen.union(Set(remote)),
    remote' = remote, local' = local, localHist' = localHist, nextId' = nextId, knownIds' = knownIds,
    snapRead' = snapRead, snapTracking' = snapTracking, fresh' = fresh,
    queue' = queue, running' = running, shellDone' = shellDone,
    localByUser' = localByUser, pushes' = pushes, ev' = NO_EV,
  }

  // The local branch moves to a new commit (a commit of ours or of another
  // process, a pull) or returns to an earlier commit (undo, reset, branch
  // switch). `merges`: a new commit also contains the tracking ref.
  action userCommit = {
    nondet merges = Set(true, false).oneOf()
    nondet target = knownIds.union(Set(nextId)).oneOf()
    val isNew = target == nextId
    all {
      local' = target,
      nextId' = if (isNew) nextId + 1 else nextId,
      knownIds' = if (isNew) knownIds.union(Set(nextId)) else knownIds,
      localHist' = if (isNew)
                     localHist.union(Set(local))
                              .union(if (merges and tracking != -1) Set(tracking) else Set())
                   else localHist,
      localByUser' = target,
      remote' = remote, tracking' = tracking,
      snapRead' = snapRead, snapTracking' = snapTracking, fresh' = fresh, seen' = seen,
      queue' = queue, running' = running, shellDone' = shellDone,
      pushes' = pushes, ev' = NO_EV,
    }
  }

  // ---------------------------------------------------------------- core

  // step.rs Event::FetchRequested: enqueue, then dispatch.
  action userRequestFetch = {
    val q = queue.append({ kind: "Fetch", force: false, lease: -1, snapAtRequest: snapTracking })
    val go = startable(q, running, fresh)
    all {
      queue' = if (go) q.tail() else q,
      running' = if (go) q.head() else running,
      shellDone' = if (go) false else shellDone,
      ev' = NO_EV.with("kind", "Fetch").with("accepted", true),
      remote' = remote, tracking' = tracking, local' = local, localHist' = localHist,
      nextId' = nextId, knownIds' = knownIds, snapRead' = snapRead, snapTracking' = snapTracking,
      fresh' = fresh, seen' = seen, localByUser' = localByUser, pushes' = pushes,
    }
  }

  // step.rs request_push + dispatch: refused up front when NotRead / NoBranch /
  // NoRemoteValue, or refused immediately in `dispatch` (RepoBusy while paused
  // in cherry-pick/revert/rebase). The lease is the snapshot's tracking ref as
  // it is now, never re-read at run time.
  action userRequestPush = {
    nondet force = Set(true, false).oneOf()
    nondet noUpstream = Set(true, false).oneOf()
    nondet dispatchRefused = Set(true, false).oneOf()
    val upfrontOk = snapRead and (not(force) or (snapTracking != -1 and not(noUpstream)))
    val accepted = upfrontOk and not(dispatchRefused)
    val lease = if (force) snapTracking else -1
    val q = if (accepted) queue.append({ kind: "Push", force: force, lease: lease, snapAtRequest: snapTracking }) else queue
    val go = startable(q, running, fresh)
    all {
      queue' = if (go) q.tail() else q,
      running' = if (go) q.head() else running,
      shellDone' = if (go) false else shellDone,
      pushes' = pushes,
      ev' = { kind: "Push", force: force, lease: if (upfrontOk) lease else -1,
              accepted: accepted, ok: false },
      remote' = remote, tracking' = tracking, local' = local, localHist' = localHist,
      nextId' = nextId, knownIds' = knownIds, snapRead' = snapRead, snapTracking' = snapTracking,
      fresh' = fresh, seen' = seen, localByUser' = localByUser,
    }
  }

  // step.rs Event::OpFinished for the running fetch or push: request_read
  // (the snapshot is no longer fresh, so dispatch starts nothing).
  // May also fire with `not(shellDone)` when cancelled or precondition-refused
  // before `run_child` spawned (`ev.ok == false`).
  action coreOpFinished = all {
    running.kind != "",
    running' = NO_REQ, shellDone' = false,
    fresh' = false, seen' = if (fresh) Set(tracking) else seen,
    ev' = NO_EV.with("kind", running.kind).with("ok", shellDone and ev.ok),
    queue' = queue,
    remote' = remote, tracking' = tracking, local' = local, localHist' = localHist,
    nextId' = nextId, knownIds' = knownIds, snapRead' = snapRead, snapTracking' = snapTracking,
    localByUser' = localByUser, pushes' = pushes,
  }

  // step.rs Event::StateRead -> apply_read, then dispatch. The read saw the
  // tracking ref at some moment since it was requested. `latest`: it is the
  // newest read requested (the snapshot becomes fresh); an older one only
  // replaces the snapshot.
  action coreStateRead = {
    nondet v = seen.oneOf()
    nondet latest = Set(true, false).oneOf()
    val f = (fresh or latest)
    val go = startable(queue, running, f)
    all {
      snapRead' = true, snapTracking' = v, fresh' = f,
      seen' = if (f) Set(tracking) else seen,
      queue' = if (go) queue.tail() else queue,
      running' = if (go) queue.head() else running,
      shellDone' = if (go) false else shellDone,
      ev' = NO_EV,
      remote' = remote, tracking' = tracking, local' = local, localHist' = localHist,
      nextId' = nextId, knownIds' = knownIds, localByUser' = localByUser, pushes' = pushes,
    }
  }

  // Any other core event: none of remote, tracking, snapTracking, local
  // changes. It may request a read (DiskChanged, RefreshRequested, another
  // op's OpFinished); dispatch then starts nothing.
  action coreOther = {
    nondet reads = Set(true, false).oneOf()
    all {
      fresh' = (fresh and not(reads)),
      seen' = if (fresh and reads) Set(tracking) else seen,
      remote' = remote, tracking' = tracking, local' = local, localHist' = localHist,
      nextId' = nextId, knownIds' = knownIds, snapRead' = snapRead, snapTracking' = snapTracking,
      queue' = queue, running' = running, shellDone' = shellDone,
      localByUser' = localByUser, pushes' = pushes, ev' = NO_EV,
    }
  }

  // ---------------------------------------------------------------- shell

  // `git fetch`: the tracking ref takes the remote's value; a fetch never
  // touches the local branch. It may fail (network): nothing changes.
  action shellFetchDone = {
    nondet ok = Set(true, false).oneOf()
    all {
      running.kind == "Fetch", not(shellDone),
      shellDone' = true,
      tracking' = if (ok) remote else tracking,
      seen' = if (not(ok)) seen else if (fresh) Set(remote) else seen.union(Set(remote)),
      ev' = NO_EV.with("kind", "Fetch").with("ok", ok),
      remote' = remote, local' = local, localHist' = localHist, nextId' = nextId, knownIds' = knownIds,
      snapRead' = snapRead, snapTracking' = snapTracking, fresh' = fresh,
      queue' = queue, running' = running, localByUser' = localByUser, pushes' = pushes,
    }
  }

  // `git push`, with `--force-with-lease=<ref>:<lease>` when forced. The
  // remote takes a forced push only when it still holds the lease, and a
  // plain one only when it is a fast-forward. When taken, the remote and the
  // tracking ref hold `local`. `net`: the network or the remote can fail.
  action shellPushDone = {
    nondet net = Set(true, false).oneOf()
    val r = running
    val taken = net and (if (r.force) remote == r.lease
                         else (remote == local or localHist.contains(remote)))
    all {
      r.kind == "Push", not(shellDone),
      shellDone' = true,
      remote' = if (taken) local else remote,
      tracking' = if (taken) local else tracking,
      seen' = if (not(taken)) seen else if (fresh) Set(local) else seen.union(Set(local)),
      pushes' = pushes.append({ force: r.force, lease: r.lease, snapAtRequest: r.snapAtRequest,
                                remoteAtPush: remote, accepted: taken }),
      ev' = { kind: "Push", force: r.force, lease: r.lease, accepted: taken, ok: taken },
      local' = local, localHist' = localHist, nextId' = nextId, knownIds' = knownIds,
      snapRead' = snapRead, snapTracking' = snapTracking, fresh' = fresh,
      queue' = queue, running' = running, localByUser' = localByUser,
    }
  }

  // Nothing to do: no request queued or running. Not a code step; it keeps
  // `quint verify` from reporting the end of the search as a deadlock.
  action quiescent = all {
    queue.length() == 0, running.kind == "",
    remote' = remote, tracking' = tracking, local' = local, localHist' = localHist,
    nextId' = nextId, knownIds' = knownIds, snapRead' = snapRead, snapTracking' = snapTracking,
    fresh' = fresh, seen' = seen, queue' = queue, running' = running,
    shellDone' = shellDone, localByUser' = localByUser, pushes' = pushes, ev' = ev,
  }

  // Search bounds live here only, never in the named actions above (trace
  // validation replays traces of any length through those).
  action step = any {
    all { nextId < MAX_ID, remoteMoves },
    outsideFetch,
    all { nextId < MAX_ID, userCommit },
    all { queue.length() < MAX_QUEUE, userRequestFetch },
    all { queue.length() < MAX_QUEUE, userRequestPush },
    shellFetchDone, shellPushDone, coreOpFinished, coreStateRead, coreOther,
    quiescent,
  }

  // ---------------------------------------------------------- invariants

  // Only the user's commits move the local branch; a fetch (ours or
  // another's) changes the tracking ref alone.
  val fetchNeverMovesALocalBranch = local == localByUser

  // Law 10. Every force push carried a lease, the lease is the snapshot's
  // tracking value when the user asked (recorded with the request, never
  // re-read at run time), and the remote took it only when it still held
  // exactly that value.
  val forcePushLeasesOnLastFetchedValue =
    pushes.indices().forall(i =>
      pushes[i].force implies (
        pushes[i].lease != -1 and
        pushes[i].lease == pushes[i].snapAtRequest and
        (pushes[i].accepted implies pushes[i].remoteAtPush == pushes[i].lease)))

  // Every queued or running forced push carries the snapshot value it was
  // asked with (no queued push without a lease).
  val queuedForcePushHasLease =
    queue.indices().forall(i => (queue[i].kind == "Push" and queue[i].force) implies queue[i].lease != -1)
    and ((running.kind == "Push" and running.force) implies running.lease != -1)

  val allInvariants = fetchNeverMovesALocalBranch and forcePushLeasesOnLastFetchedValue
    and queuedForcePushHasLease
}
