# Reference for area E (F1): commit-graph lane layout.
#
# covers: crates/graph/src/layout.rs (Layout::place, Layout::push_page,
#           Layout::set_lane, Layout::free_column, Layout::fresh_color,
#           Layout::open_colors, Layout::lane_targets, Layout::apply)
# sync: unconfirmed
#
# Abstractions:
# - Commit ids, columns and colours are Nat (instead of generic I / u16 / u8);
#   the u16 column saturation at 65,535 (`to_column`, layout.rs:77) is noted in
#   FINDINGS.md and not modelled.
# - `Row` stores `ins` and `outs` directly instead of `(edges_start, in_count,
#   out_count)` indices into a flat arena; the slice semantics match `edges_in`
#   and `edges_out`.
# - `COLORS = 8n` (layout.rs:2). Colour rotation uses `next_color_step`.
import Base

# ---------------------------------------------------------------- types

# crates/graph/src/layout.rs Commit
type Commit is Data:
  Commit{id: Nat, parents: List<&2, Nat>, truncated: Bool}

# crates/graph/src/layout.rs Edge
type Edge is Data:
  Edge{col: Nat, color: Nat}

# crates/graph/src/layout.rs Lane
type Lane is Data:
  Lane{waits_for: Nat, color: Nat}

# crates/graph/src/layout.rs Row (with edges inline)
type Row is Data:
  Row{
    col: Nat,
    color: Nat,
    merge: Bool,
    truncated: Bool,
    ins: List<&2, Edge>,
    outs: List<&2, Edge>,
    width: Nat
  }

# Open-lane state of `Layout` (crates/graph/src/layout.rs Layout)
type State is Data:
  State{lanes: List<&2, Maybe<&2, Lane>>, next_color: Nat}

# Result of one `Layout::place` call: next state and emitted row.
type StepOut is Data:
  StepOut{state: State, row: Row}

# ---------------------------------------------------------------- small helpers

def Commit.id(c: Commit) -> Nat:
  match c:
    case Commit{id, _, _}:
      id

def Commit.parents(c: Commit) -> List<&2, Nat>:
  match c:
    case Commit{_, ps, _}:
      ps

def Commit.truncated(c: Commit) -> Bool:
  match c:
    case Commit{_, _, tr}:
      tr

def Row.col(r: Row) -> Nat:
  match r:
    case Row{col, _, _, _, _, _, _}:
      col

def Row.merge(r: Row) -> Bool:
  match r:
    case Row{_, _, m, _, _, _, _}:
      m

def Row.ins(r: Row) -> List<&2, Edge>:
  match r:
    case Row{_, _, _, _, ins, _, _}:
      ins

def Row.outs(r: Row) -> List<&2, Edge>:
  match r:
    case Row{_, _, _, _, _, outs, _}:
      outs

def State.lanes(s: State) -> List<&2, Maybe<&2, Lane>>:
  match s:
    case State{ls, _}:
      ls

def StepOut.state(o: StepOut) -> State:
  match o:
    case StepOut{s, _}:
      s

def StepOut.row(o: StepOut) -> Row:
  match o:
    case StepOut{_, r}:
      r

# Effective parents of a commit (`layout.rs:141-145`).
def eff_parents(c: Commit) -> List<&2, Nat>:
  match c:
    case Commit{_, ps, tr}:
      match tr:
        case True{}:
          []
        case False{}:
          ps

# crates/graph/src/layout.rs Layout::fresh_color (COLORS = 8)
def next_color_step.pick(lt: Bool, n: Nat) -> Nat:
  match lt:
    case True{}:
      n
    case False{}:
      0n

def next_color_step(+c: Nat) -> Nat:
  next_color_step.pick(Nat.is_lt(1n+c, 8n), 1n+c)

# Wait-for lookup at column `k` (None if free or past the end).
def lane_at(ls: List<&2, Maybe<&2, Lane>>, k: Nat) -> Maybe<&2, Lane>:
  match ls k:
    case Nil{} _:
      None{}
    case Con{h, _} 0n:
      h
    case Con{_, t} 1n+p:
      lane_at(t, p)

