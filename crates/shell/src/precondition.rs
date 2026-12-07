//! What a write expects to find on disk, read fresh just before it runs
//! (rule 5, law 12).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::SystemTime;

use invoke_core::{BranchName, ErrorClass, Expect, Failure, Head, IndexId, Oid, RefValue};

/// Where a repo lives. For a linked worktree `git_dir` is the worktree's own
/// git dir, which holds its `HEAD`, `index` and `index.lock`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoPaths {
    pub workdir: PathBuf,
    pub git_dir: PathBuf,
}

/// Reads the current head and index id: the values a write must match.
pub fn current(paths: &RepoPaths) -> Result<Expect, String> {
    let repo = open(paths)?;
    let head = read_head(&repo)?;
    let hash_len = repo.object_hash().len_in_bytes();
    let index = index_id(&paths.git_dir.join("index"), hash_len)
        .map_err(|error| format!("read index: {error}"))?;
    Ok(Expect { head, index })
}

static USER_CONFIG: AtomicBool = AtomicBool::new(false);

/// Makes reads honour the user's and the system's git config, as git does
/// (`core.autocrlf`, `core.excludesFile`, ...). Off by default, so tests are
/// the same on every machine; the app turns it on at start-up. The repo's own
/// config always applies.
pub fn use_user_config(on: bool) {
    USER_CONFIG.store(on, Ordering::Relaxed);
}

pub(crate) fn options() -> gix::open::Options {
    if USER_CONFIG.load(Ordering::Relaxed) {
        gix::open::Options::default()
    } else {
        gix::open::Options::isolated()
    }
}

/// Opens the repo whose own git dir is `paths.git_dir`. See [`use_user_config`]
/// for which config applies.
pub(crate) fn open(paths: &RepoPaths) -> Result<gix::Repository, String> {
    gix::open_opts(&paths.git_dir, options())
        .map_err(|error| format!("open {}: {error}", paths.git_dir.display()))
}

/// Opens the repo through its working tree, which a status read needs.
/// Opening by git dir alone knows no worktree when the git dir is
/// elsewhere (`--separate-git-dir`) or a linked worktree's own.
pub(crate) fn open_with_worktree(paths: &RepoPaths) -> Result<gix::Repository, String> {
    gix::open_opts(&paths.workdir, options())
        .map_err(|error| format!("open {}: {error}", paths.workdir.display()))
}

/// P10: fallback opener when `filter.lfs.*` is configured (with `required=true`)
/// but `git-lfs` is not installed, so read-only status/diff inspection still
/// succeeds instead of failing on the missing external filter process.
pub(crate) fn open_with_worktree_without_lfs_filter(
    paths: &RepoPaths,
) -> Result<gix::Repository, String> {
    let mut repo = open_with_worktree(paths)?;
    {
        let mut cfg = repo.config_snapshot_mut();
        while cfg.remove_section("filter", Some("lfs".into())).is_some() {}
    }
    Ok(repo)
}

/// What `HEAD` says, as the core's [`Head`].
pub(crate) fn read_head(repo: &gix::Repository) -> Result<Head, String> {
    let head = repo.head().map_err(|error| format!("read HEAD: {error}"))?;
    Ok(match head.kind {
        gix::head::Kind::Symbolic(reference) => {
            let name = branch_name(reference.name.as_bstr().to_string());
            match reference.target.try_id() {
                Some(id) => Head::Branch {
                    name,
                    oid: oid(id)?,
                },
                None => return Err("HEAD points at a symbolic ref chain".into()),
            }
        }
        gix::head::Kind::Unborn(name) => Head::Unborn(branch_name(name.as_bstr().to_string())),
        gix::head::Kind::Detached { target, .. } => Head::Detached(oid(&target)?),
    })
}

