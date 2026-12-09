//! B7: remote management, fetch --prune, merge/rebase onto another branch,
//! deleting a remote branch, repo identity and the stash preview, on
//! generated temp repos with user and system git config shut out.

use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use invoke_core::Oid;
use shell::Git;
use shell::precondition::RepoPaths;
use shell::quick::{IdentityKey, QuickOps, QuickOutcome};

struct Temp {
    root: PathBuf,
    paths: RepoPaths,
    env: Vec<(OsString, OsString)>,
}

impl Temp {
    fn new(tag: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "invoke-git-quick-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        let workdir = root.join("repo");
        fs::create_dir_all(&workdir).unwrap();
        let global = root.join("gitconfig");
        fs::write(
            &global,
            "[user]\n\tname = Global Name\n\temail = global@example.com\n",
        )
        .unwrap();
        let env = [
            ("GIT_CONFIG_NOSYSTEM", OsString::from("1")),
            ("GIT_CONFIG_GLOBAL", global.into_os_string()),
            ("GIT_AUTHOR_NAME", "Test".into()),
            ("GIT_AUTHOR_EMAIL", "test@example.com".into()),
            ("GIT_COMMITTER_NAME", "Test".into()),
            ("GIT_COMMITTER_EMAIL", "test@example.com".into()),
        ]
        .into_iter()
        .map(|(k, v)| (OsString::from(k), v))
        .collect();
        let t = Self {
            paths: RepoPaths {
                git_dir: workdir.join(".git"),
                workdir,
            },
            root,
            env,
        };
        t.git(&["init", "-q", "-b", "main"]);
        t
    }

