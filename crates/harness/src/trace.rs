//! F5 abstract trace recording and per-model NDJSON projection.
//!
//! When `INVOKE_TRACE_DIR` is set, each sequence in `crates/harness` records
//! one canonical raw stream of:
//! - `Init` (initial loaded disk + core snapshot after `App::open`),
//! - `CoreStep` (every `invoke_core::step` call with before/after `RepoState`
//!   and emitted `Command` summary),
//! - `ShellStep` (drained from the opt-in `shell::probe` channel), and
//! - `Outside` (explicit external disturbances driven by the test world).
//!
//! When the sequence finishes cleanly (without panicking), deterministic
//! projectors emit one NDJSON file per covered Quint model under
//! `$INVOKE_TRACE_DIR/<model>/trace-<pid>-<seq>.ndjson` following the contract
//! in `docs/phases/F5-trace-validation.md` §8. When `INVOKE_TRACE_DIR` is
//! unset, recording is completely disabled with zero extra IO or allocations.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};

use invoke_core::rebase::RebaseIntent;
use invoke_core::{
    Command, ErrorClass, Event, FileAction, Freshness, GitArgs, Head, IndexId, LockRemoval,
    LockState, Notice, OpId, OpOutcome, OpPhase, Phase, RebaseState, RepoState, UndoPending,
    WriteRequest,
};
use shell::probe::{self, ProbeGuard, RunTag, ShellStep};

use crate::gitdir::RepoDir;

static TRACE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Returns the output directory when trace recording is enabled via
/// `INVOKE_TRACE_DIR`.
pub fn trace_dir() -> Option<PathBuf> {
    std::env::var_os("INVOKE_TRACE_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// External disk mutation driven outside `core`/`shell`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutsideKind {
    WorktreeEdit,
    LockAcquireForeign,
    LockReleaseForeign,
    OutsideCommit,
    OutsideCheckout,
    OutsideRefresh,
    OutsideFetch,
    RemoteMoves,
    OutsideRebaseAbort,
    OutsideRebaseDir,
    OutsideRebaseOther,
    OutsideMerge,
    OutsideCrash,
    OutsideOther,
}

/// Lightweight disk observation for trace projection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiskSnap {
    pub head_key: String,
    pub index_bytes: Vec<u8>,
    pub locked: bool,
    pub local_branch: Option<String>,
    pub local_tip: Option<String>,
    pub tracking_tip: Option<String>,
    pub remote_tip: Option<String>,
    pub phase: DiskPhase,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiskPhase {
    Clean,
    Rebasing {
        origin_key: String,
        step: u32,
        conflict: bool,
        pause: &'static str,
    },
    Merging {
        conflict: bool,
    },
    CherryPick {
        conflict: bool,
    },
    Revert {
        conflict: bool,
    },
}

impl DiskPhase {
    pub fn tag(&self) -> &'static str {
        match self {
            DiskPhase::Clean => "DClean",
            DiskPhase::Rebasing { .. } => "DRebasing",
            DiskPhase::Merging { .. } => "DMerging",
            DiskPhase::CherryPick { .. } => "DCherryPick",
            DiskPhase::Revert { .. } => "DRevert",
        }
    }
}

/// Write kind taxonomy for Model 1 & Model 5 projections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteKind {
    FileStage,
    PatchStage,
    Commit,
    DiscardPatch,
    DiscardPath,
    Undo,
    Fetch,
    Push,
    RebaseStart,
    RebaseContinue,
    RebaseSkip,
    RebaseAbort,
    ResolveFile,
    Replay,
    Other,
}

/// Pure snapshot of `RepoState` fields relevant to Models 1–5.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreSnap {
    pub fresh: &'static str,
    pub snap_head_key: Option<String>,
    pub snap_index_id: Option<IndexId>,
    pub snap_locked: Option<bool>,
    pub snap_tracking_oid: Option<String>,
    pub snap_phase: &'static str,
    pub queue_len: usize,
    pub running_op: Option<OpId>,
    pub running_kind: Option<WriteKind>,
    pub running_killable: bool,
    pub running_cancelling: bool,
    pub retry_active: bool,
    pub lock_removal: &'static str,
    pub app_rebase: &'static str,
    pub rebase_intent: &'static str,
    pub notice_tag: &'static str,
    pub undo_pending_taken: bool,
    pub undo_entries_len: usize,
}

impl CoreSnap {
    pub fn from_state(state: &RepoState) -> Self {
        let fresh = match state.reads.freshness {
            Freshness::Fresh => "Fresh",
            Freshness::Pending { .. } => "Pending",
            Freshness::Failed { .. } => "Failed",
        };
        let disk = state.snapshot.disk();
        let snap_head_key = disk.map(|d| head_key(&d.head));
        let snap_index_id = disk.map(|d| d.index.clone());
        let snap_locked = disk.map(|d| d.lock != LockState::Free);
        let snap_tracking_oid = disk.and_then(|d| {
            d.refs
                .refs
                .get(&invoke_core::RefName("refs/remotes/origin/main".into()))
                .map(ToString::to_string)
        });
        let snap_phase = disk.map_or("DClean", |d| phase_tag(&d.phase));

        let running = state.ops.running.as_ref();
        let running_op = running.map(|r| r.id);
        let running_kind = running.map(|r| classify_request(&r.request));
        let running_killable = running.is_some_and(|r| r.request.may_kill());
        let running_cancelling = running.is_some_and(|r| matches!(r.phase, OpPhase::Cancelling));

        let lock_removal = match state.ops.lock_removal {
            LockRemoval::Idle => "Idle",
            LockRemoval::Removing => "Removing",
        };
        let app_rebase = match &state.rebase {
            RebaseState::Idle => "RIdle",
            RebaseState::Editing { .. } => "REditing",
            RebaseState::Queued(_) => "RQueued",
            RebaseState::Running { .. } => "RRunning",
            RebaseState::Reading { .. } => "RReading",
            RebaseState::Paused(_) => "RPaused",
            RebaseState::Done => "RDone",
            RebaseState::Aborted => "RAborted",
        };
        let rebase_intent = match &state.rebase {
            RebaseState::Running { intent, .. } | RebaseState::Reading { intent, .. } => {
                match intent {
                    RebaseIntent::Run => "IRun",
                    RebaseIntent::AbortAtPause => "IAbortAtPause",
                }
            }
            _ => "IRun",
        };
        let notice_tag = match &state.notice {
            None => "None",
            Some(Notice::Refused { .. }) => "Refused",
            Some(Notice::ReadFailed { .. }) => "ReadFailed",
            Some(Notice::PushRejected { .. }) => "PushRejected",
            Some(Notice::OpEnded { outcome, .. }) => match outcome {
                OpOutcome::Succeeded => "Ok",
                OpOutcome::Cancelled => "Cancelled",
                OpOutcome::Failed(f) if f.class == ErrorClass::PreconditionChanged => "Collision",
                OpOutcome::Failed(_) => "Failed",
            },
        };
        let undo_pending_taken = matches!(state.undo.pending, UndoPending::Taken { .. });
        let undo_entries_len = state.undo.entries.len();

        Self {
            fresh,
            snap_head_key,
            snap_index_id,
            snap_locked,
            snap_tracking_oid,
            snap_phase,
            queue_len: state.ops.queued.len(),
            running_op,
            running_kind,
            running_killable,
            running_cancelling,
            retry_active: state.ops.retry.is_some(),
            lock_removal,
            app_rebase,
            rebase_intent,
            notice_tag,
            undo_pending_taken,
            undo_entries_len,
        }
    }
}

/// Summary of the `Event` delivered to `invoke_core::step`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventKind {
    UserWrite {
        kind: WriteKind,
        force_push: bool,
        push_lease: Option<String>,
        push_is_main: bool,
    },
    RebasePlanEdited,
    RebaseCancel,
    OpCancel(OpId),
    RemoveStaleLock,
    StaleLockRemoved,
    NoticeDismissed,
    OpProgress(OpId),
    UndoSnapshotTaken(OpId),
    DiskChanged,
    Refresh,
    StateRead(u64),
    ReadFailed(u64),
    OpFinished {
        op: OpId,
        outcome: OpOutcome,
    },
    Other,
}

/// Summary of `Command`s emitted by one `invoke_core::step` call.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CmdSummary {
    pub read_requested: Option<u64>,
    pub snapshot_for_undo: Option<OpId>,
    pub started_op: Option<(OpId, WriteKind, bool)>, // (op, kind, is_sequencer)
    pub started_push_main: bool,
    pub cancel_op: Option<OpId>,
    pub remove_lock: bool,
    pub pruned_undo: Vec<OpId>,
}

/// One canonical raw event in a sequence.
#[derive(Clone, Debug)]
pub enum RawEvent {
    Init {
        disk: DiskSnap,
        core: CoreSnap,
    },
    CoreStep {
        event: EventKind,
        old: CoreSnap,
        new: CoreSnap,
        cmds: CmdSummary,
    },
    ShellStep {
        step: ShellStep,
        disk_after: Option<DiskSnap>,
    },
    Outside {
        kind: OutsideKind,
        disk_after: DiskSnap,
    },
}

