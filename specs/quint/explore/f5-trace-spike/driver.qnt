// Native-Quint trace driver for the comparison in REPORT.md (not the
// recommended mechanism). A trace is instantiated as the constant T by a
// generated module (see run-quint-native.sh). Quint cannot read x' outside an
// assignment, so line j's observation is checked at the start of the step
// that consumes line j + 1, and for the last line in `accepted`.
module driver {
  import mini.* from "./mini"

  type Line = { label: str, phase: str } // phase "" = not observed
  const T: List[Line]

  var i: int

  pure def tagOf(p: Phase): str = match p {
    | Idle => "Idle"
    | Queued(_) => "Queued"
    | Checked(_) => "Checked"
    | Collided(_) => "Collided"
    | Done(_) => "Done"
  }

  def obsOk(j: int): bool = T[j].phase == "" or tagOf(phase) == T[j].phase

  // One trace label = exactly one model action. Unknown labels match nothing.
  action act(a: str): bool =
    if (a == "request") request
    else if (a == "check") check
    else if (a == "exec") exec
    else if (a == "retry") retry
    else if (a == "giveUp") giveUp
    else all { false, phase' = phase, runs' = runs }

  action tInit = all { T[0].label == "init", init, i' = 0 }

  action tStep = all {
    obsOk(i),
    i + 1 < T.length(),
    act(T[i + 1].label),
    i' = i + 1,
  }

  val accepted = i == T.length() - 1 and obsOk(i)
  val notAccepted = not(accepted)
}
