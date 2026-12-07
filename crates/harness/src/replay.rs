//! F6 model-to-code replay (`docs/phases/F6-model-to-code-replay.md` §2–§3).
//!
//! A Quint trace (ITF, [`crate::itf`]) is played on the real core and shell:
//! every model action becomes exactly one action on the code ([`translate`]),
//! the commands a `core::step` returns wait in a command scheduler
//! ([`crate::app::Schedule`]) until the trace takes the matching shell step,
//! and outside processes act in the middle of a shell operation through the
//! opt-in `shell::probe::StepHook`. Each trace is judged three ways at once:
//!
//! 1. the plain-git twin (index, `HEAD`, refs, worktree, no stray
//!    `index.lock`) after every stable step ([`crate::replay_driver`]);
//! 2. the Bend reference of the decisions the app took (F4 `Recorder`);
//! 3. the abstract state: the F5 projection of what the code did
//!    ([`crate::trace::Projections`]) against the model's state `states[k]`
//!    at every step `k` ([`compare`]), under the same field mapping as the
//!    F5 TLC wrappers in `specs/quint/trace/*Trace.tla`.
//!
//! This module holds the pure half: the 1:1 translators, the model-side
//! observation and the comparison. No IO.

use std::collections::BTreeMap;
use std::fmt;

use crate::itf::{self, Itf, ItfTrace};

/// The five Quint models with replayable traces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Model {
    /// `specs/quint/refresh_vs_user.qnt` (Model 1).
    RefreshVsUser,
    /// `specs/quint/fetch_vs_local.qnt` (Model 2).
    FetchVsLocal,
    /// `specs/quint/cancel.qnt` (Model 3).
    Cancel,
    /// `specs/quint/explore/rebase_flow.qnt` (Model 4).
    RebaseFlow,
    /// `specs/quint/notices_core.qnt` (Model 5).
    NoticesCore,
}

impl Model {
    pub const ALL: [Model; 5] = [
        Model::RefreshVsUser,
        Model::FetchVsLocal,
        Model::Cancel,
        Model::RebaseFlow,
        Model::NoticesCore,
    ];

    /// The directory name under `specs/quint/replay/traces/` (and the module
    /// name of the model).
    pub fn dir_name(self) -> &'static str {
        match self {
            Model::RefreshVsUser => "refresh_vs_user",
            Model::FetchVsLocal => "fetch_vs_local",
            Model::Cancel => "cancel",
            Model::RebaseFlow => "rebase_flow",
            Model::NoticesCore => "notices_core",
        }
    }

    pub fn from_dir_name(name: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.dir_name() == name)
    }
}

impl fmt::Display for Model {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.dir_name())
    }
}

/// How strictly stutter steps are treated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplayMode {
    /// Stored regression traces: `quiescent` and `coreOther` are refused
    /// (design §2).
    Regression,
    /// `cargo xtask replay-fresh`: `quiescent` (and Model 3's trailing
    /// `ended`) are stutters with no code action; `coreOther` stays refused.
    Fresh,
}

// ---- translators ----------------------------------------------------------------