# Whether any lane in `ls` waits for `target`.
def waits_for_any(ls: List<&2, Maybe<&2, Lane>>, +target: Nat) -> Bool:
  match ls:
    case Nil{}:
      False{}
    case Con{h, t}:
      match h:
        case None{}:
          waits_for_any(t, target)
        case Some{Lane{w, _}}:
          Bool.or(Nat.is_eq(w, target), waits_for_any(t, target))

# Whether `target` appears in a `Nat` list.
def nat_in(xs: List<&2, Nat>, +target: Nat) -> Bool:
  match xs:
    case Nil{}:
      False{}
    case Con{h, t}:
      Bool.or(Nat.is_eq(h, target), nat_in(t, target))

# Whether every element of `ps` is waited for by at least one lane in `ls`.
def all_waited(ps: List<&2, Nat>, +ls: List<&2, Maybe<&2, Lane>>) -> Bool:
  match ps:
    case Nil{}:
      True{}
    case Con{p, pt}:
      Bool.and(waits_for_any(ls, p), all_waited(pt, ls))

# Whether `xs` ends with `None{}` (False when empty or ending with `Some`).
def ends_with_none.go(-A: Data, t: List<&2, Maybe<&2, A>>, h: Maybe<&2, A>) -> Bool:
  match t:
    case Nil{}:
      match h:
        case None{}:
          True{}
        case Some{_}:
          False{}
    case Con{h2, t2}:
      ends_with_none.go(A, t2, h2)

def ends_with_none(-A: Data, xs: List<&2, Maybe<&2, A>>) -> Bool:
  match xs:
    case Nil{}:
      False{}
    case Con{h, t}:
      ends_with_none.go(A, t, h)

# crates/graph/src/layout.rs Layout::open_colors
def open_colors(ls: List<&2, Maybe<&2, Lane>>) -> List<&2, Maybe<&2, Nat>>:
  match ls:
    case Nil{}:
      []
    case Con{h, t}:
      match h:
        case None{}:
          None{} <> open_colors(t)
        case Some{Lane{_, c}}:
          Some{c} <> open_colors(t)

# crates/graph/src/layout.rs Layout::lane_targets
def lane_targets(ls: List<&2, Maybe<&2, Lane>>) -> List<&2, Maybe<&2, Nat>>:
  match ls:
    case Nil{}:
      []
    case Con{h, t}:
      match h:
        case None{}:
          None{} <> lane_targets(t)
        case Some{Lane{w, _}}:
          Some{w} <> lane_targets(t)

# crates/graph/src/layout.rs Layout::free_column (leftmost None, or len)
def free_column.go(ls: List<&2, Maybe<&2, Lane>>, +col: Nat) -> Nat:
  match ls:
    case Nil{}:
      col
    case Con{h, t}:
      match h:
        case None{}:
          col
        case Some{_}:
          free_column.go(t, 1n+col)

def free_column(ls: List<&2, Maybe<&2, Lane>>) -> Nat:
  free_column.go(ls, 0n)

# crates/graph/src/layout.rs Layout::set_lane (resizes with None if needed)
def set_lane(ls: List<&2, Maybe<&2, Lane>>, col: Nat, +w: Nat, +c: Nat) -> List<&2, Maybe<&2, Lane>>:
  match ls col:
    case Nil{} 0n:
      [Some{Lane{w, c}}]
    case Nil{} 1n+p:
      None{} <> set_lane([], p, w, c)
    case Con{_, t} 0n:
      Some{Lane{w, c}} <> t
    case Con{h, t} 1n+p:
      h <> set_lane(t, p, w, c)

# Same helper on colour-only lanes (used by `apply_row`, layout.rs:288-294).
def set_color(ls: List<&2, Maybe<&2, Nat>>, col: Nat, +c: Nat) -> List<&2, Maybe<&2, Nat>>:
  match ls col:
    case Nil{} 0n:
      [Some{c}]
    case Nil{} 1n+p:
      None{} <> set_color([], p, c)
    case Con{_, t} 0n:
      Some{c} <> t
    case Con{h, t} 1n+p:
      h <> set_color(t, p, c)