struct ActiveTrace {
    /// `None`: F6 in-memory mode, read back through [`TraceRecorder::projections`].
    out_dir: Option<PathBuf>,
    remote_dir: Option<PathBuf>,
    events: Vec<RawEvent>,
    tx: Sender<ShellStep>,
    rx: Receiver<ShellStep>,
    flushed: bool,
}

/// Per-sequence trace recorder attached to [`crate::app::App`].
pub struct TraceRecorder {
    active: Option<ActiveTrace>,
}

impl TraceRecorder {
    /// Creates a disabled recorder (no probe installed, zero overhead).
    pub fn disabled() -> Self {
        Self { active: None }
    }

    /// Creates a recorder enabled iff `INVOKE_TRACE_DIR` is set.
    pub fn from_env(repo: &RepoDir, state: &RepoState) -> Self {
        Self::new(trace_dir(), repo, state)
    }

    /// Creates a recorder targeting `dir` (or disabled when `None`).
    pub fn new(dir: Option<PathBuf>, repo: &RepoDir, state: &RepoState) -> Self {
        let Some(out_dir) = dir else {
            return Self::disabled();
        };
        Self::start(Some(out_dir), repo, state)
    }

    /// F6: a recorder that keeps its projections in memory (never writes
    /// files); read them with [`TraceRecorder::projections`].
    pub fn in_memory(repo: &RepoDir, state: &RepoState) -> Self {
        Self::start(None, repo, state)
    }

    fn start(out_dir: Option<PathBuf>, repo: &RepoDir, state: &RepoState) -> Self {
        let remote_dir = origin_remote_dir(repo);
        let disk = observe_disk(repo, remote_dir.as_deref());
        let core = CoreSnap::from_state(state);
        let (tx, rx) = mpsc::channel();
        Self {
            active: Some(ActiveTrace {
                out_dir,
                remote_dir,
                events: vec![RawEvent::Init { disk, core }],
                tx,
                rx,
                flushed: false,
            }),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.active.is_some()
    }

    /// Scopes the thread-local `shell::probe` sink to a single app-initiated
    /// `shell` call so test-oracle reads never pollute the app trace.
    pub fn enter_shell(&self) -> Option<ProbeGuard> {
        self.active.as_ref().map(|a| probe::install(a.tx.clone()))
    }

    /// Drains all buffered `ShellStep`s from the probe channel into the raw
    /// event stream, attaching a fresh disk observation on the final step if
    /// any mutating step was seen.
    pub fn drain_shell(&mut self, repo: &RepoDir) {
        let Some(active) = &mut self.active else {
            return;
        };
        let mut drained = Vec::new();
        while let Ok(step) = active.rx.try_recv() {
            drained.push(step);
        }
        if drained.is_empty() {
            return;
        }
        let needs_disk = drained.iter().any(step_may_observe_disk);
        let disk = needs_disk.then(|| observe_disk(repo, active.remote_dir.as_deref()));
        for step in drained {
            let disk_after = if step_may_observe_disk(&step) {
                disk.clone()
            } else {
                None
            };
            active.events.push(RawEvent::ShellStep { step, disk_after });
        }
    }

    /// Records one `invoke_core::step` call (draining any pending shell steps
    /// first so causal order is preserved).
    pub fn record_core_step(
        &mut self,
        repo: &RepoDir,
        event: &Event,
        old_state: &RepoState,
        new_state: &RepoState,
        commands: &[Command],
    ) {
        if self.active.is_none() {
            return;
        }
        self.drain_shell(repo);
        let event_kind = classify_event(event, old_state);
        let old = CoreSnap::from_state(old_state);
        let new = CoreSnap::from_state(new_state);
        let cmds = summarize_commands(commands);
        if let Some(active) = &mut self.active {
            active.events.push(RawEvent::CoreStep {
                event: event_kind,
                old,
                new,
                cmds,
            });
        }
    }

    /// F6: drains the probe channel like [`TraceRecorder::drain_shell`], with
    /// the outside actions a `shell::probe::StepHook` ran in the middle of a
    /// shell operation put back in causal order: `marks[i].after_steps` is the
    /// number of drained steps the outside action came after.
    pub fn drain_shell_merged(&mut self, repo: &RepoDir, mut marks: Vec<OutsideMark>) {
        let Some(active) = &mut self.active else {
            return;
        };
        let drained: Vec<ShellStep> = active.rx.try_iter().collect();
        let needs_disk = drained.iter().any(step_may_observe_disk);
        let disk = needs_disk.then(|| observe_disk(repo, active.remote_dir.as_deref()));
        marks.sort_by_key(|mark| mark.after_steps);
        let mut marks = marks.into_iter().peekable();
        for (i, step) in drained.into_iter().enumerate() {
            while let Some(mark) = marks.next_if(|mark| mark.after_steps <= i) {
                active.events.push(RawEvent::Outside {
                    kind: mark.kind,
                    disk_after: mark.disk_after,
                });
            }
            let disk_after = if step_may_observe_disk(&step) {
                disk.clone()
            } else {
                None
            };
            active.events.push(RawEvent::ShellStep { step, disk_after });
        }
        for mark in marks {
            active.events.push(RawEvent::Outside {
                kind: mark.kind,
                disk_after: mark.disk_after,
            });
        }
    }

    /// F6: the per-model projections of everything recorded so far (pending
    /// shell steps drained first).
    pub fn projections(&mut self, repo: &RepoDir) -> Projections {
        self.drain_shell(repo);
        let Some(active) = &self.active else {
            return Projections::default();
        };
        Projections {
            refresh_vs_user: project_refresh(&active.events),
            fetch_vs_local: project_fetch(&active.events),
            cancel: project_cancel_slices(&active.events),
            rebase_flow: project_rebase(&active.events),
            notices_core: project_notices_core(&active.events),
        }
    }

    /// Records an explicit outside disk action driven by the test world.
    pub fn record_outside(&mut self, repo: &RepoDir, kind: OutsideKind) {
        if self.active.is_none() {
            return;
        }
        self.drain_shell(repo);
        if let Some(active) = &mut self.active {
            let disk_after = observe_disk(repo, active.remote_dir.as_deref());
            active.events.push(RawEvent::Outside { kind, disk_after });
        }
    }

    /// Projects and writes NDJSON traces for all 5 models to `out_dir`.
    pub fn flush(&mut self) {
        let Some(active) = &mut self.active else {
            return;
        };
        if active.flushed || active.events.len() <= 1 {
            return;
        }
        let Some(out_dir) = active.out_dir.clone() else {
            return;
        };
        active.flushed = true;
        let pid = std::process::id();
        let seq = TRACE_SEQ.fetch_add(1, Ordering::Relaxed);
        let base_name = format!("trace-{pid}-{seq:06}.ndjson");

        write_lines(
            &out_dir.join("refresh_vs_user").join(&base_name),
            &project_refresh(&active.events),
        );
        write_lines(
            &out_dir.join("fetch_vs_local").join(&base_name),
            &project_fetch(&active.events),
        );
        for (slice_idx, slice) in project_cancel_slices(&active.events)
            .into_iter()
            .enumerate()
        {
            let slice_name = format!("trace-{pid}-{seq:06}-op{slice_idx}.ndjson");
            write_lines(&out_dir.join("cancel").join(slice_name), &slice);
        }
        write_lines(
            &out_dir.join("rebase_flow").join(&base_name),
            &project_rebase(&active.events),
        );
        write_lines(
            &out_dir.join("notices_core").join(&base_name),
            &project_notices_core(&active.events),
        );
    }
}

impl Drop for TraceRecorder {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.flush();
        }
    }
}

/// F6: the NDJSON lines of one sequence, per model (F5 §8 contract).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Projections {
    pub refresh_vs_user: Vec<String>,
    pub fetch_vs_local: Vec<String>,
    /// One slice per operation that saw a cancel.
    pub cancel: Vec<Vec<String>>,
    pub rebase_flow: Vec<String>,
    pub notices_core: Vec<String>,
}

/// F6: an outside action a step hook ran inside a shell operation, after
/// `after_steps` probe steps of the drained stream.
#[derive(Clone, Debug)]
pub struct OutsideMark {
    pub after_steps: usize,
    pub kind: OutsideKind,
    pub disk_after: DiskSnap,
}

/// F6: the disk as the trace projections see it, for an [`OutsideMark`]
/// taken off the main thread.
pub fn observe_for_trace(repo: &RepoDir) -> DiskSnap {
    observe_disk(repo, origin_remote_dir(repo).as_deref())
}

fn write_lines(path: &Path, lines: &[String]) {
    if lines.is_empty() {
        return;
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create trace output dir");
    }
    let file = File::create(path).expect("create trace file");
    let mut w = BufWriter::new(file);
    for line in lines {
        writeln!(w, "{line}").expect("write trace line");
    }
    w.flush().expect("flush trace file");
}

