# Reference for the one-step decision functions (F4): what the app must
# decide for every observed input. Each def names the Rust it mirrors; the
# checks run in the order of the code (one step in the code is one step
# here). Laws in ./LAWS.bend, proofs in ./PROOF.bend, runner ./RUN.bend.
#
# covers: crates/shell/src/precondition.rs (index_id, content_digest, check,
#           check_values, check_index, IndexLock::acquire, take,
#           still_holds, still_expects, verify, check_refs, check_stash),
#         crates/shell/src/runner.rs (Job::execute, run_commit, run_one_on,
#           landed),
#         crates/shell/src/staging.rs (write_paths, write_patch),
#         crates/shell/src/discard.rs (write_path, apply_outcome,
#           restore_discard),
#         crates/shell/src/rebase.rs (is_sequencer, check),
#         crates/shell/src/undo.rs (try_snapshot, replay_outcome,
#           restore_index_bytes, restore_stash, tree_can_hold_the_index),
#         crates/shell/src/git.rs (invocation: GitArgs::Push),
#         crates/core/src/undo.rs (UndoStack::top, plan, plan_stash_store,
#           plan_discard, head_restore, current_value, ref_mismatch,
#           UndoEntry::well_formed, Reversal::reversible, next_after_index),
#         crates/core/src/undo_codec.rs (decode: well_formed),
#         crates/core/src/step.rs (finish_undo, settle_undo (Rewinding),
#           cancel, request_push,
#           checked_out, still_on, dispatch WriteRequest::Push),
#         crates/core/src/conflict.rs (Phase::operation, check_operation,
#           continue_gate, plan_continue, plan_skip, plan_abort,
#           Operation::can_skip),
#         crates/core/src/ops.rs (WriteRequest::may_kill, GitArgs::may_kill),
#         crates/core/src/state.rs (Phase::allows_local_writes),
#         crates/core/src/event.rs (HeadTarget::of)
# sync: 815faa7 (next_after_index: written later, from the code that
#       added it, 2026-12-31; the HEAD of CPatchIndex: from 3d74ed5)
#
# Abstractions (each one also named where it is used):
# - every observed value is a Nat interned by the recorder: equal bytes,
#   equal Nats (WIRE.bend "values");
# - an index file is the interned bytes before its trailer (`body`). Its id
#   is the SHA-1 of `body`, modelled collision free as `body` itself: with a
#   real trailer git wrote SHA-1(body), with an all-zero trailer
#   (index.skipHash) index_id hashes `body` (P15a). This holds for SHA-1
#   repositories; in a SHA-256 one the two forms differ (Rust pads SHA-1);
# - the ref of local branch `b` is the ref name `2 + 2b` (`branch_ref`);
#   PROPOSED wire convention, see WIRE.bend "values";
# - all checks of one decision read one observation (the recorder takes it
#   right before the decision). What may happen between two reads of the
#   same decision is an interleaving: the Quint models' job.
import Base

# ================================================================ values

type Head is Data:
  HBranch{name: Nat, oid: Nat}
  HDetached{oid: Nat}
  HUnborn{name: Nat}

# crates/core/src/event.rs HeadTarget.
type HTarget is Data:
  TBranch{name: Nat}
  TDetached{}

type Index is Data:
  IAbsent{}
  IFile{body: Nat, skip: Bool}

# crates/core/src/ids.rs IndexId: Absent, or the checksum (of `body`).
type IndexId is Data:
  IdAbsent{}
  IdSum{body: Nat}

# crates/core/src/event.rs RefValue (None: the ref does not exist).
type RefV is Data:
  RefV{name: Nat, oid: Maybe<&2, Nat>}

# A worktree file (discard): absent, or its bytes and mode
# (0 = 100644, 1 = 100755, 2 = symlink).
type WFile is Data:
  FAbsent{}
  FFile{bytes: Nat, mode: Nat}

# crates/core/src/rebase.rs RebaseOrigin, inside Option. Rust has one None;
# the wire's 0 (None) and 2 (unreadable markers) both stand for it.
type Origin is Data:
  ONone{}
  OSome{branch: Maybe<&2, Nat>, tip: Nat}
  OUnreadable{}

# crates/core/src/conflict.rs Operation.
type Op is Data:
  OMerge{}
  ORebase{step: Nat, total: Nat, origin: Origin}
  OApply{step: Nat, total: Nat}
  OCherryPick{}
  ORevert{}

# crates/core/src/state.rs Phase, cut to what the decisions read:
# `unresolved` counts the unresolved files; `staged` is continue_gate's
# "stopped with no commit waiting (RebasePause::NoCommit) and something
# staged" (WIRE.bend).
type Phase is Data:
  PClean{}
  PBisect{}
  PPaused{op: Op, unresolved: Nat, staged: Bool}

# One observation of the app repo by the recorder.
type Obs is Data:
  Obs{lock: Bool, head: Head, index: Index, phase: Phase, refs: List<&2, RefV>, stash: List<&2, Nat>}

def Obs.lock(+o: Obs) -> Bool:
  match o:
    case Obs{l, _, _, _, _, _}:
      l

def Obs.head(+o: Obs) -> Head:
  match o:
    case Obs{_, h, _, _, _, _}:
      h

def Obs.index(+o: Obs) -> Index:
  match o:
    case Obs{_, _, i, _, _, _}:
      i

def Obs.phase(+o: Obs) -> Phase:
  match o:
    case Obs{_, _, _, p, _, _}:
      p

def Obs.refs(+o: Obs) -> List<&2, RefV>:
  match o:
    case Obs{_, _, _, _, r, _}:
      r

def Obs.stash(+o: Obs) -> List<&2, Nat>:
  match o:
    case Obs{_, _, _, _, _, s}:
      s

# ---------------------------------------------------------------- equality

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

# `Head: PartialEq` (derived).
def head_eq(a: Head, b: Head) -> Bool:
  match a b:
    case HBranch{n1, o1} HBranch{n2, o2}:
      Bool.and(Nat.is_eq(n1, n2), Nat.is_eq(o1, o2))
    case HDetached{o1} HDetached{o2}:
      Nat.is_eq(o1, o2)
    case HUnborn{n1} HUnborn{n2}:
      Nat.is_eq(n1, n2)
    case _ _:
      False{}

def ht_eq(a: HTarget, b: HTarget) -> Bool:
  match a b:
    case TBranch{n} TBranch{m}:
      Nat.is_eq(n, m)
    case TDetached{} TDetached{}:
      True{}
    case _ _:
      False{}

def id_eq(a: IndexId, b: IndexId) -> Bool:
  match a b:
    case IdAbsent{} IdAbsent{}:
      True{}
    case IdSum{x} IdSum{y}:
      Nat.is_eq(x, y)
    case _ _:
      False{}

# `Option<FileVersion>: PartialEq`: absent, or the same bytes and mode.
def file_eq(a: WFile, b: WFile) -> Bool:
  match a b:
    case FAbsent{} FAbsent{}:
      True{}
    case FFile{b1, m1} FFile{b2, m2}:
      Bool.and(Nat.is_eq(b1, b2), Nat.is_eq(m1, m2))
    case _ _:
      False{}

# `Option<RebaseOrigin>: PartialEq`; ONone and OUnreadable are both None.
def origin_eq(a: Origin, b: Origin) -> Bool:
  match a b:
    case OSome{b1, t1} OSome{b2, t2}:
      Bool.and(mnat_eq(b1, b2), Nat.is_eq(t1, t2))
    case OSome{_, _} _:
      False{}
    case _ OSome{_, _}:
      False{}
    case _ _:
      True{}

