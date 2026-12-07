//! `Command::ReadState`: a fresh read of everything in [`DiskState`] that
//! lives in `.git`, through gix and plain file reads (never the git CLI,
//! never `index.lock`). The decisions are the core's; this only gathers.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use invoke_core::detect::{ApplyDir, Markers, RebaseFiles, detect_phase};
use invoke_core::message;
use invoke_core::{
    BranchName, Command, ConflictKind, Conflicts, DiskState, ErrorClass, Event, Failure, LockState,
    Oid, Phase, ReadId, RefName, RefsSnapshot, RepoPath, StashEntry, TagName, Tracking, Upstream,
};

use crate::precondition::{self, RepoPaths};
use crate::resolve_undo;
use crate::status::read_status;

/// Runs a `ReadState` command and returns the event that answers it. Other
/// commands are not reads and give `None`. The scope is ignored: every read
/// is a whole [`DiskState`] (the core replaces its snapshot wholesale).
pub fn execute(paths: &RepoPaths, command: &Command) -> Option<Event> {
    match command {
        Command::ReadState { read, .. } => Some(read_event(paths, *read)),
        _ => None,
    }
}

/// `StateRead` on success, `ReadFailed` otherwise.
pub fn read_event(paths: &RepoPaths, read: ReadId) -> Event {
    match read_state(paths) {
        Ok(disk) => Event::StateRead { read, disk },
        Err(failure) => Event::ReadFailed { read, failure },
    }
}

/// Reads head, phase (with conflicts), index id, refs and lock from disk.
/// `status` is the sorted status list (task 11).
pub fn read_state(paths: &RepoPaths) -> Result<DiskState, Failure> {
    let fail = |details: String| Failure {
        class: ErrorClass::Bug,
        details,
    };
    let repo = precondition::open(paths).map_err(fail)?;
    let head = precondition::read_head(&repo).map_err(fail)?;
    let index_path = paths.git_dir.join("index");
    let index = precondition::index_id(&index_path, repo.object_hash().len_in_bytes())
        .map_err(|error| fail(format!("read index: {error}")))?;
    let markers = read_markers(&paths.git_dir);
    // Task 23: the resolved files are only looked up while a phase that can
    // carry conflicts is in progress (not while clean or bisecting).
    let in_progress = detect_phase(&markers, Conflicts::default())
        .conflicts()
        .is_some();
    let conflicts = read_conflicts(&repo, &index_path, in_progress).map_err(fail)?;
    let phase = detect_phase(&markers, conflicts);
    let refs = read_refs(&repo).map_err(fail)?;
    let worktree = precondition::open_with_worktree(paths).map_err(fail)?;
    let (worktree, status) = match read_status(&worktree) {
        Ok(status) => (worktree, status),
        Err(first_err) => {
            if let Ok(fallback) = precondition::open_with_worktree_without_lfs_filter(paths)
                && let Ok(status) = read_status(&fallback)
            {
                (fallback, status)
            } else {
                return Err(fail(first_err));
            }
        }
    };
    let stashes = read_stashes(&repo).map_err(fail)?;
    let advanced = crate::advanced::read_advanced(&repo, &worktree, paths, &status);
    probe_emit!(crate::probe::ShellStep::ReadHeadIndex);
    let locked = paths.git_dir.join("index.lock").exists();
    probe_emit!(crate::probe::ShellStep::ReadLock { locked });
    let lock = if locked {
        LockState::HeldByOther
    } else {
        LockState::Free
    };
    Ok(DiskState {
        head,
        phase,
        index,
        status,
        refs,
        stashes,
        lock,
        advanced,
    })
}

/// Task 14: the message of the commit `HEAD` is on, cleaned, as the amend
/// editor's starting text. `None` on an unborn branch (nothing to amend).
/// Read through gix; takes no lock.
pub fn head_message(paths: &RepoPaths) -> Result<Option<String>, Failure> {
    let fail = |details: String| Failure {
        class: ErrorClass::Bug,
        details,
    };
    let repo = precondition::open(paths).map_err(fail)?;
    if repo
        .head()
        .map_err(|error| fail(format!("read HEAD: {error}")))?
        .is_unborn()
    {
        return Ok(None);
    }
    let commit = repo
        .head_commit()
        .map_err(|error| fail(format!("read the HEAD commit: {error}")))?;
    let raw = commit
        .message_raw()
        .map_err(|error| fail(format!("read the HEAD commit message: {error}")))?;
    Ok(Some(message::normalize(&String::from_utf8_lossy(raw))))
}