fn step_may_observe_disk(step: &ShellStep) -> bool {
    matches!(
        step,
        ShellStep::GitExited { .. }
            | ShellStep::LockInstall { .. }
            | ShellStep::WorktreeInstall { .. }
            | ShellStep::LockAcquire { .. }
            | ShellStep::LockReleased
            | ShellStep::RemoveLockDone
            | ShellStep::ReadLock { .. }
            | ShellStep::ShellOutcome { .. }
    )
}

// ---- lightweight disk observation -------------------------------------------

fn origin_remote_dir(repo: &RepoDir) -> Option<PathBuf> {
    let config = fs::read_to_string(repo.paths.git_dir.join("config")).ok()?;
    let mut in_origin = false;
    for raw in config.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            in_origin = line == "[remote \"origin\"]";
            continue;
        }
        if in_origin
            && let Some(url) = line.strip_prefix("url")
            && let Some((_, value)) = url.split_once('=')
        {
            let p = PathBuf::from(value.trim());
            if p.is_dir() {
                return Some(p);
            }
        }
    }
    None
}

fn read_ref_oid(git_dir: &Path, refname: &str) -> Option<String> {
    let loose = git_dir.join(refname);
    if let Ok(text) = fs::read_to_string(&loose) {
        let s = text.trim();
        if !s.is_empty() && !s.starts_with("ref:") {
            return Some(s.to_owned());
        }
    }
    if let Ok(packed) = fs::read_to_string(git_dir.join("packed-refs")) {
        for line in packed.lines() {
            if line.starts_with('#') || line.starts_with('^') {
                continue;
            }
            if let Some((oid, name)) = line.split_once(' ')
                && name.trim() == refname
            {
                return Some(oid.trim().to_owned());
            }
        }
    }
    None
}

fn observe_disk(repo: &RepoDir, remote_dir: Option<&Path>) -> DiskSnap {
    let git_dir = &repo.paths.git_dir;
    let locked = git_dir.join("index.lock").exists();
    let index_bytes = fs::read(git_dir.join("index")).unwrap_or_default();

    let head_raw = fs::read_to_string(git_dir.join("HEAD")).unwrap_or_default();
    let head_trim = head_raw.trim();
    let (head_key, local_branch) = if let Some(sym) = head_trim.strip_prefix("ref:") {
        let refname = sym.trim();
        let branch = refname
            .strip_prefix("refs/heads/")
            .unwrap_or(refname)
            .to_owned();
        match read_ref_oid(git_dir, refname) {
            Some(oid) => (format!("branch:{branch}:{oid}"), Some(branch)),
            None => (format!("unborn:{branch}"), Some(branch)),
        }
    } else if !head_trim.is_empty() {
        (format!("detached:{head_trim}"), None)
    } else {
        ("empty".to_owned(), None)
    };

    // Model 2 (`fetch_vs_local.qnt`) tracks the single branch `main`.
    let local_tip = read_ref_oid(git_dir, "refs/heads/main");
    let tracking_tip = read_ref_oid(git_dir, "refs/remotes/origin/main");
    let remote_tip = remote_dir.and_then(|dir| read_ref_oid(dir, "refs/heads/main"));

    let phase = observe_disk_phase(repo, git_dir);

    DiskSnap {
        head_key,
        index_bytes,
        locked,
        local_branch,
        local_tip,
        tracking_tip,
        remote_tip,
        phase,
    }
}

fn observe_disk_phase(repo: &RepoDir, git_dir: &Path) -> DiskPhase {
    let rebase_merge = git_dir.join("rebase-merge");
    let rebase_apply = git_dir.join("rebase-apply");
    if rebase_merge.is_dir() || rebase_apply.is_dir() {
        let dir = if rebase_merge.is_dir() {
            &rebase_merge
        } else {
            &rebase_apply
        };
        let head_name = fs::read_to_string(dir.join("head-name"))
            .map(|s| s.trim().to_owned())
            .unwrap_or_default();
        let orig_head = fs::read_to_string(dir.join("orig-head"))
            .map(|s| s.trim().to_owned())
            .unwrap_or_default();
        let step_file = if rebase_merge.is_dir() {
            "msgnum"
        } else {
            "next"
        };
        let step = fs::read_to_string(dir.join(step_file))
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);
        let conflict = has_unmerged(repo);
        let pause = if conflict {
            "PConflict"
        } else if rebase_merge.is_dir() && rebase_merge.join("stopped-sha").exists() {
            "PEdit"
        } else if rebase_merge.is_dir() && !rebase_merge.join("message").exists() {
            "PNoCommit"
        } else {
            "PEdit"
        };
        return DiskPhase::Rebasing {
            origin_key: format!("{head_name}@{orig_head}"),
            step,
            conflict,
            pause,
        };
    }
    if git_dir.join("MERGE_HEAD").exists() {
        return DiskPhase::Merging {
            conflict: has_unmerged(repo),
        };
    }
    if git_dir.join("CHERRY_PICK_HEAD").exists() {
        return DiskPhase::CherryPick {
            conflict: has_unmerged(repo),
        };
    }
    if git_dir.join("REVERT_HEAD").exists() {
        return DiskPhase::Revert {
            conflict: has_unmerged(repo),
        };
    }
    DiskPhase::Clean
}

fn has_unmerged(repo: &RepoDir) -> bool {
    let out = repo.git(&["ls-files", "-u"]);
    out.ok && !out.stdout.is_empty()
}

// ---- classification helpers -------------------------------------------------

fn head_key(head: &Head) -> String {
    match head {
        Head::Branch { name, oid } => format!("branch:{}:{oid}", name.0),
        Head::Detached(oid) => format!("detached:{oid}"),
        Head::Unborn(name) => format!("unborn:{}", name.0),
    }
}

fn phase_tag(phase: &Phase) -> &'static str {
    match phase {
        Phase::Clean | Phase::Bisecting => "DClean",
        Phase::Rebasing { .. } | Phase::Applying { .. } => "DRebasing",
        Phase::Merging { .. } => "DMerging",
        Phase::CherryPicking { .. } => "DCherryPick",
        Phase::Reverting { .. } => "DRevert",
    }
}

fn classify_request(req: &WriteRequest) -> WriteKind {
    match req {
        WriteRequest::File(f) => match f.action {
            FileAction::Stage | FileAction::Unstage => WriteKind::FileStage,
            FileAction::Discard { .. } => WriteKind::DiscardPath,
        },
        WriteRequest::Files(_) => WriteKind::FileStage,
        WriteRequest::Stage(_) | WriteRequest::Unstage(_) => WriteKind::PatchStage,
        WriteRequest::Commit { .. } => WriteKind::Commit,
        WriteRequest::Discard(_) => WriteKind::DiscardPatch,
        WriteRequest::Undo => WriteKind::Undo,
        WriteRequest::Fetch { .. } => WriteKind::Fetch,
        WriteRequest::Push { .. } => WriteKind::Push,
        WriteRequest::InteractiveRebase { .. } => WriteKind::RebaseStart,
        WriteRequest::Continue { .. } => WriteKind::RebaseContinue,
        WriteRequest::Skip { .. } => WriteKind::RebaseSkip,
        WriteRequest::Abort { .. } => WriteKind::RebaseAbort,
        WriteRequest::ResolveFile { .. } => WriteKind::ResolveFile,
        WriteRequest::CherryPick { .. } | WriteRequest::Revert { .. } => WriteKind::Replay,
        _ => WriteKind::Other,
    }
}