/// Defines one model's action enum with its exact ITF labels, `ALL`, and a
/// strict `from_label` (unknown label: `Err`, never a silent fallback).
macro_rules! model_actions {
    ($(#[$meta:meta])* $name:ident { $($variant:ident = $label:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name {
            $($variant,)+
        }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant,)+];

            pub fn label(self) -> &'static str {
                match self {
                    $($name::$variant => $label,)+
                }
            }

            pub fn from_label(label: &str) -> Option<Self> {
                match label {
                    $($label => Some($name::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

model_actions! {
    /// `refresh_vs_user.qnt` `step` (plus `coreOther`, `quiescent`).
    M1 {
        UserFileStage = "userFileStage",
        UserPatchStage = "userPatchStage",
        UserCommit = "userCommit",
        UserDiscardPatch = "userDiscardPatch",
        UserDiscardPath = "userDiscardPath",
        UserUndo = "userUndo",
        UserRunGitPlain = "userRunGitPlain",
        UserCancelQueued = "userCancelQueued",
        UserRemoveStaleLock = "userRemoveStaleLock",
        UserRefresh = "userRefresh",
        WatcherFire = "watcherFire",
        ShellReadIndex = "shellReadIndex",
        ShellReadLock = "shellReadLock",
        CoreStateRead = "coreStateRead",
        ShellReadFailed = "shellReadFailed",
        CoreReadFailed = "coreReadFailed",
        ShUndoSnap = "shUndoSnap",
        CoreUndoSnapshotTaken = "coreUndoSnapshotTaken",
        ShCheckLock = "shCheckLock",
        ShCheckValues = "shCheckValues",
        ShCheckRefs = "shCheckRefs",
        ShCheckStash = "shCheckStash",
        ShRebaseCheck = "shRebaseCheck",
        ShSequencerRecheck = "shSequencerRecheck",
        ShAcquire = "shAcquire",
        ShGitCheck = "shGitCheck",
        ShGitRun = "shGitRun",
        ShVerify = "shVerify",
        ShInstall = "shInstall",
        ShWorktreeInstall = "shWorktreeInstall",
        ShLockRelease = "shLockRelease",
        CoreOpFinished = "coreOpFinished",
        ShellRemoveLock = "shellRemoveLock",
        CoreStaleLockRemoved = "coreStaleLockRemoved",
        OutsideWorktreeEdit = "outsideWorktreeEdit",
        OutsideLock = "outsideLock",
        OutsideRelease = "outsideRelease",
        OutsideCrash = "outsideCrash",
        CoreOther = "coreOther",
        Quiescent = "quiescent",
    }
}

model_actions! {
    /// `fetch_vs_local.qnt` `step`.
    M2 {
        RemoteMoves = "remoteMoves",
        OutsideFetch = "outsideFetch",
        UserCommit = "userCommit",
        UserRequestFetch = "userRequestFetch",
        UserRequestPush = "userRequestPush",
        ShellFetchDone = "shellFetchDone",
        ShellPushDone = "shellPushDone",
        CoreOpFinished = "coreOpFinished",
        CoreStateRead = "coreStateRead",
        CoreOther = "coreOther",
        Quiescent = "quiescent",
    }
}

model_actions! {
    /// `cancel.qnt` `step`. `gitStep`/`gitFails`/`gitDies` are git's own
    /// unobservable sub-steps (design §2, limit 1).
    M3 {
        UserCancel = "userCancel",
        ShellCancel = "shellCancel",
        ShellPoll = "shellPoll",
        ShellCheckCancel = "shellCheckCancel",
        ShellOutcome = "shellOutcome",
        CoreOpFinished = "coreOpFinished",
        GitStep = "gitStep",
        GitFails = "gitFails",
        GitDies = "gitDies",
        CoreOther = "coreOther",
        Ended = "ended",
    }
}

model_actions! {
    /// `explore/rebase_flow.qnt` `step`.
    M4 {
        UserEditPlan = "userEditPlan",
        UserStartRebase = "userStartRebase",
        UserAbort = "userAbort",
        UserRebaseCancel = "userRebaseCancel",
        UserContinue = "userContinue",
        UserSkip = "userSkip",
        UserResolve = "userResolve",
        UserReplay = "userReplay",
        UserForcePush = "userForcePush",
        UserCancelQueued = "userCancelQueued",
        ShellUndoSnapshot = "shellUndoSnapshot",
        CoreUndoSnapshotTaken = "coreUndoSnapshotTaken",
        ShellCheck = "shellCheck",
        ShellRecheck = "shellRecheck",
        GitRun = "gitRun",
        CoreOpFinished = "coreOpFinished",
        ShellRead = "shellRead",
        CoreStateRead = "coreStateRead",
        CoreReadFailed = "coreReadFailed",
        WatcherEvent = "watcherEvent",
        UserRefresh = "userRefresh",
        OutsideContinue = "outsideContinue",
        OutsideSkip = "outsideSkip",
        OutsideResolve = "outsideResolve",
        OutsideAbort = "outsideAbort",
        OutsideRebaseDir = "outsideRebaseDir",
        OutsideRebaseDetach = "outsideRebaseDetach",
        OutsideMerge = "outsideMerge",
        OutsideOther = "outsideOther",
        CoreOther = "coreOther",
        Quiescent = "quiescent",
    }
}

model_actions! {
    /// `notices_core.qnt` `step`.
    M5 {
        UserRequest = "userRequest",
        UserRefused = "userRefused",
        UserCancel = "userCancel",
        UserRemoveLock = "userRemoveLock",
        UserDismiss = "userDismiss",
        OpFinished = "opFinished",
        ReadFails = "readFails",
        ReadLands = "readLands",
        DiskChanged = "diskChanged",
        LockFlip = "lockFlip",
        CoreOther = "coreOther",
        Quiescent = "quiescent",
    }
}

/// One model action, translated 1:1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    M1(M1),
    M2(M2),
    M3(M3),
    M4(M4),
    M5(M5),
}

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Action::M1(a) => a.label(),
            Action::M2(a) => a.label(),
            Action::M3(a) => a.label(),
            Action::M4(a) => a.label(),
            Action::M5(a) => a.label(),
        }
    }

    /// No code action at all: a stutter of the model.
    pub fn is_stutter(self) -> bool {
        matches!(
            self,
            Action::M1(M1::Quiescent)
                | Action::M2(M2::Quiescent)
                | Action::M3(M3::Ended)
                | Action::M4(M4::Quiescent)
                | Action::M5(M5::Quiescent)
        )
    }

    pub fn is_core_other(self) -> bool {
        matches!(
            self,
            Action::M1(M1::CoreOther)
                | Action::M2(M2::CoreOther)
                | Action::M3(M3::CoreOther)
                | Action::M4(M4::CoreOther)
                | Action::M5(M5::CoreOther)
        )
    }

    /// Model 3: git's own sub-steps, not observable in a real `git` run.
    pub fn is_internal_git(self) -> bool {
        matches!(self, Action::M3(M3::GitStep | M3::GitFails | M3::GitDies))
    }
}