# `Operation: PartialEq` (derived).
def op_eq(a: Op, b: Op) -> Bool:
  match a b:
    case OMerge{} OMerge{}:
      True{}
    case ORebase{s1, t1, o1} ORebase{s2, t2, o2}:
      Bool.and(Nat.is_eq(s1, s2), Bool.and(Nat.is_eq(t1, t2), origin_eq(o1, o2)))
    case OApply{s1, t1} OApply{s2, t2}:
      Bool.and(Nat.is_eq(s1, s2), Nat.is_eq(t1, t2))
    case OCherryPick{} OCherryPick{}:
      True{}
    case ORevert{} ORevert{}:
      True{}
    case _ _:
      False{}

# ---------------------------------------------------------------- R02

# crates/shell/src/precondition.rs index_id: NotFound -> Absent; otherwise
# the trailer, or with an all-zero trailer content_digest of the bytes
# before it. Both are SHA-1 of `body` (abstraction above), so `skip` is not
# part of the id.
def index_id(i: Index) -> IndexId:
  match i:
    case IAbsent{}:
      IdAbsent{}
    case IFile{b, _}:
      IdSum{b}

# ---------------------------------------------------------------- heads and refs

# crates/core/src/event.rs HeadTarget::of: an unborn branch is its branch.
def head_target(h: Head) -> HTarget:
  match h:
    case HBranch{n, _}:
      TBranch{n}
    case HDetached{_}:
      TDetached{}
    case HUnborn{n}:
      TBranch{n}

def head_oid(h: Head) -> Maybe<&2, Nat>:
  match h:
    case HBranch{_, o}:
      Some{o}
    case HDetached{o}:
      Some{o}
    case HUnborn{_}:
      None{}

def detached_oid(h: Head) -> Maybe<&2, Nat>:
  match h:
    case HBranch{_, _}:
      None{}
    case HDetached{o}:
      Some{o}
    case HUnborn{_}:
      None{}

# `BranchName::to_ref` (refs/heads/<b>), by the proposed interning rule.
def branch_ref(b: Nat) -> Nat:
  2n+Nat.double(b)

# The value of `name` in a ref list (the first match), None when absent.
def ref_value(+name: Nat, xs: List<&2, RefV>) -> Maybe<&2, Nat>:
  match xs:
    case Nil{}:
      None{}
    case Con{RefV{n, o}, t}:
      Bool.pick(Maybe<&2, Nat>, Nat.is_eq(name, n), o, ref_value(name, t))

# crates/core/src/undo.rs current_value: `HEAD` is the detached head; any
# other name is looked up among the refs.
def current_value(+name: Nat, +o: Obs) -> Maybe<&2, Nat>:
  Bool.pick(Maybe<&2, Nat>, Nat.is_eq(name, 0n), detached_oid(Obs.head(o)), ref_value(name, Obs.refs(o)))

# crates/shell/src/precondition.rs check_refs reads a ref through gix and
# peels it: `HEAD` is the commit it is on, symbolic or not.
def peeled_value(+name: Nat, +o: Obs) -> Maybe<&2, Nat>:
  Bool.pick(Maybe<&2, Nat>, Nat.is_eq(name, 0n), head_oid(Obs.head(o)), ref_value(name, Obs.refs(o)))

def phase_op(p: Phase) -> Maybe<&2, Op>:
  match p:
    case PClean{}:
      None{}
    case PBisect{}:
      None{}
    case PPaused{op, _, _}:
      Some{op}

def is_clean(p: Phase) -> Bool:
  match p:
    case PClean{}:
      True{}
    case PBisect{}:
      False{}
    case PPaused{_, _, _}:
      False{}

# crates/core/src/state.rs Phase::allows_local_writes.
def allows_local_writes(p: Phase) -> Bool:
  match p:
    case PClean{}:
      True{}
    case PBisect{}:
      True{}
    case PPaused{_, _, _}:
      False{}

# ================================================================ checks

# Which check refused. Names follow the `fail` codes (WIRE.bend "codes").
type Code is Data:
  KLock{}
  KHead{}
  KIndex{}
  KTake{}
  KOurs{}
  KRefs{}
  KStash{}
  KFile{}
  KStep{}
  KOriginUnreadable{}
  KOrigin{}
  KTip{}
  KPatch{}
  KBusy{}
  XCheck{}
  XStash{}
  XDiscard{}
  XHead{}
  XFlags{}
  XAcquire{}
  XCas{}

# One check: it lets the write through, or refuses it.
type Chk is Data:
  Pass{}
  Refuse{code: Code}

def is_pass(c: Chk) -> Bool:
  match c:
    case Pass{}:
      True{}
    case Refuse{_}:
      False{}

# The first refusal of checks run in order (the code returns at the first
# `Err`), or Pass when all pass.
def first(cs: List<&2, Chk>) -> Chk:
  match cs:
    case Nil{}:
      Pass{}
    case Con{Pass{}, t}:
      first(t)
    case Con{Refuse{k}, _}:
      Refuse{k}

def all_pass(cs: List<&2, Chk>) -> Bool:
  match cs:
    case Nil{}:
      True{}
    case Con{c, t}:
      Bool.and(is_pass(c), all_pass(t))

# A whole step of the code that refuses under its own name.
def relabel(c: Chk, +k: Code) -> Chk:
  match c:
    case Pass{}:
      Pass{}
    case Refuse{_}:
      Refuse{k}

def when(c: Bool, +k: Code) -> Chk:
  match c:
    case True{}:
      Pass{}
    case False{}:
      Refuse{k}

# ---------------------------------------------------------------- R01a

# crates/shell/src/precondition.rs check: `index.lock` exists -> refuse.
def lock_free(lock: Bool) -> Chk:
  match lock:
    case True{}:
      Refuse{KLock{}}
    case False{}:
      Pass{}

# ---------------------------------------------------------------- R01b

def values.go(head_same: Bool, index_same: Bool) -> Chk:
  match head_same:
    case False{}:
      Refuse{KHead{}}
    case True{}:
      when(index_same, KIndex{})

# crates/shell/src/precondition.rs check_values: a fresh read, `HEAD` first,
# then the index id.
def values(+eh: Head, +ei: Index, +o: Obs) -> Chk:
  values.go(head_eq(Obs.head(o), eh), id_eq(index_id(Obs.index(o)), index_id(ei)))

# crates/shell/src/precondition.rs check_index: the index id only.
def index_only(+ei: Index, +o: Obs) -> Chk:
  when(id_eq(index_id(Obs.index(o)), index_id(ei)), KIndex{})

# precondition::check = lock, then check_values.
def check(+eh: Head, +ei: Index, +o: Obs) -> List<&2, Chk>:
  [lock_free(Obs.lock(o)), values(eh, ei, o)]

# ---------------------------------------------------------------- R01c

# IndexLock::take: create_new; AlreadyExists -> PreconditionChanged.
def take(lock: Bool) -> Chk:
  match lock:
    case True{}:
      Refuse{KTake{}}
    case False{}:
      Pass{}

# IndexLock::acquire = take, then check_values.
def acquire(+eh: Head, +ei: Index, +o: Obs) -> List<&2, Chk>:
  [take(Obs.lock(o)), values(eh, ei, o)]

# ---------------------------------------------------------------- R01d

def ours(is_ours: Bool) -> Chk:
  when(is_ours, KOurs{})

# IndexLock::still_holds = ensure_ours, then check_index. Whether
# `index.lock` is still our file is not on the wire: the recorder never
# takes our lock away, so the runner passes True.
def still_holds(+is_ours: Bool, +ei: Index, +o: Obs) -> List<&2, Chk>:
  [ours(is_ours), index_only(ei, o)]

# IndexLock::still_expects = ensure_ours, then check_values.
def still_expects(+is_ours: Bool, +eh: Head, +ei: Index, +o: Obs) -> List<&2, Chk>:
  [ours(is_ours), values(eh, ei, o)]

# ---------------------------------------------------------------- R01e

def refs_ok.go(xs: List<&2, RefV>, +o: Obs) -> Bool:
  match xs:
    case Nil{}:
      True{}
    case Con{RefV{+n, e}, t}:
      Bool.and(mnat_eq(peeled_value(n, o), e), refs_ok.go(t, o))

