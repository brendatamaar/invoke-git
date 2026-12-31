//! The system-git half of staging (backlog task 11): `ApplyPatchToIndex`,
//! and the file contents a diff is made from.
//!
//! The patch itself is built in the pure `diff` crate; nothing here
//! decides what to stage. [`StagingRunner::apply`] refuses when disk moved
//! (rule 5), checks the patch with `git apply --cached --check`, and only
//! then applies it. [`load_inputs`] reads the three sides of a file (`HEAD`,
//! the index, the worktree) through gix and plain file reads.

use std::ffi::OsString;
use std::fs;
use std::path::Path;

use invoke_core::{
    ErrorClass, Event, Expect, Failure, GitArgs, Head, IndexId, Oid, OpId, OpOutcome, Patch,
    RepoPath,
};

use crate::classify::classify;
use crate::git::{GLOBAL_ARGS, Git, invocation};
use crate::precondition::{self, RepoPaths};
use crate::runner::{Control, run_child};

pub struct StagingRunner {
    git: Git,
    paths: RepoPaths,
    env: Vec<(OsString, OsString)>,
}

impl StagingRunner {
    pub fn new(git: Git, paths: RepoPaths) -> Self {
        Self {
            git,
            paths,
            env: Vec::new(),
        }
    }

    /// Extra environment for every git run (tests use it to isolate config).
    pub fn with_env(mut self, env: impl IntoIterator<Item = (OsString, OsString)>) -> Self {
        self.env.extend(env);
        self
    }

    /// Runs `Command::ApplyPatchToIndex`: the `OpFinished` for `op`.
    ///
    /// The worktree is never touched: `--cached` only writes the index.
    pub fn apply(&self, op: OpId, patch: &Patch, expect: &Expect) -> Event {
        Event::OpFinished(op, self.apply_outcome(patch, expect))
    }

    /// Run whole-file Git staging of `paths` against a private index, in one
    /// git run (two when some paths are gone from disk on Windows). The real
    /// index stays locked until the successful result can be installed
    /// atomically, so either every path is staged or none is.
    pub(crate) fn apply_paths(
        &self,
        args: &GitArgs,
        paths: &[RepoPath],
        expect: &Expect,
    ) -> OpOutcome {
        match self.write_paths(args, paths, expect) {
            Ok(()) => OpOutcome::Succeeded,
            Err(failure) => OpOutcome::Failed(failure),
        }
    }