# Clear a single column in colour-only lanes (layout.rs:285-287).
def clear_color(ls: List<&2, Maybe<&2, Nat>>, col: Nat) -> List<&2, Maybe<&2, Nat>>:
  match ls col:
    case Nil{} _:
      []
    case Con{_, t} 0n:
      None{} <> t
    case Con{h, t} 1n+p:
      h <> clear_color(t, p)

# Step 5: trim trailing `None`s (`layout.rs:177-179` and `:295-297`).
def trim_right.put(-A: Data, rt: List<&2, Maybe<&2, A>>, h: Maybe<&2, A>) -> List<&2, Maybe<&2, A>>:
  match rt:
    case Nil{}:
      match h:
        case None{}:
          []
        case Some{x}:
          [Some{x}]
    case Con{rh, rtt}:
      h <> (rh <> rtt)

def trim_right(-A: Data, ls: List<&2, Maybe<&2, A>>) -> List<&2, Maybe<&2, A>>:
  match ls:
    case Nil{}:
      []
    case Con{h, t}:
      trim_right.put(A, trim_right(A, t), h)

# ---------------------------------------------------------------- Layout::place

# Step 1: collect all lanes waiting for `id` (`layout.rs:112-121`).
def find_arriving.pick(hit: Bool, col: Nat, color: Nat, rest: List<&2, Edge>) -> List<&2, Edge>:
  match hit:
    case True{}:
      Edge{col, color} <> rest
    case False{}:
      rest

def find_arriving.go(ls: List<&2, Maybe<&2, Lane>>, +id: Nat, +col: Nat) -> List<&2, Edge>:
  match ls:
    case Nil{}:
      []
    case Con{h, t}:
      match h:
        case None{}:
          find_arriving.go(t, id, 1n+col)
        case Some{Lane{w, c}}:
          find_arriving.pick(Nat.is_eq(w, id), col, c, find_arriving.go(t, id, 1n+col))

def find_arriving(ls: List<&2, Maybe<&2, Lane>>, +id: Nat) -> List<&2, Edge>:
  find_arriving.go(ls, id, 0n)

# Step 2: clear every lane waiting for `id` (`layout.rs:129-136`).
def clear_arriving.pick(hit: Bool, l: Lane) -> Maybe<&2, Lane>:
  match hit:
    case True{}:
      None{}
    case False{}:
      Some{l}

def clear_arriving(ls: List<&2, Maybe<&2, Lane>>, +id: Nat) -> List<&2, Maybe<&2, Lane>>:
  match ls:
    case Nil{}:
      []
    case Con{h, t}:
      match h:
        case None{}:
          None{} <> clear_arriving(t, id)
        case Some{Lane{+w, c}}:
          clear_arriving.pick(Nat.is_eq(w, id), Lane{w, c}) <> clear_arriving(t, id)

# Step 2 width helper: max(width, max(e.col + 1 for e in ins)).
def max_edge_width(ins: List<&2, Edge>, acc: Nat) -> Nat:
  match ins:
    case Nil{}:
      acc
    case Con{Edge{col, _}, t}:
      max_edge_width(t, Nat.max(acc, 1n+col))

# Step 4 lookup: leftmost lane already waiting for `parent` (`layout.rs:156-160`).
def find_waiting.pick(hit: Bool, col: Nat, color: Nat, rest: Maybe<&2, Edge>) -> Maybe<&2, Edge>:
  match hit:
    case True{}:
      Some{Edge{col, color}}
    case False{}:
      rest

def find_waiting.go(ls: List<&2, Maybe<&2, Lane>>, +parent: Nat, +col: Nat) -> Maybe<&2, Edge>:
  match ls:
    case Nil{}:
      None{}
    case Con{h, t}:
      match h:
        case None{}:
          find_waiting.go(t, parent, 1n+col)
        case Some{Lane{w, c}}:
          find_waiting.pick(Nat.is_eq(w, parent), col, c, find_waiting.go(t, parent, 1n+col))