/// The checksum in the index file's trailer: the last `hash_len` bytes.
///
/// With `index.skipHash=true` (also set by `feature.manyFiles`) git writes an
/// all-zero trailer, which never changes. Then the id is the SHA-1 of the
/// bytes before the trailer, which is the checksum git would have written
/// (padded with zeros to the hash width in a SHA-256 repo). The file's size
/// and modification time are not enough: on a filesystem with a coarse clock
/// (FAT32, exFAT, some network shares) another process can restage a file
/// with same-size bytes within one tick, and the guard and undo would accept
/// over the change (F1 `D3`, Bend lemma `R02`).
pub fn index_id(index: &Path, hash_len: usize) -> io::Result<IndexId> {
    let mut file = match File::open(index) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(IndexId::Absent),
        Err(error) => return Err(error),
    };
    let len = file.metadata()?.len();
    if len < hash_len as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "index shorter than its checksum",
        ));
    }
    file.seek(SeekFrom::End(-(hash_len as i64)))?;
    let mut trailer = vec![0; hash_len];
    file.read_exact(&mut trailer)?;
    let hex = if trailer.iter().all(|byte| *byte == 0) {
        // git renames a new index into place, so the open file stays the
        // one whose trailer was just read.
        file.seek(SeekFrom::Start(0))?;
        let digest = content_digest(&mut file, len - hash_len as u64)?;
        format!("{digest:0<width$}", width = hash_len * 2)
    } else {
        trailer.iter().map(|byte| format!("{byte:02x}")).collect()
    };
    Oid::from_hex(&hex)
        .map(IndexId::Checksum)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, format!("{error:?}")))
}

/// SHA-1 (hex) of the next `len` bytes of `file`, read in bounded chunks.
fn content_digest(file: &mut File, len: u64) -> io::Result<String> {
    let mut hasher = gix::hash::hasher(gix::hash::Kind::Sha1);
    let mut buffer = vec![0; 64 * 1024];
    let mut left = len;
    while left > 0 {
        let take = buffer
            .len()
            .min(usize::try_from(left).unwrap_or(usize::MAX));
        file.read_exact(&mut buffer[..take])?;
        hasher.update(&buffer[..take]);
        left -= take as u64;
    }
    let id = hasher
        .try_finalize()
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
    Ok(id.to_hex().to_string())
}

/// Refuses a write when `index.lock` is held or disk moved since the core's
/// snapshot. git takes the lock itself and refuses if someone beats us to
/// it, which [`crate::classify`] reports the same way.
pub fn check(paths: &RepoPaths, expect: &Expect) -> Result<(), Failure> {
    let refuse = |details: String| Failure {
        class: ErrorClass::PreconditionChanged,
        details,
    };
    let lock = paths.git_dir.join("index.lock");
    if lock.exists() {
        probe_emit!(crate::probe::ShellStep::CheckLock { free: false });
        return Err(refuse(format!(
            "{} exists: another git process is running",
            lock.display()
        )));
    }
    probe_emit!(crate::probe::ShellStep::CheckLock { free: true });
    let result = check_values(paths, expect);
    probe_emit!(crate::probe::ShellStep::CheckValues { ok: result.is_ok() });
    result
}

fn check_values(paths: &RepoPaths, expect: &Expect) -> Result<(), Failure> {
    let refuse = |details| Failure {
        class: ErrorClass::PreconditionChanged,
        details,
    };
    let found = current(paths).map_err(|error| Failure {
        class: ErrorClass::Bug,
        details: error,
    })?;
    if found.head != expect.head {
        return Err(refuse(format!(
            "HEAD moved: expected {:?}, found {:?}",
            expect.head, found.head
        )));
    }
    if found.index != expect.index {
        return Err(refuse(format!(
            "index changed: expected {:?}, found {:?}",
            expect.index, found.index
        )));
    }
    Ok(())
}

/// [`check_values`] for a write that depends on the index only (a patch
/// applied with `--cached`): `HEAD` is not compared.
fn check_index(paths: &RepoPaths, expect: &IndexId) -> Result<(), Failure> {
    let found = current(paths).map_err(|error| Failure {
        class: ErrorClass::Bug,
        details: error,
    })?;
    if found.index != *expect {
        return Err(Failure {
            class: ErrorClass::PreconditionChanged,
            details: format!(
                "index changed: expected {expect:?}, found {:?}",
                found.index
            ),
        });
    }
    Ok(())
}

/// Copies `.git/index` to `copy`, a private index a git run under
/// [`IndexLock`] writes instead (`GIT_INDEX_FILE`). The copy keeps the
/// index's modification time: git compares entry stat times with it to
/// decide which files need rehashing despite matching stat data. Nothing is
/// copied when the index is absent; git then starts from an empty one.
pub(crate) fn copy_index(paths: &RepoPaths, expect: &IndexId, copy: &Path) -> io::Result<()> {
    if *expect == IndexId::Absent {
        return Ok(());
    }
    let original = paths.git_dir.join("index");
    let modified = original.metadata()?.modified()?;
    fs::copy(original, copy)?;
    OpenOptions::new()
        .write(true)
        .open(copy)?
        .set_modified(modified)
}

