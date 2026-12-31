# Wire format for the decision conformance tests (F4): the contract between
# the recorder (crates/harness/src/record.rs, Rust encoder) and RUN.bend.
#
# covers: crates/harness/src/record.rs (the encoder this decodes)
# sync: 815faa7
#
# STATUS: layout fixed by the orchestrator; code (LEB128 and frame copied
# from specs/bend/diff/WIRE.bend, typed readers per kind, echo writers) and
# the round-trip law (LAWS.bend/PROOF.bend) by the bend-decisions subagent.
# Changing a layout needs both sides changed in the same commit.
#
# ---------------------------------------------------------------- frame
#
# Same as F3: unsigned LEB128 numbers; frame `73 71 67 70` ("IGCF"),
# version 1, mode, case count, then per case its length and its numbers.
# Modes: 0 = echo (RUN prints the decoded numbers back, as in F3),
#        40 = decision cases (one verdict line per case).
# RUN.bend answers one line per case:
#   `<i> ok`
#   `<i> fail <code>`   the app's decision differs from the reference
#   `<i> pre <code>`    the case breaks this contract (recorder bug)
#
# ---------------------------------------------------------------- values
#
# All observed values are interned per sequence by the recorder: equal
# bytes give equal Nats, different bytes different Nats (tested in Rust).
# Ref names: 0 = HEAD, 1 = refs/stash, 2.. = other full ref names.
# Branch names (b) are interned in their own table, 0.. .
#
#   Bool    0 = false | 1 = true
#   MNat    0 = None | 1 x
#   Head    0 b o = Branch{name, oid} | 1 o = Detached | 2 b = Unborn
#   HTarget 0 b = Branch | 1 = Detached
#   Index   0 = Absent | 1 body skip     body = interned bytes of .git/index
#                                        before the trailer; skip = trailer
#                                        is all zero (index.skipHash)
#   Refs    n, then n times: name MNat   (sorted by name, no duplicates)
#   File    0 = Absent | 1 bytes mode    mode 0 = 100644, 1 = 100755,
#                                        2 = symlink (bytes = link target)
#   Stash   n, then n oids, top first (stash@{0} first)
#   Origin  0 = None | 1 MNat(b) tip | 2 = unreadable markers
#   Op      0 Merge | 1 Rebase step total Origin | 2 Apply step total
#           | 3 CherryPick | 4 Revert
#   Phase   0 Clean | 1 Bisecting | 2 Paused Op unresolved staged
#                                   (unresolved: Nat count of unresolved
#                                   files; staged: Bool, tracked changes
#                                   staged beyond the conflict resolution)
#   Obs     lock:Bool head:Head index:Index phase:Phase refs:Refs stash:Stash
#           One observation of the app repo by the recorder (git CLI and
#           fs, never the app's state), taken at the decision point.
#   Class   0 Refused (Failed(PreconditionChanged), disk unchanged)
#           | 1 RefusedFlags (Failed(Expected) from RewritesTree)
#           | 2 Ran
#   Why     0 Push | 1 StashRewroteFiles | 2 StashNotOnTop | 3 Pull
#           | 4 MergeConcluded | 5 Continued        (core Irreversible)
#   Effect  0 Rewrites | 1 RestoreBytes | 2 Untouched | 3 RewritesTree
#   Reverse 0 Refs | 1 StashStore oid | 2 StashKept oid | 3 Never Why
#           | 4 Discard
#   UEntry  point_head:HTarget before:Refs after:Refs after_index:Index
#           after_head:HTarget effect:Effect reverse:Reverse
#           reversible:(0 Yes | 1 No Why)
#           Names from the app's entry, values from observation (test 5).
#   HRest   0 = None | 1 b Symbolic | 2 b Branch | 3 o Detached
#   Restore n, then n times: name expect:MNat restore:MNat
#
# ---------------------------------------------------------------- cases
#
# First number of each case is its kind. Every layout ends with the app's
# decision; everything before it is observed input.
#
# 1  R02   a:Index b:Index app_same:Bool
#          app_same = (precondition::index_id(a) == index_id(b)) on saved
#          byte copies of the two files.
# 2  R01   class expect_head:Head expect_index:Index expected_refs:Refs
#          stash:(0 | 1 index oid) discard:(0 | 1 expect:File found:File)
#          rebase:(0 none | 1 Interactive | 2 Guarded Op | 3 Control Op)
#          obs:Obs app:Class
#          class (from GitArgs, mapping in record.rs, `match` without `_`):
#            0 Plain        check, refs, stash, rebase, per-kind
#            1 Staging      AddPaths/RestoreStagedPaths (acquire_index,
#                           still_holds)
#            2 Discard      DiscardPath (expect file vs found file)
#            3 Commit       run_commit (acquire)
#            4 Sequencer    run_one_on (check re-run)
#            5 PatchIndex   ApplyPatchToIndex
#            6 PatchWorktree ApplyPatchToWorktree
#          The precise order per class is the reference's job (REF.bend,
#          from GitRunner::execute and the runners); obs is taken after any
#          outside disturbance, right before the command reaches the shell.
# 3  SNAP  expect_head:Head expect_index:Index expected_refs:Refs obs:Obs
#          app:(0 refused | 1 snapshotted)
# 4  R03a  entry:(0 | 1 UEntry) obs:Obs
#          app:(0 Refuse reason | 1 Replay refs:Restore head:HRest
#               effect:Effect stash:(0 | 1 expect_top:MNat) discard:Bool)
#          reason: 0 NothingToUndo | 1 NotUndoable Why | 2 ChangedRef name
#                  | 3 ChangedHead | 4 ChangedIndex | 5 RepoBusy
# 5  R03b  refs:Restore head:HRest effect:Effect expect_head:Head
#          expect_index:Index stash:(0 | 1 expect_top:MNat)
#          discard:(0 | 1 after:File found:File)
#          index_only_flags:Bool (ITA/skip-worktree/assume-unchanged entry
#          in the index, from `ls-files --stage --debug`)
#          obs:Obs app:Class
# 6  R03c  entry:UEntry app_ok:Bool  (undo_codec::decode accepted it)
# 7  R04   cancel_sent:Bool landed:Bool conflicted:Bool report:(0 Succeeded
#          | 1 Cancelled | 2 Failed) pending:(0 Recording | 1 Taken
#          | 2 Replaying | 3 other) app:(0 Settle | 1 Prune | 2 Rewind
#          | 3 Restore | 4 Keep)
#          report is the shell's OpOutcome, app the core's finish_undo.
#          conflicted is true when disk shows a paused operation or unmerged
#          index entries (DECISIONS.md 2026-12-04). Failed && !cancel_sent
#          && landed && !conflicted is the named assumption
#          git_failure_is_atomic: RUN reports it as `fail R04b:atomic`.
# 8  R05a  control:(0 continue | 1 skip | 2 abort) expected:Op obs:Obs
#          app:(0 Pass | 1 Refuse reason)
#          reason: 0 NotInProgress | 1 PhaseChanged | 2 Unresolved n
#                  | 3 StagedChanges | 4 SkipNotAvailable
# 9  R06a  read:Bool head:Head tracking:MNat force:Bool
#          app:(0 Refuse (0 NotRead | 1 NoBranch | 2 NoRemoteValue)
#               | 1 Enqueue lease:MNat)
# 10 R06b  branch:b head:Head phase:Phase
#          app:(0 Refuse (0 BranchChanged | 1 RepoBusy) | 1 Run)
# 11 R06c  local:b to:b lease:(0 | 1 ref oid) set_upstream:Bool
#          argv: n, then n strings, each as length and bytes
#          (shell::git::invocation of the app's GitArgs::Push)
# 12 R10   request:Nat args:MNat running:(0 none | 1 Running
#          | 2 AwaitingAuth | 3 Cancelling) queued:Bool
#          app_may_kill:Bool app_args_may_kill:MNat(Bool)
#          app:(0 SendCancel | 1 Ignore | 2 DropQueued)
#          request/args: closed enums of WriteRequest / GitArgs kinds,
#          numbered in record.rs and REF.bend in the same order (the
#          NonAtomic list is part of the law).
# 13 R03d  effect:Effect before:Index left:Index after:Index now:Index
#          app:Index
#          An undo ran and another point is below it. effect, before and
#          after belong to the undone operation; left is the index the next
#          point expected, now the first one read after the undo, app the
#          one the next point expects from then on (the observed index its
#          id names).
# 15 L15   the F3 diff Case7 layout (crates/diff/tests/conformance.rs),
#          checked with specs/bend/diff/REF.bend `expected`.
#
# ---------------------------------------------------------------- codes
#
# `fail` codes name the function and the first refusal:
#   R02 | R01a:lock | R01b:head | R01b:index | R01c | R01d | R01e:refs
#   | R01e:stash | R01e:file | R05b:<step|origin-unreadable|origin|tip
#   |patch|busy> | SNAP | R03a:<reason> | R03b:<check|stash|discard
#   |head|flags|acquire|cas> | R03c | R03d | R04a | R04b | R04b:atomic | R05a
#   | R06a | R06b | R06c | R10 | L15
# with `:accept` appended when the app ran where the reference refused,
# e.g. `fail R01a:lock` = the app ran with index.lock held.
#
# ---------------------------------------------------------------- notes (bend-decisions)
#
# Readings this side relies on; each is a question for the recorder side
# (record.rs), not a silent change of the layout above:
# - PROPOSED: ref name of local branch b = 2 + 2b (refs/heads/<b>); other
#   refs take odd numbers from 3. REF.bend `branch_ref` needs it for
#   undo::head_restore (Symbolic vs Branch) and rebase::check's tip; the
#   layout has no other way to tie a branch to its ref.
# - Origin 0 and 2 are both Rust's `None` (equal to each other).
# - Phase `staged` is continue_gate's test: the stop has no commit waiting
#   (RebasePause::NoCommit) and something is staged.
# - R01 class 1 (Staging): the code takes `acquire` (HEAD and index) and
#   `verify`, not acquire_index/still_holds (staging.rs write_paths);
#   REF.bend follows the code. The copy the snapshot saved (discard) and
#   whether `index.lock` is still our file are not on the wire.
# - R04: `success` and `takes_undo_point` are not on the wire. RUN accepts a
#   report when some `stopped <= cancel_sent` and `success` give it, and
#   takes `takes_undo_point` true for Taken and the request to be Undo for
#   Replaying (dispatch sets them only that way). Failed with landed is
#   `R04b:atomic` whether or not a cancel was sent (Failed means git was not
#   stopped). Recording with Succeeded is `R04b:recording` (see LAWS.bend).
# - R10 numbering: WriteRequest and GitArgs in declaration order from 0,
#   CreateBranch split into switch false then switch true (37 numbers
#   each); REF.bend WReq and GArg list them.
# - Codes beyond the list: `<fn>:refuse` when the app refused where the
#   reference passes, `<code>:flags` when the classes differ the other way,
#   `R06c:argv` for a push argv that is not the expected shape.
#
import Base
import ./REF.bend as R
import ../diff/WIRE.bend as DW

