# Runner for the decision conformance tests (F4): reads one frame from
# stdin. Mode 0 prints `echo <hex>` (the frame read typed and written
# back); mode 40 prints one verdict line per case: `<i> ok`,
# `<i> fail <code>` (the app decided otherwise than the reference) or
# `<i> pre <code>` (the case breaks the wire contract: a recorder bug).
#
# covers: crates/harness/src/record.rs (the decisions it records) and
#   crates/harness/tests/decision_conformance.rs (law_15_*), through
#   ./REF.bend, ./WIRE.bend and ../diff/RUN.bend (law7.go, imported)
# sync: 815faa7
#
# Only this file does IO. The verdicts below compare the app's decision
# with the reference's; they decide nothing on their own.
import Base
import ./REF.bend as R
import ./WIRE.bend as W
import ../diff/RUN.bend as DR
import ../diff/WIRE.bend as DW

type V is Data:
  VOk{}
  VFail{code: String}
  VPre{code: String}

def guardv(c: Bool, +code: String, k: V) -> V:
  match c:
    case False{}:
      VFail{code}
    case True{}:
      k

def prev(c: Bool, +code: String, k: V) -> V:
  match c:
    case False{}:
      VPre{code}
    case True{}:
      k

# ================================================================ codes

def code_name(k: R.Code) -> String:
  match k:
    case R.KLock{}:
      "R01a:lock"
    case R.KHead{}:
      "R01b:head"
    case R.KIndex{}:
      "R01b:index"
    case R.KTake{}:
      "R01c"
    case R.KOurs{}:
      "R01d"
    case R.KRefs{}:
      "R01e:refs"
    case R.KStash{}:
      "R01e:stash"
    case R.KFile{}:
      "R01e:file"
    case R.KStep{}:
      "R05b:step"
    case R.KOriginUnreadable{}:
      "R05b:origin-unreadable"
    case R.KOrigin{}:
      "R05b:origin"
    case R.KTip{}:
      "R05b:tip"
    case R.KPatch{}:
      "R05b:patch"
    case R.KBusy{}:
      "R05b:busy"
    case R.XCheck{}:
      "R03b:check"
    case R.XStash{}:
      "R03b:stash"
    case R.XDiscard{}:
      "R03b:discard"
    case R.XHead{}:
      "R03b:head"
    case R.XFlags{}:
      "R03b:flags"
    case R.XAcquire{}:
      "R03b:acquire"
    case R.XCas{}:
      "R03b:cas"

def is_flags(k: R.Code) -> Bool:
  match k:
    case R.XFlags{}:
      True{}
    case _:
      False{}

def refused_as(+k: R.Code, a: W.AppClass) -> V:
  match a:
    case W.ARefused{}:
      VOk{}
    case W.ARan{}:
      VFail{code_name(k) ++ ":accept"}
    case W.ARefusedFlags{}:
      VFail{code_name(k) ++ ":flags"}

def flags_as(+k: R.Code, a: W.AppClass) -> V:
  match a:
    case W.ARefusedFlags{}:
      VOk{}
    case W.ARan{}:
      VFail{code_name(k) ++ ":accept"}
    case W.ARefused{}:
      VFail{code_name(k) ++ ":refuse"}

# The reference's first refusal (or Pass) against the app's class.
def compare(+fname: String, r: R.Chk, +a: W.AppClass) -> V:
  match r:
    case R.Pass{}:
      match a:
        case W.ARan{}:
          VOk{}
        case W.ARefused{}:
          VFail{fname ++ ":refuse"}
        case W.ARefusedFlags{}:
          VFail{fname ++ ":flags"}
    case R.Refuse{+k}:
      Bool.pick(V, is_flags(k), flags_as(k, a), refused_as(k, a))

# ================================================================ R02, R01, SNAP

def v02(c: W.C02) -> V:
  match c:
    case W.C02{a, b, s}:
      guardv(R.bool_eq(s, R.id_eq(R.index_id(a), R.index_id(b))), "R02", VOk{})

