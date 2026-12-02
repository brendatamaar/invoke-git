# Laws for the commit-graph lane layout (PRD Law 14, F3).
#
# covers: crates/graph/src/layout.rs (Layout::place, Layout::push_page,
#           Layout::rows, Layout::edges_in, Layout::edges_out,
#           Layout::passing, Layout::lane_targets)
#   through ./REF.bend (check_layout, ref_case, pre_code) and the wire codec
#   ./WIRE.bend (tests/conformance.rs encoder).
# sync: unconfirmed
#
# PRD Law 14: "Graph rendering places every commit exactly once, and every
# edge points from child to parent." Stated here without reference to the
# checker: `law14(cs, rows)` holds when
# - there is exactly one row per commit, row i belonging to commit i (input
#   order), with the `truncated` flag of the commit and `merge` set exactly
#   when the commit has more than one effective parent;
# - for every effective parent p of commit i, the i-th row has one leaving
#   edge (in parent order) whose lane goes straight down: in every following
#   row it either passes (it is in `passing`, the dot is not on its column and
#   the commit is not p) or it arrives (it is in `edges_in`) at the row of p
#   itself. A lane that never arrives runs to the bottom of the layout: its
#   parent is not any later commit (under the caller contract, a parent
#   outside the pages).
import Base
import ./REF.bend as R
import ./WIRE.bend as W

# ================================================================ Law 14 statement

# The lane `(col, color)` is in the edge list `es`.
def on_lane(+col: Nat, +color: Nat, es: List<&2, R.Edge>) -> Bool:
  match es:
    case Nil{}:
      False{}
    case Con{R.Edge{c, k}, t}:
      Bool.or(Bool.and(Nat.is_eq(c, col), Nat.is_eq(k, color)), on_lane(col, color, t))

def reaches.pick(arrives: Bool, at_parent: Bool, passes_on: Bool) -> Bool:
  match arrives:
    case True{}:
      at_parent
    case False{}:
      passes_on

# The lane `(col, color)` leaving a row above `cs`/`rows` reaches the row of
# commit `p` going straight down, with no other dot on it; or it runs past
# the last row without meeting `p`.
def reaches(+col: Nat, +color: Nat, +p: Nat, cs: List<&2, R.Commit>, rows: List<&2, R.Row>) -> Bool:
  match cs rows:
    case Con{R.Commit{+id, _, _}, ct} Con{R.Row{+rc, _, _, _, _, +ins, _, +passing}, rt}:
      reaches.pick(
        on_lane(col, color, ins),
        Nat.is_eq(id, p),
        Bool.and(on_lane(col, color, passing),
          Bool.and(Bool.not(Nat.is_eq(rc, col)),
          Bool.and(Bool.not(Nat.is_eq(id, p)), reaches(col, color, p, ct, rt)))))
    case _ _:
      True{}

# Every effective parent has its leaving edge, in parent order, and the lane
# of that edge reaches it.
def outs_reach(ps: List<&2, Nat>, es: List<&2, R.Edge>, +cs: List<&2, R.Commit>, +rows: List<&2, R.Row>) -> Bool:
  match ps es:
    case Nil{} Nil{}:
      True{}
    case Con{+p, pt} Con{R.Edge{+c, +k}, et}:
      Bool.and(reaches(c, k, p, cs, rows), outs_reach(pt, et, cs, rows))
    case _ _:
      False{}

def flags_ok(c: R.Commit, r: R.Row) -> Bool:
  match c r:
    case R.Commit{_, ps, +tr} R.Row{_, _, merge, rtr, _, _, _, _}:
      Bool.and(R.bool_eq(rtr, tr), R.bool_eq(merge, R.is_merge(R.eff_of(tr, ps))))

# One row per commit, in input order, each satisfying the above.
def law14(cs: List<&2, R.Commit>, rows: List<&2, R.Row>) -> Bool:
  match cs rows:
    case Nil{} Nil{}:
      True{}
    case Con{+c, +ct} Con{+r, +rt}:
      Bool.and(flags_ok(c, r), Bool.and(outs_reach(R.eff(c), R.Row.outs(r), ct, rt), law14(ct, rt)))
    case _ _:
      False{}

# ================================================================ laws

# Law 14, soundness of the checker: a layout that `check_layout` accepts
# satisfies the statement above, for any input (no caller contract needed).
law check_layout_is_sound:
  for +cs: List<&2, R.Commit>
  for +rows: List<&2, R.Row>
  for +fin: List<&2, Maybe<&2, Nat>>
  for +h: {R.check_layout(R.Case{cs, rows, fin}) == 0n : Nat}
  {law14(cs, rows) == True{} : Bool}

# Law 14, witness: the reference placement (Layout::place on every commit) is
# accepted by the checker for every input that meets the caller contract, so
# the law can be met and the checker is not stricter than the layout rules.
law reference_is_accepted:
  for +cs: List<&2, R.Commit>
  for +h: {R.pre_code(cs) == 0n : Nat}
  {R.check_layout(R.ref_case(cs)) == 0n : Nat}

# Wire codec (translator safeguard 3): decoding an encoded frame gives it back.
law wire_round_trip:
  for +f: W.Frame
  {W.decode(W.encode(f)) == Some{f} : Maybe<&2, W.Frame>}