/// Task 14: the message git prepared for the merge in progress
/// (`MERGE_MSG`), without the `#` lines it adds as instructions, as the
/// starting text for concluding the merge. `None` when there is none.
pub fn merge_message(paths: &RepoPaths) -> Result<Option<String>, Failure> {
    match fs::read(paths.git_dir.join("MERGE_MSG")) {
        Ok(bytes) => Ok(Some(message::strip_comment_lines(
            &String::from_utf8_lossy(&bytes),
        ))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Failure {
            class: ErrorClass::Bug,
            details: format!("read MERGE_MSG: {error}"),
        }),
    }
}

/// Which markers exist in the worktree's own git dir, with their counters.
/// Reads only; the core decides what they mean (`detect_phase`).
pub(crate) fn read_markers(git_dir: &Path) -> Markers {
    let rebase = |dir: &str, step: &str, total: &str| {
        let dir = git_dir.join(dir);
        dir.is_dir().then(|| RebaseFiles {
            step: fs::read_to_string(dir.join(step)).ok(),
            total: fs::read_to_string(dir.join(total)).ok(),
            edit: dir.join("amend").is_file(),
            message: dir.join("message").is_file(),
            origin: rebase_origin(&dir),
        })
    };
    Markers {
        rebase_merge: rebase("rebase-merge", "msgnum", "end"),
        rebase_apply: rebase("rebase-apply", "next", "last").map(|files| ApplyDir {
            files,
            applying: git_dir.join("rebase-apply").join("applying").is_file(),
        }),
        merge_head: git_dir.join("MERGE_HEAD").exists(),
        cherry_pick_head: git_dir.join("CHERRY_PICK_HEAD").exists(),
        revert_head: git_dir.join("REVERT_HEAD").exists(),
        // Bytes, not `read_to_string`: subjects follow `i18n.commitEncoding`
        // and may not be UTF-8, while the verbs core parses are ASCII.
        sequencer_todo: fs::read(git_dir.join("sequencer").join("todo"))
            .ok()
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned()),
        bisect: git_dir.join("BISECT_START").exists() || git_dir.join("BISECT_LOG").exists(),
    }
}

fn rebase_origin(dir: &Path) -> Option<invoke_core::RebaseOrigin> {
    let tip = Oid::from_hex(fs::read_to_string(dir.join("orig-head")).ok()?.trim()).ok()?;
    let head = fs::read_to_string(dir.join("head-name")).ok()?;
    let branch = match head.trim() {
        "detached HEAD" => None,
        name => Some(BranchName::parse(name.strip_prefix("refs/heads/")?).ok()?),
    };
    Some(invoke_core::RebaseOrigin { branch, tip })
}

/// The conflicted files (task 23). Paths with an index entry at stage 1, 2
/// or 3 are Unresolved, and the stages present give the kind. Paths git
/// remembers as resolved (the index's resolve-undo record) are Resolved. The
/// record is read only while something is in progress: with nothing paused
/// the core drops the list anyway.
fn read_conflicts(
    repo: &gix::Repository,
    index_path: &Path,
    in_progress: bool,
) -> Result<Conflicts, String> {
    if !index_path.exists() {
        return Ok(Conflicts::default());
    }
    let index = repo
        .open_index()
        .map_err(|error| format!("read index entries: {error}"))?;
    // Per path: which of stages 1, 2 and 3 exist.
    let mut stages: BTreeMap<RepoPath, [bool; 3]> = BTreeMap::new();
    for entry in index.entries() {
        let stage = entry.stage_raw();
        if stage == 0 {
            continue;
        }
        let seen = stages
            .entry(RepoPath(entry.path(&index).to_string()))
            .or_default();
        if let Some(slot) = seen.get_mut(usize::try_from(stage - 1).unwrap_or(usize::MAX)) {
            *slot = true;
        }
    }
    let unresolved = stages
        .into_iter()
        .filter_map(|(path, [base, ours, theirs])| {
            ConflictKind::from_stages(base, ours, theirs).map(|kind| (path, kind))
        });
    let resolved = if in_progress {
        let bytes = fs::read(index_path).map_err(|error| format!("read index: {error}"))?;
        resolve_undo::resolved_paths(&bytes, repo.object_hash().len_in_bytes())
    } else {
        Vec::new()
    };
    Ok(Conflicts::from_parts(
        unresolved,
        resolved.into_iter().map(RepoPath),
    ))
}

