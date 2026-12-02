# Reference and checker for PRD Law 14 (commit-graph lane layout, F3).
#
# covers: crates/graph/src/layout.rs (Commit, Edge, Row, Layout::place,
#           Layout::push_page, Layout::set_lane, Layout::free_column,
#           Layout::fresh_color, Layout::edges_in, Layout::edges_out,
#           Layout::passing, Layout::lane_targets)
# sync: unconfirmed
#
# Two parts:
# - `ref_case`: a reference multi-step lane placement (`Layout::place` applied
#   to every commit, as `Layout::push_page` does). It is the *witness* that the
#   checker can be satisfied (PROOF.bend `reference_is_accepted`); the
#   conformance test never compares Rust's columns or colours against it.
# - `check_layout`: one top-down O(N*W) pass over a Rust layout. It keeps the
#   active lanes `(column, target, colour)` and requires, row by row, that
#   `edges_in` is EXACTLY the lanes waiting for this commit, `passing` is
#   EXACTLY the other lanes, the dot does not sit on a passing lane, the
#   `merge`/`truncated` flags match, and `edges_out` opens or joins one lane
#   per effective parent. At the end the open lanes must equal Rust's
#   `lane_targets()` and wait only for parents outside the pages. PROOF.bend
#   proves it sound against the separate statement in LAWS.bend.
# - `pre_code`: the caller contract of `Layout` (FINDINGS E6-E8): unique ids,
#   no self-parent, no duplicate parent, topological order (children first).
#
# Abstractions (as in specs/bend/explore/e-data/graph.bend):
# - Ids, columns and colours are Nat (Rust: interned u32 / u16 / u8); the u16
#   column saturation (`to_column`) is not modelled.
# - A row stores its edges inline instead of indices into the edge arena; the
#   lists are what `Layout::edges_in`, `edges_out` and `passing` return.
# - Lane lists are column-indexed `List<Maybe<Lane>>`, so a column holds at
#   most one lane by construction (Rust: `Vec<Option<Lane>>`).
import Base

# ================================================================ types

# layout.rs Commit
type Commit is Data:
  Commit{id: Nat, parents: List<&2, Nat>, truncated: Bool}

# layout.rs Edge (`column`, `color`)
type Edge is Data:
  Edge{col: Nat, color: Nat}

# layout.rs Row plus its public edge lists: `edges_in`, `edges_out`, and
# `passing(index)` as `(column, colour)` edges.
type Row is Data:
  Row{
    col: Nat,
    color: Nat,
    merge: Bool,
    truncated: Bool,
    width: Nat,
    ins: List<&2, Edge>,
    outs: List<&2, Edge>,
    passing: List<&2, Edge>
  }

# layout.rs Lane (`waits_for`, `color`)
type Lane is Data:
  Lane{target: Nat, color: Nat}

# One conformance case: the commits laid out (all pages, in order), every row
# of `Layout::rows()`, and `Layout::lane_targets()` after the last page.
type Case is Data:
  Case{commits: List<&2, Commit>, rows: List<&2, Row>, lanes: List<&2, Maybe<&2, Nat>>}

# ================================================================ accessors

def Commit.id(c: Commit) -> Nat:
  match c:
    case Commit{id, _, _}:
      id

def Row.outs(r: Row) -> List<&2, Edge>:
  match r:
    case Row{_, _, _, _, _, _, outs, _}:
      outs

def Case.commits(k: Case) -> List<&2, Commit>:
  match k:
    case Case{cs, _, _}:
      cs

# ================================================================ small helpers

def bool_eq(a: Bool, b: Bool) -> Bool:
  match a b:
    case True{} True{}:
      True{}
    case False{} False{}:
      True{}
    case _ _:
      False{}

def pick(-A: Data, b: Bool, x: A, y: A) -> A:
  match b:
    case True{}:
      x
    case False{}:
      y