def discard_files(d: R.DiscardAt) -> R.WFile & R.WFile:
  match d:
    case R.NoDiscard{}:
      (R.FAbsent{}, R.FAbsent{})
    case R.DiscardAt{a, f}:
      (a, f)

def is_no_discard(d: R.DiscardAt) -> Bool:
  match d:
    case R.NoDiscard{}:
      True{}
    case R.DiscardAt{_, _}:
      False{}

# Discard runners need the file; no other runner reads one.
def discard_fits(c: R.Class, +d: R.DiscardAt) -> Bool:
  match c:
    case R.CDiscard{}:
      Bool.not(is_no_discard(d))
    case R.CPatchWorktree{}:
      Bool.not(is_no_discard(d))
    case _:
      is_no_discard(d)

# A guarded rebase is a rebase.
def rebase_fits(r: R.Rebase) -> Bool:
  match r:
    case R.RbGuarded{op}:
      R.is_rebase(op)
    case _:
      True{}

def v01.go(+c: R.Class, +h: R.Head, +i: R.Index, +rs: List<&2, R.RefV>, +st: R.StashAt, files: R.WFile & R.WFile, +rb: R.Rebase, +o: R.Obs, +a: W.AppClass) -> V:
  (ef, ff) = files
  compare("R01", R.execute_prechecks(c, R.Pre{h, i, rs, st, ef, ff, rb}, o), a)

def v01(c: W.C01) -> V:
  match c:
    case W.C01{+k, +h, +i, +rs, +st, +d, +rb, +o, +a}:
      prev(discard_fits(k, d), "discard", prev(rebase_fits(rb), "rebase", v01.go(k, h, i, rs, st, discard_files(d), rb, o, a)))

def vsnap.go(r: R.Chk, a: Bool) -> V:
  match r:
    case R.Pass{}:
      guardv(a, "SNAP:refuse", VOk{})
    case R.Refuse{k}:
      guardv(Bool.not(a), "SNAP:" ++ code_name(k) ++ ":accept", VOk{})

# The snapshot's own codes: `SNAP:<first refusal>:accept` or `SNAP:refuse`.
def vsnap(c: W.CSnap) -> V:
  match c:
    case W.CSnap{+h, +i, +rs, +o, a}:
      vsnap.go(R.snapshot_prechecks(h, i, rs, o), a)

# ================================================================ R03

def why_name(w: R.UWhy) -> String:
  match w:
    case R.UNothing{}:
      "nothing"
    case R.UNotUndoable{_}:
      "not-undoable"
    case R.UChangedRef{_}:
      "ref"
    case R.UChangedHead{}:
      "head"
    case R.UChangedIndex{}:
      "index"
    case R.UBusy{}:
      "busy"

def uwhy_eq(a: R.UWhy, b: R.UWhy) -> Bool:
  match a b:
    case R.UNothing{} R.UNothing{}:
      True{}
    case R.UNotUndoable{x} R.UNotUndoable{y}:
      R.why_eq(x, y)
    case R.UChangedRef{x} R.UChangedRef{y}:
      Nat.is_eq(x, y)
    case R.UChangedHead{} R.UChangedHead{}:
      True{}
    case R.UChangedIndex{} R.UChangedIndex{}:
      True{}
    case R.UBusy{} R.UBusy{}:
      True{}
    case _ _:
      False{}

def restore_eq(a: R.Restore, b: R.Restore) -> Bool:
  match a b:
    case R.Restore{n1, e1, r1} R.Restore{n2, e2, r2}:
      Bool.and(Nat.is_eq(n1, n2), Bool.and(R.mnat_eq(e1, e2), R.mnat_eq(r1, r2)))