# crates/shell/src/precondition.rs check_refs: every named ref still where
# the core saw it (None: absent), in order; the first that moved refuses.
def refs_ok(+xs: List<&2, RefV>, +o: Obs) -> Chk:
  when(refs_ok.go(xs, o), KRefs{})

# What a stash write addresses: stash@{index} with commit `oid`.
type StashAt is Data:
  NoStash{}
  StashAt{index: Nat, oid: Nat}

def stash_ok.at(m: Maybe<&2, Nat>, +oid: Nat) -> Chk:
  match m:
    case None{}:
      Refuse{KStash{}}
    case Some{x}:
      when(Nat.is_eq(x, oid), KStash{})

# crates/shell/src/precondition.rs check_stash (runner: only when
# `stash_target()` is Some): the entry at `index` has commit `oid`.
def stash_ok(s: StashAt, +o: Obs) -> Chk:
  match s:
    case NoStash{}:
      Pass{}
    case StashAt{i, oid}:
      stash_ok.at(List.get(&2, Nat, Obs.stash(o), i), oid)

# crates/shell/src/discard.rs write_path: `now()? != file` -> refuse
# (bytes and mode; absent is not empty). The second half of that test (the
# copy the snapshot saved) is not observed; it is the snapshot's own write.
def file_ok(+expect: WFile, +found: WFile) -> Chk:
  when(file_eq(found, expect), KFile{})

def is_link(f: WFile) -> Bool:
  match f:
    case FAbsent{}:
      False{}
    case FFile{_, m}:
      Nat.is_eq(m, 2n)

def file_bytes(f: WFile) -> Maybe<&2, Nat>:
  match f:
    case FAbsent{}:
      None{}
    case FFile{b, _}:
      Some{b}

# crates/shell/src/discard.rs apply_outcome: a symlink refuses, then the
# blob (bytes only, no mode) must be `expect_file`.
def patch_file_ok(+expect: WFile, +found: WFile) -> List<&2, Chk>:
  [when(Bool.not(is_link(found)), KFile{}), when(mnat_eq(file_bytes(found), file_bytes(expect)), KFile{})]

# ---------------------------------------------------------------- R05b

def origin_readable(o: Origin) -> Bool:
  match o:
    case OSome{_, _}:
      True{}
    case ONone{}:
      False{}
    case OUnreadable{}:
      False{}

# check_refs([refs/heads/<branch> = tip]) when the origin names a branch.
def tip_ok(+found: Origin, +o: Obs) -> Chk:
  match found:
    case OSome{b, +tip}:
      match b:
        case None{}:
          Pass{}
        case Some{+n}:
          refs_ok([RefV{branch_ref(n), Some{tip}}], o)
    case ONone{}:
      Pass{}
    case OUnreadable{}:
      Pass{}

def tip_check(app_run: Bool, +found: Origin, +o: Obs) -> Chk:
  match app_run:
    case True{}:
      Pass{}
    case False{}:
      relabel(tip_ok(found, o), KTip{})

def op_eq_m(m: Maybe<&2, Op>, +e: Op) -> Bool:
  match m:
    case None{}:
      False{}
    case Some{f}:
      op_eq(f, e)

def rebase.step(+s: Nat, +t: Nat, +eo: Origin, +app_run: Bool, found: Maybe<&2, Op>, +o: Obs) -> List<&2, Chk>:
  match found:
    case Some{ORebase{+fs, +ft, +fo}}:
      [when(Bool.and(Nat.is_eq(fs, s), Nat.is_eq(ft, t)), KStep{}), when(origin_readable(fo), KOriginUnreadable{}), when(Bool.and(origin_readable(eo), origin_eq(eo, fo)), KOrigin{}), tip_check(app_run, fo, o)]
    case _:
      [Refuse{KStep{}}]

# crates/shell/src/rebase.rs check, after the expected operation is known:
# a rebase must be at the same step of the same total, with a readable
# origin equal to the expected one, and (for a control of a rebase the app
# did not start, `!app_run`) with its branch still at the origin's tip;
# `git am` must be the very same operation.
def rebase_expected(+e: Op, +app_run: Bool, +o: Obs) -> List<&2, Chk>:
  match e:
    case ORebase{+s, +t, +eo}:
      rebase.step(s, t, eo, app_run, phase_op(Obs.phase(o)), o)
    case _:
      [when(op_eq_m(phase_op(Obs.phase(o)), e), KPatch{})]

def is_seq_op(e: Op) -> Bool:
  match e:
    case ORebase{_, _, _}:
      True{}
    case OApply{_, _}:
      True{}
    case _:
      False{}

# What the run asks of rebase::check (WIRE.bend R01 `rebase`).
type Rebase is Data:
  RbNone{}
  RbInteractive{}
  RbGuarded{op: Op}
  RbControl{op: Op}

# crates/shell/src/rebase.rs check: an interactive rebase needs a clean
# phase (check_plan's verdict is `Expected`, not a precondition); a guarded
# rebase is the app's own run; a continue/skip/abort of a rebase or `git
# am` is someone's run; anything else passes without reading disk.
def rebase_check(r: Rebase, +o: Obs) -> List<&2, Chk>:
  match r:
    case RbNone{}:
      []
    case RbInteractive{}:
      [when(is_clean(Obs.phase(o)), KBusy{})]
    case RbGuarded{e}:
      rebase_expected(e, True{}, o)
    case RbControl{+e}:
      Bool.pick(List<&2, Chk>, is_seq_op(e), rebase_expected(e, False{}, o), [])

# ---------------------------------------------------------------- R01

# The runner a GitArgs reaches (WIRE.bend R01 `class`).
type Class is Data:
  CPlain{}
  CStaging{}
  CDiscard{}
  CCommit{}
  CSequencer{}
  CPatchIndex{}
  CPatchWorktree{}

# Everything a write's prechecks read besides the observation.
type Pre is Data:
  Pre{head: Head, index: Index, refs: List<&2, RefV>, stash: StashAt, expect_file: WFile, found_file: WFile, rebase: Rebase}

def cat(a: List<&2, Chk>, b: List<&2, Chk>) -> List<&2, Chk>:
  List.append(&2, Chk, a, b)

# Job::execute up to the git run, per runner, in the code's order:
# - Plain:     check, check_refs, check_stash, rebase::check;
# - Staging:   check, then StagingRunner::write_paths: acquire; after git ran
#              on the private copy, verify (check_values);
# - Discard:   check, then DiscardRunner::write_path: acquire, the file;
#              verify before the install;
# - Commit:    check, check_refs, check_stash, rebase::check, run_commit:
#              acquire;
# - Sequencer: as Plain, then run_one_on runs check again;
# - PatchIndex:    StagingRunner::write_patch: acquire; after git,
#                  still_expects (not through execute: no `check`);
# - PatchWorktree: DiscardRunner::apply_outcome: the lock, the index, the
#                  file (not through execute).
def Pre.head(+p: Pre) -> Head:
  match p:
    case Pre{h, _, _, _, _, _, _}:
      h

def Pre.index(+p: Pre) -> Index:
  match p:
    case Pre{_, i, _, _, _, _, _}:
      i

def Pre.refs(+p: Pre) -> List<&2, RefV>:
  match p:
    case Pre{_, _, r, _, _, _, _}:
      r

def Pre.stash(+p: Pre) -> StashAt:
  match p:
    case Pre{_, _, _, s, _, _, _}:
      s

def Pre.expect_file(+p: Pre) -> WFile:
  match p:
    case Pre{_, _, _, _, f, _, _}:
      f

def Pre.found_file(+p: Pre) -> WFile:
  match p:
    case Pre{_, _, _, _, _, f, _}:
      f

def Pre.rebase(+p: Pre) -> Rebase:
  match p:
    case Pre{_, _, _, _, _, _, r}:
      r