fn classify_event(event: &Event, old_state: &RepoState) -> EventKind {
    let write = |kind| EventKind::UserWrite {
        kind,
        force_push: false,
        push_lease: None,
        push_is_main: false,
    };
    match event {
        Event::StageRequested(_) | Event::UnstageRequested(_) => write(WriteKind::PatchStage),
        Event::FileRequested(req) => write(match req.action {
            FileAction::Stage | FileAction::Unstage => WriteKind::FileStage,
            FileAction::Discard { .. } => WriteKind::DiscardPath,
        }),
        Event::FilesRequested(_) => write(WriteKind::FileStage),
        Event::CommitRequested { .. } => write(WriteKind::Commit),
        Event::DiscardRequested(_) => write(WriteKind::DiscardPatch),
        Event::UndoRequested => write(WriteKind::Undo),
        Event::FetchRequested { .. } => write(WriteKind::Fetch),
        Event::PushRequested {
            to,
            force_with_lease,
            ..
        } => {
            let lease = force_with_lease.then(|| {
                old_state
                    .snapshot
                    .disk()
                    .and_then(|d| d.refs.refs.get(&to.tracking_ref()))
                    .map(ToString::to_string)
            });
            EventKind::UserWrite {
                kind: WriteKind::Push,
                force_push: *force_with_lease,
                push_lease: lease.flatten(),
                push_is_main: to.branch.0 == "main",
            }
        }
        Event::RebasePlanEdited(_) => EventKind::RebasePlanEdited,
        Event::RebaseStartRequested => write(WriteKind::RebaseStart),
        Event::RebaseCancelRequested => EventKind::RebaseCancel,
        Event::ContinueRequested => write(WriteKind::RebaseContinue),
        Event::SkipRequested => write(WriteKind::RebaseSkip),
        Event::AbortRequested => write(WriteKind::RebaseAbort),
        Event::ResolveFileRequested { .. } => write(WriteKind::ResolveFile),
        Event::CherryPickRequested(_) | Event::RevertRequested(_) => write(WriteKind::Replay),
        Event::BranchCreateRequested { .. }
        | Event::BranchSwitchRequested(_)
        | Event::BranchRenameRequested { .. }
        | Event::BranchDeleteRequested { .. }
        | Event::TagCreateRequested { .. }
        | Event::TagDeleteRequested(_)
        | Event::TagPushRequested { .. }
        | Event::RemoteTagDeleteRequested { .. }
        | Event::StashSaveRequested { .. }
        | Event::StashApplyRequested(_)
        | Event::StashPopRequested(_)
        | Event::StashDropRequested(_)
        | Event::PullRequested { .. }
        | Event::SetUpstreamRequested { .. }
        | Event::ResetRequested { .. }
        | Event::WorktreeAddRequested { .. }
        | Event::WorktreeRemoveRequested { .. }
        | Event::SubmoduleRequested { .. }
        | Event::LfsPullRequested { .. }
        | Event::CheckoutPrRequested { .. } => write(WriteKind::Other),
        Event::OpCancelRequested(op) => EventKind::OpCancel(*op),
        Event::RemoveStaleLockRequested => EventKind::RemoveStaleLock,
        Event::StaleLockRemoved => EventKind::StaleLockRemoved,
        Event::NoticeDismissed => EventKind::NoticeDismissed,
        Event::OpProgress(op, _) => EventKind::OpProgress(*op),
        Event::UndoSnapshotTaken { op, .. } => EventKind::UndoSnapshotTaken(*op),
        Event::DiskChanged(_) => EventKind::DiskChanged,
        Event::RefreshRequested => EventKind::Refresh,
        Event::StateRead { read, .. } => EventKind::StateRead(read.0),
        Event::ReadFailed { read, .. } => EventKind::ReadFailed(read.0),
        Event::OpFinished(op, outcome) => EventKind::OpFinished {
            op: *op,
            outcome: outcome.clone(),
        },
        _ => EventKind::Other,
    }
}

fn summarize_commands(commands: &[Command]) -> CmdSummary {
    let mut s = CmdSummary::default();
    for cmd in commands {
        match cmd {
            Command::ReadState { read, .. } => s.read_requested = Some(read.0),
            Command::SnapshotForUndo(point) => s.snapshot_for_undo = Some(point.op),
            Command::RunGit { op, args, .. } => {
                let kind = classify_git_args(args);
                let is_seq = is_sequencer_args(args);
                s.started_op = Some((*op, kind, is_seq));
                if let GitArgs::Push { to, .. } = args {
                    s.started_push_main = to.branch.0 == "main";
                }
            }
            Command::ApplyPatchToIndex { op, .. } => {
                s.started_op = Some((*op, WriteKind::PatchStage, false));
            }
            Command::ApplyPatchToWorktree { op, .. } => {
                s.started_op = Some((*op, WriteKind::DiscardPatch, false));
            }
            Command::ReplayUndo(replay) => {
                s.started_op = Some((replay.op, WriteKind::Undo, false));
            }
            Command::CancelOp(op) => s.cancel_op = Some(*op),
            Command::RemoveStaleLock => s.remove_lock = true,
            Command::PruneUndo(ops) => s.pruned_undo.extend(ops.iter().copied()),
            _ => {}
        }
    }
    s
}

fn classify_git_args(args: &GitArgs) -> WriteKind {
    match args {
        GitArgs::AddPaths(_) | GitArgs::RestoreStagedPaths(_) => WriteKind::FileStage,
        GitArgs::Commit { .. } => WriteKind::Commit,
        GitArgs::DiscardPath { .. } => WriteKind::DiscardPath,
        GitArgs::Fetch { .. } => WriteKind::Fetch,
        GitArgs::Push { .. } => WriteKind::Push,
        GitArgs::InteractiveRebase { .. } | GitArgs::GuardedRebase { .. } => WriteKind::RebaseStart,
        GitArgs::Continue { .. } => WriteKind::RebaseContinue,
        GitArgs::Skip { .. } => WriteKind::RebaseSkip,
        GitArgs::Abort { .. } => WriteKind::RebaseAbort,
        GitArgs::ResolveTakeSide { .. }
        | GitArgs::ResolveRemove { .. }
        | GitArgs::ResolveStage { .. } => WriteKind::ResolveFile,
        GitArgs::CherryPick { .. } | GitArgs::Revert { .. } => WriteKind::Replay,
        _ => WriteKind::Other,
    }
}

fn is_sequencer_args(args: &GitArgs) -> bool {
    matches!(
        args,
        GitArgs::InteractiveRebase { .. }
            | GitArgs::GuardedRebase { .. }
            | GitArgs::Continue {
                operation: invoke_core::Operation::Rebase { .. }
                    | invoke_core::Operation::Apply { .. }
            }
            | GitArgs::Skip {
                operation: invoke_core::Operation::Rebase { .. }
                    | invoke_core::Operation::Apply { .. }
            }
            | GitArgs::Abort {
                operation: invoke_core::Operation::Rebase { .. }
                    | invoke_core::Operation::Apply { .. }
            }
    )
}

fn outcome_model1(outcome: &OpOutcome) -> &'static str {
    match outcome {
        OpOutcome::Succeeded => "Succeeded",
        OpOutcome::Cancelled => "Cancelled",
        OpOutcome::Failed(f) => match f.class {
            ErrorClass::PreconditionChanged => "PreconditionChanged",
            ErrorClass::Expected | ErrorClass::Rejected => "Expected",
            ErrorClass::Bug => "Bug",
            ErrorClass::Environment | ErrorClass::Auth | ErrorClass::Network => "Environment",
        },
    }
}

fn outcome_model3(outcome: &OpOutcome) -> &'static str {
    match outcome {
        OpOutcome::Succeeded => "OSucceeded",
        OpOutcome::Cancelled => "OCancelled",
        OpOutcome::Failed(_) => "OFailed",
    }
}

fn outcome_model5(outcome: &OpOutcome, notice_tag: &str) -> &'static str {
    if notice_tag == "PushRejected" {
        return "Rejected";
    }
    match outcome {
        OpOutcome::Succeeded => "Ok",
        OpOutcome::Cancelled => "Cancelled",
        OpOutcome::Failed(f) if f.class == ErrorClass::PreconditionChanged => "Collision",
        OpOutcome::Failed(_) => "Failed",
    }
}

// ---- small interner & JSON line builder -------------------------------------

#[derive(Default)]
struct Interner<K: Eq + std::hash::Hash> {
    map: HashMap<K, i64>,
}

impl<K: Eq + std::hash::Hash> Interner<K> {
    fn id(&mut self, key: K) -> i64 {
        let next = self.map.len() as i64;
        *self.map.entry(key).or_insert(next)
    }
}

struct JsonLine {
    buf: String,
}

impl JsonLine {
    fn new(action: &str) -> Self {
        let mut buf = String::with_capacity(128);
        let _ = write!(buf, "{{\"action\":\"{action}\"");
        Self { buf }
    }

    fn str(&mut self, key: &str, val: &str) -> &mut Self {
        let _ = write!(self.buf, ",\"{key}\":\"{val}\"");
        self
    }

    fn int(&mut self, key: &str, val: i64) -> &mut Self {
        let _ = write!(self.buf, ",\"{key}\":{val}");
        self
    }

    fn bool(&mut self, key: &str, val: bool) -> &mut Self {
        let _ = write!(self.buf, ",\"{key}\":{val}");
        self
    }

    fn finish(mut self) -> String {
        self.buf.push('}');
        self.buf
    }
}

// ---- Model 1 projector: refresh_vs_user -------------------------------------

