//! F6 `ReplayDriver`: plays one translated Quint trace on the real core and
//! shell (design §2), then judges it three ways (design §3): the plain-git
//! twin after every stable step, the Bend reference of the decisions taken,
//! and the code's projected trace against the model's `states[k]`.
//!
//! The command scheduler ([`crate::app::Schedule`]) holds what `core::step`
//! returns; each command runs only when the trace takes the matching shell
//! step, and each shell result reaches the core only when the trace takes
//! the matching core step. An outside process that acts in the middle of a
//! shell operation is injected by a `shell::probe::StepHook` right after the
//! probe step the model puts it after. Hooks never call `core::step` or touch
//! the [`App`], never block, and never act on `CancelFlagSet`. Model 3's
//! cancels are delivered on the main thread through a sentinel file a git
//! hook creates (`App::cancel_after_file`).
//!
//! An action the driver cannot realise on real git fails the replay with an
//! explicit "unsupported" error naming the action; nothing is skipped
//! silently.

use std::collections::BTreeMap;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use invoke_core::event::ALL_AREAS;
use invoke_core::{
    BranchName, ChangeSet, Command, Event, Expect, FileAction, FileRequest, IndexId, Oid,
    OpOutcome, Patch, PullMode, RebaseAction, RebasePlan, RemoteBranch, RepoPath, Selection,
    StageRequest, WriteRequest,
};
use shell::probe::{self, RunTag, ShellStep, StepHook};

use crate::app::App;
use crate::content;
use crate::gitdir::{RepoDir, Root};
use crate::itf::{self, Itf, ItfTrace};
use crate::replay::{self, Action, M1, M2, M3, M4, M5, Model, ReplayError, ReplayMode, TraceStep};
use crate::trace::{OutsideKind, OutsideMark, observe_for_trace};

/// What one replayed trace exercised.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Observable model steps compared with the code's projection.
    pub steps: usize,
    /// Twin comparisons made at stable steps.
    pub twin_checks: usize,
    /// Decision cases sent to the Bend reference (0 when Bend is skipped).
    pub decisions: usize,
    /// `OpProgress` events dropped by the scheduler (not modelled).
    pub dropped_progress: usize,
    /// F4 precheck/finish-undo cases left out because an outside action
    /// changed the disk mid-run (F4 encodes only undisturbed runs).
    pub disturbed_cases: usize,
    /// Set when the whole trace was skipped on this platform, with why.
    pub skipped: Option<String>,
}

/// Replays the ITF text of one trace of `model`. `name` labels errors.
pub fn replay_text(
    model: Model,
    name: &str,
    text: &str,
    mode: ReplayMode,
) -> Result<Report, String> {
    replay_text_with_editor(model, name, text, mode, None)
}

/// Replays the ITF text of one trace of `model`, passing an interactive rebase
/// sequence editor binary when needed (Model 4).
pub fn replay_text_with_editor(
    model: Model,
    name: &str,
    text: &str,
    mode: ReplayMode,
    editor: Option<&Path>,
) -> Result<Report, String> {
    let trace = itf::parse_trace(text).map_err(|e| format!("{name}: {e}"))?;
    replay_trace_with_editor(model, name, &trace, mode, editor)
}

/// Replays one parsed trace; every failure names the file, the step `k`,
/// the action, and what differed.
pub fn replay_trace(
    model: Model,
    name: &str,
    trace: &ItfTrace,
    mode: ReplayMode,
) -> Result<Report, String> {
    replay_trace_with_editor(model, name, trace, mode, None)
}

/// Replays one parsed trace with an optional rebase sequence editor binary.
pub fn replay_trace_with_editor(
    model: Model,
    name: &str,
    trace: &ItfTrace,
    mode: ReplayMode,
    editor: Option<&Path>,
) -> Result<Report, String> {
    let fail = |e: ReplayError| format!("{name} ({model}): {e}");
    let steps = replay::translate_trace(model, trace).map_err(fail)?;
    let observable = replay::observable_steps(model, trace, &steps, mode).map_err(fail)?;
    if model == Model::Cancel && !cfg!(unix) {
        let why = "Model 3 cancel replay needs POSIX signals and sh hooks (unix only); \
                   on the Windows verification checklist"
            .to_owned();
        println!("SKIPPED: {name}: {why}");
        return Ok(Report {
            skipped: Some(why),
            ..Report::default()
        });
    }
    let run = catch_unwind(AssertUnwindSafe(|| -> Result<Report, ReplayError> {
        let mut driver = Driver::new(model, trace, steps, editor)?;
        driver.run()?;
        let code = driver.code_lines()?;
        replay::compare(model, trace, &observable, &code)?;
        let decisions = driver.check_decisions()?;
        Ok(Report {
            steps: observable.len(),
            twin_checks: driver.twin_checks,
            decisions,
            dropped_progress: driver
                .app
                .schedule
                .as_ref()
                .map_or(0, |s| s.dropped_progress),
            disturbed_cases: driver.app.disturbed_cases,
            skipped: None,
        })
    }));
    match run {
        Ok(result) => result.map_err(fail),
        Err(payload) => Err(format!(
            "{name} ({model}): the replay panicked: {}",
            panic_text(payload)
        )),
    }
}

fn panic_text(payload: Box<dyn std::any::Any + Send>) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_else(|| "panic".into())
}

type State = BTreeMap<String, Itf>;

/// The bare `origin` of the app repo and of the twin, and a third clone of
/// each that plays "someone else pushes".
struct Remotes {
    app: PathBuf,
    twin: PathBuf,
    helper: RepoDir,
    helper_twin: RepoDir,
}

/// One outside mutation, resolved on the main thread (ids already turned
/// into oids and bytes) so a step hook can apply it on any thread.
#[derive(Clone, Debug)]
enum Mutation {
    /// Another git takes `index.lock`.
    TakeLock,
    /// It releases the lock after `change`.
    Release(Release),
    /// An editor saves `a.txt`.
    EditWorktree { text: String },
    /// A foreign process dies leaving its existing `index.lock` on disk.
    Crash,
    /// Model 4: outside index change (e.g. between RebaseCheck and SequencerRecheck).
    StageOther { path: &'static str, text: String },
}

#[derive(Clone, Debug)]
enum Release {
    None,
    /// Same entries, new stat data: the index bytes change.
    Rewrite {
        nth: u64,
    },
    /// A real change to one tracked file, staged.
    Stage {
        path: &'static str,
        text: String,
    },
    /// A commit of a new file.
    Commit {
        path: &'static str,
        text: String,
        message: String,
    },
    /// HEAD moves (to `head`, or to a new commit on the same tree when
    /// `None`), and with `index` the index changes too.
    Head {
        head: Option<String>,
        index: Option<(&'static str, String)>,
        message: String,
    },
    /// The index goes back to earlier bytes; HEAD moves as in `Head`.
    Back {
        bytes: Vec<u8>,
        twin_bytes: Vec<u8>,
        head: Option<String>,
        message: String,
    },
}

impl Mutation {
    fn kind(&self) -> OutsideKind {
        match self {
            Mutation::TakeLock => OutsideKind::LockAcquireForeign,
            Mutation::Release(_) => OutsideKind::LockReleaseForeign,
            Mutation::EditWorktree { .. } => OutsideKind::WorktreeEdit,
            Mutation::Crash => OutsideKind::OutsideCrash,
            Mutation::StageOther { .. } => OutsideKind::OutsideOther,
        }
    }

    /// Applies the mutation to `dir` (`twin`: the twin's copy).
    fn apply(&self, dir: &RepoDir, twin: bool) {
        let lock = dir.paths.git_dir.join("index.lock");
        match self {
            Mutation::TakeLock => fs::write(&lock, b"outside").expect("take index.lock"),
            Mutation::EditWorktree { text } => dir.write(content::FILES[0], text),
            Mutation::Crash => {
                assert!(lock.exists(), "outsideCrash expects index.lock on disk");
            }
            Mutation::StageOther { path, text } => {
                dir.write(path, text);
                assert!(dir.git(&["add", "--", path]).ok, "outside git add");
            }
            Mutation::Release(release) => {
                let _ = fs::remove_file(&lock);
                match release {
                    Release::None => {}
                    Release::Rewrite { nth } => {
                        let path = dir.full(content::FILES[0]);
                        let file = fs::File::options()
                            .write(true)
                            .open(&path)
                            .expect("open file to touch");
                        let later =
                            SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000 + nth);
                        file.set_modified(later).expect("touch file");
                        drop(file);
                        let _ = dir.git(&["update-index", "-q", "--refresh"]);
                    }
                    Release::Stage { path, text } => {
                        dir.write(path, text);
                        assert!(dir.git(&["add", "--", path]).ok, "outside git add");
                    }
                    Release::Commit {
                        path,
                        text,
                        message,
                    } => {
                        dir.write(path, text);
                        assert!(dir.git(&["add", "--", path]).ok, "outside git add");
                        assert!(
                            dir.git(&["commit", "-q", "-m", message]).ok,
                            "outside git commit"
                        );
                    }
                    Release::Head {
                        head,
                        index,
                        message,
                    } => {
                        move_head(dir, head.as_deref(), message);
                        if let Some((path, text)) = index {
                            dir.write(path, text);
                            assert!(dir.git(&["add", "--", path]).ok, "outside git add");
                        }
                    }
                    Release::Back {
                        bytes,
                        twin_bytes,
                        head,
                        message,
                    } => {
                        move_head(dir, head.as_deref(), message);
                        let body = if twin { twin_bytes } else { bytes };
                        fs::write(dir.paths.git_dir.join("index"), body).expect("restore index");
                    }
                }
            }
        }
    }
}

/// Points the current branch at `head`, or at a new commit of HEAD's tree.
fn move_head(dir: &RepoDir, head: Option<&str>, message: &str) {
    let target = match head {
        Some(oid) => oid.to_owned(),
        None => {
            let made = dir.git(&["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", message]);
            assert!(made.ok, "outside commit-tree");
            made.text()
        }
    };
    assert!(
        dir.git(&["update-ref", "HEAD", &target]).ok,
        "outside update-ref"
    );
}

/// Outside mutations to run right after the `n`-th labelled probe step.
type Plan = Vec<(usize, Mutation)>;

struct Driver<'t> {
    model: Model,
    trace: &'t ItfTrace,
    steps: Vec<TraceStep>,
    _root: Root,
    app: App,
    twin: RepoDir,
    remotes: Option<Remotes>,
    /// Steps up to here already ran inside an earlier shell segment.
    done_until: usize,
    /// Model head / commit id -> oid (Model 1 heads, Model 2 commits).
    oids: BTreeMap<i128, String>,
    /// Model 1 index version -> (app index bytes, twin index bytes).
    vers: BTreeMap<i128, (Vec<u8>, Vec<u8>)>,
    /// A counter for unique file contents (the same in app and twin).
    unique: u64,
    twin_checks: usize,
}

