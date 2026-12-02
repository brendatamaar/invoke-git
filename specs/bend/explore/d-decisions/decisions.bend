# Reference for area D (F1): the write guard and the undo decision.
#
# covers: crates/shell/src/precondition.rs (index_id, check, check_values,
#           IndexLock::acquire),
#         crates/core/src/step.rs (dispatch: the `based_on` checks of
#           WriteRequest::File and WriteRequest::Files, `state.ops.retry`;
#           retries_after_collision),
#         crates/shell/src/runner.rs (GitRunner execute: precondition::check
#           before AddPaths / RestoreStagedPaths),
#         crates/shell/src/staging.rs (StagingRunner::write_paths: acquire),
#         crates/core/src/undo.rs (UndoStack::top, plan, head_restore,
#           current_value; plan_stash_store and plan_discard as outcomes only),
#         crates/core/src/event.rs (HeadTarget::of),
#         crates/shell/src/undo.rs (UndoRunner::try_snapshot write-tree of a
#           copy; replay_outcome read-tree; restore_index_bytes)
# sync: 2c212fa
#
# Abstractions (each one is named where it is used):
# - paths, blobs, branch names, ref names and object ids are Nat;
#   ref name 0n is "HEAD", ref name 1n is "refs/stash", and the ref of
#   branch n is 2n+n (`BranchName::to_ref`);
# - an index file is its entries plus `stat`, every byte that is not entry
#   content (cached stat data, cache-tree and other extensions). A refresh
#   (`git status`) rewrites `stat` and keeps the entries. `mtime` is the
#   file's modification time, which is not part of its bytes;
# - the SHA trailer is modelled as collision free: a checksum id is the
#   bytes themselves (`Checksum{entries, stat}`);
# - the length of an index file is its number of entries. In git an entry
#   has a fixed size plus its path, so restaging a tracked path with other
#   content keeps the length, as here.
import Base

# ---------------------------------------------------------------- values

# One index entry: path, blob, and whether it is intent-to-add (`git add
# -N`), an index-only flag a tree cannot hold. Mode and stage are left out.
type Entry is Data:
  Ent{path: Nat, blob: Nat, ita: Bool}

# The index file (`.git/index`); NoIndex when it does not exist.
type IndexFile is Data:
  NoIndex{}
  Index{entries: List<&2, Entry>, stat: Nat, mtime: Nat}

# crates/core/src/ids.rs IndexId. `Stamp` is the id precondition.rs
# index_id builds for `index.skipHash=true` (an all-zero trailer): the file
# size and mtime, padded into an Oid. In Rust both forms are
# IndexId::Checksum(Oid); the comment there argues they never collide, so
# they are kept apart here.
type IndexId is Data:
  Absent{}
  Checksum{entries: List<&2, Entry>, stat: Nat}
  Stamp{len: Nat, mtime: Nat}

def bool_eq(a: Bool, b: Bool) -> Bool:
  match a b:
    case False{} False{}:
      True{}
    case False{} True{}:
      False{}
    case True{} False{}:
      False{}
    case True{} True{}:
      True{}

def entry_eq(a: Entry, b: Entry) -> Bool:
  match a b:
    case Ent{p1, b1, i1} Ent{p2, b2, i2}:
      Bool.and(Nat.is_eq(p1, p2), Bool.and(Nat.is_eq(b1, b2), bool_eq(i1, i2)))

def entries_eq(xs: List<&2, Entry>, ys: List<&2, Entry>) -> Bool:
  match xs ys:
    case Nil{} Nil{}:
      True{}
    case Nil{} Con{_, _}:
      False{}
    case Con{_, _} Nil{}:
      False{}
    case Con{x, xt} Con{y, yt}:
      Bool.and(entry_eq(x, y), entries_eq(xt, yt))