fn project_refresh(events: &[RawEvent]) -> Vec<String> {
    let mut out = Vec::new();
    let mut heads: Interner<String> = Interner::default();
    let mut indices: Interner<Vec<u8>> = Interner::default();
    let mut in_undo_snap = false;
    let mut after_rebase_check = false;

    for raw in events {
        match raw {
            RawEvent::Init { disk, core } => {
                let h = heads.id(disk.head_key.clone());
                let idx = indices.id(disk.index_bytes.clone());
                let mut l = JsonLine::new("init");
                l.int("head", h)
                    .int("indexVer", idx)
                    .bool("locked", disk.locked)
                    .str("fresh", core.fresh)
                    .int("queueLen", core.queue_len as i64)
                    .bool("running", core.running_op.is_some())
                    .str("lockRemoval", core.lock_removal);
                out.push(l.finish());
            }
            RawEvent::CoreStep {
                event,
                old,
                new,
                cmds,
            } => {
                let accepted_write = new.queue_len > old.queue_len
                    || (old.running_op != new.running_op && new.running_op.is_some());
                match event {
                    EventKind::UserWrite { kind, .. } => {
                        if accepted_write {
                            let action = match kind {
                                WriteKind::FileStage => "userFileStage",
                                WriteKind::PatchStage => "userPatchStage",
                                WriteKind::Commit => "userCommit",
                                WriteKind::DiscardPatch => "userDiscardPatch",
                                WriteKind::DiscardPath => "userDiscardPath",
                                WriteKind::Undo => "userUndo",
                                _ => "userRunGitPlain",
                            };
                            let mut l = JsonLine::new(action);
                            l.str("fresh", new.fresh)
                                .int("queueLen", new.queue_len as i64)
                                .bool("running", new.running_op.is_some());
                            if let Some((_, _, is_seq)) = cmds.started_op {
                                l.bool("isSequencer", is_seq)
                                    .bool("takesUndo", cmds.snapshot_for_undo.is_some());
                            }
                            out.push(l.finish());
                        } else {
                            let mut l = JsonLine::new("coreOther");
                            l.str("fresh", new.fresh)
                                .int("queueLen", new.queue_len as i64)
                                .bool("running", new.running_op.is_some());
                            out.push(l.finish());
                        }
                    }
                    EventKind::OpCancel(_) | EventKind::RebaseCancel => {
                        let action = if new.queue_len < old.queue_len {
                            "userCancelQueued"
                        } else {
                            "coreOther"
                        };
                        let mut l = JsonLine::new(action);
                        l.int("queueLen", new.queue_len as i64)
                            .bool("running", new.running_op.is_some());
                        out.push(l.finish());
                    }
                    EventKind::RemoveStaleLock => {
                        let mut l = JsonLine::new("userRemoveStaleLock");
                        l.str("lockRemoval", new.lock_removal)
                            .int("queueLen", new.queue_len as i64)
                            .bool("running", new.running_op.is_some());
                        out.push(l.finish());
                    }
                    EventKind::StaleLockRemoved => {
                        let mut l = JsonLine::new("coreStaleLockRemoved");
                        l.str("lockRemoval", new.lock_removal)
                            .str("fresh", new.fresh);
                        out.push(l.finish());
                    }
                    EventKind::Refresh => {
                        let mut l = JsonLine::new("userRefresh");
                        l.str("fresh", new.fresh);
                        if let Some(id) = cmds.read_requested {
                            l.int("readId", id as i64);
                        }
                        out.push(l.finish());
                    }
                    EventKind::DiskChanged => {
                        let mut l = JsonLine::new("watcherFire");
                        l.str("fresh", new.fresh);
                        if let Some(id) = cmds.read_requested {
                            l.int("readId", id as i64);
                        }
                        out.push(l.finish());
                    }
                    EventKind::StateRead(id) => {
                        let mut l = JsonLine::new("coreStateRead");
                        l.int("readId", *id as i64)
                            .str("fresh", new.fresh)
                            .int("queueLen", new.queue_len as i64)
                            .bool("running", new.running_op.is_some());
                        if let Some(locked) = new.snap_locked {
                            l.bool("snapLocked", locked);
                        }
                        if let Some(h) = &new.snap_head_key {
                            l.int("snapHead", heads.id(h.clone()));
                        }
                        out.push(l.finish());
                    }
                    EventKind::ReadFailed(id) => {
                        let mut sh = JsonLine::new("shellReadFailed");
                        sh.int("readId", *id as i64);
                        out.push(sh.finish());
                        let mut l = JsonLine::new("coreReadFailed");
                        l.int("readId", *id as i64)
                            .str("fresh", new.fresh)
                            .int("queueLen", new.queue_len as i64)
                            .bool("running", new.running_op.is_some());
                        out.push(l.finish());
                    }
                    EventKind::UndoSnapshotTaken(_) => {
                        let mut l = JsonLine::new("coreUndoSnapshotTaken");
                        l.bool("running", new.running_op.is_some());
                        out.push(l.finish());
                    }
                    EventKind::OpFinished { outcome, .. } => {
                        after_rebase_check = false;
                        let retried = !old.retry_active && new.retry_active;
                        let mut l = JsonLine::new("coreOpFinished");
                        l.str("outcome", outcome_model1(outcome))
                            .bool("retried", retried)
                            .str("fresh", new.fresh)
                            .int("queueLen", new.queue_len as i64)
                            .bool("running", new.running_op.is_some());
                        out.push(l.finish());
                    }
                    EventKind::NoticeDismissed
                    | EventKind::OpProgress(_)
                    | EventKind::RebasePlanEdited
                    | EventKind::Other => {
                        let mut l = JsonLine::new("coreOther");
                        l.str("fresh", new.fresh)
                            .int("queueLen", new.queue_len as i64)
                            .bool("running", new.running_op.is_some());
                        out.push(l.finish());
                    }
                }
            }
            RawEvent::ShellStep { step, .. } => match step {
                ShellStep::ReadHeadIndex => {
                    out.push(JsonLine::new("shellReadIndex").finish());
                }
                ShellStep::ReadLock { locked } => {
                    let mut l = JsonLine::new("shellReadLock");
                    l.bool("locked", *locked);
                    out.push(l.finish());
                }
                ShellStep::UndoSnapStart => {
                    in_undo_snap = true;
                }
                ShellStep::UndoSnapDone { ok } => {
                    in_undo_snap = false;
                    let mut l = JsonLine::new("shUndoSnap");
                    l.bool("ok", *ok);
                    out.push(l.finish());
                }
                _ if in_undo_snap => {
                    // Internal precheck/lock inside `UndoRunner::snapshot` is
                    // represented atomically by `shUndoSnap`.
                }
                ShellStep::CheckLock { free } => {
                    if !after_rebase_check {
                        let mut l = JsonLine::new("shCheckLock");
                        l.bool("free", *free);
                        out.push(l.finish());
                    }
                }
                ShellStep::CheckValues { ok } => {
                    if !after_rebase_check {
                        let mut l = JsonLine::new("shCheckValues");
                        l.bool("ok", *ok);
                        out.push(l.finish());
                    }
                }
                ShellStep::CheckRefs { ok } => {
                    let mut l = JsonLine::new("shCheckRefs");
                    l.bool("ok", *ok);
                    out.push(l.finish());
                }
                ShellStep::CheckStash { ok } => {
                    let mut l = JsonLine::new("shCheckStash");
                    l.bool("ok", *ok);
                    out.push(l.finish());
                }
                ShellStep::RebaseCheck { ok } => {
                    after_rebase_check = *ok;
                    let mut l = JsonLine::new("shRebaseCheck");
                    l.bool("ok", *ok);
                    out.push(l.finish());
                }
                ShellStep::SequencerRecheck { ok } => {
                    after_rebase_check = false;
                    let mut l = JsonLine::new("shSequencerRecheck");
                    l.bool("ok", *ok);
                    out.push(l.finish());
                }
                ShellStep::LockAcquire { ok } => {
                    let mut l = JsonLine::new("shAcquire");
                    l.bool("ok", *ok);
                    out.push(l.finish());
                }
                ShellStep::LockVerify { ok } => {
                    let mut l = JsonLine::new("shVerify");
                    l.bool("ok", *ok);
                    out.push(l.finish());
                }
                ShellStep::GitExited { tag, success, .. } => match tag {
                    RunTag::StagingPatchCheck | RunTag::DiscardPatchCheck => {
                        let mut l = JsonLine::new("shGitCheck");
                        l.bool("ok", *success);
                        out.push(l.finish());
                    }
                    RunTag::Preflight | RunTag::Clone => {}
                    _ => {
                        let mut l = JsonLine::new("shGitRun");
                        l.bool("ok", *success);
                        out.push(l.finish());
                    }
                },
                ShellStep::LockInstall { ok } => {
                    let mut l = JsonLine::new("shInstall");
                    l.bool("ok", *ok);
                    out.push(l.finish());
                }
                ShellStep::WorktreeInstall { ok } => {
                    let mut l = JsonLine::new("shWorktreeInstall");
                    l.bool("ok", *ok);
                    out.push(l.finish());
                }
                ShellStep::LockReleased => {
                    out.push(JsonLine::new("shLockRelease").finish());
                }
                ShellStep::RemoveLockDone => {
                    out.push(JsonLine::new("shellRemoveLock").finish());
                }
                ShellStep::GitSpawned { .. }
                | ShellStep::CancelFlagSet
                | ShellStep::CancelPoll { .. }
                | ShellStep::CancelSignalled
                | ShellStep::ShellOutcome { .. } => {}
            },
            RawEvent::Outside { kind, disk_after } => {
                let h = heads.id(disk_after.head_key.clone());
                let idx = indices.id(disk_after.index_bytes.clone());
                match kind {
                    OutsideKind::LockAcquireForeign => {
                        let mut l = JsonLine::new("outsideLock");
                        l.int("head", h)
                            .int("indexVer", idx)
                            .bool("locked", disk_after.locked);
                        out.push(l.finish());
                    }
                    OutsideKind::LockReleaseForeign => {
                        let mut l = JsonLine::new("outsideRelease");
                        l.int("head", h)
                            .int("indexVer", idx)
                            .bool("locked", disk_after.locked);
                        out.push(l.finish());
                    }
                    OutsideKind::WorktreeEdit => {
                        let mut l = JsonLine::new("outsideWorktreeEdit");
                        l.int("head", h)
                            .int("indexVer", idx)
                            .bool("locked", disk_after.locked);
                        out.push(l.finish());
                    }
                    OutsideKind::RemoteMoves | OutsideKind::OutsideFetch => {
                        // Remote / tracking-ref updates do not touch HEAD, index, or index.lock.
                    }
                    OutsideKind::OutsideCrash => {
                        let mut l = JsonLine::new("outsideCrash");
                        l.int("head", h)
                            .int("indexVer", idx)
                            .bool("locked", disk_after.locked);
                        out.push(l.finish());
                    }
                    OutsideKind::OutsideCommit
                    | OutsideKind::OutsideCheckout
                    | OutsideKind::OutsideRefresh
                    | OutsideKind::OutsideRebaseAbort
                    | OutsideKind::OutsideRebaseDir
                    | OutsideKind::OutsideRebaseOther
                    | OutsideKind::OutsideMerge
                    | OutsideKind::OutsideOther => {
                        out.push(JsonLine::new("outsideLock").finish());
                        let mut l = JsonLine::new("outsideRelease");
                        l.int("head", h)
                            .int("indexVer", idx)
                            .bool("locked", disk_after.locked);
                        out.push(l.finish());
                    }
                }
            }
        }
    }
    out
}

