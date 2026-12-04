//! The decision recorder (F4): during one sequence it notes, for every
//! decision point, the inputs the harness observed itself (git CLI and
//! plain file reads in the app repo, never the app's state) and the
//! decision the app took; at the end of the sequence every case goes to
//! `specs/bend/decisions/RUN.bend` in one frame.
//!
//! The wire format is `specs/bend/decisions/WIRE.bend` (frame `IGCF`
//! version 1, mode 40); every layout below names the WIRE line it follows.
//! The recorder decides nothing: the only checks here are the abstraction
//! tests of `docs/phases/F4-decision-invariants.md` §2 (tests 3 to 6), which
//! panic with `abstraction:` when the observation and the app disagree in a
//! way that makes the case meaningless.
//!
//! Closed enums numbered here and in `REF.bend` in the same order:
//! [`request_kind`] (`WriteRequest`) and [`args_kind`] (`GitArgs`), both in
//! declaration order of `crates/core/src/ops.rs`, with
//! `CreateBranch { switch: true }` numbered right after `switch: false`
//! (as `REF.bend` `WReq`/`GArg`) because `may_kill` tells the two apart.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use invoke_core::{
    ConflictRefusal, ErrorClass, GitArgs, HeadRestore, HeadTarget, IndexEffect, Irreversible,
    OpOutcome, Operation, Refusal, Reversal, Reversible, UndoEntry, UndoMoved, UndoReplay,
    WriteRequest,
};

use crate::gitdir::RepoDir;

/// The frame mode for decision cases (WIRE `40`).
pub const MODE_DECISIONS: u64 = 40;
/// The echo mode (WIRE `0`).
pub const MODE_ECHO: u64 = 0;

// ---------------------------------------------------------------- interner

/// Per-sequence interning of observed values (WIRE "values"): equal bytes
/// Interns observed values to sequential `Nat`s per sequence: equal bytes
/// give equal numbers, different bytes different ones. Ref names follow
/// `WIRE.bend`: `HEAD` = 0, `refs/stash` = 1, `refs/heads/<b>` = `2 + 2 * b`
/// (matching `REF.bend` `branch_ref`), and any other ref takes odd numbers
/// from 3.
#[derive(Clone, Debug, Default)]
pub struct Interner {
    values: HashMap<Vec<u8>, u64>,
    other_refs: HashMap<String, u64>,
    branches: HashMap<String, u64>,
}

impl Interner {
    pub fn value(&mut self, bytes: &[u8]) -> u64 {
        let next = self.values.len() as u64;
        *self.values.entry(bytes.to_vec()).or_insert(next)
    }

    pub fn oid(&mut self, hex: &str) -> u64 {
        self.value(hex.as_bytes())
    }

    pub fn ref_name(&mut self, name: &str) -> u64 {
        match name {
            "HEAD" => 0,
            "refs/stash" => 1,
            _ => {
                if let Some(branch) = name.strip_prefix("refs/heads/") {
                    2 + 2 * self.branch(branch)
                } else {
                    let next = 3 + 2 * (self.other_refs.len() as u64);
                    *self.other_refs.entry(name.to_owned()).or_insert(next)
                }
            }
        }
    }

    pub fn branch(&mut self, name: &str) -> u64 {
        let next = self.branches.len() as u64;
        *self.branches.entry(name.to_owned()).or_insert(next)
    }
}

// ---------------------------------------------------------------- observation

/// `HEAD` as plain git reports it (WIRE `Head`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RawHead {
    Branch { name: String, oid: String },
    Detached(String),
    Unborn(String),
}

impl RawHead {
    pub fn target(&self) -> RawTarget {
        match self {
            RawHead::Branch { name, .. } | RawHead::Unborn(name) => RawTarget::Branch(name.clone()),
            RawHead::Detached(_) => RawTarget::Detached,
        }
    }
}

/// WIRE `HTarget`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RawTarget {
    Branch(String),
    Detached,
}

/// The index file as bytes (WIRE `Index`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RawIndex {
    Absent,
    File(Vec<u8>),
}

/// Width of the index trailer: the repo's hash width. Every fixture is a
/// SHA-1 repo.
pub const HASH_LEN: usize = 20;

impl RawIndex {
    /// The bytes before the trailer and whether the trailer is all zero
    /// (`index.skipHash`). A file shorter than a trailer is all body.
    pub fn body(&self) -> Option<(&[u8], bool)> {
        match self {
            RawIndex::Absent => None,
            RawIndex::File(bytes) => {
                let cut = bytes.len().saturating_sub(HASH_LEN);
                let (body, trailer) = bytes.split_at(cut);
                Some((body, trailer.iter().all(|byte| *byte == 0)))
            }
        }
    }
}

/// One worktree file (WIRE `File`): absent is not the same as empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RawFile {
    Absent,
    /// `mode`: 0 = 100644, 1 = 100755, 2 = symlink (bytes = link target).
    File {
        bytes: Vec<u8>,
        mode: u8,
    },
}

/// WIRE `Origin`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RawOrigin {
    Known { branch: Option<String>, tip: String },
    Unreadable,
}

/// WIRE `Op`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RawOp {
    Merge,
    Rebase {
        step: u64,
        total: u64,
        origin: RawOrigin,
    },
    Apply {
        step: u64,
        total: u64,
    },
    CherryPick,
    Revert,
}

/// WIRE `Phase`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RawPhase {
    Clean,
    Bisecting,
    Paused {
        op: RawOp,
        unresolved: u64,
        staged: bool,
    },
}

/// One observation of the app repo (WIRE `Obs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawObs {
    pub lock: bool,
    pub head: RawHead,
    pub index: RawIndex,
    pub phase: RawPhase,
    /// Every ref but the app's own `refs/invoke-git/` bookkeeping.
    pub refs: BTreeMap<String, String>,
    /// Stash commits, `stash@{0}` first.
    pub stash: Vec<String>,
}

impl RawObs {
    /// What `undo::current_value` means by a ref name: `HEAD` is the
    /// detached head, anything else the ref.
    pub fn value(&self, name: &str) -> Option<String> {
        if name == "HEAD" {
            return match &self.head {
                RawHead::Detached(oid) => Some(oid.clone()),
                RawHead::Branch { .. } | RawHead::Unborn(_) => None,
            };
        }
        self.refs.get(name).cloned()
    }
}

