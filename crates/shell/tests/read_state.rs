//! Repo discovery and state reads against real git in generated temp repos.
//! System and global git config are shut out, so the user's setup never
//! leaks in. git is used to build fixtures and as the oracle for refs and
//! conflicts; the code under test only reads through gix and plain files.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use invoke_core::{
    Command as CoreCommand, Conflicts, DiskState, ErrorClass, Event, Expect, GitArgs, Head,
    IndexId, LockState, OpId, Phase, ReadId, ReadScope, RefName, RepoPath,
};
use shell::precondition::{self, RepoPaths};
use shell::{DiscoverError, discover, execute_read, read_state};

/// A temp folder holding one or more repos, deleted on drop.
struct Sandbox {
    root: PathBuf,
    env: Vec<(OsString, OsString)>,
}

impl Sandbox {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let root = std::env::temp_dir().join(format!(
            "invoke-git-read-{}-{}-{nanos}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&root).unwrap();
        let global = root.join("gitconfig");
        fs::write(&global, "").unwrap();
        let env = [
            ("GIT_CONFIG_NOSYSTEM", OsString::from("1")),
            ("GIT_CONFIG_GLOBAL", global.into_os_string()),
            ("GIT_AUTHOR_NAME", "Test".into()),
            ("GIT_AUTHOR_EMAIL", "test@example.com".into()),
            ("GIT_COMMITTER_NAME", "Test".into()),
            ("GIT_COMMITTER_EMAIL", "test@example.com".into()),
        ]
        .into_iter()
        .map(|(key, value)| (OsString::from(key), value))
        .collect();
        Self { root, env }
    }

    /// Runs git in `dir`, panicking on failure.
    fn git(&self, dir: &Path, args: &[&str]) -> String {
        let output = self.run(dir, args);
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    /// Runs git in `dir` and expects it to fail (a conflict, a stopped rebase).
    fn git_stops(&self, dir: &Path, args: &[&str]) {
        let output = self.run(dir, args);
        assert!(!output.status.success(), "git {args:?} should have stopped");
    }

    fn run(&self, dir: &Path, args: &[&str]) -> std::process::Output {
        Command::new("git")
            .args(args)
            .current_dir(dir)
            .envs(self.env.iter().map(|(key, value)| (key, value)))
            .env("GIT_EDITOR", "true")
            .output()
            .unwrap()
    }

    /// A fresh repo on branch `main` in `<root>/<name>`.
    fn repo(&self, name: &str) -> Repo<'_> {
        let dir = self.root.join(name);
        fs::create_dir_all(&dir).unwrap();
        self.git(&dir, &["init", "-q", "-b", "main"]);
        Repo { sandbox: self, dir }
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

struct Repo<'a> {
    sandbox: &'a Sandbox,
    dir: PathBuf,
}

impl Repo<'_> {
    fn git(&self, args: &[&str]) -> String {
        self.sandbox.git(&self.dir, args)
    }

    fn git_stops(&self, args: &[&str]) {
        self.sandbox.git_stops(&self.dir, args);
    }

    fn write(&self, path: &str, text: &str) {
        fs::write(self.dir.join(path), text).unwrap();
    }

    /// Writes `path`, stages it and commits.
    fn commit_file(&self, path: &str, text: &str, message: &str) {
        self.write(path, text);
        self.git(&["add", path]);
        self.git(&["commit", "-q", "-m", message]);
    }

    fn paths(&self) -> RepoPaths {
        RepoPaths {
            workdir: self.dir.clone(),
            git_dir: self.dir.join(".git"),
        }
    }

    fn read(&self) -> DiskState {
        read_state(&self.paths()).unwrap()
    }

    /// `main` and `topic` both change `a.txt` after a shared first commit,
    /// plus `topic` adds files before and after, so a rebase of `topic`
    /// onto `main` stops at step 2 of 3. Leaves `main` checked out.
    fn diverge(&self) {
        self.commit_file("a.txt", "base\n", "base");
        self.git(&["checkout", "-q", "-b", "topic"]);
        self.commit_file("t1.txt", "one\n", "topic 1");
        self.commit_file("a.txt", "topic\n", "topic 2");
        self.commit_file("t3.txt", "three\n", "topic 3");
        self.git(&["checkout", "-q", "main"]);
        self.commit_file("a.txt", "main\n", "main change");
    }
}

/// Same folder, whatever the spelling (`\\?\` prefixes, short names, symlinks).
fn assert_same_dir(found: &Path, expected: &Path) {
    assert_eq!(
        fs::canonicalize(found).unwrap(),
        fs::canonicalize(expected).unwrap()
    );
}

fn conflict_paths(names: &[&str]) -> Conflicts {
    Conflicts::from_parts(
        names.iter().map(|name| {
            (
                RepoPath((*name).into()),
                invoke_core::ConflictKind::BothModified,
            )
        }),
        [],
    )
}

/// `git for-each-ref` as the oracle for the refs snapshot.
fn oracle_refs(repo: &Repo) -> BTreeMap<RefName, String> {
    let listing = repo.git(&["for-each-ref", "--format=%(refname) %(objectname)"]);
    listing
        .lines()
        .map(|line| {
            let (name, id) = line.split_once(' ').unwrap();
            (RefName(name.into()), id.to_owned())
        })
        .collect()
}

fn refs_as_hex(disk: &DiskState) -> BTreeMap<RefName, String> {
    disk.refs
        .refs
        .iter()
        .map(|(name, oid)| (name.clone(), oid.as_hex().to_owned()))
        .collect()
}

/// `git ls-files -u` as the oracle for conflicts.
fn oracle_conflicts(repo: &Repo) -> BTreeSet<String> {
    repo.git(&["ls-files", "-u"])
        .lines()
        .map(|line| line.split('\t').nth(1).unwrap().to_owned())
        .collect()
}

fn conflicts_of(phase: &Phase) -> &Conflicts {
    match phase {
        Phase::Merging { conflicts }
        | Phase::CherryPicking { conflicts, .. }
        | Phase::Reverting { conflicts, .. }
        | Phase::Rebasing { conflicts, .. }
        | Phase::Applying { conflicts, .. } => conflicts,
        Phase::Clean | Phase::Bisecting => panic!("no conflicts outside a paused operation"),
    }
}

#[test]
fn clean_repo_reads_head_refs_index_and_lock() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("clean");
    repo.commit_file("a.txt", "one\n", "first");
    repo.git(&["tag", "v1"]);
    repo.git(&["tag", "-a", "-m", "annotated", "v2"]);
    repo.git(&["branch", "other"]);
    let disk = repo.read();