    fn write_paths(
        &self,
        args: &GitArgs,
        paths: &[RepoPath],
        expect: &Expect,
    ) -> Result<(), Failure> {
        // F1 `A5`: only a disk that moved under the request is
        // `PreconditionChanged`, which the core retries once for a whole
        // file. A request git or the repo turns down for good is not.
        let invalid = |details| Failure {
            class: ErrorClass::PreconditionChanged,
            details,
        };
        let bug = |details| Failure {
            class: ErrorClass::Bug,
            details,
        };
        let refused = |details| Failure {
            class: ErrorClass::Expected,
            details,
        };
        let what = match paths {
            [path] => path.0.clone(),
            _ => format!("{} files", paths.len()),
        };
        let environment = |error: std::io::Error| Failure {
            class: ErrorClass::Environment,
            details: format!("stage {what}: {error}"),
        };
        if paths.is_empty() {
            return Err(bug("no paths to stage".into()));
        }
        let unstage = matches!(args, GitArgs::RestoreStagedPaths(_));
        let mut lock = precondition::IndexLock::acquire(&self.paths, expect)?;
        let read_failed = |details| Failure {
            class: ErrorClass::Environment,
            details,
        };
        let repo = precondition::open_with_worktree(&self.paths).map_err(read_failed)?;
        let source = match &expect.head {
            Head::Branch { oid, .. } | Head::Detached(oid) if unstage => Some(oid),
            _ => None,
        };
        let head_tree = match source {
            Some(source) => {
                let id = gix::ObjectId::from_hex(source.as_hex().as_bytes())
                    .map_err(|e| bug(e.to_string()))?;
                let commit = repo
                    .find_commit(id)
                    .map_err(|e| read_failed(e.to_string()))?;
                Some(commit.tree().map_err(|e| read_failed(e.to_string()))?)
            }
            None => None,
        };
        let mut entries = Vec::with_capacity(paths.len());
        for path in paths {
            // The core only names paths it read from the status.
            crate::discard::check_repo_path(path).map_err(bug)?;
            // The index was checked under our lock: what it holds for
            // `path` is what the user saw, so a refusal here is final.
            entries.push(crate::discard::index_entry(&repo, path).map_err(|details| {
                if details.starts_with("read index") {
                    read_failed(details)
                } else {
                    refused(details)
                }
            })?);
            if let Some(tree) = &head_tree {
                let entry = tree
                    .lookup_entry_by_path(path.0.as_str())
                    .map_err(|e| read_failed(e.to_string()))?;
                if entry.is_some_and(|entry| {
                    matches!(
                        entry.mode().kind(),
                        gix::object::tree::EntryKind::Tree | gix::object::tree::EntryKind::Commit
                    )
                }) {
                    return Err(refused(format!(
                        "{} is a directory or submodule in HEAD",
                        path.0
                    )));
                }
            }
        }
        let scratch = precondition::ScratchDir::for_index(&self.paths).map_err(environment)?;
        let copy = scratch.0.join("index");
        precondition::copy_index(&self.paths, &expect.index, &copy).map_err(environment)?;
        // An unstage only writes the index. For add, validate each path
        // immediately before reading it, including while Git runs on Windows.
        #[cfg(not(windows))]
        if !unstage {
            // Classed as a discard classes them: a link or a folder where
            // the file was is a moved worktree; a failed lookup is the
            // environment.
            for path in paths {
                let full = crate::discard::locate(&self.paths.workdir, path)?;
                crate::discard::leaf(&full, path)?;
            }
        }
        // Every path stays pinned until git is done with all of them.
        #[cfg(windows)]
        let mut _guards = Vec::new();
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut missing: Vec<Option<std::path::PathBuf>> = vec![None; paths.len()];
        #[cfg(windows)]
        if !unstage {
            for (at, path) in paths.iter().enumerate() {
                let (guards, gone) =
                    crate::discard::stage_path_guard(&self.paths.workdir, path).map_err(invalid)?;
                _guards.extend(guards);
                missing[at] = gone;
            }
        }
        // A path with a missing component cannot be pinned: it is removed by
        // its exact indexed name, without traversing the worktree. So is
        // every path of an unstage on an unborn branch.
        let unborn_unstage = unstage && matches!(expect.head, Head::Unborn(_));
        let mut removed = Vec::new();
        let mut kept = Vec::new();
        for ((path, entry), gone) in paths.iter().zip(&entries).zip(&missing) {
            if gone.is_some() && entry.is_none() {
                return Err(invalid(format!("{} no longer exists", path.0)));
            }
            if gone.is_some() || unborn_unstage {
                removed.push(path.clone());
            } else {
                kept.push(path.clone());
            }
        }
        let mut run = |mut command: std::process::Command| -> Result<(), Failure> {
            command
                .envs(self.env.iter().cloned())
                .env("GIT_INDEX_FILE", &copy);
            let done = run_child(
                command,
                None,
                None,
                &Control::default(),
                crate::probe::RunTag::StagingPaths,
            )
            .map_err(environment)?;
            if done.success {
                return Ok(());
            }
            // git ran on the private copy, which nobody else writes. Only
            // an index that moved under our lock (or a lock taken from us)
            // is a collision; otherwise git turned the request down (an
            // ignored path, a failing clean filter, a file it may not
            // read) and running it again would fail the same way.
            lock.still_holds(&self.paths, &expect.index)?;
            Err(match classify(false, &done.output) {
                OpOutcome::Failed(failure)
                    if matches!(failure.class, ErrorClass::Environment | ErrorClass::Auth) =>
                {
                    failure
                }
                _ => refused(done.output),
            })
        };
        if !removed.is_empty() {
            let mut command = self.git.command(&self.paths.workdir);
            command
                .args(GLOBAL_ARGS)
                .args(["update-index", "--force-remove", "--"])
                .args(removed.iter().map(|path| &path.0));
            run(command)?;
        }
        if !kept.is_empty() {
            let mut command = self.git.command(&self.paths.workdir);
            let mut invoked = invocation(&if unstage {
                GitArgs::RestoreStagedPaths(kept)
            } else {
                GitArgs::AddPaths(kept)
            });
            if let Some(source) = source
                && let Some(at) = invoked.args.iter().position(|arg| arg == "--")
            {
                invoked.args.insert(at, format!("--source={source}").into());
            }
            command.args(invoked.args);
            run(command)?;
        }
        #[cfg(windows)]
        for (path, gone) in paths.iter().zip(&missing) {
            // Ancestors of the first absent component are still pinned.
            if let Some(gone) = gone {
                match fs::symlink_metadata(gone) {
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(environment(error)),
                    Ok(_) => {
                        return Err(invalid(format!("{} reappeared during staging", path.0)));
                    }
                }
            }
        }
        let (bytes, modified) = precondition::read_copy(&copy).map_err(environment)?;
        lock.verify(&self.paths, expect)?;
        lock.replace(&self.paths.git_dir, &bytes, modified)
    }

