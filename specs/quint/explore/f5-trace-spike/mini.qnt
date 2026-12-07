// F5 Bagian 1 spike model. Not a CI model and not tied to Rust code:
// covers: none (spike)
// sync: n/a
//
// A guarded write is dispatched in two separate steps, `check` (precondition)
// then `run` (git). The run can collide with an outside writer
// (nondeterministic). A collided write is retried at most once (MaxRetry),
// after that it gives up. Uses the Quint idioms of the real models: sum types
// with payloads, records, List, Set, match and foldl.
module mini {
  pure val MaxRetry = 1

  type Outcome = Succeeded | GaveUp
  type Phase = Idle | Queued(int) | Checked(int) | Collided(int) | Done(Outcome)
  type Run = { attempt: int, collided: bool }

  var phase: Phase
  var runs: List[Run] // one entry per `exec` step (ghost)

  action init = all { phase' = Idle, runs' = [] }

  action request = all { phase == Idle, phase' = Queued(0), runs' = runs }

  // Step 1 of 2: precondition check.
  action check = match phase {
    | Queued(a) => all { phase' = Checked(a), runs' = runs }
    | _ => all { false, phase' = phase, runs' = runs }
  }

  // Step 2 of 2: the git run; an outside writer may collide (nondeterministic).
  action exec = match phase {
    | Checked(a) => {
        nondet collided = Set(true, false).oneOf()
        all {
          phase' = if (collided) Collided(a) else Done(Succeeded),
          runs' = runs.append({ attempt: a, collided: collided }),
        }
      }
    | _ => all { false, phase' = phase, runs' = runs }
  }

  action retry = match phase {
    | Collided(a) => all { a < MaxRetry, phase' = Queued(a + 1), runs' = runs }
    | _ => all { false, phase' = phase, runs' = runs }
  }

  action giveUp = match phase {
    | Collided(a) => all { a >= MaxRetry, phase' = Done(GaveUp), runs' = runs }
    | _ => all { false, phase' = phase, runs' = runs }
  }

  // Runs end; say so, so deadlock reports stay meaningful.
  action stutter = match phase {
    | Done(_) => all { phase' = phase, runs' = runs }
    | _ => all { false, phase' = phase, runs' = runs }
  }

  action step = any { request, check, exec, retry, giveUp, stutter }

  // ---- invariants --------------------------------------------------------
  val retries = runs.foldl(0, (s, r) => if (r.attempt > 0) s + 1 else s)
  val atMostOneRetry = retries <= MaxRetry
  val runsBounded = runs.length() <= MaxRetry + 1
  val allInvariants = atMostOneRetry and runsBounded
}