    let head = repo.git(&["rev-parse", "HEAD"]);
    match &disk.head {
        Head::Branch { name, oid } => {
            assert_eq!(name.0, "main");
            assert_eq!(oid.as_hex(), head);
        }
        other => panic!("unexpected head {other:?}"),
    }
    assert_eq!(disk.phase, Phase::Clean);
    assert_eq!(disk.lock, LockState::Free);
    assert!(matches!(disk.index, IndexId::Checksum(_)));
    assert!(disk.status.entries.is_empty());
    // Loose branches and tags; the annotated tag names its tag object.
    assert_eq!(refs_as_hex(&disk), oracle_refs(&repo));
    assert_eq!(disk.refs.refs.len(), 4);
    // The snapshot and the write check agree on head and index.
    let expect = precondition::current(&repo.paths()).unwrap();
    assert_eq!(
        expect,
        Expect {
            head: disk.head.clone(),
            index: disk.index.clone()
        }
    );
}

#[test]
fn unborn_branch_has_no_refs_and_no_index() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("unborn");
    let disk = repo.read();
    assert_eq!(
        disk.head,
        Head::Unborn(invoke_core::BranchName("main".into()))
    );
    assert_eq!(disk.index, IndexId::Absent);
    assert!(disk.refs.refs.is_empty());
    assert_eq!(disk.phase, Phase::Clean);
}

#[test]
fn detached_head_is_read_as_detached() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("detached");
    repo.commit_file("a.txt", "one\n", "first");
    repo.git(&["checkout", "-q", "--detach"]);
    let disk = repo.read();
    match disk.head {
        Head::Detached(oid) => assert_eq!(oid.as_hex(), repo.git(&["rev-parse", "HEAD"])),
        other => panic!("unexpected head {other:?}"),
    }
}