# Effective parents (`layout.rs` place, step 3): a truncated commit has none.
def eff_of(tr: Bool, ps: List<&2, Nat>) -> List<&2, Nat>:
  match tr:
    case True{}:
      []
    case False{}:
      ps

def eff(c: Commit) -> List<&2, Nat>:
  match c:
    case Commit{_, ps, tr}:
      eff_of(tr, ps)

# `merge: parents.len() > 1` over the effective parents.
def is_merge(ps: List<&2, Nat>) -> Bool:
  match ps:
    case Con{_, Con{_, _}}:
      True{}
    case _:
      False{}

def nat_in(xs: List<&2, Nat>, +t: Nat) -> Bool:
  match xs:
    case Nil{}:
      False{}
    case Con{h, tl}:
      Bool.or(Nat.is_eq(h, t), nat_in(tl, t))

def edge_eq(a: Edge, b: Edge) -> Bool:
  match a b:
    case Edge{c1, k1} Edge{c2, k2}:
      Bool.and(Nat.is_eq(c1, c2), Nat.is_eq(k1, k2))

def edges_eq(xs: List<&2, Edge>, ys: List<&2, Edge>) -> Bool:
  match xs ys:
    case Nil{} Nil{}:
      True{}
    case Con{x, xt} Con{y, yt}:
      Bool.and(edge_eq(x, y), edges_eq(xt, yt))
    case _ _:
      False{}

def mnat_eq(a: Maybe<&2, Nat>, b: Maybe<&2, Nat>) -> Bool:
  match a b:
    case None{} None{}:
      True{}
    case Some{x} Some{y}:
      Nat.is_eq(x, y)
    case _ _:
      False{}

def mnats_eq(xs: List<&2, Maybe<&2, Nat>>, ys: List<&2, Maybe<&2, Nat>>) -> Bool:
  match xs ys:
    case Nil{} Nil{}:
      True{}
    case Con{x, xt} Con{y, yt}:
      Bool.and(mnat_eq(x, y), mnats_eq(xt, yt))
    case _ _:
      False{}

# Edges one column to the right.
def shift(es: List<&2, Edge>) -> List<&2, Edge>:
  match es:
    case Nil{}:
      []
    case Con{Edge{c, k}, t}:
      Edge{1n+c, k} <> shift(t)

def shift_m(m: Maybe<&2, Edge>) -> Maybe<&2, Edge>:
  match m:
    case None{}:
      None{}
    case Some{Edge{c, k}}:
      Some{Edge{1n+c, k}}

# ================================================================ lanes

# Lane at column `k` (None if free or past the end).
def lane_at(ls: List<&2, Maybe<&2, Lane>>, k: Nat) -> Maybe<&2, Lane>:
  match ls k:
    case Nil{} _:
      None{}
    case Con{h, _} 0n:
      h
    case Con{_, t} 1n+p:
      lane_at(t, p)

# layout.rs place step 1 (`arriving`): the lanes waiting for `id`, as
# `(column, colour)` edges, left to right. These become `edges_in`.
def arrived(ls: List<&2, Maybe<&2, Lane>>, +id: Nat) -> List<&2, Edge>:
  match ls:
    case Nil{}:
      []
    case Con{None{}, t}:
      shift(arrived(t, id))
    case Con{Some{Lane{w, c}}, t}:
      +rest = shift(arrived(t, id))
      pick(List<&2, Edge>, Nat.is_eq(w, id), Edge{0n, c} <> rest, rest)

# layout.rs `passing`: the open lanes at the top of the row that do not
# arrive at its dot, as `(column, colour)`, left to right.
def remain(ls: List<&2, Maybe<&2, Lane>>, +id: Nat) -> List<&2, Edge>:
  match ls:
    case Nil{}:
      []
    case Con{None{}, t}:
      shift(remain(t, id))
    case Con{Some{Lane{w, c}}, t}:
      +rest = shift(remain(t, id))
      pick(List<&2, Edge>, Nat.is_eq(w, id), rest, Edge{0n, c} <> rest)