def restores_eq(a: List<&2, R.Restore>, b: List<&2, R.Restore>) -> Bool:
  match a b:
    case Nil{} Nil{}:
      True{}
    case Con{x, xt} Con{y, yt}:
      Bool.and(restore_eq(x, y), restores_eq(xt, yt))
    case _ _:
      False{}

def hrest_eq(a: Maybe<&2, R.HRest>, b: Maybe<&2, R.HRest>) -> Bool:
  match a b:
    case None{} None{}:
      True{}
    case Some{R.HRSymbolic{x}} Some{R.HRSymbolic{y}}:
      Nat.is_eq(x, y)
    case Some{R.HRBranch{x}} Some{R.HRBranch{y}}:
      Nat.is_eq(x, y)
    case Some{R.HRDetached{x}} Some{R.HRDetached{y}}:
      Nat.is_eq(x, y)
    case _ _:
      False{}

def effect_eq(a: R.Effect, b: R.Effect) -> Bool:
  match a b:
    case R.ERewrites{} R.ERewrites{}:
      True{}
    case R.ERestoreBytes{} R.ERestoreBytes{}:
      True{}
    case R.EUntouched{} R.EUntouched{}:
      True{}
    case R.ERewritesTree{} R.ERewritesTree{}:
      True{}
    case _ _:
      False{}

def mmnat_eq(a: Maybe<&2, Maybe<&2, Nat>>, b: Maybe<&2, Maybe<&2, Nat>>) -> Bool:
  match a b:
    case None{} None{}:
      True{}
    case Some{x} Some{y}:
      R.mnat_eq(x, y)
    case _ _:
      False{}

def v03a.go(r: R.Plan, a: R.Plan) -> V:
  match r a:
    case R.PRefuse{+w} R.PRefuse{x}:
      guardv(uwhy_eq(w, x), "R03a:" ++ why_name(w), VOk{})
    case R.PRefuse{w} R.PReplay{_, _, _, _, _}:
      VFail{"R03a:" ++ why_name(w) ++ ":accept"}
    case R.PReplay{_, _, _, _, _} R.PRefuse{_}:
      VFail{"R03a:refuse"}
    case R.PReplay{rs, h, e, s, d} R.PReplay{rs2, h2, e2, s2, d2}:
      guardv(Bool.and(restores_eq(rs, rs2), Bool.and(hrest_eq(h, h2), Bool.and(effect_eq(e, e2), Bool.and(mmnat_eq(s, s2), R.bool_eq(d, d2))))), "R03a:replay", VOk{})

def v03a(c: W.C03a) -> V:
  match c:
    case W.C03a{e, +o, a}:
      v03a.go(R.undo_plan(e, o), a)

def v03b(c: W.C03b) -> V:
  match c:
    case W.C03b{+rs, +h, +e, +eh, +ei, +st, +d, +f, +o, a}:
      compare("R03b", R.undo_replay(rs, h, e, eh, ei, st, d, f, o), a)

def v03c(c: W.C03c) -> V:
  match c:
    case W.C03c{e, ok}:
      guardv(R.bool_eq(ok, R.entry_ok(e)), "R03c", VOk{})

def v03d(c: W.C03d) -> V:
  match c:
    case W.C03d{e, b, +l, af, n, a}:
      guardv(R.id_eq(R.index_id(R.next_after_index(e, b, l, af, n)), R.index_id(a)), "R03d", VOk{})

# ================================================================ R04

def report_eq(a: R.Report, b: R.Report) -> Bool:
  match a b:
    case R.RSucceeded{} R.RSucceeded{}:
      True{}
    case R.RCancelled{} R.RCancelled{}:
      True{}
    case R.RFailed{} R.RFailed{}:
      True{}
    case _ _:
      False{}

def fin_eq(a: R.Fin, b: R.Fin) -> Bool:
  match a b:
    case R.FSettle{} R.FSettle{}:
      True{}
    case R.FPrune{} R.FPrune{}:
      True{}
    case R.FRewind{} R.FRewind{}:
      True{}
    case R.FRestore{} R.FRestore{}:
      True{}
    case R.FKeep{} R.FKeep{}:
      True{}
    case _ _:
      False{}