    fn apply_outcome(&self, patch: &Patch, expect: &Expect) -> OpOutcome {
        match self.write_patch(patch, expect) {
            Ok(()) => OpOutcome::Succeeded,
            Err(failure) => OpOutcome::Failed(failure),
        }
    }

    /// Applies `patch` to a private copy of the index while our
    /// [`precondition::IndexLock`] holds the real one, then installs the
    /// copy, as [`Self::write_paths`] does. No other process can write the
    /// index between the check and the install, so the patch never lands on
    /// an index the user did not see (F1 `A1`).
    ///
    /// `HEAD` is checked with the index, both times: a commit elsewhere can
    /// leave the index file as it was, and the patch would then stage a
    /// reversal of that commit. The lock keeps `git commit` out, but not a
    /// process that moves `HEAD` without it (`git update-ref`), so a move
    /// after the last check and before the install goes unseen.
    fn write_patch(&self, patch: &Patch, expect: &Expect) -> Result<(), Failure> {
        let environment = |what: &str, error: std::io::Error| Failure {
            class: ErrorClass::Environment,
            details: format!("{what}: {error}"),
        };
        let mut lock = precondition::IndexLock::acquire(&self.paths, expect)?;
        let scratch = precondition::ScratchDir::for_index(&self.paths)
            .map_err(|error| environment("create private index", error))?;
        let copy = scratch.0.join("index");
        precondition::copy_index(&self.paths, &expect.index, &copy)
            .map_err(|error| environment("copy index", error))?;
        // Same flags both times, as `git add -p` does. `nowarn` keeps CRLF
        // lines from producing whitespace warnings (or errors, when the
        // user's config says `apply.whitespace=error`).
        for check in [true, false] {
            let mut command = self.git.command(&self.paths.workdir);
            command
                .args(GLOBAL_ARGS)
                .args(["apply", "--cached", "--whitespace=nowarn"])
                .envs(self.env.iter().map(|(key, value)| (key, value)))
                .env("GIT_INDEX_FILE", &copy);
            if check {
                command.arg("--check");
            }
            command.arg("-");
            let tag = if check {
                crate::probe::RunTag::StagingPatchCheck
            } else {
                crate::probe::RunTag::StagingPatchApply
            };
            let done = run_child(
                command,
                Some(patch.0.as_bytes().to_vec()),
                None,
                &Control::default(),
                tag,
            )
            .map_err(|error| environment("start git", error))?;
            if !done.success {
                // F1 `A5`: a patch that does not apply on an index someone
                // else changed (a process that ignores `index.lock`, or one
                // that took our lock away) is a collision, not our bug.
                lock.still_expects(&self.paths, expect)?;
                // The copy is the index the user saw, and only git wrote
                // it: a patch that does not fit is one we built wrong.
                return Err(Failure {
                    class: ErrorClass::Bug,
                    details: done.output,
                });
            }
        }
        let (bytes, modified) =
            precondition::read_copy(&copy).map_err(|error| environment("read index", error))?;
        lock.still_expects(&self.paths, expect)?;
        lock.replace(&self.paths.git_dir, &bytes, modified)
    }
}

/// Which two sides a diff compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Index to worktree: what staging works on.
    IndexToWorktree,
    /// `HEAD` to index: what unstaging works on.
    HeadToIndex,
}

/// The two texts of a file diff, as read now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffInputs {
    /// `None`: the file does not exist on that side.
    pub old: Option<String>,
    pub new: Option<String>,
    /// The executable bit of the side that exists (the new side if both).
    pub executable: bool,
    /// The blob id of the new side's bytes, exactly as they are (no
    /// filters), or `None` when the new side does not exist. A discard
    /// carries it as `expect_file` (task 13).
    pub new_blob: Option<Oid>,
    /// The index id the sides were read under; a request built from them
    /// carries it as `based_on`.
    pub based_on: IndexId,
    /// What `HEAD` was then; a stage or unstage carries it too.
    pub head: Head,
}