pub fn observe_head(dir: &RepoDir) -> RawHead {
    let symbolic = dir.git(&["symbolic-ref", "-q", "HEAD"]);
    let oid = dir.git(&["rev-parse", "-q", "--verify", "HEAD^{commit}"]);
    if symbolic.ok {
        let full = symbolic.text();
        let name = full
            .strip_prefix("refs/heads/")
            .unwrap_or(full.as_str())
            .to_owned();
        if oid.ok {
            RawHead::Branch {
                name,
                oid: oid.text(),
            }
        } else {
            RawHead::Unborn(name)
        }
    } else {
        assert!(oid.ok, "abstraction: HEAD is neither symbolic nor a commit");
        RawHead::Detached(oid.text())
    }
}

pub fn observe_index(dir: &RepoDir) -> RawIndex {
    match fs::read(dir.paths.git_dir.join("index")) {
        Ok(bytes) => RawIndex::File(bytes),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => RawIndex::Absent,
        Err(error) => panic!("abstraction: cannot read .git/index: {error}"),
    }
}

/// A worktree file by its repo path, read without following a symlink.
pub fn observe_file(dir: &RepoDir, path: &str) -> RawFile {
    let full = dir.full(path);
    let Ok(meta) = fs::symlink_metadata(&full) else {
        return RawFile::Absent;
    };
    if meta.file_type().is_symlink() {
        let target = fs::read_link(&full).expect("read symlink");
        return RawFile::File {
            bytes: target.to_string_lossy().as_bytes().to_vec(),
            mode: 2,
        };
    }
    let bytes = fs::read(&full).expect("read worktree file");
    RawFile::File {
        bytes,
        mode: u8::from(executable(&meta)),
    }
}

#[cfg(unix)]
fn executable(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn executable(_: &fs::Metadata) -> bool {
    false
}

/// A file version saved in a tree (the discard's `-discard-after` ref).
pub fn observe_saved_file(dir: &RepoDir, tree_ref: &str, path: &str) -> RawFile {
    let listing = dir.git(&["ls-tree", "-z", tree_ref, "--", path]);
    let text = String::from_utf8_lossy(&listing.stdout).into_owned();
    let Some((meta, _)) = text.split('\0').next().and_then(|row| row.split_once('\t')) else {
        return RawFile::Absent;
    };
    let mut parts = meta.split(' ');
    let (mode, blob) = (parts.next().unwrap_or(""), parts.nth(1).unwrap_or(""));
    let bytes = dir.git(&["cat-file", "blob", blob]).stdout;
    RawFile::File {
        bytes,
        mode: match mode {
            "100755" => 1,
            "120000" => 2,
            _ => 0,
        },
    }
}

fn read_counter(path: &Path) -> u64 {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0)
}

fn read_origin(dir: &Path) -> RawOrigin {
    let tip = fs::read_to_string(dir.join("orig-head"))
        .ok()
        .map(|text| text.trim().to_owned());
    let head = fs::read_to_string(dir.join("head-name"))
        .ok()
        .map(|text| text.trim().to_owned());
    match (tip, head) {
        (Some(tip), Some(head)) if tip.len() == 2 * HASH_LEN => match head.as_str() {
            "detached HEAD" => RawOrigin::Known { branch: None, tip },
            name => match name.strip_prefix("refs/heads/") {
                Some(branch) => RawOrigin::Known {
                    branch: Some(branch.to_owned()),
                    tip,
                },
                None => RawOrigin::Unreadable,
            },
        },
        _ => RawOrigin::Unreadable,
    }
}

/// The paused operation from the markers in `.git` (git's own files, in
/// git's precedence), the unresolved paths from `ls-files -u`.
pub fn observe_phase(dir: &RepoDir) -> RawPhase {
    let git = &dir.paths.git_dir;
    let merge_dir = git.join("rebase-merge");
    let apply_dir = git.join("rebase-apply");
    let todo = fs::read_to_string(git.join("sequencer").join("todo")).unwrap_or_default();
    let first_verb = todo
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .and_then(|line| line.split_whitespace().next())
        .map(str::to_owned);
    let mut no_commit = false;
    let op = if merge_dir.is_dir() {
        no_commit = !merge_dir.join("message").is_file();
        Some(RawOp::Rebase {
            step: read_counter(&merge_dir.join("msgnum")),
            total: read_counter(&merge_dir.join("end")),
            origin: read_origin(&merge_dir),
        })
    } else if apply_dir.is_dir() {
        let (step, total) = (
            read_counter(&apply_dir.join("next")),
            read_counter(&apply_dir.join("last")),
        );
        if apply_dir.join("applying").is_file() {
            Some(RawOp::Apply { step, total })
        } else {
            Some(RawOp::Rebase {
                step,
                total,
                origin: read_origin(&apply_dir),
            })
        }
    } else if git.join("MERGE_HEAD").exists() {
        Some(RawOp::Merge)
    } else if git.join("CHERRY_PICK_HEAD").exists() {
        Some(RawOp::CherryPick)
    } else if git.join("REVERT_HEAD").exists() {
        Some(RawOp::Revert)
    } else {
        match first_verb.as_deref() {
            Some("pick" | "p") => Some(RawOp::CherryPick),
            Some("revert" | "r") => Some(RawOp::Revert),
            _ => None,
        }
    };
    let Some(op) = op else {
        return if git.join("BISECT_START").exists() || git.join("BISECT_LOG").exists() {
            RawPhase::Bisecting
        } else {
            RawPhase::Clean
        };
    };
    let unmerged = dir.git(&["ls-files", "-u", "-z"]);
    let mut paths: Vec<String> = String::from_utf8_lossy(&unmerged.stdout)
        .split('\0')
        .filter_map(|row| row.split_once('\t').map(|(_, path)| path.to_owned()))
        .collect();
    paths.sort();
    paths.dedup();
    let staged = no_commit && {
        let cached = dir.git(&["diff", "--cached", "--name-only", "-z"]);
        String::from_utf8_lossy(&cached.stdout)
            .split('\0')
            .any(|path| !path.is_empty() && paths.binary_search(&path.to_owned()).is_err())
    };
    RawPhase::Paused {
        op,
        unresolved: paths.len() as u64,
        staged,
    }
}