# layout.rs place step 2: free every lane waiting for `id`.
def clear(ls: List<&2, Maybe<&2, Lane>>, +id: Nat) -> List<&2, Maybe<&2, Lane>>:
  match ls:
    case Nil{}:
      []
    case Con{None{}, t}:
      None{} <> clear(t, id)
    case Con{Some{Lane{+w, +c}}, t}:
      pick(Maybe<&2, Lane>, Nat.is_eq(w, id), None{}, Some{Lane{w, c}}) <> clear(t, id)

# layout.rs Layout::set_lane (grows the list with free lanes if needed).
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

# layout.rs Layout::free_column: leftmost free lane, or one past the end.
def free_column(ls: List<&2, Maybe<&2, Lane>>) -> Nat:
  match ls:
    case Nil{}:
      0n
    case Con{None{}, _}:
      0n
    case Con{Some{_}, t}:
      1n+free_column(t)

# layout.rs Layout::fresh_color (COLORS = 8).
def next_color(+c: Nat) -> Nat:
  pick(Nat, Nat.is_lt(1n+c, 8n), 1n+c, 0n)

# layout.rs place step 5: drop free lanes at the right end.
def trim.put(rt: List<&2, Maybe<&2, Lane>>, h: Maybe<&2, Lane>) -> List<&2, Maybe<&2, Lane>>:
  match rt:
    case Nil{}:
      match h:
        case None{}:
          []
        case Some{x}:
          [Some{x}]
    case Con{rh, rtt}:
      h <> (rh <> rtt)

def trim(ls: List<&2, Maybe<&2, Lane>>) -> List<&2, Maybe<&2, Lane>>:
  match ls:
    case Nil{}:
      []
    case Con{h, t}:
      trim.put(trim(t), h)

# layout.rs Layout::lane_targets
def targets(ls: List<&2, Maybe<&2, Lane>>) -> List<&2, Maybe<&2, Nat>>:
  match ls:
    case Nil{}:
      []
    case Con{None{}, t}:
      None{} <> targets(t)
    case Con{Some{Lane{w, _}}, t}:
      Some{w} <> targets(t)

# No open lane waits for an id in `seen`.
def none_in(ls: List<&2, Maybe<&2, Lane>>, +seen: List<&2, Nat>) -> Bool:
  match ls:
    case Nil{}:
      True{}
    case Con{None{}, t}:
      none_in(t, seen)
    case Con{Some{Lane{w, _}}, t}:
      Bool.and(Bool.not(nat_in(seen, w)), none_in(t, seen))

# ================================================================ reference placement

# layout.rs place step 4 lookup: leftmost lane already waiting for `p`.
def find_waiting(ls: List<&2, Maybe<&2, Lane>>, +p: Nat) -> Maybe<&2, Edge>:
  match ls:
    case Nil{}:
      None{}
    case Con{None{}, t}:
      shift_m(find_waiting(t, p))
    case Con{Some{Lane{w, c}}, t}:
      +rest = shift_m(find_waiting(t, p))
      pick(Maybe<&2, Edge>, Nat.is_eq(w, p), Some{Edge{0n, c}}, rest)

type One is Data:
  One{lanes: List<&2, Maybe<&2, Lane>>, nc: Nat, edge: Edge}

def One.lanes(o: One) -> List<&2, Maybe<&2, Lane>>:
  match o:
    case One{ls, _, _}:
      ls

def One.nc(o: One) -> Nat:
  match o:
    case One{_, nc, _}:
      nc

def One.edge(o: One) -> Edge:
  match o:
    case One{_, _, e}:
      e

# layout.rs place step 4, one further parent: join a waiting lane or open one.
def one(found: Maybe<&2, Edge>, +p: Nat, +ls: List<&2, Maybe<&2, Lane>>, +nc: Nat) -> One:
  match found:
    case Some{Edge{k, c}}:
      One{ls, nc, Edge{k, c}}
    case None{}:
      +k = free_column(ls)
      One{set_lane(ls, k, p, nc), next_color(nc), Edge{k, nc}}