#[test]
fn merge_with_conflicts_reports_the_conflicted_paths() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("merge");
    repo.diverge();
    repo.commit_file("b.txt", "main b\n", "main b");
    repo.git(&["checkout", "-q", "topic"]);
    repo.commit_file("b.txt", "topic b\n", "topic b");
    repo.git_stops(&["merge", "main"]);
    let disk = repo.read();
    assert!(
        matches!(disk.phase, Phase::Merging { .. }),
        "{:?}",
        disk.phase
    );
    assert_eq!(
        conflicts_of(&disk.phase),
        &Conflicts::from_parts(
            [
                (
                    RepoPath("a.txt".into()),
                    invoke_core::ConflictKind::BothModified
                ),
                (
                    RepoPath("b.txt".into()),
                    invoke_core::ConflictKind::BothAdded
                ),
            ],
            []
        )
    );
    assert_eq!(
        oracle_conflicts(&repo),
        BTreeSet::from(["a.txt".to_owned(), "b.txt".to_owned()])
    );

    // Resolved but not yet committed: still merging, every file Resolved
    // (task 23: git remembers them in the index's resolve-undo record).
    repo.write("a.txt", "resolved\n");
    repo.write("b.txt", "resolved\n");
    repo.git(&["add", "a.txt", "b.txt"]);
    let disk = repo.read();
    assert_eq!(
        disk.phase,
        Phase::Merging {
            conflicts: Conflicts::from_parts(
                [],
                [RepoPath("a.txt".into()), RepoPath("b.txt".into())]
            )
        }
    );
    assert!(conflicts_of(&disk.phase).all_resolved());

    repo.git(&["commit", "-q", "--no-edit"]);
    assert_eq!(repo.read().phase, Phase::Clean);
}

#[test]
fn stopped_rebase_reports_step_and_total() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("rebase");
    repo.diverge();
    repo.git(&["checkout", "-q", "topic"]);
    repo.git_stops(&["rebase", "main"]);
    assert!(repo.dir.join(".git/rebase-merge").is_dir());
    let disk = repo.read();
    assert_eq!(
        disk.phase,
        Phase::Rebasing {
            step: 2,
            total: 3,
            conflicts: conflict_paths(&["a.txt"]),
            pause: invoke_core::RebasePause::Conflict,
            origin: Some(invoke_core::RebaseOrigin {
                branch: Some(invoke_core::BranchName("topic".into())),
                tip: invoke_core::Oid::from_hex(&repo.git(&["rev-parse", "topic"])).unwrap(),
            }),
        }
    );
    // During a rebase HEAD is detached.
    assert!(matches!(disk.head, Head::Detached(_)));

    repo.git(&["rebase", "--abort"]);
    assert_eq!(repo.read().phase, Phase::Clean);
}

#[test]
fn stopped_apply_rebase_reads_next_and_last() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("rebase-apply");
    repo.diverge();
    repo.git(&["checkout", "-q", "topic"]);
    repo.git_stops(&["rebase", "--apply", "main"]);
    assert!(repo.dir.join(".git/rebase-apply").is_dir());
    // An apply rebase writes `rebasing`, never `applying` (that is `git am`).
    assert!(!repo.dir.join(".git/rebase-apply/applying").exists());
    assert_eq!(
        repo.read().phase,
        Phase::Rebasing {
            step: 2,
            total: 3,
            conflicts: conflict_paths(&["a.txt"]),
            pause: invoke_core::RebasePause::Conflict,
            origin: Some(invoke_core::RebaseOrigin {
                branch: Some(invoke_core::BranchName("topic".into())),
                tip: invoke_core::Oid::from_hex(&repo.git(&["rev-parse", "topic"])).unwrap(),
            }),
        }
    );
}

#[test]
fn cherry_pick_with_conflict_is_cherry_picking() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("pick");
    repo.diverge();
    repo.git_stops(&["cherry-pick", "topic~1"]);
    let disk = repo.read();
    assert_eq!(
        disk.phase,
        Phase::CherryPicking {
            conflicts: conflict_paths(&["a.txt"]),
            sequence: None,
        }
    );
}

#[test]
fn revert_with_conflict_is_reverting() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("revert");
    repo.commit_file("a.txt", "one\n", "one");
    repo.commit_file("a.txt", "two\n", "two");
    repo.commit_file("a.txt", "three\n", "three");
    // Reverting "two" now clashes with "three".
    repo.git_stops(&["revert", "--no-edit", "HEAD~1"]);
    let disk = repo.read();
    assert_eq!(
        disk.phase,
        Phase::Reverting {
            conflicts: conflict_paths(&["a.txt"]),
            sequence: None,
        }
    );
}

fn sequence(remaining: u32) -> Option<invoke_core::Sequence> {
    Some(invoke_core::Sequence {
        remaining: std::num::NonZeroU32::new(remaining).unwrap(),
    })
}

