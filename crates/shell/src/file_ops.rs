//! Small IO helpers for the file and commit context menus (B6): reading the
//! remote URL and a patch, writing `.gitignore` and patch files, and opening
//! a file in the user's editor. Pure rules live in the app's `file_actions`.

use std::path::{Path, PathBuf};

use crate::git::Git;
use crate::precondition::RepoPaths;

/// Which version of a file a patch is cut from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatchSource {
    /// Index to worktree.
    Unstaged,
    /// `HEAD` to index.
    Staged,
    /// A file that git does not track yet: the whole file as an addition.
    Untracked,
    /// What the commit (a full or short id) changed in the file.
    Commit(String),
}

fn run(git: &Git, workdir: &Path, args: &[&str], ok_codes: &[i32]) -> Result<String, String> {
    let output = git
        .command(workdir)
        .args(args)
        .output()
        .map_err(|error| format!("run git: {error}"))?;
    let code = output.status.code().unwrap_or(-1);
    if output.status.success() || ok_codes.contains(&code) {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// The URL of `origin`, else of the first remote, if the repo has one.
pub fn remote_url(git: &Git, paths: &RepoPaths) -> Option<String> {
    if let Ok(url) = run(git, &paths.workdir, &["remote", "get-url", "origin"], &[])
        && !url.trim().is_empty()
    {
        return Some(url.trim().to_owned());
    }
    let list = run(git, &paths.workdir, &["remote"], &[]).ok()?;
    let first = list.lines().next()?.trim().to_owned();
    let url = run(git, &paths.workdir, &["remote", "get-url", &first], &[]).ok()?;
    Some(url.trim().to_owned()).filter(|url| !url.is_empty())
}

/// The unified diff of one file, as `git diff` or `git show` print it.
pub fn file_patch(
    git: &Git,
    paths: &RepoPaths,
    path: &str,
    source: &PatchSource,
) -> Result<String, String> {
    let wd = &paths.workdir;
    let text = match source {
        PatchSource::Unstaged => run(git, wd, &["diff", "--no-color", "--", path], &[])?,
        PatchSource::Staged => run(
            git,
            wd,
            &["diff", "--no-color", "--cached", "--", path],
            &[],
        )?,
        // `--no-index` exits 1 when the files differ.
        PatchSource::Untracked => run(
            git,
            wd,
            &["diff", "--no-color", "--no-index", "--", "/dev/null", path],
            &[1],
        )?,
        PatchSource::Commit(oid) => {
            if !oid.bytes().all(|b| b.is_ascii_hexdigit()) || oid.is_empty() {
                return Err("not a commit id".into());
            }
            run(
                git,
                wd,
                &["show", "--no-color", "--format=", oid, "--", path],
                &[],
            )?
        }
    };
    if text.trim().is_empty() {
        Err("This file has no changes to export.".into())
    } else {
        Ok(text)
    }
}

/// Writes `text` to `path` (a user-chosen file).
pub fn write_text(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|error| format!("write {}: {error}", path.display()))
}

/// Adds `line` to the repo's root `.gitignore` unless it is there already.
/// Returns whether the file changed.
pub fn add_to_gitignore(
    paths: &RepoPaths,
    line: &str,
    append: impl Fn(&str, &str) -> Option<String>,
) -> Result<bool, String> {
    let file: PathBuf = paths.workdir.join(".gitignore");
    let existing = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("read .gitignore: {error}")),
    };
    match append(&existing, line) {
        Some(next) => {
            std::fs::write(&file, next).map_err(|error| format!("write .gitignore: {error}"))?;
            Ok(true)
        }
        None => Ok(false),
    }
}

/// Splits an editor command such as `code --wait` into program and arguments
/// (double quotes group words).
pub fn split_command(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in command.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any || !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                    any = false;
                }
            }
            c => current.push(c),
        }
    }
    if any || !current.is_empty() {
        words.push(current);
    }
    words
}

/// Starts the user's editor on `file` without waiting for it. An empty
/// `command` is an error: the caller falls back to the system opener.
pub fn open_in_editor(command: &str, file: &Path) -> Result<(), String> {
    let words = split_command(command);
    let (program, args) = words.split_first().ok_or("no editor is set")?;
    std::process::Command::new(program)
        .args(args)
        .arg(file)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("start {program}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_editor_commands() {
        assert_eq!(split_command("code --wait"), ["code", "--wait"]);
        assert_eq!(
            split_command(r#""C:/Program Files/x/e.exe" -n"#),
            ["C:/Program Files/x/e.exe", "-n"]
        );
        assert!(split_command("   ").is_empty());
    }

    #[test]
    fn gitignore_is_created_and_not_duplicated() {
        let dir = std::env::temp_dir().join(format!("invoke-git-b6-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let paths = RepoPaths {
            workdir: dir.clone(),
            git_dir: dir.join(".git"),
        };
        let append = |old: &str, rule: &str| {
            (!old.lines().any(|l| l == rule)).then(|| format!("{old}{rule}\n"))
        };
        assert_eq!(add_to_gitignore(&paths, "*.log", append), Ok(true));
        assert_eq!(add_to_gitignore(&paths, "*.log", append), Ok(false));
        assert_eq!(
            std::fs::read_to_string(dir.join(".gitignore")).unwrap(),
            "*.log\n"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