pub fn observe_refs(dir: &RepoDir) -> BTreeMap<String, String> {
    crate::observe::all_refs(dir)
        .into_iter()
        .filter(|(name, _)| !name.starts_with("refs/invoke-git/"))
        .collect()
}

pub fn observe_stash(dir: &RepoDir) -> Vec<String> {
    dir.git(&["stash", "list", "--format=%H"])
        .text()
        .lines()
        .map(str::to_owned)
        .collect()
}

pub fn observe(dir: &RepoDir) -> RawObs {
    RawObs {
        lock: dir.paths.git_dir.join("index.lock").exists(),
        head: observe_head(dir),
        index: observe_index(dir),
        phase: observe_phase(dir),
        refs: observe_refs(dir),
        stash: observe_stash(dir),
    }
}

/// CE_VALID (assume-unchanged), CE_INTENT_TO_ADD and CE_SKIP_WORKTREE as
/// `ls-files --debug` prints `ce_flags`.
const TREE_LESS_FLAGS: u32 = 0x8000 | 0x2000_0000 | 0x4000_0000;

/// Index entries (mode, blob, stage, path) with the flags a tree cannot
/// hold, from `ls-files --stage --debug`; stat data is left out. Equal
/// before and after = the index did not change in a way that counts.
pub fn index_entries(dir: &RepoDir) -> Vec<(String, u32)> {
    let run = dir.git(&["ls-files", "--stage", "--debug", "-z"]);
    let text = String::from_utf8_lossy(&run.stdout).into_owned();
    let mut entries: Vec<(String, u32)> = Vec::new();
    // With `-z` each entry ends in NUL and its debug lines follow it.
    for chunk in text.split('\0') {
        let mut lines = chunk.lines();
        let mut flags = None;
        let mut head = None;
        for line in lines.by_ref() {
            let trimmed = line.trim_start();
            if let Some((_, hex)) = trimmed.split_once("flags:") {
                flags = u32::from_str_radix(hex.trim(), 16).ok();
            } else if !(trimmed.starts_with("ctime:")
                || trimmed.starts_with("mtime:")
                || trimmed.starts_with("dev:")
                || trimmed.starts_with("uid:"))
                && !trimmed.is_empty()
            {
                head = Some(line.to_owned());
            }
        }
        if let (Some(last), Some(flags)) = (entries.last_mut(), flags) {
            last.1 = flags & TREE_LESS_FLAGS;
        }
        if let Some(head) = head {
            entries.push((head, 0));
        }
    }
    entries
}

/// Whether an index entry carries a flag a tree cannot hold
/// (intent-to-add, skip-worktree, assume-unchanged).
pub fn index_only_flags(dir: &RepoDir) -> bool {
    index_entries(dir).iter().any(|(_, flags)| *flags != 0)
}

/// Unmerged (stage 1/2/3) index entries, as printed by `git ls-files
/// --unmerged`; empty when the index has no conflicts.
pub fn unmerged_entries(dir: &RepoDir) -> String {
    dir.git(&["ls-files", "--unmerged"]).text()
}

// ---------------------------------------------------------------- encoder

/// The numbers of one case under construction.
pub struct Enc<'a> {
    pub ns: Vec<u64>,
    pub interner: &'a mut Interner,
}

impl<'a> Enc<'a> {
    pub fn new(kind: u64, interner: &'a mut Interner) -> Self {
        Self {
            ns: vec![kind],
            interner,
        }
    }

    pub fn n(&mut self, value: u64) -> &mut Self {
        self.ns.push(value);
        self
    }

    pub fn bool(&mut self, value: bool) -> &mut Self {
        self.n(u64::from(value))
    }

    pub fn moid(&mut self, oid: Option<&str>) -> &mut Self {
        match oid {
            None => self.n(0),
            Some(oid) => {
                let id = self.interner.oid(oid);
                self.n(1).n(id)
            }
        }
    }

    pub fn oid(&mut self, oid: &str) -> &mut Self {
        let id = self.interner.oid(oid);
        self.n(id)
    }

    pub fn branch(&mut self, name: &str) -> &mut Self {
        let id = self.interner.branch(name);
        self.n(id)
    }

    pub fn head(&mut self, head: &RawHead) -> &mut Self {
        match head {
            RawHead::Branch { name, oid } => self.n(0).branch(name).oid(oid),
            RawHead::Detached(oid) => self.n(1).oid(oid),
            RawHead::Unborn(name) => self.n(2).branch(name),
        }
    }

    pub fn target(&mut self, target: &RawTarget) -> &mut Self {
        match target {
            RawTarget::Branch(name) => self.n(0).branch(name),
            RawTarget::Detached => self.n(1),
        }
    }

    pub fn index(&mut self, index: &RawIndex) -> &mut Self {
        match index.body() {
            None => self.n(0),
            Some((body, skip)) => {
                let id = self.interner.value(body);
                self.n(1).n(id).bool(skip)
            }
        }
    }