/// The bytes and modification time of a private index after git ran on
/// it, ready for [`IndexLock::replace`]. An absent copy reads as empty,
/// which `replace` installs as an absent index.
pub(crate) fn read_copy(copy: &Path) -> io::Result<(Vec<u8>, Option<SystemTime>)> {
    match fs::read(copy) {
        Ok(bytes) => Ok((bytes, Some(copy.metadata()?.modified()?))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok((Vec::new(), None)),
        Err(error) => Err(error),
    }
}

/// Hold Git's index lock across a guarded write. Git commands inside this
/// guard must use a private index if they need to write it.
///
/// The lock is ours only while the file at `index.lock` is the one we
/// created: if something deleted it (a stale-lock removal, another tool) and
/// another process created its own, renaming or deleting `index.lock` would
/// act on *their* file. So [`IndexLock::replace`] and `Drop` first check that
/// the path still names our file (F1 `A7`). On Windows the file is also
/// opened without `FILE_SHARE_DELETE`, so nobody can delete or rename it
/// while we hold it.
pub(crate) struct IndexLock {
    path: Option<PathBuf>,
    file: Option<File>,
    #[cfg(feature = "trace-probe")]
    emit_release: bool,
}

impl IndexLock {
    pub(crate) fn acquire(paths: &RepoPaths, expect: &Expect) -> Result<Self, Failure> {
        #[cfg_attr(not(feature = "trace-probe"), allow(unused_mut))]
        let mut lock = match Self::take(paths) {
            Ok(lock) => lock,
            Err(failure) => {
                probe_emit!(crate::probe::ShellStep::LockAcquire { ok: false });
                return Err(failure);
            }
        };
        if let Err(failure) = check_values(paths, expect) {
            probe_emit!(crate::probe::ShellStep::LockAcquire { ok: false });
            drop(lock);
            return Err(failure);
        }
        #[cfg(feature = "trace-probe")]
        {
            lock.emit_release = true;
        }
        probe_emit!(crate::probe::ShellStep::LockAcquire { ok: true });
        Ok(lock)
    }

    /// [`IndexLock::acquire`] for a write that depends on the index only.
    pub(crate) fn acquire_index(paths: &RepoPaths, expect: &IndexId) -> Result<Self, Failure> {
        #[cfg_attr(not(feature = "trace-probe"), allow(unused_mut))]
        let mut lock = match Self::take(paths) {
            Ok(lock) => lock,
            Err(failure) => {
                probe_emit!(crate::probe::ShellStep::LockAcquire { ok: false });
                return Err(failure);
            }
        };
        if let Err(failure) = check_index(paths, expect) {
            probe_emit!(crate::probe::ShellStep::LockAcquire { ok: false });
            drop(lock);
            return Err(failure);
        }
        #[cfg(feature = "trace-probe")]
        {
            lock.emit_release = true;
        }
        probe_emit!(crate::probe::ShellStep::LockAcquire { ok: true });
        Ok(lock)
    }

    fn take(paths: &RepoPaths) -> Result<Self, Failure> {
        let path = paths.git_dir.join("index.lock");
        let file = create_lock_file(&path).map_err(|error| Failure {
            class: if error.kind() == io::ErrorKind::AlreadyExists {
                ErrorClass::PreconditionChanged
            } else {
                ErrorClass::Environment
            },
            details: format!("{}: {error}", path.display()),
        })?;
        Ok(Self {
            path: Some(path),
            file: Some(file),
            #[cfg(feature = "trace-probe")]
            emit_release: false,
        })
    }

    pub(crate) fn verify(&self, paths: &RepoPaths, expect: &Expect) -> Result<(), Failure> {
        let result = check_values(paths, expect);
        probe_emit!(crate::probe::ShellStep::LockVerify { ok: result.is_ok() });
        result
    }

    /// Whether the guarded write still stands where it started: our lock
    /// file is still the one at `index.lock` and the index id is still
    /// `expect`. A write that failed while this holds failed on its own
    /// account; one that failed while it does not ran into another process
    /// (F1 `A5`). A lock that is no longer ours is given up.
    pub(crate) fn still_holds(
        &mut self,
        paths: &RepoPaths,
        expect: &IndexId,
    ) -> Result<(), Failure> {
        let result = self
            .ensure_ours(None)
            .and_then(|()| check_index(paths, expect));
        probe_emit!(crate::probe::ShellStep::LockVerify { ok: result.is_ok() });
        result
    }

    /// Install an index using Git's lock-and-rename protocol. An empty
    /// snapshot denotes an absent index.
    ///
    /// Refused with `PreconditionChanged`, without renaming or deleting
    /// anything, when `index.lock` is no longer the file we created.
    pub(crate) fn replace(
        mut self,
        git_dir: &Path,
        bytes: &[u8],
        modified: Option<SystemTime>,
    ) -> Result<(), Failure> {
        let result = self.replace_inner(git_dir, bytes, modified);
        probe_emit!(crate::probe::ShellStep::LockInstall { ok: result.is_ok() });
        result
    }

    fn replace_inner(
        &mut self,
        git_dir: &Path,
        bytes: &[u8],
        modified: Option<SystemTime>,
    ) -> Result<(), Failure> {
        let environment = |error: io::Error| Failure {
            class: ErrorClass::Environment,
            details: error.to_string(),
        };
        let index = git_dir.join("index");
        if bytes.is_empty() {
            self.ensure_ours(None)?;
            return match fs::remove_file(index) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                result => result.map_err(environment),
            };
        }
        let path = self.path.clone().expect("owned lock");
        let file = self.file.as_mut().expect("open lock file");
        file.write_all(bytes).map_err(environment)?;
        if let Some(modified) = modified {
            file.set_modified(modified).map_err(environment)?;
        }
        file.sync_all().map_err(environment)?;
        // On Unix the file stays open across the check and the rename, so
        // its inode cannot be reused by a file created in between. Windows
        // cannot rename a file we hold open without `FILE_SHARE_DELETE`, so
        // the handle is closed first and the path is compared with the file
        // we just wrote.
        #[cfg(windows)]
        let written = {
            let written = file.metadata().map_err(environment)?;
            drop(self.file.take());
            Some(written)
        };
        #[cfg(not(windows))]
        let written = None;
        self.ensure_ours(written.as_ref())?;
        fs::rename(&path, index).map_err(environment)?;
        self.path = None;
        Ok(())
    }

    /// `PreconditionChanged` unless `index.lock` is still our file: the one
    /// whose metadata is `written` (after we closed it), else the one we
    /// hold open. When it is not, the lock is given up without touching the
    /// path, so someone else's lock is never renamed or deleted.
    fn ensure_ours(&mut self, written: Option<&fs::Metadata>) -> Result<(), Failure> {
        let path = self.path.as_ref().expect("owned lock");
        let found = fs::symlink_metadata(path);
        let ours = match (&found, written, self.file.as_ref()) {
            (Ok(found), Some(written), _) => same_file(written, found),
            (Ok(found), None, Some(file)) => {
                file.metadata().is_ok_and(|held| same_file(&held, found))
            }
            _ => false,
        };
        if ours {
            return Ok(());
        }
        let details = format!(
            "{} is no longer the lock this write created: another process removed it{}",
            path.display(),
            if found.is_ok() {
                " and created its own"
            } else {
                ""
            }
        );
        self.path = None;
        drop(self.file.take());
        Err(Failure {
            class: ErrorClass::PreconditionChanged,
            details,
        })
    }
}

