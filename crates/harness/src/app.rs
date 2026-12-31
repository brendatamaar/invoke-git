//! The side under test: the real core's `step()` driving the real shell
//! (git runner, staging runner, undo runner, state read) on one repo, one
//! command at a time. No UI, no watcher thread: an outside change reaches
//! the core as the `DiskChanged` the watcher would have sent.
//!
//! F4: the app also carries the decision [`Recorder`]. Its hooks sit where
//! a decision is taken or reaches the shell (`deliver` for core decisions,
//! `exec` for shell prechecks) and only observe: the repo through git and
//! plain file reads, the app through what it decided.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, SystemTime};

use invoke_core::event::ALL_AREAS;
use invoke_core::{
    Action, Area, ChangeSet, Command, Event, Failure, GitArgs, Head, Notice, OpId, OpOutcome,
    OpPhase, Refusal, RepoId, RepoState, Snapshot, UndoPending, WriteRequest, open, step,
};
use shell::undo::Snapshotted;
use shell::{DiscardRunner, Git, GitRunner, StagingRunner, UndoRunner, read::read_event};

use crate::gitdir::RepoDir;
use crate::record::{self, Enc, OpSeen, RawFile, RawHead, RawIndex, RawObs, Recorder, app_class};
use crate::trace::{OutsideKind, TraceRecorder};

/// What the core said about one request, read off its notice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Succeeded,
    /// Turned down before anything ran, with a reason.
    Refused(Refusal),
    /// Ran and ended badly; the class is the shell's classification.
    Failed(Failure),
    Cancelled,
    /// Neither a refusal nor an end: the request was silently dropped (or
    /// is still waiting in the queue).
    Nothing,
}

/// Another process acting on the repo inside the window between the core's
/// plan and the shell's checks (F4 design §3, `InWindow`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outside {
    /// Takes `index.lock`; released once the write's result is out.
    HoldLock,
    /// Rewrites one tracked file with other bytes of the same size and
    /// stages it.
    RestageSameSize,
    /// Moves a tracked file's mtime and runs `git update-index --refresh`:
    /// the index bytes change, the entries do not.
    Refresh,
    /// `git commit --allow-empty`: `HEAD` moves, the index does not.
    OutsideCommit,
    /// `git add -N` of a new file.
    IntentToAdd,
}

/// The file `Outside::IntentToAdd` creates.
pub const ITA_FILE: &str = "ita.txt";

/// Runs `outside` on one repo; the shell lines it amounts to, for the
/// replay script (the twin gets the same call).
pub fn disturb(dir: &RepoDir, outside: Outside) -> Vec<String> {
    match outside {
        Outside::HoldLock => {
            fs::write(dir.paths.git_dir.join("index.lock"), b"").expect("take index.lock");
            vec!["touch .git/index.lock  # another process holds the lock".into()]
        }
        Outside::RestageSameSize => {
            let Some((path, mut bytes)) = first_tracked(dir) else {
                return Vec::new();
            };
            bytes[0] = if bytes[0] == b'#' { b'%' } else { b'#' };
            fs::write(dir.full(&path), &bytes).expect("rewrite file");
            assert!(dir.git(&["add", "--", &path]).ok, "outside git add failed");
            vec![
                format!(
                    "printf %s {} > {}",
                    crate::gitdir::dollar_quote(&String::from_utf8_lossy(&bytes)),
                    crate::gitdir::quote(&path)
                ),
                format!("git add -- {}", crate::gitdir::quote(&path)),
            ]
        }
        Outside::Refresh => {
            let Some((path, _)) = first_tracked(dir) else {
                return Vec::new();
            };
            let file = fs::File::options()
                .write(true)
                .open(dir.full(&path))
                .expect("open file to touch");
            let later = SystemTime::now() + Duration::from_secs(5);
            file.set_modified(later).expect("touch file");
            drop(file);
            let _ = dir.git(&["update-index", "-q", "--refresh"]);
            vec![
                format!("touch {}", crate::gitdir::quote(&path)),
                "git update-index -q --refresh".into(),
            ]
        }
        Outside::OutsideCommit => {
            assert!(
                dir.git(&["commit", "-q", "--allow-empty", "-m", "outside"])
                    .ok,
                "outside commit failed"
            );
            vec!["git commit -q --allow-empty -m outside".into()]
        }
        Outside::IntentToAdd => {
            if !dir.full(ITA_FILE).exists() {
                dir.write(ITA_FILE, "intent\n");
            }
            let _ = dir.git(&["add", "-N", "--", ITA_FILE]);
            vec![
                format!("[ -e {ITA_FILE} ] || printf 'intent\\n' > {ITA_FILE}"),
                format!("git add -N -- {ITA_FILE}"),
            ]
        }
    }
}

/// The first tracked, non-empty regular file, with its bytes.
fn first_tracked(dir: &RepoDir) -> Option<(String, Vec<u8>)> {
    let listing = dir.git(&["ls-files", "-z"]);
    String::from_utf8_lossy(&listing.stdout)
        .split('\0')
        .filter(|path| !path.is_empty())
        .find_map(|path| {
            let bytes = fs::read(dir.full(path)).ok()?;
            (!bytes.is_empty()).then(|| (path.to_owned(), bytes))
        })
}

/// A disturbance armed for the next write that reaches the shell.
#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub outside: Outside,
    /// Before the `SnapshotForUndo` of the write, not after it.
    pub before_snapshot: bool,
}

/// A write on its way through the shell: the observations around it.
struct Run {
    /// Right before the shell ran: after the disturbance.
    shell: RawObs,
    entries: Vec<(String, u32)>,
    /// Unmerged index entries before the shell ran (`ls-files --unmerged`), so
    /// R04b `conflicted` only counts a new or changed conflict.
    unmerged: String,
    /// A discard's file, for `landed`.
    file: Option<(String, RawFile)>,
    /// Records the precheck case once the outcome is known.
    precheck: Option<Precheck>,
    /// F6: an outside action ran on disk while the shell ran (a replay
    /// step hook). The F4 precheck and finish-undo abstractions only encode
    /// runs whose disk stayed put after the shell started (`landed` would
    /// credit the outside change to the op), so those cases are not recorded.
    disturbed: bool,
}

/// A precheck case waiting for the shell's outcome.
struct Precheck {
    kind: &'static str,
    ns: Vec<u64>,
    flags_refusal: bool,
}

/// A custom disturbance fired right before the next shell run.
pub type ShellDisturbance = Box<dyn FnOnce(&RepoDir)>;

/// F6 command scheduler (`docs/phases/F6-model-to-code-replay.md` §2): while
/// installed on the [`App`], the commands a `core::step` returns are held in
/// `pending_commands` instead of running, and the event a shell run reports
/// back is held in `pending_events` instead of reaching the core. The replay
/// releases each one exactly when the model trace takes the matching step,
/// so `ReadState`, `RemoveStaleLock`, `SnapshotForUndo` and the writes can
/// interleave with other `core::step` calls the way the model says.
#[derive(Debug, Default)]
pub struct Schedule {
    pub pending_commands: VecDeque<Command>,
    pub pending_events: VecDeque<Event>,
    /// `OpProgress` events a git run reported (not modelled: dropped, and
    /// counted here so a test can see they happened).
    pub dropped_progress: usize,
}