def r01.guard(+p: Pre, +o: Obs) -> List<&2, Chk>:
  check(Pre.head(p), Pre.index(p), o)

# check, check_refs, check_stash, rebase::check.
def r01.front(+p: Pre, +o: Obs) -> List<&2, Chk>:
  cat(r01.guard(p, o), cat([refs_ok(Pre.refs(p), o), stash_ok(Pre.stash(p), o)], rebase_check(Pre.rebase(p), o)))

def r01.acquire(+p: Pre, +o: Obs) -> List<&2, Chk>:
  acquire(Pre.head(p), Pre.index(p), o)

def r01.verify(+p: Pre, +o: Obs) -> Chk:
  values(Pre.head(p), Pre.index(p), o)

def r01_checks(c: Class, +p: Pre, +o: Obs) -> List<&2, Chk>:
  match c:
    case CPlain{}:
      r01.front(p, o)
    case CStaging{}:
      cat(r01.guard(p, o), cat(r01.acquire(p, o), [r01.verify(p, o)]))
    case CDiscard{}:
      cat(r01.guard(p, o), cat(r01.acquire(p, o), [file_ok(Pre.expect_file(p), Pre.found_file(p)), r01.verify(p, o)]))
    case CCommit{}:
      cat(r01.front(p, o), r01.acquire(p, o))
    case CSequencer{}:
      cat(r01.front(p, o), r01.guard(p, o))
    case CPatchIndex{}:
      cat(r01.acquire(p, o), still_expects(True{}, Pre.head(p), Pre.index(p), o))
    case CPatchWorktree{}:
      cat([lock_free(Obs.lock(o)), index_only(Pre.index(p), o)], patch_file_ok(Pre.expect_file(p), Pre.found_file(p)))

def execute_prechecks(c: Class, +p: Pre, +o: Obs) -> Chk:
  first(r01_checks(c, p, o))

# ---------------------------------------------------------------- snapshot

# crates/shell/src/undo.rs try_snapshot: the lock, HEAD's target, the
# point's refs (check_refs), the index id. The lock it takes afterwards and
# the re-checks after write-tree read the same observation and cannot
# refuse in it.
def snapshot_checks(+eh: Head, +ei: Index, +er: List<&2, RefV>, +o: Obs) -> List<&2, Chk>:
  [lock_free(Obs.lock(o)), when(ht_eq(head_target(Obs.head(o)), head_target(eh)), KHead{}), refs_ok(er, o), index_only(ei, o)]

def snapshot_prechecks(+eh: Head, +ei: Index, +er: List<&2, RefV>, +o: Obs) -> Chk:
  first(snapshot_checks(eh, ei, er, o))

# ================================================================ undo

# crates/core/src/undo.rs Irreversible.
type Why is Data:
  WPush{}
  WStashRewroteFiles{}
  WStashNotOnTop{}
  WPull{}
  WMergeConcluded{}
  WContinued{}

# crates/core/src/event.rs IndexEffect.
type Effect is Data:
  ERewrites{}
  ERestoreBytes{}
  EUntouched{}
  ERewritesTree{}

# crates/core/src/undo.rs Reversal (stash entries by commit id).
type Reverse is Data:
  VRefs{}
  VStashStore{oid: Nat}
  VStashKept{oid: Nat}
  VNever{why: Why}
  VDiscard{}

# crates/core/src/undo.rs Reversible.
type Rvb is Data:
  RYes{}
  RNo{why: Why}

# crates/core/src/undo.rs UndoEntry, its point flattened in. Ref names come
# from the app's entry, values from the recorder's observation.
type UEntry is Data:
  UEntry{point_head: HTarget, before: List<&2, RefV>, after: List<&2, RefV>, after_index: Index, after_head: HTarget, effect: Effect, reverse: Reverse, reversible: Rvb}

# crates/core/src/state.rs Refusal (undo) with UndoMoved.
type UWhy is Data:
  UNothing{}
  UNotUndoable{why: Why}
  UChangedRef{name: Nat}
  UChangedHead{}
  UChangedIndex{}
  UBusy{}

# crates/core/src/undo.rs RestoreRef.
type Restore is Data:
  Restore{name: Nat, expect: Maybe<&2, Nat>, restore: Maybe<&2, Nat>}

# crates/core/src/undo.rs HeadRestore.
type HRest is Data:
  HRSymbolic{name: Nat}
  HRBranch{name: Nat}
  HRDetached{oid: Nat}

# crates/core/src/undo.rs plan's answer: Err(Refusal), or the UndoReplay
# fields the shell acts on (refs, head, effect; the stash's expected top;
# whether a discarded file is written back).
type Plan is Data:
  PRefuse{why: UWhy}
  PReplay{refs: List<&2, Restore>, head: Maybe<&2, HRest>, effect: Effect, stash: Maybe<&2, Maybe<&2, Nat>>, discard: Bool}

def is_untouched(e: Effect) -> Bool:
  match e:
    case EUntouched{}:
      True{}
    case _:
      False{}

def is_restore_bytes(e: Effect) -> Bool:
  match e:
    case ERestoreBytes{}:
      True{}
    case _:
      False{}

def why_eq(a: Why, b: Why) -> Bool:
  match a b:
    case WPush{} WPush{}:
      True{}
    case WStashRewroteFiles{} WStashRewroteFiles{}:
      True{}
    case WStashNotOnTop{} WStashNotOnTop{}:
      True{}
    case WPull{} WPull{}:
      True{}
    case WMergeConcluded{} WMergeConcluded{}:
      True{}
    case WContinued{} WContinued{}:
      True{}
    case _ _:
      False{}

def rvb_eq(a: Rvb, b: Rvb) -> Bool:
  match a b:
    case RYes{} RYes{}:
      True{}
    case RNo{x} RNo{y}:
      why_eq(x, y)
    case _ _:
      False{}

# crates/core/src/undo.rs Reversal::reversible.
def reversible_of(r: Reverse) -> Rvb:
  match r:
    case VNever{w}:
      RNo{w}
    case VStashKept{_}:
      RNo{WStashNotOnTop{}}
    case VRefs{}:
      RYes{}
    case VStashStore{_}:
      RYes{}
    case VDiscard{}:
      RYes{}

def RefV.name(+r: RefV) -> Nat:
  match r:
    case RefV{n, _}:
      n

def names(xs: List<&2, RefV>) -> List<&2, Nat>:
  match xs:
    case Nil{}:
      []
    case Con{RefV{n, _}, t}:
      n <> names(t)

def ref_mismatch.step(same: Bool, +n: Nat, rest: Maybe<&2, Nat>) -> Maybe<&2, Nat>:
  match same:
    case False{}:
      Some{n}
    case True{}:
      rest

# crates/core/src/undo.rs ref_mismatch: the first position where `after`
# does not name the ref `before` names (one list longer counts), answered
# with the name `plan` reports (`before`'s, else `after`'s).
def ref_mismatch(before: List<&2, RefV>, after: List<&2, RefV>) -> Maybe<&2, Nat>:
  match before after:
    case Nil{} Nil{}:
      None{}
    case Con{RefV{n, _}, _} Nil{}:
      Some{n}
    case Nil{} Con{RefV{n, _}, _}:
      Some{n}
    case Con{RefV{+n, _}, bt} Con{RefV{+m, _}, at}:
      ref_mismatch.step(Nat.is_eq(n, m), n, ref_mismatch(bt, at))

# The recorded value of `name` among the point's refs (`find`, `and_then`).
def recorded(+name: Nat, xs: List<&2, RefV>) -> Maybe<&2, Nat>:
  ref_value(name, xs)

def head_restore.branch(same: Bool, +n: Nat) -> HRest:
  match same:
    case True{}:
      HRSymbolic{n}
    case False{}:
      HRBranch{n}