fn unsupported(k: usize, action: Action, why: &str) -> ReplayError {
    ReplayError::at(
        k,
        action.label(),
        &format!("unsupported by the replay driver: {why}"),
    )
}

impl<'t> Driver<'t> {
    fn new(
        model: Model,
        trace: &'t ItfTrace,
        steps: Vec<TraceStep>,
        editor: Option<&Path>,
    ) -> Result<Self, ReplayError> {
        let root = Root::new();
        let app_repo = RepoDir::init(&root.path, "app");
        for (path, text) in content::initial_files() {
            app_repo.write(path, &text);
        }
        assert!(app_repo.git(&["add", "-A"]).ok);
        assert!(app_repo.git(&["commit", "-q", "-m", "init"]).ok);
        let app_remote = root.path.join("app-origin.git");
        let twin_remote = root.path.join("twin-origin.git");
        let remote_text = app_remote.to_string_lossy().into_owned();
        assert!(
            app_repo
                .git(&["init", "-q", "--bare", "-b", "main", &remote_text])
                .ok
        );
        assert!(app_repo.git(&["remote", "add", "origin", &remote_text]).ok);
        assert!(app_repo.git(&["push", "-q", "-u", "origin", "main"]).ok);
        let twin = app_repo.duplicate(&root.path, "twin");
        let twin_text = twin_remote.to_string_lossy().into_owned();
        assert!(
            twin.git(&["clone", "-q", "--bare", &remote_text, &twin_text])
                .ok
        );
        assert!(twin.git(&["remote", "set-url", "origin", &twin_text]).ok);
        let helper = clone_helper(&root.path, &remote_text, "helper");
        let helper_twin = clone_helper(&root.path, &twin_text, "helper-twin");
        let remotes = Remotes {
            app: app_remote,
            twin: twin_remote,
            helper,
            helper_twin,
        };
        let mut pre = Prepared::default();
        prepare_init(model, trace, &app_repo, &twin, &remotes, &mut pre)?;

        let app = App::open_scheduled(app_repo, editor);
        let mut driver = Self {
            model,
            trace,
            steps,
            _root: root,
            app,
            twin,
            remotes: Some(remotes),
            done_until: 0,
            oids: BTreeMap::new(),
            vers: BTreeMap::new(),
            unique: 0,
            twin_checks: 0,
        };
        if pre.read_lands {
            driver.land_first_read()?;
        }
        // The trace starts here: a Model 3 slice begins at the core step that
        // starts its op, so that request is recorded too.
        driver.app.trace =
            crate::trace::TraceRecorder::in_memory(&driver.app.repo, &driver.app.state);
        for event in pre.events {
            driver.app.deliver(event);
        }
        driver.settle_setup()?;
        driver.learn_ids(0);
        driver.check_twin(0)?;
        Ok(driver)
    }

    /// Runs the `ReadState` `open` returned and delivers its result.
    fn land_first_read(&mut self) -> Result<(), ReplayError> {
        let command = self
            .take_command(|c| matches!(c, Command::ReadState { .. }))
            .ok_or_else(|| ReplayError::at(0, "init", "open() asked for no read"))?;
        self.app.run_command(command);
        let event = self
            .take_event(|e| matches!(e, Event::StateRead { .. } | Event::ReadFailed { .. }))
            .ok_or_else(|| ReplayError::at(0, "init", "the first read reported nothing"))?;
        self.app.deliver(event);
        Ok(())
    }

    /// Model 3: the op under test is started before the trace's first step
    /// (its undo snapshot taken and reported, as the app does).
    fn settle_setup(&mut self) -> Result<(), ReplayError> {
        if self.model != Model::Cancel {
            return Ok(());
        }
        if let Some(command) = self.take_command(|c| matches!(c, Command::SnapshotForUndo(_))) {
            self.app.run_command(command);
            let event = self
                .take_event(|e| {
                    matches!(e, Event::UndoSnapshotTaken { .. } | Event::OpFinished(..))
                })
                .ok_or_else(|| ReplayError::at(0, "init", "the undo snapshot reported nothing"))?;
            self.app.deliver(event);
        }
        Ok(())
    }