# Some `success` and `stopped` (only with a cancel sent) for which the
# shell reports `rep`: R04a over what the wire does not carry.
def report_possible(+sent: Bool, +landed: Bool, +rep: R.Report) -> Bool:
  +by_git = Bool.or(report_eq(R.shell_report(True{}, False{}, landed), rep), report_eq(R.shell_report(False{}, False{}, landed), rep))
  +by_stop = Bool.and(sent, Bool.or(report_eq(R.shell_report(True{}, True{}, landed), rep), report_eq(R.shell_report(False{}, True{}, landed), rep)))
  Bool.or(by_git, by_stop)

def is_pend_recording(p: R.Pend) -> Bool:
  match p:
    case R.PRecording{}:
      True{}
    case _:
      False{}

def is_failed(r: R.Report) -> Bool:
  match r:
    case R.RFailed{}:
      True{}
    case _:
      False{}

# R04a first (the shell's report), then finish_undo, then the two named
# assumptions of LAWS.bend: git that failed by itself left nothing unless it
# stopped on a conflict (git_failure_is_atomic), and an op is never reported
# Succeeded before its snapshot was (Recording with Succeeded prunes a landed
# write's point).
def v04(c: W.C04) -> V:
  match c:
    case W.C04{+sent, +landed, +conflicted, +rep, +p, +a}:
      +ok = R.is_succeeded(rep)
      guardv(report_possible(sent, landed, rep), "R04a", guardv(fin_eq(R.finish_undo(p, True{}, True{}, ok), a), "R04b", guardv(Bool.not(Bool.and(is_failed(rep), Bool.and(landed, Bool.not(conflicted)))), "R04b:atomic", guardv(Bool.not(Bool.and(is_pend_recording(p), ok)), "R04b:recording", VOk{}))))

# ================================================================ R05a, R06, R10

def cwhy_eq(a: R.CWhy, b: R.CWhy) -> Bool:
  match a b:
    case R.CNotInProgress{} R.CNotInProgress{}:
      True{}
    case R.CPhaseChanged{} R.CPhaseChanged{}:
      True{}
    case R.CUnresolved{x} R.CUnresolved{y}:
      Nat.is_eq(x, y)
    case R.CStagedChanges{} R.CStagedChanges{}:
      True{}
    case R.CSkipNotAvailable{} R.CSkipNotAvailable{}:
      True{}
    case _ _:
      False{}

def ctl_eq(a: R.Ctl, b: R.Ctl) -> Bool:
  match a b:
    case R.CtlPass{} R.CtlPass{}:
      True{}
    case R.CtlRefuse{x} R.CtlRefuse{y}:
      cwhy_eq(x, y)
    case _ _:
      False{}

def v05a(c: W.C05a) -> V:
  match c:
    case W.C05a{k, e, +o, a}:
      guardv(ctl_eq(R.plan_control(k, e, R.Obs.phase(o)), a), "R05a", VOk{})

def pushreq_eq(a: R.PushReq, b: R.PushReq) -> Bool:
  match a b:
    case R.PRNotRead{} R.PRNotRead{}:
      True{}
    case R.PRNoBranch{} R.PRNoBranch{}:
      True{}
    case R.PRNoRemoteValue{} R.PRNoRemoteValue{}:
      True{}
    case R.PREnqueue{x} R.PREnqueue{y}:
      R.mnat_eq(x, y)
    case _ _:
      False{}

def pushrun_eq(a: R.PushRun, b: R.PushRun) -> Bool:
  match a b:
    case R.PDBranchChanged{} R.PDBranchChanged{}:
      True{}
    case R.PDRepoBusy{} R.PDRepoBusy{}:
      True{}
    case R.PDRun{} R.PDRun{}:
      True{}
    case _ _:
      False{}

