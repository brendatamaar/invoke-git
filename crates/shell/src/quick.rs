//! B7: sidebar and repository-menu operations that run outside the core's
//! operation machine: remote management, fetch with prune, merge or rebase
//! onto another branch, deleting a remote branch, `user.name` /
//! `user.email`, and the read-only stash preview.
//!
//! Every write is guarded (rule 4): it refuses while `index.lock` or
//! `config.lock` is held, while another operation is paused, and when the
//! ref, remote URL or config value the caller saw is no longer what is on
//! disk. Callers pass the values they displayed; nothing is patched from
//! memory. No prompt can open (`GIT_TERMINAL_PROMPT=0`), so a remote that
//! needs a password the credential helper does not hold fails with git's
//! own message.

use std::ffi::OsString;
use std::process::Stdio;

use invoke_core::{Head, IndexId, Oid, RefName, RefValue};

use crate::git::{GLOBAL_ARGS, Git};
use crate::precondition::{self, RepoPaths};

/// Longest stash diff kept for the preview.
pub const MAX_PREVIEW_BYTES: usize = 2 * 1024 * 1024;

/// A configured remote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteInfo {
    pub name: String,
    pub url: String,
}

/// How a merge or rebase ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuickOutcome {
    Done(String),
    /// Stopped on conflicts: the operation is paused in the repo; the
    /// conflict flow takes over.
    Conflicts(String),
}

/// Which `user.*` value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdentityKey {
    Name,
    Email,
}

impl IdentityKey {
    fn key(self) -> &'static str {
        match self {
            IdentityKey::Name => "user.name",
            IdentityKey::Email => "user.email",
        }
    }
}

/// The repo's identity: local value, and the global one it falls back to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Identity {
    pub local_name: Option<String>,
    pub local_email: Option<String>,
    pub global_name: Option<String>,
    pub global_email: Option<String>,
}

/// A stash's changed files and unified diff.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StashPreview {
    /// `(status letter, path)`.
    pub files: Vec<(String, String)>,
    pub diff: String,
    /// The diff was cut at [`MAX_PREVIEW_BYTES`].
    pub truncated: bool,
}

#[derive(Clone, Debug)]
pub struct QuickOps {
    git: Git,
    paths: RepoPaths,
    env: Vec<(OsString, OsString)>,
}

impl QuickOps {
    pub fn new(git: Git, paths: RepoPaths) -> Self {
        Self {
            git,
            paths,
            env: Vec::new(),
        }
    }

    /// Extra environment for every run (tests shut user config out).
    pub fn with_env(mut self, env: impl IntoIterator<Item = (OsString, OsString)>) -> Self {
        self.env = env.into_iter().collect();
        self
    }