pub struct App {
    pub repo: RepoDir,
    pub state: RepoState,
    runner: GitRunner,
    staging: StagingRunner,
    discard: DiscardRunner,
    undo: UndoRunner,
    /// Operations whose undo snapshot failed: their git run is skipped.
    skip: BTreeSet<OpId>,
    pub recorder: Recorder,
    pub trace: TraceRecorder,
    scratch: PathBuf,
    /// Armed by the world for one request; taken when it fires.
    pub window: Option<Window>,
    /// Queue of repeated window disturbances (e.g. double-collision retry tests).
    pub windows: VecDeque<Window>,
    /// Optional custom disturbance fired right before the next shell run.
    pub before_next_shell: Option<ShellDisturbance>,
    /// The disturbance that ran during the last request, for the twin.
    pub window_ran: Option<Outside>,
    /// Send `OpCancelRequested` as soon as the next `RunGit` starts.
    pub cancel_soon: bool,
    /// Send `OpCancelRequested` once this file appears during the next `RunGit`
    /// (for deterministic post-commit cancel tests, R04).
    pub cancel_after_file: Option<PathBuf>,
    cancel_sent: BTreeSet<OpId>,
    runs: HashMap<OpId, Run>,
    args_of: HashMap<OpId, GitArgs>,
    /// The branch the last push request was made from (R06b).
    push_local: Option<String>,
    /// Hold `ReadState` commands instead of running them.
    pub defer_reads: bool,
    deferred: Vec<Command>,
    /// F6: the command scheduler; `None` runs every command at once (F4/F5).
    pub schedule: Option<Schedule>,
    /// F6: precheck (R01) and finish-undo (R04) cases left out because an
    /// outside action changed the disk mid-run.
    pub disturbed_cases: usize,
    /// F6: the disk when the core emitted a held `SnapshotForUndo`.
    emitted: HashMap<OpId, RawObs>,
    /// F6: an outside commit/fetch moved refs while no `StateRead` landed yet.
    pub replay_outside_moved: bool,
}

impl App {
    pub fn open(repo: RepoDir, editor: Option<&Path>) -> Self {
        Self::open_inner(repo, editor, false)
    }

    /// F6: opens with the command scheduler installed, so `open`'s first
    /// `ReadState` waits in `pending_commands` (the model's `init` may start
    /// before or after that read lands). The trace recorder is in-memory.
    pub fn open_scheduled(repo: RepoDir, editor: Option<&Path>) -> Self {
        Self::open_inner(repo, editor, true)
    }

    fn open_inner(repo: RepoDir, editor: Option<&Path>, scheduled: bool) -> Self {
        let git = || Git::detect("git").expect("git on PATH");
        let (state, commands) = open(RepoId {
            root_commit: None,
            remote_url: None,
        });
        let mut runner = GitRunner::new(git(), repo.paths.clone()).with_env(repo.env.clone());
        if let Some(editor) = editor {
            runner = runner.with_rebase_editor(editor);
        }
        let scratch = repo.paths.workdir.with_file_name("recorder-scratch");
        fs::create_dir_all(&scratch).expect("create recorder scratch");
        let mut app = Self {
            runner,
            staging: StagingRunner::new(git(), repo.paths.clone()).with_env(repo.env.clone()),
            discard: DiscardRunner::new(git(), repo.paths.clone()).with_env(repo.env.clone()),
            undo: UndoRunner::new(git(), repo.paths.clone()).with_env(repo.env.clone()),
            repo,
            state,
            skip: BTreeSet::new(),
            recorder: Recorder::default(),
            trace: TraceRecorder::disabled(),
            scratch,
            window: None,
            windows: VecDeque::new(),
            before_next_shell: None,
            window_ran: None,
            cancel_soon: false,
            cancel_after_file: None,
            cancel_sent: BTreeSet::new(),
            runs: HashMap::new(),
            args_of: HashMap::new(),
            push_local: None,
            defer_reads: false,
            deferred: Vec::new(),
            schedule: scheduled.then(Schedule::default),
            disturbed_cases: 0,
            emitted: HashMap::new(),
            replay_outside_moved: false,
        };
        if scheduled {
            if let Some(schedule) = &mut app.schedule {
                schedule.pending_commands.extend(commands);
            }
            app.trace = TraceRecorder::in_memory(&app.repo, &app.state);
            return app;
        }
        for command in commands {
            app.exec(command);
        }
        app.trace = TraceRecorder::from_env(&app.repo, &app.state);
        app
    }

    /// The repo as plain git sees it now; every index file seen also
    /// feeds the R02 pairs.
    pub fn observe(&mut self) -> RawObs {
        let obs = record::observe(&self.repo);
        self.recorder.saw_index(&obs.index, &self.scratch);
        obs
    }

    /// The repo as the core planned `op` on it: the observation saved before
    /// `SnapshotForUndo` when `op` took one (so a `before_snapshot` disturbance
    /// that the snapshot let pass does not overwrite `planned`), or a fresh
    /// observation otherwise.
    fn planned_for(&mut self, op: OpId) -> RawObs {
        if let Some(seen) = self.recorder.ops.get(&op.0) {
            seen.before.clone()
        } else {
            self.observe()
        }
    }

    pub fn deliver(&mut self, event: Event) {
        let before = Before::of(self, &event);
        let (state, commands) = step(self.state.clone(), event.clone());
        let old = std::mem::replace(&mut self.state, state);
        self.trace
            .record_core_step(&self.repo, &event, &old, &self.state, &commands);
        self.after_step(&event, &old, &before, &commands);
        if self.schedule.is_some() {
            for command in &commands {
                if let Command::SnapshotForUndo(point) = command {
                    let seen = self.observe();
                    self.emitted.insert(point.op, seen);
                }
            }
            if let Some(schedule) = &mut self.schedule {
                schedule.pending_commands.extend(commands);
            }
            return;
        }
        for command in commands {
            self.exec(command);
        }
    }

    /// F6: runs one command now (the scheduler releases it here). The event
    /// its shell run reports is queued while the scheduler is installed.
    pub fn run_command(&mut self, command: Command) {
        self.exec(command);
    }

    /// A shell result: straight to the core, or held by the scheduler.
    fn shell_result(&mut self, event: Event) {
        if let Some(schedule) = &mut self.schedule {
            schedule.pending_events.push_back(event);
        } else {
            self.deliver(event);
        }
    }

    /// Records an external disk change driven outside `core`/`shell`.
    pub fn record_outside(&mut self, kind: OutsideKind) {
        self.trace.record_outside(&self.repo, kind);
    }

    /// Runs the reads held back by `defer_reads`.
    pub fn flush_reads(&mut self) {
        self.defer_reads = false;
        for command in std::mem::take(&mut self.deferred) {
            self.exec(command);
        }
    }