# `IndexId: PartialEq` (derived).
def id_eq(a: IndexId, b: IndexId) -> Bool:
  match a b:
    case Absent{} Absent{}:
      True{}
    case Absent{} Checksum{_, _}:
      False{}
    case Absent{} Stamp{_, _}:
      False{}
    case Checksum{_, _} Absent{}:
      False{}
    case Checksum{e1, s1} Checksum{e2, s2}:
      Bool.and(entries_eq(e1, e2), Nat.is_eq(s1, s2))
    case Checksum{_, _} Stamp{_, _}:
      False{}
    case Stamp{_, _} Absent{}:
      False{}
    case Stamp{_, _} Checksum{_, _}:
      False{}
    case Stamp{l1, m1} Stamp{l2, m2}:
      Bool.and(Nat.is_eq(l1, l2), Nat.is_eq(m1, m2))

# What the index holds as content: its entries. An absent index is empty.
def content(f: IndexFile) -> List<&2, Entry>:
  match f:
    case NoIndex{}:
      []
    case Index{e, _, _}:
      e

def Ent.path(e: Entry) -> Nat:
  match e:
    case Ent{p, _, _}:
      p

# The entry for path `p`, as `git ls-files -s -- p` shows it.
def lookup(+p: Nat, xs: List<&2, Entry>) -> Maybe<&2, Entry>:
  match xs:
    case Nil{}:
      None{}
    case Con{+x, xt}:
      Bool.pick(Maybe<&2, Entry>, Nat.is_eq(p, Ent.path(x)), Some{x}, lookup(p, xt))

# ---------------------------------------------------------------- index id

def index_id.trailer(skip: Bool, +e: List<&2, Entry>, s: Nat, m: Nat) -> IndexId:
  match skip:
    case False{}:
      Checksum{e, s}
    case True{}:
      Stamp{List.length(&2, Entry, e), m}

# crates/shell/src/precondition.rs, index_id: NotFound -> Absent; otherwise
# the trailer, or with an all-zero trailer (index.skipHash) size + mtime.
def index_id(skip: Bool, f: IndexFile) -> IndexId:
  match f:
    case NoIndex{}:
      Absent{}
    case Index{e, s, m}:
      index_id.trailer(skip, e, s, m)

# ---------------------------------------------------------------- the guard

type Verdict is Data:
  Accept{}
  Refuse{}

def is_accept(v: Verdict) -> Bool:
  match v:
    case Accept{}:
      True{}
    case Refuse{}:
      False{}

# crates/core/src/event.rs Expect. `head` is `Head`, compared whole: a Nat.
type Expect is Data:
  Expect{head: Nat, index: IndexId}

# What is on disk when the shell decides: `index.lock` present, HEAD, the
# index file. `skip` (index.skipHash) is passed beside it.
type Disk is Data:
  Disk{lock: Bool, head: Nat, index: IndexFile}

def check_values.index(index_same: Bool) -> Verdict:
  match index_same:
    case False{}:
      Refuse{}
    case True{}:
      Accept{}

# crates/shell/src/precondition.rs, check_values: `found.head != expect.head`
# first, then `found.index != expect.index`.
def check_values(head_same: Bool, index_same: Bool) -> Verdict:
  match head_same:
    case False{}:
      Refuse{}
    case True{}:
      check_values.index(index_same)

def check.lock(lock: Bool, head_same: Bool, index_same: Bool) -> Verdict:
  match lock:
    case True{}:
      Refuse{}
    case False{}:
      check_values(head_same, index_same)

# crates/shell/src/precondition.rs, check: `index.lock` exists -> refuse;
# then check_values on a fresh read (`current`).
def check(skip: Bool, x: Expect, d: Disk) -> Verdict:
  match x d:
    case Expect{eh, ei} Disk{lock, dh, f}:
      check.lock(lock, Nat.is_eq(dh, eh), id_eq(index_id(skip, f), ei))

def acquire.create(lock: Bool, head_same: Bool, index_same: Bool) -> Verdict:
  match lock:
    case True{}:
      Refuse{}
    case False{}:
      check_values(head_same, index_same)