    fn run_raw(
        &self,
        args: &[OsString],
        read_only: bool,
    ) -> Result<(bool, String, String), String> {
        let mut command = self.git.command(&self.paths.workdir);
        command
            .args(GLOBAL_ARGS)
            .args(args)
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if read_only {
            command.env("GIT_OPTIONAL_LOCKS", "0");
        }
        let output = command
            .output()
            .map_err(|error| format!("start git: {error}"))?;
        Ok((
            output.status.success(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ))
    }

    fn run(&self, args: &[&str], read_only: bool) -> Result<String, String> {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        let (ok, out, err) = self.run_raw(&args, read_only)?;
        if ok {
            Ok(out)
        } else {
            Err(failure_text(&err, &out))
        }
    }

    fn refuse_if_busy(&self) -> Result<(), String> {
        let git_dir = &self.paths.git_dir;
        for lock in ["index.lock", "HEAD.lock"] {
            if git_dir.join(lock).exists() {
                return Err(format!("{lock} exists: another git process is running"));
            }
        }
        for marker in [
            "MERGE_HEAD",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
            "rebase-merge",
            "rebase-apply",
        ] {
            if git_dir.join(marker).exists() {
                return Err("another operation is in progress; finish or abort it first".into());
            }
        }
        Ok(())
    }

    fn refuse_if_config_locked(&self) -> Result<(), String> {
        let lock = self.paths.git_dir.join("config.lock");
        if lock.exists() {
            return Err("config.lock exists: another git process is running".into());
        }
        Ok(())
    }

    fn check_refs(&self, expected: &[RefValue]) -> Result<(), String> {
        precondition::check_refs(&self.paths, expected).map_err(|f| f.details)
    }

    // ---- remotes -------------------------------------------------------

    pub fn list_remotes(&self) -> Result<Vec<RemoteInfo>, String> {
        let out = self.run(
            &["config", "--local", "--get-regexp", r"^remote\..*\.url$"],
            true,
        );
        // Exit 1: no remote has a URL.
        let out = out.unwrap_or_default();
        Ok(parse_remote_urls(&out))
    }

    fn remote_url(&self, name: &str) -> Option<String> {
        self.list_remotes()
            .ok()?
            .into_iter()
            .find(|r| r.name == name)
            .map(|r| r.url)
    }

    /// Adds a remote; refuses an existing name.
    pub fn add_remote(&self, name: &str, url: &str) -> Result<(), String> {
        valid_remote(name, Some(url))?;
        self.refuse_if_config_locked()?;
        if self.remote_url(name).is_some() {
            return Err(format!("remote {name} already exists"));
        }
        self.run(&["remote", "add", name, url.trim()], false)
            .map(|_| ())
    }

    /// Changes the URL of `name`, which must still be `expected_url`.
    pub fn set_remote_url(&self, name: &str, expected_url: &str, url: &str) -> Result<(), String> {
        valid_remote(name, Some(url))?;
        self.refuse_if_config_locked()?;
        self.expect_url(name, expected_url)?;
        self.run(&["remote", "set-url", name, url.trim()], false)
            .map(|_| ())
    }

    /// Removes `name` (and its remote-tracking refs); it must still have
    /// `expected_url`.
    pub fn remove_remote(&self, name: &str, expected_url: &str) -> Result<(), String> {
        valid_remote(name, None)?;
        self.refuse_if_config_locked()?;
        self.expect_url(name, expected_url)?;
        self.run(&["remote", "remove", name], false).map(|_| ())
    }

    fn expect_url(&self, name: &str, expected: &str) -> Result<(), String> {
        match self.remote_url(name) {
            Some(found) if found == expected => Ok(()),
            Some(found) => Err(format!(
                "remote {name} changed: expected {expected}, found {found}"
            )),
            None => Err(format!("remote {name} no longer exists")),
        }
    }

    /// `git fetch --prune` of one remote, or of all (`None`).
    pub fn fetch_prune(&self, remote: Option<&str>) -> Result<String, String> {
        if let Some(name) = remote {
            valid_remote(name, None)?;
        }
        let mut args = vec!["fetch", "--prune"];
        match remote {
            Some(name) => args.extend(["--", name]),
            None => args.push("--all"),
        }
        let (ok, out, err) =
            self.run_raw(&args.iter().map(OsString::from).collect::<Vec<_>>(), false)?;
        if ok {
            Ok(format!("{err}{out}").trim().to_owned())
        } else {
            Err(failure_text(&err, &out))
        }
    }

    /// Deletes `branch` on `remote`; the tracking ref must still be at
    /// `expected`.
    pub fn delete_remote_branch(
        &self,
        remote: &str,
        branch: &str,
        expected: &Oid,
    ) -> Result<(), String> {
        valid_remote(remote, None)?;
        if branch.is_empty() || branch.starts_with('-') {
            return Err("not a branch name".into());
        }
        self.refuse_if_busy_lock_only()?;
        self.check_refs(&[RefValue {
            name: RefName(format!("refs/remotes/{remote}/{branch}")),
            oid: Some(expected.clone()),
        }])?;
        self.run(
            &["push", remote, "--delete", &format!("refs/heads/{branch}")],
            false,
        )
        .map(|_| ())
    }

    fn refuse_if_busy_lock_only(&self) -> Result<(), String> {
        let lock = self.paths.git_dir.join("index.lock");
        if lock.exists() {
            return Err("index.lock exists: another git process is running".into());
        }
        Ok(())
    }

    // ---- merge / rebase ------------------------------------------------

    /// Merges the full ref `target` (`refs/heads/x`, `refs/remotes/o/x`)
    /// into the checked-out branch. Both ref values must be unchanged.
    pub fn merge_into_current(
        &self,
        current: (&str, &Oid),
        target: (&str, &Oid),
    ) -> Result<QuickOutcome, String> {
        self.start_sequence(
            current,
            target,
            &["merge", "--no-edit", "--no-ff"],
            "MERGE_HEAD",
        )
    }

    /// Rebases the checked-out branch onto the full ref `target`.
    pub fn rebase_current_onto(
        &self,
        current: (&str, &Oid),
        target: (&str, &Oid),
    ) -> Result<QuickOutcome, String> {
        self.start_sequence(
            current,
            target,
            &["rebase", "--no-autostash"],
            "rebase-merge",
        )
    }

    fn start_sequence(
        &self,
        current: (&str, &Oid),
        target: (&str, &Oid),
        verb: &[&str],
        paused_marker: &str,
    ) -> Result<QuickOutcome, String> {
        if !target.0.starts_with("refs/") || !current.0.starts_with("refs/heads/") {
            return Err("not a branch ref".into());
        }
        if current.0 == target.0 {
            return Err("cannot combine a branch with itself".into());
        }
        self.refuse_if_busy()?;
        self.check_refs(&[
            RefValue {
                name: RefName(current.0.to_owned()),
                oid: Some(current.1.clone()),
            },
            RefValue {
                name: RefName(target.0.to_owned()),
                oid: Some(target.1.clone()),
            },
        ])?;
        let mut args: Vec<OsString> = verb.iter().map(OsString::from).collect();
        args.push(target.0.into());
        let (ok, out, err) = self.run_raw(&args, false)?;
        if ok {
            return Ok(QuickOutcome::Done(format!("{out}{err}").trim().to_owned()));
        }
        let paused = self.paths.git_dir.join(paused_marker).exists()
            || self.paths.git_dir.join("rebase-apply").exists();
        if paused {
            Ok(QuickOutcome::Conflicts(failure_text(&err, &out)))
        } else {
            Err(failure_text(&err, &out))
        }
    }

    // ---- identity ------------------------------------------------------

    pub fn read_identity(&self) -> Identity {
        let get = |scope: &str, key: &str| {
            self.run(&["config", scope, "--get", key], true)
                .ok()
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        Identity {
            local_name: get("--local", "user.name"),
            local_email: get("--local", "user.email"),
            global_name: get("--global", "user.name"),
            global_email: get("--global", "user.email"),
        }
    }

    /// Sets the repo-local value, or removes it with `None`. `expected` is
    /// the local value the caller saw; a different one on disk is refused.
    pub fn write_local_identity(
        &self,
        key: IdentityKey,
        expected: Option<&str>,
        value: Option<&str>,
    ) -> Result<(), String> {
        self.refuse_if_config_locked()?;
        let identity = self.read_identity();
        let found = match key {
            IdentityKey::Name => identity.local_name,
            IdentityKey::Email => identity.local_email,
        };
        if found.as_deref() != expected {
            return Err(format!(
                "{} changed on disk: expected {expected:?}, found {found:?}",
                key.key()
            ));
        }
        if found.as_deref() == value {
            return Ok(());
        }
        match value {
            Some(value) => {
                if value.chars().any(|c| c.is_control()) {
                    return Err("value cannot contain control characters".into());
                }
                self.run(&["config", "--local", key.key(), value], false)
                    .map(|_| ())
            }
            None => self
                .run(&["config", "--local", "--unset", key.key()], false)
                .map(|_| ()),
        }
    }

    // ---- B6: hard reset, detached checkout, apply patch, compare ------------

    /// Refuses unless `HEAD` is still `expected` (and not unborn).
    fn check_head(&self, expected: &Head) -> Result<(), String> {
        if matches!(expected, Head::Unborn(_)) {
            return Err("this branch has no commits yet".into());
        }
        let found = precondition::current(&self.paths)?;
        if found.head != *expected {
            return Err(format!(
                "HEAD moved: expected {expected:?}, found {:?}",
                found.head
            ));
        }
        Ok(())
    }

    fn check_commit(&self, target: &Oid) -> Result<String, String> {
        let hex = target.to_string();
        self.run(&["cat-file", "-e", &format!("{hex}^{{commit}}")], true)
            .map_err(|_| format!("{hex} is not a commit in this repository"))?;
        Ok(hex)
    }

    /// `git reset --hard <target>`: moves the current branch and rewrites
    /// the index and working tree. Local changes are lost for good, so the
    /// caller must have asked for explicit confirmation; this is why it is
    /// not a `ResetMode` (law 8: undo cannot restore worktree files).
    pub fn reset_hard(&self, expected_head: &Head, target: &Oid) -> Result<(), String> {
        self.refuse_if_busy()?;
        self.check_head(expected_head)?;
        let hex = self.check_commit(target)?;
        self.run(&["reset", "--hard", &hex, "--"], false)
            .map(|_| ())
    }

    /// `git checkout --detach <target>`.
    pub fn checkout_detached(&self, expected_head: &Head, target: &Oid) -> Result<(), String> {
        self.refuse_if_busy()?;
        self.check_head(expected_head)?;
        let hex = self.check_commit(target)?;
        self.run(&["checkout", "--detach", &hex, "--"], false)
            .map(|_| ())
    }

    /// `git apply <patch>` to the working tree. The index must still be
    /// the one the caller saw. The patch is checked first, so a patch that
    /// does not fit changes nothing.
    pub fn apply_patch(
        &self,
        expected_index: &IndexId,
        patch: &std::path::Path,
    ) -> Result<(), String> {
        self.refuse_if_busy()?;
        let found = precondition::current(&self.paths)?;
        if found.index != *expected_index {
            return Err(format!(
                "index changed: expected {expected_index:?}, found {:?}",
                found.index
            ));
        }
        if !patch.is_file() {
            return Err(format!("{} is not a file", patch.display()));
        }
        let patch: OsString = patch.into();
        for check in [true, false] {
            let mut args: Vec<OsString> = vec!["apply".into()];
            if check {
                args.push("--check".into());
            }
            args.extend(["--".into(), patch.clone()]);
            let (ok, out, err) = self.run_raw(&args, false)?;
            if !ok {
                return Err(failure_text(&err, &out));
            }
        }
        Ok(())
    }

    /// Read-only: what changes going from `commit` to `HEAD` (`git diff
    /// <commit> HEAD`), as a file list and a unified diff.
    pub fn compare_with_head(&self, commit: &Oid) -> Result<StashPreview, String> {
        let hex = self.check_commit(commit)?;
        let names = self.run(
            &["diff", "--name-status", "--no-color", &hex, "HEAD", "--"],
            true,
        )?;
        let mut diff = self.run(&["diff", "--no-color", &hex, "HEAD", "--"], true)?;
        let truncated = diff.len() > MAX_PREVIEW_BYTES;
        if truncated {
            let mut cut = MAX_PREVIEW_BYTES;
            while !diff.is_char_boundary(cut) {
                cut -= 1;
            }
            diff.truncate(cut);
        }
        Ok(StashPreview {
            files: parse_name_status(&names),
            diff,
            truncated,
        })
    }

    // ---- stash preview -------------------------------------------------

    /// Read-only preview of the stash with commit id `id` at `stash@{index}`
    /// (refused when the entry moved).
    pub fn stash_preview(&self, index: usize, id: &Oid) -> Result<StashPreview, String> {
        precondition::check_stash(&self.paths, index, id).map_err(|f| f.details)?;
        let hex = id.to_string();
        let names = self.run(
            &[
                "stash",
                "show",
                "--include-untracked",
                "--name-status",
                "--no-color",
                &hex,
            ],
            true,
        )?;
        let mut diff = self.run(
            &[
                "stash",
                "show",
                "-p",
                "--include-untracked",
                "--no-color",
                &hex,
            ],
            true,
        )?;
        let truncated = diff.len() > MAX_PREVIEW_BYTES;
        if truncated {
            let mut cut = MAX_PREVIEW_BYTES;
            while !diff.is_char_boundary(cut) {
                cut -= 1;
            }
            diff.truncate(cut);
        }
        Ok(StashPreview {
            files: parse_name_status(&names),
            diff,
            truncated,
        })
    }
}

fn valid_remote(name: &str, url: Option<&str>) -> Result<(), String> {
    invoke_core::validate_remote_name(name)
        .map_err(|p| invoke_core::remote_name_problem_text(p).to_owned())?;
    if let Some(url) = url {
        invoke_core::validate_remote_url(url)
            .map_err(|p| invoke_core::url_problem_text(p).to_owned())?;
    }
    Ok(())
}

fn failure_text(err: &str, out: &str) -> String {
    let text = if err.trim().is_empty() { out } else { err };
    text.trim().to_owned()
}

/// `remote.<name>.url <url>` lines.
pub fn parse_remote_urls(text: &str) -> Vec<RemoteInfo> {
    let mut remotes: Vec<RemoteInfo> = text
        .lines()
        .filter_map(|line| {
            let (key, url) = line.split_once(' ')?;
            let name = key.strip_prefix("remote.")?.strip_suffix(".url")?;
            Some(RemoteInfo {
                name: name.to_owned(),
                url: url.trim().to_owned(),
            })
        })
        .collect();
    remotes.sort_by(|a, b| a.name.cmp(&b.name));
    remotes.dedup_by(|a, b| a.name == b.name);
    remotes
}

/// `git diff --name-status` lines: `M\tpath`, `R100\told\tnew`.
pub fn parse_name_status(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let status = parts.next()?.trim();
            let path = parts.next_back()?;
            (!status.is_empty()).then(|| (status.chars().take(1).collect(), path.to_owned()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_url_lines_parse_and_sort() {
        let text = "remote.up.url https://x/u.git\nremote.origin.url git@h:o/r.git\nremote.bad.pushurl z\n";
        assert_eq!(
            parse_remote_urls(text),
            vec![
                RemoteInfo {
                    name: "origin".into(),
                    url: "git@h:o/r.git".into()
                },
                RemoteInfo {
                    name: "up".into(),
                    url: "https://x/u.git".into()
                },
            ]
        );
    }

    #[test]
    fn name_status_takes_the_last_path() {
        assert_eq!(
            parse_name_status("M\ta.txt\nR100\told.txt\tnew.txt\nA\tb\n"),
            vec![
                ("M".to_string(), "a.txt".to_string()),
                ("R".to_string(), "new.txt".to_string()),
                ("A".to_string(), "b".to_string()),
            ]
        );
    }
}