/// A trace named an action the model does not have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownAction {
    pub model: Model,
    pub label: String,
}

impl fmt::Display for UnknownAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown model action: {:?} in {}",
            self.label, self.model
        )
    }
}

/// Translates one ITF action label of `model`, 1:1. An unknown label is an
/// error, never a fallback.
pub fn translate(model: Model, label: &str) -> Result<Action, UnknownAction> {
    let found = match model {
        Model::RefreshVsUser => M1::from_label(label).map(Action::M1),
        Model::FetchVsLocal => M2::from_label(label).map(Action::M2),
        Model::Cancel => M3::from_label(label).map(Action::M3),
        Model::RebaseFlow => M4::from_label(label).map(Action::M4),
        Model::NoticesCore => M5::from_label(label).map(Action::M5),
    };
    found.ok_or_else(|| UnknownAction {
        model,
        label: label.to_owned(),
    })
}

/// One step of a trace to replay: its index in `states`, and the action that
/// led to it (`None` for `init`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceStep {
    pub k: usize,
    pub action: Option<Action>,
}

/// Translates every step of `trace` (state 0 must be `init`).
pub fn translate_trace(model: Model, trace: &ItfTrace) -> Result<Vec<TraceStep>, ReplayError> {
    let mut out = Vec::with_capacity(trace.states.len());
    for (k, state) in trace.states.iter().enumerate() {
        let Some(label) = itf::action_taken(state) else {
            return Err(ReplayError::at(
                k,
                "",
                "state has no action name: `mbt::actionTaken` is missing or empty (Quint \
                 0.25.1 writes \"\" for an action whose body is `nondet` + `any`, e.g. \
                 notices_core `userCancel`) and there is no `replayAction` ghost",
            ));
        };
        if k == 0 {
            if label != "init" && !label.starts_with("init") {
                return Err(ReplayError::at(0, label, "the first state is not `init`"));
            }
            out.push(TraceStep { k, action: None });
            continue;
        }
        let action =
            translate(model, label).map_err(|e| ReplayError::at(k, label, &e.to_string()))?;
        out.push(TraceStep {
            k,
            action: Some(action),
        });
    }
    Ok(out)
}

// ---- errors -----------------------------------------------------------------------

/// Why a replay failed: which step `k` of the trace, which action, and what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayError {
    pub k: usize,
    pub action: String,
    pub msg: String,
}

impl ReplayError {
    pub fn at(k: usize, action: &str, msg: &str) -> Self {
        Self {
            k,
            action: action.to_owned(),
            msg: msg.to_owned(),
        }
    }
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "step k={} (action `{}`): {}",
            self.k, self.action, self.msg
        )
    }
}

impl std::error::Error for ReplayError {}

// ---- the model's observation ----------------------------------------------------

/// One observed value, model side or code side.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Seen {
    Bool(bool),
    Int(i128),
    Str(String),
}

impl fmt::Display for Seen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Seen::Bool(b) => write!(f, "{b}"),
            Seen::Int(n) => write!(f, "{n}"),
            Seen::Str(s) => write!(f, "{s:?}"),
        }
    }
}

type State = BTreeMap<String, Itf>;

fn var<'a>(state: &'a State, name: &str) -> Result<&'a Itf, String> {
    state
        .get(name)
        .ok_or_else(|| format!("the ITF state has no variable `{name}`"))
}

fn at<'a>(state: &'a State, path: &str) -> Result<&'a Itf, String> {
    let mut parts = path.split('.');
    let first = parts.next().expect("non-empty path");
    let mut value = var(state, first)?;
    for part in parts {
        value = value
            .get(part)
            .ok_or_else(|| format!("the ITF state has no field `{path}`"))?;
    }
    Ok(value)
}

fn int(state: &State, path: &str) -> Result<i128, String> {
    at(state, path)?
        .as_int()
        .ok_or_else(|| format!("`{path}` is not an int"))
}

fn boolean(state: &State, path: &str) -> Result<bool, String> {
    at(state, path)?
        .as_bool()
        .ok_or_else(|| format!("`{path}` is not a bool"))
}

fn string(state: &State, path: &str) -> Result<String, String> {
    at(state, path)?
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("`{path}` is not a string"))
}

fn tag(state: &State, path: &str) -> Result<String, String> {
    at(state, path)?
        .tag()
        .map(str::to_owned)
        .ok_or_else(|| format!("`{path}` is not a sum type value"))
}

fn len(state: &State, path: &str) -> Result<i128, String> {
    at(state, path)?
        .as_seq()
        .map(|items| items.len() as i128)
        .ok_or_else(|| format!("`{path}` is not a list"))
}