# crates/shell/src/precondition.rs, IndexLock::acquire: create `index.lock`
# with create_new (AlreadyExists -> PreconditionChanged), then check_values.
def acquire(skip: Bool, x: Expect, d: Disk) -> Verdict:
  match x d:
    case Expect{eh, ei} Disk{lock, dh, f}:
      acquire.create(lock, Nat.is_eq(dh, eh), id_eq(index_id(skip, f), ei))

# ---------------------------------------------------------------- whole-file stage

# What the core dispatches on: the fresh snapshot (`state.fresh_disk()`).
type Snap is Data:
  Snap{head: Nat, index: IndexFile}

def core_based_on.retry(is_retry: Bool) -> Verdict:
  match is_retry:
    case True{}:
      Accept{}
    case False{}:
      Refuse{}

# crates/core/src/step.rs dispatch, WriteRequest::File and ::Files:
#   if file.based_on != expect.index && state.ops.retry != Some(id)
#       -> refuse StaleDiff
# `expect` is built from the snapshot. A retry (`OpQueue::retry`, set in
# the OpFinished arm after retries_after_collision) skips the check.
def core_based_on(index_same: Bool, is_retry: Bool) -> Verdict:
  match index_same:
    case True{}:
      Accept{}
    case False{}:
      core_based_on.retry(is_retry)

def file_write.both(first: Verdict, second: Verdict) -> Verdict:
  match first:
    case Refuse{}:
      Refuse{}
    case Accept{}:
      second

def file_write.shell(core: Verdict, +skip: Bool, +x: Expect, +d: Disk) -> Verdict:
  match core:
    case Refuse{}:
      Refuse{}
    case Accept{}:
      file_write.both(check(skip, x, d), acquire(skip, x, d))

def file_write.core(+skip: Bool, is_retry: Bool, based_on: IndexId, sh: Nat, +sid: IndexId, +d: Disk) -> Verdict:
  file_write.shell(core_based_on(id_eq(based_on, sid), is_retry), skip, Expect{sh, sid}, d)

# One whole-file stage or unstage, from dispatch to the index write, on one
# disk state: the core's `based_on` check against the snapshot (step.rs
# dispatch), then runner.rs execute (`precondition::check`), then
# staging.rs write_paths (`IndexLock::acquire`). The shell's two checks are
# two steps in the code; what may happen between them is an interleaving
# (Quint, area A), so here both see the same disk.
def file_write(+skip: Bool, is_retry: Bool, based_on: IndexId, s: Snap, d: Disk) -> Verdict:
  match s:
    case Snap{sh, sf}:
      file_write.core(skip, is_retry, based_on, sh, index_id(skip, sf), d)

# ---------------------------------------------------------------- undo: values

# crates/core/src/event.rs HeadTarget.
type HeadT is Data:
  TBranch{name: Nat}
  TDetached{}

# crates/core/src/state.rs Head.
type Head is Data:
  HBranch{name: Nat, oid: Nat}
  HDetached{oid: Nat}
  HUnborn{name: Nat}

# crates/core/src/event.rs HeadTarget::of: an unborn branch counts as its branch.
def head_target(h: Head) -> HeadT:
  match h:
    case HBranch{n, _}:
      TBranch{n}
    case HDetached{_}:
      TDetached{}
    case HUnborn{n}:
      TBranch{n}

def headt_eq(a: HeadT, b: HeadT) -> Bool:
  match a b:
    case TBranch{n} TBranch{m}:
      Nat.is_eq(n, m)
    case TBranch{_} TDetached{}:
      False{}
    case TDetached{} TBranch{_}:
      False{}
    case TDetached{} TDetached{}:
      True{}

def mnat_eq(a: Maybe<&2, Nat>, b: Maybe<&2, Nat>) -> Bool:
  match a b:
    case None{} None{}:
      True{}
    case None{} Some{_}:
      False{}
    case Some{_} None{}:
      False{}
    case Some{x} Some{y}:
      Nat.is_eq(x, y)

# crates/core/src/event.rs RefValue: a ref and its value (None: absent).
type RefVal is Data:
  RefVal{name: Nat, oid: Maybe<&2, Nat>}