def head_restore.moved(ph: HTarget, +before: List<&2, RefV>, +o: Obs) -> Maybe<&2, HRest>:
  match ph:
    case TDetached{}:
      Maybe.map(&2, Nat, HRest, x => HRDetached{x}, recorded(0n, before))
    case TBranch{+n}:
      Some{head_restore.branch(mnat_eq(recorded(branch_ref(n), before), head_oid(Obs.head(o))), n)}

def head_restore.go(same: Bool, +ph: HTarget, +before: List<&2, RefV>, +o: Obs) -> Maybe<&2, HRest>:
  match same:
    case True{}:
      None{}
    case False{}:
      head_restore.moved(ph, before, o)

# crates/core/src/undo.rs head_restore: nothing when the operation left
# HEAD's target alone; else back to the recorded detached commit, or to the
# old branch (symbolic-ref when HEAD's commit is that branch's recorded
# value, a switch otherwise).
def head_restore(+ph: HTarget, +ah: HTarget, +before: List<&2, RefV>, +o: Obs) -> Maybe<&2, HRest>:
  head_restore.go(ht_eq(ah, ph), ph, before, o)

def is_some_hr(m: Maybe<&2, HRest>) -> Bool:
  match m:
    case None{}:
      False{}
    case Some{_}:
      True{}

type ULoop is Data:
  LMoved{name: Nat}
  LDone{refs: List<&2, Restore>}

def refs_loop.keep(rest: ULoop, skip: Bool, r: Restore) -> ULoop:
  match rest:
    case LMoved{n}:
      LMoved{n}
    case LDone{rs}:
      match skip:
        case True{}:
          LDone{rs}
        case False{}:
          LDone{r <> rs}

def refs_loop.step(same: Bool, +skip: Bool, +n: Nat, +now: Maybe<&2, Nat>, +back: Maybe<&2, Nat>, rest: ULoop) -> ULoop:
  match same:
    case False{}:
      LMoved{n}
    case True{}:
      refs_loop.keep(rest, skip, Restore{n, now, back})

# crates/core/src/undo.rs plan, the loop over `point.refs` zipped with
# `after_refs`, in order: a ref not where the operation left it refuses;
# `HEAD` is skipped when `head` puts it back; every other ref is restored
# from its current value to its recorded one.
def refs_loop(before: List<&2, RefV>, after: List<&2, RefV>, +head_some: Bool, +o: Obs) -> ULoop:
  match before after:
    case Con{RefV{+n, +b}, bt} Con{RefV{_, +a}, at}:
      refs_loop.step(mnat_eq(current_value(n, o), a), Bool.and(head_some, Nat.is_eq(n, 0n)), n, current_value(n, o), b, refs_loop(bt, at, head_some, o))
    case _ _:
      LDone{[]}

# The checks between the discard branch and the loop, in order: HEAD's
# target is the one the operation left; a moved HEAD whose old place was
# not recorded refuses; an index-bytes restore cannot move HEAD.
def head_gates.bytes(bad: Bool) -> Maybe<&2, UWhy>:
  match bad:
    case True{}:
      Some{UChangedHead{}}
    case False{}:
      None{}

def head_gates.unrecorded(bad: Bool, +bytes_bad: Bool) -> Maybe<&2, UWhy>:
  match bad:
    case True{}:
      Some{UChangedHead{}}
    case False{}:
      head_gates.bytes(bytes_bad)

def head_gates.go(same: Bool, +unrecorded: Bool, +bytes_bad: Bool) -> Maybe<&2, UWhy>:
  match same:
    case False{}:
      Some{UChangedHead{}}
    case True{}:
      head_gates.unrecorded(unrecorded, bytes_bad)

# The checks between the discard branch and the loop, in order: HEAD's
# target is the one the operation left; a moved HEAD whose old place was
# not recorded refuses; an index-bytes restore cannot move HEAD.
def head_gates(+ph: HTarget, +ah: HTarget, +eff: Effect, +hr: Maybe<&2, HRest>, +o: Obs) -> Maybe<&2, UWhy>:
  head_gates.go(ht_eq(head_target(Obs.head(o)), ah), Bool.and(Bool.not(is_some_hr(hr)), Bool.not(ht_eq(ah, ph))), Bool.and(is_restore_bytes(eff), is_some_hr(hr)))

def plan.index(ok: Bool, +rs: List<&2, Restore>, +hr: Maybe<&2, HRest>, +eff: Effect) -> Plan:
  match ok:
    case False{}:
      PRefuse{UChangedIndex{}}
    case True{}:
      PReplay{rs, hr, eff, None{}, False{}}

# `if index_effect != Untouched && disk.index != after_index` -> Index.
def plan.fin(gate: Maybe<&2, UWhy>, loop: ULoop, +index_same: Bool, +hr: Maybe<&2, HRest>, +eff: Effect) -> Plan:
  match gate:
    case Some{w}:
      PRefuse{w}
    case None{}:
      match loop:
        case LMoved{n}:
          PRefuse{UChangedRef{n}}
        case LDone{rs}:
          plan.index(Bool.or(is_untouched(eff), index_same), rs, hr, eff)

# The refs path of plan, after the phase and discard branches.
def plan.main(+e: UEntry, +o: Obs) -> Plan:
  match e:
    case UEntry{+ph, +bf, +af, +ai, +ah, +eff, _, _}:
      +hr = head_restore(ph, ah, bf, o)
      plan.fin(head_gates(ph, ah, eff, hr, o), refs_loop(bf, af, is_some_hr(hr), o), id_eq(index_id(Obs.index(o)), index_id(ai)), hr, eff)

def plan_stash_store.go(same: Bool, +now: Maybe<&2, Nat>) -> Plan:
  match same:
    case False{}:
      PRefuse{UChangedRef{1n}}
    case True{}:
      PReplay{[], None{}, EUntouched{}, Some{now}, False{}}

# crates/core/src/undo.rs plan_stash_store: only refs/stash must be as the
# drop left it; the replay stores the stash on top of `now`.
def plan_stash_store(+after: List<&2, RefV>, +o: Obs) -> Plan:
  plan_stash_store.go(mnat_eq(current_value(1n, o), recorded(1n, after)), current_value(1n, o))

def plan.discard(+rev: Reverse, +e: UEntry, +o: Obs) -> Plan:
  match rev:
    case VDiscard{}:
      PReplay{[], None{}, EUntouched{}, None{}, True{}}
    case _:
      plan.main(e, o)

def plan.phase(clean: Bool, +rev: Reverse, +e: UEntry, +o: Obs) -> Plan:
  match clean:
    case False{}:
      PRefuse{UBusy{}}
    case True{}:
      plan.discard(rev, e, o)

def plan.rev(+rev: Reverse, +e: UEntry, +o: Obs) -> Plan:
  match rev:
    case VStashStore{_}:
      match e:
        case UEntry{_, _, +af, _, _, _, _, _}:
          plan_stash_store(af, o)
    case _:
      plan.phase(is_clean(Obs.phase(o)), rev, e, o)

def plan.mismatch(m: Maybe<&2, Nat>, +e: UEntry, +o: Obs) -> Plan:
  match m:
    case Some{n}:
      PRefuse{UChangedRef{n}}
    case None{}:
      match e:
        case UEntry{_, _, _, _, _, _, +rev, _}:
          plan.rev(rev, e, o)

def plan.top(+e: UEntry, +o: Obs) -> Plan:
  match e:
    case UEntry{_, +bf, +af, _, _, _, _, rv}:
      match rv:
        case RNo{w}:
          PRefuse{UNotUndoable{w}}
        case RYes{}:
          plan.mismatch(ref_mismatch(bf, af), e, o)

# crates/core/src/undo.rs plan (UndoStack::top: the newest entry, None when
# the stack is empty), against the observation.
def undo_plan(top: Maybe<&2, UEntry>, +o: Obs) -> Plan:
  match top:
    case None{}:
      PRefuse{UNothing{}}
    case Some{e}:
      plan.top(e, o)