    fn exec(&mut self, command: Command) {
        match command {
            Command::ReadState { .. } if self.defer_reads => self.deferred.push(command),
            Command::ReadState { read, .. } => {
                let event = {
                    let _probe = self.trace.enter_shell();
                    read_event(&self.repo.paths, read)
                };
                self.shell_result(event);
            }
            Command::SnapshotForUndo(point) => {
                // F6: a held snapshot may run after an outside action; its
                // expectation is the disk when the core emitted it.
                let planned = match self.emitted.remove(&point.op) {
                    Some(seen) => seen,
                    None => self.observe(),
                };
                self.check_expect_head_target(&planned.head, &point.head, "SnapshotForUndo");
                self.check_expect_index(&planned.index, &point.index, "SnapshotForUndo");
                if self
                    .peek_window()
                    .is_some_and(|window| window.before_snapshot)
                {
                    self.fire_window();
                }
                let obs = self.observe();
                let taken = {
                    let _probe = self.trace.enter_shell();
                    self.undo.snapshot(&point)
                };
                let mut enc = Enc::new(3, &mut self.recorder.interner);
                enc.head(&planned.head).index(&planned.index);
                enc.refs(
                    point
                        .refs
                        .iter()
                        .map(|value| {
                            (
                                value.name.0.as_str(),
                                value.oid.as_ref().map(|o| o.as_hex()),
                            )
                        })
                        .collect::<Vec<_>>(),
                );
                enc.obs(&obs);
                match &taken {
                    Snapshotted::Taken(_) => {
                        enc.n(1);
                    }
                    Snapshotted::Failed(Event::OpFinished(_, OpOutcome::Failed(failure)))
                        if failure.class == invoke_core::ErrorClass::PreconditionChanged =>
                    {
                        enc.n(0);
                    }
                    Snapshotted::Failed(other) => {
                        panic!("abstraction: the undo snapshot failed as {other:?}")
                    }
                }
                let ns = enc.ns;
                self.recorder.push(ns, "SNAP snapshot_prechecks");
                self.recorder.ops.insert(
                    point.op.0,
                    OpSeen {
                        before: planned,
                        after: None,
                    },
                );
                match taken {
                    Snapshotted::Taken(event) => self.shell_result(event),
                    Snapshotted::Failed(event) => {
                        // F6: the op's git run is still held; drop it there
                        // (a retry reuses the op id and emits its own run).
                        let held = self.schedule.as_mut().and_then(|schedule| {
                            let at = schedule.pending_commands.iter().position(
                                |c| matches!(c, Command::RunGit { op, .. } if *op == point.op),
                            )?;
                            schedule.pending_commands.remove(at)
                        });
                        if held.is_none() {
                            self.skip.insert(point.op);
                        }
                        self.deliver_finished(event);
                    }
                }
            }
            Command::RunGit { op, args, expect } => {
                if self.skip.remove(&op) {
                    return;
                }
                self.args_of.insert(op, args.clone());
                let planned = self.planned_for(op);
                if !(self.schedule.is_some() && self.replay_outside_moved) {
                    self.check_expect_head(&planned.head, &expect.head, "RunGit");
                    self.check_expect_index(&planned.index, &expect.index, "RunGit");
                }
                self.before_shell(op, planned, None, |app, obs, planned| {
                    app.precheck_r01(&args, &expect.head, planned, obs)
                });
                let (sender, events) = mpsc::channel();
                {
                    let _probe = self.trace.enter_shell();
                    self.runner.run(op, args, expect, sender);
                }
                // F6: a cancel the core decided while this write waited in
                // the scheduler reaches the shell right after it starts.
                self.run_scheduled_cancels();
                if std::mem::take(&mut self.cancel_soon) {
                    self.deliver(Event::OpCancelRequested(op));
                    self.run_scheduled_cancels();
                }
                let mut wait_cancel = self.cancel_after_file.take();
                let deadline = std::time::Instant::now() + Duration::from_secs(60);
                loop {
                    if let Some(marker) = &wait_cancel
                        && marker.exists()
                    {
                        wait_cancel = None;
                        self.deliver(Event::OpCancelRequested(op));
                        self.run_scheduled_cancels();
                    }
                    let slice = if wait_cancel.is_some() {
                        Duration::from_millis(10)
                    } else {
                        deadline.saturating_duration_since(std::time::Instant::now())
                    };
                    match events.recv_timeout(slice) {
                        Ok(event) => {
                            if matches!(event, Event::OpFinished(..)) {
                                self.deliver_finished(event);
                                break;
                            }
                            if let Some(schedule) = &mut self.schedule
                                && matches!(event, Event::OpProgress(..))
                            {
                                schedule.dropped_progress += 1;
                                continue;
                            }
                            self.shell_result(event);
                        }
                        Err(mpsc::RecvTimeoutError::Timeout)
                            if std::time::Instant::now() < deadline => {}
                        Err(_) => panic!("git operation never finished"),
                    }
                }
            }
            Command::ApplyPatchToIndex { op, patch, expect } => {
                if self.skip.remove(&op) {
                    return;
                }
                let planned = self.planned_for(op);
                self.check_expect_head(&planned.head, &expect.head, "ApplyPatchToIndex");
                self.check_expect_index(&planned.index, &expect.index, "ApplyPatchToIndex");
                self.before_shell(op, planned, None, |app, obs, planned| {
                    app.precheck_patch(5, planned, obs, None)
                });
                let done = {
                    let _probe = self.trace.enter_shell();
                    self.staging.apply(op, &patch, &expect)
                };
                self.deliver_finished(done);
            }
            Command::ApplyPatchToWorktree {
                op,
                patch,
                path,
                expect_index,
                expect_file,
            } => {
                if self.skip.remove(&op) {
                    return;
                }
                let planned = self.planned_for(op);
                self.check_expect_index(&planned.index, &expect_index, "ApplyPatchToWorktree");
                let file = path.0.clone();
                self.before_shell(op, planned, Some(file.clone()), |app, obs, planned| {
                    let found = record::observe_file(&app.repo, &file);
                    let expect = app.expected_file(
                        expect_file.as_ref().map(|oid| oid.as_hex()),
                        None,
                        &found,
                    );
                    app.precheck_patch(6, planned, obs, Some((expect, found)))
                });
                let done = {
                    let _probe = self.trace.enter_shell();
                    self.discard
                        .apply(op, &patch, &path, &expect_index, expect_file.as_ref())
                };
                self.deliver_finished(done);
            }
            Command::ReplayUndo(replay) => {
                let planned = self.observe();
                self.check_expect_head(&planned.head, &replay.expect.head, "ReplayUndo");
                self.check_expect_index(&planned.index, &replay.expect.index, "ReplayUndo");
                self.record_undo_plan(Some(&replay), None, &planned);
                let discard_file = replay.discard.as_ref().map(|d| d.path.0.clone());
                self.before_shell(replay.op, planned, discard_file, |app, obs, planned| {
                    app.precheck_replay(&replay, planned, obs)
                });
                let done = {
                    let _probe = self.trace.enter_shell();
                    self.undo.replay(&replay)
                };
                self.deliver_finished(done);
            }
            Command::PruneUndo(ops) => self.undo.prune(&ops),
            Command::CancelOp(op) => {
                self.cancel_sent.insert(op);
                {
                    let _probe = self.trace.enter_shell();
                    self.runner.cancel(op);
                }
                self.trace.drain_shell(&self.repo);
            }
            // As the app does: remove the lock, then report the removal over
            // whatever it found (P15a).
            Command::RemoveStaleLock => {
                {
                    let _probe = self.trace.enter_shell();
                    let _ = shell::remove_index_lock(&self.repo.paths);
                }
                self.shell_result(Event::StaleLockRemoved);
            }
            other => panic!("the harness does not drive {other:?}"),
        }
    }