# crates/core/src/event.rs IndexEffect.
type Effect is Data:
  Rewrites{}
  RestoreBytes{}
  Untouched{}

def is_untouched(e: Effect) -> Bool:
  match e:
    case Rewrites{}:
      False{}
    case RestoreBytes{}:
      False{}
    case Untouched{}:
      True{}

# crates/core/src/undo.rs Reversal, cut to what `plan` tells apart:
# StashStore and Discard have their own branch, every other reversal goes
# down the refs path. RevNever stands for Never and StashKept.
type Rev is Data:
  RevRefs{}
  RevStashStore{}
  RevDiscard{}
  RevNever{}

# crates/core/src/undo.rs UndoEntry with its UndoPoint flattened in:
# point.head, point.refs, point.index_effect, point.reverse, after_refs,
# after_index, after_head, reversible (True: Reversible::Yes).
type UEntry is Data:
  UEntry{head: HeadT, refs: List<&2, RefVal>, effect: Effect, rev: Rev, after_refs: List<&2, RefVal>, after_index: IndexId, after_head: HeadT, reversible: Bool}

# The fresh snapshot `plan` runs on (crates/core/src/state.rs DiskState):
# phase == Clean, head, refs (every value present), index id.
type UDisk is Data:
  UDisk{clean: Bool, head: Head, refs: List<&2, RefVal>, index: IndexId}

# ---------------------------------------------------------------- undo: outcomes

# crates/core/src/state.rs Refusal (the undo ones) and UndoMoved.
type Why is Data:
  NothingToUndo{}
  NotUndoable{}
  RepoBusy{}
  MovedHead{}
  MovedRef{name: Nat}
  MovedIndex{}

# crates/core/src/undo.rs RestoreRef.
type Restore is Data:
  Restore{name: Nat, expect: Maybe<&2, Nat>, restore: Maybe<&2, Nat>}

# crates/core/src/undo.rs HeadRestore.
type HeadRestore is Data:
  HRSymbolic{name: Nat}
  HRBranch{name: Nat}
  HRDetached{oid: Nat}

# The answer of `plan`: Err(Refusal), or the UndoReplay variants (refs and
# index; a stash put back; a discarded file written back).
type Plan is Data:
  Refused{why: Why}
  Replay{refs: List<&2, Restore>, head: Maybe<&2, HeadRestore>, effect: Effect}
  StashReplay{}
  DiscardReplay{}

# ---------------------------------------------------------------- undo: helpers

def UEntry.head(+e: UEntry) -> HeadT:
  match e:
    case UEntry{h, _, _, _, _, _, _, _}:
      h

def UEntry.refs(+e: UEntry) -> List<&2, RefVal>:
  match e:
    case UEntry{_, r, _, _, _, _, _, _}:
      r

def UEntry.effect(+e: UEntry) -> Effect:
  match e:
    case UEntry{_, _, f, _, _, _, _, _}:
      f

def UEntry.after_refs(+e: UEntry) -> List<&2, RefVal>:
  match e:
    case UEntry{_, _, _, _, a, _, _, _}:
      a

def UEntry.after_index(+e: UEntry) -> IndexId:
  match e:
    case UEntry{_, _, _, _, _, i, _, _}:
      i

def UEntry.after_head(+e: UEntry) -> HeadT:
  match e:
    case UEntry{_, _, _, _, _, _, h, _}:
      h

def UDisk.head(+d: UDisk) -> Head:
  match d:
    case UDisk{_, h, _, _}:
      h

def UDisk.refs(+d: UDisk) -> List<&2, RefVal>:
  match d:
    case UDisk{_, _, r, _}:
      r

def UDisk.index(+d: UDisk) -> IndexId:
  match d:
    case UDisk{_, _, _, i}:
      i

# The ref of branch n (`BranchName::to_ref`). 0n and 1n stay HEAD and refs/stash.
def branch_ref(n: Nat) -> Nat:
  2n+n