def v06a(c: W.C06a) -> V:
  match c:
    case W.C06a{rd, h, t, f, a}:
      guardv(pushreq_eq(R.request_push(rd, h, f, t), a), "R06a", VOk{})

def v06b(c: W.C06b) -> V:
  match c:
    case W.C06b{b, h, p, a}:
      guardv(pushrun_eq(R.dispatch_push(b, h, p), a), "R06b", VOk{})

# ---------------------------------------------------------------- R06c bytes

def bytes_eq(a: List<&2, Nat>, b: List<&2, Nat>) -> Bool:
  match a b:
    case Nil{} Nil{}:
      True{}
    case Con{x, xt} Con{y, yt}:
      Bool.and(Nat.is_eq(x, y), bytes_eq(xt, yt))
    case _ _:
      False{}

# `bs` starts with `p`; the rest after it.
def strip(p: List<&2, Nat>, bs: List<&2, Nat>) -> Maybe<&2, List<&2, Nat>>:
  match p bs:
    case Nil{} _:
      Some{bs}
    case Con{x, pt} Con{+y, bt}:
      Bool.pick(Maybe<&2, List<&2, Nat>>, Nat.is_eq(x, y), strip(pt, bt), None{})
    case Con{_, _} Nil{}:
      None{}

def has_colon(bs: List<&2, Nat>) -> Bool:
  match bs:
    case Nil{}:
      False{}
    case Con{b, t}:
      Bool.or(Nat.is_eq(b, 58n), has_colon(t))

def nonempty(bs: List<&2, Nat>) -> Bool:
  Bool.not(List.is_empty(&2, Nat, bs))

# The bytes before the first `:` and after it.
def before_colon(bs: List<&2, Nat>) -> List<&2, Nat>:
  match bs:
    case Nil{}:
      []
    case Con{+b, t}:
      Bool.pick(List<&2, Nat>, Nat.is_eq(b, 58n), [], b <> before_colon(t))

def after_colon(bs: List<&2, Nat>) -> List<&2, Nat>:
  match bs:
    case Nil{}:
      []
    case Con{+b, +t}:
      Bool.pick(List<&2, Nat>, Nat.is_eq(b, 58n), t, after_colon(t))

def heads() -> List<&2, Nat>:
  R.str("refs/heads/")

# `refs/heads/<x>` with a non-empty x.
def branch_ref_bytes.go(m: Maybe<&2, List<&2, Nat>>) -> Bool:
  match m:
    case None{}:
      False{}
    case Some{rest}:
      nonempty(rest)

def branch_ref_bytes(bs: List<&2, Nat>) -> Bool:
  branch_ref_bytes.go(strip(heads(), bs))

# `<remote ref>:<oid>` after the option name; `<local>:<to>` for a refspec.
def pair_ok(+bs: List<&2, Nat>, +right_is_ref: Bool) -> Bool:
  Bool.and(has_colon(bs), Bool.and(branch_ref_bytes(before_colon(bs)), Bool.pick(Bool, right_is_ref, branch_ref_bytes(after_colon(bs)), nonempty(after_colon(bs)))))

def lease_ok(m: Maybe<&2, List<&2, Nat>>) -> Bool:
  match m:
    case None{}:
      False{}
    case Some{+rest}:
      pair_ok(rest, False{})

def arg_ok(a: R.Arg, +bs: List<&2, Nat>) -> Bool:
  match a:
    case R.ALit{l}:
      bytes_eq(l, bs)
    case R.ALease{_, _}:
      lease_ok(strip(R.str("--force-with-lease="), bs))
    case R.ARemote{}:
      match bs:
        case Nil{}:
          False{}
        case Con{b, _}:
          Bool.not(Nat.is_eq(b, 45n))
    case R.ASpec{_, _}:
      pair_ok(bs, True{})