def find_waiting(ls: List<&2, Maybe<&2, Lane>>, +parent: Nat) -> Maybe<&2, Edge>:
  find_waiting.go(ls, parent, 0n)

# Step 4 single-parent update (`layout.rs:155-174`).
type OneParent is Data:
  OneParent{lanes: List<&2, Maybe<&2, Lane>>, next_color: Nat, edge: Edge}

def OneParent.lanes(o: OneParent) -> List<&2, Maybe<&2, Lane>>:
  match o:
    case OneParent{ls, _, _}:
      ls

def OneParent.nc(o: OneParent) -> Nat:
  match o:
    case OneParent{_, nc, _}:
      nc

def OneParent.edge(o: OneParent) -> Edge:
  match o:
    case OneParent{_, _, e}:
      e

def place_one.pick(
  found: Maybe<&2, Edge>,
  +p: Nat,
  +ls: List<&2, Maybe<&2, Lane>>,
  +nc: Nat
) -> OneParent:
  match found:
    case Some{Edge{+tc, +tcol}}:
      OneParent{ls, nc, Edge{tc, tcol}}
    case None{}:
      +target = free_column(ls)
      OneParent{set_lane(ls, target, p, nc), next_color_step(nc), Edge{target, nc}}

def place_one(+p: Nat, +ls: List<&2, Maybe<&2, Lane>>, +nc: Nat) -> OneParent:
  place_one.pick(find_waiting(ls, p), p, ls, nc)

# Step 4 loop result: updated lanes, next_color, and leaving edges for tail parents.
type TailRes is Data:
  TailRes{lanes: List<&2, Maybe<&2, Lane>>, next_color: Nat, outs: List<&2, Edge>}

def TailRes.lanes(r: TailRes) -> List<&2, Maybe<&2, Lane>>:
  match r:
    case TailRes{ls, _, _}:
      ls

def TailRes.nc(r: TailRes) -> Nat:
  match r:
    case TailRes{_, nc, _}:
      nc

def TailRes.outs(r: TailRes) -> List<&2, Edge>:
  match r:
    case TailRes{_, _, es}:
      es

def place_other(
  ps: List<&2, Nat>,
  +ls: List<&2, Maybe<&2, Lane>>,
  +nc: Nat
) -> TailRes:
  match ps:
    case Nil{}:
      TailRes{ls, nc, []}
    case Con{+p, pt}:
      +step = place_one(p, ls, nc)
      +rest = place_other(pt, OneParent.lanes(step), OneParent.nc(step))
      TailRes{TailRes.lanes(rest), TailRes.nc(rest), OneParent.edge(step) <> TailRes.outs(rest)}

# Steps 3-6 after choosing `(column, color)` and clearing arriving lanes.
def place_parents(
  +col: Nat,
  +color: Nat,
  +tr: Bool,
  +ins: List<&2, Edge>,
  ps: List<&2, Nat>,
  +ls_cleared: List<&2, Maybe<&2, Lane>>,
  +nc: Nat
) -> StepOut:
  match ps:
    case Nil{}:
      +ls_trim = trim_right(Lane, ls_cleared)
      +w = Nat.max(max_edge_width(ins, 1n+col), List.length(&2, Maybe<&2, Lane>, ls_trim))
      StepOut{State{ls_trim, nc}, Row{col, color, False{}, tr, ins, [], w}}
    case Con{+first, +rest}:
      +ls3 = set_lane(ls_cleared, col, first, color)
      +is_merge = Bool.not(List.is_empty(&2, Nat, rest))
      +tail = place_other(rest, ls3, nc)
      +ls_trim = trim_right(Lane, TailRes.lanes(tail))
      +w = Nat.max(max_edge_width(ins, 1n+col), List.length(&2, Maybe<&2, Lane>, ls_trim))
      StepOut{State{ls_trim, TailRes.nc(tail)}, Row{col, color, is_merge, tr, ins, Edge{col, color} <> TailRes.outs(tail), w}}