type PP is Data:
  PP{outs: List<&2, Edge>, lanes: List<&2, Maybe<&2, Lane>>, nc: Nat}

def PP.outs(r: PP) -> List<&2, Edge>:
  match r:
    case PP{es, _, _}:
      es

def PP.lanes(r: PP) -> List<&2, Maybe<&2, Lane>>:
  match r:
    case PP{_, ls, _}:
      ls

def PP.nc(r: PP) -> Nat:
  match r:
    case PP{_, _, nc}:
      nc

def others(ps: List<&2, Nat>, +ls: List<&2, Maybe<&2, Lane>>, +nc: Nat) -> PP:
  match ps:
    case Nil{}:
      PP{[], ls, nc}
    case Con{+p, pt}:
      +o = one(find_waiting(ls, p), p, ls, nc)
      +r = others(pt, One.lanes(o), One.nc(o))
      PP{One.edge(o) <> PP.outs(r), PP.lanes(r), PP.nc(r)}

# layout.rs place steps 3-4: the first parent continues at the dot's column.
def parents(ps: List<&2, Nat>, +col: Nat, +color: Nat, +ls: List<&2, Maybe<&2, Lane>>, +nc: Nat) -> PP:
  match ps:
    case Nil{}:
      PP{[], ls, nc}
    case Con{+first, rest}:
      +r = others(rest, set_lane(ls, col, first, color), nc)
      PP{Edge{col, color} <> PP.outs(r), PP.lanes(r), PP.nc(r)}

def max_edge_width(ins: List<&2, Edge>, acc: Nat) -> Nat:
  match ins:
    case Nil{}:
      acc
    case Con{Edge{c, _}, t}:
      max_edge_width(t, Nat.max(acc, 1n+c))

type Placed is Data:
  Placed{row: Row, lanes: List<&2, Maybe<&2, Lane>>, nc: Nat}

def Placed.row(p: Placed) -> Row:
  match p:
    case Placed{r, _, _}:
      r

def Placed.lanes(p: Placed) -> List<&2, Maybe<&2, Lane>>:
  match p:
    case Placed{_, ls, _}:
      ls

def Placed.nc(p: Placed) -> Nat:
  match p:
    case Placed{_, _, nc}:
      nc

def place.go(
  +col: Nat,
  +color: Nat,
  +nc: Nat,
  +ins: List<&2, Edge>,
  +ls: List<&2, Maybe<&2, Lane>>,
  +id: Nat,
  +e: List<&2, Nat>,
  +tr: Bool
) -> Placed:
  +r = parents(e, col, color, clear(ls, id), nc)
  +ls3 = trim(PP.lanes(r))
  +w = Nat.max(max_edge_width(ins, 1n+col), List.length(&2, Maybe<&2, Lane>, ls3))
  Placed{Row{col, color, is_merge(e), tr, w, ins, PP.outs(r), remain(ls, id)}, ls3, PP.nc(r)}

# layout.rs place step 1: the dot takes the leftmost arriving lane, or a free
# column and a fresh colour.
def place.arr(
  arr: List<&2, Edge>,
  +ls: List<&2, Maybe<&2, Lane>>,
  +nc: Nat,
  +id: Nat,
  +e: List<&2, Nat>,
  +tr: Bool
) -> Placed:
  match arr:
    case Nil{}:
      place.go(free_column(ls), nc, next_color(nc), [], ls, id, e, tr)
    case Con{Edge{+col, +color}, rest}:
      place.go(col, color, nc, Edge{col, color} <> rest, ls, id, e, tr)

# layout.rs Layout::place
def place(+ls: List<&2, Maybe<&2, Lane>>, +nc: Nat, c: Commit) -> Placed:
  match c:
    case Commit{+id, ps, +tr}:
      place.arr(arrived(ls, id), ls, nc, id, eff_of(tr, ps), tr)

type Walk is Data:
  Walk{rows: List<&2, Row>, lanes: List<&2, Maybe<&2, Lane>>}