# The value of `name` in a list of refs, the first one that matches;
# None when it is not there (`refs.get(name)`, `find(..).and_then(oid)`).
def ref_value(+name: Nat, xs: List<&2, RefVal>) -> Maybe<&2, Nat>:
  match xs:
    case Nil{}:
      None{}
    case Con{RefVal{n, o}, xt}:
      Bool.pick(Maybe<&2, Nat>, Nat.is_eq(name, n), o, ref_value(name, xt))

def detached_oid(h: Head) -> Maybe<&2, Nat>:
  match h:
    case HBranch{_, _}:
      None{}
    case HDetached{o}:
      Some{o}
    case HUnborn{_}:
      None{}

# crates/core/src/undo.rs current_value: `HEAD` is the detached head;
# any other name is looked up in the snapshot's refs.
def current_value(+name: Nat, h: Head, refs: List<&2, RefVal>) -> Maybe<&2, Nat>:
  Bool.pick(Maybe<&2, Nat>, Nat.is_eq(name, 0n), detached_oid(h), ref_value(name, refs))

# The commit HEAD is on (`Head::Branch{oid} | Head::Detached(oid)`).
def head_oid(h: Head) -> Maybe<&2, Nat>:
  match h:
    case HBranch{_, o}:
      Some{o}
    case HDetached{o}:
      Some{o}
    case HUnborn{_}:
      None{}

def hr_detached(m: Maybe<&2, Nat>) -> Maybe<&2, HeadRestore>:
  match m:
    case None{}:
      None{}
    case Some{o}:
      Some{HRDetached{o}}

def head_restore.branch(same: Bool, n: Nat) -> Maybe<&2, HeadRestore>:
  match same:
    case True{}:
      Some{HRSymbolic{n}}
    case False{}:
      Some{HRBranch{n}}

def head_restore.kind(ph: HeadT, refs: List<&2, RefVal>, dh: Head) -> Maybe<&2, HeadRestore>:
  match ph:
    case TDetached{}:
      hr_detached(ref_value(0n, refs))
    case TBranch{+n}:
      head_restore.branch(mnat_eq(ref_value(branch_ref(n), refs), head_oid(dh)), n)

def head_restore.same(same: Bool, +e: UEntry, +d: UDisk) -> Maybe<&2, HeadRestore>:
  match same:
    case True{}:
      None{}
    case False{}:
      head_restore.kind(UEntry.head(e), UEntry.refs(e), UDisk.head(d))

# crates/core/src/undo.rs head_restore: nothing when the operation left
# HEAD's target alone; otherwise back to the recorded detached commit, or
# to the old branch (symbolic-ref when HEAD's commit is that branch's
# recorded value, a switch otherwise).
def head_restore(+e: UEntry, +d: UDisk) -> Maybe<&2, HeadRestore>:
  head_restore.same(headt_eq(UEntry.after_head(e), UEntry.head(e)), e, d)

def is_some_hr(+m: Maybe<&2, HeadRestore>) -> Bool:
  match m:
    case None{}:
      False{}
    case Some{_}:
      True{}

def refs_loop.keep(skip_head: Bool, r: Restore, rs: List<&2, Restore>) -> List<&2, Restore>:
  match skip_head:
    case True{}:
      rs
    case False{}:
      r <> rs

def refs_loop.rest(skip_head: Bool, r: Restore, rest: Result<&2, &2, Why, List<&2, Restore>>) -> Result<&2, &2, Why, List<&2, Restore>>:
  match rest:
    case Fail{w}:
      Fail{w}
    case Done{rs}:
      Done{refs_loop.keep(skip_head, r, rs)}

def refs_loop.step(same: Bool, skip_head: Bool, +name: Nat, now: Maybe<&2, Nat>, back: Maybe<&2, Nat>, rest: Result<&2, &2, Why, List<&2, Restore>>) -> Result<&2, &2, Why, List<&2, Restore>>:
  match same:
    case False{}:
      Fail{MovedRef{name}}
    case True{}:
      refs_loop.rest(skip_head, Restore{name, now, back}, rest)