# ================================================================ LEB128

def mul128(n: Nat) -> Nat:
  match n:
    case 0n:
      0n
    case 1n+p:
      128n+mul128(p)

# Base-128 digits, low first.
def from_digits(ds: List<&2, Nat>) -> Nat:
  match ds:
    case Nil{}:
      0n
    case Con{d, t}:
      Nat.add(d, mul128(from_digits(t)))

def inc.step(top: Bool, +d: Nat, +t: List<&2, Nat>, rec: List<&2, Nat>) -> List<&2, Nat>:
  match top:
    case True{}:
      0n <> rec
    case False{}:
      (1n+d) <> t

def inc(ds: List<&2, Nat>) -> List<&2, Nat>:
  match ds:
    case Nil{}:
      [1n]
    case Con{+d, +t}:
      inc.step(Nat.is_eq(d, 127n), d, t, inc(t))

def digits(n: Nat) -> List<&2, Nat>:
  match n:
    case 0n:
      []
    case 1n+p:
      inc(digits(p))

# Every digit but the last carries the continuation bit.
def enc_digits(ds: List<&2, Nat>) -> List<&2, Nat>:
  match ds:
    case Nil{}:
      [0n]
    case Con{d, t}:
      match t:
        case Nil{}:
          [d]
        case Con{d2, t2}:
          (128n+d) <> enc_digits(d2 <> t2)

def leb(n: Nat) -> List<&2, Nat>:
  enc_digits(digits(n))

def enc_nats(xs: List<&2, Nat>) -> List<&2, Nat>:
  match xs:
    case Nil{}:
      []
    case Con{x, t}:
      List.append(&2, Nat, leb(x), enc_nats(t))

def dec_cur(last: Bool, +b: Nat, +cur: List<&2, Nat>) -> List<&2, Nat>:
  match last:
    case True{}:
      []
    case False{}:
      List.append(&2, Nat, cur, [Nat.sub(b, 128n)])

def dec_out(last: Bool, +b: Nat, +cur: List<&2, Nat>, +out: List<&2, Nat>) -> List<&2, Nat>:
  match last:
    case True{}:
      from_digits(List.append(&2, Nat, cur, [b])) <> out
    case False{}:
      out

def dec_end(cur: List<&2, Nat>, +out: List<&2, Nat>) -> Maybe<&2, List<&2, Nat>>:
  match cur:
    case Nil{}:
      Some{List.reverse(&2, Nat, out)}
    case Con{_, _}:
      None{}

# Tail-recursive over the bytes: `cur` holds the digits of the number being
# read, `out` the numbers read so far, newest first.
def dec_go(bs: List<&2, Nat>, +cur: List<&2, Nat>, +out: List<&2, Nat>) -> Maybe<&2, List<&2, Nat>>:
  match bs:
    case Nil{}:
      dec_end(cur, out)
    case Con{+b, t}:
      dec_go(t, dec_cur(Nat.is_lt(b, 128n), b, cur), dec_out(Nat.is_lt(b, 128n), b, cur, out))

def dec_nats(bs: List<&2, Nat>) -> Maybe<&2, List<&2, Nat>>:
  dec_go(bs, [], [])

# ================================================================ frame

type Frame is Data:
  Frame{mode: Nat, cases: List<&2, List<&2, Nat>>}

def cases_nats(cs: List<&2, List<&2, Nat>>) -> List<&2, Nat>:
  match cs:
    case Nil{}:
      []
    case Con{+c, t}:
      List.length(&2, Nat, c) <> List.append(&2, Nat, c, cases_nats(t))

def frame_nats(f: Frame) -> List<&2, Nat>:
  match f:
    case Frame{m, +cs}:
      73n <> (71n <> (67n <> (70n <> (1n <> (m <> (List.length(&2, List<&2, Nat>, cs) <> cases_nats(cs)))))))

def encode(f: Frame) -> List<&2, Nat>:
  enc_nats(frame_nats(f))

def parse_cases.cons(ok: Bool, +c: List<&2, Nat>, rec: Maybe<&2, List<&2, List<&2, Nat>>>) -> Maybe<&2, List<&2, List<&2, Nat>>>:
  match ok:
    case False{}:
      None{}
    case True{}:
      match rec:
        case None{}:
          None{}
        case Some{cs}:
          Some{c <> cs}

def parse_cases(k: Nat, ns: List<&2, Nat>) -> Maybe<&2, List<&2, List<&2, Nat>>>:
  match k:
    case 0n:
      match ns:
        case Nil{}:
          Some{[]}
        case Con{_, _}:
          None{}
    case 1n+p:
      match ns:
        case Nil{}:
          None{}
        case Con{+len, +t}:
          parse_cases.cons(Nat.is_eq(List.length(&2, Nat, List.take(&2, Nat, t, len)), len), List.take(&2, Nat, t, len), parse_cases(p, List.drop(&2, Nat, t, len)))

def parse_frame.mk(+m: Nat, r: Maybe<&2, List<&2, List<&2, Nat>>>) -> Maybe<&2, Frame>:
  match r:
    case None{}:
      None{}
    case Some{cs}:
      Some{Frame{m, cs}}

def parse_frame.head(ok: Bool, +m: Nat, +k: Nat, +rest: List<&2, Nat>) -> Maybe<&2, Frame>:
  match ok:
    case False{}:
      None{}
    case True{}:
      parse_frame.mk(m, parse_cases(k, rest))

def parse_frame(ns: List<&2, Nat>) -> Maybe<&2, Frame>:
  match ns:
    case Con{+a, Con{+b, Con{+c, Con{+d, Con{+v, Con{+m, Con{+k, rest}}}}}}}:
      parse_frame.head(Bool.and(Nat.is_eq(a, 73n), Bool.and(Nat.is_eq(b, 71n), Bool.and(Nat.is_eq(c, 67n), Bool.and(Nat.is_eq(d, 70n), Nat.is_eq(v, 1n))))), m, k, rest)
    case _:
      None{}

def decode.go(m: Maybe<&2, List<&2, Nat>>) -> Maybe<&2, Frame>:
  match m:
    case None{}:
      None{}
    case Some{ns}:
      parse_frame(ns)

def decode(bs: List<&2, Nat>) -> Maybe<&2, Frame>:
  decode.go(dec_nats(bs))

# ================================================================ typed readers

type Got<-A: Data> is Data:
  Got{val: A, rest: List<&2, Nat>}

def pbind(-A: Data, -B: Data, m: Maybe<&2, Got<A>>, k: A -> List<&2, Nat> -> Maybe<&2, Got<B>>) -> Maybe<&2, Got<B>>:
  match m:
    case None{}:
      None{}
    case Some{Got{a, r}}:
      k(a, r)