#[test]
fn bisect_session_is_bisecting_until_reset() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("bisect");
    for n in 1..=4 {
        repo.commit_file("a.txt", &format!("{n}\n"), &format!("c{n}"));
    }
    repo.git(&["bisect", "start"]);
    assert!(repo.dir.join(".git/BISECT_START").exists());
    assert_eq!(repo.read().phase, Phase::Bisecting);
    repo.git(&["bisect", "bad"]);
    repo.git(&["bisect", "good", "HEAD~3"]);
    let disk = repo.read();
    assert_eq!(disk.phase, Phase::Bisecting);
    // git checks out the commit to test.
    assert!(matches!(disk.head, Head::Detached(_)));
    repo.git(&["bisect", "reset"]);
    assert_eq!(repo.read().phase, Phase::Clean);
}

#[test]
fn am_with_conflict_is_applying_not_rebasing() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("am");
    repo.diverge();
    let patches = sandbox.root.join("am-patches");
    repo.git(&[
        "format-patch",
        "-q",
        "-o",
        patches.to_str().unwrap(),
        "main~1..topic",
    ]);
    let mut files: Vec<_> = fs::read_dir(&patches)
        .unwrap()
        .map(|entry| entry.unwrap().path().to_string_lossy().into_owned())
        .collect();
    files.sort();
    assert_eq!(files.len(), 3);
    let mut args = vec!["am", "-3"];
    args.extend(files.iter().map(String::as_str));
    // Patch 1 (t1.txt) applies; patch 2 changes a.txt, which main changed too.
    repo.git_stops(&args);
    assert!(repo.dir.join(".git/rebase-apply/applying").is_file());
    let disk = repo.read();
    assert_eq!(
        disk.phase,
        Phase::Applying {
            step: 2,
            total: 3,
            conflicts: conflict_paths(&["a.txt"]),
        }
    );
    // `git am` keeps the branch checked out.
    assert!(matches!(disk.head, Head::Branch { .. }));
    repo.git(&["am", "--abort"]);
    assert_eq!(repo.read().phase, Phase::Clean);
}

/// `main` gets three commits touching `a.txt` on a side branch so that a
/// cherry-pick of all three onto `main` applies the first and stops on the
/// second.
fn picks(repo: &Repo) -> [String; 3] {
    repo.commit_file("a.txt", "base\n", "base");
    repo.git(&["checkout", "-q", "-b", "side"]);
    repo.commit_file("s1.txt", "one\n", "side 1");
    repo.commit_file("a.txt", "side\n", "side 2");
    repo.commit_file("s3.txt", "three\n", "side 3");
    repo.git(&["checkout", "-q", "main"]);
    repo.commit_file("a.txt", "main\n", "main change");
    ["side~2", "side~1", "side"].map(|name| repo.git(&["rev-parse", name]))
}

#[test]
fn multi_commit_cherry_pick_counts_what_is_left() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("picks");
    let [one, two, three] = picks(&repo);
    repo.git_stops(&["cherry-pick", &one, &two, &three]);
    assert!(repo.dir.join(".git/sequencer/todo").is_file());
    // Paused on the second: it and the third are left.
    assert_eq!(
        repo.read().phase,
        Phase::CherryPicking {
            conflicts: conflict_paths(&["a.txt"]),
            sequence: sequence(2),
        }
    );

    // The user commits the resolution but has not run `--continue`:
    // `CHERRY_PICK_HEAD` is gone, the todo is not (rule 7).
    repo.write("a.txt", "both\n");
    repo.git(&["add", "a.txt"]);
    repo.git(&["commit", "-q", "--no-edit"]);
    assert!(!repo.dir.join(".git/CHERRY_PICK_HEAD").exists());
    // The index still remembers the resolved path (resolve-undo), and the
    // phase carries it untouched.
    assert_eq!(
        repo.read().phase,
        Phase::CherryPicking {
            conflicts: Conflicts::from_parts([], [RepoPath("a.txt".into())]),
            sequence: sequence(2),
        }
    );
    repo.git(&["cherry-pick", "--continue"]);
    assert_eq!(repo.read().phase, Phase::Clean);
    assert_eq!(repo.git(&["log", "-1", "--format=%s"]), "side 3");
}