/// The stash list: the reflog of `refs/stash`, newest first, so index 0 is
/// `stash@{0}`. Read through gix, never `git stash list`.
///
/// The log is read forward and reversed: the reverse reader works through a
/// fixed window that a long message could cut.
pub(crate) fn read_stashes(repo: &gix::Repository) -> Result<Vec<StashEntry>, String> {
    let Some(reference) = repo
        .try_find_reference("refs/stash")
        .map_err(|error| format!("read refs/stash: {error}"))?
    else {
        return Ok(Vec::new());
    };
    let mut log = reference.log_iter();
    let lines = log
        .all()
        .map_err(|error| format!("read stash reflog: {error}"))?;
    let mut entries = Vec::new();
    for line in lines.into_iter().flatten() {
        let line = line.map_err(|error| format!("parse stash reflog: {error}"))?;
        let id = Oid::from_hex(&line.new_oid.to_string())
            .map_err(|error| format!("stash reflog id: {error:?}"))?;
        entries.push(StashEntry {
            id,
            message: line.message.to_string(),
        });
    }
    entries.reverse();
    Ok(entries)
}

/// Every ref under `refs/`, loose and packed, with the object it names.
/// Symbolic refs (such as `refs/remotes/origin/HEAD`) give their target's id;
/// a dangling one is left out.
fn read_refs(repo: &gix::Repository) -> Result<RefsSnapshot, String> {
    let platform = repo
        .references()
        .map_err(|error| format!("read refs: {error}"))?;
    let all = platform
        .all()
        .map_err(|error| format!("read refs: {error}"))?;
    let mut refs = BTreeMap::new();
    for reference in all {
        let mut reference = reference.map_err(|error| format!("read ref: {error}"))?;
        let name = reference.name().as_bstr().to_string();
        let id = match reference.try_id() {
            Some(id) => id.detach(),
            None => match reference.peel_to_id() {
                Ok(id) => id.detach(),
                Err(_) => continue,
            },
        };
        refs.insert(RefName(name), precondition::oid(&id)?);
    }
    let upstreams = read_upstreams(repo, &refs)?;
    let peeled_tags = read_peeled_tags(repo, &refs)?;
    Ok(RefsSnapshot {
        refs,
        upstreams,
        peeled_tags,
    })
}

/// P3: for each annotated tag (a tag ref that names a tag object, not a
/// commit), the commit it finally names. Lightweight tags are left out.
fn read_peeled_tags(
    repo: &gix::Repository,
    refs: &BTreeMap<RefName, Oid>,
) -> Result<BTreeMap<TagName, Oid>, String> {
    let mut peeled = BTreeMap::new();
    for (name, tip) in refs {
        let Some(short) = name.0.strip_prefix("refs/tags/") else {
            continue;
        };
        let id = gix::ObjectId::from_hex(tip.as_hex().as_bytes())
            .map_err(|error| format!("{name:?}: {error}"))?;
        let object = repo
            .find_object(id)
            .map_err(|error| format!("read tag {short}: {error}"))?;
        if object.kind != gix::object::Kind::Tag {
            continue;
        }
        // Annotated tags may point to a blob or tree (e.g. a PGP key tag);
        // only commit targets are recorded for graph badges.
        let Ok(target) = object.peel_to_kind(gix::object::Kind::Commit) else {
            continue;
        };
        peeled.insert(
            TagName(short.to_owned()),
            precondition::oid(&target.id().detach())?,
        );
    }
    Ok(peeled)
}

/// Each local branch's configured upstream and how far apart the two are.
/// Branches without one are left out. The counts are commits only on the
/// branch (ahead) and only on the upstream (behind).
fn read_upstreams(
    repo: &gix::Repository,
    refs: &BTreeMap<RefName, invoke_core::Oid>,
) -> Result<BTreeMap<BranchName, Upstream>, String> {
    let mut upstreams = BTreeMap::new();
    for (name, tip) in refs {
        let Some(short) = name.0.strip_prefix("refs/heads/") else {
            continue;
        };
        let Ok(full) = gix::refs::FullName::try_from(name.0.as_str()) else {
            continue;
        };
        let Some(Ok(tracking)) =
            repo.branch_remote_tracking_ref_name(full.as_ref(), gix::remote::Direction::Fetch)
        else {
            continue;
        };
        let upstream_ref = RefName(tracking.as_bstr().to_string());
        let counts = match refs.get(&upstream_ref) {
            None => Tracking::Gone,
            Some(up) => {
                let tip = gix::ObjectId::from_hex(tip.as_hex().as_bytes())
                    .map_err(|error| format!("{name:?}: {error}"))?;
                let up = gix::ObjectId::from_hex(up.as_hex().as_bytes())
                    .map_err(|error| format!("{upstream_ref:?}: {error}"))?;
                Tracking::Apart {
                    ahead: count_only_on(repo, tip, up)?,
                    behind: count_only_on(repo, up, tip)?,
                }
            }
        };
        upstreams.insert(
            BranchName(short.to_owned()),
            Upstream {
                name: upstream_ref,
                tracking: counts,
            },
        );
    }
    Ok(upstreams)
}