def p_nat(ns: List<&2, Nat>) -> Maybe<&2, Got<Nat>>:
  match ns:
    case Nil{}:
      None{}
    case Con{h, t}:
      Some{Got{h, t}}

def p_bool(ns: List<&2, Nat>) -> Maybe<&2, Got<Bool>>:
  match ns:
    case Con{0n, t}:
      Some{Got{False{}, t}}
    case Con{1n, t}:
      Some{Got{True{}, t}}
    case _:
      None{}

def p_mnat(ns: List<&2, Nat>) -> Maybe<&2, Got<Maybe<&2, Nat>>>:
  match ns:
    case Con{0n, t}:
      Some{Got{None{}, t}}
    case Con{1n, Con{v, t}}:
      Some{Got{Some{v}, t}}
    case _:
      None{}

# `k` values, each read by `f`.
def p_many(~A: Data, ~f: List<&2, Nat> -> Maybe<&2, Got<A>>, k: Nat, ns: List<&2, Nat>) -> Maybe<&2, Got<List<&2, A>>>:
  match k:
    case 0n:
      Some{Got{[], ns}}
    case 1n+p:
      pbind(A, List<&2, A>, f(ns), x => r => pbind(List<&2, A>, List<&2, A>, p_many(~A, ~f, p, r), xs => r2 => Some{Got{x <> xs, r2}}))

# A count, then that many values.
def p_list(~A: Data, ~f: List<&2, Nat> -> Maybe<&2, Got<A>>, ns: List<&2, Nat>) -> Maybe<&2, Got<List<&2, A>>>:
  pbind(Nat, List<&2, A>, p_nat(ns), k => r => p_many(~A, ~f, k, r))

# 0, or 1 and a value.
def p_opt(~A: Data, ~f: List<&2, Nat> -> Maybe<&2, Got<A>>, ns: List<&2, Nat>) -> Maybe<&2, Got<Maybe<&2, A>>>:
  match ns:
    case Con{0n, t}:
      Some{Got{None{}, t}}
    case Con{1n, t}:
      pbind(A, Maybe<&2, A>, f(t), x => r => Some{Got{Some{x}, r}})
    case _:
      None{}

def p_head(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Head>>:
  match ns:
    case Con{0n, Con{b, Con{o, t}}}:
      Some{Got{R.HBranch{b, o}, t}}
    case Con{1n, Con{o, t}}:
      Some{Got{R.HDetached{o}, t}}
    case Con{2n, Con{b, t}}:
      Some{Got{R.HUnborn{b}, t}}
    case _:
      None{}

def p_htarget(ns: List<&2, Nat>) -> Maybe<&2, Got<R.HTarget>>:
  match ns:
    case Con{0n, Con{b, t}}:
      Some{Got{R.TBranch{b}, t}}
    case Con{1n, t}:
      Some{Got{R.TDetached{}, t}}
    case _:
      None{}

def p_index(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Index>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.IAbsent{}, t}}
    case Con{1n, Con{b, t}}:
      pbind(Bool, R.Index, p_bool(t), s => r => Some{Got{R.IFile{b, s}, r}})
    case _:
      None{}

def p_refv(ns: List<&2, Nat>) -> Maybe<&2, Got<R.RefV>>:
  pbind(Nat, R.RefV, p_nat(ns), n => r => pbind(Maybe<&2, Nat>, R.RefV, p_mnat(r), o => r2 => Some{Got{R.RefV{n, o}, r2}}))

def p_refs(ns: List<&2, Nat>) -> Maybe<&2, Got<List<&2, R.RefV>>>:
  p_list(~R.RefV, ~p_refv, ns)

def p_file(ns: List<&2, Nat>) -> Maybe<&2, Got<R.WFile>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.FAbsent{}, t}}
    case Con{1n, Con{b, Con{m, t}}}:
      Some{Got{R.FFile{b, m}, t}}
    case _:
      None{}

def p_stash(ns: List<&2, Nat>) -> Maybe<&2, Got<List<&2, Nat>>>:
  p_list(~Nat, ~p_nat, ns)

def p_origin(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Origin>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.ONone{}, t}}
    case Con{1n, t}:
      pbind(Maybe<&2, Nat>, R.Origin, p_mnat(t), b => r => pbind(Nat, R.Origin, p_nat(r), tip => r2 => Some{Got{R.OSome{b, tip}, r2}}))
    case Con{2n, t}:
      Some{Got{R.OUnreadable{}, t}}
    case _:
      None{}

def p_op(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Op>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.OMerge{}, t}}
    case Con{1n, Con{s, Con{n, t}}}:
      pbind(R.Origin, R.Op, p_origin(t), o => r => Some{Got{R.ORebase{s, n, o}, r}})
    case Con{2n, Con{s, Con{n, t}}}:
      Some{Got{R.OApply{s, n}, t}}
    case Con{3n, t}:
      Some{Got{R.OCherryPick{}, t}}
    case Con{4n, t}:
      Some{Got{R.ORevert{}, t}}
    case _:
      None{}

def p_phase(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Phase>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.PClean{}, t}}
    case Con{1n, t}:
      Some{Got{R.PBisect{}, t}}
    case Con{2n, t}:
      pbind(R.Op, R.Phase, p_op(t), op => r => pbind(Nat, R.Phase, p_nat(r), u => r2 => pbind(Bool, R.Phase, p_bool(r2), st => r3 => Some{Got{R.PPaused{op, u, st}, r3}})))
    case _:
      None{}

def p_obs(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Obs>>:
  pbind(Bool, R.Obs, p_bool(ns), l => r => pbind(R.Head, R.Obs, p_head(r), h => r2 => pbind(R.Index, R.Obs, p_index(r2), i => r3 => pbind(R.Phase, R.Obs, p_phase(r3), p => r4 => pbind(List<&2, R.RefV>, R.Obs, p_refs(r4), rs => r5 => pbind(List<&2, Nat>, R.Obs, p_stash(r5), st => r6 => Some{Got{R.Obs{l, h, i, p, rs, st}, r6}}))))))

# Class of an app decision at a shell precheck.
type AppClass is Data:
  ARefused{}
  ARefusedFlags{}
  ARan{}

def p_class(ns: List<&2, Nat>) -> Maybe<&2, Got<AppClass>>:
  match ns:
    case Con{0n, t}:
      Some{Got{ARefused{}, t}}
    case Con{1n, t}:
      Some{Got{ARefusedFlags{}, t}}
    case Con{2n, t}:
      Some{Got{ARan{}, t}}
    case _:
      None{}

def p_why(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Why>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.WPush{}, t}}
    case Con{1n, t}:
      Some{Got{R.WStashRewroteFiles{}, t}}
    case Con{2n, t}:
      Some{Got{R.WStashNotOnTop{}, t}}
    case Con{3n, t}:
      Some{Got{R.WPull{}, t}}
    case Con{4n, t}:
      Some{Got{R.WMergeConcluded{}, t}}
    case Con{5n, t}:
      Some{Got{R.WContinued{}, t}}
    case _:
      None{}

def p_effect(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Effect>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.ERewrites{}, t}}
    case Con{1n, t}:
      Some{Got{R.ERestoreBytes{}, t}}
    case Con{2n, t}:
      Some{Got{R.EUntouched{}, t}}
    case Con{3n, t}:
      Some{Got{R.ERewritesTree{}, t}}
    case _:
      None{}

def p_reverse(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Reverse>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.VRefs{}, t}}
    case Con{1n, Con{o, t}}:
      Some{Got{R.VStashStore{o}, t}}
    case Con{2n, Con{o, t}}:
      Some{Got{R.VStashKept{o}, t}}
    case Con{3n, t}:
      pbind(R.Why, R.Reverse, p_why(t), w => r => Some{Got{R.VNever{w}, r}})
    case Con{4n, t}:
      Some{Got{R.VDiscard{}, t}}
    case _:
      None{}

def p_rvb(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Rvb>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.RYes{}, t}}
    case Con{1n, t}:
      pbind(R.Why, R.Rvb, p_why(t), w => r => Some{Got{R.RNo{w}, r}})
    case _:
      None{}

def p_uentry(ns: List<&2, Nat>) -> Maybe<&2, Got<R.UEntry>>:
  pbind(R.HTarget, R.UEntry, p_htarget(ns), ph => r => pbind(List<&2, R.RefV>, R.UEntry, p_refs(r), bf => r2 => pbind(List<&2, R.RefV>, R.UEntry, p_refs(r2), af => r3 => pbind(R.Index, R.UEntry, p_index(r3), ai => r4 => pbind(R.HTarget, R.UEntry, p_htarget(r4), ah => r5 => pbind(R.Effect, R.UEntry, p_effect(r5), ef => r6 => pbind(R.Reverse, R.UEntry, p_reverse(r6), rv => r7 => pbind(R.Rvb, R.UEntry, p_rvb(r7), ok => r8 => Some{Got{R.UEntry{ph, bf, af, ai, ah, ef, rv, ok}, r8}}))))))))