def argv_ok(as: List<&2, R.Arg>, av: List<&2, List<&2, Nat>>) -> Bool:
  match as av:
    case Nil{} Nil{}:
      True{}
    case Con{a, at} Con{+b, bt}:
      Bool.and(arg_ok(a, b), argv_ok(at, bt))
    case _ _:
      False{}

def v06c(c: W.C06c) -> V:
  match c:
    case W.C06c{l, t, ls, u, av}:
      guardv(argv_ok(R.push_argv(l, t, ls, u), av), "R06c:argv", VOk{})

# ---------------------------------------------------------------- R10

def garg_eq(+a: R.GArg, +b: R.GArg) -> Bool:
  Nat.is_eq(W.w_garg(a), W.w_garg(b))

def member(xs: List<&2, R.GArg>, +a: R.GArg) -> Bool:
  match xs:
    case Nil{}:
      False{}
    case Con{x, t}:
      Bool.or(garg_eq(x, a), member(t, a))

def cancel_eq(a: R.CancelD, b: R.CancelD) -> Bool:
  match a b:
    case R.DSendCancel{} R.DSendCancel{}:
      True{}
    case R.DIgnore{} R.DIgnore{}:
      True{}
    case R.DDropQueued{} R.DDropQueued{}:
      True{}
    case _ _:
      False{}

def mbool_eq(a: Maybe<&2, Bool>, b: Maybe<&2, Bool>) -> Bool:
  match a b:
    case None{} None{}:
      True{}
    case Some{x} Some{y}:
      R.bool_eq(x, y)
    case _ _:
      False{}

# Requests with no GitArgs in the law (args_of empty) take any args.
def args_fit(+r: R.WReq, m: Maybe<&2, R.GArg>) -> Bool:
  match m:
    case None{}:
      True{}
    case Some{+a}:
      Bool.or(List.is_empty(&2, R.GArg, R.args_of(r)), member(R.args_of(r), a))

def v10(c: W.C10) -> V:
  match c:
    case W.C10{+q, +a, rn, qd, mk, amk, d}:
      prev(args_fit(q, a), "args", guardv(R.bool_eq(mk, R.may_kill(q)), "R10:may-kill", guardv(mbool_eq(amk, Maybe.map(&2, R.GArg, Bool, x => R.args_may_kill(x), a)), "R10:args", guardv(cancel_eq(R.cancel(rn, qd, q), d), "R10:cancel", VOk{}))))

# ---------------------------------------------------------------- L15

def v15(v: DR.V) -> V:
  match v:
    case DR.VOk{}:
      VOk{}
    case DR.VFail{c}:
      VFail{"L15:" ++ c}
    case DR.VPre{c}:
      VPre{"L15:" ++ c}

# ================================================================ batch

def read(~A: Data, ~f: A -> V, m: Maybe<&2, A>) -> V:
  match m:
    case None{}:
      VPre{"unreadable-case"}
    case Some{c}:
      f(c)

def l15(c: DW.Case7) -> V:
  v15(DR.law7.go(15n, c))

def verdict(c: List<&2, Nat>) -> V:
  match c:
    case Con{1n, t}:
      read(~W.C02, ~v02, W.whole(W.C02, W.p_c02(t)))
    case Con{2n, t}:
      read(~W.C01, ~v01, W.whole(W.C01, W.p_c01(t)))
    case Con{3n, t}:
      read(~W.CSnap, ~vsnap, W.whole(W.CSnap, W.p_csnap(t)))
    case Con{4n, t}:
      read(~W.C03a, ~v03a, W.whole(W.C03a, W.p_c03a(t)))
    case Con{5n, t}:
      read(~W.C03b, ~v03b, W.whole(W.C03b, W.p_c03b(t)))
    case Con{6n, t}:
      read(~W.C03c, ~v03c, W.whole(W.C03c, W.p_c03c(t)))
    case Con{7n, t}:
      read(~W.C04, ~v04, W.whole(W.C04, W.p_c04(t)))
    case Con{8n, t}:
      read(~W.C05a, ~v05a, W.whole(W.C05a, W.p_c05a(t)))
    case Con{9n, t}:
      read(~W.C06a, ~v06a, W.whole(W.C06a, W.p_c06a(t)))
    case Con{10n, t}:
      read(~W.C06b, ~v06b, W.whole(W.C06b, W.p_c06b(t)))
    case Con{11n, t}:
      read(~W.C06c, ~v06c, W.whole(W.C06c, W.p_c06c(t)))
    case Con{12n, t}:
      read(~W.C10, ~v10, W.whole(W.C10, W.p_c10(t)))
    case Con{13n, t}:
      read(~W.C03d, ~v03d, W.whole(W.C03d, W.p_c03d(t)))
    case Con{15n, t}:
      read(~DW.Case7, ~l15, DW.whole(DW.Case7, DW.p_case7(t)))
    case _:
      VPre{"unknown-kind"}