/// The model's value of every observed field in `state`, exactly as the F5
/// TLC wrapper of `model` defines it (`specs/quint/trace/*Trace.tla`:
/// `Seen` / `ObsOk`). Model 3's `pc`/`refLock` are git-internal and never
/// observed (design §2, limit 1).
pub fn model_seen(model: Model, state: &State) -> Result<BTreeMap<&'static str, Seen>, String> {
    let mut seen = BTreeMap::new();
    let b = |v: bool| Seen::Bool(v);
    let i = Seen::Int;
    let s = Seen::Str;
    match model {
        Model::RefreshVsUser => {
            // refresh_vs_user.qnt `obs*` + RefreshTrace.tla `Seen`.
            seen.insert("head", i(int(state, "disk.head")?));
            seen.insert("indexVer", i(int(state, "disk.idx.ver")?));
            seen.insert("locked", b(tag(state, "disk.lock")? != "Free"));
            let fresh = match tag(state, "core.fresh")?.as_str() {
                "Fresh" => "Fresh",
                "Pending" => "Pending",
                "ReadFail" => "Failed",
                other => return Err(format!("unknown core.fresh `{other}`")),
            };
            seen.insert("fresh", s(fresh.into()));
            seen.insert("queueLen", i(len(state, "core.queue")?));
            seen.insert("running", b(len(state, "core.running")? > 0));
            seen.insert("retried", b(int(state, "core.retry")? != -1));
            let removal = match tag(state, "core.lockRemoval")?.as_str() {
                "LIdle" => "Idle",
                "Removing" => "Removing",
                other => return Err(format!("unknown core.lockRemoval `{other}`")),
            };
            seen.insert("lockRemoval", s(removal.into()));
            seen.insert("ok", b(boolean(state, "obs.ok")?));
            seen.insert("free", b(boolean(state, "obs.ok")?));
            seen.insert("outcome", s(string(state, "obs.outcome")?));
            seen.insert("readId", i(int(state, "obs.readId")?));
            seen.insert("snapHead", i(int(state, "core.snap.head")?));
            seen.insert("snapIndex", i(int(state, "core.snap.ver")?));
            seen.insert("snapLocked", b(boolean(state, "core.snap.locked")?));
            seen.insert("takesUndo", b(boolean(state, "obs.takesUndo")?));
            seen.insert("isSequencer", b(boolean(state, "obs.isSequencer")?));
        }
        Model::FetchVsLocal => {
            // FetchTrace.tla `ObsOk`.
            seen.insert("remote", i(int(state, "remote")?));
            seen.insert("tracking", i(int(state, "tracking")?));
            seen.insert("snapTracking", i(int(state, "snapTracking")?));
            seen.insert("local", i(int(state, "local")?));
            seen.insert("force", b(boolean(state, "ev.force")?));
            seen.insert("lease", i(int(state, "ev.lease")?));
            seen.insert("accepted", b(boolean(state, "ev.accepted")?));
            seen.insert("ok", b(boolean(state, "ev.ok")?));
            seen.insert("kind", s(string(state, "ev.kind")?));
        }
        Model::Cancel => {
            // CancelTrace.tla `ObsOk`.
            seen.insert("killable", b(boolean(state, "killable")?));
            seen.insert("hasUndo", b(boolean(state, "hasUndo")?));
            seen.insert("core", s(tag(state, "core")?));
            seen.insert("cancelCmd", b(boolean(state, "cancelCmd")?));
            seen.insert("cancelFlag", b(boolean(state, "cancelFlag")?));
            seen.insert("termSent", b(boolean(state, "termSent")?));
            seen.insert("landed", b(boolean(state, "landed")?));
            seen.insert("outcome", s(tag(state, "outcome")?));
            seen.insert("undo", s(tag(state, "undo")?));
            seen.insert("indexLock", b(boolean(state, "indexLock")?));
        }
        Model::RebaseFlow => {
            // rebase_flow.qnt `obs*` + RebaseFlowTrace.tla `Seen`.
            seen.insert("diskPhase", s(tag(state, "disk.phase")?));
            seen.insert("diskOrigin", i(int(state, "disk.origin")?));
            seen.insert("diskStep", i(int(state, "disk.step")?));
            seen.insert("diskConflict", b(boolean(state, "disk.conflict")?));
            seen.insert("diskPause", s(tag(state, "disk.pause")?));
            seen.insert("appRebase", s(tag(state, "app.rebase")?));
            seen.insert("intent", s(tag(state, "app.intent")?));
            seen.insert("queueLen", i(len(state, "app.queue")?));
            let fresh = tag(state, "app.fresh")?;
            seen.insert("fresh", s(fresh));
            seen.insert("ok", b(boolean(state, "obs.ok")?));
            seen.insert("readId", i(int(state, "obs.readId")?));
            seen.insert("snapPhase", s(tag(state, "app.snap.phase")?));
        }
        Model::NoticesCore => {
            // NoticesCoreTrace.tla `ObsOk`.
            seen.insert("kind", s(string(state, "ev.kind")?));
            seen.insert("noticeTag", s(string(state, "core.notice.tag")?));
            seen.insert("fresh", s(string(state, "core.fresh")?));
            seen.insert("queueLen", i(len(state, "core.queue")?));
            seen.insert("running", b(int(state, "core.running.id")? != -1));
            seen.insert("cancelling", b(boolean(state, "core.running.cancelling")?));
            seen.insert("accepted", b(boolean(state, "ev.accepted")?));
            seen.insert("outcome", s(string(state, "ev.outcome")?));
            seen.insert("retried", b(boolean(state, "ev.retried")?));
            seen.insert("retryActive", b(int(state, "core.retry")? != -1));
            seen.insert("snapLock", b(boolean(state, "core.snapLock")?));
            seen.insert("diskLock", b(boolean(state, "diskLock")?));
        }
    }
    Ok(seen)
}