    // ---- the window --------------------------------------------------------

    fn peek_window(&self) -> Option<Window> {
        self.window.or_else(|| self.windows.front().copied())
    }

    fn take_window(&mut self) -> Option<Window> {
        self.window.take().or_else(|| self.windows.pop_front())
    }

    fn fire_window(&mut self) {
        if let Some(window) = self.take_window() {
            disturb(&self.repo, window.outside);
            self.window_ran = Some(window.outside);
            let kind = match window.outside {
                Outside::HoldLock => OutsideKind::LockAcquireForeign,
                Outside::OutsideCommit => OutsideKind::OutsideCommit,
                Outside::RestageSameSize | Outside::Refresh | Outside::IntentToAdd => {
                    OutsideKind::OutsideRefresh
                }
            };
            self.trace.record_outside(&self.repo, kind);
        }
    }

    /// `HoldLock` ends once the shell's result is out, before the core
    /// gets it (so the core's prune of the point does not meet the lock);
    /// the watcher reports it after.
    fn drop_window_lock(&mut self) -> bool {
        let lock = self.repo.paths.git_dir.join("index.lock");
        if self.window_ran == Some(Outside::HoldLock) && lock.exists() {
            self.trace.drain_shell(&self.repo);
            fs::remove_file(&lock).expect("release index.lock");
            self.trace
                .record_outside(&self.repo, OutsideKind::LockReleaseForeign);
            return true;
        }
        false
    }

    /// F6: a cancel delivered on the main thread while a `RunGit` waits
    /// (the sentinel rendezvous) is sent to the shell at once, as the app
    /// does: the scheduler holds commands only between replay steps.
    fn run_scheduled_cancels(&mut self) {
        let Some(schedule) = &mut self.schedule else {
            return;
        };
        let (cancels, rest): (VecDeque<Command>, VecDeque<Command>) = schedule
            .pending_commands
            .drain(..)
            .partition(|command| matches!(command, Command::CancelOp(_)));
        schedule.pending_commands = rest;
        for command in cancels {
            self.exec(command);
        }
    }

    /// Delivers a write's last event with the held lock released first.
    fn deliver_finished(&mut self, event: Event) {
        if self.schedule.is_some() {
            self.shell_result(event);
            return;
        }
        let released = self.drop_window_lock();
        self.deliver(event);
        if released {
            self.disk_changed(&[Area::Index]);
        }
    }

    /// Fires the window and takes the observations the run is judged by.
    fn before_shell(
        &mut self,
        op: OpId,
        planned: RawObs,
        file: Option<String>,
        precheck: impl FnOnce(&mut Self, &RawObs, &RawObs) -> Precheck,
    ) {
        if self
            .peek_window()
            .is_some_and(|window| !window.before_snapshot)
        {
            self.fire_window();
        }
        if let Some(disturb) = self.before_next_shell.take() {
            disturb(&self.repo);
            self.trace
                .record_outside(&self.repo, OutsideKind::OutsideRebaseOther);
        }
        let shell = self.observe();
        let entries = record::index_entries(&self.repo);
        let unmerged = record::unmerged_entries(&self.repo);
        let file = file.map(|path| {
            let found = record::observe_file(&self.repo, &path);
            (path, found)
        });
        let precheck = precheck(self, &shell, &planned);
        self.runs.insert(
            op,
            Run {
                shell,
                entries,
                unmerged,
                file,
                precheck: Some(precheck),
                disturbed: false,
            },
        );
    }

    /// F6: marks every run in flight as disturbed: an outside action changed
    /// the disk after its shell started (see `Run::disturbed`).
    pub fn mark_runs_disturbed(&mut self) {
        for run in self.runs.values_mut() {
            run.disturbed = true;
        }
    }

    // ---- test 4: the command's expectation is the observed repo ------------

    fn check_expect_head(&self, found: &RawHead, expect: &Head, at: &str) {
        let same = match (found, expect) {
            (RawHead::Branch { name, oid }, Head::Branch { name: n, oid: o }) => {
                *name == n.0 && *oid == o.to_string()
            }
            (RawHead::Detached(oid), Head::Detached(o)) => *oid == o.to_string(),
            (RawHead::Unborn(name), Head::Unborn(n)) => *name == n.0,
            (RawHead::Branch { .. } | RawHead::Detached(_) | RawHead::Unborn(_), _) => false,
        };
        if !same {
            panic!(
                "abstraction: observed_expect_matches_command_expect: {at} expects HEAD {expect:?}, the repo has {found:?}"
            );
        }
    }

    fn check_expect_head_target(
        &self,
        found: &RawHead,
        expect: &invoke_core::HeadTarget,
        at: &str,
    ) {
        if found.target() != record::app_target(expect) {
            panic!(
                "abstraction: observed_expect_matches_command_expect: {at} expects HEAD on {expect:?}, the repo has {found:?}"
            );
        }
    }

    fn check_expect_index(&self, found: &RawIndex, expect: &invoke_core::IndexId, at: &str) {
        let id = match found {
            RawIndex::Absent => invoke_core::IndexId::Absent,
            RawIndex::File(bytes) => record::app_index_id(&self.scratch, bytes),
        };
        if id != *expect {
            panic!(
                "abstraction: observed_expect_matches_command_expect: {at} expects index {expect:?}, the observed index file has {id:?}"
            );
        }
    }

    // ---- precheck cases ----------------------------------------------------

    /// The expected file of a discard as WIRE `File`: the found bytes when
    /// they hash to the expected blob (and the mode matches), the blob's
    /// own bytes otherwise.
    fn expected_file(&self, blob: Option<&str>, mode: Option<u8>, found: &RawFile) -> RawFile {
        let Some(blob) = blob else {
            return RawFile::Absent;
        };
        if let RawFile::File {
            bytes,
            mode: found_mode,
        } = found
            && self.blob_of(bytes) == blob
            && mode.is_none_or(|mode| mode == *found_mode)
        {
            return found.clone();
        }
        let content = self.repo.git(&["cat-file", "blob", blob]);
        RawFile::File {
            bytes: if content.ok {
                content.stdout
            } else {
                // Unknown object: bytes no worktree file can have.
                format!("\0blob {blob} not in the object store").into_bytes()
            },
            mode: mode.unwrap_or(0),
        }
    }

    fn blob_of(&self, bytes: &[u8]) -> String {
        self.repo
            .git_stdin(&["hash-object", "--no-filters", "--stdin"], bytes)
            .text()
    }