def Walk.rows(w: Walk) -> List<&2, Row>:
  match w:
    case Walk{rs, _}:
      rs

def Walk.lanes(w: Walk) -> List<&2, Maybe<&2, Lane>>:
  match w:
    case Walk{_, ls}:
      ls

# layout.rs Layout::push_page over every page.
def walk(cs: List<&2, Commit>, +ls: List<&2, Maybe<&2, Lane>>, +nc: Nat) -> Walk:
  match cs:
    case Nil{}:
      Walk{[], ls}
    case Con{+c, ct}:
      +pl = place(ls, nc, c)
      +w = walk(ct, Placed.lanes(pl), Placed.nc(pl))
      Walk{Placed.row(pl) <> Walk.rows(w), Walk.lanes(w)}

# The reference layout of `cs` as a conformance case.
def ref_case(+cs: List<&2, Commit>) -> Case:
  +w = walk(cs, [], 0n)
  Case{cs, Walk.rows(w), targets(Walk.lanes(w))}

# ================================================================ checker

# `code` (>= 1) when `ok` fails, else `rest`.
def guard(ok: Bool, code: Nat, rest: Nat) -> Nat:
  match ok:
    case True{}:
      rest
    case False{}:
      code

# 0 continues with `rest`; any other code stops.
def guard0(code: Nat, rest: Nat) -> Nat:
  match code:
    case 0n:
      rest
    case 1n+k:
      1n+k

type OpenRes is Data:
  OpenRes{ok: Bool, lanes: List<&2, Maybe<&2, Lane>>}

def OpenRes.ok(o: OpenRes) -> Bool:
  match o:
    case OpenRes{ok, _}:
      ok

def OpenRes.lanes(o: OpenRes) -> List<&2, Maybe<&2, Lane>>:
  match o:
    case OpenRes{_, ls}:
      ls

def join_ok(l: Lane, +p: Nat, +color: Nat) -> Bool:
  match l:
    case Lane{w, c}:
      Bool.and(Nat.is_eq(w, p), Nat.is_eq(c, color))

# One leaving edge for parent `p`: a free column opens a lane, an occupied one
# must already be the lane waiting for `p` with the edge's colour (a join).
def open_one(m: Maybe<&2, Lane>, +ls: List<&2, Maybe<&2, Lane>>, +col: Nat, +p: Nat, +color: Nat) -> OpenRes:
  match m:
    case None{}:
      OpenRes{True{}, set_lane(ls, col, p, color)}
    case Some{l}:
      OpenRes{join_ok(l, p, color), ls}

# `edges_out` pairs with the effective parents, in parent order.
def open_outs(ps: List<&2, Nat>, es: List<&2, Edge>, +ls: List<&2, Maybe<&2, Lane>>) -> OpenRes:
  match ps es:
    case Nil{} Nil{}:
      OpenRes{True{}, ls}
    case Con{+p, pt} Con{Edge{+col, +color}, et}:
      +s = open_one(lane_at(ls, col), ls, col, p, color)
      +r = open_outs(pt, et, OpenRes.lanes(s))
      OpenRes{Bool.and(OpenRes.ok(s), OpenRes.ok(r)), OpenRes.lanes(r)}
    case _ _:
      OpenRes{False{}, ls}

# The dot's column is free or holds a lane arriving at this commit (so no
# passing lane goes through the dot).
def col_ok(m: Maybe<&2, Lane>, +id: Nat) -> Bool:
  match m:
    case None{}:
      True{}
    case Some{Lane{w, _}}:
      Nat.is_eq(w, id)

type RowRes is Data:
  RowRes{code: Nat, lanes: List<&2, Maybe<&2, Lane>>}

def RowRes.code(r: RowRes) -> Nat:
  match r:
    case RowRes{c, _}:
      c

def RowRes.lanes(r: RowRes) -> List<&2, Maybe<&2, Lane>>:
  match r:
    case RowRes{_, ls}:
      ls