def p_hrest(ns: List<&2, Nat>) -> Maybe<&2, Got<Maybe<&2, R.HRest>>>:
  match ns:
    case Con{0n, t}:
      Some{Got{None{}, t}}
    case Con{1n, Con{b, t}}:
      Some{Got{Some{R.HRSymbolic{b}}, t}}
    case Con{2n, Con{b, t}}:
      Some{Got{Some{R.HRBranch{b}}, t}}
    case Con{3n, Con{o, t}}:
      Some{Got{Some{R.HRDetached{o}}, t}}
    case _:
      None{}

def p_restore1(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Restore>>:
  pbind(Nat, R.Restore, p_nat(ns), n => r => pbind(Maybe<&2, Nat>, R.Restore, p_mnat(r), e => r2 => pbind(Maybe<&2, Nat>, R.Restore, p_mnat(r2), b => r3 => Some{Got{R.Restore{n, e, b}, r3}})))

def p_restores(ns: List<&2, Nat>) -> Maybe<&2, Got<List<&2, R.Restore>>>:
  p_list(~R.Restore, ~p_restore1, ns)

def p_stash_at(ns: List<&2, Nat>) -> Maybe<&2, Got<R.StashAt>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.NoStash{}, t}}
    case Con{1n, Con{i, Con{o, t}}}:
      Some{Got{R.StashAt{i, o}, t}}
    case _:
      None{}

def p_discard(ns: List<&2, Nat>) -> Maybe<&2, Got<R.DiscardAt>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.NoDiscard{}, t}}
    case Con{1n, t}:
      pbind(R.WFile, R.DiscardAt, p_file(t), a => r => pbind(R.WFile, R.DiscardAt, p_file(r), f => r2 => Some{Got{R.DiscardAt{a, f}, r2}}))
    case _:
      None{}

def p_rebase(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Rebase>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.RbNone{}, t}}
    case Con{1n, t}:
      Some{Got{R.RbInteractive{}, t}}
    case Con{2n, t}:
      pbind(R.Op, R.Rebase, p_op(t), op => r => Some{Got{R.RbGuarded{op}, r}})
    case Con{3n, t}:
      pbind(R.Op, R.Rebase, p_op(t), op => r => Some{Got{R.RbControl{op}, r}})
    case _:
      None{}

def p_rclass(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Class>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.CPlain{}, t}}
    case Con{1n, t}:
      Some{Got{R.CStaging{}, t}}
    case Con{2n, t}:
      Some{Got{R.CDiscard{}, t}}
    case Con{3n, t}:
      Some{Got{R.CCommit{}, t}}
    case Con{4n, t}:
      Some{Got{R.CSequencer{}, t}}
    case Con{5n, t}:
      Some{Got{R.CPatchIndex{}, t}}
    case Con{6n, t}:
      Some{Got{R.CPatchWorktree{}, t}}
    case _:
      None{}

def p_stash_top(ns: List<&2, Nat>) -> Maybe<&2, Got<Maybe<&2, Maybe<&2, Nat>>>>:
  p_opt(~Maybe<&2, Nat>, ~p_mnat, ns)

def p_uwhy(ns: List<&2, Nat>) -> Maybe<&2, Got<R.UWhy>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.UNothing{}, t}}
    case Con{1n, t}:
      pbind(R.Why, R.UWhy, p_why(t), w => r => Some{Got{R.UNotUndoable{w}, r}})
    case Con{2n, Con{n, t}}:
      Some{Got{R.UChangedRef{n}, t}}
    case Con{3n, t}:
      Some{Got{R.UChangedHead{}, t}}
    case Con{4n, t}:
      Some{Got{R.UChangedIndex{}, t}}
    case Con{5n, t}:
      Some{Got{R.UBusy{}, t}}
    case _:
      None{}

def p_plan(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Plan>>:
  match ns:
    case Con{0n, t}:
      pbind(R.UWhy, R.Plan, p_uwhy(t), w => r => Some{Got{R.PRefuse{w}, r}})
    case Con{1n, t}:
      pbind(List<&2, R.Restore>, R.Plan, p_restores(t), rs => r => pbind(Maybe<&2, R.HRest>, R.Plan, p_hrest(r), h => r2 => pbind(R.Effect, R.Plan, p_effect(r2), e => r3 => pbind(Maybe<&2, Maybe<&2, Nat>>, R.Plan, p_stash_top(r3), s => r4 => pbind(Bool, R.Plan, p_bool(r4), d => r5 => Some{Got{R.PReplay{rs, h, e, s, d}, r5}})))))
    case _:
      None{}

def p_report(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Report>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.RSucceeded{}, t}}
    case Con{1n, t}:
      Some{Got{R.RCancelled{}, t}}
    case Con{2n, t}:
      Some{Got{R.RFailed{}, t}}
    case _:
      None{}

def p_pend(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Pend>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.PRecording{}, t}}
    case Con{1n, t}:
      Some{Got{R.PTaken{}, t}}
    case Con{2n, t}:
      Some{Got{R.PReplaying{}, t}}
    case Con{3n, t}:
      Some{Got{R.POther{}, t}}
    case _:
      None{}

def p_fin(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Fin>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.FSettle{}, t}}
    case Con{1n, t}:
      Some{Got{R.FPrune{}, t}}
    case Con{2n, t}:
      Some{Got{R.FRewind{}, t}}
    case Con{3n, t}:
      Some{Got{R.FRestore{}, t}}
    case Con{4n, t}:
      Some{Got{R.FKeep{}, t}}
    case _:
      None{}

def p_control(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Control>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.KContinue{}, t}}
    case Con{1n, t}:
      Some{Got{R.KSkip{}, t}}
    case Con{2n, t}:
      Some{Got{R.KAbort{}, t}}
    case _:
      None{}

def p_ctl(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Ctl>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.CtlPass{}, t}}
    case Con{1n, Con{0n, t}}:
      Some{Got{R.CtlRefuse{R.CNotInProgress{}}, t}}
    case Con{1n, Con{1n, t}}:
      Some{Got{R.CtlRefuse{R.CPhaseChanged{}}, t}}
    case Con{1n, Con{2n, Con{n, t}}}:
      Some{Got{R.CtlRefuse{R.CUnresolved{n}}, t}}
    case Con{1n, Con{3n, t}}:
      Some{Got{R.CtlRefuse{R.CStagedChanges{}}, t}}
    case Con{1n, Con{4n, t}}:
      Some{Got{R.CtlRefuse{R.CSkipNotAvailable{}}, t}}
    case _:
      None{}

def p_pushreq(ns: List<&2, Nat>) -> Maybe<&2, Got<R.PushReq>>:
  match ns:
    case Con{0n, Con{0n, t}}:
      Some{Got{R.PRNotRead{}, t}}
    case Con{0n, Con{1n, t}}:
      Some{Got{R.PRNoBranch{}, t}}
    case Con{0n, Con{2n, t}}:
      Some{Got{R.PRNoRemoteValue{}, t}}
    case Con{1n, t}:
      pbind(Maybe<&2, Nat>, R.PushReq, p_mnat(t), l => r => Some{Got{R.PREnqueue{l}, r}})
    case _:
      None{}

def p_pushrun(ns: List<&2, Nat>) -> Maybe<&2, Got<R.PushRun>>:
  match ns:
    case Con{0n, Con{0n, t}}:
      Some{Got{R.PDBranchChanged{}, t}}
    case Con{0n, Con{1n, t}}:
      Some{Got{R.PDRepoBusy{}, t}}
    case Con{1n, t}:
      Some{Got{R.PDRun{}, t}}
    case _:
      None{}

def p_lease(ns: List<&2, Nat>) -> Maybe<&2, Got<Maybe<&2, R.Lease>>>:
  match ns:
    case Con{0n, t}:
      Some{Got{None{}, t}}
    case Con{1n, Con{r, Con{o, t}}}:
      Some{Got{Some{R.Lease{r, o}}, t}}
    case _:
      None{}

def p_bytes(ns: List<&2, Nat>) -> Maybe<&2, Got<List<&2, Nat>>>:
  p_list(~Nat, ~p_nat, ns)

def p_argv(ns: List<&2, Nat>) -> Maybe<&2, Got<List<&2, List<&2, Nat>>>>:
  p_list(~List<&2, Nat>, ~p_bytes, ns)