# crates/core/src/undo.rs plan, the loop
#   for (before, after) in entry.point.refs.iter().zip(&entry.after_refs)
# in order: a ref not where the operation left it refuses; `HEAD` is skipped
# when `head` puts it back; every other ref is restored from `now` to its
# recorded value. `zip` stops at the shorter list.
def refs_loop(before: List<&2, RefVal>, after: List<&2, RefVal>, +head_some: Bool, +dh: Head, +drefs: List<&2, RefVal>) -> Result<&2, &2, Why, List<&2, Restore>>:
  match before after:
    case Nil{} _:
      Done{[]}
    case Con{_, _} Nil{}:
      Done{[]}
    case Con{RefVal{+bn, bo}, bt} Con{RefVal{_, ao}, at}:
      +now = current_value(bn, dh, drefs)
      refs_loop.step(mnat_eq(now, ao), Bool.and(head_some, Nat.is_eq(bn, 0n)), bn, now, bo, refs_loop(bt, at, head_some, dh, drefs))

# ---------------------------------------------------------------- undo: plan

def plan.index3(same: Bool, rs: List<&2, Restore>, hr: Maybe<&2, HeadRestore>, eff: Effect) -> Plan:
  match same:
    case False{}:
      Refused{MovedIndex{}}
    case True{}:
      Replay{rs, hr, eff}

# `if entry.point.index_effect != Untouched && disk.index != entry.after_index`
def plan.index2(untouched: Bool, same: Bool, rs: List<&2, Restore>, hr: Maybe<&2, HeadRestore>, eff: Effect) -> Plan:
  match untouched:
    case True{}:
      Replay{rs, hr, eff}
    case False{}:
      plan.index3(same, rs, hr, eff)

def plan.index(res: Result<&2, &2, Why, List<&2, Restore>>, hr: Maybe<&2, HeadRestore>, +e: UEntry, +d: UDisk) -> Plan:
  match res:
    case Fail{w}:
      Refused{w}
    case Done{rs}:
      plan.index2(is_untouched(UEntry.effect(e)), id_eq(UDisk.index(d), UEntry.after_index(e)), rs, hr, UEntry.effect(e))

def plan.refs(+hr: Maybe<&2, HeadRestore>, +e: UEntry, +d: UDisk) -> Plan:
  plan.index(refs_loop(UEntry.refs(e), UEntry.after_refs(e), is_some_hr(hr), UDisk.head(d), UDisk.refs(d)), hr, e, d)

def plan.unrecorded2(unmoved: Bool, +e: UEntry, +d: UDisk) -> Plan:
  match unmoved:
    case False{}:
      Refused{MovedHead{}}
    case True{}:
      plan.refs(None{}, e, d)

# `if head.is_none() && entry.after_head != entry.point.head` -> Head
def plan.unrecorded(hr: Maybe<&2, HeadRestore>, unmoved: Bool, +e: UEntry, +d: UDisk) -> Plan:
  match hr:
    case Some{x}:
      plan.refs(Some{x}, e, d)
    case None{}:
      plan.unrecorded2(unmoved, e, d)

# `if HeadTarget::of(&disk.head) != entry.after_head` -> Head
def plan.head(same: Bool, +e: UEntry, +d: UDisk) -> Plan:
  match same:
    case False{}:
      Refused{MovedHead{}}
    case True{}:
      plan.unrecorded(head_restore(e, d), headt_eq(UEntry.after_head(e), UEntry.head(e)), e, d)

# `if let Reversal::Discard { .. } = ..` -> plan_discard (no ref, head or
# index check; the shell checks the file's bytes).
def plan.discard(rev: Rev, +e: UEntry, +d: UDisk) -> Plan:
  match rev:
    case RevDiscard{}:
      DiscardReplay{}
    case RevRefs{}:
      plan.head(headt_eq(head_target(UDisk.head(d)), UEntry.after_head(e)), e, d)
    case RevStashStore{}:
      plan.head(headt_eq(head_target(UDisk.head(d)), UEntry.after_head(e)), e, d)
    case RevNever{}:
      plan.head(headt_eq(head_target(UDisk.head(d)), UEntry.after_head(e)), e, d)