# The row's verdict from its six checks, in order. Codes:
#   3 truncated flag, 4 merge flag, 5 edges_in, 6 passing,
#   7 dot on a passing lane, 8 edges_out (count, or a join to a wrong lane).
def row_code(b3: Bool, b4: Bool, b5: Bool, b6: Bool, b7: Bool, b8: Bool) -> Nat:
  guard(b3, 3n, guard(b4, 4n, guard(b5, 5n, guard(b6, 6n, guard(b7, 7n, guard(b8, 8n, 0n))))))

# One row against the open lanes `ls` at its top; also the open lanes at its
# bottom.
def check_row(c: Commit, r: Row, +ls: List<&2, Maybe<&2, Lane>>) -> RowRes:
  match c r:
    case Commit{+id, ps, +tr} Row{+col, _, +merge, +rtr, _, +ins, +outs, +passing}:
      +e = eff_of(tr, ps)
      +o = open_outs(e, outs, clear(ls, id))
      +code = row_code(
        bool_eq(rtr, tr),
        bool_eq(merge, is_merge(e)),
        edges_eq(ins, arrived(ls, id)),
        edges_eq(passing, remain(ls, id)),
        col_ok(lane_at(ls, col), id),
        OpenRes.ok(o))
      RowRes{code, trim(OpenRes.lanes(o))}

# The whole layout, top to bottom. `seen` holds the ids already placed and
# `fin` is Rust's `lane_targets()` after the last row. Codes:
#   1 more rows than commits, 2 fewer rows than commits, 3-8 see check_row,
#   9 open lanes differ from `lane_targets()`,
#   10 an open lane at the end waits for a commit inside the pages.
def check_rows(
  cs: List<&2, Commit>,
  rows: List<&2, Row>,
  +ls: List<&2, Maybe<&2, Lane>>,
  +seen: List<&2, Nat>,
  +fin: List<&2, Maybe<&2, Nat>>
) -> Nat:
  match cs rows:
    case Nil{} Nil{}:
      guard(mnats_eq(targets(ls), fin), 9n, guard(none_in(ls, seen), 10n, 0n))
    case Nil{} Con{_, _}:
      1n
    case Con{_, _} Nil{}:
      2n
    case Con{+c, ct} Con{+r, rt}:
      +rr = check_row(c, r, ls)
      guard0(RowRes.code(rr), check_rows(ct, rt, RowRes.lanes(rr), Commit.id(c) <> seen, fin))

# 0 when the case satisfies Law 14 (see LAWS.bend), else a code above.
def check_layout(k: Case) -> Nat:
  match k:
    case Case{cs, rows, fin}:
      check_rows(cs, rows, [], [], fin)

# ================================================================ caller contract

def has_dup(xs: List<&2, Nat>) -> Bool:
  match xs:
    case Nil{}:
      False{}
    case Con{+h, +t}:
      Bool.or(nat_in(t, h), has_dup(t))

# No parent in `ps` is in `seen`.
def fresh(ps: List<&2, Nat>, +seen: List<&2, Nat>) -> Bool:
  match ps:
    case Nil{}:
      True{}
    case Con{+p, pt}:
      Bool.and(Bool.not(nat_in(seen, p)), fresh(pt, seen))

# Codes: 1 duplicate id, 2 self-parent, 3 duplicate parent,
#        4 a parent placed earlier (not topological, children first).
def pre_go(cs: List<&2, Commit>, +seen: List<&2, Nat>) -> Nat:
  match cs:
    case Nil{}:
      0n
    case Con{Commit{+id, ps, +tr}, ct}:
      +e = eff_of(tr, ps)
      guard(Bool.not(nat_in(seen, id)), 1n,
        guard(Bool.not(nat_in(e, id)), 2n,
        guard(Bool.not(has_dup(e)), 3n,
        guard(fresh(e, seen), 4n, pre_go(ct, id <> seen)))))

def pre_code(cs: List<&2, Commit>) -> Nat:
  pre_go(cs, [])