def place_with_arriving(
  +arr: List<&2, Edge>,
  +ls: List<&2, Maybe<&2, Lane>>,
  +nc: Nat,
  +c: Commit
) -> StepOut:
  match arr:
    case Nil{}:
      +col = free_column(ls)
      +color = nc
      +nc1 = next_color_step(nc)
      +ls_cleared = clear_arriving(ls, Commit.id(c))
      place_parents(col, color, Commit.truncated(c), [], eff_parents(c), ls_cleared, nc1)
    case Con{Edge{+col, +color}, rest}:
      +ins = {Edge{col, color} <> rest : List<&2, Edge>}
      +ls_cleared = clear_arriving(ls, Commit.id(c))
      place_parents(col, color, Commit.truncated(c), ins, eff_parents(c), ls_cleared, nc)

# crates/graph/src/layout.rs Layout::place
def place(st: State, +c: Commit) -> StepOut:
  match st:
    case State{+ls, +nc}:
      place_with_arriving(find_arriving(ls, Commit.id(c)), ls, nc, c)

# ---------------------------------------------------------------- Layout::apply & push_page

def apply_ins(ins: List<&2, Edge>, cs: List<&2, Maybe<&2, Nat>>) -> List<&2, Maybe<&2, Nat>>:
  match ins:
    case Nil{}:
      cs
    case Con{Edge{col, _}, t}:
      apply_ins(t, clear_color(cs, col))

def apply_outs(outs: List<&2, Edge>, cs: List<&2, Maybe<&2, Nat>>) -> List<&2, Maybe<&2, Nat>>:
  match outs:
    case Nil{}:
      cs
    case Con{Edge{col, color}, t}:
      apply_outs(t, set_color(cs, col, color))

# crates/graph/src/layout.rs Layout::apply
def apply_row(cs: List<&2, Maybe<&2, Nat>>, r: Row) -> List<&2, Maybe<&2, Nat>>:
  match r:
    case Row{_, _, _, _, ins, outs, _}:
      trim_right(Nat, apply_outs(outs, apply_ins(ins, cs)))

# crates/graph/src/layout.rs Layout::push_page
def push_page(cs: List<&2, Commit>, st: State) -> State:
  match cs:
    case Nil{}:
      st
    case Con{c, ct}:
      push_page(ct, StepOut.state(place(st, c)))

# ---------------------------------------------------------------- edge / list predicates

def edge_col_in(es: List<&2, Edge>, +col: Nat) -> Bool:
  match es:
    case Nil{}:
      False{}
    case Con{Edge{c, _}, t}:
      Bool.or(Nat.is_eq(c, col), edge_col_in(t, col))

def has_dup_edge_col(es: List<&2, Edge>) -> Bool:
  match es:
    case Nil{}:
      False{}
    case Con{Edge{c, _}, +t}:
      Bool.or(edge_col_in(t, c), has_dup_edge_col(t))

# Full multi-step trace check for unconditional Law 14:
# tracks placed ids; fails if any commit is placed twice, or if any lane waits
# for an already-placed commit after placing a commit.
def any_waits_for_placed(placed: List<&2, Nat>, +ls: List<&2, Maybe<&2, Lane>>) -> Bool:
  match placed:
    case Nil{}:
      False{}
    case Con{id, t}:
      Bool.or(waits_for_any(ls, id), any_waits_for_placed(t, ls))

def walk_valid.go(cs: List<&2, Commit>, st: State, +placed: List<&2, Nat>) -> Bool:
  match cs:
    case Nil{}:
      True{}
    case Con{+c, ct}:
      +cid = Commit.id(c)
      +seen_before = nat_in(placed, cid)
      +placed2 = {cid <> placed : List<&2, Nat>}
      +st2 = StepOut.state(place(st, c))
      +dangling = any_waits_for_placed(placed2, State.lanes(st2))
      Bool.and(Bool.not(seen_before), Bool.and(Bool.not(dangling), walk_valid.go(ct, st2, placed2)))

def walk_valid(cs: List<&2, Commit>) -> Bool:
  walk_valid.go(cs, State{[], 0n}, [])