// ---- Model 2 projector: fetch_vs_local --------------------------------------

fn project_fetch(events: &[RawEvent]) -> Vec<String> {
    let mut out = Vec::new();
    let mut oids: Interner<String> = Interner::default();
    let mut last_local: Option<i64> = None;
    let mut running_net: Option<(OpId, WriteKind)> = None;

    for raw in events {
        match raw {
            RawEvent::Init { disk, core } => {
                let local = disk.local_tip.as_ref().map_or(0, |o| oids.id(o.clone()));
                let remote = disk
                    .remote_tip
                    .as_ref()
                    .map_or(local, |o| oids.id(o.clone()));
                let tracking = disk.tracking_tip.as_ref().map_or(
                    if disk.remote_tip.is_some() {
                        -1
                    } else {
                        remote
                    },
                    |o| oids.id(o.clone()),
                );
                let snap_tracking = core.snap_tracking_oid.as_ref().map_or(
                    if disk.remote_tip.is_some() {
                        -1
                    } else {
                        tracking
                    },
                    |o| oids.id(o.clone()),
                );
                last_local = Some(local);
                let mut l = JsonLine::new("init");
                l.int("remote", remote)
                    .int("tracking", tracking)
                    .int("snapTracking", snap_tracking)
                    .int("local", local);
                out.push(l.finish());
            }
            RawEvent::CoreStep {
                event,
                old,
                new,
                cmds,
            } => {
                let accepted = new.queue_len > old.queue_len
                    || (old.running_op != new.running_op && new.running_op.is_some());
                if let Some((op, kind, _)) = cmds.started_op
                    && (kind == WriteKind::Fetch
                        || (kind == WriteKind::Push && cmds.started_push_main))
                {
                    running_net = Some((op, kind));
                }
                match event {
                    EventKind::UserWrite {
                        kind: WriteKind::Fetch,
                        ..
                    } => {
                        let mut l = JsonLine::new("userRequestFetch");
                        l.bool("accepted", accepted);
                        out.push(l.finish());
                    }
                    EventKind::UserWrite {
                        kind: WriteKind::Push,
                        force_push,
                        push_lease,
                        push_is_main: true,
                    } => {
                        let lease = push_lease.as_ref().map_or(-1, |o| oids.id(o.clone()));
                        let mut l = JsonLine::new("userRequestPush");
                        l.bool("force", *force_push)
                            .int("lease", lease)
                            .bool("accepted", accepted);
                        out.push(l.finish());
                    }
                    EventKind::OpFinished { op, outcome } => {
                        if running_net.is_some_and(|(id, _)| id == *op) {
                            let (_, kind) = running_net.take().unwrap();
                            let mut l = JsonLine::new("coreOpFinished");
                            l.str(
                                "kind",
                                if kind == WriteKind::Fetch {
                                    "Fetch"
                                } else {
                                    "Push"
                                },
                            )
                            .bool("ok", matches!(outcome, OpOutcome::Succeeded));
                            out.push(l.finish());
                        } else {
                            out.push(JsonLine::new("coreOther").finish());
                        }
                    }
                    EventKind::StateRead(_) => {
                        let mut l = JsonLine::new("coreStateRead");
                        if let Some(oid) = &new.snap_tracking_oid {
                            l.int("snapTracking", oids.id(oid.clone()));
                        }
                        out.push(l.finish());
                    }
                    _ => {
                        out.push(JsonLine::new("coreOther").finish());
                    }
                }
            }
            RawEvent::ShellStep {
                step: ShellStep::GitExited { tag, success, .. },
                disk_after: Some(disk),
            } => {
                let local = disk.local_tip.as_ref().map(|o| oids.id(o.clone()));
                let remote = disk.remote_tip.as_ref().map(|o| oids.id(o.clone()));
                let tracking = disk.tracking_tip.as_ref().map(|o| oids.id(o.clone()));
                match running_net.map(|(_, k)| k) {
                    Some(WriteKind::Fetch) if *tag == RunTag::GitRunner => {
                        let mut l = JsonLine::new("shellFetchDone");
                        l.bool("ok", *success);
                        if let Some(t) = tracking {
                            l.int("tracking", t);
                        }
                        if let Some(loc) = local {
                            l.int("local", loc);
                        }
                        out.push(l.finish());
                    }
                    Some(WriteKind::Push) if *tag == RunTag::GitRunner => {
                        let mut l = JsonLine::new("shellPushDone");
                        l.bool("ok", *success);
                        if let Some(r) = remote {
                            l.int("remote", r);
                        }
                        if let Some(t) = tracking {
                            l.int("tracking", t);
                        }
                        out.push(l.finish());
                    }
                    _ => {
                        if let Some(loc) = local
                            && last_local != Some(loc)
                        {
                            last_local = Some(loc);
                            let mut l = JsonLine::new("userCommit");
                            l.int("local", loc);
                            out.push(l.finish());
                        }
                    }
                }
            }
            RawEvent::Outside { kind, disk_after } => {
                let local = disk_after.local_tip.as_ref().map(|o| oids.id(o.clone()));
                let remote = disk_after.remote_tip.as_ref().map(|o| oids.id(o.clone()));
                let tracking = disk_after.tracking_tip.as_ref().map(|o| oids.id(o.clone()));
                match kind {
                    OutsideKind::RemoteMoves => {
                        let mut l = JsonLine::new("remoteMoves");
                        if let Some(r) = remote {
                            l.int("remote", r);
                        }
                        out.push(l.finish());
                    }
                    OutsideKind::OutsideFetch => {
                        let mut l = JsonLine::new("outsideFetch");
                        if let Some(t) = tracking {
                            l.int("tracking", t);
                        }
                        out.push(l.finish());
                    }
                    _ => {
                        if let Some(loc) = local
                            && last_local != Some(loc)
                        {
                            last_local = Some(loc);
                            let mut l = JsonLine::new("userCommit");
                            l.int("local", loc);
                            out.push(l.finish());
                        }
                    }
                }
            }
            RawEvent::ShellStep { .. } => {}
        }
    }
    out
}

// ---- Model 3 projector: cancel (per-op slices) ------------------------------