# A wire number of a WriteRequest kind (REF.bend WReq order).
def wreq_of(n: Nat) -> Maybe<&2, R.WReq>:
  List.get(&2, R.WReq, [R.QCommit{}, R.QUndo{}, R.QInteractiveRebase{}, R.QStage{}, R.QUnstage{}, R.QDiscard{}, R.QFile{}, R.QFiles{}, R.QCreateBranch{}, R.QCreateBranchSwitch{}, R.QSwitchBranch{}, R.QRenameBranch{}, R.QDeleteBranch{}, R.QCreateTag{}, R.QDeleteTag{}, R.QPushTag{}, R.QDeleteRemoteTag{}, R.QStashSave{}, R.QStashApply{}, R.QStashPop{}, R.QStashDrop{}, R.QFetch{}, R.QPull{}, R.QPush{}, R.QSetUpstream{}, R.QResolveFile{}, R.QContinue{}, R.QSkip{}, R.QAbort{}, R.QCherryPick{}, R.QRevert{}, R.QReset{}, R.QWorktreeAdd{}, R.QWorktreeRemove{}, R.QSubmodule{}, R.QLfsPull{}, R.QCheckoutPr{}], n)

# A wire number of a GitArgs kind (REF.bend GArg order).
def garg_of(n: Nat) -> Maybe<&2, R.GArg>:
  List.get(&2, R.GArg, [R.GAddPaths{}, R.GRestoreStagedPaths{}, R.GDiscardPath{}, R.GCommit{}, R.GCreateBranch{}, R.GCreateBranchSwitch{}, R.GSwitchBranch{}, R.GRenameBranch{}, R.GDeleteBranch{}, R.GCreateTag{}, R.GDeleteTag{}, R.GPushTag{}, R.GDeleteRemoteTag{}, R.GStashSave{}, R.GStashApply{}, R.GStashPop{}, R.GStashDrop{}, R.GFetch{}, R.GPull{}, R.GPush{}, R.GSetUpstream{}, R.GResolveTakeSide{}, R.GResolveRemove{}, R.GResolveStage{}, R.GContinue{}, R.GSkip{}, R.GAbort{}, R.GCherryPick{}, R.GRevert{}, R.GInteractiveRebase{}, R.GGuardedRebase{}, R.GReset{}, R.GWorktreeAdd{}, R.GWorktreeRemove{}, R.GSubmodule{}, R.GLfsPull{}, R.GCheckoutPr{}], n)

def p_in(-A: Data, m: Maybe<&2, A>, rest: List<&2, Nat>) -> Maybe<&2, Got<A>>:
  match m:
    case None{}:
      None{}
    case Some{x}:
      Some{Got{x, rest}}

def p_wreq(ns: List<&2, Nat>) -> Maybe<&2, Got<R.WReq>>:
  match ns:
    case Nil{}:
      None{}
    case Con{n, t}:
      p_in(R.WReq, wreq_of(n), t)

def p_garg(ns: List<&2, Nat>) -> Maybe<&2, Got<R.GArg>>:
  match ns:
    case Nil{}:
      None{}
    case Con{n, t}:
      p_in(R.GArg, garg_of(n), t)

def p_running(ns: List<&2, Nat>) -> Maybe<&2, Got<R.Running>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.NotRunning{}, t}}
    case Con{1n, t}:
      Some{Got{R.RRunning{}, t}}
    case Con{2n, t}:
      Some{Got{R.RAwaitingAuth{}, t}}
    case Con{3n, t}:
      Some{Got{R.RCancelling{}, t}}
    case _:
      None{}

def p_cancel(ns: List<&2, Nat>) -> Maybe<&2, Got<R.CancelD>>:
  match ns:
    case Con{0n, t}:
      Some{Got{R.DSendCancel{}, t}}
    case Con{1n, t}:
      Some{Got{R.DIgnore{}, t}}
    case Con{2n, t}:
      Some{Got{R.DDropQueued{}, t}}
    case _:
      None{}

# ---------------------------------------------------------------- cases

type C02 is Data:
  C02{a: R.Index, b: R.Index, app_same: Bool}

type C01 is Data:
  C01{class: R.Class, head: R.Head, index: R.Index, refs: List<&2, R.RefV>, stash: R.StashAt, discard: R.DiscardAt, rebase: R.Rebase, obs: R.Obs, app: AppClass}

type CSnap is Data:
  CSnap{head: R.Head, index: R.Index, refs: List<&2, R.RefV>, obs: R.Obs, app: Bool}

type C03a is Data:
  C03a{entry: Maybe<&2, R.UEntry>, obs: R.Obs, app: R.Plan}

type C03b is Data:
  C03b{refs: List<&2, R.Restore>, head: Maybe<&2, R.HRest>, effect: R.Effect, eh: R.Head, ei: R.Index, stash: Maybe<&2, Maybe<&2, Nat>>, discard: R.DiscardAt, flags: Bool, obs: R.Obs, app: AppClass}

type C03c is Data:
  C03c{entry: R.UEntry, app_ok: Bool}

type C03d is Data:
  C03d{effect: R.Effect, before: R.Index, left: R.Index, after: R.Index, now: R.Index, app: R.Index}

type C04 is Data:
  C04{cancel_sent: Bool, landed: Bool, conflicted: Bool, report: R.Report, pending: R.Pend, app: R.Fin}

type C05a is Data:
  C05a{control: R.Control, expected: R.Op, obs: R.Obs, app: R.Ctl}

type C06a is Data:
  C06a{read: Bool, head: R.Head, tracking: Maybe<&2, Nat>, force: Bool, app: R.PushReq}

type C06b is Data:
  C06b{branch: Nat, head: R.Head, phase: R.Phase, app: R.PushRun}

type C06c is Data:
  C06c{local: Nat, to: Nat, lease: Maybe<&2, R.Lease>, set_upstream: Bool, argv: List<&2, List<&2, Nat>>}

type C10 is Data:
  C10{request: R.WReq, args: Maybe<&2, R.GArg>, running: R.Running, queued: Bool, app_may_kill: Bool, app_args_may_kill: Maybe<&2, Bool>, app: R.CancelD}

def p_c02(ns: List<&2, Nat>) -> Maybe<&2, Got<C02>>:
  pbind(R.Index, C02, p_index(ns), a => r => pbind(R.Index, C02, p_index(r), b => r2 => pbind(Bool, C02, p_bool(r2), s => r3 => Some{Got{C02{a, b, s}, r3}})))

def p_c01(ns: List<&2, Nat>) -> Maybe<&2, Got<C01>>:
  pbind(R.Class, C01, p_rclass(ns), c => r => pbind(R.Head, C01, p_head(r), h => r2 => pbind(R.Index, C01, p_index(r2), i => r3 => pbind(List<&2, R.RefV>, C01, p_refs(r3), rs => r4 => pbind(R.StashAt, C01, p_stash_at(r4), st => r5 => pbind(R.DiscardAt, C01, p_discard(r5), d => r6 => pbind(R.Rebase, C01, p_rebase(r6), rb => r7 => pbind(R.Obs, C01, p_obs(r7), o => r8 => pbind(AppClass, C01, p_class(r8), a => r9 => Some{Got{C01{c, h, i, rs, st, d, rb, o, a}, r9}})))))))))

def p_csnap(ns: List<&2, Nat>) -> Maybe<&2, Got<CSnap>>:
  pbind(R.Head, CSnap, p_head(ns), h => r => pbind(R.Index, CSnap, p_index(r), i => r2 => pbind(List<&2, R.RefV>, CSnap, p_refs(r2), rs => r3 => pbind(R.Obs, CSnap, p_obs(r3), o => r4 => pbind(Bool, CSnap, p_bool(r4), a => r5 => Some{Got{CSnap{h, i, rs, o, a}, r5}})))))

def p_c03a(ns: List<&2, Nat>) -> Maybe<&2, Got<C03a>>:
  pbind(Maybe<&2, R.UEntry>, C03a, p_opt(~R.UEntry, ~p_uentry, ns), e => r => pbind(R.Obs, C03a, p_obs(r), o => r2 => pbind(R.Plan, C03a, p_plan(r2), a => r3 => Some{Got{C03a{e, o, a}, r3}})))

def p_c03b(ns: List<&2, Nat>) -> Maybe<&2, Got<C03b>>:
  pbind(List<&2, R.Restore>, C03b, p_restores(ns), rs => r => pbind(Maybe<&2, R.HRest>, C03b, p_hrest(r), h => r2 => pbind(R.Effect, C03b, p_effect(r2), e => r3 => pbind(R.Head, C03b, p_head(r3), eh => r4 => pbind(R.Index, C03b, p_index(r4), ei => r5 => pbind(Maybe<&2, Maybe<&2, Nat>>, C03b, p_stash_top(r5), st => r6 => pbind(R.DiscardAt, C03b, p_discard(r6), d => r7 => pbind(Bool, C03b, p_bool(r7), f => r8 => pbind(R.Obs, C03b, p_obs(r8), o => r9 => pbind(AppClass, C03b, p_class(r9), a => r10 => Some{Got{C03b{rs, h, e, eh, ei, st, d, f, o, a}, r10}}))))))))))