# `if disk.phase != Phase::Clean` -> RepoBusy
def plan.phase(clean: Bool, rev: Rev, +e: UEntry, +d: UDisk) -> Plan:
  match clean:
    case False{}:
      Refused{RepoBusy{}}
    case True{}:
      plan.discard(rev, e, d)

def UDisk.clean(+d: UDisk) -> Bool:
  match d:
    case UDisk{c, _, _, _}:
      c

# plan_stash_store: only the stash ref must be as the drop left it.
def plan.stash(same: Bool) -> Plan:
  match same:
    case False{}:
      Refused{MovedRef{1n}}
    case True{}:
      StashReplay{}

def plan.rev(rev: Rev, +e: UEntry, +d: UDisk) -> Plan:
  match rev:
    case RevStashStore{}:
      plan.stash(mnat_eq(current_value(1n, UDisk.head(d), UDisk.refs(d)), ref_value(1n, UEntry.after_refs(e))))
    case RevRefs{}:
      plan.phase(UDisk.clean(d), RevRefs{}, e, d)
    case RevDiscard{}:
      plan.phase(UDisk.clean(d), RevDiscard{}, e, d)
    case RevNever{}:
      plan.phase(UDisk.clean(d), RevNever{}, e, d)

# UndoStack::top: Reversible::No -> NotUndoable.
def plan.reversible(rev_ok: Bool, rev: Rev, +e: UEntry, +d: UDisk) -> Plan:
  match rev_ok:
    case False{}:
      Refused{NotUndoable{}}
    case True{}:
      plan.rev(rev, e, d)

def plan.top(+e: UEntry, +d: UDisk) -> Plan:
  match e:
    case UEntry{_, _, _, rev, _, _, _, ok}:
      plan.reversible(ok, rev, e, d)

# crates/core/src/undo.rs plan, with UndoStack::top: `top` is
# `entries.back()`, None when the stack is empty.
def plan(top: Maybe<&2, UEntry>, +d: UDisk) -> Plan:
  match top:
    case None{}:
      Refused{NothingToUndo{}}
    case Some{e}:
      plan.top(e, d)

# ---------------------------------------------------------------- undo: what the shell restores

def write_tree.keep(ita: Bool, p: Nat, b: Nat, rest: List<&2, Entry>) -> List<&2, Entry>:
  match ita:
    case True{}:
      rest
    case False{}:
      Ent{p, b, False{}} <> rest

# crates/shell/src/undo.rs try_snapshot (Rewrites): `git write-tree` on a
# copy of the index. A tree holds path and blob only; write-tree leaves
# intent-to-add entries out (checked by hand with git 2.43).
def write_tree(xs: List<&2, Entry>) -> List<&2, Entry>:
  match xs:
    case Nil{}:
      []
    case Con{Ent{p, b, i}, xt}:
      write_tree.keep(i, p, b, write_tree(xt))

# crates/shell/src/undo.rs replay_outcome (Rewrites): `git read-tree <tree>`:
# one plain entry per tree entry, no stat data.
def read_tree(tree: List<&2, Entry>) -> IndexFile:
  Index{tree, 0n, 0n}

# What the index holds after a successful replay of an entry whose point
# recorded `before` (snapshot) with `effect`:
# - Rewrites: read-tree of the tree write-tree made (replay_outcome);
# - RestoreBytes: the saved bytes (restore_index_bytes, lock.replace);
# - Untouched: the replay leaves the index as `now`.
def undo_index(effect: Effect, before: IndexFile, now: IndexFile) -> IndexFile:
  match effect:
    case Rewrites{}:
      read_tree(write_tree(content(before)))
    case RestoreBytes{}:
      before
    case Untouched{}:
      now