    fn state(&self, k: usize) -> &'t State {
        &self.trace.states[k]
    }

    fn picks(&self, k: usize) -> Option<&'t Itf> {
        self.state(k).get("mbt::nondetPicks")
    }

    /// A nondet pick of step `k` (`Some(v)` in ITF), if recorded.
    fn pick(&self, k: usize, name: &str) -> Option<&'t Itf> {
        let picked = self.picks(k)?.get(name)?;
        match picked.tag() {
            Some("Some") => picked.payload(),
            Some(_) => None,
            None => Some(picked),
        }
    }

    fn take_command(&mut self, pred: impl Fn(&Command) -> bool) -> Option<Command> {
        let schedule = self.app.schedule.as_mut()?;
        let at = schedule.pending_commands.iter().position(pred)?;
        schedule.pending_commands.remove(at)
    }

    fn take_event(&mut self, pred: impl Fn(&Event) -> bool) -> Option<Event> {
        let schedule = self.app.schedule.as_mut()?;
        let at = schedule.pending_events.iter().position(pred)?;
        schedule.pending_events.remove(at)
    }

    fn next_unique(&mut self) -> u64 {
        self.unique += 1;
        self.unique
    }

    // ---- the run -----------------------------------------------------------

    fn run(&mut self) -> Result<(), ReplayError> {
        for n in 1..self.steps.len() {
            let step = self.steps[n].clone();
            let Some(action) = step.action else { continue };
            if step.k <= self.done_until {
                continue;
            }
            if action.is_stutter() || action.is_internal_git() {
                continue;
            }
            match action {
                Action::M1(a) => self.m1(n, step.k, a)?,
                Action::M2(a) => self.m2(step.k, a)?,
                Action::M3(a) => self.m3(step.k, a)?,
                Action::M4(a) => self.m4(n, step.k, a)?,
                Action::M5(a) => self.m5(step.k, a)?,
            }
            self.learn_ids(step.k);
            if step.k >= self.done_until {
                self.check_twin(step.k)?;
            }
        }
        Ok(())
    }

    /// Remembers which real head / index / commit each model id stands for.
    fn learn_ids(&mut self, k: usize) {
        let state = self.state(k);
        match self.model {
            Model::RefreshVsUser => {
                if let Some(head) = state
                    .get("disk")
                    .and_then(|d| d.get("head"))
                    .and_then(Itf::as_int)
                {
                    let oid = self.app.repo.git(&["rev-parse", "-q", "--verify", "HEAD"]);
                    if oid.ok {
                        self.oids.entry(head).or_insert_with(|| oid.text());
                    }
                }
                if let Some(ver) = state
                    .get("disk")
                    .and_then(|d| d.path("idx.ver"))
                    .and_then(Itf::as_int)
                    && !self.app.repo.paths.git_dir.join("index.lock").exists()
                {
                    let app =
                        fs::read(self.app.repo.paths.git_dir.join("index")).unwrap_or_default();
                    let twin = fs::read(self.twin.paths.git_dir.join("index")).unwrap_or_default();
                    self.vers.entry(ver).or_insert((app, twin));
                }
            }
            Model::FetchVsLocal => {
                for (var, refname, remote) in [
                    ("local", "refs/heads/main", false),
                    ("tracking", "refs/remotes/origin/main", false),
                    ("remote", "refs/heads/main", true),
                ] {
                    let Some(id) = state.get(var).and_then(Itf::as_int) else {
                        continue;
                    };
                    if id < 0 || self.oids.contains_key(&id) {
                        continue;
                    }
                    let oid = if remote {
                        let dir = self.remotes.as_ref().map(|r| r.app.clone());
                        dir.and_then(|d| rev_parse_in(&self.app.repo, &d, refname))
                    } else {
                        let run = self.app.repo.git(&["rev-parse", "-q", "--verify", refname]);
                        run.ok.then(|| run.text())
                    };
                    if let Some(oid) = oid {
                        self.oids.insert(id, oid);
                    }
                }
            }
            _ => {}
        }
    }

    // ---- oracle 1: the twin ------------------------------------------------

    fn check_twin(&mut self, k: usize) -> Result<(), ReplayError> {
        // A shell result not yet applied to the twin: not a stable step.
        let unsettled = self.app.schedule.as_ref().is_some_and(|s| {
            s.pending_events
                .iter()
                .any(|e| matches!(e, Event::OpFinished(_, OpOutcome::Succeeded)))
        });
        if unsettled {
            return Ok(());
        }
        let action = self.steps.iter().find(|s| s.k == k).and_then(|s| s.action);
        let label = action.map_or("init", Action::label);
        let app = observe_twinable(
            &self.app.repo,
            self.remotes.as_ref().map(|r| r.app.as_path()),
        );
        let twin = observe_twinable(&self.twin, self.remotes.as_ref().map(|r| r.twin.as_path()));
        if app != twin {
            let diff = app.iter().zip(&twin).find(|(a, t)| a != t).map_or_else(
                || "different number of observations".to_owned(),
                |(a, t)| format!("app: {a}\ntwin: {t}"),
            );
            return Err(ReplayError::at(
                k,
                label,
                &format!("the repo differs from the plain-git twin:\n{diff}"),
            ));
        }
        self.twin_checks += 1;
        Ok(())
    }

    /// Mirrors a successful write of the app on the twin with plain git,
    /// from the running op's request (the core has not seen the result yet).
    fn twin_write(&mut self, done: &Event) {
        let Event::OpFinished(op, OpOutcome::Succeeded) = done else {
            return;
        };
        let Some(running) = self.app.state.ops.running.as_ref().filter(|r| r.id == *op) else {
            return;
        };
        let twin = &self.twin;
        match &running.request {
            WriteRequest::File(FileRequest {
                path,
                action: FileAction::Stage,
                ..
            }) => {
                assert!(twin.git(&["add", "--", &path.0]).ok, "twin git add");
            }
            WriteRequest::Stage(StageRequest { patch, .. }) => {
                assert!(
                    twin.git_stdin(&["apply", "--cached", "-"], patch.0.as_bytes())
                        .ok,
                    "twin git apply --cached"
                );
            }
            WriteRequest::Commit {
                message,
                amend: false,
            } => {
                assert!(
                    twin.git_stdin(
                        &["commit", "-q", "--file=-", "--cleanup=whitespace"],
                        message.as_str().as_bytes()
                    )
                    .ok,
                    "twin git commit"
                );
            }
            WriteRequest::Fetch { .. } => {
                assert!(twin.git(&["fetch", "-q", "origin"]).ok, "twin git fetch");
            }
            WriteRequest::Pull { .. } => {
                assert!(
                    twin.git(&["pull", "-q", "--no-rebase", "origin", "main"])
                        .ok,
                    "twin git pull"
                );
            }
            WriteRequest::Push { lease, .. } => {
                let lease = lease
                    .as_ref()
                    .map(|lease| format!("--force-with-lease=refs/heads/main:{}", lease.expected));
                let mut argv = vec!["push", "-q"];
                if let Some(lease) = &lease {
                    argv.push(lease);
                }
                argv.extend(["origin", "main"]);
                assert!(twin.git(&argv).ok, "twin git push");
            }
            WriteRequest::InteractiveRebase { plan, .. } => {
                let upstream = plan.upstream().to_string();
                let mut script = String::new();
                for (oid, action) in plan.steps() {
                    let verb = match action {
                        RebaseAction::Pick => "pick",
                        RebaseAction::Edit => "edit",
                        RebaseAction::Squash => "squash",
                        RebaseAction::Fixup => "fixup",
                        RebaseAction::Drop => "drop",
                    };
                    script.push_str(&format!("{verb} {oid}\n"));
                }
                let seq = twin.paths.git_dir.join("twin-todo");
                fs::write(&seq, script).expect("write twin rebase todo");
                let editor = twin.paths.git_dir.join("twin-seq-editor.sh");
                fs::write(
                    &editor,
                    format!(
                        "#!/bin/sh\ncp '{}' \"$1\"\n",
                        seq.to_string_lossy().replace('\\', "/")
                    ),
                )
                .expect("write twin seq editor");
                make_executable(&editor);
                let _ = twin.git_with_env(
                    &["rebase", "-i", &upstream],
                    &[(
                        "GIT_SEQUENCE_EDITOR",
                        std::ffi::OsStr::new(&editor.to_string_lossy().replace('\\', "/")),
                    )],
                );
            }
            WriteRequest::Continue { operation, .. } => {
                let args: &[&str] = match operation {
                    invoke_core::Operation::Rebase { .. } => &["rebase", "--continue"],
                    invoke_core::Operation::Merge => &["merge", "--continue"],
                    invoke_core::Operation::CherryPick => &["cherry-pick", "--continue"],
                    invoke_core::Operation::Revert => &["revert", "--continue"],
                    invoke_core::Operation::Apply { .. } => &["am", "--continue"],
                };
                let _ = twin.git_with_env(args, &[("GIT_EDITOR", std::ffi::OsStr::new("true"))]);
            }
            WriteRequest::Skip { .. } => {
                let _ = twin.git(&["rebase", "--skip"]);
            }
            WriteRequest::Abort { operation, .. } => {
                let args: &[&str] = match operation {
                    invoke_core::Operation::Rebase { .. } => &["rebase", "--abort"],
                    invoke_core::Operation::Merge => &["merge", "--abort"],
                    invoke_core::Operation::CherryPick => &["cherry-pick", "--abort"],
                    invoke_core::Operation::Revert => &["revert", "--abort"],
                    invoke_core::Operation::Apply { .. } => &["am", "--abort"],
                };
                assert!(twin.git(args).ok, "twin abort {operation:?}");
            }
            other => panic!("the replay twin has no plain-git copy of {other:?}"),
        }
    }

    // ---- oracle 2: Bend ----------------------------------------------------

    fn check_decisions(&self) -> Result<usize, ReplayError> {
        let last = self.steps.last().map_or(0, |s| s.k);
        let cases = &self.app.recorder.cases;
        if !cfg!(target_os = "linux") {
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| println!("SKIPPED: decision check (Bend runs on Linux only)"));
            return Ok(0);
        }
        static BEND: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
        if BEND.get_or_init(crate::bend::bend_available).is_none() || cases.is_empty() {
            return Ok(0);
        }
        let run = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../specs/bend/decisions/RUN.bend");
        let encoded = self.app.recorder.encoded();
        let input = crate::record::frame(crate::record::MODE_DECISIONS, &encoded);
        let verdicts = crate::bend::run(&run, &input, encoded.len());
        for (i, (case, verdict)) in cases.iter().zip(verdicts).enumerate() {
            let (word, code) = match verdict {
                crate::bend::Verdict::Ok => continue,
                crate::bend::Verdict::Fail(code) => ("", code),
                crate::bend::Verdict::Pre(code) => ("pre ", code),
            };
            return Err(ReplayError::at(
                last,
                "teardown",
                &format!(
                    "Bend decision {word}{code}: {} (case {i} of {}: {:?})",
                    case.what,
                    cases.len(),
                    case.ns
                ),
            ));
        }
        Ok(cases.len())
    }

    // ---- oracle 3 input: the code's projection ------------------------------

    fn code_lines(&mut self) -> Result<Vec<replay::CodeLine>, ReplayError> {
        let projections = self.app.trace.projections(&self.app.repo);
        let lines = match self.model {
            Model::RefreshVsUser => projections.refresh_vs_user,
            Model::FetchVsLocal => projections.fetch_vs_local,
            Model::RebaseFlow => projections.rebase_flow,
            Model::NoticesCore => projections.notices_core,
            Model::Cancel => {
                let mut slices = projections.cancel;
                if slices.len() != 1 {
                    return Err(ReplayError::at(
                        0,
                        "init",
                        &format!(
                            "expected exactly one cancelled op in the code's trace, found {} \
                             (notice {:?}, held {:?})",
                            slices.len(),
                            self.app.state.notice,
                            self.app
                                .schedule
                                .as_ref()
                                .map(|s| (&s.pending_commands, &s.pending_events)),
                        ),
                    ));
                }
                slices.remove(0)
            }
        };
        replay::parse_code_lines(&lines).map_err(|e| ReplayError::at(0, "projection", &e))
    }

    // ---- shared executors ---------------------------------------------------

    /// Delivers the first held shell result matching `pred`.
    fn deliver_held(
        &mut self,
        k: usize,
        action: Action,
        pred: impl Fn(&Event) -> bool,
    ) -> Result<(), ReplayError> {
        let event = self.take_event(pred).ok_or_else(|| {
            ReplayError::at(
                k,
                action.label(),
                &format!(
                    "no held shell result for this core step (held: {:?})",
                    self.app.schedule.as_ref().map(|s| &s.pending_events)
                ),
            )
        })?;
        self.app.deliver(event);
        Ok(())
    }

    /// Runs `command` with `plan` injected by a step hook; outside actions
    /// the hook ran are put back into the trace in causal order and mirrored
    /// on the twin. `label` names each probe step as the model does.
    fn run_hooked(
        &mut self,
        command: Command,
        plan: Plan,
        label: fn(&ShellStep, &mut LabelState) -> bool,
    ) {
        self.app.trace.drain_shell(&self.app.repo);
        let marks: Arc<Mutex<Vec<OutsideMark>>> = Arc::default();
        let ran: Arc<Mutex<Vec<Mutation>>> = Arc::default();
        let guard = (!plan.is_empty()).then(|| {
            let repo = self.app.repo.clone();
            let marks = Arc::clone(&marks);
            let ran = Arc::clone(&ran);
            let counter = Mutex::new((0usize, 0usize, LabelState::default(), plan));
            let hook: StepHook = Arc::new(move |step: &ShellStep| {
                // Never act on (or block in) CancelFlagSet: the runner holds
                // its `ops` mutex there.
                if matches!(step, ShellStep::CancelFlagSet) {
                    return;
                }
                let mut guard = counter.lock().unwrap_or_else(|p| p.into_inner());
                let (raw, labelled, state, plan) = &mut *guard;
                *raw += 1;
                if !label(step, state) {
                    return;
                }
                *labelled += 1;
                let now = *labelled;
                let due: Vec<Mutation> = plan
                    .iter()
                    .filter(|(at, _)| *at == now)
                    .map(|(_, m)| m.clone())
                    .collect();
                for mutation in due {
                    mutation.apply(&repo, false);
                    marks
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .push(OutsideMark {
                            after_steps: *raw,
                            kind: mutation.kind(),
                            disk_after: observe_for_trace(&repo),
                        });
                    ran.lock().unwrap_or_else(|p| p.into_inner()).push(mutation);
                }
            });
            probe::install_with_hook(None, Some(hook))
        });
        self.app.run_command(command);
        drop(guard);
        let marks = std::mem::take(&mut *marks.lock().unwrap_or_else(|p| p.into_inner()));
        self.app.trace.drain_shell_merged(&self.app.repo, marks);
        let ran = std::mem::take(&mut *ran.lock().unwrap_or_else(|p| p.into_inner()));
        if !ran.is_empty() {
            self.app.mark_runs_disturbed();
        }
        for mutation in ran {
            mutation.apply(&self.twin, true);
        }
        let finished: Vec<Event> = self
            .app
            .schedule
            .as_ref()
            .map(|s| {
                s.pending_events
                    .iter()
                    .filter(|e| matches!(e, Event::OpFinished(..)))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        for done in finished {
            self.twin_write(&done);
        }
    }

    /// Runs an outside mutation now, on the main thread, and records it.
    fn outside_now(&mut self, mutation: Mutation) {
        mutation.apply(&self.app.repo, false);
        mutation.apply(&self.twin, true);
        self.app.record_outside(mutation.kind());
    }

    // ---- Model 1: refresh_vs_user ------------------------------------------

    /// The model picks `takesUndo` freely (a rebase pause, which it does not
    /// hold, means no undo point); the player never pauses a rebase, so the
    /// code always snapshots a stage or commit that starts at once.
    fn m1_needs_undo(&self, k: usize, act: Action) -> Result<(), ReplayError> {
        let takes = self
            .pick(k, "takesUndo")
            .or_else(|| self.state(k).get("obs")?.path("takesUndo"))
            .and_then(Itf::as_bool);
        // A queued request is decided at dispatch; only one that starts
        // now shows `takesUndo` at this step.
        if takes == Some(false) && self.app.is_idle() {
            return Err(unsupported(
                k,
                act,
                "`takesUndo = false` needs a rebase pause, which the player never sets up",
            ));
        }
        Ok(())
    }

    fn m1(&mut self, n: usize, k: usize, a: M1) -> Result<(), ReplayError> {
        let act = Action::M1(a);
        match a {
            M1::UserFileStage => {
                let stale = self
                    .pick(k, "stale")
                    .and_then(Itf::as_bool)
                    .unwrap_or(false);
                if stale && self.app.is_idle() {
                    // Refused at once (StaleDiff): F5 projects a request the
                    // core never queued as `coreOther`, not `userFileStage`.
                    return Err(unsupported(
                        k,
                        act,
                        "a `stale` request refused on arrival is projected as `coreOther`",
                    ));
                }
                self.m1_needs_undo(k, act)?;
                let based_on = if stale {
                    IndexId::Absent
                } else {
                    self.snapshot_index()
                };
                let text = format!("replay edit {}\n", self.next_unique());
                self.app.repo.write(content::FILES[0], &text);
                self.twin.write(content::FILES[0], &text);
                self.app.deliver(Event::FileRequested(FileRequest {
                    path: RepoPath(content::FILES[0].into()),
                    action: FileAction::Stage,
                    based_on,
                }));
            }
            M1::UserCommit => {
                self.m1_needs_undo(k, act)?;
                if self.app.repo.git(&["diff", "--cached", "--quiet"]).ok {
                    return Err(unsupported(
                        k,
                        act,
                        "a commit with nothing staged (the core refuses `NothingStaged`, \
                         which the model does not hold)",
                    ));
                }
                let message = format!("replay commit {}", self.next_unique());
                self.app.deliver(Event::CommitRequested {
                    message,
                    amend: false,
                });
            }
            M1::UserRemoveStaleLock => self.app.deliver(Event::RemoveStaleLockRequested),
            M1::UserRefresh => self.app.deliver(Event::RefreshRequested),
            M1::WatcherFire => self.app.deliver(Event::DiskChanged(ChangeSet(
                ALL_AREAS.into_iter().collect(),
            ))),
            M1::UserCancelQueued => {
                let Some(id) = self.app.state.ops.queued.front().map(|q| q.id) else {
                    return Err(ReplayError::at(k, a.label(), "nothing queued to cancel"));
                };
                self.app.deliver(Event::OpCancelRequested(id));
            }
            M1::CoreStateRead => {
                self.deliver_held(k, act, |e| matches!(e, Event::StateRead { .. }))?;
            }
            M1::CoreUndoSnapshotTaken => {
                self.deliver_held(k, act, |e| matches!(e, Event::UndoSnapshotTaken { .. }))?;
            }
            M1::CoreOpFinished => {
                self.deliver_held(k, act, |e| matches!(e, Event::OpFinished(..)))?;
            }
            M1::CoreStaleLockRemoved => {
                self.deliver_held(k, act, |e| matches!(e, Event::StaleLockRemoved))?;
            }
            M1::ShellRemoveLock => {
                let command = self
                    .take_command(|c| matches!(c, Command::RemoveStaleLock))
                    .ok_or_else(|| ReplayError::at(k, a.label(), "no RemoveStaleLock held"))?;
                self.app.run_command(command);
                let _ = fs::remove_file(self.twin.paths.git_dir.join("index.lock"));
            }
            M1::ShellReadIndex
            | M1::ShUndoSnap
            | M1::ShCheckLock
            | M1::ShCheckValues
            | M1::ShCheckRefs
            | M1::ShCheckStash
            | M1::ShRebaseCheck
            | M1::ShSequencerRecheck
            | M1::ShAcquire
            | M1::ShGitCheck
            | M1::ShGitRun
            | M1::ShVerify
            | M1::ShInstall
            | M1::ShWorktreeInstall
            | M1::ShLockRelease => self.m1_segment(n, k, a)?,
            M1::ShellReadLock => {
                return Err(ReplayError::at(
                    k,
                    a.label(),
                    "`shellReadLock` without its `shellReadIndex`",
                ));
            }
            M1::OutsideLock | M1::OutsideRelease | M1::OutsideWorktreeEdit | M1::OutsideCrash => {
                let mutation = self.m1_mutation(k, a)?;
                self.outside_now(mutation);
            }
            M1::ShellReadFailed | M1::CoreReadFailed => {
                return Err(unsupported(
                    k,
                    act,
                    "a failing read is realised only in Model 5 (corrupt HEAD)",
                ));
            }
            M1::UserPatchStage => {
                let stale = self
                    .pick(k, "stale")
                    .and_then(Itf::as_bool)
                    .unwrap_or(false);
                if stale && self.app.is_idle() {
                    return Err(unsupported(
                        k,
                        act,
                        "a `stale` request refused on arrival is projected as `coreOther`",
                    ));
                }
                self.m1_needs_undo(k, act)?;
                let mut based_on = self
                    .app
                    .state
                    .snapshot
                    .disk()
                    .map(|disk| Expect {
                        head: disk.head.clone(),
                        index: disk.index.clone(),
                    })
                    .expect("a snapshot: the request waits for one");
                if stale {
                    based_on.index = IndexId::Absent;
                }
                let text = format!("replay patch edit {}\n", self.next_unique());
                self.app.repo.write(content::FILES[0], &text);
                self.twin.write(content::FILES[0], &text);
                let diff = self.app.repo.git(&["diff", "--", content::FILES[0]]);
                assert!(
                    diff.ok && !diff.stdout.is_empty(),
                    "patch stage needs a non-empty worktree diff"
                );
                let patch = Patch(String::from_utf8_lossy(&diff.stdout).into_owned());
                self.app.deliver(Event::StageRequested(StageRequest {
                    selection: Selection::Hunk {
                        path: RepoPath(content::FILES[0].into()),
                        hunk: 0,
                    },
                    patch,
                    based_on,
                }));
            }
            M1::UserDiscardPatch | M1::UserDiscardPath | M1::UserUndo | M1::UserRunGitPlain => {
                return Err(unsupported(
                    k,
                    act,
                    "this request kind has no fixture realisation yet (FileStage and Commit do)",
                ));
            }
            M1::CoreOther | M1::Quiescent => unreachable!("filtered before the run"),
        }
        Ok(())
    }

    fn snapshot_index(&self) -> IndexId {
        self.app
            .state
            .snapshot
            .disk()
            .map_or(IndexId::Absent, |d| d.index.clone())
    }

    /// One shell operation of Model 1: the held command the step `k` starts,
    /// with every outside action the trace puts inside it injected by hook.
    fn m1_segment(&mut self, n: usize, k: usize, a: M1) -> Result<(), ReplayError> {
        let command = match a {
            M1::ShellReadIndex => self.take_command(|c| matches!(c, Command::ReadState { .. })),
            M1::ShUndoSnap => self.take_command(|c| matches!(c, Command::SnapshotForUndo(_))),
            _ => self.take_command(|c| {
                matches!(
                    c,
                    Command::RunGit { .. }
                        | Command::ApplyPatchToIndex { .. }
                        | Command::ApplyPatchToWorktree { .. }
                        | Command::ReplayUndo(_)
                )
            }),
        }
        .ok_or_else(|| {
            ReplayError::at(
                k,
                a.label(),
                &format!(
                    "no held command for this shell step (held: {:?})",
                    self.app.schedule.as_ref().map(|s| &s.pending_commands)
                ),
            )
        })?;
        let is_shell = |x: M1| {
            matches!(
                x,
                M1::ShellReadIndex
                    | M1::ShellReadLock
                    | M1::ShUndoSnap
                    | M1::ShCheckLock
                    | M1::ShCheckValues
                    | M1::ShCheckRefs
                    | M1::ShCheckStash
                    | M1::ShRebaseCheck
                    | M1::ShSequencerRecheck
                    | M1::ShAcquire
                    | M1::ShGitCheck
                    | M1::ShGitRun
                    | M1::ShVerify
                    | M1::ShInstall
                    | M1::ShWorktreeInstall
                    | M1::ShLockRelease
            )
        };
        let is_outside = |x: M1| {
            matches!(
                x,
                M1::OutsideLock | M1::OutsideRelease | M1::OutsideWorktreeEdit | M1::OutsideCrash
            )
        };
        // The segment: this step through the last shell step before the
        // first step that is neither shell nor outside. A read ends at
        // `shellReadLock`; an undo snapshot is one step.
        let mut end = n;
        let mut last_shell = n;
        if a != M1::ShUndoSnap {
            for (m, later) in self.steps.iter().enumerate().skip(n + 1) {
                let Some(Action::M1(x)) = later.action else {
                    break;
                };
                if is_shell(x) {
                    if a == M1::ShellReadIndex && x != M1::ShellReadLock {
                        return Err(unsupported(
                            later.k,
                            Action::M1(x),
                            "a shell step between `shellReadIndex` and `shellReadLock`",
                        ));
                    }
                    last_shell = m;
                    end = m;
                    if a == M1::ShellReadIndex {
                        break;
                    }
                } else if is_outside(x) {
                    end = m;
                } else if a == M1::ShellReadIndex {
                    // `read_state` runs on the main thread in one call: only
                    // outside processes can act between its two halves.
                    return Err(unsupported(
                        later.k,
                        Action::M1(x),
                        "a user/core step between `shellReadIndex` and `shellReadLock` \
                         (only outside actions can be injected inside a read)",
                    ));
                } else {
                    break;
                }
            }
        }
        let end = last_shell.min(end);
        if !matches!(a, M1::ShUndoSnap | M1::ShellReadIndex) {
            // The player runs a write in one call; a core or user step the
            // model puts between two of its shell steps cannot be delivered
            // from the worker thread.
            let resumed = self.steps[end + 1..]
                .iter()
                .filter_map(|step| match step.action {
                    Some(Action::M1(x)) => Some((step.k, x)),
                    _ => None,
                })
                .find(|(_, x)| is_shell(*x) || is_outside(*x));
            if let Some((at, x)) = resumed
                && is_shell(x)
                && !matches!(x, M1::ShUndoSnap | M1::ShellReadIndex)
            {
                return Err(unsupported(
                    at,
                    Action::M1(x),
                    "a core/user step interleaved inside a running write (its shell steps \
                     must be contiguous, outside actions aside)",
                ));
            }
        }
        let mut plan = Plan::new();
        let mut labelled = 1usize;
        let inside: Vec<TraceStep> = self.steps[n + 1..=end].to_vec();
        let mut previous = a;
        for step in inside {
            let Some(Action::M1(x)) = step.action else {
                continue;
            };
            if is_shell(x) {
                // `shLockRelease` right after `shAcquire` is an early ending
                // the model picks (private index copy fails, ...): nothing
                // outside the code can force it.
                if x == M1::ShLockRelease && previous == M1::ShAcquire {
                    return Err(unsupported(
                        step.k,
                        Action::M1(x),
                        "an early lock release right after `shAcquire` (code-internal failure)",
                    ));
                }
                previous = x;
                labelled += 1;
            } else {
                plan.push((labelled, self.m1_mutation(step.k, x)?));
            }
        }
        self.run_hooked(command, plan, m1_label);
        self.done_until = self.steps[end].k;
        Ok(())
    }

    /// Resolves a Model 1 outside action at step `k` from the model's
    /// choice (`mbt::nondetPicks`) and the state it leads to.
    fn m1_mutation(&mut self, k: usize, a: M1) -> Result<Mutation, ReplayError> {
        let act = Action::M1(a);
        Ok(match a {
            M1::OutsideLock => Mutation::TakeLock,
            M1::OutsideCrash => Mutation::Crash,
            M1::OutsideWorktreeEdit => Mutation::EditWorktree {
                text: format!("worktree edit {}\n", self.next_unique()),
            },
            M1::OutsideRelease => {
                let change = self
                    .pick(k, "change")
                    .and_then(Itf::as_str)
                    .ok_or_else(|| ReplayError::at(k, a.label(), "no `change` pick"))?
                    .to_owned();
                let head_after = self
                    .state(k)
                    .get("disk")
                    .and_then(|d| d.get("head"))
                    .and_then(Itf::as_int);
                let head_before = self
                    .state(k - 1)
                    .get("disk")
                    .and_then(|d| d.get("head"))
                    .and_then(Itf::as_int);
                let head = |me: &Self| -> Option<String> {
                    let target = head_after?;
                    if Some(target) == head_before {
                        return me.oids.get(&target).cloned();
                    }
                    me.oids.get(&target).cloned()
                };
                let u = self.next_unique();
                let message = format!("outside {u}");
                let release = match change.as_str() {
                    "none" => Release::None,
                    "rewrite" => Release::Rewrite { nth: u },
                    "realA" => Release::Stage {
                        path: content::FILES[0],
                        text: format!("outside a {u}\n"),
                    },
                    "realB" => Release::Stage {
                        path: content::FILES[1],
                        text: format!("outside b {u}\n"),
                    },
                    "commit" => Release::Commit {
                        path: content::FILES[3],
                        text: format!("outside c {u}\n"),
                        message,
                    },
                    "headOnly" => Release::Head {
                        head: head(self),
                        index: None,
                        message,
                    },
                    "headAndIndex" => Release::Head {
                        head: head(self),
                        index: Some((content::FILES[3], format!("outside c {u}\n"))),
                        message,
                    },
                    "back" => {
                        let ver = self
                            .pick(k, "back")
                            .and_then(Itf::as_int)
                            .ok_or_else(|| ReplayError::at(k, a.label(), "no `back` pick"))?;
                        let (bytes, twin_bytes) =
                            self.vers.get(&ver).cloned().ok_or_else(|| {
                                unsupported(k, act, &format!("index version {ver} was never seen"))
                            })?;
                        Release::Back {
                            bytes,
                            twin_bytes,
                            head: head(self),
                            message,
                        }
                    }
                    other => {
                        return Err(unsupported(k, act, &format!("unknown change `{other}`")));
                    }
                };
                Mutation::Release(release)
            }
            other => {
                return Err(ReplayError::at(k, other.label(), "not an outside action"));
            }
        })
    }

    // ---- Model 2: fetch_vs_local -------------------------------------------

    fn m2(&mut self, k: usize, a: M2) -> Result<(), ReplayError> {
        let act = Action::M2(a);
        match a {
            M2::RemoteMoves => {
                self.m2_preread(k)?;
                let u = self.next_unique();
                let remotes = self.remotes.as_ref().expect("remotes");
                for helper in [&remotes.helper, &remotes.helper_twin] {
                    assert!(
                        helper
                            .git(&[
                                "commit",
                                "-q",
                                "--allow-empty",
                                "-m",
                                &format!("remote {u}")
                            ])
                            .ok
                    );
                    assert!(helper.git(&["push", "-q", "-f", "origin", "HEAD:main"]).ok);
                }
                self.app.record_outside(OutsideKind::RemoteMoves);
            }
            M2::OutsideFetch => {
                self.m2_preread(k)?;
                assert!(self.app.repo.git(&["fetch", "-q", "origin"]).ok);
                assert!(self.twin.git(&["fetch", "-q", "origin"]).ok);
                self.app.record_outside(OutsideKind::OutsideFetch);
            }
            M2::UserCommit => {
                self.m2_preread(k)?;
                let target = self
                    .state(k)
                    .get("local")
                    .and_then(Itf::as_int)
                    .ok_or_else(|| ReplayError::at(k, a.label(), "no `local`"))?;
                let before = self.state(k - 1).get("local").and_then(Itf::as_int);
                if Some(target) == before {
                    return Err(unsupported(
                        k,
                        act,
                        "a `userCommit` that leaves `local` where it was is invisible to the code",
                    ));
                }
                let merges = self
                    .pick(k, "merges")
                    .and_then(Itf::as_bool)
                    .unwrap_or(false);
                let u = self.next_unique();
                for dir in [&self.app.repo, &self.twin] {
                    match self.oids.get(&target) {
                        Some(oid) => {
                            assert!(dir.git(&["reset", "-q", "--hard", oid]).ok, "reset local");
                        }
                        None => {
                            let message = format!("local {u}");
                            let merged = merges
                                && dir
                                    .git(&[
                                        "merge",
                                        "-q",
                                        "--no-ff",
                                        "-m",
                                        &message,
                                        "refs/remotes/origin/main",
                                    ])
                                    .ok
                                && dir.git(&["rev-parse", "HEAD^2"]).ok;
                            if !merged {
                                assert!(
                                    dir.git(&["commit", "-q", "--allow-empty", "-m", &message])
                                        .ok
                                );
                            }
                        }
                    }
                }
                // In Model 2 `userCommit` is the user's own local commit: HEAD
                // and index advance in the snapshot while `snapTracking` stays
                // where the last read left it (not modelled as a separate
                // `coreStateRead`).
                if let invoke_core::Snapshot::Read { disk, .. } = &mut self.app.state.snapshot
                    && let Ok(fresh) = shell::read::read_state(&self.app.repo.paths)
                {
                    disk.head = fresh.head;
                    disk.index = fresh.index;
                }
                self.app.replay_outside_moved = true;
                self.app.record_outside(OutsideKind::OutsideCommit);
            }
            M2::UserRequestFetch => {
                self.app.deliver(Event::FetchRequested {
                    remote: "origin".into(),
                });
            }
            M2::UserRequestPush => {
                for refused in ["noUpstream", "dispatchRefused"] {
                    if self.pick(k, refused).and_then(Itf::as_bool) == Some(true) {
                        return Err(unsupported(k, act, &format!("`{refused}` = true")));
                    }
                }
                let force = self
                    .pick(k, "force")
                    .and_then(Itf::as_bool)
                    .ok_or_else(|| ReplayError::at(k, a.label(), "no `force` pick"))?;
                self.app.deliver(Event::PushRequested {
                    to: RemoteBranch {
                        remote: "origin".into(),
                        branch: BranchName("main".into()),
                    },
                    force_with_lease: force,
                    set_upstream: false,
                });
            }
            M2::ShellFetchDone | M2::ShellPushDone => {
                self.m2_preread(k)?;
                let ok_pick = if a == M2::ShellFetchDone { "ok" } else { "net" };
                let ok = self.pick(k, ok_pick).and_then(Itf::as_bool).unwrap_or(true);
                let command = self
                    .take_command(|c| matches!(c, Command::RunGit { .. }))
                    .ok_or_else(|| ReplayError::at(k, a.label(), "no RunGit held"))?;
                let remote = self.remotes.as_ref().expect("remotes").app.clone();
                let hidden = remote.with_extension("offline");
                if !ok {
                    fs::rename(&remote, &hidden).expect("take the remote offline");
                }
                self.run_hooked(command, Plan::new(), m1_label);
                if !ok {
                    fs::rename(&hidden, &remote).expect("bring the remote back");
                }
            }
            M2::CoreOpFinished => {
                if self
                    .take_command(|c| matches!(c, Command::RunGit { .. }))
                    .is_some()
                {
                    return Err(unsupported(
                        k,
                        act,
                        "`coreOpFinished` before the shell ran (`shellDone = false`: \
                         cancelled or refused before spawn)",
                    ));
                }
                self.deliver_held(k, act, |e| matches!(e, Event::OpFinished(..)))?;
            }
            M2::CoreStateRead => {
                if !self.app.schedule.as_ref().is_some_and(|s| {
                    s.pending_events
                        .iter()
                        .any(|e| matches!(e, Event::StateRead { .. }))
                }) {
                    let command = self
                        .take_command(|c| matches!(c, Command::ReadState { .. }))
                        .ok_or_else(|| ReplayError::at(k, a.label(), "Model 2 lets `coreStateRead` happen with no read the code asked for \
                             (the code reads only after a request)"))?;
                    self.app.run_command(command);
                }
                self.deliver_held(k, act, |e| matches!(e, Event::StateRead { .. }))?;
                self.app.replay_outside_moved = false;
            }
            M2::CoreOther | M2::Quiescent => unreachable!("filtered before the run"),
        }
        Ok(())
    }

    /// Model 2: a read the model lets see an older tracking value ran before
    /// the tracking ref moved. Before step `k` changes anything, every held
    /// `ReadState` whose `coreStateRead` (looking ahead) saw the current
    /// tracking value runs now; its result waits for that core step.
    fn m2_preread(&mut self, k: usize) -> Result<(), ReplayError> {
        let tracking_now = self.state(k - 1).get("tracking").and_then(Itf::as_int);
        let held_reads = self.app.schedule.as_ref().map_or(0, |s| {
            s.pending_commands
                .iter()
                .filter(|c| matches!(c, Command::ReadState { .. }))
                .count()
        });
        if held_reads == 0 {
            return Ok(());
        }
        let ahead = self
            .steps
            .iter()
            .filter(|s| s.k > k && s.action == Some(Action::M2(M2::CoreStateRead)))
            .take(held_reads)
            .map(|s| s.k)
            .collect::<Vec<_>>();
        for later in ahead {
            let saw = self.state(later).get("snapTracking").and_then(Itf::as_int);
            if saw.is_some() && saw == tracking_now {
                if let Some(command) = self.take_command(|c| matches!(c, Command::ReadState { .. }))
                {
                    self.app.run_command(command);
                }
            } else {
                break;
            }
        }
        Ok(())
    }

    // ---- Model 3: cancel ---------------------------------------------------

    fn m3(&mut self, k: usize, a: M3) -> Result<(), ReplayError> {
        let act = Action::M3(a);
        match a {
            M3::ShellPoll
            | M3::UserCancel
            | M3::ShellCancel
            | M3::ShellCheckCancel
            | M3::ShellOutcome => {
                // The op runs (and is cancelled on the main thread through the
                // sentinel) at the trace's first step; the rest happened in it.
                if let Some(command) = self.take_command(|c| matches!(c, Command::RunGit { .. })) {
                    let marker = self.app.repo.paths.git_dir.join("replay-cancel-now");
                    let cancels = self
                        .steps
                        .iter()
                        .any(|s| s.action == Some(Action::M3(M3::UserCancel)));
                    // The setup's own ref updates (the undo snapshot) may
                    // already have fired a `reference-transaction` hook.
                    let _ = fs::remove_file(&marker);
                    if cancels {
                        self.app.cancel_after_file = Some(marker);
                    }
                    self.run_hooked(command, Plan::new(), m1_label);
                    self.app.cancel_after_file = None;
                }
                Ok(())
            }
            M3::CoreOpFinished => self.deliver_held(k, act, |e| matches!(e, Event::OpFinished(..))),
            M3::GitStep | M3::GitFails | M3::GitDies | M3::CoreOther | M3::Ended => Ok(()),
        }
    }

    // ---- Model 4: rebase_flow ----------------------------------------------

    fn m4(&mut self, n: usize, k: usize, a: M4) -> Result<(), ReplayError> {
        let act = Action::M4(a);
        match a {
            M4::UserEditPlan => {
                let upstream = self.app.repo.git(&["rev-parse", "HEAD~2"]).text();
                let list = self
                    .app
                    .repo
                    .git(&["rev-list", "--reverse", "HEAD~2..HEAD"])
                    .text();
                let commits: Vec<Oid> = list
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .map(|h| Oid::from_hex(h.trim()).expect("valid commit oid"))
                    .collect();
                assert!(commits.len() >= 2, "Model 4 needs >=2 commits on branch a");
                let mut steps = Vec::with_capacity(commits.len());
                steps.push((commits[0].clone(), RebaseAction::Edit));
                for c in &commits[1..] {
                    steps.push((c.clone(), RebaseAction::Pick));
                }
                let plan =
                    RebasePlan::new(Oid::from_hex(&upstream).expect("valid upstream"), steps)
                        .expect("valid rebase plan");
                self.app.deliver(Event::RebasePlanEdited(plan));
            }
            M4::UserStartRebase => self.app.deliver(Event::RebaseStartRequested),
            M4::UserAbort => self.app.deliver(Event::AbortRequested),
            M4::UserRebaseCancel => self.app.deliver(Event::RebaseCancelRequested),
            M4::UserContinue => self.app.deliver(Event::ContinueRequested),
            M4::UserSkip => self.app.deliver(Event::SkipRequested),
            M4::WatcherEvent => self.app.deliver(Event::DiskChanged(ChangeSet(
                ALL_AREAS.into_iter().collect(),
            ))),
            M4::UserRefresh => self.app.deliver(Event::RefreshRequested),
            M4::ShellUndoSnapshot => {
                let command = self
                    .take_command(|c| matches!(c, Command::SnapshotForUndo(_)))
                    .ok_or_else(|| ReplayError::at(k, a.label(), "no SnapshotForUndo held"))?;
                self.run_hooked(command, Plan::new(), m4_label);
            }
            M4::CoreUndoSnapshotTaken => {
                self.deliver_held(k, act, |e| matches!(e, Event::UndoSnapshotTaken { .. }))?;
            }
            M4::ShellCheck | M4::ShellRecheck | M4::GitRun => self.m4_segment(n, k, a)?,
            M4::CoreOpFinished => {
                self.deliver_held(k, act, |e| matches!(e, Event::OpFinished(..)))?;
            }
            M4::ShellRead => {
                let command = self
                    .take_command(|c| matches!(c, Command::ReadState { .. }))
                    .ok_or_else(|| ReplayError::at(k, a.label(), "no ReadState held"))?;
                self.app.run_command(command);
            }
            M4::CoreStateRead => {
                self.deliver_held(k, act, |e| matches!(e, Event::StateRead { .. }))?;
            }
            M4::OutsideAbort => {
                for dir in [&self.app.repo, &self.twin] {
                    assert!(dir.git(&["rebase", "--abort"]).ok, "outside rebase --abort");
                }
                self.app.record_outside(OutsideKind::OutsideRebaseAbort);
            }
            M4::OutsideRebaseDir => {
                for dir in [&self.app.repo, &self.twin] {
                    assert!(dir.git(&["switch", "-q", "b"]).ok, "outside switch b");
                    let list = dir.git(&["rev-list", "--reverse", "main..b"]).text();
                    let commits: Vec<&str> =
                        list.lines().filter(|l| !l.trim().is_empty()).collect();
                    assert!(commits.len() >= 2, "branch b needs >=2 commits");
                    let mut script = format!("edit {}\n", commits[0]);
                    for c in &commits[1..] {
                        script.push_str(&format!("pick {c}\n"));
                    }
                    let seq = dir.paths.git_dir.join("outside-todo");
                    fs::write(&seq, script).expect("write outside todo");
                    let editor = dir.paths.git_dir.join("outside-seq-editor.sh");
                    fs::write(
                        &editor,
                        format!(
                            "#!/bin/sh\ncp '{}' \"$1\"\n",
                            seq.to_string_lossy().replace('\\', "/")
                        ),
                    )
                    .expect("write outside seq editor");
                    make_executable(&editor);
                    let res = dir.git_with_env(
                        &["rebase", "-i", "main"],
                        &[(
                            "GIT_SEQUENCE_EDITOR",
                            std::ffi::OsStr::new(&editor.to_string_lossy().replace('\\', "/")),
                        )],
                    );
                    assert!(res.ok, "outside rebase -i on b failed: {}", res.stderr);
                }
                self.app.record_outside(OutsideKind::OutsideRebaseDir);
            }
            M4::OutsideMerge => {
                for dir in [&self.app.repo, &self.twin] {
                    let res = dir.git(&["merge", "--no-commit", "conflict_branch"]);
                    assert!(!res.ok, "outsideMerge expected a conflict");
                }
                self.app.record_outside(OutsideKind::OutsideMerge);
            }
            M4::OutsideOther => {
                let mutation = Mutation::StageOther {
                    path: content::FILES[3],
                    text: format!("outside m4 {}\n", self.next_unique()),
                };
                self.outside_now(mutation);
            }
            other => {
                return Err(unsupported(
                    k,
                    Action::M4(other),
                    "this Model 4 action has no fixture realisation yet",
                ));
            }
        }
        Ok(())
    }

    fn m4_segment(&mut self, n: usize, k: usize, a: M4) -> Result<(), ReplayError> {
        let command = self
            .take_command(|c| matches!(c, Command::RunGit { .. }))
            .ok_or_else(|| ReplayError::at(k, a.label(), "no RunGit held for Model 4"))?;
        let is_shell = |x: M4| matches!(x, M4::ShellCheck | M4::ShellRecheck | M4::GitRun);
        let is_outside = |x: M4| matches!(x, M4::OutsideOther);
        let mut end = n;
        let mut last_shell = n;
        for (m, later) in self.steps.iter().enumerate().skip(n + 1) {
            let Some(Action::M4(x)) = later.action else {
                break;
            };
            if is_shell(x) {
                last_shell = m;
                end = m;
            } else if is_outside(x) {
                end = m;
            } else {
                break;
            }
        }
        let end = last_shell.min(end);
        let mut plan = Plan::new();
        let mut labelled = 1usize;
        let inside: Vec<TraceStep> = self.steps[n + 1..=end].to_vec();
        for step in inside {
            let Some(Action::M4(x)) = step.action else {
                continue;
            };
            if is_shell(x) {
                labelled += 1;
            } else if x == M4::OutsideOther {
                let mutation = Mutation::StageOther {
                    path: content::FILES[3],
                    text: format!("outside m4 {}\n", self.next_unique()),
                };
                plan.push((labelled, mutation));
            }
        }
        self.run_hooked(command, plan, m4_label);
        self.done_until = self.steps[end].k;
        Ok(())
    }

    // ---- Model 5: notices_core ---------------------------------------------

    fn m5(&mut self, k: usize, a: M5) -> Result<(), ReplayError> {
        let act = Action::M5(a);
        match a {
            M5::UserRequest => {
                let kind = self
                    .state(k)
                    .get("ev")
                    .and_then(|e| e.get("kind"))
                    .and_then(Itf::as_str)
                    .unwrap_or("");
                match kind {
                    "Stage" => {
                        let text = format!("replay edit {}\n", self.next_unique());
                        self.app.repo.write(content::FILES[0], &text);
                        self.twin.write(content::FILES[0], &text);
                        let based_on = self.snapshot_index();
                        self.app.deliver(Event::FileRequested(FileRequest {
                            path: RepoPath(content::FILES[0].into()),
                            action: FileAction::Stage,
                            based_on,
                        }));
                    }
                    "Fetch" => {
                        self.app.deliver(Event::FetchRequested {
                            remote: "origin".into(),
                        });
                    }
                    "Push" => {
                        self.app.deliver(Event::PushRequested {
                            to: RemoteBranch {
                                remote: "origin".into(),
                                branch: BranchName("main".into()),
                            },
                            force_with_lease: false,
                            set_upstream: false,
                        });
                    }
                    "Other" => {
                        let message = format!("replay commit {}", self.next_unique());
                        self.app.deliver(Event::CommitRequested {
                            message,
                            amend: false,
                        });
                    }
                    other => {
                        return Err(unsupported(k, act, &format!("request kind `{other}`")));
                    }
                }
            }
            M5::UserRefused => {
                let kind = self
                    .state(k)
                    .get("ev")
                    .and_then(|e| e.get("kind"))
                    .and_then(Itf::as_str)
                    .unwrap_or("");
                if kind != "Other" {
                    return Err(unsupported(
                        k,
                        act,
                        &format!(
                            "a refused `{kind}` request (an empty commit message is the `Other` one)"
                        ),
                    ));
                }
                self.app.deliver(Event::CommitRequested {
                    message: String::new(),
                    amend: false,
                });
            }
            M5::UserCancel => {
                let running = self
                    .state(k)
                    .get("core")
                    .and_then(|c| c.path("running.cancelling"))
                    .and_then(Itf::as_bool)
                    == Some(true);
                let id = if running {
                    self.app.state.ops.running.as_ref().map(|r| r.id)
                } else {
                    self.app.state.ops.queued.front().map(|q| q.id)
                };
                let id = id.ok_or_else(|| ReplayError::at(k, a.label(), "no op to cancel"))?;
                self.app.deliver(Event::OpCancelRequested(id));
            }
            M5::UserRemoveLock => self.app.deliver(Event::RemoveStaleLockRequested),
            M5::UserDismiss => self.app.deliver(Event::NoticeDismissed),
            M5::LockFlip => {
                let mutation = if self.app.repo.paths.git_dir.join("index.lock").exists() {
                    Mutation::Release(Release::None)
                } else {
                    Mutation::TakeLock
                };
                self.outside_now(mutation);
            }
            M5::DiskChanged => {
                if let Some(command) = self.take_command(|c| matches!(c, Command::RemoveStaleLock))
                {
                    // P15a: the removal's report is the model's `diskChanged`.
                    self.app.run_command(command);
                    let _ = fs::remove_file(self.twin.paths.git_dir.join("index.lock"));
                    self.deliver_held(k, act, |e| matches!(e, Event::StaleLockRemoved))?;
                } else {
                    self.app.deliver(Event::DiskChanged(ChangeSet(
                        ALL_AREAS.into_iter().collect(),
                    )));
                }
            }
            M5::ReadFails | M5::ReadLands => {
                let command = self
                    .take_command(|c| matches!(c, Command::ReadState { .. }))
                    .ok_or_else(|| ReplayError::at(k, a.label(), "no read requested"))?;
                let head = self.app.repo.paths.git_dir.join("HEAD");
                let saved = fs::read(&head).expect("read HEAD");
                if a == M5::ReadFails {
                    fs::write(&head, b"not-a-valid-head\n").expect("corrupt HEAD");
                }
                self.app.run_command(command);
                if a == M5::ReadFails {
                    fs::write(&head, saved).expect("restore HEAD");
                }
                self.app.trace.drain_shell(&self.app.repo);
                self.deliver_held(k, act, |e| {
                    matches!(e, Event::StateRead { .. } | Event::ReadFailed { .. })
                })?;
            }
            M5::OpFinished => self.m5_finish(k)?,
            M5::CoreOther => {
                // The only `coreOther` Model 5 traces replay: the undo point of
                // the write that just started (F5 `project_notices_core`).
                let command = self
                    .take_command(|c| matches!(c, Command::SnapshotForUndo(_)))
                    .ok_or_else(|| {
                        unsupported(k, act, "`coreOther` with no held undo snapshot to report")
                    })?;
                self.run_hooked(command, Plan::new(), m1_label);
                self.deliver_held(k, act, |e| matches!(e, Event::UndoSnapshotTaken { .. }))?;
            }
            M5::Quiescent => unreachable!("filtered before the run"),
        }
        Ok(())
    }

    /// Model 5 `opFinished`: runs the held write with the outcome the model
    /// chose (`ev.outcome`) forced on real git, then reports it.
    fn m5_finish(&mut self, k: usize) -> Result<(), ReplayError> {
        let act = Action::M5(M5::OpFinished);
        let outcome = self
            .state(k)
            .get("ev")
            .and_then(|e| e.get("outcome"))
            .and_then(Itf::as_str)
            .unwrap_or("")
            .to_owned();
        let command = self
            .take_command(|c| {
                matches!(
                    c,
                    Command::RunGit { .. }
                        | Command::ApplyPatchToIndex { .. }
                        | Command::ApplyPatchToWorktree { .. }
                )
            })
            .ok_or_else(|| ReplayError::at(k, "opFinished", "no write held"))?;
        let lock = self.app.repo.paths.git_dir.join("index.lock");
        let hooks = self.app.repo.paths.git_dir.join("hooks");
        let mut cleanup: Vec<PathBuf> = Vec::new();
        let mut restore_remote: Option<(PathBuf, PathBuf)> = None;
        match outcome.as_str() {
            "Ok" => {}
            "Failed" => {
                let is_net = matches!(
                    &command,
                    Command::RunGit {
                        args: invoke_core::GitArgs::Fetch { .. }
                            | invoke_core::GitArgs::Push { .. },
                        ..
                    }
                );
                if is_net {
                    let remote = self.remotes.as_ref().expect("remotes").app.clone();
                    let hidden = remote.with_extension("offline");
                    fs::rename(&remote, &hidden).expect("take the remote offline");
                    restore_remote = Some((hidden, remote));
                } else {
                    fs::create_dir_all(&hooks).expect("hooks dir");
                    let hook = hooks.join("pre-commit");
                    fs::write(&hook, "#!/bin/sh\nexit 1\n").expect("failing pre-commit hook");
                    make_executable(&hook);
                    cleanup.push(hook);
                }
            }
            "Collision" => {
                if !lock.exists() {
                    fs::write(&lock, b"transient").expect("take lock");
                    cleanup.push(lock.clone());
                }
            }
            "Cancelled" => {
                fs::create_dir_all(&hooks).expect("hooks dir");
                let hook = hooks.join("pre-commit");
                fs::write(&hook, "#!/bin/sh\nsleep 20\n").expect("slow hook");
                make_executable(&hook);
                cleanup.push(hook);
            }
            "Rejected" => {
                let remotes = self.remotes.as_ref().expect("remotes");
                let u = self.unique + 1;
                for helper in [&remotes.helper, &remotes.helper_twin] {
                    assert!(
                        helper
                            .git(&[
                                "commit",
                                "-q",
                                "--allow-empty",
                                "-m",
                                &format!("remote {u}")
                            ])
                            .ok
                    );
                    assert!(helper.git(&["push", "-q", "-f", "origin", "HEAD:main"]).ok);
                }
                self.unique = u;
                let local = format!("local {u}");
                for dir in [&self.app.repo, &self.twin] {
                    assert!(dir.git(&["commit", "-q", "--allow-empty", "-m", &local]).ok);
                }
            }
            other => return Err(unsupported(k, act, &format!("outcome `{other}`"))),
        }
        self.run_hooked(command, Plan::new(), m1_label);
        if let Some((hidden, remote)) = restore_remote {
            fs::rename(&hidden, &remote).expect("bring the remote back");
        }
        for path in cleanup {
            let _ = fs::remove_file(path);
        }
        self.deliver_held(k, act, |e| matches!(e, Event::OpFinished(..)))
    }
}

/// What `init` needs before `App::open`.
#[derive(Default)]
struct Prepared {
    /// The model starts after `open`'s first read has landed.
    read_lands: bool,
    /// Requests delivered before the trace starts (Model 3's op).
    events: Vec<Event>,
}

fn prepare_init(
    model: Model,
    trace: &ItfTrace,
    app: &RepoDir,
    twin: &RepoDir,
    remotes: &Remotes,
    pre: &mut Prepared,
) -> Result<(), ReplayError> {
    let init = &trace.states[0];
    let bad = |msg: &str| Err(ReplayError::at(0, "init", msg));
    match model {
        Model::RefreshVsUser => {
            pre.read_lands = init
                .get("core")
                .and_then(|c| c.get("fresh"))
                .and_then(Itf::tag)
                == Some("Fresh");
            let commits = trace
                .states
                .iter()
                .any(|s| itf::action_taken(s) == Some(M1::UserCommit.label()));
            if commits {
                // A commit needs something staged (the core refuses
                // `NothingStaged` at once, which the model does not hold).
                for dir in [app, twin] {
                    dir.write(content::FILES[1], "staged for a replay commit\n");
                    assert!(dir.git(&["add", "--", content::FILES[1]]).ok);
                }
            }
        }
        Model::FetchVsLocal => {
            let tracking = init.get("tracking").and_then(Itf::as_int);
            let read = init.get("snapRead").and_then(Itf::as_bool);
            if !matches!(tracking, Some(0 | -1)) || read != Some(true) {
                return bad(
                    "unsupported by the replay driver: Model 2 traces must start with \
                     `tracking in {-1, 0}` and `snapRead = true`",
                );
            }
            if tracking == Some(-1) {
                for dir in [app, twin] {
                    let _ = dir.git(&["update-ref", "-d", "refs/remotes/origin/main"]);
                }
            }
            pre.read_lands = true;
        }
        Model::Cancel => {
            let killable = init.get("killable").and_then(Itf::as_bool) == Some(true);
            let landed = trace
                .states
                .iter()
                .any(|s| s.get("landed").and_then(Itf::as_bool) == Some(true));
            pre.read_lands = true;
            install_cancel_hooks(app, landed, killable);
            if killable {
                // A commit stopped in a hook: `pre-commit` before it lands,
                // `post-commit` after (`landed` in the trace says which).
                app.write(content::FILES[0], "cancel me\n");
                twin.write(content::FILES[0], "cancel me\n");
                assert!(app.git(&["add", "--", content::FILES[0]]).ok);
                assert!(twin.git(&["add", "--", content::FILES[0]]).ok);
                pre.events.push(Event::CommitRequested {
                    message: "replay cancel".into(),
                    amend: false,
                });
            } else {
                // A pull: non-killable. The remote is one commit ahead.
                for helper in [&remotes.helper, &remotes.helper_twin] {
                    assert!(
                        helper
                            .git(&["commit", "-q", "--allow-empty", "-m", "ahead"])
                            .ok
                    );
                    assert!(helper.git(&["push", "-q", "origin", "HEAD:main"]).ok);
                }
                pre.events.push(Event::PullRequested {
                    from: RemoteBranch {
                        remote: "origin".into(),
                        branch: BranchName("main".into()),
                    },
                    mode: PullMode::Merge,
                });
            }
        }
        Model::RebaseFlow => {
            // Set up main (base + m2), branch `a` (checked out, 2 commits a1/a2),
            // branch `b` (2 commits b1/b2), and `conflict_branch` (conflicts with `a` on a.txt).
            for dir in [app, twin] {
                let base = dir.git(&["rev-parse", "HEAD"]).text();
                // Advance main by 1 commit (m2) on a non-conflicting file.
                dir.write("main_only.txt", "main commit\n");
                assert!(dir.git(&["add", "--", "main_only.txt"]).ok);
                assert!(dir.git(&["commit", "-q", "-m", "main2"]).ok);

                // Branch `b` from base with 2 commits.
                assert!(dir.git(&["switch", "-q", "-c", "b", &base]).ok);
                dir.write("b1.txt", "b1\n");
                assert!(dir.git(&["add", "--", "b1.txt"]).ok);
                assert!(dir.git(&["commit", "-q", "-m", "b1"]).ok);
                dir.write("b2.txt", "b2\n");
                assert!(dir.git(&["add", "--", "b2.txt"]).ok);
                assert!(dir.git(&["commit", "-q", "-m", "b2"]).ok);

                // Branch `conflict_branch` from base editing a.txt differently.
                assert!(
                    dir.git(&["switch", "-q", "-c", "conflict_branch", &base])
                        .ok
                );
                dir.write(content::FILES[0], "conflict branch version\n");
                assert!(dir.git(&["add", "--", content::FILES[0]]).ok);
                assert!(dir.git(&["commit", "-q", "-m", "conflict"]).ok);

                // Branch `a` from base with 2 commits (editing a.txt so conflict_branch conflicts).
                assert!(dir.git(&["switch", "-q", "-c", "a", &base]).ok);
                dir.write("a1.txt", "a1\n");
                assert!(dir.git(&["add", "--", "a1.txt"]).ok);
                assert!(dir.git(&["commit", "-q", "-m", "a1"]).ok);
                dir.write(content::FILES[0], "branch a version\n");
                assert!(dir.git(&["add", "--", content::FILES[0]]).ok);
                assert!(dir.git(&["commit", "-q", "-m", "a2"]).ok);
            }
            pre.read_lands = true;
        }
        Model::NoticesCore => {
            let fresh = init
                .get("core")
                .and_then(|c| c.get("fresh"))
                .and_then(Itf::as_str);
            pre.read_lands = fresh == Some("Fresh");
            let has_other = trace.states.iter().any(|s| {
                itf::action_taken(s) == Some(M5::UserRequest.label())
                    && s.get("ev")
                        .and_then(|e| e.get("kind"))
                        .and_then(Itf::as_str)
                        == Some("Other")
            });
            if has_other {
                for dir in [app, twin] {
                    dir.write(content::FILES[1], "staged for a replay commit\n");
                    assert!(dir.git(&["add", "--", content::FILES[1]]).ok);
                }
            }
            if init.get("diskLock").and_then(Itf::as_bool) == Some(true) {
                for dir in [app, twin] {
                    fs::write(dir.paths.git_dir.join("index.lock"), b"outside").expect("lock");
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn make_executable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("chmod hook");
    }
    #[cfg(not(unix))]
    let _ = path;
}

fn clone_helper(root: &Path, remote: &str, name: &str) -> RepoDir {
    let dir = RepoDir::init(root, name);
    assert!(dir.git(&["remote", "add", "origin", remote]).ok);
    assert!(dir.git(&["fetch", "-q", "origin"]).ok);
    assert!(dir.git(&["reset", "-q", "--hard", "origin/main"]).ok);
    dir
}

fn rev_parse_in(like: &RepoDir, git_dir: &Path, refname: &str) -> Option<String> {
    let dir = git_dir.to_string_lossy().into_owned();
    let run = like.git(&["--git-dir", &dir, "rev-parse", "-q", "--verify", refname]);
    run.ok.then(|| run.text())
}

/// What the twin must agree on: HEAD, every ref, the index entries, the
/// worktree, a left-over `index.lock`, and the remote's `main`.
fn observe_twinable(dir: &RepoDir, remote: Option<&Path>) -> Vec<String> {
    let mut out = Vec::new();
    let symbolic = dir.git(&["symbolic-ref", "-q", "HEAD"]);
    out.push(format!("HEAD -> {}", symbolic.text()));
    out.push(format!(
        "HEAD = {}",
        dir.git(&["rev-parse", "-q", "--verify", "HEAD"]).text()
    ));
    // The app's own undo points (`refs/invoke-git/`) have no plain-git twin.
    let refs = dir
        .git(&["for-each-ref", "--format=%(refname) %(objectname)"])
        .text();
    let refs: Vec<&str> = refs
        .lines()
        .filter(|line| !line.starts_with("refs/invoke-git/"))
        .collect();
    out.push(format!("refs:\n{}", refs.join("\n")));
    out.push(format!("index:\n{}", dir.git(&["ls-files", "-s"]).text()));
    let worktree: Vec<String> = dir
        .worktree()
        .into_iter()
        .map(|(path, bytes)| format!("{path}: {}", String::from_utf8_lossy(&bytes)))
        .collect();
    out.push(format!("worktree:\n{}", worktree.join("\n")));
    out.push(format!(
        "index.lock: {}",
        dir.paths.git_dir.join("index.lock").exists()
    ));
    if let Some(remote) = remote {
        out.push(format!(
            "origin main = {}",
            rev_parse_in(dir, remote, "refs/heads/main").unwrap_or_default()
        ));
    }
    out
}

/// Tracks the projection's view of shell steps (mirrors F5
/// `project_refresh`): steps inside an undo snapshot are one `shUndoSnap`,
/// and checks right after a passing `RebaseCheck` are not reported.
#[derive(Default)]
pub struct LabelState {
    in_undo_snap: bool,
    after_rebase_check: bool,
}

/// Whether `step` is one labelled Model 1 shell step (F5 `project_refresh`).
fn m1_label(step: &ShellStep, st: &mut LabelState) -> bool {
    match step {
        ShellStep::UndoSnapStart => {
            st.in_undo_snap = true;
            false
        }
        ShellStep::UndoSnapDone { .. } => {
            st.in_undo_snap = false;
            true
        }
        _ if st.in_undo_snap => false,
        ShellStep::ReadHeadIndex | ShellStep::ReadLock { .. } => true,
        ShellStep::CheckLock { .. } | ShellStep::CheckValues { .. } => !st.after_rebase_check,
        ShellStep::RebaseCheck { ok } => {
            st.after_rebase_check = *ok;
            true
        }
        ShellStep::SequencerRecheck { .. } => {
            st.after_rebase_check = false;
            true
        }
        ShellStep::CheckRefs { .. }
        | ShellStep::CheckStash { .. }
        | ShellStep::LockAcquire { .. }
        | ShellStep::LockVerify { .. }
        | ShellStep::LockInstall { .. }
        | ShellStep::WorktreeInstall { .. }
        | ShellStep::LockReleased
        | ShellStep::RemoveLockDone => true,
        ShellStep::GitExited { tag, .. } => !matches!(tag, RunTag::Preflight | RunTag::Clone),
        ShellStep::GitSpawned { .. }
        | ShellStep::CancelFlagSet
        | ShellStep::CancelPoll { .. }
        | ShellStep::CancelSignalled
        | ShellStep::ShellOutcome { .. } => false,
    }
}

/// Whether `step` is one labelled Model 4 shell step (`RebaseFlow`).
fn m4_label(step: &ShellStep, st: &mut LabelState) -> bool {
    match step {
        ShellStep::UndoSnapStart => {
            st.in_undo_snap = true;
            false
        }
        ShellStep::UndoSnapDone { .. } => {
            st.in_undo_snap = false;
            true
        }
        _ if st.in_undo_snap => false,
        ShellStep::RebaseCheck { ok } => {
            st.after_rebase_check = *ok;
            true
        }
        ShellStep::SequencerRecheck { .. } => {
            st.after_rebase_check = false;
            true
        }
        ShellStep::GitExited { tag, .. } => !matches!(tag, RunTag::Preflight | RunTag::Clone),
        _ => false,
    }
}

/// Model 3 git hooks: `pre-commit` (cancel before the commit lands) or
/// `post-commit` (after), each touching the sentinel the main thread waits
/// for, then sleeping until killed. A pull gets a `reference-transaction`
/// hook that touches the sentinel when its first ref update is prepared.
pub(crate) fn install_cancel_hooks(app: &RepoDir, landed: bool, killable: bool) {
    let hooks = app.paths.git_dir.join("hooks");
    fs::create_dir_all(&hooks).expect("hooks dir");
    let marker = app.paths.git_dir.join("replay-cancel-now");
    let marker = marker.to_string_lossy();
    let (name, body) = if killable {
        let name = if landed { "post-commit" } else { "pre-commit" };
        (name, format!("#!/bin/sh\ntouch '{marker}'\nsleep 20\n"))
    } else {
        (
            "reference-transaction",
            format!(
                "#!/bin/sh\nif [ \"$1\" = prepared ] && [ ! -e '{marker}' ]; then touch '{marker}'; sleep 1; fi\n"
            ),
        )
    };
    let hook = hooks.join(name);
    fs::write(&hook, body).expect("write hook");
    make_executable(&hook);
}