#[test]
fn non_utf8_sequencer_todo_still_counts() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("latin1");
    let [one, two, three] = picks(&repo);
    repo.git_stops(&["cherry-pick", &one, &two, &three]);
    // Subjects follow `i18n.commitEncoding`: "café" in ISO-8859-1.
    let todo = repo.dir.join(".git/sequencer/todo");
    let mut bytes = format!("pick {two} caf").into_bytes();
    bytes.push(0xE9);
    bytes.extend_from_slice(format!("\npick {three} x\n").as_bytes());
    fs::write(&todo, &bytes).unwrap();
    assert!(String::from_utf8(fs::read(&todo).unwrap()).is_err());
    assert_eq!(
        repo.read().phase,
        Phase::CherryPicking {
            conflicts: conflict_paths(&["a.txt"]),
            sequence: sequence(2),
        }
    );
    repo.git(&["cherry-pick", "--abort"]);
}

#[test]
fn multi_commit_revert_counts_what_is_left() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("reverts");
    repo.commit_file("a.txt", "one\n", "one");
    repo.commit_file("b.txt", "b\n", "b");
    repo.commit_file("a.txt", "two\n", "two");
    repo.commit_file("a.txt", "three\n", "three");
    // Reverting "b" applies; reverting "two" then clashes with "three".
    repo.git_stops(&["revert", "--no-edit", "HEAD~2", "HEAD~1"]);
    assert_eq!(
        repo.read().phase,
        Phase::Reverting {
            conflicts: conflict_paths(&["a.txt"]),
            sequence: sequence(1),
        }
    );
    repo.git(&["revert", "--abort"]);
    assert_eq!(repo.read().phase, Phase::Clean);
}

#[test]
fn held_index_lock_is_reported() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("lock");
    repo.commit_file("a.txt", "one\n", "first");
    let lock = repo.dir.join(".git/index.lock");
    fs::write(&lock, "").unwrap();
    assert_eq!(repo.read().lock, LockState::HeldByOther);
    fs::remove_file(&lock).unwrap();
    assert_eq!(repo.read().lock, LockState::Free);
}

#[test]
fn packed_and_loose_refs_are_both_read() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("packed");
    repo.commit_file("a.txt", "one\n", "first");
    repo.git(&["branch", "packed-one"]);
    repo.git(&["tag", "packed-tag"]);
    repo.git(&["pack-refs", "--all", "--prune"]);
    assert!(!repo.dir.join(".git/refs/heads/packed-one").exists());
    repo.commit_file("a.txt", "two\n", "second");
    repo.git(&["branch", "loose-one"]);
    let disk = repo.read();
    assert_eq!(refs_as_hex(&disk), oracle_refs(&repo));
    for name in [
        "refs/heads/packed-one",
        "refs/tags/packed-tag",
        "refs/heads/loose-one",
    ] {
        assert!(disk.refs.refs.contains_key(&RefName(name.into())), "{name}");
    }
    // `main` is packed but was moved by the second commit: loose wins.
    let main = &disk.refs.refs[&RefName("refs/heads/main".into())];
    assert_eq!(main.as_hex(), repo.git(&["rev-parse", "HEAD"]));
}

#[test]
fn remote_head_symref_resolves_to_its_target() {
    let sandbox = Sandbox::new();
    let origin = sandbox.repo("origin");
    origin.commit_file("a.txt", "one\n", "first");
    let clone = sandbox.root.join("clone");
    sandbox.git(
        &sandbox.root,
        &[
            "clone",
            "-q",
            origin.dir.to_str().unwrap(),
            clone.to_str().unwrap(),
        ],
    );
    let repo = Repo {
        sandbox: &sandbox,
        dir: clone,
    };
    let disk = repo.read();
    assert_eq!(refs_as_hex(&disk), oracle_refs(&repo));
    assert!(
        disk.refs
            .refs
            .contains_key(&RefName("refs/remotes/origin/HEAD".into()))
    );
}

#[test]
fn discovery_works_from_the_root_and_from_a_subdirectory() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("sub");
    fs::create_dir_all(repo.dir.join("deep/er")).unwrap();
    repo.commit_file("deep/er/a.txt", "one\n", "first");
    for start in [
        repo.dir.clone(),
        repo.dir.join("deep/er"),
        repo.dir.join(".git"),
    ] {
        let found = discover(&start).unwrap();
        assert_same_dir(&found.paths.workdir, &repo.dir);
        assert_same_dir(&found.paths.git_dir, &repo.dir.join(".git"));
        assert_same_dir(&found.common_dir, &found.paths.git_dir);
        assert_eq!(read_state(&found.paths).unwrap(), repo.read());
    }
}