    /// WIRE `Refs`: sorted by interned name, no duplicates.
    pub fn refs<'r>(
        &mut self,
        refs: impl IntoIterator<Item = (&'r str, Option<&'r str>)>,
    ) -> &mut Self {
        let mut rows: Vec<(u64, Option<u64>)> = refs
            .into_iter()
            .map(|(name, oid)| {
                (
                    self.interner.ref_name(name),
                    oid.map(|oid| self.interner.oid(oid)),
                )
            })
            .collect();
        rows.sort();
        rows.dedup();
        self.n(rows.len() as u64);
        for (name, oid) in rows {
            self.n(name);
            match oid {
                None => self.n(0),
                Some(oid) => self.n(1).n(oid),
            };
        }
        self
    }

    /// Encodes a `(ref_name, Option<oid>)` list preserving its exact order
    /// (used for `UndoEntry` `point.refs` / `after_refs`, whose order is
    /// preserved by `undo::plan` and checked by `UndoEntry::well_formed`).
    pub fn refs_ordered<'b>(
        &mut self,
        refs: impl IntoIterator<Item = (&'b str, Option<&'b str>)>,
    ) -> &mut Self {
        let rows: Vec<(u64, Option<u64>)> = refs
            .into_iter()
            .map(|(name, oid)| {
                let n = self.interner.ref_name(name);
                let o = oid.map(|hex| self.interner.oid(hex));
                (n, o)
            })
            .collect();
        self.n(rows.len() as u64);
        for (name, oid) in rows {
            self.n(name);
            match oid {
                None => self.n(0),
                Some(oid) => self.n(1).n(oid),
            };
        }
        self
    }

    pub fn file(&mut self, file: &RawFile) -> &mut Self {
        match file {
            RawFile::Absent => self.n(0),
            RawFile::File { bytes, mode } => {
                let id = self.interner.value(bytes);
                self.n(1).n(id).n(u64::from(*mode))
            }
        }
    }

    pub fn stash(&mut self, stash: &[String]) -> &mut Self {
        self.n(stash.len() as u64);
        for oid in stash {
            self.oid(oid);
        }
        self
    }

    pub fn origin(&mut self, origin: &RawOrigin) -> &mut Self {
        match origin {
            RawOrigin::Known { branch, tip } => {
                self.n(1);
                match branch {
                    None => self.n(0),
                    Some(name) => self.n(1).branch(name),
                };
                self.oid(tip)
            }
            RawOrigin::Unreadable => self.n(2),
        }
    }

    pub fn op(&mut self, op: &RawOp) -> &mut Self {
        match op {
            RawOp::Merge => self.n(0),
            RawOp::Rebase {
                step,
                total,
                origin,
            } => self.n(1).n(*step).n(*total).origin(origin),
            RawOp::Apply { step, total } => self.n(2).n(*step).n(*total),
            RawOp::CherryPick => self.n(3),
            RawOp::Revert => self.n(4),
        }
    }

    pub fn phase(&mut self, phase: &RawPhase) -> &mut Self {
        match phase {
            RawPhase::Clean => self.n(0),
            RawPhase::Bisecting => self.n(1),
            RawPhase::Paused {
                op,
                unresolved,
                staged,
            } => self.n(2).op(op).n(*unresolved).bool(*staged),
        }
    }

    pub fn obs(&mut self, obs: &RawObs) -> &mut Self {
        self.bool(obs.lock)
            .head(&obs.head)
            .index(&obs.index)
            .phase(&obs.phase);
        self.refs(
            obs.refs
                .iter()
                .map(|(name, oid)| (name.as_str(), Some(oid.as_str()))),
        );
        self.stash(&obs.stash)
    }

    pub fn bytes(&mut self, bytes: &[u8]) -> &mut Self {
        self.n(bytes.len() as u64);
        for byte in bytes {
            self.n(u64::from(*byte));
        }
        self
    }
}

/// The batch frame of WIRE: `73 71 67 70`, version 1, mode, case count,
/// then per case its length and numbers; every number unsigned LEB128.
pub fn frame(mode: u64, cases: &[Vec<u64>]) -> Vec<u8> {
    let mut ns: Vec<u64> = vec![73, 71, 67, 70, 1, mode, cases.len() as u64];
    for case in cases {
        ns.push(case.len() as u64);
        ns.extend_from_slice(case);
    }
    let mut out = Vec::new();
    for n in ns {
        crate::bend::leb128(&mut out, n);
    }
    out
}

// ---------------------------------------------------------------- app decisions

/// WIRE `Class` of a shell outcome at a precheck point (test 6: every
/// `OpOutcome` and `ErrorClass` is named; no `_`).
///
/// `disk_changed`: the observation after the run differs from the one
/// before it. A `PreconditionChanged` after a write is not a precheck
/// refusal, and the case is meaningless: panic.
/// `flags_refusal`: the run was a `RewritesTree` replay that leaves `HEAD`,
/// where `Failed(Expected)` is `tree_can_hold_the_index`.
pub fn app_class(outcome: &OpOutcome, disk_changed: bool, flags_refusal: bool) -> u64 {
    match outcome {
        OpOutcome::Succeeded | OpOutcome::Cancelled => 2,
        OpOutcome::Failed(failure) => match failure.class {
            ErrorClass::PreconditionChanged => {
                if disk_changed {
                    panic!(
                        "abstraction: PreconditionChanged after the disk changed during the run: {}",
                        failure.details
                    );
                }
                0
            }
            ErrorClass::Expected if flags_refusal && !disk_changed => 1,
            ErrorClass::Expected
            | ErrorClass::Auth
            | ErrorClass::Environment
            | ErrorClass::Network
            | ErrorClass::Rejected
            | ErrorClass::Bug => 2,
        },
    }
}

/// WIRE `Why`.
pub fn why(why: Irreversible) -> u64 {
    match why {
        Irreversible::Push => 0,
        Irreversible::StashRewroteFiles => 1,
        Irreversible::StashNotOnTop => 2,
        Irreversible::Pull => 3,
        Irreversible::MergeConcluded => 4,
        Irreversible::Continued => 5,
    }
}

/// WIRE `Effect`.
pub fn effect(effect: IndexEffect) -> u64 {
    match effect {
        IndexEffect::Rewrites => 0,
        IndexEffect::RestoreBytes => 1,
        IndexEffect::Untouched => 2,
        IndexEffect::RewritesTree => 3,
    }
}

/// WIRE `R03a` refusal reason; `None` for a refusal that is not one of
/// `undo::plan`'s (then the case is not an undo plan decision).
pub fn undo_reason(enc: &mut Enc<'_>, reason: &Refusal) {
    match reason {
        Refusal::NothingToUndo => {
            enc.n(0);
        }
        Refusal::NotUndoable(why_not) => {
            enc.n(1).n(why(*why_not));
        }
        Refusal::Changed(UndoMoved::Ref(name)) => {
            let id = enc.interner.ref_name(&name.0);
            enc.n(2).n(id);
        }
        Refusal::Changed(UndoMoved::Head) => {
            enc.n(3);
        }
        Refusal::Changed(UndoMoved::Index) => {
            enc.n(4);
        }
        Refusal::RepoBusy => {
            enc.n(5);
        }
        Refusal::NotYetSupported { .. }
        | Refusal::StaleDiff
        | Refusal::NothingSelected
        | Refusal::NoStaleLock
        | Refusal::StashGone(_)
        | Refusal::Branch(_)
        | Refusal::Tag(_)
        | Refusal::NotRead
        | Refusal::NoBranch
        | Refusal::NoRemoteValue(_)
        | Refusal::BranchChanged
        | Refusal::Commit(_)
        | Refusal::Conflict(_)
        | Refusal::UncommittedChanges
        | Refusal::Worktree(_)
        | Refusal::Submodule(_)
        | Refusal::Lfs(_)
        | Refusal::PrCheckout(_) => panic!("abstraction: an undo refused as {reason:?}"),
    }
}