def p_c03c(ns: List<&2, Nat>) -> Maybe<&2, Got<C03c>>:
  pbind(R.UEntry, C03c, p_uentry(ns), e => r => pbind(Bool, C03c, p_bool(r), ok => r2 => Some{Got{C03c{e, ok}, r2}}))

def p_c03d(ns: List<&2, Nat>) -> Maybe<&2, Got<C03d>>:
  pbind(R.Effect, C03d, p_effect(ns), e => r => pbind(R.Index, C03d, p_index(r), b => r2 => pbind(R.Index, C03d, p_index(r2), l => r3 => pbind(R.Index, C03d, p_index(r3), af => r4 => pbind(R.Index, C03d, p_index(r4), n => r5 => pbind(R.Index, C03d, p_index(r5), a => r6 => Some{Got{C03d{e, b, l, af, n, a}, r6}}))))))

def p_c04(ns: List<&2, Nat>) -> Maybe<&2, Got<C04>>:
  pbind(Bool, C04, p_bool(ns), c => r => pbind(Bool, C04, p_bool(r), l => r2 => pbind(Bool, C04, p_bool(r2), cf => r3 => pbind(R.Report, C04, p_report(r3), rp => r4 => pbind(R.Pend, C04, p_pend(r4), p => r5 => pbind(R.Fin, C04, p_fin(r5), a => r6 => Some{Got{C04{c, l, cf, rp, p, a}, r6}}))))))

def p_c05a(ns: List<&2, Nat>) -> Maybe<&2, Got<C05a>>:
  pbind(R.Control, C05a, p_control(ns), c => r => pbind(R.Op, C05a, p_op(r), e => r2 => pbind(R.Obs, C05a, p_obs(r2), o => r3 => pbind(R.Ctl, C05a, p_ctl(r3), a => r4 => Some{Got{C05a{c, e, o, a}, r4}}))))

def p_c06a(ns: List<&2, Nat>) -> Maybe<&2, Got<C06a>>:
  pbind(Bool, C06a, p_bool(ns), rd => r => pbind(R.Head, C06a, p_head(r), h => r2 => pbind(Maybe<&2, Nat>, C06a, p_mnat(r2), t => r3 => pbind(Bool, C06a, p_bool(r3), f => r4 => pbind(R.PushReq, C06a, p_pushreq(r4), a => r5 => Some{Got{C06a{rd, h, t, f, a}, r5}})))))

def p_c06b(ns: List<&2, Nat>) -> Maybe<&2, Got<C06b>>:
  pbind(Nat, C06b, p_nat(ns), b => r => pbind(R.Head, C06b, p_head(r), h => r2 => pbind(R.Phase, C06b, p_phase(r2), p => r3 => pbind(R.PushRun, C06b, p_pushrun(r3), a => r4 => Some{Got{C06b{b, h, p, a}, r4}}))))

def p_c06c(ns: List<&2, Nat>) -> Maybe<&2, Got<C06c>>:
  pbind(Nat, C06c, p_nat(ns), l => r => pbind(Nat, C06c, p_nat(r), t => r2 => pbind(Maybe<&2, R.Lease>, C06c, p_lease(r2), ls => r3 => pbind(Bool, C06c, p_bool(r3), u => r4 => pbind(List<&2, List<&2, Nat>>, C06c, p_argv(r4), av => r5 => Some{Got{C06c{l, t, ls, u, av}, r5}})))))

def p_mbool(ns: List<&2, Nat>) -> Maybe<&2, Got<Maybe<&2, Bool>>>:
  p_opt(~Bool, ~p_bool, ns)

def p_c10(ns: List<&2, Nat>) -> Maybe<&2, Got<C10>>:
  pbind(R.WReq, C10, p_wreq(ns), q => r => pbind(Maybe<&2, R.GArg>, C10, p_opt(~R.GArg, ~p_garg, r), a => r2 => pbind(R.Running, C10, p_running(r2), rn => r3 => pbind(Bool, C10, p_bool(r3), qd => r4 => pbind(Bool, C10, p_bool(r4), mk => r5 => pbind(Maybe<&2, Bool>, C10, p_mbool(r5), amk => r6 => pbind(R.CancelD, C10, p_cancel(r6), d => r7 => Some{Got{C10{q, a, rn, qd, mk, amk, d}, r7}})))))))

# A whole case: the reader must use every number.
def whole(-A: Data, m: Maybe<&2, Got<A>>) -> Maybe<&2, A>:
  match m:
    case Some{Got{v, Nil{}}}:
      Some{v}
    case _:
      None{}

def w_wreq(x: R.WReq) -> Nat:
  match x:
    case R.QCommit{}:
      0n
    case R.QUndo{}:
      1n
    case R.QInteractiveRebase{}:
      2n
    case R.QStage{}:
      3n
    case R.QUnstage{}:
      4n
    case R.QDiscard{}:
      5n
    case R.QFile{}:
      6n
    case R.QFiles{}:
      7n
    case R.QCreateBranch{}:
      8n
    case R.QCreateBranchSwitch{}:
      9n
    case R.QSwitchBranch{}:
      10n
    case R.QRenameBranch{}:
      11n
    case R.QDeleteBranch{}:
      12n
    case R.QCreateTag{}:
      13n
    case R.QDeleteTag{}:
      14n
    case R.QPushTag{}:
      15n
    case R.QDeleteRemoteTag{}:
      16n
    case R.QStashSave{}:
      17n
    case R.QStashApply{}:
      18n
    case R.QStashPop{}:
      19n
    case R.QStashDrop{}:
      20n
    case R.QFetch{}:
      21n
    case R.QPull{}:
      22n
    case R.QPush{}:
      23n
    case R.QSetUpstream{}:
      24n
    case R.QResolveFile{}:
      25n
    case R.QContinue{}:
      26n
    case R.QSkip{}:
      27n
    case R.QAbort{}:
      28n
    case R.QCherryPick{}:
      29n
    case R.QRevert{}:
      30n
    case R.QReset{}:
      31n
    case R.QWorktreeAdd{}:
      32n
    case R.QWorktreeRemove{}:
      33n
    case R.QSubmodule{}:
      34n
    case R.QLfsPull{}:
      35n
    case R.QCheckoutPr{}:
      36n

def w_garg(x: R.GArg) -> Nat:
  match x:
    case R.GAddPaths{}:
      0n
    case R.GRestoreStagedPaths{}:
      1n
    case R.GDiscardPath{}:
      2n
    case R.GCommit{}:
      3n
    case R.GCreateBranch{}:
      4n
    case R.GCreateBranchSwitch{}:
      5n
    case R.GSwitchBranch{}:
      6n
    case R.GRenameBranch{}:
      7n
    case R.GDeleteBranch{}:
      8n
    case R.GCreateTag{}:
      9n
    case R.GDeleteTag{}:
      10n
    case R.GPushTag{}:
      11n
    case R.GDeleteRemoteTag{}:
      12n
    case R.GStashSave{}:
      13n
    case R.GStashApply{}:
      14n
    case R.GStashPop{}:
      15n
    case R.GStashDrop{}:
      16n
    case R.GFetch{}:
      17n
    case R.GPull{}:
      18n
    case R.GPush{}:
      19n
    case R.GSetUpstream{}:
      20n
    case R.GResolveTakeSide{}:
      21n
    case R.GResolveRemove{}:
      22n
    case R.GResolveStage{}:
      23n
    case R.GContinue{}:
      24n
    case R.GSkip{}:
      25n
    case R.GAbort{}:
      26n
    case R.GCherryPick{}:
      27n
    case R.GRevert{}:
      28n
    case R.GInteractiveRebase{}:
      29n
    case R.GGuardedRebase{}:
      30n
    case R.GReset{}:
      31n
    case R.GWorktreeAdd{}:
      32n
    case R.GWorktreeRemove{}:
      33n
    case R.GSubmodule{}:
      34n
    case R.GLfsPull{}:
      35n
    case R.GCheckoutPr{}:
      36n

# ================================================================ typed writers (echo)

def w_bool(b: Bool) -> Nat:
  match b:
    case False{}:
      0n
    case True{}:
      1n

def w_mnat(m: Maybe<&2, Nat>) -> List<&2, Nat>:
  match m:
    case None{}:
      [0n]
    case Some{v}:
      [1n, v]

def w_many(~A: Data, ~f: A -> List<&2, Nat>, xs: List<&2, A>) -> List<&2, Nat>:
  match xs:
    case Nil{}:
      []
    case Con{x, t}:
      List.append(&2, Nat, f(x), w_many(~A, ~f, t))

def w_list(~A: Data, ~f: A -> List<&2, Nat>, +xs: List<&2, A>) -> List<&2, Nat>:
  List.length(&2, A, xs) <> w_many(~A, ~f, xs)