#[test]
fn bare_repos_and_plain_folders_are_refused() {
    let sandbox = Sandbox::new();
    let bare = sandbox.root.join("bare.git");
    fs::create_dir_all(&bare).unwrap();
    sandbox.git(&bare, &["init", "-q", "--bare", "-b", "main"]);
    match discover(&bare) {
        Err(error @ DiscoverError::Bare { .. }) => {
            assert!(error.to_string().contains("bare repository"), "{error}");
        }
        other => panic!("bare repo not refused: {other:?}"),
    }

    let plain = sandbox.root.join("plain");
    fs::create_dir_all(&plain).unwrap();
    match discover(&plain) {
        Err(error @ DiscoverError::NotARepo { .. }) => {
            assert!(error.to_string().contains("not inside a git repository"));
        }
        other => panic!("plain folder not refused: {other:?}"),
    }
}

#[test]
fn git_file_pointing_elsewhere_is_followed() {
    let sandbox = Sandbox::new();
    let work = sandbox.root.join("work");
    let separate = sandbox.root.join("separate-git-dir");
    fs::create_dir_all(&work).unwrap();
    sandbox.git(
        &work,
        &[
            "init",
            "-q",
            "-b",
            "main",
            "--separate-git-dir",
            separate.to_str().unwrap(),
        ],
    );
    assert!(work.join(".git").is_file());
    fs::write(work.join("a.txt"), "one\n").unwrap();
    sandbox.git(&work, &["add", "a.txt"]);
    sandbox.git(&work, &["commit", "-q", "-m", "first"]);
    fs::create_dir_all(work.join("sub")).unwrap();

    let found = discover(&work.join("sub")).unwrap();
    assert_same_dir(&found.paths.workdir, &work);
    assert_same_dir(&found.paths.git_dir, &separate);
    let disk = read_state(&found.paths).unwrap();
    assert!(matches!(disk.head, Head::Branch { .. }));
    assert_eq!(disk.phase, Phase::Clean);

    // A marker in the separate git dir is found there, not under `.git`.
    fs::write(separate.join("MERGE_HEAD"), "0".repeat(40) + "\n").unwrap();
    assert!(matches!(
        read_state(&found.paths).unwrap().phase,
        Phase::Merging { .. }
    ));
}

#[test]
fn linked_worktree_has_its_own_markers_and_shares_refs() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("main-wt");
    repo.diverge();
    let linked = sandbox.root.join("linked");
    repo.git(&["worktree", "add", "-q", linked.to_str().unwrap(), "topic"]);
    assert!(linked.join(".git").is_file());

    // A conflicted merge in the linked worktree only.
    sandbox.git(&linked, &["checkout", "-q", "-b", "side"]);
    fs::write(linked.join("a.txt"), "side\n").unwrap();
    sandbox.git(&linked, &["commit", "-q", "-am", "side"]);
    sandbox.git_stops(&linked, &["merge", "main"]);

    fs::create_dir_all(linked.join("sub")).unwrap();
    let found = discover(&linked.join("sub")).unwrap();
    assert_same_dir(&found.paths.workdir, &linked);
    assert_same_dir(
        &found.paths.git_dir,
        &repo.dir.join(".git/worktrees/linked"),
    );
    assert_same_dir(&found.common_dir, &repo.dir.join(".git"));
    assert!(found.paths.git_dir.join("MERGE_HEAD").exists());

    let in_linked = read_state(&found.paths).unwrap();
    assert_eq!(
        in_linked.phase,
        Phase::Merging {
            conflicts: conflict_paths(&["a.txt"])
        }
    );
    match &in_linked.head {
        Head::Branch { name, .. } => assert_eq!(name.0, "side"),
        other => panic!("unexpected head {other:?}"),
    }
    // Refs come from the common dir: the linked worktree sees `main`.
    assert_eq!(refs_as_hex(&in_linked), oracle_refs(&repo));
    assert!(
        in_linked
            .refs
            .refs
            .contains_key(&RefName("refs/heads/side".into()))
    );

    // The main worktree is untouched by the linked worktree's merge.
    let in_main = repo.read();
    assert_eq!(in_main.phase, Phase::Clean);
    match &in_main.head {
        Head::Branch { name, .. } => assert_eq!(name.0, "main"),
        other => panic!("unexpected head {other:?}"),
    }
    // And the index ids differ: each worktree has its own index.
    assert_ne!(in_main.index, in_linked.index);
}