# ---------------------------------------------------------------- R03b

# A discarded file to write back: what the discard left, what is there now.
type DiscardAt is Data:
  NoDiscard{}
  DiscardAt{after: WFile, found: WFile}

def restore_ok.go(rs: List<&2, Restore>, +o: Obs) -> Bool:
  match rs:
    case Nil{}:
      True{}
    case Con{Restore{+n, e, _}, t}:
      Bool.and(mnat_eq(current_value(n, o), e), restore_ok.go(t, o))

# `update-ref --no-deref` verify/CAS: every ref holds its `expect`.
def restore_ok(+rs: List<&2, Restore>, +o: Obs, +k: Code) -> Chk:
  when(restore_ok.go(rs, o), k)

def stash_top(xs: List<&2, Nat>) -> Maybe<&2, Nat>:
  match xs:
    case Nil{}:
      None{}
    case Con{x, _}:
      Some{x}

def replay.refs(+rs: List<&2, Restore>, +hr: Maybe<&2, HRest>, +o: Obs) -> List<&2, Chk>:
  match hr:
    case Some{_}:
      [restore_ok(rs, o, XHead{}), restore_ok(rs, o, XCas{})]
    case None{}:
      [restore_ok(rs, o, XCas{})]

def replay.acquire(+eh: Head, +ei: Index, +o: Obs) -> Chk:
  relabel(first(acquire(eh, ei, o)), XAcquire{})

# replay_outcome after the stash and discard branches.
def replay.index(+eff: Effect, +rs: List<&2, Restore>, +hr: Maybe<&2, HRest>, +eh: Head, +ei: Index, +flags: Bool, +o: Obs) -> List<&2, Chk>:
  match eff:
    case ERestoreBytes{}:
      [replay.acquire(eh, ei, o)]
    case ERewritesTree{}:
      Con{when(Bool.not(flags), XFlags{}), replay.refs(rs, hr, o)}
    case ERewrites{}:
      match hr:
        case None{}:
          Con{replay.acquire(eh, ei, o), replay.refs(rs, hr, o)}
        case Some{_}:
          replay.refs(rs, hr, o)
    case EUntouched{}:
      replay.refs(rs, hr, o)

def replay.branch(+st: Maybe<&2, Maybe<&2, Nat>>, +d: DiscardAt, +eff: Effect, +rs: List<&2, Restore>, +hr: Maybe<&2, HRest>, +eh: Head, +ei: Index, +flags: Bool, +o: Obs) -> List<&2, Chk>:
  match st:
    case Some{+top}:
      [when(mnat_eq(stash_top(Obs.stash(o)), top), XStash{})]
    case None{}:
      match d:
        case DiscardAt{+af, +fd}:
          [replay.acquire(eh, ei, o), when(file_eq(fd, af), XDiscard{})]
        case NoDiscard{}:
          replay.index(eff, rs, hr, eh, ei, flags, o)

# crates/shell/src/undo.rs replay_outcome, in order: precondition::check;
# a stash goes back (restore_stash: the top is `expect_top`); a discard
# goes back (acquire, then restore_discard: the file is what the discard
# left); RestoreBytes (restore_index_bytes: acquire); RewritesTree refuses
# with `Expected` while an entry has ITA/skip-worktree/assume-unchanged
# (tree_can_hold_the_index); Rewrites without a HEAD move takes the lock;
# with a HEAD move every ref is verified first; the ref transaction is a
# CAS on every `expect`. A git that then refuses the checkout is git's
# verdict, not a precondition.
def replay_checks(+rs: List<&2, Restore>, +hr: Maybe<&2, HRest>, +eff: Effect, +eh: Head, +ei: Index, +st: Maybe<&2, Maybe<&2, Nat>>, +d: DiscardAt, +flags: Bool, +o: Obs) -> List<&2, Chk>:
  Con{relabel(first(check(eh, ei, o)), XCheck{}), replay.branch(st, d, eff, rs, hr, eh, ei, flags, o)}

def undo_replay(+rs: List<&2, Restore>, +hr: Maybe<&2, HRest>, +eff: Effect, +eh: Head, +ei: Index, +st: Maybe<&2, Maybe<&2, Nat>>, +d: DiscardAt, +flags: Bool, +o: Obs) -> Chk:
  first(replay_checks(rs, hr, eff, eh, ei, st, d, flags, o))

# ---------------------------------------------------------------- R03d

# The index the app itself moved on to when the undone operation started on
# the one the next point left, by the undone operation's index effect.
def next_after_index.moved(e: Effect, left: Index, after: Index, now: Index) -> Index:
  match e:
    case ERewrites{}:
      left
    case ERestoreBytes{}:
      left
    case EUntouched{}:
      after
    case ERewritesTree{}:
      now

# crates/core/src/undo.rs next_after_index, called by step.rs settle_undo
# (Rewinding): the index the next undo point expects after an undo. `before`
# and `after` are the index around the undone operation, `left` the one the
# next point expects so far, `now` the first one read after the undo.
def next_after_index(e: Effect, before: Index, +left: Index, after: Index, now: Index) -> Index:
  Bool.pick(Index, id_eq(index_id(before), index_id(left)), next_after_index.moved(e, left, after, now), left)

# ---------------------------------------------------------------- R03c

def names_match(before: List<&2, RefV>, after: List<&2, RefV>) -> Bool:
  Maybe.is_none(&2, Nat, ref_mismatch(before, after))

# crates/core/src/undo.rs UndoEntry::well_formed (what undo_codec::decode
# accepts): after_refs name the recorded refs in order; `reversible` is
# what the reversal implies; an index-bytes restore records no ref and no
# HEAD move.
def entry_ok(e: UEntry) -> Bool:
  match e:
    case UEntry{ph, +bf, af, _, ah, eff, rev, rv}:
      Bool.and(names_match(bf, af), Bool.and(rvb_eq(rv, reversible_of(rev)), Bool.not(Bool.and(is_restore_bytes(eff), Bool.or(Bool.not(List.is_empty(&2, RefV, bf)), Bool.not(ht_eq(ph, ah)))))))

# ================================================================ R04

# crates/core/src/ops.rs OpOutcome, as the shell reports it.
type Report is Data:
  RSucceeded{}
  RCancelled{}
  RFailed{}

def stopped_report(landed: Bool) -> Report:
  match landed:
    case True{}:
      RSucceeded{}
    case False{}:
      RCancelled{}

def classified(success: Bool) -> Report:
  match success:
    case True{}:
      RSucceeded{}
    case False{}:
      RFailed{}

# crates/shell/src/runner.rs run_one_on (and run_commit, which returns its
# outcome): git stopped by a kill or a refused prompt (`stopped`) and not
# successful -> `landed()` decides Succeeded or Cancelled; otherwise the
# classifier: Succeeded on success, else Failed. `success` is git's exit as
# the classifier reads it (a stash save with nothing to save is a failure).
# `landed` is runner.rs `landed` (per kind; unreadable disk reads as true).
def shell_report(success: Bool, +stopped: Bool, +landed: Bool) -> Report:
  match success:
    case True{}:
      RSucceeded{}
    case False{}:
      match stopped:
        case True{}:
          stopped_report(landed)
        case False{}:
          RFailed{}

def is_succeeded(r: Report) -> Bool:
  match r:
    case RSucceeded{}:
      True{}
    case _:
      False{}

# crates/core/src/undo.rs UndoPending when OpFinished arrives.
type Pend is Data:
  PRecording{}
  PTaken{}
  PReplaying{}
  POther{}

# What finish_undo makes of it.
type Fin is Data:
  FSettle{}
  FPrune{}
  FRewind{}
  FRestore{}
  FKeep{}

def finish.taken(ok: Bool) -> Fin:
  match ok:
    case True{}:
      FSettle{}
    case False{}:
      FPrune{}