/// WIRE `R05a` refusal reason.
pub fn conflict_reason(enc: &mut Enc<'_>, reason: &ConflictRefusal) {
    match reason {
        ConflictRefusal::NotInProgress => enc.n(0),
        ConflictRefusal::PhaseChanged => enc.n(1),
        ConflictRefusal::Unresolved { remaining } => enc.n(2).n(*remaining as u64),
        ConflictRefusal::StagedChanges => enc.n(3),
        ConflictRefusal::SkipNotAvailable => enc.n(4),
        ConflictRefusal::NotConflicted | ConflictRefusal::AlreadyResolved => {
            panic!("abstraction: a control request refused as {reason:?}")
        }
    };
}

/// WIRE `R06a` refusal code.
pub fn push_request_reason(reason: &Refusal) -> Option<u64> {
    match reason {
        Refusal::NotRead => Some(0),
        Refusal::NoBranch => Some(1),
        Refusal::NoRemoteValue(_) => Some(2),
        Refusal::BranchChanged | Refusal::RepoBusy => None,
        Refusal::NotYetSupported { .. }
        | Refusal::NothingToUndo
        | Refusal::StaleDiff
        | Refusal::NothingSelected
        | Refusal::NotUndoable(_)
        | Refusal::Changed(_)
        | Refusal::NoStaleLock
        | Refusal::StashGone(_)
        | Refusal::Branch(_)
        | Refusal::Tag(_)
        | Refusal::Commit(_)
        | Refusal::Conflict(_)
        | Refusal::UncommittedChanges
        | Refusal::Worktree(_)
        | Refusal::Submodule(_)
        | Refusal::Lfs(_)
        | Refusal::PrCheckout(_) => panic!("abstraction: a push refused as {reason:?}"),
    }
}

/// WIRE `R06b` refusal code.
pub fn push_dispatch_reason(reason: &Refusal) -> Option<u64> {
    match reason {
        Refusal::BranchChanged => Some(0),
        Refusal::RepoBusy => Some(1),
        Refusal::NotRead | Refusal::NoBranch | Refusal::NoRemoteValue(_) => None,
        Refusal::NotYetSupported { .. }
        | Refusal::NothingToUndo
        | Refusal::StaleDiff
        | Refusal::NothingSelected
        | Refusal::NotUndoable(_)
        | Refusal::Changed(_)
        | Refusal::NoStaleLock
        | Refusal::StashGone(_)
        | Refusal::Branch(_)
        | Refusal::Tag(_)
        | Refusal::Commit(_)
        | Refusal::Conflict(_)
        | Refusal::UncommittedChanges
        | Refusal::Worktree(_)
        | Refusal::Submodule(_)
        | Refusal::Lfs(_)
        | Refusal::PrCheckout(_) => panic!("abstraction: a push refused as {reason:?}"),
    }
}

/// WIRE `R04` report.
pub fn report(outcome: &OpOutcome) -> u64 {
    match outcome {
        OpOutcome::Succeeded => 0,
        OpOutcome::Cancelled => 1,
        OpOutcome::Failed(_) => 2,
    }
}

/// The `WriteRequest` kinds of R10, in declaration order, `CreateBranch { switch: true }`
/// right after `switch: false` (REF.bend `WReq`/`GArg`).
pub fn request_kind(request: &WriteRequest) -> u64 {
    match request {
        WriteRequest::Commit { .. } => 0,
        WriteRequest::Undo => 1,
        WriteRequest::InteractiveRebase { .. } => 2,
        WriteRequest::Stage(_) => 3,
        WriteRequest::Unstage(_) => 4,
        WriteRequest::Discard(_) => 5,
        WriteRequest::File(_) => 6,
        WriteRequest::Files(_) => 7,
        WriteRequest::CreateBranch { switch: false, .. } => 8,
        WriteRequest::CreateBranch { switch: true, .. } => 9,
        WriteRequest::SwitchBranch { .. } => 10,
        WriteRequest::RenameBranch { .. } => 11,
        WriteRequest::DeleteBranch { .. } => 12,
        WriteRequest::CreateTag { .. } => 13,
        WriteRequest::DeleteTag { .. } => 14,
        WriteRequest::PushTag { .. } => 15,
        WriteRequest::DeleteRemoteTag { .. } => 16,
        WriteRequest::StashSave { .. } => 17,
        WriteRequest::StashApply { .. } => 18,
        WriteRequest::StashPop { .. } => 19,
        WriteRequest::StashDrop { .. } => 20,
        WriteRequest::Fetch { .. } => 21,
        WriteRequest::Pull { .. } => 22,
        WriteRequest::Push { .. } => 23,
        WriteRequest::SetUpstream { .. } => 24,
        WriteRequest::ResolveFile { .. } => 25,
        WriteRequest::Continue { .. } => 26,
        WriteRequest::Skip { .. } => 27,
        WriteRequest::Abort { .. } => 28,
        WriteRequest::CherryPick { .. } => 29,
        WriteRequest::Revert { .. } => 30,
        WriteRequest::Reset { .. } => 31,
        WriteRequest::WorktreeAdd { .. } => 32,
        WriteRequest::WorktreeRemove { .. } => 33,
        WriteRequest::Submodule { .. } => 34,
        WriteRequest::LfsPull { .. } => 35,
        WriteRequest::CheckoutPr { .. } => 36,
    }
}