#[test]
fn index_id_tracks_the_index_even_with_skip_hash() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("skiphash");
    repo.git(&["config", "index.skipHash", "true"]);
    repo.commit_file("a.txt", "one\n", "first");
    repo.write("b.txt", "two\n");
    repo.git(&["add", "b.txt"]);
    let index = fs::read(repo.dir.join(".git/index")).unwrap();
    assert!(
        index[index.len() - 20..].iter().all(|byte| *byte == 0),
        "git did not skip the index hash"
    );
    let before = repo.read().index;
    // The id is the checksum git would have written, never the zero trailer.
    assert!(
        matches!(&before, IndexId::Checksum(oid) if !oid.as_hex().starts_with(&"0".repeat(24)))
    );
    repo.write("c.txt", "three\n");
    repo.git(&["add", "c.txt"]);
    let after = repo.read().index;
    assert_ne!(before, after);
    // The write check uses the same id.
    assert_eq!(precondition::current(&repo.paths()).unwrap().index, after);
}

#[test]
fn skip_hash_ids_depend_on_the_content() {
    let sandbox = Sandbox::new();
    let write = |name: &str, body: &[u8], trailer: u8, mtime_secs: u64| {
        let path = sandbox.root.join(name);
        let mut bytes = body.to_vec();
        bytes.extend([trailer; 20]);
        fs::write(&path, bytes).unwrap();
        let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.set_modified(UNIX_EPOCH + std::time::Duration::from_secs(mtime_secs))
            .unwrap();
        precondition::index_id(&path, 20).unwrap()
    };
    let base = write("base", b"xxxxxxxx", 0, 1_000);
    assert_eq!(base, write("same", b"xxxxxxxx", 0, 1_000));
    assert_ne!(
        base,
        write("longer", b"xxxxxxxxx", 0, 1_000),
        "size must count"
    );
    // P15a regression for F1 `D3`: same size, same mtime, other bytes (a
    // restage within one tick of a coarse clock) is another index.
    assert_ne!(
        base,
        write("restaged", b"xxxxxxxy", 0, 1_000),
        "content must count"
    );
    // The content is the identity; the clock is not part of it.
    assert_eq!(base, write("touched", b"xxxxxxxx", 0, 1_001));
    // A SHA-256 repo's (32-byte) trailer: the digest is padded to its width.
    let path = sandbox.root.join("wide");
    let mut bytes = b"xxxxxxxx".to_vec();
    bytes.extend([0; 32]);
    fs::write(&path, bytes).unwrap();
    let wide = precondition::index_id(&path, 32).unwrap();
    assert!(matches!(&wide, IndexId::Checksum(oid)
        if oid.as_hex().len() == 64 && oid.as_hex().ends_with(&"0".repeat(24))));
    // A real trailer is used as is, whatever the size and mtime.
    let real = write("real", b"xxxxxxxx", 0xab, 1_000);
    assert_eq!(real, write("real2", b"xxxxxxxxxxxx", 0xab, 5_000));
    assert!(matches!(&real, IndexId::Checksum(oid) if oid.as_hex() == "ab".repeat(20)));
}

/// P15a regression for F1 `D3` (Bend `refute_g2`, lemma `R02`), with real
/// git: under `index.skipHash=true` another process restages a tracked file
/// with same-size bytes within one tick of a coarse clock (FAT32, exFAT; the
/// mtime is set back as a stand-in). The guard must see the change.
#[test]
fn skip_hash_guard_sees_a_same_size_restage_within_one_tick() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("skiphash-tick");
    repo.git(&["config", "index.skipHash", "true"]);
    repo.commit_file("a.txt", "one\n", "first");
    repo.write("a.txt", "two\n");
    repo.git(&["add", "a.txt"]);
    let index = repo.dir.join(".git/index");
    let tick = fs::metadata(&index).unwrap().modified().unwrap();
    let size = fs::metadata(&index).unwrap().len();
    let expect = precondition::current(&repo.paths()).unwrap();

    repo.write("a.txt", "six\n");
    repo.git(&["add", "a.txt"]);
    fs::OpenOptions::new()
        .write(true)
        .open(&index)
        .unwrap()
        .set_modified(tick)
        .unwrap();
    assert_eq!(fs::metadata(&index).unwrap().len(), size);
    assert_eq!(fs::metadata(&index).unwrap().modified().unwrap(), tick);

    let found = precondition::current(&repo.paths()).unwrap();
    assert_ne!(found.index, expect.index, "index id missed a real change");
    let failure = precondition::check(&repo.paths(), &expect).unwrap_err();
    assert_eq!(failure.class, ErrorClass::PreconditionChanged);
}