/// Creates `index.lock` exclusively. On Windows other processes may read and
/// write it but not delete or rename it while we hold it (F1 `A7`).
fn create_lock_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ | FILE_SHARE_WRITE, without FILE_SHARE_DELETE.
        const SHARE_READ_WRITE: u32 = 0x1 | 0x2;
        options.share_mode(SHARE_READ_WRITE);
    }
    options.open(path)
}

/// Whether two metadata describe the same file: device and inode on Unix.
#[cfg(unix)]
fn same_file(held: &fs::Metadata, found: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    held.dev() == found.dev() && held.ino() == found.ino()
}

/// Std has no stable file id on Windows (`file_index` is unstable), so the
/// files are compared by size, write time and creation time. Deletion is
/// denied while we hold the file, so the path can only have changed in the
/// instant between closing it and renaming it.
#[cfg(windows)]
fn same_file(held: &fs::Metadata, found: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    found.is_file()
        && held.file_size() == found.file_size()
        && held.last_write_time() == found.last_write_time()
        && held.creation_time() == found.creation_time()
}

/// Other platforms: the best std offers without an inode.
#[cfg(not(any(unix, windows)))]
fn same_file(held: &fs::Metadata, found: &fs::Metadata) -> bool {
    found.is_file() && held.len() == found.len() && held.modified().ok() == found.modified().ok()
}