def w_opt(~A: Data, ~f: A -> List<&2, Nat>, m: Maybe<&2, A>) -> List<&2, Nat>:
  match m:
    case None{}:
      [0n]
    case Some{x}:
      1n <> f(x)

def w_nat1(n: Nat) -> List<&2, Nat>:
  [n]

def w_head(h: R.Head) -> List<&2, Nat>:
  match h:
    case R.HBranch{b, o}:
      [0n, b, o]
    case R.HDetached{o}:
      [1n, o]
    case R.HUnborn{b}:
      [2n, b]

def w_htarget(h: R.HTarget) -> List<&2, Nat>:
  match h:
    case R.TBranch{b}:
      [0n, b]
    case R.TDetached{}:
      [1n]

def w_index(i: R.Index) -> List<&2, Nat>:
  match i:
    case R.IAbsent{}:
      [0n]
    case R.IFile{b, s}:
      [1n, b, w_bool(s)]

def w_refv(r: R.RefV) -> List<&2, Nat>:
  match r:
    case R.RefV{n, o}:
      n <> w_mnat(o)

def w_refs(+xs: List<&2, R.RefV>) -> List<&2, Nat>:
  w_list(~R.RefV, ~w_refv, xs)

def w_file(f: R.WFile) -> List<&2, Nat>:
  match f:
    case R.FAbsent{}:
      [0n]
    case R.FFile{b, m}:
      [1n, b, m]

def w_origin(o: R.Origin) -> List<&2, Nat>:
  match o:
    case R.ONone{}:
      [0n]
    case R.OSome{b, t}:
      1n <> List.append(&2, Nat, w_mnat(b), [t])
    case R.OUnreadable{}:
      [2n]

def w_op(o: R.Op) -> List<&2, Nat>:
  match o:
    case R.OMerge{}:
      [0n]
    case R.ORebase{s, n, g}:
      1n <> (s <> (n <> w_origin(g)))
    case R.OApply{s, n}:
      [2n, s, n]
    case R.OCherryPick{}:
      [3n]
    case R.ORevert{}:
      [4n]

def w_phase(p: R.Phase) -> List<&2, Nat>:
  match p:
    case R.PClean{}:
      [0n]
    case R.PBisect{}:
      [1n]
    case R.PPaused{op, u, st}:
      2n <> List.append(&2, Nat, w_op(op), [u, w_bool(st)])

def w_obs(o: R.Obs) -> List<&2, Nat>:
  match o:
    case R.Obs{l, h, i, p, +rs, +st}:
      w_bool(l) <> List.append(&2, Nat, w_head(h), List.append(&2, Nat, w_index(i), List.append(&2, Nat, w_phase(p), List.append(&2, Nat, w_refs(rs), w_list(~Nat, ~w_nat1, st)))))

def w_class(c: AppClass) -> Nat:
  match c:
    case ARefused{}:
      0n
    case ARefusedFlags{}:
      1n
    case ARan{}:
      2n

def w_why(w: R.Why) -> Nat:
  match w:
    case R.WPush{}:
      0n
    case R.WStashRewroteFiles{}:
      1n
    case R.WStashNotOnTop{}:
      2n
    case R.WPull{}:
      3n
    case R.WMergeConcluded{}:
      4n
    case R.WContinued{}:
      5n

def w_effect(e: R.Effect) -> Nat:
  match e:
    case R.ERewrites{}:
      0n
    case R.ERestoreBytes{}:
      1n
    case R.EUntouched{}:
      2n
    case R.ERewritesTree{}:
      3n

def w_reverse(r: R.Reverse) -> List<&2, Nat>:
  match r:
    case R.VRefs{}:
      [0n]
    case R.VStashStore{o}:
      [1n, o]
    case R.VStashKept{o}:
      [2n, o]
    case R.VNever{w}:
      [3n, w_why(w)]
    case R.VDiscard{}:
      [4n]

def w_rvb(r: R.Rvb) -> List<&2, Nat>:
  match r:
    case R.RYes{}:
      [0n]
    case R.RNo{w}:
      [1n, w_why(w)]

def w_uentry(e: R.UEntry) -> List<&2, Nat>:
  match e:
    case R.UEntry{ph, +bf, +af, ai, ah, ef, rv, ok}:
      List.append(&2, Nat, w_htarget(ph), List.append(&2, Nat, w_refs(bf), List.append(&2, Nat, w_refs(af), List.append(&2, Nat, w_index(ai), List.append(&2, Nat, w_htarget(ah), w_effect(ef) <> List.append(&2, Nat, w_reverse(rv), w_rvb(ok)))))))

def w_hrest(m: Maybe<&2, R.HRest>) -> List<&2, Nat>:
  match m:
    case None{}:
      [0n]
    case Some{R.HRSymbolic{b}}:
      [1n, b]
    case Some{R.HRBranch{b}}:
      [2n, b]
    case Some{R.HRDetached{o}}:
      [3n, o]

def w_restore1(r: R.Restore) -> List<&2, Nat>:
  match r:
    case R.Restore{n, e, b}:
      n <> List.append(&2, Nat, w_mnat(e), w_mnat(b))

def w_restores(+rs: List<&2, R.Restore>) -> List<&2, Nat>:
  w_list(~R.Restore, ~w_restore1, rs)

def w_stash_at(s: R.StashAt) -> List<&2, Nat>:
  match s:
    case R.NoStash{}:
      [0n]
    case R.StashAt{i, o}:
      [1n, i, o]

def w_discard(d: R.DiscardAt) -> List<&2, Nat>:
  match d:
    case R.NoDiscard{}:
      [0n]
    case R.DiscardAt{a, f}:
      1n <> List.append(&2, Nat, w_file(a), w_file(f))

def w_rebase(r: R.Rebase) -> List<&2, Nat>:
  match r:
    case R.RbNone{}:
      [0n]
    case R.RbInteractive{}:
      [1n]
    case R.RbGuarded{op}:
      2n <> w_op(op)
    case R.RbControl{op}:
      3n <> w_op(op)

def w_rclass(c: R.Class) -> Nat:
  match c:
    case R.CPlain{}:
      0n
    case R.CStaging{}:
      1n
    case R.CDiscard{}:
      2n
    case R.CCommit{}:
      3n
    case R.CSequencer{}:
      4n
    case R.CPatchIndex{}:
      5n
    case R.CPatchWorktree{}:
      6n

def w_stash_top(m: Maybe<&2, Maybe<&2, Nat>>) -> List<&2, Nat>:
  w_opt(~Maybe<&2, Nat>, ~w_mnat, m)

def w_uwhy(w: R.UWhy) -> List<&2, Nat>:
  match w:
    case R.UNothing{}:
      [0n]
    case R.UNotUndoable{x}:
      [1n, w_why(x)]
    case R.UChangedRef{n}:
      [2n, n]
    case R.UChangedHead{}:
      [3n]
    case R.UChangedIndex{}:
      [4n]
    case R.UBusy{}:
      [5n]

def w_plan(p: R.Plan) -> List<&2, Nat>:
  match p:
    case R.PRefuse{w}:
      0n <> w_uwhy(w)
    case R.PReplay{+rs, h, e, s, d}:
      1n <> List.append(&2, Nat, w_restores(rs), List.append(&2, Nat, w_hrest(h), w_effect(e) <> List.append(&2, Nat, w_stash_top(s), [w_bool(d)])))

def w_report(r: R.Report) -> Nat:
  match r:
    case R.RSucceeded{}:
      0n
    case R.RCancelled{}:
      1n
    case R.RFailed{}:
      2n

def w_pend(p: R.Pend) -> Nat:
  match p:
    case R.PRecording{}:
      0n
    case R.PTaken{}:
      1n
    case R.PReplaying{}:
      2n
    case R.POther{}:
      3n

def w_fin(f: R.Fin) -> Nat:
  match f:
    case R.FSettle{}:
      0n
    case R.FPrune{}:
      1n
    case R.FRewind{}:
      2n
    case R.FRestore{}:
      3n
    case R.FKeep{}:
      4n

def w_control(c: R.Control) -> Nat:
  match c:
    case R.KContinue{}:
      0n
    case R.KSkip{}:
      1n
    case R.KAbort{}:
      2n

def w_ctl(c: R.Ctl) -> List<&2, Nat>:
  match c:
    case R.CtlPass{}:
      [0n]
    case R.CtlRefuse{R.CNotInProgress{}}:
      [1n, 0n]
    case R.CtlRefuse{R.CPhaseChanged{}}:
      [1n, 1n]
    case R.CtlRefuse{R.CUnresolved{n}}:
      [1n, 2n, n]
    case R.CtlRefuse{R.CStagedChanges{}}:
      [1n, 3n]
    case R.CtlRefuse{R.CSkipNotAvailable{}}:
      [1n, 4n]