/// The `GitArgs` kinds of R10, in declaration order, `CreateBranch { switch: true }`
/// right after `switch: false` (REF.bend `WReq`/`GArg`).
pub fn args_kind(args: &GitArgs) -> u64 {
    match args {
        GitArgs::AddPaths(_) => 0,
        GitArgs::RestoreStagedPaths(_) => 1,
        GitArgs::DiscardPath { .. } => 2,
        GitArgs::Commit { .. } => 3,
        GitArgs::CreateBranch { switch: false, .. } => 4,
        GitArgs::CreateBranch { switch: true, .. } => 5,
        GitArgs::SwitchBranch { .. } => 6,
        GitArgs::RenameBranch { .. } => 7,
        GitArgs::DeleteBranch { .. } => 8,
        GitArgs::CreateTag { .. } => 9,
        GitArgs::DeleteTag { .. } => 10,
        GitArgs::PushTag { .. } => 11,
        GitArgs::DeleteRemoteTag { .. } => 12,
        GitArgs::StashSave { .. } => 13,
        GitArgs::StashApply { .. } => 14,
        GitArgs::StashPop { .. } => 15,
        GitArgs::StashDrop { .. } => 16,
        GitArgs::Fetch { .. } => 17,
        GitArgs::Pull { .. } => 18,
        GitArgs::Push { .. } => 19,
        GitArgs::SetUpstream { .. } => 20,
        GitArgs::ResolveTakeSide { .. } => 21,
        GitArgs::ResolveRemove { .. } => 22,
        GitArgs::ResolveStage { .. } => 23,
        GitArgs::Continue { .. } => 24,
        GitArgs::Skip { .. } => 25,
        GitArgs::Abort { .. } => 26,
        GitArgs::CherryPick { .. } => 27,
        GitArgs::Revert { .. } => 28,
        GitArgs::InteractiveRebase(_) => 29,
        GitArgs::GuardedRebase { .. } => 30,
        GitArgs::Reset { .. } => 31,
        GitArgs::WorktreeAdd { .. } => 32,
        GitArgs::WorktreeRemove { .. } => 33,
        GitArgs::Submodule { .. } => 34,
        GitArgs::LfsPull { .. } => 35,
        GitArgs::CheckoutPr { .. } => 36,
    }
}

/// A core `Operation` as WIRE `Op` (the app's value, interned like the
/// observed one; `origin: None` is the shell's "unreadable").
pub fn app_op(operation: &Operation) -> RawOp {
    match operation {
        Operation::Merge => RawOp::Merge,
        Operation::Rebase {
            step,
            total,
            origin,
        } => RawOp::Rebase {
            step: u64::from(*step),
            total: u64::from(*total),
            origin: match origin {
                Some(origin) => RawOrigin::Known {
                    branch: origin.branch.as_ref().map(|name| name.0.clone()),
                    tip: origin.tip.to_string(),
                },
                None => RawOrigin::Unreadable,
            },
        },
        Operation::Apply { step, total } => RawOp::Apply {
            step: u64::from(*step),
            total: u64::from(*total),
        },
        Operation::CherryPick => RawOp::CherryPick,
        Operation::Revert => RawOp::Revert,
    }
}

/// WIRE `R01` class from the command, `match` without `_` (see WIRE).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrecheckClass {
    Plain = 0,
    Staging = 1,
    Discard = 2,
    Commit = 3,
    Sequencer = 4,
    PatchIndex = 5,
    PatchWorktree = 6,
}

pub fn precheck_class(args: &GitArgs) -> PrecheckClass {
    match args {
        GitArgs::AddPaths(_) | GitArgs::RestoreStagedPaths(_) => PrecheckClass::Staging,
        GitArgs::DiscardPath { .. } => PrecheckClass::Discard,
        GitArgs::Commit { .. } => PrecheckClass::Commit,
        GitArgs::Continue { .. }
        | GitArgs::Skip { .. }
        | GitArgs::Abort { .. }
        | GitArgs::CherryPick { .. }
        | GitArgs::Revert { .. }
        | GitArgs::InteractiveRebase(_)
        | GitArgs::GuardedRebase { .. } => PrecheckClass::Sequencer,
        GitArgs::CreateBranch { .. }
        | GitArgs::SwitchBranch { .. }
        | GitArgs::RenameBranch { .. }
        | GitArgs::DeleteBranch { .. }
        | GitArgs::CreateTag { .. }
        | GitArgs::DeleteTag { .. }
        | GitArgs::PushTag { .. }
        | GitArgs::DeleteRemoteTag { .. }
        | GitArgs::StashSave { .. }
        | GitArgs::StashApply { .. }
        | GitArgs::StashPop { .. }
        | GitArgs::StashDrop { .. }
        | GitArgs::Fetch { .. }
        | GitArgs::Pull { .. }
        | GitArgs::Push { .. }
        | GitArgs::SetUpstream { .. }
        | GitArgs::ResolveTakeSide { .. }
        | GitArgs::ResolveRemove { .. }
        | GitArgs::ResolveStage { .. }
        | GitArgs::Reset { .. }
        | GitArgs::WorktreeAdd { .. }
        | GitArgs::WorktreeRemove { .. }
        | GitArgs::Submodule { .. }
        | GitArgs::LfsPull { .. }
        | GitArgs::CheckoutPr { .. } => PrecheckClass::Plain,
    }
}