impl Drop for IndexLock {
    fn drop(&mut self) {
        let had_path = self.path.is_some();
        // A lock that is no longer ours is left alone (`ensure_ours` gives
        // it up); ours is closed and deleted.
        if self.path.is_some() && self.file.is_some() && self.ensure_ours(None).is_err() {
            #[cfg(feature = "trace-probe")]
            if self.emit_release {
                crate::probe::emit(crate::probe::ShellStep::LockReleased);
            }
            return;
        }
        drop(self.file.take());
        if let Some(path) = &self.path {
            let _ = fs::remove_file(path);
        }
        #[cfg(feature = "trace-probe")]
        if had_path && self.emit_release {
            crate::probe::emit(crate::probe::ShellStep::LockReleased);
        }
        let _ = had_path;
    }
}

/// Private scratch space on the same filesystem as a planned rename.
pub(crate) struct ScratchDir(pub PathBuf);

impl ScratchDir {
    pub(crate) fn for_index(paths: &RepoPaths) -> io::Result<Self> {
        Self::for_repo(paths, false)
    }

    pub(crate) fn for_worktree(paths: &RepoPaths) -> io::Result<Self> {
        Self::for_repo(paths, true)
    }

    fn for_repo(paths: &RepoPaths, needs_rename: bool) -> io::Result<Self> {
        let workdir = fs::canonicalize(&paths.workdir)?;
        let git_dir = fs::canonicalize(&paths.git_dir)?;
        let dot_git = paths.workdir.join(".git");
        let ordinary_git_dir = fs::symlink_metadata(&dot_git).is_ok_and(|m| m.is_dir())
            && fs::canonicalize(&dot_git).is_ok_and(|path| path == git_dir);
        if (ordinary_git_dir || !git_dir.starts_with(&workdir))
            && (!needs_rename || same_volume(&git_dir, &workdir)?)
        {
            return Self::create(&paths.git_dir);
        }

        // A separate git dir can be inside the worktree without being
        // protected by Git. Use the system temp directory only if it is
        // outside the worktree and meets the atomic rename requirement.
        let temp = std::env::temp_dir();
        let canonical_temp = fs::canonicalize(&temp)?;
        if !canonical_temp.starts_with(&workdir)
            && (!needs_rename || same_volume(&canonical_temp, &workdir)?)
        {
            return Self::create(&temp);
        }

        Err(io::Error::other(
            "no safe scratch directory outside the worktree on the required volume",
        ))
    }

    pub(crate) fn create(parent: &Path) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        // Git children resolve paths from the worktree, including when temp is relative.
        let parent = std::path::absolute(parent)?;
        let builder = fs::DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            use std::os::unix::fs::DirBuilderExt;
            // The system temp root can be shared with other users.
            let mut builder = builder;
            builder.mode(0o700);
            builder
        };
        loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!(".invoke-{}-{id}", std::process::id()));
            match builder.create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }
}

#[cfg(unix)]
fn same_volume(a: &Path, b: &Path) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    Ok(fs::metadata(a)?.dev() == fs::metadata(b)?.dev())
}

/// Both paths resolve to the same volume mount point. `GetVolumePathNameW`
/// only reads path components, so nothing is opened.
#[cfg(windows)]
fn same_volume(a: &Path, b: &Path) -> io::Result<bool> {
    use windows_sys::Win32::Storage::FileSystem::GetVolumePathNameW;
    let volume = |path: &Path| -> io::Result<Vec<u16>> {
        let wide = verbatim_path(path)?;
        let mut buffer = vec![0u16; wide.len() + 1];
        // SAFETY: `wide` is NUL-terminated and `buffer` holds as many units
        // as the path itself plus one, which bounds the mount point's length.
        let done =
            unsafe { GetVolumePathNameW(wide.as_ptr(), buffer.as_mut_ptr(), buffer.len() as u32) };
        if done == 0 {
            return Err(io::Error::last_os_error());
        }
        let end = buffer
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(buffer.len());
        buffer.truncate(end);
        Ok(String::from_utf16_lossy(&buffer)
            .to_lowercase()
            .encode_utf16()
            .collect())
    };
    Ok(volume(a)? == volume(b)?)
}