def finish.replaying(is_undo: Bool, +succeeded: Bool) -> Fin:
  match is_undo:
    case False{}:
      FKeep{}
    case True{}:
      match succeeded:
        case True{}:
          FRewind{}
        case False{}:
          FRestore{}

# crates/core/src/step.rs finish_undo, its match in order:
# (Taken, request, true) if takes_undo_point -> Settling;
# (Replaying, Undo, true) -> prune the undone entry, Rewinding;
# (Replaying, Undo, false) -> the entry goes back;
# (Recording | Taken, _, _) -> prune the point; anything else stays.
def finish_undo(p: Pend, +is_undo: Bool, +takes_point: Bool, +succeeded: Bool) -> Fin:
  match p:
    case PTaken{}:
      finish.taken(Bool.and(succeeded, takes_point))
    case PReplaying{}:
      finish.replaying(is_undo, succeeded)
    case PRecording{}:
      FPrune{}
    case POther{}:
      FKeep{}

# ================================================================ R05a

# crates/core/src/state.rs Refusal::Conflict(ConflictRefusal), the ones a
# control can answer.
type CWhy is Data:
  CNotInProgress{}
  CPhaseChanged{}
  CUnresolved{remaining: Nat}
  CStagedChanges{}
  CSkipNotAvailable{}

type Ctl is Data:
  CtlPass{}
  CtlRefuse{why: CWhy}

type Control is Data:
  KContinue{}
  KSkip{}
  KAbort{}

def check_operation.found(same: Bool) -> Ctl:
  match same:
    case True{}:
      CtlPass{}
    case False{}:
      CtlRefuse{CPhaseChanged{}}

# crates/core/src/conflict.rs check_operation: something must be paused,
# and it must be the operation the user saw (step and origin included).
def check_operation(found: Maybe<&2, Op>, +expected: Op) -> Ctl:
  match found:
    case None{}:
      CtlRefuse{CNotInProgress{}}
    case Some{f}:
      check_operation.found(op_eq(f, expected))

def is_rebase(op: Op) -> Bool:
  match op:
    case ORebase{_, _, _}:
      True{}
    case _:
      False{}

def gate.zero(no_commit_staged: Bool) -> Ctl:
  match no_commit_staged:
    case True{}:
      CtlRefuse{CStagedChanges{}}
    case False{}:
      CtlPass{}

# crates/core/src/conflict.rs continue_gate (with the phase paused):
# unresolved files block; with none, staged changes at a rebase stop with no
# commit waiting refuse; else Ready.
def continue_gate(+unresolved: Nat, +no_commit_staged: Bool) -> Ctl:
  match unresolved:
    case 0n:
      gate.zero(no_commit_staged)
    case 1n+_:
      CtlRefuse{CUnresolved{unresolved}}

def can_skip(op: Op) -> Bool:
  is_seq_op(op)

def control.after(c: Control, +expected: Op, +p: Phase) -> Ctl:
  match c:
    case KAbort{}:
      CtlPass{}
    case KSkip{}:
      Bool.pick(Ctl, can_skip(expected), CtlPass{}, CtlRefuse{CSkipNotAvailable{}})
    case KContinue{}:
      match p:
        case PPaused{op, +n, +st}:
          continue_gate(n, Bool.and(is_rebase(op), st))
        case _:
          CtlRefuse{CNotInProgress{}}

def control.checked(first: Ctl, +c: Control, +expected: Op, +p: Phase) -> Ctl:
  match first:
    case CtlRefuse{w}:
      CtlRefuse{w}
    case CtlPass{}:
      control.after(c, expected, p)

# crates/core/src/conflict.rs plan_continue, plan_skip, plan_abort, as
# dispatch calls them on the fresh snapshot: check_operation first, then
# continue_gate (continue) or can_skip (skip); abort needs nothing else.
def plan_control(+c: Control, +expected: Op, +p: Phase) -> Ctl:
  control.checked(check_operation(phase_op(p), expected), c, expected, p)

# ================================================================ R06

type PushReq is Data:
  PRNotRead{}
  PRNoBranch{}
  PRNoRemoteValue{}
  PREnqueue{lease: Maybe<&2, Nat>}

def request_push.lease(force: Bool, tracking: Maybe<&2, Nat>) -> PushReq:
  match force:
    case False{}:
      PREnqueue{None{}}
    case True{}:
      match tracking:
        case None{}:
          PRNoRemoteValue{}
        case Some{o}:
          PREnqueue{Some{o}}

def request_push.head(h: Head, +force: Bool, +tracking: Maybe<&2, Nat>) -> PushReq:
  match h:
    case HBranch{_, _}:
      request_push.lease(force, tracking)
    case HDetached{_}:
      PRNoBranch{}
    case HUnborn{_}:
      PRNoBranch{}

# crates/core/src/step.rs request_push, on the event, against the snapshot:
# checked_out (no snapshot -> NotRead, HEAD not on a branch -> NoBranch);
# a force push leases the tracking ref's snapshot value (absent ->
# NoRemoteValue); a plain push has no lease.
def request_push(read: Bool, +h: Head, +force: Bool, +tracking: Maybe<&2, Nat>) -> PushReq:
  match read:
    case False{}:
      PRNotRead{}
    case True{}:
      request_push.head(h, force, tracking)

type PushRun is Data:
  PDBranchChanged{}
  PDRepoBusy{}
  PDRun{}

def still_on(+branch: Nat, h: Head) -> Bool:
  match h:
    case HBranch{n, _}:
      Nat.is_eq(n, branch)
    case _:
      False{}

def dispatch_push.phase(ok: Bool) -> PushRun:
  match ok:
    case True{}:
      PDRun{}
    case False{}:
      PDRepoBusy{}

def dispatch_push.go(on: Bool, +p: Phase) -> PushRun:
  match on:
    case False{}:
      PDBranchChanged{}
    case True{}:
      dispatch_push.phase(allows_local_writes(p))

# crates/core/src/step.rs dispatch, WriteRequest::Push: still_on (HEAD is
# the branch that was checked out) then Phase::allows_local_writes.
def dispatch_push(+branch: Nat, +h: Head, +p: Phase) -> PushRun:
  dispatch_push.go(still_on(branch, h), p)

# One argv element of a push. Names are interned, so the element that holds
# one is kept apart: the runner matches it against the app's bytes.
type Arg is Data:
  ALit{bytes: List<&2, Nat>}
  ALease{ref: Nat, oid: Nat}
  ARemote{}
  ASpec{local: Nat, to: Nat}

# crates/core/src/ops.rs Lease: the remote ref and the value it must hold.
type Lease is Data:
  Lease{ref: Nat, oid: Nat}

def str.go(s: String) -> List<&2, Nat>:
  match s:
    case SNil{}:
      []
    case SCon{Chr{c}, t}:
      U32.to_nat(c) <> str.go(t)

# A literal's bytes (ASCII).
def str(s: String) -> List<&2, Nat>:
  str.go(s)

# crates/shell/src/git.rs GLOBAL_ARGS.
def global_args() -> List<&2, Arg>:
  [ALit{str("-c")}, ALit{str("core.quotepath=false")}, ALit{str("-c")}, ALit{str("color.ui=false")}]

def push_argv.lease(lease: Maybe<&2, Lease>) -> List<&2, Arg>:
  match lease:
    case None{}:
      []
    case Some{Lease{r, o}}:
      [ALease{r, o}]

def push_argv.upstream(set_upstream: Bool) -> List<&2, Arg>:
  match set_upstream:
    case True{}:
      [ALit{str("--set-upstream")}]
    case False{}:
      []