/// WIRE `R01` `rebase` field: what `rebase::check` is asked to compare.
pub fn rebase_field(enc: &mut Enc<'_>, args: &GitArgs) {
    match args {
        GitArgs::InteractiveRebase(_) => {
            enc.n(1);
        }
        GitArgs::GuardedRebase {
            step,
            total,
            origin,
            ..
        } => {
            let op = RawOp::Rebase {
                step: u64::from(*step),
                total: u64::from(*total),
                origin: RawOrigin::Known {
                    branch: origin.branch.as_ref().map(|name| name.0.clone()),
                    tip: origin.tip.to_string(),
                },
            };
            enc.n(2).op(&op);
        }
        GitArgs::Continue { operation }
        | GitArgs::Skip { operation }
        | GitArgs::Abort { operation } => {
            enc.n(3).op(&app_op(operation));
        }
        GitArgs::AddPaths(_)
        | GitArgs::RestoreStagedPaths(_)
        | GitArgs::DiscardPath { .. }
        | GitArgs::Commit { .. }
        | GitArgs::CreateBranch { .. }
        | GitArgs::SwitchBranch { .. }
        | GitArgs::RenameBranch { .. }
        | GitArgs::DeleteBranch { .. }
        | GitArgs::CreateTag { .. }
        | GitArgs::DeleteTag { .. }
        | GitArgs::PushTag { .. }
        | GitArgs::DeleteRemoteTag { .. }
        | GitArgs::StashSave { .. }
        | GitArgs::StashApply { .. }
        | GitArgs::StashPop { .. }
        | GitArgs::StashDrop { .. }
        | GitArgs::Fetch { .. }
        | GitArgs::Pull { .. }
        | GitArgs::Push { .. }
        | GitArgs::SetUpstream { .. }
        | GitArgs::ResolveTakeSide { .. }
        | GitArgs::ResolveRemove { .. }
        | GitArgs::ResolveStage { .. }
        | GitArgs::CherryPick { .. }
        | GitArgs::Revert { .. }
        | GitArgs::Reset { .. }
        | GitArgs::WorktreeAdd { .. }
        | GitArgs::WorktreeRemove { .. }
        | GitArgs::Submodule { .. }
        | GitArgs::LfsPull { .. }
        | GitArgs::CheckoutPr { .. } => {
            enc.n(0);
        }
    }
}

/// WIRE `HRest`.
pub fn head_restore(enc: &mut Enc<'_>, head: Option<&HeadRestore>) {
    match head {
        None => enc.n(0),
        Some(HeadRestore::Symbolic(name)) => enc.n(1).branch(&name.0),
        Some(HeadRestore::Branch(name)) => enc.n(2).branch(&name.0),
        Some(HeadRestore::Detached(oid)) => enc.n(3).oid(oid.as_hex()),
    };
}

/// WIRE `Restore`.
pub fn restore_refs(enc: &mut Enc<'_>, replay: &UndoReplay) {
    enc.n(replay.refs.len() as u64);
    for item in &replay.refs {
        let name = enc.interner.ref_name(&item.name.0);
        enc.n(name);
        enc.moid(item.expect.as_ref().map(|oid| oid.as_hex()));
        enc.moid(item.restore.as_ref().map(|oid| oid.as_hex()));
    }
}

/// WIRE `Reverse`.
pub fn reverse(enc: &mut Enc<'_>, reversal: &Reversal) {
    match reversal {
        Reversal::Refs => enc.n(0),
        Reversal::StashStore(entry) => enc.n(1).oid(entry.id.as_hex()),
        Reversal::StashKept(entry) => enc.n(2).oid(entry.id.as_hex()),
        Reversal::Never(why_not) => enc.n(3).n(why(*why_not)),
        Reversal::Discard { .. } => enc.n(4),
    };
}

/// What the recorder saw around one operation, for the UEntry built from
/// observation (test 5).
#[derive(Clone, Debug)]
pub struct OpSeen {
    pub before: RawObs,
    pub after: Option<RawObs>,
}

/// WIRE `UEntry`: names from the app's entry, values from observation.
pub fn uentry(enc: &mut Enc<'_>, entry: &UndoEntry, seen: &OpSeen) {
    let after = seen
        .after
        .as_ref()
        .expect("abstraction: an undo entry whose result was never observed");
    enc.target(&seen.before.head.target());
    let before: Vec<(String, Option<String>)> = entry
        .point
        .refs
        .iter()
        .map(|value| (value.name.0.clone(), seen.before.value(&value.name.0)))
        .collect();
    let after_values: Vec<(String, Option<String>)> = entry
        .after_refs
        .iter()
        .map(|value| (value.name.0.clone(), after.value(&value.name.0)))
        .collect();
    for list in [&before, &after_values] {
        enc.refs_ordered(
            list.iter()
                .map(|(name, oid)| (name.as_str(), oid.as_deref())),
        );
    }
    enc.index(&after.index);
    enc.target(&after.head.target());
    enc.n(effect(entry.point.index_effect));
    reverse(enc, &entry.point.reverse);
    match entry.reversible {
        Reversible::Yes => enc.n(0),
        Reversible::No(why_not) => enc.n(1).n(why(why_not)),
    };
}

/// HeadTarget of the app as WIRE `HTarget`.
pub fn app_target(target: &HeadTarget) -> RawTarget {
    match target {
        HeadTarget::Branch(name) => RawTarget::Branch(name.0.clone()),
        HeadTarget::Detached => RawTarget::Detached,
    }
}

/// One recorded case: its numbers (kind first) and where it came from.
#[derive(Clone, Debug)]
pub struct Case {
    pub ns: Vec<u64>,
    pub step: usize,
    pub what: String,
}

/// The cases of one sequence and the interning table they share.
#[derive(Default)]
pub struct Recorder {
    pub interner: Interner,
    pub cases: Vec<Case>,
    /// The step of the sequence being run (for messages).
    pub step: usize,
    /// Every distinct index file seen, with its body id, for the R02 pairs.
    indexes: Vec<(Vec<u8>, u64)>,
    pub ops: HashMap<u64, OpSeen>,
}

/// At most this many earlier index files are paired with a new one.
const R02_WINDOW: usize = 6;

impl Recorder {
    pub fn push(&mut self, ns: Vec<u64>, what: impl Into<String>) {
        self.cases.push(Case {
            ns,
            step: self.step,
            what: what.into(),
        });
    }

    /// Test 3 (`rust_index_id_partitions_like_bytes`, kind 1): a new index
    /// file is paired with the last few distinct ones; the app's answer is
    /// `precondition::index_id` on saved copies, Bend judges it.
    pub fn saw_index(&mut self, index: &RawIndex, scratch: &Path) {
        let RawIndex::File(bytes) = index else {
            return;
        };
        if self.indexes.iter().any(|(seen, _)| seen == bytes) {
            return;
        }
        let Some((body, _)) = index.body() else {
            return;
        };
        let id = self.interner.value(body);
        let new_id = app_index_id(scratch, bytes);
        let earlier: Vec<(Vec<u8>, u64)> = self
            .indexes
            .iter()
            .rev()
            .take(R02_WINDOW)
            .cloned()
            .collect();
        for (other, _) in earlier {
            let same = app_index_id(scratch, &other) == new_id;
            let mut enc = Enc::new(1, &mut self.interner);
            enc.index(&RawIndex::File(other))
                .index(&RawIndex::File(bytes.clone()))
                .bool(same);
            let ns = enc.ns;
            self.push(ns, "R02 index pair");
        }
        self.indexes.push((bytes.clone(), id));
    }