impl DiffInputs {
    /// What a stage or unstage built from these sides expects on disk.
    pub fn expect(&self) -> Expect {
        Expect {
            head: self.head.clone(),
            index: self.based_on.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputsError {
    /// A file change that cannot be expressed as a line patch.
    NotText(String),
    /// `HEAD` or the index moved while they were read; read again.
    Moved,
    Read(String),
}

/// Reads both sides of `path` for [`Source`].
pub fn load_inputs(
    paths: &RepoPaths,
    path: &RepoPath,
    source: Source,
) -> Result<DiffInputs, InputsError> {
    let read = |error: String| InputsError::Read(error);
    let repo = precondition::open_with_worktree(paths).map_err(read)?;
    let hash_len = repo.object_hash().len_in_bytes();
    let index_path = paths.git_dir.join("index");
    let id = |at: &Path| {
        precondition::index_id(at, hash_len).map_err(|e| InputsError::Read(format!("index: {e}")))
    };
    let head = precondition::read_head(&repo).map_err(read)?;
    let before = id(&index_path)?;

    let index_side = read_index_side(&repo, path)?;
    let (old, new) = match source {
        Source::IndexToWorktree => (index_side.clone(), read_worktree_side(&repo, paths, path)?),
        Source::HeadToIndex => (read_head_side(&repo, path)?, index_side.clone()),
    };

    if id(&index_path)? != before || precondition::read_head(&repo).map_err(read)? != head {
        return Err(InputsError::Moved);
    }
    if let (Some(old), Some(new)) = (&old, &new)
        && old.text == new.text
        && old.executable != new.executable
    {
        let mode = |side: &Side| if side.executable { "100755" } else { "100644" };
        return Err(InputsError::NotText(format!(
            "Mode changed from {} to {}",
            mode(old),
            mode(new)
        )));
    }
    let executable = new
        .as_ref()
        .or(old.as_ref())
        .is_some_and(|side| side.executable);
    let new_blob = new.as_ref().map(|side| side.blob.clone());
    Ok(DiffInputs {
        old: old.map(|side| side.text),
        new: new.map(|side| side.text),
        new_blob,
        executable,
        based_on: before,
        head,
    })
}

#[derive(Clone)]
pub(crate) struct Side {
    pub(crate) text: String,
    executable: bool,
    /// The blob id of the bytes.
    blob: Oid,
}

pub(crate) fn text_of(
    path: &RepoPath,
    bytes: Vec<u8>,
    executable: bool,
    blob: Oid,
) -> Result<Side, InputsError> {
    if bytes.iter().take(8000).any(|b| *b == 0) {
        return Err(InputsError::NotText(format!("{} is binary", path.0)));
    }
    match String::from_utf8(bytes) {
        Ok(text) => Ok(Side {
            text,
            executable,
            blob,
        }),
        Err(_) => Err(InputsError::NotText(format!("{} is not UTF-8", path.0))),
    }
}

fn read_index_side(repo: &gix::Repository, path: &RepoPath) -> Result<Option<Side>, InputsError> {
    use gix::index::entry::{Flags, Mode};
    let read = |e: String| InputsError::Read(e);
    let index = repo
        .index_or_empty()
        .map_err(|e| read(format!("read index: {e}")))?;
    let Some(entry) = index.entry_by_path(path.0.as_str().into()) else {
        return Ok(None);
    };
    if entry.flags.contains(Flags::INTENT_TO_ADD) {
        return Err(InputsError::NotText(format!("{} is intent-to-add", path.0)));
    }
    let executable = match entry.mode {
        Mode::FILE => false,
        Mode::FILE_EXECUTABLE => true,
        _ => {
            return Err(InputsError::NotText(format!(
                "{} is not a regular file",
                path.0
            )));
        }
    };
    let blob = repo
        .find_object(entry.id)
        .map_err(|e| read(format!("read blob: {e}")))?;
    let id = precondition::oid(&entry.id).map_err(read)?;
    text_of(path, blob.data.clone(), executable, id).map(Some)
}

fn read_head_side(repo: &gix::Repository, path: &RepoPath) -> Result<Option<Side>, InputsError> {
    use gix::object::tree::EntryKind;
    let read = |e: String| InputsError::Read(e);
    let Ok(commit) = repo.head_commit() else {
        return Ok(None); // unborn: nothing in HEAD
    };
    let tree = commit.tree().map_err(|e| read(format!("read tree: {e}")))?;
    let Some(entry) = tree
        .lookup_entry_by_path(path.0.as_str())
        .map_err(|e| read(format!("look up {}: {e}", path.0)))?
    else {
        return Ok(None);
    };
    let executable = match entry.mode().kind() {
        EntryKind::Blob => false,
        EntryKind::BlobExecutable => true,
        _ => {
            return Err(InputsError::NotText(format!(
                "{} is not a regular file",
                path.0
            )));
        }
    };
    let object = entry
        .object()
        .map_err(|e| read(format!("read blob: {e}")))?;
    let id = precondition::oid(&object.id).map_err(read)?;
    text_of(path, object.data.clone(), executable, id).map(Some)
}

/// The blob id of `bytes`, as the system tool's `hash-object --no-filters`
/// gives it.
pub fn blob_id(hash: gix::hash::Kind, bytes: &[u8]) -> Result<Oid, String> {
    let id = gix::objs::compute_hash(hash, gix::object::Kind::Blob, bytes)
        .map_err(|error| format!("hash: {error}"))?;
    precondition::oid(&id)
}

/// The worktree file's text as `git add` would store it: through the repo's
/// filters (`core.autocrlf`, `.gitattributes` `text` and `eol`), so a CRLF
/// checkout of an LF blob is the same text as the index and only real edits
/// differ. The blob id is that of the raw file bytes.
fn read_worktree_side(
    repo: &gix::Repository,
    paths: &RepoPaths,
    path: &RepoPath,
) -> Result<Option<Side>, InputsError> {
    let full = paths.workdir.join(&path.0);
    let metadata = match fs::symlink_metadata(&full) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(InputsError::Read(format!("{}: {error}", path.0))),
    };
    if !metadata.is_file() {
        return Err(InputsError::NotText(format!(
            "{} is not a regular file",
            path.0
        )));
    }
    let raw = fs::read(&full).map_err(|error| InputsError::Read(format!("{}: {error}", path.0)))?;
    // The id is of the file's own bytes: discard and its undo compare those
    // exactly. Only the text for the diff goes through the filters.
    let blob = blob_id(repo.object_hash(), &raw).map_err(InputsError::Read)?;
    // P10: an un-smudged Git LFS pointer file is already in clean wire form;
    // avoid failing if `filter.lfs.clean` is configured when `git-lfs` is not
    // installed.
    if invoke_core::parse_lfs_pointer(&raw).is_some() {
        return text_of(path, raw, is_executable(&metadata), blob).map(Some);
    }
    let lfs_tracked = repo
        .index_or_empty()
        .ok()
        .is_some_and(|idx| crate::advanced::is_path_lfs_tracked(repo, &idx, path));
    let bytes = match filter_to_git(repo, path, raw.clone()) {
        Ok(converted) => {
            // If `.gitattributes` marks this path `filter=lfs` but no LFS clean
            // filter transformed it into a pointer, refuse rather than letting
            // patch staging write raw bytes into the index as a normal blob.
            if lfs_tracked && invoke_core::parse_lfs_pointer(&converted).is_none() {
                return Err(InputsError::NotText(format!(
                    "{} is tracked by Git LFS, but the Git LFS clean filter is unavailable (is `git-lfs` installed?). Cannot stage raw content as a normal Git blob",
                    path.0
                )));
            }
            converted
        }
        Err(error) => {
            if lfs_tracked {
                return Err(InputsError::NotText(format!(
                    "{} is tracked by Git LFS, but the Git LFS clean filter failed (is `git-lfs` installed?). Cannot stage raw content as a normal Git blob",
                    path.0
                )));
            }
            if raw.iter().take(8000).any(|b| *b == 0) {
                return Err(InputsError::NotText(format!("{} is binary", path.0)));
            }
            return Err(error);
        }
    };
    text_of(path, bytes, is_executable(&metadata), blob).map(Some)
}

/// Runs `bytes` through the repo's to-git filters, as `git add` does.
fn filter_to_git(
    repo: &gix::Repository,
    path: &RepoPath,
    bytes: Vec<u8>,
) -> Result<Vec<u8>, InputsError> {
    use std::io::Read;
    let read = |what: &str, error: &dyn std::fmt::Display| {
        InputsError::Read(format!("{what} {}: {error}", path.0))
    };
    let (mut pipeline, index) = repo
        .filter_pipeline(None)
        .map_err(|e| read("prepare filters for", &e))?;
    let state: &gix::index::State = match &index {
        gix::worktree::IndexPersistedOrInMemory::Persisted(file) => file,
        gix::worktree::IndexPersistedOrInMemory::InMemory(file) => file,
    };
    let mut outcome = pipeline
        .convert_to_git(&bytes[..], Path::new(&path.0), state)
        .map_err(|e| read("filter", &e))?;
    let mut converted = Vec::with_capacity(bytes.len());
    outcome
        .read_to_end(&mut converted)
        .map_err(|e| read("read filtered", &e))?;
    Ok(converted)
}

#[cfg(unix)]
fn is_executable(metadata: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o111 != 0
}

/// Windows has no executable bit; git records files as `100644` there.
#[cfg(not(unix))]
fn is_executable(_: &fs::Metadata) -> bool {
    false
}