#[test]
fn read_state_command_becomes_state_read_or_read_failed() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("glue");
    repo.commit_file("a.txt", "one\n", "first");
    let read = CoreCommand::ReadState {
        read: ReadId(7),
        scope: ReadScope::full(),
    };
    match execute_read(&repo.paths(), &read) {
        Some(Event::StateRead { read, disk }) => {
            assert_eq!(read, ReadId(7));
            assert_eq!(disk, repo.read());
        }
        other => panic!("unexpected event {other:?}"),
    }

    let missing = RepoPaths {
        workdir: sandbox.root.join("nothing"),
        git_dir: sandbox.root.join("nothing/.git"),
    };
    match execute_read(&missing, &read) {
        Some(Event::ReadFailed { read, failure }) => {
            assert_eq!(read, ReadId(7));
            assert_eq!(failure.class, ErrorClass::Bug);
        }
        other => panic!("unexpected event {other:?}"),
    }

    // Writes are not reads.
    let cancel = CoreCommand::CancelOp(OpId(1));
    assert!(execute_read(&repo.paths(), &cancel).is_none());
    let write = CoreCommand::RunGit {
        op: OpId(2),
        args: GitArgs::Commit {
            message: "x".into(),
            amend: false,
        },
        expect: precondition::current(&repo.paths()).unwrap(),
    };
    assert!(execute_read(&repo.paths(), &write).is_none());
}

#[test]
fn f5_2_intent_to_add_over_head_path_reports_deleted_and_added() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("ita-over-head");
    repo.commit_file("a.txt", "base\n", "base");
    // Create an index containing `ita.txt` as intent-to-add, save its bytes,
    // then commit `ita.txt` into HEAD and restore the saved index (reproducing
    // the exact F5-2 sequence from `specs/FINDINGS.md`).
    repo.write("ita.txt", "intent\n");
    repo.git(&["add", "-N", "--", "ita.txt"]);
    let saved_index = fs::read(repo.paths().git_dir.join("index")).unwrap();
    repo.git(&["add", "--", "ita.txt"]);
    repo.git(&["commit", "-q", "-m", "commit ita"]);
    fs::write(repo.paths().git_dir.join("index"), &saved_index).unwrap();

    // Verify git CLI oracle agrees: `DA ita.txt`.
    let porcelain = repo.git(&["status", "--porcelain=v1"]);
    assert!(
        porcelain.lines().any(|l| l == "DA ita.txt"),
        "expected git oracle to report `DA ita.txt`, got:\n{porcelain}"
    );

    let disk = repo.read();
    let entry = disk
        .status
        .entries
        .iter()
        .find(|e| e.path.0 == "ita.txt")
        .expect("ita.txt in status");
    assert_eq!(entry.staged, Some(invoke_core::FileChange::Deleted));
    assert_eq!(entry.unstaged, Some(invoke_core::FileChange::Added));
}

/// The same entry with the file also gone from disk: git reports `DD`. The
/// worktree half is then "deleted", not "intent to add", so the staged half
/// has to come from the index entry's own flag.
#[test]
fn an_intent_to_add_entry_over_a_head_path_is_deleted_on_both_sides_without_its_file() {
    let sandbox = Sandbox::new();
    let repo = sandbox.repo("ita-over-head-gone");
    repo.commit_file("x.txt", "base\n", "base");
    repo.git(&["rm", "-q", "--cached", "--", "x.txt"]);
    repo.git(&["add", "-N", "--", "x.txt"]);
    fs::remove_file(repo.paths().workdir.join("x.txt")).unwrap();

    let porcelain = repo.git(&["status", "--porcelain=v1"]);
    assert_eq!(porcelain.trim_end(), "DD x.txt", "the git oracle");

    let disk = repo.read();
    let entries: Vec<_> = disk
        .status
        .entries
        .iter()
        .map(|e| (e.path.0.as_str(), e.staged.clone(), e.unstaged.clone()))
        .collect();
    let deleted = Some(invoke_core::FileChange::Deleted);
    assert_eq!(entries, [("x.txt", deleted.clone(), deleted)]);
}