    pub fn encoded(&self) -> Vec<Vec<u64>> {
        self.cases.iter().map(|case| case.ns.clone()).collect()
    }
}

/// `shell::precondition::index_id` of index bytes, from a saved copy.
pub fn app_index_id(scratch: &Path, bytes: &[u8]) -> invoke_core::IndexId {
    let path = scratch.join("recorded-index");
    let file = fs::File::create(&path).expect("save index copy");
    std::io::Write::write_all(&mut &file, bytes).expect("write index copy");
    // Pin mtime so an `index_id` that falls back to `(size, mtime)` on
    // `index.skipHash=true` collides on same-size copies even on nanosecond
    // filesystems (F1 `D3`, lemma `R02`).
    let fixed = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    let _ = file.set_modified(fixed);
    drop(file);
    let id = shell::precondition::index_id(&path, HASH_LEN).expect("index_id of a saved copy");
    let _ = fs::remove_file(&path);
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interner_tables_start_where_wire_says() {
        let mut interner = Interner::default();
        assert_eq!(interner.ref_name("HEAD"), 0);
        assert_eq!(interner.ref_name("refs/stash"), 1);
        assert_eq!(interner.ref_name("refs/heads/main"), 2);
        assert_eq!(interner.branch("main"), 0);
        assert_eq!(interner.ref_name("refs/remotes/origin/main"), 3);
        assert_eq!(interner.branch("topic"), 1);
        assert_eq!(interner.ref_name("refs/heads/topic"), 4);
        assert_eq!(interner.ref_name("refs/tags/v1"), 5);
        assert_eq!(interner.value(b"x"), 0);
        assert_eq!(interner.oid("x"), 0, "an oid is its hex text");
    }

    /// The frame bytes of one small R02 case, by hand from WIRE.bend.
    #[test]
    fn frame_bytes_of_an_r02_case() {
        let mut interner = Interner::default();
        let mut body = vec![7u8; 3];
        body.extend([0u8; HASH_LEN]);
        let skip = RawIndex::File(body);
        let mut other = vec![7u8; 3];
        other.extend([1u8; HASH_LEN]);
        let plain = RawIndex::File(other);
        let mut enc = Enc::new(1, &mut interner);
        enc.index(&skip).index(&plain).bool(true);
        // Same body before the trailer: one id; skip flag differs.
        assert_eq!(enc.ns, vec![1, 1, 0, 1, 1, 0, 0, 1]);
        let ns = enc.ns.clone();
        assert_eq!(
            frame(MODE_DECISIONS, &[ns]),
            vec![73, 71, 67, 70, 1, 40, 1, 8, 1, 1, 0, 1, 1, 0, 0, 1]
        );
    }

    #[test]
    fn frame_numbers_are_leb128() {
        let bytes = frame(MODE_DECISIONS, &[vec![300]]);
        assert_eq!(bytes, vec![73, 71, 67, 70, 1, 40, 1, 1, 0xac, 0x02]);
    }

    /// `Obs` layout: lock head index phase refs stash, refs sorted by
    /// interned name.
    #[test]
    fn obs_numbers_follow_the_wire_layout() {
        let mut interner = Interner::default();
        let obs = RawObs {
            lock: true,
            head: RawHead::Branch {
                name: "main".into(),
                oid: "aa".into(),
            },
            index: RawIndex::Absent,
            phase: RawPhase::Paused {
                op: RawOp::Rebase {
                    step: 2,
                    total: 3,
                    origin: RawOrigin::Known {
                        branch: Some("main".into()),
                        tip: "bb".into(),
                    },
                },
                unresolved: 1,
                staged: false,
            },
            refs: [
                ("refs/stash".to_owned(), "cc".to_owned()),
                ("refs/heads/main".to_owned(), "aa".to_owned()),
            ]
            .into_iter()
            .collect(),
            stash: vec!["cc".into()],
        };
        let mut enc = Enc::new(9, &mut interner);
        enc.obs(&obs);
        assert_eq!(
            enc.ns,
            vec![
                9, // kind
                1, // lock
                0, 0, 0, // Branch main aa
                0, // Absent index
                2, 1, 2, 3, 1, 1, 0, 1, 1,
                0, // Paused Rebase 2 3 Known(Some main) bb, 1, false
                2, 1, 1, 2, 2, 1,
                0, // refs: refs/stash=1 -> cc(2), refs/heads/main=2 -> aa(0)
                1, 2, // stash [cc]
            ]
        );
    }

    #[test]
    fn file_absent_is_not_empty() {
        let mut interner = Interner::default();
        let mut enc = Enc::new(2, &mut interner);
        enc.file(&RawFile::Absent).file(&RawFile::File {
            bytes: Vec::new(),
            mode: 1,
        });
        assert_eq!(enc.ns, vec![2, 0, 1, 0, 1]);
    }

    #[test]
    fn index_entries_see_flags_but_not_stat() {
        let root = crate::gitdir::Root::new();
        let dir = RepoDir::init(&root.path, "flags");
        dir.write("a", "a\n");
        dir.write("b", "b\n");
        assert!(dir.git(&["add", "a"]).ok);
        let plain = index_entries(&dir);
        assert!(!index_only_flags(&dir));
        assert!(dir.git(&["update-index", "--refresh"]).ok);
        assert_eq!(index_entries(&dir), plain, "a refresh is not a change");
        assert!(dir.git(&["add", "-N", "b"]).ok);
        assert!(index_only_flags(&dir));
        assert!(dir.git(&["update-index", "--assume-unchanged", "a"]).ok);
        let flagged = index_entries(&dir);
        assert_eq!(flagged.len(), 2);
        assert!(flagged.iter().all(|(_, flags)| *flags != 0), "{flagged:?}");
    }
}