/// Commits reachable from `tip` but not from `other`.
fn count_only_on(
    repo: &gix::Repository,
    tip: gix::ObjectId,
    other: gix::ObjectId,
) -> Result<u32, String> {
    if tip == other {
        return Ok(0);
    }
    let walk = repo
        .rev_walk([tip])
        .with_hidden([other])
        .all()
        .map_err(|error| format!("walk history: {error}"))?;
    let mut count = 0u32;
    for commit in walk {
        commit.map_err(|error| format!("walk history: {error}"))?;
        count = count.saturating_add(1);
    }
    Ok(count)
}

/// P9: configured git remotes (name + fetch URL), read through `gix` without
/// touching `index.lock`. Sorted by name so the UI order is deterministic.
pub fn read_remotes(
    paths: &RepoPaths,
) -> Result<Vec<invoke_core::forge::ConfiguredRemote>, String> {
    let repo = precondition::open(paths)?;
    let mut names: Vec<String> = repo
        .remote_names()
        .into_iter()
        .map(|name| name.to_string())
        .collect();
    names.sort();
    names.dedup();
    let mut remotes = Vec::new();
    for name in names {
        let Ok(remote) = repo.find_remote(name.as_str()) else {
            continue;
        };
        let url = remote
            .url(gix::remote::Direction::Fetch)
            .or_else(|| remote.url(gix::remote::Direction::Push))
            .map(|u| u.to_bstring().to_string());
        if let Some(url) = url
            && !url.trim().is_empty()
        {
            remotes.push(invoke_core::forge::ConfiguredRemote { name, url });
        }
    }
    Ok(remotes)
}

/// P9: reads `branch.<name>.remote` and `branch.<name>.merge` directly from
/// git config via `gix` (no lock), so remotes with `/` in their name and
/// custom fetch refspecs resolve to the exact remote and server branch name.
pub fn read_branch_upstream(
    paths: &RepoPaths,
    branch: &str,
) -> Option<invoke_core::forge::BranchUpstream> {
    let repo = precondition::open(paths).ok()?;
    let cfg = repo.config_snapshot();
    let remote = cfg
        .string_by("branch", Some(branch.into()), "remote")?
        .to_string();
    let merge = cfg
        .string_by("branch", Some(branch.into()), "merge")?
        .to_string();
    let remote_branch = merge.strip_prefix("refs/heads/").unwrap_or(&merge);
    if remote.is_empty() || remote_branch.is_empty() {
        return None;
    }
    Some(invoke_core::forge::BranchUpstream {
        remote,
        branch: remote_branch.to_owned(),
    })
}

/// Lightweight read-only summary of a repository for the welcome screen.
/// Uses `gix` and plain file reads only (never `index.lock`, never the git CLI).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoProbe {
    /// Current branch name, `Detached HEAD at <short>`, or `<branch> (unborn)`.
    pub branch: String,
    /// Commits ahead of the current branch's configured upstream.
    pub ahead: u32,
    /// Commits behind the current branch's configured upstream.
    pub behind: u32,
    /// Number of files with staged, unstaged, or untracked changes.
    pub changed: usize,
    /// Active paused operation (`Rebasing 3/7`, `Merging`, …), or `None` when clean.
    pub phase: Option<String>,
}