    fn precheck_r01(
        &mut self,
        args: &GitArgs,
        expect_head: &Head,
        planned: &RawObs,
        obs: &RawObs,
    ) -> Precheck {
        let class = record::precheck_class(args) as u64;
        let discard = match args {
            GitArgs::DiscardPath { path, file } => {
                let found = record::observe_file(&self.repo, &path.0);
                let expect = self.expected_file(
                    file.as_ref().map(|version| version.blob.as_hex()),
                    file.as_ref().map(|version| match version.mode {
                        invoke_core::WorktreeMode::Regular => 0,
                        invoke_core::WorktreeMode::Executable => 1,
                        invoke_core::WorktreeMode::Symlink => 2,
                    }),
                    &found,
                );
                Some((expect, found))
            }
            _ => None,
        };
        let mut enc = Enc::new(2, &mut self.recorder.interner);
        enc.n(class);
        app_head(&mut enc, expect_head);
        enc.index(&planned.index);
        let expected = args.expected_refs();
        enc.refs(
            expected
                .iter()
                .map(|value| {
                    (
                        value.name.0.as_str(),
                        value.oid.as_ref().map(|o| o.as_hex()),
                    )
                })
                .collect::<Vec<_>>(),
        );
        match args.stash_target() {
            None => {
                enc.n(0);
            }
            Some((index, oid)) => {
                enc.n(1).n(index as u64).oid(oid.as_hex());
            }
        }
        match &discard {
            None => {
                enc.n(0);
            }
            Some((expect, found)) => {
                enc.n(1).file(expect).file(found);
            }
        }
        record::rebase_field(&mut enc, args);
        enc.obs(obs);
        Precheck {
            kind: "R01 execute_prechecks",
            ns: enc.ns,
            flags_refusal: false,
        }
    }

    /// `ApplyPatchToIndex` (class 5) and `ApplyPatchToWorktree` (class 6)
    /// in the R01 layout: no ref, stash or rebase input; the expected
    /// `HEAD` is the one planned on (class 6 compares only the index).
    fn precheck_patch(
        &mut self,
        class: u64,
        planned: &RawObs,
        obs: &RawObs,
        discard: Option<(RawFile, RawFile)>,
    ) -> Precheck {
        let mut enc = Enc::new(2, &mut self.recorder.interner);
        enc.n(class)
            .head(&planned.head)
            .index(&planned.index)
            .n(0)
            .n(0);
        match &discard {
            None => {
                enc.n(0);
            }
            Some((expect, found)) => {
                enc.n(1).file(expect).file(found);
            }
        }
        enc.n(0).obs(obs);
        Precheck {
            kind: "R01 execute_prechecks",
            ns: enc.ns,
            flags_refusal: false,
        }
    }

    fn precheck_replay(
        &mut self,
        replay: &invoke_core::UndoReplay,
        planned: &RawObs,
        obs: &RawObs,
    ) -> Precheck {
        let discard = replay.discard.as_ref().map(|restore| {
            let after = record::observe_saved_file(
                &self.repo,
                &shell::undo::discard_after_ref(restore.discarded),
                &restore.path.0,
            );
            let found = record::observe_file(&self.repo, &restore.path.0);
            (after, found)
        });
        let flags = record::index_only_flags(&self.repo);
        let mut enc = Enc::new(5, &mut self.recorder.interner);
        record::restore_refs(&mut enc, replay);
        record::head_restore(&mut enc, replay.head.as_ref());
        enc.n(record::effect(replay.index_effect));
        app_head(&mut enc, &replay.expect.head);
        enc.index(&planned.index);
        match &replay.stash {
            None => {
                enc.n(0);
            }
            Some(restore) => {
                enc.n(1)
                    .moid(restore.expect_top.as_ref().map(|oid| oid.as_hex()));
            }
        }
        match &discard {
            None => {
                enc.n(0);
            }
            Some((after, found)) => {
                enc.n(1).file(after).file(found);
            }
        }
        enc.bool(flags).obs(obs);
        Precheck {
            kind: "R03b undo_replay",
            ns: enc.ns,
            flags_refusal: replay.index_effect == invoke_core::IndexEffect::RewritesTree
                && replay.head.is_none(),
        }
    }

    // ---- core decisions ----------------------------------------------------

    /// R03a: the undo plan, `replay` when it was planned, `refused` when not.
    fn record_undo_plan(
        &mut self,
        replay: Option<&invoke_core::UndoReplay>,
        refused: Option<(&Refusal, Option<invoke_core::UndoEntry>)>,
        obs: &RawObs,
    ) {
        let entry = match (replay, &refused) {
            (Some(_), _) => match &self.state.undo.pending {
                UndoPending::Replaying { entry } => Some(entry.clone()),
                UndoPending::Idle
                | UndoPending::Recording { .. }
                | UndoPending::Taken { .. }
                | UndoPending::Settling { .. }
                | UndoPending::Rewinding { .. } => {
                    panic!("abstraction: an undo replay without its entry")
                }
            },
            (None, Some((_, entry))) => entry.clone(),
            (None, None) => None,
        };
        let seen = entry.as_ref().map(|entry| {
            self.recorder
                .ops
                .get(&entry.point.op.0)
                .cloned()
                .unwrap_or_else(|| {
                    panic!(
                        "abstraction: undo entry {:?} was never observed",
                        entry.point.op
                    )
                })
        });
        let mut enc = Enc::new(4, &mut self.recorder.interner);
        match (&entry, &seen) {
            (Some(entry), Some(seen)) => {
                enc.n(1);
                record::uentry(&mut enc, entry, seen);
            }
            _ => {
                enc.n(0);
            }
        }
        enc.obs(obs);
        match (replay, refused) {
            (Some(replay), _) => {
                enc.n(1);
                record::restore_refs(&mut enc, replay);
                record::head_restore(&mut enc, replay.head.as_ref());
                enc.n(record::effect(replay.index_effect));
                match &replay.stash {
                    None => {
                        enc.n(0);
                    }
                    Some(restore) => {
                        enc.n(1)
                            .moid(restore.expect_top.as_ref().map(|oid| oid.as_hex()));
                    }
                }
                enc.bool(replay.discard.is_some());
            }
            (None, Some((reason, _))) => {
                enc.n(0);
                record::undo_reason(&mut enc, reason);
            }
            (None, None) => unreachable!("an undo plan is a replay or a refusal"),
        }
        let ns = enc.ns;
        self.recorder.push(ns, "R03a undo_plan");
    }

    fn after_step(
        &mut self,
        event: &Event,
        old: &RepoState,
        before: &Before,
        commands: &[Command],
    ) {
        let notice_changed = self.state.notice != old.notice;
        let refused = |action: Action| match &self.state.notice {
            Some(Notice::Refused { action: a, reason }) if notice_changed && *a == action => {
                Some(reason.clone())
            }
            _ => None,
        };
        // R03a refused.
        if let Some(reason) = refused(Action::Undo) {
            let obs = self.observe();
            self.record_undo_plan(None, Some((&reason, before.top.clone())), &obs);
        }
        // A new undo entry (test 5, R03c) and the next entry after an undo.
        self.watch_undo_stack(old);
        // R04: what the operation's undo point becomes.
        if let Event::OpFinished(op, outcome) = event {
            self.record_finish(*op, outcome, old, commands);
        }
        // R10.
        if let Event::OpCancelRequested(op) = event {
            self.record_cancel(*op, old, commands);
        }
        // R05a.
        self.record_controls(event, old, before, commands);
        // R06.
        self.record_push(event, old, before, commands);
    }

