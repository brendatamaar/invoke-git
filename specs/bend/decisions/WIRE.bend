# Wire format for the decision conformance tests (F4): the contract between
# the recorder (crates/harness/src/record.rs, Rust encoder) and RUN.bend.
#
# covers: crates/harness/src/record.rs (the encoder this decodes)
# sync: unconfirmed
#
# STATUS: skeleton written by the orchestrator. The layout below is fixed;
# the bend-decisions subagent writes the code (LEB128 and frame copied from
# specs/bend/diff/WIRE.bend, typed readers per kind, the round-trip law in
# LAWS.bend/PROOF.bend). Changing a layout needs both sides changed in the
# same commit.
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
# 7  R04   cancel_sent:Bool landed:Bool report:(0 Succeeded | 1 Cancelled
#          | 2 Failed) pending:(0 Recording | 1 Taken | 2 Replaying
#          | 3 other) app:(0 Settle | 1 Prune | 2 Rewind | 3 Restore
#          | 4 Keep)
#          report is the shell's OpOutcome, app the core's finish_undo.
#          Failed && !cancel_sent && landed is the named assumption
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
# 15 L15   the F3 diff Case7 layout (crates/diff/tests/conformance.rs),
#          checked with specs/bend/diff/REF.bend `expected`.
#
# ---------------------------------------------------------------- codes
#
# `fail` codes name the function and the first refusal:
#   R02 | R01a:lock | R01b:head | R01b:index | R01c | R01d | R01e:refs
#   | R01e:stash | R01e:file | R05b:<step|origin-unreadable|origin|tip
#   |patch|busy> | SNAP | R03a:<reason> | R03b:<check|stash|discard
#   |head|flags|acquire|cas> | R03c | R04a | R04b | R04b:atomic | R05a
#   | R06a | R06b | R06c | R10 | L15
# with `:accept` appended when the app ran where the reference refused,
# e.g. `fail R01a:lock` = the app ran with index.lock held.
import Base