def w_pushreq(p: R.PushReq) -> List<&2, Nat>:
  match p:
    case R.PRNotRead{}:
      [0n, 0n]
    case R.PRNoBranch{}:
      [0n, 1n]
    case R.PRNoRemoteValue{}:
      [0n, 2n]
    case R.PREnqueue{l}:
      1n <> w_mnat(l)

def w_pushrun(p: R.PushRun) -> List<&2, Nat>:
  match p:
    case R.PDBranchChanged{}:
      [0n, 0n]
    case R.PDRepoBusy{}:
      [0n, 1n]
    case R.PDRun{}:
      [1n]

def w_lease(m: Maybe<&2, R.Lease>) -> List<&2, Nat>:
  match m:
    case None{}:
      [0n]
    case Some{R.Lease{r, o}}:
      [1n, r, o]

def w_bytes(+bs: List<&2, Nat>) -> List<&2, Nat>:
  List.length(&2, Nat, bs) <> bs

def w_argv.go(av: List<&2, List<&2, Nat>>) -> List<&2, Nat>:
  match av:
    case Nil{}:
      []
    case Con{+b, t}:
      List.append(&2, Nat, w_bytes(b), w_argv.go(t))

def w_argv(+av: List<&2, List<&2, Nat>>) -> List<&2, Nat>:
  List.length(&2, List<&2, Nat>, av) <> w_argv.go(av)

def w_running(r: R.Running) -> Nat:
  match r:
    case R.NotRunning{}:
      0n
    case R.RRunning{}:
      1n
    case R.RAwaitingAuth{}:
      2n
    case R.RCancelling{}:
      3n

def w_cancel(d: R.CancelD) -> Nat:
  match d:
    case R.DSendCancel{}:
      0n
    case R.DIgnore{}:
      1n
    case R.DDropQueued{}:
      2n

def w_garg1(a: R.GArg) -> List<&2, Nat>:
  [w_garg(a)]

def w_bool1(b: Bool) -> List<&2, Nat>:
  [w_bool(b)]

def w_c02(c: C02) -> List<&2, Nat>:
  match c:
    case C02{a, b, s}:
      List.append(&2, Nat, w_index(a), List.append(&2, Nat, w_index(b), [w_bool(s)]))

def w_c01(c: C01) -> List<&2, Nat>:
  match c:
    case C01{k, h, i, +rs, st, d, rb, o, a}:
      w_rclass(k) <> List.append(&2, Nat, w_head(h), List.append(&2, Nat, w_index(i), List.append(&2, Nat, w_refs(rs), List.append(&2, Nat, w_stash_at(st), List.append(&2, Nat, w_discard(d), List.append(&2, Nat, w_rebase(rb), List.append(&2, Nat, w_obs(o), [w_class(a)])))))))

def w_csnap(c: CSnap) -> List<&2, Nat>:
  match c:
    case CSnap{h, i, +rs, o, a}:
      List.append(&2, Nat, w_head(h), List.append(&2, Nat, w_index(i), List.append(&2, Nat, w_refs(rs), List.append(&2, Nat, w_obs(o), [w_bool(a)]))))

def w_c03a(c: C03a) -> List<&2, Nat>:
  match c:
    case C03a{e, o, a}:
      List.append(&2, Nat, w_opt(~R.UEntry, ~w_uentry, e), List.append(&2, Nat, w_obs(o), w_plan(a)))

def w_c03b(c: C03b) -> List<&2, Nat>:
  match c:
    case C03b{+rs, h, e, eh, ei, st, d, f, o, a}:
      List.append(&2, Nat, w_restores(rs), List.append(&2, Nat, w_hrest(h), w_effect(e) <> List.append(&2, Nat, w_head(eh), List.append(&2, Nat, w_index(ei), List.append(&2, Nat, w_stash_top(st), List.append(&2, Nat, w_discard(d), w_bool(f) <> List.append(&2, Nat, w_obs(o), [w_class(a)])))))))

def w_c03c(c: C03c) -> List<&2, Nat>:
  match c:
    case C03c{e, ok}:
      List.append(&2, Nat, w_uentry(e), [w_bool(ok)])

def w_c03d(c: C03d) -> List<&2, Nat>:
  match c:
    case C03d{e, b, l, af, n, a}:
      w_effect(e) <> List.append(&2, Nat, w_index(b), List.append(&2, Nat, w_index(l), List.append(&2, Nat, w_index(af), List.append(&2, Nat, w_index(n), w_index(a)))))

def w_c04(c: C04) -> List<&2, Nat>:
  match c:
    case C04{s, l, cf, r, p, a}:
      [w_bool(s), w_bool(l), w_bool(cf), w_report(r), w_pend(p), w_fin(a)]

def w_c05a(c: C05a) -> List<&2, Nat>:
  match c:
    case C05a{k, e, o, a}:
      w_control(k) <> List.append(&2, Nat, w_op(e), List.append(&2, Nat, w_obs(o), w_ctl(a)))

def w_c06a(c: C06a) -> List<&2, Nat>:
  match c:
    case C06a{rd, h, t, f, a}:
      w_bool(rd) <> List.append(&2, Nat, w_head(h), List.append(&2, Nat, w_mnat(t), w_bool(f) <> w_pushreq(a)))

def w_c06b(c: C06b) -> List<&2, Nat>:
  match c:
    case C06b{b, h, p, a}:
      b <> List.append(&2, Nat, w_head(h), List.append(&2, Nat, w_phase(p), w_pushrun(a)))

def w_c06c(c: C06c) -> List<&2, Nat>:
  match c:
    case C06c{l, t, ls, u, +av}:
      l <> (t <> List.append(&2, Nat, w_lease(ls), w_bool(u) <> w_argv(av)))

def w_c10(c: C10) -> List<&2, Nat>:
  match c:
    case C10{q, a, rn, qd, mk, amk, d}:
      w_wreq(q) <> List.append(&2, Nat, w_opt(~R.GArg, ~w_garg1, a), w_running(rn) <> (w_bool(qd) <> (w_bool(mk) <> List.append(&2, Nat, w_opt(~Bool, ~w_bool1, amk), [w_cancel(d)]))))

# Echo: each case is its kind then that kind's numbers. Read it typed and
# write it back; None when it does not read.
def echo_case(ns: List<&2, Nat>) -> Maybe<&2, List<&2, Nat>>:
  match ns:
    case Con{1n, t}:
      Maybe.map(&2, C02, List<&2, Nat>, c => 1n <> w_c02(c), whole(C02, p_c02(t)))
    case Con{2n, t}:
      Maybe.map(&2, C01, List<&2, Nat>, c => 2n <> w_c01(c), whole(C01, p_c01(t)))
    case Con{3n, t}:
      Maybe.map(&2, CSnap, List<&2, Nat>, c => 3n <> w_csnap(c), whole(CSnap, p_csnap(t)))
    case Con{4n, t}:
      Maybe.map(&2, C03a, List<&2, Nat>, c => 4n <> w_c03a(c), whole(C03a, p_c03a(t)))
    case Con{5n, t}:
      Maybe.map(&2, C03b, List<&2, Nat>, c => 5n <> w_c03b(c), whole(C03b, p_c03b(t)))
    case Con{6n, t}:
      Maybe.map(&2, C03c, List<&2, Nat>, c => 6n <> w_c03c(c), whole(C03c, p_c03c(t)))
    case Con{7n, t}:
      Maybe.map(&2, C04, List<&2, Nat>, c => 7n <> w_c04(c), whole(C04, p_c04(t)))
    case Con{8n, t}:
      Maybe.map(&2, C05a, List<&2, Nat>, c => 8n <> w_c05a(c), whole(C05a, p_c05a(t)))
    case Con{9n, t}:
      Maybe.map(&2, C06a, List<&2, Nat>, c => 9n <> w_c06a(c), whole(C06a, p_c06a(t)))
    case Con{10n, t}:
      Maybe.map(&2, C06b, List<&2, Nat>, c => 10n <> w_c06b(c), whole(C06b, p_c06b(t)))
    case Con{11n, t}:
      Maybe.map(&2, C06c, List<&2, Nat>, c => 11n <> w_c06c(c), whole(C06c, p_c06c(t)))
    case Con{12n, t}:
      Maybe.map(&2, C10, List<&2, Nat>, c => 12n <> w_c10(c), whole(C10, p_c10(t)))
    case Con{13n, t}:
      Maybe.map(&2, C03d, List<&2, Nat>, c => 13n <> w_c03d(c), whole(C03d, p_c03d(t)))
    case Con{15n, t}:
      Maybe.map(&2, DW.Case7, List<&2, Nat>, c => 15n <> DW.w_case7(c), DW.whole(DW.Case7, DW.p_case7(t)))
    case _:
      None{}