#[cfg(not(any(unix, windows)))]
fn same_volume(_: &Path, _: &Path) -> io::Result<bool> {
    Ok(false)
}

/// A NUL-terminated Win32 path that also supports paths over MAX_PATH.
#[cfg(windows)]
pub(crate) fn verbatim_path(path: &Path) -> io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;

    let absolute: Vec<u16> = std::path::absolute(path)?
        .as_os_str()
        .encode_wide()
        .map(|unit| {
            if unit == u16::from(b'/') {
                u16::from(b'\\')
            } else {
                unit
            }
        })
        .collect();
    let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
    let mut wide = if absolute.starts_with(&units(r"\\?\")) {
        absolute
    } else if let Some(share) = absolute.strip_prefix(&units(r"\\")[..]) {
        [units(r"\\?\UNC\"), share.to_vec()].concat()
    } else {
        [units(r"\\?\"), absolute].concat()
    };
    wide.push(0);
    Ok(wide)
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Refuses a write when a ref it names is not where the core saw it (`None`:
/// not there at all). Read through gix, fresh.
pub fn check_refs(paths: &RepoPaths, expected: &[RefValue]) -> Result<(), Failure> {
    if expected.is_empty() {
        return Ok(());
    }
    let result = check_refs_silent(paths, expected);
    probe_emit!(crate::probe::ShellStep::CheckRefs { ok: result.is_ok() });
    result
}

/// Same ref comparison as [`check_refs`], without emitting a precondition
/// probe (used by post-run `Job::pushed` / `Job::landed` queries).
pub(crate) fn check_refs_silent(paths: &RepoPaths, expected: &[RefValue]) -> Result<(), Failure> {
    if expected.is_empty() {
        return Ok(());
    }
    check_refs_inner(paths, expected)
}

fn check_refs_inner(paths: &RepoPaths, expected: &[RefValue]) -> Result<(), Failure> {
    let bug = |details: String| Failure {
        class: ErrorClass::Bug,
        details,
    };
    let repo = open(paths).map_err(bug)?;
    for item in expected {
        let found = match repo.try_find_reference(item.name.0.as_str()) {
            Ok(Some(mut reference)) => {
                // The same value `read_refs` records: a direct ref's own
                // target (for an annotated tag, the tag object, not the
                // commit under it), a symbolic ref's final id.
                let id = match reference.try_id() {
                    Some(id) => id.detach(),
                    None => reference
                        .peel_to_id()
                        .map_err(|error| bug(format!("read {}: {error}", item.name.0)))?
                        .detach(),
                };
                Some(oid(&id).map_err(bug)?)
            }
            Ok(None) => None,
            Err(error) => return Err(bug(format!("read {}: {error}", item.name.0))),
        };
        if found != item.oid {
            return Err(Failure {
                class: ErrorClass::PreconditionChanged,
                details: format!(
                    "{} moved: expected {:?}, found {:?}",
                    item.name.0, item.oid, found
                ),
            });
        }
    }
    Ok(())
}

/// Refuses a stash write when the entry at `stash@{index}` is not the stash
/// with commit id `id` any more (someone saved, popped or dropped one since
/// the core read the list). Read fresh through gix.
pub fn check_stash(paths: &RepoPaths, index: usize, id: &Oid) -> Result<(), Failure> {
    let fail = |class, details: String| Failure { class, details };
    let repo = open(paths).map_err(|error| fail(ErrorClass::Bug, error))?;
    let stashes = crate::read::read_stashes(&repo).map_err(|error| fail(ErrorClass::Bug, error))?;
    let result = match stashes.get(index) {
        Some(entry) if entry.id == *id => Ok(()),
        found => Err(fail(
            ErrorClass::PreconditionChanged,
            format!(
                "stash moved: expected {id} at stash@{{{index}}}, found {}",
                found.map_or("nothing".to_owned(), |entry| entry.id.to_string())
            ),
        )),
    };
    probe_emit!(crate::probe::ShellStep::CheckStash { ok: result.is_ok() });
    result
}

fn branch_name(full: String) -> BranchName {
    match full.strip_prefix("refs/heads/") {
        Some(short) => BranchName(short.to_owned()),
        None => BranchName(full),
    }
}

pub(crate) fn oid(id: &gix::oid) -> Result<Oid, String> {
    Oid::from_hex(&id.to_hex().to_string()).map_err(|error| format!("{id}: {error:?}"))
}

/// Task 17: deletes `index.lock` in the git dir, the leftover of a git that
/// was killed or crashed. It removes that one file and nothing else, and says
/// whether there was one. The core asks for it only after the user agreed and
/// when none of our own operations is running.
pub fn remove_index_lock(paths: &RepoPaths) -> io::Result<bool> {
    let result = match std::fs::remove_file(paths.git_dir.join("index.lock")) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    };
    probe_emit!(crate::probe::ShellStep::RemoveLockDone);
    result
}

#[cfg(test)]
mod lock_tests {
    use super::*;

    #[test]
    fn only_the_index_lock_is_removed() {
        let dir = std::env::temp_dir().join(format!("invoke-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let paths = RepoPaths {
            workdir: dir.clone(),
            git_dir: dir.clone(),
        };
        assert!(!remove_index_lock(&paths).unwrap());
        for name in ["index.lock", "HEAD.lock", "index"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        assert!(remove_index_lock(&paths).unwrap());
        assert!(!dir.join("index.lock").exists());
        assert!(dir.join("HEAD.lock").exists() && dir.join("index").exists());
        assert!(!remove_index_lock(&paths).unwrap());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("invoke-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn held(git_dir: &Path) -> IndexLock {
        let path = git_dir.join("index.lock");
        IndexLock {
            file: Some(create_lock_file(&path).unwrap()),
            path: Some(path),
            #[cfg(feature = "trace-probe")]
            emit_release: false,
        }
    }

    #[test]
    fn our_own_lock_is_installed_over_the_index() {
        let dir = scratch("lock-own");
        fs::write(dir.join("index"), b"old").unwrap();
        held(&dir).replace(&dir, b"new index", None).unwrap();
        assert_eq!(fs::read(dir.join("index")).unwrap(), b"new index");
        assert!(!dir.join("index.lock").exists());
        // And a lock given up unused is deleted.
        drop(held(&dir));
        assert!(!dir.join("index.lock").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// P15a regression for F1 `A7` (replay R6, Linux shell half): a delayed
    /// stale-lock removal deletes our `index.lock`, another process creates
    /// its own, and `replace` must not rename that file over `.git/index`
    /// (nor delete it when the lock is dropped).
    #[cfg(unix)]
    #[test]
    fn a_foreign_lock_is_never_renamed_over_the_index() {
        let dir = scratch("lock-foreign");
        fs::write(dir.join("index"), b"the user's index").unwrap();
        let lock = held(&dir);
        assert!(
            remove_index_lock(&RepoPaths {
                workdir: dir.clone(),
                git_dir: dir.clone(),
            })
            .unwrap()
        );
        fs::write(dir.join("index.lock"), b"foreign").unwrap();

        let failure = lock.replace(&dir, b"our new index", None).unwrap_err();
        assert_eq!(
            failure.class,
            ErrorClass::PreconditionChanged,
            "{failure:?}"
        );
        assert_eq!(fs::read(dir.join("index")).unwrap(), b"the user's index");
        assert_eq!(fs::read(dir.join("index.lock")).unwrap(), b"foreign");

        // Removing the index (an absent snapshot) is refused the same way.
        let lock = held_after_swap(&dir);
        let failure = lock.replace(&dir, b"", None).unwrap_err();
        assert_eq!(failure.class, ErrorClass::PreconditionChanged);
        assert!(dir.join("index").exists());

        // A lock dropped after the swap leaves the foreign file alone.
        drop(held_after_swap(&dir));
        assert_eq!(fs::read(dir.join("index.lock")).unwrap(), b"foreign");
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Takes the lock, then lets "another process" swap in its own file.
    #[cfg(unix)]
    fn held_after_swap(dir: &Path) -> IndexLock {
        let _ = fs::remove_file(dir.join("index.lock"));
        let lock = held(dir);
        fs::remove_file(dir.join("index.lock")).unwrap();
        fs::write(dir.join("index.lock"), b"foreign").unwrap();
        lock
    }
}