/// Fields whose values are ids the model hands out and the code interns in
/// first-seen order: compared under one consistent renaming per group (a
/// bijection), not by value. `-1` (none) is fixed on both sides.
fn id_group(model: Model, field: &str) -> Option<&'static str> {
    match (model, field) {
        (Model::RefreshVsUser, "head" | "snapHead") => Some("head"),
        (Model::RefreshVsUser, "indexVer" | "snapIndex") => Some("index"),
        (Model::RefreshVsUser | Model::RebaseFlow, "readId") => Some("read"),
        (Model::FetchVsLocal, "remote" | "tracking" | "snapTracking" | "local" | "lease") => {
            Some("commit")
        }
        (Model::RebaseFlow, "diskOrigin") => Some("origin"),
        _ => None,
    }
}

/// A consistent renaming between model ids and code ids, per group.
#[derive(Debug, Default)]
pub struct Bijection {
    forward: BTreeMap<(&'static str, i128), i128>,
    backward: BTreeMap<(&'static str, i128), i128>,
}

impl Bijection {
    /// Records `model ↔ code` in `group`; `false` when it contradicts an
    /// earlier pairing (either direction) or pairs `-1` with anything else.
    pub fn pair(&mut self, group: &'static str, model: i128, code: i128) -> bool {
        if (model == -1) != (code == -1) {
            return false;
        }
        match (
            self.forward.get(&(group, model)),
            self.backward.get(&(group, code)),
        ) {
            (Some(&c), _) if c != code => false,
            (_, Some(&m)) if m != model => false,
            _ => {
                self.forward.insert((group, model), code);
                self.backward.insert((group, code), model);
                true
            }
        }
    }
}

/// The model trace as the code can observe it: stutters dropped (fresh
/// mode), Model 3's git-internal sub-steps dropped, and repeated Model 3
/// `shellPoll`s with an unchanged `cancelFlag` collapsed (the shell probe
/// reports each flag value once, `runner.rs` `wait`).
pub fn observable_steps(
    model: Model,
    trace: &ItfTrace,
    steps: &[TraceStep],
    mode: ReplayMode,
) -> Result<Vec<TraceStep>, ReplayError> {
    let mut out = Vec::with_capacity(steps.len());
    let mut polled: [bool; 2] = [false, false];
    for step in steps {
        let Some(action) = step.action else {
            out.push(step.clone());
            continue;
        };
        // Model 5's `coreOther` is the `UndoSnapshotTaken` of a write that
        // takes an undo point (F5 `project_notices_core`): the driver maps it
        // 1:1 to that event. Elsewhere no code event is chosen for it.
        if action.is_core_other() && model != Model::NoticesCore {
            return Err(ReplayError::at(
                step.k,
                action.label(),
                "`coreOther` is not replayable (no code event is chosen for it, design §2)",
            ));
        }
        if action.is_stutter() {
            if mode == ReplayMode::Regression && action != Action::M3(M3::Ended) {
                return Err(ReplayError::at(
                    step.k,
                    action.label(),
                    "`quiescent` is refused in regression traces (design §2)",
                ));
            }
            continue;
        }
        if action.is_internal_git() {
            continue;
        }
        if model == Model::Cancel && action == Action::M3(M3::ShellPoll) {
            let flag = trace.states[step.k]
                .get("cancelFlag")
                .and_then(Itf::as_bool)
                .ok_or_else(|| ReplayError::at(step.k, "shellPoll", "no `cancelFlag`"))?;
            if std::mem::replace(&mut polled[usize::from(flag)], true) {
                continue;
            }
        }
        out.push(step.clone());
    }
    Ok(out)
}

/// One line of an F5 projection, parsed: its action label and fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeLine {
    pub action: String,
    pub fields: BTreeMap<String, Seen>,
}

/// Parses F5 NDJSON lines (`{"action": ..., <field>: <value>}`).
pub fn parse_code_lines(lines: &[String]) -> Result<Vec<CodeLine>, String> {
    lines
        .iter()
        .map(|line| {
            let value = itf::parse_value(line).map_err(|e| format!("{e} in {line}"))?;
            let Itf::Record(fields) = value else {
                return Err(format!("not an object: {line}"));
            };
            let mut action = None;
            let mut out = BTreeMap::new();
            for (key, value) in fields {
                let seen = match value {
                    Itf::Bool(v) => Seen::Bool(v),
                    Itf::Int(v) => Seen::Int(v),
                    Itf::Str(v) if key == "action" => {
                        action = Some(v);
                        continue;
                    }
                    Itf::Str(v) => Seen::Str(v),
                    other => return Err(format!("field `{key}` is {other:?} in {line}")),
                };
                out.insert(key, seen);
            }
            Ok(CodeLine {
                action: action.ok_or_else(|| format!("no `action` in {line}"))?,
                fields: out,
            })
        })
        .collect()
}

/// Compares the code's projected trace with the model's observable steps,
/// step by step: same action label at every step, and every field the code
/// observed equal to the model's value in `states[k]` (ids under one
/// consistent [`Bijection`]). The first difference is the error.
pub fn compare(
    model: Model,
    trace: &ItfTrace,
    steps: &[TraceStep],
    code: &[CodeLine],
) -> Result<(), ReplayError> {
    let mut ids = Bijection::default();
    for (n, step) in steps.iter().enumerate() {
        let expected = step.action.map_or("init", Action::label);
        let Some(line) = code.get(n) else {
            return Err(ReplayError::at(
                step.k,
                expected,
                &format!(
                    "the code's trace ended after {} steps; the model expected `{expected}` next",
                    code.len()
                ),
            ));
        };
        if line.action != expected {
            return Err(ReplayError::at(
                step.k,
                expected,
                &format!(
                    "expected action `{expected}` (model), the code took `{}` (fields {:?})",
                    line.action, line.fields
                ),
            ));
        }
        let seen = model_seen(model, &trace.states[step.k])
            .map_err(|e| ReplayError::at(step.k, expected, &e))?;
        for (field, actual) in &line.fields {
            let Some(want) = seen.get(field.as_str()) else {
                return Err(ReplayError::at(
                    step.k,
                    expected,
                    &format!("the code observed `{field}`, which the {model} mapping lacks"),
                ));
            };
            let ok = match (id_group(model, field), want, actual) {
                (Some(group), Seen::Int(m), Seen::Int(c)) => ids.pair(group, *m, *c),
                _ => want == actual,
            };
            if !ok {
                return Err(ReplayError::at(
                    step.k,
                    expected,
                    &format!("field `{field}`: expected {want} (model), actual {actual} (code)"),
                ));
            }
        }
    }
    if code.len() > steps.len() {
        let extra = &code[steps.len()];
        return Err(ReplayError::at(
            steps.last().map_or(0, |s| s.k),
            extra.action.as_str(),
            &format!(
                "the code took {} more step(s) than the model, first `{}` {:?}",
                code.len() - steps.len(),
                extra.action,
                extra.fields
            ),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// Every `step` action of each model file, as `grep`ped from
    /// `specs/quint` (keep in sync with the model; the extractor's action
    /// parity test guards the wrappers).
    const MODEL_ACTIONS: &[(Model, &[&str])] = &[
        (
            Model::RefreshVsUser,
            &[
                "userFileStage",
                "userPatchStage",
                "userCommit",
                "userDiscardPatch",
                "userDiscardPath",
                "userUndo",
                "userRunGitPlain",
                "userCancelQueued",
                "userRemoveStaleLock",
                "userRefresh",
                "watcherFire",
                "shellReadIndex",
                "shellReadLock",
                "coreStateRead",
                "shellReadFailed",
                "coreReadFailed",
                "shUndoSnap",
                "coreUndoSnapshotTaken",
                "shCheckLock",
                "shCheckValues",
                "shCheckRefs",
                "shCheckStash",
                "shRebaseCheck",
                "shSequencerRecheck",
                "shAcquire",
                "shGitCheck",
                "shGitRun",
                "shVerify",
                "shInstall",
                "shWorktreeInstall",
                "shLockRelease",
                "coreOpFinished",
                "shellRemoveLock",
                "coreStaleLockRemoved",
                "outsideWorktreeEdit",
                "outsideLock",
                "outsideRelease",
                "outsideCrash",
                "coreOther",
                "quiescent",
            ],
        ),
        (
            Model::FetchVsLocal,
            &[
                "remoteMoves",
                "outsideFetch",
                "userCommit",
                "userRequestFetch",
                "userRequestPush",
                "shellFetchDone",
                "shellPushDone",
                "coreOpFinished",
                "coreStateRead",
                "coreOther",
                "quiescent",
            ],
        ),
        (
            Model::Cancel,
            &[
                "userCancel",
                "shellCancel",
                "shellPoll",
                "shellCheckCancel",
                "shellOutcome",
                "coreOpFinished",
                "gitStep",
                "gitFails",
                "gitDies",
                "coreOther",
                "ended",
            ],
        ),
        (
            Model::RebaseFlow,
            &[
                "userEditPlan",
                "userStartRebase",
                "userAbort",
                "userRebaseCancel",
                "userContinue",
                "userSkip",
                "userResolve",
                "userReplay",
                "userForcePush",
                "userCancelQueued",
                "shellUndoSnapshot",
                "coreUndoSnapshotTaken",
                "shellCheck",
                "shellRecheck",
                "gitRun",
                "coreOpFinished",
                "shellRead",
                "coreStateRead",
                "coreReadFailed",
                "watcherEvent",
                "userRefresh",
                "outsideContinue",
                "outsideSkip",
                "outsideResolve",
                "outsideAbort",
                "outsideRebaseDir",
                "outsideRebaseDetach",
                "outsideMerge",
                "outsideOther",
                "coreOther",
                "quiescent",
            ],
        ),
        (
            Model::NoticesCore,
            &[
                "userRequest",
                "userRefused",
                "userCancel",
                "userRemoveLock",
                "userDismiss",
                "opFinished",
                "readFails",
                "readLands",
                "diskChanged",
                "lockFlip",
                "coreOther",
                "quiescent",
            ],
        ),
    ];

    #[test]
    fn every_model_action_translates_to_exactly_one_action() {
        for (model, labels) in MODEL_ACTIONS {
            let mut seen = std::collections::HashSet::new();
            for label in *labels {
                let action = translate(*model, label).unwrap_or_else(|e| panic!("{model}: {e}"));
                assert_eq!(action.label(), *label, "{model}: round trip");
                assert!(
                    seen.insert(action),
                    "{model}: {label} maps to a used action"
                );
            }
            let count = match model {
                Model::RefreshVsUser => M1::ALL.len(),
                Model::FetchVsLocal => M2::ALL.len(),
                Model::Cancel => M3::ALL.len(),
                Model::RebaseFlow => M4::ALL.len(),
                Model::NoticesCore => M5::ALL.len(),
            };
            assert_eq!(count, labels.len(), "{model}: no extra or missing actions");
        }
    }

    #[test]
    fn foreign_actions_are_refused_for_every_model() {
        for model in Model::ALL {
            for bad in ["unknownAction", "", "init", "UserFileStage", "stepW"] {
                let err = translate(model, bad).expect_err(bad);
                assert_eq!(err.model, model);
                assert!(err.to_string().contains("unknown model action"));
            }
        }
        // Labels of one model are foreign to another.
        assert!(translate(Model::FetchVsLocal, "shellReadIndex").is_err());
        assert!(translate(Model::NoticesCore, "userCommit").is_err());
        assert!(translate(Model::Cancel, "opFinished").is_err());
        assert!(translate(Model::RebaseFlow, "lockFlip").is_err());
        assert!(translate(Model::RefreshVsUser, "gitRun").is_err());
    }

    #[test]
    fn model_dir_names_round_trip() {
        for model in Model::ALL {
            assert_eq!(Model::from_dir_name(model.dir_name()), Some(model));
        }
        assert_eq!(Model::from_dir_name("notices"), None);
    }

    fn trace(text: &str) -> ItfTrace {
        itf::parse_trace(text).expect("fixture parses")
    }

    const M5_STATE: &str = r##"{"core":{"fresh":"Fresh","notice":{"op":-1,"tag":"None"},
        "queue":[],"retry":{"#bigint":"-1"},"running":{"cancelling":false,"id":{"#bigint":"-1"},"kind":""},
        "snapLock":false},"diskLock":false,"ev":{"accepted":false,"kind":"","outcome":"","retried":false}"##;

    fn m5_trace(actions: &[&str]) -> ItfTrace {
        let states: Vec<String> = actions
            .iter()
            .map(|a| format!("{M5_STATE},\"mbt::actionTaken\":\"{a}\"}}"))
            .collect();
        trace(&format!(
            "{{\"vars\":[\"core\",\"diskLock\",\"ev\"],\"states\":[{}]}}",
            states.join(",")
        ))
    }

    #[test]
    fn translate_trace_needs_init_and_known_actions() {
        let ok = m5_trace(&["init", "userDismiss"]);
        let steps = translate_trace(Model::NoticesCore, &ok).unwrap();
        assert_eq!(steps[1].action, Some(Action::M5(M5::UserDismiss)));
        let bad = m5_trace(&["init", "bogus"]);
        let err = translate_trace(Model::NoticesCore, &bad).unwrap_err();
        assert_eq!(err.k, 1);
        assert!(err.msg.contains("unknown model action"));
        let no_init = m5_trace(&["userDismiss"]);
        assert!(translate_trace(Model::NoticesCore, &no_init).is_err());
    }

    #[test]
    fn regression_mode_refuses_stutters_and_core_other() {
        let t = m5_trace(&["init", "quiescent"]);
        let steps = translate_trace(Model::NoticesCore, &t).unwrap();
        assert!(observable_steps(Model::NoticesCore, &t, &steps, ReplayMode::Regression).is_err());
        let fresh = observable_steps(Model::NoticesCore, &t, &steps, ReplayMode::Fresh).unwrap();
        assert_eq!(fresh.len(), 1);
        // Model 5 `coreOther` is `UndoSnapshotTaken`; elsewhere it is refused.
        let t = m5_trace(&["init", "coreOther"]);
        let steps = translate_trace(Model::NoticesCore, &t).unwrap();
        assert!(observable_steps(Model::NoticesCore, &t, &steps, ReplayMode::Regression).is_ok());
        let foreign = vec![
            steps[0].clone(),
            TraceStep {
                k: 1,
                action: Some(Action::M2(M2::CoreOther)),
            },
        ];
        assert!(observable_steps(Model::FetchVsLocal, &t, &foreign, ReplayMode::Fresh).is_err());
    }

    #[test]
    fn m5_seen_matches_the_tla_mapping() {
        let t = m5_trace(&["init"]);
        let seen = model_seen(Model::NoticesCore, &t.states[0]).unwrap();
        assert_eq!(seen["noticeTag"], Seen::Str("None".into()));
        assert_eq!(seen["running"], Seen::Bool(false));
        assert_eq!(seen["retryActive"], Seen::Bool(false));
        assert_eq!(seen["queueLen"], Seen::Int(0));
    }

    fn line(text: &str) -> CodeLine {
        parse_code_lines(&[text.to_owned()]).unwrap().remove(0)
    }

    #[test]
    fn compare_reports_the_first_difference_with_step_and_values() {
        let t = m5_trace(&["init", "userDismiss"]);
        let steps = translate_trace(Model::NoticesCore, &t).unwrap();
        let good = vec![
            line(r##"{"action":"init","noticeTag":"None","diskLock":false}"##),
            line(r##"{"action":"userDismiss","noticeTag":"None"}"##),
        ];
        compare(Model::NoticesCore, &t, &steps, &good).unwrap();

        let wrong_field = vec![
            good[0].clone(),
            line(r##"{"action":"userDismiss","noticeTag":"Failed"}"##),
        ];
        let err = compare(Model::NoticesCore, &t, &steps, &wrong_field).unwrap_err();
        assert_eq!(err.k, 1);
        assert!(
            err.msg
                .contains("expected \"None\" (model), actual \"Failed\" (code)")
        );

        let wrong_action = vec![good[0].clone(), line(r##"{"action":"diskChanged"}"##)];
        let err = compare(Model::NoticesCore, &t, &steps, &wrong_action).unwrap_err();
        assert!(err.msg.contains("expected action `userDismiss`"));

        let short = vec![good[0].clone()];
        assert!(compare(Model::NoticesCore, &t, &steps, &short).is_err());

        let long = vec![good[0].clone(), good[1].clone(), good[1].clone()];
        assert!(compare(Model::NoticesCore, &t, &steps, &long).is_err());

        let unmapped = vec![line(r##"{"action":"init","pc":3}"##)];
        assert!(compare(Model::NoticesCore, &t, &steps[..1], &unmapped).is_err());
    }

    #[test]
    fn bijection_basics() {
        let mut ids = Bijection::default();
        assert!(ids.pair("head", 0, 5));
        assert!(ids.pair("head", 0, 5));
        assert!(!ids.pair("head", 0, 6), "one model id, two code ids");
        assert!(!ids.pair("head", 1, 5), "two model ids, one code id");
        assert!(ids.pair("index", 1, 5), "groups are independent");
        assert!(ids.pair("head", -1, -1));
        assert!(!ids.pair("head", -1, 7));
        assert!(!ids.pair("head", 8, -1));
    }

    proptest! {
        /// Pairing through any injective renaming always succeeds; breaking
        /// injectivity is always caught.
        #[test]
        fn bijection_accepts_renamings_and_catches_merges(
            model_ids in prop::collection::vec(0i128..20, 1..30),
            offset in 1i128..100,
        ) {
            let mut ids = Bijection::default();
            for m in &model_ids {
                prop_assert!(ids.pair("g", *m, m * 7 + offset));
            }
            if let Some(first) = model_ids.first() {
                let other = model_ids.iter().find(|m| *m != first);
                if let Some(other) = other {
                    // Map a second model id onto the first one's code id.
                    prop_assert!(!ids.pair("g", *other, first * 7 + offset));
                }
            }
        }

        /// Unknown labels never translate, for any model.
        #[test]
        fn random_labels_are_refused_unless_real(label in "[a-zA-Z]{1,24}") {
            for model in Model::ALL {
                let real = MODEL_ACTIONS
                    .iter()
                    .find(|(m, _)| *m == model)
                    .is_some_and(|(_, labels)| labels.contains(&label.as_str()));
                prop_assert_eq!(translate(model, &label).is_ok(), real);
            }
        }
    }
}