    fn watch_undo_stack(&mut self, old: &RepoState) {
        // A new entry is one whose result the recorder has not seen yet
        // (`settle_undo`, or a rebase's single entry when it settles).
        let new_top = self
            .state
            .undo
            .entries
            .back()
            .filter(|_| self.state.undo.entries.back() != old.undo.entries.back())
            .filter(|entry| {
                self.recorder
                    .ops
                    .get(&entry.point.op.0)
                    .is_none_or(|seen| seen.after.is_none())
            })
            .cloned();
        if let Some(entry) = new_top {
            let after = self.observe();
            let seen = self
                .recorder
                .ops
                .get_mut(&entry.point.op.0)
                .unwrap_or_else(|| {
                    panic!(
                        "abstraction: entry {:?} recorded without a snapshot",
                        entry.point.op
                    )
                });
            seen.after = Some(after);
            let seen = seen.clone();
            self.check_entry(&entry, &seen);
            self.record_codec(&entry, &seen);
        }
        // Which index the next entry expects after an undo, judged from what
        // was observed around the operations and not from the app's answer;
        // `check_entry` compares the two. A change made outside the app
        // between them must keep refusing the next undo.
        if let UndoPending::Rewinding { undone } = &old.undo.pending
            && !matches!(self.state.undo.pending, UndoPending::Rewinding { .. })
            && let Some(top) = self.state.undo.entries.back().cloned()
        {
            use invoke_core::IndexEffect;
            let now = self.observe().index;
            let undone_seen = self.recorder.ops.get(&undone.point.op.0).cloned();
            if let Some(undone_seen) = undone_seen
                && let Some(undone_after) = undone_seen.after
                && let Some(seen) = self.recorder.ops.get_mut(&top.point.op.0)
                && let Some(after) = &mut seen.after
            {
                let left = after.index.clone();
                // Compared by id, as the app and the reference do.
                let started = app_id(&self.scratch, &undone_seen.before.index);
                if started == app_id(&self.scratch, &left) {
                    match undone.point.index_effect {
                        IndexEffect::Rewrites | IndexEffect::RestoreBytes => {}
                        IndexEffect::Untouched => after.index = undone_after.index.clone(),
                        IndexEffect::RewritesTree => after.index = now.clone(),
                    }
                }
                let seen = seen.clone();
                self.check_entry(&top, &seen);
                // R03d: Bend judges the same decision. The app's answer goes
                // in as the observed index file its id names.
                let around = [&undone_seen.before.index, &left, &undone_after.index, &now];
                let app = around
                    .into_iter()
                    .find(|index| app_id(&self.scratch, index) == top.after_index)
                    .unwrap_or_else(|| {
                        panic!(
                            "abstraction: the next undo point expects {:?}, which was never observed",
                            top.after_index
                        )
                    });
                let mut enc = Enc::new(13, &mut self.recorder.interner);
                enc.n(record::effect(undone.point.index_effect));
                for index in around {
                    enc.index(index);
                }
                enc.index(app);
                let ns = enc.ns;
                self.recorder.push(ns, "R03d next_after_index");
            }
        }
        // `settle_rebase` (`step.rs:680-689`) also re-anchors `top.after_index`
        // when an aborted rebase had started on top of a current undo point.
        let rebase_reanchored =
            matches!(old.rebase, invoke_core::rebase::RebaseState::Reading { .. })
                && matches!(self.state.rebase, invoke_core::rebase::RebaseState::Aborted)
                && old
                    .undo
                    .entries
                    .back()
                    .zip(self.state.undo.entries.back())
                    .is_some_and(|(prev, top)| {
                        prev.point.op == top.point.op && prev.after_index != top.after_index
                    });
        if rebase_reanchored && let Some(top) = self.state.undo.entries.back().cloned() {
            let after = self.observe();
            if let Some(seen) = self.recorder.ops.get_mut(&top.point.op.0)
                && let Some(seen_after) = &mut seen.after
            {
                seen_after.index = after.index;
                let seen = seen.clone();
                self.check_entry(&top, &seen);
            }
        }
    }

    /// Test 5 (`recorded_entry_matches_observation`): the entry the core
    /// recorded is what the harness observed around the operation.
    fn check_entry(&self, entry: &invoke_core::UndoEntry, seen: &OpSeen) {
        let after = seen.after.as_ref().expect("observed after");
        let fail = |what: String| -> ! {
            panic!(
                "abstraction: recorded_entry_matches_observation: op {}: {what}",
                entry.point.op.0
            )
        };
        if record::app_target(&entry.point.head) != seen.before.head.target() {
            fail(format!(
                "point.head {:?}, observed {:?}",
                entry.point.head, seen.before.head
            ));
        }
        if record::app_target(&entry.after_head) != after.head.target() {
            fail(format!(
                "after_head {:?}, observed {:?}",
                entry.after_head, after.head
            ));
        }
        for value in &entry.point.refs {
            let found = seen.before.value(&value.name.0);
            if found != value.oid.as_ref().map(|oid| oid.to_string()) {
                fail(format!(
                    "before {}: {:?}, observed {found:?}",
                    value.name.0, value.oid
                ));
            }
        }
        for value in &entry.after_refs {
            let found = after.value(&value.name.0);
            if found != value.oid.as_ref().map(|oid| oid.to_string()) {
                fail(format!(
                    "after {}: {:?}, observed {found:?}",
                    value.name.0, value.oid
                ));
            }
        }
        let id = app_id(&self.scratch, &after.index);
        if id != entry.after_index {
            fail(format!(
                "after_index {:?}, observed index file has {id:?}",
                entry.after_index
            ));
        }
    }

    /// R03c: the stored form of every new entry is read back, and so is a
    /// broken copy of it (one after-ref short) when it records refs.
    fn record_codec(&mut self, entry: &invoke_core::UndoEntry, seen: &OpSeen) {
        let mut variants = vec![entry.clone()];
        if !entry.after_refs.is_empty() {
            let mut broken = entry.clone();
            broken.after_refs.pop();
            variants.push(broken);
        }
        for variant in variants {
            let ok =
                invoke_core::undo_codec::decode(&invoke_core::undo_codec::encode(&variant)).is_ok();
            let mut enc = Enc::new(6, &mut self.recorder.interner);
            record::uentry(&mut enc, &variant, seen);
            enc.bool(ok);
            let ns = enc.ns;
            self.recorder.push(ns, "R03c entry_ok");
        }
    }