    fn git(&self, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(args)
            .current_dir(&self.paths.workdir)
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    fn commit(&self, file: &str, text: &str) {
        fs::write(self.paths.workdir.join(file), text).unwrap();
        self.git(&["add", file]);
        self.git(&["commit", "-q", "-m", &format!("edit {file}")]);
    }

    fn oid(&self, rev: &str) -> Oid {
        Oid::from_hex(&self.git(&["rev-parse", rev])).unwrap()
    }

    fn ops(&self) -> QuickOps {
        QuickOps::new(Git::detect("git").unwrap(), self.paths.clone()).with_env(self.env.clone())
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn remote_crud_is_guarded() {
    let t = Temp::new("remote");
    let ops = t.ops();
    assert!(ops.list_remotes().unwrap().is_empty());
    ops.add_remote("origin", "https://example.com/a.git")
        .unwrap();
    assert!(
        ops.add_remote("origin", "https://example.com/b.git")
            .is_err()
    );
    assert!(ops.add_remote("bad name", "x").is_err());
    assert!(ops.add_remote("ok", "--evil").is_err());
    assert_eq!(
        ops.list_remotes().unwrap()[0].url,
        "https://example.com/a.git"
    );

    // A stale expectation is refused and changes nothing.
    assert!(
        ops.set_remote_url("origin", "https://old/x.git", "https://new/x.git")
            .is_err()
    );
    ops.set_remote_url(
        "origin",
        "https://example.com/a.git",
        "https://example.com/c.git",
    )
    .unwrap();
    assert_eq!(
        t.git(&["remote", "get-url", "origin"]),
        "https://example.com/c.git"
    );

    assert!(
        ops.remove_remote("origin", "https://example.com/a.git")
            .is_err()
    );
    ops.remove_remote("origin", "https://example.com/c.git")
        .unwrap();
    assert!(ops.list_remotes().unwrap().is_empty());

    // A held config.lock refuses the write.
    fs::write(t.paths.git_dir.join("config.lock"), "").unwrap();
    assert!(
        ops.add_remote("origin", "https://example.com/a.git")
            .is_err()
    );
}

#[test]
fn fetch_prune_drops_deleted_remote_branches_and_delete_remote_branch_works() {
    let up = Temp::new("up");
    up.commit("a.txt", "1");
    up.git(&["branch", "feature"]);
    let t = Temp::new("clone");
    t.git(&[
        "remote",
        "add",
        "origin",
        up.paths.workdir.to_str().unwrap(),
    ]);
    let ops = t.ops();
    ops.fetch_prune(Some("origin")).unwrap();
    assert!(t.git(&["branch", "-r"]).contains("origin/feature"));

    // Upstream deletes `feature`: fetch --prune forgets it here.
    up.git(&["branch", "-D", "feature"]);
    ops.fetch_prune(None).unwrap();
    assert!(!t.git(&["branch", "-r"]).contains("origin/feature"));

    // Delete a remote branch: allow pushes into the checked-out upstream repo.
    up.git(&["branch", "gone"]);
    ops.fetch_prune(Some("origin")).unwrap();
    let stale = Oid::from_hex(&"1".repeat(40)).unwrap();
    assert!(ops.delete_remote_branch("origin", "gone", &stale).is_err());
    let tip = t.oid("refs/remotes/origin/gone");
    ops.delete_remote_branch("origin", "gone", &tip).unwrap();
    assert!(up.git(&["branch"]).lines().all(|l| !l.contains("gone")));
}

#[test]
fn merge_and_rebase_onto_another_branch() {
    let t = Temp::new("merge");
    t.commit("a.txt", "base\n");
    t.git(&["branch", "other"]);
    t.git(&["checkout", "-q", "other"]);
    t.commit("o.txt", "o\n");
    t.git(&["checkout", "-q", "main"]);
    t.commit("m.txt", "m\n");
    let ops = t.ops();
    let (main, other) = (t.oid("main"), t.oid("other"));

    // Stale expectation: refused, nothing merged.
    assert!(
        ops.merge_into_current(("refs/heads/main", &other), ("refs/heads/other", &other))
            .is_err()
    );
    assert!(
        ops.merge_into_current(("refs/heads/main", &main), ("refs/heads/main", &main))
            .is_err()
    );
    let outcome = ops
        .merge_into_current(("refs/heads/main", &main), ("refs/heads/other", &other))
        .unwrap();
    assert!(matches!(outcome, QuickOutcome::Done(_)));
    assert!(t.paths.workdir.join("o.txt").exists());

    // Rebase `other` onto main.
    t.git(&["checkout", "-q", "other"]);
    let (other, main) = (t.oid("other"), t.oid("main"));
    ops.rebase_current_onto(("refs/heads/other", &other), ("refs/heads/main", &main))
        .unwrap();
    assert_eq!(
        t.git(&["merge-base", "other", "main"]),
        t.git(&["rev-parse", "main"])
    );
}

#[test]
fn a_conflicting_merge_is_reported_as_paused() {
    let t = Temp::new("conflict");
    t.commit("a.txt", "base\n");
    t.git(&["branch", "other"]);
    t.git(&["checkout", "-q", "other"]);
    t.commit("a.txt", "other\n");
    t.git(&["checkout", "-q", "main"]);
    t.commit("a.txt", "main\n");
    let ops = t.ops();
    let (main, other) = (t.oid("main"), t.oid("other"));
    let outcome = ops
        .merge_into_current(("refs/heads/main", &main), ("refs/heads/other", &other))
        .unwrap();
    assert!(matches!(outcome, QuickOutcome::Conflicts(_)));
    // Paused: a second start is refused.
    assert!(
        ops.merge_into_current(("refs/heads/main", &main), ("refs/heads/other", &other))
            .is_err()
    );
}

#[test]
fn identity_reads_local_and_global_and_writes_local_with_a_guard() {
    let t = Temp::new("identity");
    let ops = t.ops();
    let id = ops.read_identity();
    assert_eq!(id.local_name, None);
    assert_eq!(id.global_name.as_deref(), Some("Global Name"));
    assert_eq!(id.global_email.as_deref(), Some("global@example.com"));

    ops.write_local_identity(IdentityKey::Name, None, Some("Local Me"))
        .unwrap();
    ops.write_local_identity(IdentityKey::Email, None, Some("me@x.io"))
        .unwrap();
    let id = ops.read_identity();
    assert_eq!(id.local_name.as_deref(), Some("Local Me"));
    assert_eq!(id.local_email.as_deref(), Some("me@x.io"));
    assert_eq!(
        id.global_name.as_deref(),
        Some("Global Name"),
        "global is untouched"
    );

    // Stale expectation refused.
    assert!(
        ops.write_local_identity(IdentityKey::Name, Some("Someone"), Some("X"))
            .is_err()
    );
    // Unset falls back to global.
    ops.write_local_identity(IdentityKey::Name, Some("Local Me"), None)
        .unwrap();
    assert_eq!(ops.read_identity().local_name, None);
    // Unsetting an unset value is fine.
    ops.write_local_identity(IdentityKey::Name, None, None)
        .unwrap();
    assert!(
        ops.write_local_identity(IdentityKey::Name, None, Some("a\nb"))
            .is_err()
    );
}

#[test]
fn stash_preview_lists_files_and_diff_including_untracked() {
    let t = Temp::new("stash");
    t.commit("a.txt", "one\n");
    fs::write(t.paths.workdir.join("a.txt"), "two\n").unwrap();
    fs::write(t.paths.workdir.join("new.txt"), "fresh\n").unwrap();
    t.git(&["stash", "push", "-q", "--include-untracked", "-m", "wip"]);
    let id = t.oid("stash@{0}");
    let ops = t.ops();
    let preview = ops.stash_preview(0, &id).unwrap();
    let paths: Vec<&str> = preview.files.iter().map(|(_, p)| p.as_str()).collect();
    assert!(
        paths.contains(&"a.txt") && paths.contains(&"new.txt"),
        "{paths:?}"
    );
    assert!(preview.diff.contains("+two") && preview.diff.contains("+fresh"));
    // Read-only: the stash is still there and the tree is clean.
    assert_eq!(t.git(&["stash", "list"]).lines().count(), 1);
    assert!(t.git(&["status", "--porcelain"]).is_empty());
    // A moved stash is refused.
    let wrong = Oid::from_hex(&"2".repeat(40)).unwrap();
    assert!(ops.stash_preview(0, &wrong).is_err());
}

fn head_of(t: &Temp) -> invoke_core::Head {
    shell::precondition::current(&t.paths).unwrap().head
}

#[test]
fn reset_hard_is_guarded_and_discards_the_worktree() {
    let t = Temp::new("hard");
    t.commit("a.txt", "one\n");
    let first = t.oid("HEAD");
    t.commit("a.txt", "two\n");
    let ops = t.ops();
    fs::write(t.paths.workdir.join("a.txt"), "dirty\n").unwrap();

    // A stale HEAD is refused and nothing moves.
    let stale = invoke_core::Head::Detached(first.clone());
    assert!(ops.reset_hard(&stale, &first).is_err());
    assert_eq!(
        fs::read_to_string(t.paths.workdir.join("a.txt")).unwrap(),
        "dirty\n"
    );

    // index.lock is refused.
    let lock = t.paths.git_dir.join("index.lock");
    fs::write(&lock, "").unwrap();
    assert!(ops.reset_hard(&head_of(&t), &first).is_err());
    fs::remove_file(&lock).unwrap();

    // A non-commit is refused.
    let junk = Oid::from_hex(&"3".repeat(40)).unwrap();
    assert!(ops.reset_hard(&head_of(&t), &junk).is_err());

    ops.reset_hard(&head_of(&t), &first).unwrap();
    assert_eq!(t.oid("HEAD"), first);
    assert_eq!(
        fs::read_to_string(t.paths.workdir.join("a.txt")).unwrap(),
        "one\n"
    );
    assert!(t.git(&["status", "--porcelain"]).is_empty());
}

#[test]
fn checkout_detached_is_guarded() {
    let t = Temp::new("detach");
    t.commit("a.txt", "one\n");
    let first = t.oid("HEAD");
    t.commit("a.txt", "two\n");
    let ops = t.ops();

    let stale = invoke_core::Head::Detached(first.clone());
    assert!(ops.checkout_detached(&stale, &first).is_err());

    // A paused operation is refused.
    fs::write(t.paths.git_dir.join("MERGE_HEAD"), format!("{first}\n")).unwrap();
    assert!(ops.checkout_detached(&head_of(&t), &first).is_err());
    fs::remove_file(t.paths.git_dir.join("MERGE_HEAD")).unwrap();

    ops.checkout_detached(&head_of(&t), &first).unwrap();
    assert_eq!(t.oid("HEAD"), first);
    assert!(matches!(head_of(&t), invoke_core::Head::Detached(_)));
}

#[test]
fn apply_patch_checks_the_index_and_the_patch() {
    let t = Temp::new("apply");
    t.commit("a.txt", "one\n");
    fs::write(t.paths.workdir.join("a.txt"), "two\n").unwrap();
    let patch = t.git(&["diff"]) + "\n";
    t.git(&["checkout", "--", "a.txt"]);
    let file = t.root.join("change.patch");
    fs::write(&file, &patch).unwrap();
    let ops = t.ops();
    let index = shell::precondition::current(&t.paths).unwrap().index;

    // A changed index is refused.
    t.commit("b.txt", "x\n");
    assert!(ops.apply_patch(&index, &file).is_err());
    let index = shell::precondition::current(&t.paths).unwrap().index;

    // index.lock is refused.
    let lock = t.paths.git_dir.join("index.lock");
    fs::write(&lock, "").unwrap();
    assert!(ops.apply_patch(&index, &file).is_err());
    fs::remove_file(&lock).unwrap();

    // A patch that does not fit changes nothing.
    let bad = t.root.join("bad.patch");
    fs::write(&bad, patch.replace("-one", "-zzz")).unwrap();
    assert!(ops.apply_patch(&index, &bad).is_err());
    assert_eq!(
        fs::read_to_string(t.paths.workdir.join("a.txt")).unwrap(),
        "one\n"
    );

    ops.apply_patch(&index, &file).unwrap();
    assert_eq!(
        fs::read_to_string(t.paths.workdir.join("a.txt")).unwrap(),
        "two\n"
    );
}

#[test]
fn compare_with_head_lists_files_and_diff() {
    let t = Temp::new("compare");
    t.commit("a.txt", "one\n");
    let first = t.oid("HEAD");
    t.commit("a.txt", "two\n");
    t.commit("b.txt", "new\n");
    fs::write(t.paths.workdir.join("a.txt"), "dirty\n").unwrap();
    let preview = t.ops().compare_with_head(&first).unwrap();
    let paths: Vec<&str> = preview.files.iter().map(|(_, p)| p.as_str()).collect();
    assert_eq!(paths, ["a.txt", "b.txt"]);
    assert!(preview.diff.contains("+two") && preview.diff.contains("+new"));
    assert!(
        !preview.diff.contains("dirty"),
        "compares commits, not the worktree"
    );
    assert!(
        t.ops()
            .compare_with_head(&Oid::from_hex(&"4".repeat(40)).unwrap())
            .is_err()
    );
}