# crates/shell/src/git.rs invocation, GitArgs::Push: global args, `push
# --progress`, `--force-with-lease=<remote ref>:<oid>` when leased,
# `--set-upstream` when asked, `--`, the remote, and the refspec
# `refs/heads/<local>:refs/heads/<to>` (never `+`).
def push_argv(+local: Nat, +to: Nat, lease: Maybe<&2, Lease>, set_upstream: Bool) -> List<&2, Arg>:
  List.append(&2, Arg, global_args(), List.append(&2, Arg, [ALit{str("push")}, ALit{str("--progress")}], List.append(&2, Arg, push_argv.lease(lease), List.append(&2, Arg, push_argv.upstream(set_upstream), [ALit{str("--")}, ARemote{}, ASpec{local, to}]))))

# ================================================================ R10

# crates/core/src/ops.rs WriteRequest, declaration order; CreateBranch is
# split by `switch` (it decides may_kill). Wire numbers: 0.. in this order.
type WReq is Data:
  QCommit{}
  QUndo{}
  QInteractiveRebase{}
  QStage{}
  QUnstage{}
  QDiscard{}
  QFile{}
  QFiles{}
  QCreateBranch{}
  QCreateBranchSwitch{}
  QSwitchBranch{}
  QRenameBranch{}
  QDeleteBranch{}
  QCreateTag{}
  QDeleteTag{}
  QPushTag{}
  QDeleteRemoteTag{}
  QStashSave{}
  QStashApply{}
  QStashPop{}
  QStashDrop{}
  QFetch{}
  QPull{}
  QPush{}
  QSetUpstream{}
  QResolveFile{}
  QContinue{}
  QSkip{}
  QAbort{}
  QCherryPick{}
  QRevert{}
  QReset{}
  QWorktreeAdd{}
  QWorktreeRemove{}
  QSubmodule{}
  QLfsPull{}
  QCheckoutPr{}

# crates/core/src/ops.rs GitArgs, declaration order; CreateBranch split by
# `switch`. Wire numbers: 0.. in this order.
type GArg is Data:
  GAddPaths{}
  GRestoreStagedPaths{}
  GDiscardPath{}
  GCommit{}
  GCreateBranch{}
  GCreateBranchSwitch{}
  GSwitchBranch{}
  GRenameBranch{}
  GDeleteBranch{}
  GCreateTag{}
  GDeleteTag{}
  GPushTag{}
  GDeleteRemoteTag{}
  GStashSave{}
  GStashApply{}
  GStashPop{}
  GStashDrop{}
  GFetch{}
  GPull{}
  GPush{}
  GSetUpstream{}
  GResolveTakeSide{}
  GResolveRemove{}
  GResolveStage{}
  GContinue{}
  GSkip{}
  GAbort{}
  GCherryPick{}
  GRevert{}
  GInteractiveRebase{}
  GGuardedRebase{}
  GReset{}
  GWorktreeAdd{}
  GWorktreeRemove{}
  GSubmodule{}
  GLfsPull{}
  GCheckoutPr{}

# crates/core/src/ops.rs WriteRequest::may_kill.
def may_kill(r: WReq) -> Bool:
  match r:
    case QCommit{}:
      True{}
    case QUndo{}:
      True{}
    case QStage{}:
      True{}
    case QUnstage{}:
      True{}
    case QCreateBranch{}:
      True{}
    case QCreateTag{}:
      True{}
    case QDeleteTag{}:
      True{}
    case QPushTag{}:
      True{}
    case QDeleteRemoteTag{}:
      True{}
    case QFetch{}:
      True{}
    case QPush{}:
      True{}
    case QSetUpstream{}:
      True{}
    case QWorktreeAdd{}:
      True{}
    case QWorktreeRemove{}:
      True{}
    case QSubmodule{}:
      True{}
    case QLfsPull{}:
      True{}
    case QCheckoutPr{}:
      True{}
    case _:
      False{}

# crates/core/src/ops.rs GitArgs::may_kill.
def args_may_kill(a: GArg) -> Bool:
  match a:
    case GCommit{}:
      True{}
    case GCreateBranch{}:
      True{}
    case GCreateTag{}:
      True{}
    case GDeleteTag{}:
      True{}
    case GPushTag{}:
      True{}
    case GDeleteRemoteTag{}:
      True{}
    case GFetch{}:
      True{}
    case GPush{}:
      True{}
    case GSetUpstream{}:
      True{}
    case GWorktreeAdd{}:
      True{}
    case GWorktreeRemove{}:
      True{}
    case GSubmodule{}:
      True{}
    case GLfsPull{}:
      True{}
    case GCheckoutPr{}:
      True{}
    case _:
      False{}

# The GitArgs each request can run with (crates/core/src/step.rs dispatch,
# resume_rebase, conflict.rs plan_resolve). Empty for the requests with no
# GitArgs (Undo, Stage, Unstage, Discard: ReplayUndo and patch commands)
# and for File and Files (left out of the law, see LAWS.bend).
def args_of(r: WReq) -> List<&2, GArg>:
  match r:
    case QCommit{}:
      [GCommit{}]
    case QInteractiveRebase{}:
      [GInteractiveRebase{}]
    case QCreateBranch{}:
      [GCreateBranch{}]
    case QCreateBranchSwitch{}:
      [GCreateBranchSwitch{}]
    case QSwitchBranch{}:
      [GSwitchBranch{}]
    case QRenameBranch{}:
      [GRenameBranch{}]
    case QDeleteBranch{}:
      [GDeleteBranch{}]
    case QCreateTag{}:
      [GCreateTag{}]
    case QDeleteTag{}:
      [GDeleteTag{}]
    case QPushTag{}:
      [GPushTag{}]
    case QDeleteRemoteTag{}:
      [GDeleteRemoteTag{}]
    case QStashSave{}:
      [GStashSave{}]
    case QStashApply{}:
      [GStashApply{}]
    case QStashPop{}:
      [GStashPop{}]
    case QStashDrop{}:
      [GStashDrop{}]
    case QFetch{}:
      [GFetch{}]
    case QPull{}:
      [GPull{}]
    case QPush{}:
      [GPush{}]
    case QSetUpstream{}:
      [GSetUpstream{}]
    case QResolveFile{}:
      [GResolveTakeSide{}, GResolveRemove{}, GResolveStage{}]
    case QContinue{}:
      [GContinue{}, GGuardedRebase{}]
    case QSkip{}:
      [GSkip{}, GGuardedRebase{}]
    case QAbort{}:
      [GAbort{}, GGuardedRebase{}]
    case QCherryPick{}:
      [GCherryPick{}]
    case QRevert{}:
      [GRevert{}]
    case QReset{}:
      [GReset{}]
    case QWorktreeAdd{}:
      [GWorktreeAdd{}]
    case QWorktreeRemove{}:
      [GWorktreeRemove{}]
    case QSubmodule{}:
      [GSubmodule{}]
    case QLfsPull{}:
      [GLfsPull{}]
    case QCheckoutPr{}:
      [GCheckoutPr{}]
    case _:
      []

# The op a cancel names: not running, or running in this phase.
type Running is Data:
  NotRunning{}
  RRunning{}
  RAwaitingAuth{}
  RCancelling{}

type CancelD is Data:
  DSendCancel{}
  DIgnore{}
  DDropQueued{}

def cancel.queued(queued: Bool) -> CancelD:
  match queued:
    case True{}:
      DDropQueued{}
    case False{}:
      DIgnore{}

def cancel.kill(ok: Bool) -> CancelD:
  match ok:
    case True{}:
      DSendCancel{}
    case False{}:
      DIgnore{}

# crates/core/src/step.rs cancel: a running op that may not be killed is
# left alone unless it waits on a credential prompt; one already cancelling
# gets no second CancelOp; a queued op is dropped; anything else is a no-op.
def cancel(run: Running, +queued: Bool, +r: WReq) -> CancelD:
  match run:
    case NotRunning{}:
      cancel.queued(queued)
    case RRunning{}:
      cancel.kill(may_kill(r))
    case RAwaitingAuth{}:
      DSendCancel{}
    case RCancelling{}:
      DIgnore{}