    fn record_finish(
        &mut self,
        op: OpId,
        outcome: &OpOutcome,
        old: &RepoState,
        commands: &[Command],
    ) {
        let run = self.runs.remove(&op);
        let disturbed = run.as_ref().is_some_and(|run| run.disturbed);
        let now = self.observe();
        let landed = run.as_ref().is_some_and(|run| {
            let entries = record::index_entries(&self.repo);
            run.shell.head != now.head
                || run.shell.refs != now.refs
                || run.shell.stash != now.stash
                || run.entries != entries
                || run
                    .file
                    .as_ref()
                    .is_some_and(|(path, found)| record::observe_file(&self.repo, path) != *found)
        });
        let now_unmerged = record::unmerged_entries(&self.repo);
        let conflicted = run.as_ref().is_some_and(|run| {
            (matches!(now.phase, record::RawPhase::Paused { .. }) && now.phase != run.shell.phase)
                || (!now_unmerged.is_empty() && now_unmerged != run.unmerged)
        });
        if disturbed {
            if run.as_ref().is_some_and(|run| run.precheck.is_some()) {
                self.disturbed_cases += 1;
            }
        } else if let Some(mut run) = run
            && let Some(precheck) = run.precheck.take()
        {
            // Disk unchanged: what the shell saw before it ran is still there.
            let mut moved = now.clone();
            moved.lock = run.shell.lock;
            let disk_changed = moved != run.shell;
            let class = app_class(outcome, disk_changed, precheck.flags_refusal);
            let mut ns = precheck.ns;
            ns.push(class);
            self.recorder.push(ns, precheck.kind);
        }
        // `finish_undo` runs only for the running op, and not while a rebase
        // runs (`finish_rebase` instead; crates/core/src/step.rs OpFinished).
        if matches!(old.rebase, invoke_core::rebase::RebaseState::Running { .. })
            || old
                .ops
                .running
                .as_ref()
                .is_none_or(|running| running.id != op)
        {
            return;
        }
        let pending = match &old.undo.pending {
            UndoPending::Recording { .. } => 0,
            UndoPending::Taken { .. } => 1,
            UndoPending::Replaying { .. } => 2,
            UndoPending::Idle | UndoPending::Settling { .. } | UndoPending::Rewinding { .. } => 3,
        };
        let pruned = commands.iter().any(|command| match command {
            Command::PruneUndo(ops) => ops.contains(&op),
            _ => false,
        });
        // Settle | Prune | Rewind | Restore | Keep, from what the step left.
        let settled = matches!(self.state.undo.pending, UndoPending::Settling { .. });
        let rewound = matches!(self.state.undo.pending, UndoPending::Rewinding { .. });
        let restored = matches!(old.undo.pending, UndoPending::Replaying { .. })
            && matches!(self.state.undo.pending, UndoPending::Idle)
            && self.state.undo.entries.len() == old.undo.entries.len() + 1;
        let app = if settled {
            0
        } else if pending <= 1 && pruned {
            1
        } else if rewound {
            2
        } else if restored {
            3
        } else {
            4
        };
        if disturbed {
            // `landed`/`conflicted` would credit the outside action to the op.
            self.disturbed_cases += 1;
            return;
        }
        let mut enc = Enc::new(7, &mut self.recorder.interner);
        enc.bool(self.cancel_sent.contains(&op))
            .bool(landed)
            .bool(conflicted)
            .n(record::report(outcome))
            .n(pending)
            .n(app);
        let ns = enc.ns;
        self.recorder.push(ns, "R04 finish_undo");
    }

    fn record_cancel(&mut self, op: OpId, old: &RepoState, commands: &[Command]) {
        let running = old.ops.running.as_ref().filter(|running| running.id == op);
        let queued = old.ops.queued.iter().find(|queued| queued.id == op);
        let request = match (running, queued) {
            (Some(running), _) => &running.request,
            (None, Some(queued)) => &queued.request,
            (None, None) => return,
        };
        let phase = match running.map(|running| &running.phase) {
            None => 0,
            Some(OpPhase::Running { .. }) => 1,
            Some(OpPhase::AwaitingAuth(_)) => 2,
            Some(OpPhase::Cancelling) => 3,
        };
        let args = running.and_then(|_| self.args_of.get(&op));
        let sent = commands
            .iter()
            .any(|command| matches!(command, Command::CancelOp(id) if *id == op));
        let dropped = queued.is_some() && !self.state.ops.queued.iter().any(|q| q.id == op);
        let app = if sent {
            0
        } else if dropped {
            2
        } else {
            1
        };
        let mut enc = Enc::new(12, &mut self.recorder.interner);
        enc.n(record::request_kind(request));
        match args {
            None => enc.n(0),
            Some(args) => enc.n(1).n(record::args_kind(args)),
        };
        enc.n(phase).bool(queued.is_some()).bool(request.may_kill());
        match args {
            None => enc.n(0),
            Some(args) => enc.n(1).bool(args.may_kill()),
        };
        enc.n(app);
        let ns = enc.ns;
        self.recorder.push(ns, "R10 cancel");
    }

    fn record_controls(
        &mut self,
        event: &Event,
        old: &RepoState,
        before: &Before,
        commands: &[Command],
    ) {
        let ran = |op: OpId| {
            commands.iter().any(|command| {
                matches!(command, Command::RunGit { op: id, args, .. } if *id == op && matches!(
                    args,
                    GitArgs::Continue { .. } | GitArgs::Skip { .. } | GitArgs::Abort { .. } | GitArgs::GuardedRebase { .. }
                ))
            })
        };
        let notice_changed = self.state.notice != old.notice;
        let conflict_refusal = match &self.state.notice {
            Some(Notice::Refused {
                action: Action::Continue | Action::Skip | Action::Abort,
                reason: Refusal::Conflict(reason),
            }) if notice_changed => Some(*reason),
            _ => None,
        };
        let mut decided: Vec<(
            u64,
            invoke_core::Operation,
            Option<invoke_core::ConflictRefusal>,
        )> = Vec::new();
        // Requests that waited in the queue and left it now.
        for (id, control, operation) in &before.queued_controls {
            if self.state.ops.queued.iter().any(|queued| queued.id == *id) {
                continue;
            }
            if ran(*id) {
                decided.push((*control, operation.clone(), None));
            } else if let Some(reason) = conflict_refusal {
                decided.push((*control, operation.clone(), Some(reason)));
            }
        }
        // A request made by this event.
        let control = match event {
            Event::ContinueRequested => Some(0),
            Event::SkipRequested => Some(1),
            Event::AbortRequested => Some(2),
            _ => None,
        };
        if let (Some(control), Some(operation)) = (control, &before.seen_op) {
            let id = old.ops.next;
            if ran(id) {
                decided.push((control, operation.clone(), None));
            } else if let Some(reason) = conflict_refusal
                && !self.state.ops.queued.iter().any(|queued| queued.id == id)
            {
                decided.push((control, operation.clone(), Some(reason)));
            }
        }
        if decided.is_empty() {
            return;
        }
        let obs = self.observe();
        for (control, operation, refusal) in decided {
            let mut enc = Enc::new(8, &mut self.recorder.interner);
            enc.n(control).op(&record::app_op(&operation)).obs(&obs);
            match refusal {
                None => {
                    enc.n(0);
                }
                Some(reason) => {
                    enc.n(1);
                    record::conflict_reason(&mut enc, &reason);
                }
            }
            let ns = enc.ns;
            self.recorder.push(ns, "R05a control");
        }
    }