fn project_cancel_slices(events: &[RawEvent]) -> Vec<Vec<String>> {
    struct Slice {
        op: OpId,
        lines: Vec<String>,
        saw_cancel: bool,
    }

    let mut completed = Vec::new();
    let mut current: Option<Slice> = None;

    for raw in events {
        match raw {
            RawEvent::CoreStep {
                event,
                old,
                new,
                cmds,
            } => {
                if let Some((op, _, _)) = cmds.started_op {
                    // Start a potential cancel slice when a RunGit starts.
                    // Note: when dispatch emits `[SnapshotForUndo, RunGit]` in one
                    // step, `undo.pending` is `Recording` (not `Taken` yet).
                    let has_undo = cmds.snapshot_for_undo.is_some() || new.undo_pending_taken;
                    let mut init = JsonLine::new("init");
                    init.bool("killable", new.running_killable)
                        .bool("hasUndo", has_undo)
                        .str("core", "CRunning")
                        .bool("cancelCmd", false)
                        .bool("cancelFlag", false)
                        .bool("termSent", false);
                    current = Some(Slice {
                        op,
                        lines: vec![init.finish()],
                        saw_cancel: false,
                    });
                }
                if let Some(slice) = &mut current {
                    match event {
                        EventKind::OpCancel(op) if *op == slice.op => {
                            slice.saw_cancel = true;
                            let mut l = JsonLine::new("userCancel");
                            l.str(
                                "core",
                                if new.running_cancelling {
                                    "CCancelling"
                                } else {
                                    "CRunning"
                                },
                            )
                            .bool("cancelCmd", cmds.cancel_op == Some(*op));
                            slice.lines.push(l.finish());
                        }
                        EventKind::OpProgress(op) if *op == slice.op => {
                            slice.lines.push(JsonLine::new("coreOther").finish());
                        }
                        EventKind::OpFinished { op, outcome } if *op == slice.op => {
                            let undo = if !old.undo_pending_taken {
                                "UNone"
                            } else if cmds.pruned_undo.contains(op) {
                                "UPruned"
                            } else {
                                "UKept"
                            };
                            let mut l = JsonLine::new("coreOpFinished");
                            l.str("core", "CEnded")
                                .str("outcome", outcome_model3(outcome))
                                .str("undo", undo);
                            slice.lines.push(l.finish());
                            let finished = current.take().expect("active slice");
                            if finished.saw_cancel {
                                completed.push(finished.lines);
                            }
                        }
                        _ => {}
                    }
                }
            }
            RawEvent::ShellStep { step, disk_after } => {
                if let Some(slice) = &mut current {
                    match step {
                        ShellStep::CancelFlagSet => {
                            let mut l = JsonLine::new("shellCancel");
                            l.bool("cancelFlag", true);
                            slice.lines.push(l.finish());
                        }
                        ShellStep::CancelPoll { cancel_flag } => {
                            let mut l = JsonLine::new("shellPoll");
                            l.bool("cancelFlag", *cancel_flag);
                            slice.lines.push(l.finish());
                        }
                        ShellStep::CancelSignalled => {
                            let mut l = JsonLine::new("shellCheckCancel");
                            l.bool("termSent", true);
                            slice.lines.push(l.finish());
                        }
                        ShellStep::ShellOutcome { outcome } => {
                            let mut l = JsonLine::new("shellOutcome");
                            l.str("outcome", outcome_model3(outcome));
                            if let Some(disk) = disk_after {
                                l.bool("indexLock", disk.locked);
                            }
                            slice.lines.push(l.finish());
                        }
                        _ => {}
                    }
                }
            }
            RawEvent::Init { .. } | RawEvent::Outside { .. } => {}
        }
    }
    completed
}

// ---- Model 4 projector: rebase_flow -----------------------------------------

fn project_rebase(events: &[RawEvent]) -> Vec<String> {
    let mut out = Vec::new();
    let mut origins: Interner<String> = Interner::default();
    let mut in_undo_snap = false;
    let mut in_rebase_op = false;
    let mut checked_current = false;
    let mut rebase_queued: usize = 0;

    for raw in events {
        match raw {
            RawEvent::Init { disk, core } => {
                let mut l = JsonLine::new("init");
                add_disk_phase_fields(&mut l, &disk.phase, &mut origins, true);
                l.str("appRebase", core.app_rebase)
                    .str("intent", core.rebase_intent)
                    .int("queueLen", core.queue_len as i64)
                    .str("fresh", core.fresh);
                out.push(l.finish());
            }
            RawEvent::CoreStep {
                event,
                old,
                new,
                cmds,
            } => {
                if let Some((_, kind, _)) = cmds.started_op {
                    in_rebase_op = matches!(
                        kind,
                        WriteKind::RebaseStart
                            | WriteKind::RebaseContinue
                            | WriteKind::RebaseSkip
                            | WriteKind::RebaseAbort
                            | WriteKind::ResolveFile
                            | WriteKind::Replay
                            | WriteKind::Push
                    );
                    checked_current = false;
                }
                match event {
                    EventKind::RebasePlanEdited => {
                        let mut l = JsonLine::new("userEditPlan");
                        l.str("appRebase", new.app_rebase);
                        out.push(l.finish());
                    }
                    EventKind::RebaseCancel => {
                        if new.queue_len < old.queue_len {
                            rebase_queued =
                                rebase_queued.saturating_sub(old.queue_len - new.queue_len);
                        }
                        let mut l = JsonLine::new("userRebaseCancel");
                        l.str("appRebase", new.app_rebase)
                            .str("intent", new.rebase_intent)
                            .int("queueLen", rebase_queued as i64);
                        out.push(l.finish());
                    }
                    EventKind::UserWrite { kind, .. } => {
                        let action = match kind {
                            WriteKind::RebaseStart => "userStartRebase",
                            WriteKind::RebaseContinue => "userContinue",
                            WriteKind::RebaseSkip => "userSkip",
                            WriteKind::RebaseAbort => "userAbort",
                            WriteKind::ResolveFile => "userResolve",
                            WriteKind::Replay => "userReplay",
                            WriteKind::Push => "userForcePush",
                            _ => "coreOther",
                        };
                        if action != "coreOther" && new.queue_len > old.queue_len {
                            rebase_queued += new.queue_len - old.queue_len;
                        }
                        let mut l = JsonLine::new(action);
                        l.str("appRebase", new.app_rebase)
                            .str("intent", new.rebase_intent)
                            .str("fresh", new.fresh);
                        if action != "coreOther" {
                            l.int("queueLen", rebase_queued as i64);
                        }
                        out.push(l.finish());
                    }
                    EventKind::OpCancel(_) => {
                        let action = if new.queue_len < old.queue_len && rebase_queued > 0 {
                            rebase_queued =
                                rebase_queued.saturating_sub(old.queue_len - new.queue_len);
                            "userCancelQueued"
                        } else {
                            "coreOther"
                        };
                        let mut l = JsonLine::new(action);
                        l.str("appRebase", new.app_rebase);
                        if action == "userCancelQueued" {
                            l.int("queueLen", rebase_queued as i64);
                        }
                        out.push(l.finish());
                    }
                    EventKind::UndoSnapshotTaken(_) => {
                        if in_rebase_op {
                            let mut l = JsonLine::new("coreUndoSnapshotTaken");
                            l.str("appRebase", new.app_rebase);
                            out.push(l.finish());
                        } else {
                            let mut l = JsonLine::new("coreOther");
                            l.str("appRebase", new.app_rebase).str("fresh", new.fresh);
                            out.push(l.finish());
                        }
                    }
                    EventKind::OpFinished { outcome, .. } => {
                        if in_rebase_op {
                            in_rebase_op = false;
                            checked_current = false;
                            let mut l = JsonLine::new("coreOpFinished");
                            l.bool("ok", matches!(outcome, OpOutcome::Succeeded))
                                .str("appRebase", new.app_rebase)
                                .str("intent", new.rebase_intent)
                                .str("fresh", new.fresh)
                                .int("queueLen", rebase_queued as i64);
                            out.push(l.finish());
                        } else {
                            let mut l = JsonLine::new("coreOther");
                            l.str("appRebase", new.app_rebase).str("fresh", new.fresh);
                            out.push(l.finish());
                        }
                    }
                    EventKind::StateRead(id) => {
                        if new.queue_len < old.queue_len {
                            rebase_queued =
                                rebase_queued.saturating_sub(old.queue_len - new.queue_len);
                        }
                        let mut l = JsonLine::new("coreStateRead");
                        l.int("readId", *id as i64)
                            .str("snapPhase", new.snap_phase)
                            .str("appRebase", new.app_rebase)
                            .str("fresh", new.fresh);
                        out.push(l.finish());
                    }
                    EventKind::ReadFailed(id) => {
                        let mut l = JsonLine::new("coreReadFailed");
                        l.int("readId", *id as i64)
                            .str("appRebase", new.app_rebase)
                            .str("fresh", new.fresh);
                        out.push(l.finish());
                    }
                    EventKind::DiskChanged => {
                        let mut l = JsonLine::new("watcherEvent");
                        l.str("fresh", new.fresh);
                        out.push(l.finish());
                    }
                    EventKind::Refresh => {
                        let mut l = JsonLine::new("userRefresh");
                        l.str("fresh", new.fresh);
                        out.push(l.finish());
                    }
                    _ => {
                        let mut l = JsonLine::new("coreOther");
                        l.str("appRebase", new.app_rebase).str("fresh", new.fresh);
                        out.push(l.finish());
                    }
                }
            }
            RawEvent::ShellStep { step, disk_after } => match step {
                ShellStep::ReadLock { .. } => {
                    out.push(JsonLine::new("shellRead").finish());
                }
                ShellStep::UndoSnapStart => {
                    in_undo_snap = true;
                }
                ShellStep::UndoSnapDone { ok } => {
                    in_undo_snap = false;
                    if in_rebase_op {
                        let mut l = JsonLine::new("shellUndoSnapshot");
                        l.bool("ok", *ok);
                        out.push(l.finish());
                    }
                }
                _ if in_undo_snap || !in_rebase_op => {}
                ShellStep::CheckLock { free: false }
                | ShellStep::CheckValues { ok: false }
                | ShellStep::CheckRefs { ok: false }
                | ShellStep::RebaseCheck { .. } => {
                    if !checked_current {
                        checked_current = true;
                        let ok = matches!(step, ShellStep::RebaseCheck { ok: true });
                        let mut l = JsonLine::new("shellCheck");
                        l.bool("ok", ok);
                        out.push(l.finish());
                    }
                }
                ShellStep::SequencerRecheck { ok } => {
                    let mut l = JsonLine::new("shellRecheck");
                    l.bool("ok", *ok);
                    out.push(l.finish());
                }
                ShellStep::GitExited { tag, success, .. } if *tag == RunTag::GitRunner => {
                    if !checked_current {
                        checked_current = true;
                        let mut ck = JsonLine::new("shellCheck");
                        ck.bool("ok", true);
                        out.push(ck.finish());
                    }
                    let mut l = JsonLine::new("gitRun");
                    l.bool("ok", *success);
                    if let Some(disk) = disk_after {
                        add_disk_phase_fields(
                            &mut l,
                            &disk.phase,
                            &mut origins,
                            rebase_queued == 0 && !in_rebase_op,
                        );
                    }
                    out.push(l.finish());
                }
                _ => {}
            },
            RawEvent::Outside { kind, disk_after } => match kind {
                OutsideKind::OutsideRebaseAbort => {
                    let mut l = JsonLine::new("outsideAbort");
                    add_disk_phase_fields(
                        &mut l,
                        &disk_after.phase,
                        &mut origins,
                        rebase_queued == 0 && !in_rebase_op,
                    );
                    out.push(l.finish());
                }
                OutsideKind::OutsideRebaseDir => {
                    let mut l = JsonLine::new("outsideRebaseDir");
                    add_disk_phase_fields(
                        &mut l,
                        &disk_after.phase,
                        &mut origins,
                        rebase_queued == 0 && !in_rebase_op,
                    );
                    out.push(l.finish());
                }
                OutsideKind::OutsideMerge => {
                    let mut l = JsonLine::new("outsideMerge");
                    add_disk_phase_fields(
                        &mut l,
                        &disk_after.phase,
                        &mut origins,
                        rebase_queued == 0 && !in_rebase_op,
                    );
                    out.push(l.finish());
                }
                OutsideKind::OutsideRebaseOther => {
                    // `before_next_shell` in `r05b` aborts the old rebase and starts
                    // a new rebase on another branch atomically from the driver's
                    // point of view: emit `outsideAbort` then `outsideRebaseDir`.
                    out.push(JsonLine::new("outsideAbort").finish());
                    let mut l = JsonLine::new("outsideRebaseDir");
                    add_disk_phase_fields(
                        &mut l,
                        &disk_after.phase,
                        &mut origins,
                        rebase_queued == 0 && !in_rebase_op,
                    );
                    out.push(l.finish());
                }
                _ => {
                    let mut l = JsonLine::new("outsideOther");
                    add_disk_phase_fields(
                        &mut l,
                        &disk_after.phase,
                        &mut origins,
                        rebase_queued == 0 && !in_rebase_op,
                    );
                    out.push(l.finish());
                }
            },
        }
    }
    out
}