def show_v(+i: Nat, v: V) -> String:
  match v:
    case VOk{}:
      Nat.show(i) ++ " ok"
    case VFail{c}:
      Nat.show(i) ++ " fail " ++ c
    case VPre{c}:
      Nat.show(i) ++ " pre " ++ c

def print_all(cs: List<&2, List<&2, Nat>>, +i: Nat) -> IO(Unit):
  match cs:
    case Nil{}:
      IO.pure(Unit, Unit{})
    case Con{c, t}:
      do IO<Unit>:
        IO.print(show_v(i, verdict(c)))
        print_all(t, 1n+i)

# ---------------------------------------------------------------- echo

def mcons_n(a: Maybe<&2, List<&2, Nat>>, b: Maybe<&2, List<&2, List<&2, Nat>>>) -> Maybe<&2, List<&2, List<&2, Nat>>>:
  match a:
    case None{}:
      None{}
    case Some{x}:
      match b:
        case None{}:
          None{}
        case Some{xs}:
          Some{x <> xs}

def echo_all(cs: List<&2, List<&2, Nat>>) -> Maybe<&2, List<&2, List<&2, Nat>>>:
  match cs:
    case Nil{}:
      Some{[]}
    case Con{c, t}:
      mcons_n(W.echo_case(c), echo_all(t))

# ---------------------------------------------------------------- main

def to_nats(bs: List<&2, U32>, acc: List<&2, Nat>) -> List<&2, Nat>:
  match bs:
    case Nil{}:
      List.reverse(&2, Nat, acc)
    case Con{b, t}:
      to_nats(t, U32.to_nat(b) <> acc)

def run_echo(m: Maybe<&2, List<&2, List<&2, Nat>>>) -> IO(Unit):
  match m:
    case None{}:
      IO.die(Unit, 3, "echo: a case does not read")
    case Some{cs}:
      IO.print("echo " ++ DR.hex_go(List.reverse(&2, Nat, W.encode(W.Frame{0n, cs})), ""))

def run_frame(m: Maybe<&2, W.Frame>) -> IO(Unit):
  match m:
    case None{}:
      IO.die(Unit, 2, "bad frame")
    case Some{W.Frame{mode, cs}}:
      match mode:
        case 0n:
          run_echo(echo_all(cs))
        case 40n:
          print_all(cs, 0n)
        case _:
          IO.die(Unit, 4, "unknown mode")

def finish(p: File & Result<&1, &1, U32 & String, List<&2, U32>>) -> IO(Unit):
  match p:
    case (f, r):
      do IO<Unit>:
        File.close(f)
        bs : List<&2, U32> <- IO.pass(List<&2, U32>, r)
        run_frame(W.decode(to_nats(bs, [])))

def main() -> IO(Unit):
  do IO<Unit>:
    f : File <- IO.try(File, File.open("/dev/stdin", "r"))
    p : File & Result<&1, &1, U32 & String, List<&2, U32>> <- File.read_bytes(f, 268435456)
    finish(p)