    fn record_push(
        &mut self,
        event: &Event,
        old: &RepoState,
        before: &Before,
        commands: &[Command],
    ) {
        let notice_changed = self.state.notice != old.notice;
        let push_refusal = match &self.state.notice {
            Some(Notice::Refused {
                action: Action::Push,
                reason,
            }) if notice_changed => Some(reason.clone()),
            _ => None,
        };
        // R06a, at the event.
        if let Event::PushRequested {
            to,
            force_with_lease,
            ..
        } = event
        {
            let obs = before.obs.clone().expect("observed before a push request");
            let tracking = obs.refs.get(&to.tracking_ref().0).cloned();
            let read = matches!(old.snapshot, Snapshot::Read { .. });
            let app = match push_refusal.as_ref().map(record::push_request_reason) {
                Some(Some(code)) => Some(Err(code)),
                Some(None) | None => {
                    let pushed = self
                        .state
                        .ops
                        .running
                        .iter()
                        .map(|running| &running.request)
                        .chain(self.state.ops.queued.iter().map(|queued| &queued.request))
                        .find_map(|request| match request {
                            WriteRequest::Push { local, lease, .. } => Some((local, lease)),
                            _ => None,
                        });
                    pushed.map(|(local, lease)| {
                        self.push_local = Some(local.0.clone());
                        Ok(lease.as_ref().map(|lease| lease.expected.to_string()))
                    })
                }
            };
            if let RawHead::Branch { name, .. } | RawHead::Unborn(name) = &obs.head {
                self.push_local = Some(name.clone());
            }
            if let Some(app) = app {
                let snap_tracking = old.snapshot.disk().and_then(|disk| {
                    disk.refs
                        .refs
                        .get(&to.tracking_ref())
                        .map(std::string::ToString::to_string)
                });
                if self.schedule.is_some() && tracking != snap_tracking {
                    // F6: an outside fetch moved the tracking ref on disk
                    // before a `StateRead` landed; `R06a` assumes disk == snap.
                    self.disturbed_cases += 1;
                } else {
                    let mut enc = Enc::new(9, &mut self.recorder.interner);
                    enc.bool(read)
                        .head(&obs.head)
                        .moid(tracking.as_deref())
                        .bool(*force_with_lease);
                    match app {
                        Err(code) => enc.n(0).n(code),
                        Ok(lease) => enc.n(1).moid(lease.as_deref()),
                    };
                    let ns = enc.ns;
                    self.recorder.push(ns, "R06a request_push");
                }
            }
        }
        // R06b and R06c, at dispatch.
        let run = commands.iter().find_map(|command| match command {
            Command::RunGit {
                args: args @ GitArgs::Push { .. },
                ..
            } => Some(args.clone()),
            _ => None,
        });
        let dispatch_refusal = push_refusal.as_ref().and_then(record::push_dispatch_reason);
        if run.is_none() && dispatch_refusal.is_none() {
            return;
        }
        let obs = self.observe();
        let local = match &run {
            Some(GitArgs::Push { local, .. }) => local.0.clone(),
            _ => match &self.push_local {
                Some(local) => local.clone(),
                None => return,
            },
        };
        let mut enc = Enc::new(10, &mut self.recorder.interner);
        enc.branch(&local).head(&obs.head).phase(&obs.phase);
        match dispatch_refusal {
            Some(code) => enc.n(0).n(code),
            None => enc.n(1),
        };
        let ns = enc.ns;
        self.recorder.push(ns, "R06b dispatch_push");
        if let Some(
            args @ GitArgs::Push {
                local,
                to,
                lease,
                set_upstream,
            },
        ) = &run
        {
            let mut enc = Enc::new(11, &mut self.recorder.interner);
            enc.branch(&local.0).branch(&to.branch.0);
            match lease {
                None => {
                    enc.n(0);
                }
                Some(lease) => {
                    let name = enc.interner.ref_name(&lease.remote_ref.0);
                    enc.n(1).n(name).oid(lease.expected.as_hex());
                }
            }
            enc.bool(*set_upstream);
            let argv = shell::git::invocation(args).args;
            enc.n(argv.len() as u64);
            for arg in argv {
                enc.bytes(arg.to_string_lossy().as_bytes());
            }
            let ns = enc.ns;
            self.recorder.push(ns, "R06c push_argv");
        }
    }

    // ---- driving ---------------------------------------------------------

    /// What the watcher sends after something changed behind the app's back.
    pub fn disk_changed(&mut self, areas: &[Area]) {
        self.deliver(Event::DiskChanged(ChangeSet(
            areas.iter().copied().collect(),
        )));
    }

    pub fn everything_changed(&mut self) {
        self.deliver(Event::DiskChanged(ChangeSet(
            ALL_AREAS.into_iter().collect(),
        )));
    }

    /// Sends a request with a clean notice and reports how it ended.
    pub fn request(&mut self, event: Event) -> Outcome {
        self.deliver(Event::NoticeDismissed);
        self.deliver(event);
        self.outcome()
    }

    pub fn outcome(&self) -> Outcome {
        match &self.state.notice {
            Some(Notice::Refused { reason, .. }) => Outcome::Refused(reason.clone()),
            Some(Notice::OpEnded { outcome, .. }) => match outcome {
                OpOutcome::Succeeded => Outcome::Succeeded,
                OpOutcome::Failed(failure) => Outcome::Failed(failure.clone()),
                OpOutcome::Cancelled => Outcome::Cancelled,
            },
            Some(Notice::ReadFailed { failure, .. } | Notice::PushRejected { failure, .. }) => {
                Outcome::Failed(failure.clone())
            }
            None => Outcome::Nothing,
        }
    }

    /// Nothing running or waiting, and the newest read has landed.
    pub fn is_idle(&self) -> bool {
        self.state.ops.running.is_none()
            && self.state.ops.queued.is_empty()
            && self.state.fresh_disk().is_some()
    }
}

/// What a hook needs from before the step.
struct Before {
    top: Option<invoke_core::UndoEntry>,
    obs: Option<RawObs>,
    /// The paused operation in the app's snapshot (what the user sees).
    seen_op: Option<invoke_core::Operation>,
    queued_controls: Vec<(OpId, u64, invoke_core::Operation)>,
}

impl Before {
    fn of(app: &mut App, event: &Event) -> Self {
        let obs = matches!(event, Event::PushRequested { .. }).then(|| app.observe());
        let queued_controls = app
            .state
            .ops
            .queued
            .iter()
            .filter_map(|queued| match &queued.request {
                WriteRequest::Continue { operation } => Some((queued.id, 0, operation.clone())),
                WriteRequest::Skip { operation } => Some((queued.id, 1, operation.clone())),
                WriteRequest::Abort { operation } => Some((queued.id, 2, operation.clone())),
                _ => None,
            })
            .collect();
        Self {
            top: app.state.undo.entries.back().cloned(),
            obs,
            seen_op: app
                .state
                .snapshot
                .disk()
                .and_then(|disk| disk.phase.operation()),
            queued_controls,
        }
    }
}

/// The app's `Head` as WIRE `Head` (interned like an observed one).
fn app_head(enc: &mut Enc<'_>, head: &Head) {
    match head {
        Head::Branch { name, oid } => enc.n(0).branch(&name.0).oid(oid.as_hex()),
        Head::Detached(oid) => enc.n(1).oid(oid.as_hex()),
        Head::Unborn(name) => enc.n(2).branch(&name.0),
    };
}

/// The id the app gives an observed index file.
fn app_id(scratch: &Path, index: &RawIndex) -> invoke_core::IndexId {
    match index {
        RawIndex::Absent => invoke_core::IndexId::Absent,
        RawIndex::File(bytes) => record::app_index_id(scratch, bytes),
    }
}