fn add_disk_phase_fields(
    line: &mut JsonLine,
    phase: &DiskPhase,
    origins: &mut Interner<String>,
    reset_on_clean: bool,
) {
    line.str("diskPhase", phase.tag());
    match phase {
        DiskPhase::Clean => {
            if reset_on_clean {
                *origins = Interner::default();
            }
            line.bool("diskConflict", false).str("diskPause", "PNone");
        }
        DiskPhase::Rebasing {
            origin_key,
            step,
            conflict,
            pause,
        } => {
            line.int("diskOrigin", origins.id(origin_key.clone()) + 1)
                .int("diskStep", *step as i64)
                .bool("diskConflict", *conflict)
                .str("diskPause", pause);
        }
        DiskPhase::Merging { conflict }
        | DiskPhase::CherryPick { conflict }
        | DiskPhase::Revert { conflict } => {
            line.bool("diskConflict", *conflict)
                .str("diskPause", if *conflict { "PConflict" } else { "PNone" });
        }
    }
}

// ---- Model 5 projector: notices_core ----------------------------------------

fn project_notices_core(events: &[RawEvent]) -> Vec<String> {
    let mut out = Vec::new();

    for raw in events {
        match raw {
            RawEvent::Init { disk, core } => {
                let mut l = JsonLine::new("init");
                l.str("noticeTag", core.notice_tag)
                    .str("fresh", core.fresh)
                    .int("queueLen", core.queue_len as i64)
                    .bool("running", core.running_op.is_some())
                    .bool("cancelling", core.running_cancelling)
                    .bool("retryActive", core.retry_active)
                    .bool("snapLock", core.snap_locked.unwrap_or(false))
                    .bool("diskLock", disk.locked);
                out.push(l.finish());
            }
            RawEvent::CoreStep {
                event, old, new, ..
            } => {
                let accepted_write = new.queue_len > old.queue_len
                    || (old.running_op != new.running_op && new.running_op.is_some());
                match event {
                    EventKind::UserWrite { kind, .. } => {
                        let k = match kind {
                            WriteKind::FileStage => "Stage",
                            WriteKind::Fetch => "Fetch",
                            WriteKind::Push => "Push",
                            _ => "Other",
                        };
                        if accepted_write {
                            let mut l = JsonLine::new("userRequest");
                            l.str("kind", k)
                                .str("noticeTag", new.notice_tag)
                                .int("queueLen", new.queue_len as i64)
                                .bool("running", new.running_op.is_some());
                            out.push(l.finish());
                        } else if new.notice_tag == "Refused" {
                            let mut l = JsonLine::new("userRefused");
                            l.str("kind", k)
                                .str("noticeTag", new.notice_tag)
                                .int("queueLen", new.queue_len as i64)
                                .bool("running", new.running_op.is_some());
                            out.push(l.finish());
                        } else {
                            let mut l = JsonLine::new("coreOther");
                            l.str("noticeTag", new.notice_tag)
                                .str("fresh", new.fresh)
                                .int("queueLen", new.queue_len as i64)
                                .bool("running", new.running_op.is_some());
                            out.push(l.finish());
                        }
                    }
                    EventKind::OpCancel(_) => {
                        let mut l = JsonLine::new("userCancel");
                        l.str("noticeTag", new.notice_tag)
                            .int("queueLen", new.queue_len as i64)
                            .bool("running", new.running_op.is_some())
                            .bool("cancelling", new.running_cancelling);
                        out.push(l.finish());
                    }
                    EventKind::RemoveStaleLock => {
                        let mut l = JsonLine::new("userRemoveLock");
                        l.bool("accepted", new.lock_removal == "Removing")
                            .str("noticeTag", new.notice_tag);
                        out.push(l.finish());
                    }
                    EventKind::NoticeDismissed => {
                        let mut l = JsonLine::new("userDismiss");
                        l.str("noticeTag", new.notice_tag);
                        out.push(l.finish());
                    }
                    EventKind::OpFinished { outcome, .. } => {
                        let retried = !old.retry_active && new.retry_active;
                        let mut l = JsonLine::new("opFinished");
                        l.str("outcome", outcome_model5(outcome, new.notice_tag))
                            .bool("retried", retried)
                            .bool("retryActive", new.retry_active)
                            .str("noticeTag", new.notice_tag)
                            .str("fresh", new.fresh)
                            .int("queueLen", new.queue_len as i64)
                            .bool("running", new.running_op.is_some());
                        out.push(l.finish());
                    }
                    EventKind::StateRead(_) => {
                        let mut l = JsonLine::new("readLands");
                        l.str("fresh", new.fresh)
                            .str("noticeTag", new.notice_tag)
                            .bool("snapLock", new.snap_locked.unwrap_or(false))
                            .int("queueLen", new.queue_len as i64)
                            .bool("running", new.running_op.is_some());
                        out.push(l.finish());
                    }
                    EventKind::ReadFailed(_) => {
                        let mut l = JsonLine::new("readFails");
                        l.str("fresh", new.fresh).str("noticeTag", new.notice_tag);
                        out.push(l.finish());
                    }
                    EventKind::DiskChanged | EventKind::Refresh | EventKind::StaleLockRemoved => {
                        let mut l = JsonLine::new("diskChanged");
                        l.str("fresh", new.fresh).str("noticeTag", new.notice_tag);
                        out.push(l.finish());
                    }
                    EventKind::RebaseCancel if new.queue_len < old.queue_len => {
                        let mut l = JsonLine::new("userCancel");
                        l.str("noticeTag", new.notice_tag)
                            .int("queueLen", new.queue_len as i64)
                            .bool("running", new.running_op.is_some())
                            .bool("cancelling", new.running_cancelling);
                        out.push(l.finish());
                    }
                    _ => {
                        let mut l = JsonLine::new("coreOther");
                        l.str("noticeTag", new.notice_tag).str("fresh", new.fresh);
                        out.push(l.finish());
                    }
                }
            }
            RawEvent::Outside {
                kind: OutsideKind::LockAcquireForeign | OutsideKind::LockReleaseForeign,
                disk_after,
            } => {
                let mut l = JsonLine::new("lockFlip");
                l.bool("diskLock", disk_after.locked);
                out.push(l.finish());
            }
            RawEvent::ShellStep { .. } | RawEvent::Outside { .. } => {}
        }
    }
    out
}