/// Probes a repository folder without taking any lock or spawning `git`.
/// Returns `None` if the folder no longer exists or is not a valid repository.
pub fn probe_repo(workdir: &Path) -> Option<RepoProbe> {
    let discovered = crate::discover(workdir).ok()?;
    let paths = &discovered.paths;
    let repo = precondition::open(paths).ok()?;
    let head = precondition::read_head(&repo).ok()?;

    let (branch, ahead, behind) = match &head {
        invoke_core::Head::Branch { name, oid } => {
            let (ahead, behind) = current_branch_divergence(&repo, &name.0, oid);
            (name.0.clone(), ahead, behind)
        }
        invoke_core::Head::Detached(oid) => {
            let hex = oid.as_hex();
            let short = &hex[..7.min(hex.len())];
            (format!("Detached HEAD at {short}"), 0, 0)
        }
        invoke_core::Head::Unborn(name) => (format!("{} (no commits yet)", name.0), 0, 0),
    };

    let markers = read_markers(&paths.git_dir);
    let phase = match detect_phase(&markers, Conflicts::default()) {
        Phase::Clean => None,
        Phase::Bisecting => Some("Bisecting".to_owned()),
        Phase::Merging { .. } => Some("Merging".to_owned()),
        Phase::Rebasing { step, total, .. } => Some(format!("Rebasing {step}/{total}")),
        Phase::Applying { step, total, .. } => Some(format!("Applying patches {step}/{total}")),
        Phase::CherryPicking { sequence, .. } => Some(sequence_label("Cherry-picking", sequence)),
        Phase::Reverting { sequence, .. } => Some(sequence_label("Reverting", sequence)),
    };

    let changed = precondition::open_with_worktree(paths)
        .ok()
        .and_then(|worktree| {
            read_status(&worktree).ok().or_else(|| {
                precondition::open_with_worktree_without_lfs_filter(paths)
                    .ok()
                    .and_then(|fallback| read_status(&fallback).ok())
            })
        })
        .map_or(0, |status| status.entries.len());

    Some(RepoProbe {
        branch,
        ahead,
        behind,
        changed,
        phase,
    })
}

/// The probe's label for a cherry-pick or revert, with what is left of a
/// multi-commit sequence.
fn sequence_label(verb: &str, sequence: Option<invoke_core::Sequence>) -> String {
    match sequence {
        Some(sequence) => format!("{verb} ({} left)", sequence.remaining),
        None => verb.to_owned(),
    }
}

fn current_branch_divergence(repo: &gix::Repository, branch: &str, head_oid: &Oid) -> (u32, u32) {
    let ref_name = format!("refs/heads/{branch}");
    let Ok(full) = gix::refs::FullName::try_from(ref_name.as_str()) else {
        return (0, 0);
    };
    let Some(Ok(tracking)) =
        repo.branch_remote_tracking_ref_name(full.as_ref(), gix::remote::Direction::Fetch)
    else {
        return (0, 0);
    };
    let Ok(Some(mut upstream_ref)) = repo.try_find_reference(tracking.as_bstr()) else {
        return (0, 0);
    };
    let Ok(up_id) = upstream_ref.peel_to_id() else {
        return (0, 0);
    };
    let Ok(tip_id) = gix::ObjectId::from_hex(head_oid.as_hex().as_bytes()) else {
        return (0, 0);
    };
    let up_id = up_id.detach();
    let ahead = count_only_on(repo, tip_id, up_id).unwrap_or(0);
    let behind = count_only_on(repo, up_id, tip_id).unwrap_or(0);
    (ahead, behind)
}

#[cfg(test)]
mod probe_tests {
    use std::process::Command;

    use super::*;

    #[test]
    fn probe_repo_reports_branch_and_changed_files() {
        let unique = format!(
            "invoke-git-probe-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let dir = std::env::temp_dir().join(unique);
        fs::create_dir_all(&dir).unwrap();

        let run = |args: &[&str]| {
            let status = Command::new("git")
                .current_dir(&dir)
                .args(args)
                .env("GIT_AUTHOR_NAME", "Test")
                .env("GIT_AUTHOR_EMAIL", "test@example.com")
                .env("GIT_COMMITTER_NAME", "Test")
                .env("GIT_COMMITTER_EMAIL", "test@example.com")
                .status()
                .expect("git installed");
            assert!(status.success(), "git {args:?} failed");
        };

        run(&["init", "-b", "main"]);
        fs::write(dir.join("README.md"), "hello\n").unwrap();
        run(&["add", "README.md"]);
        run(&["commit", "-m", "initial"]);

        let clean = probe_repo(&dir).expect("probe clean repo");
        assert_eq!(clean.branch, "main");
        assert_eq!(clean.changed, 0);
        assert_eq!(clean.phase, None);

        fs::write(dir.join("README.md"), "hello world\n").unwrap();
        let dirty = probe_repo(&dir).expect("probe dirty repo");
        assert_eq!(dirty.changed, 1);

        let _ = fs::remove_dir_all(&dir);
    }
}
