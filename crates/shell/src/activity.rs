//! Git activity log (B4): a bounded, read-only record of the git commands the
//! app ran, for the output drawer. The model (`ActivityLog`, redaction,
//! truncation) is pure; `ActivityRecorder` is the thin shared observer that
//! `runner::run_child` reports to. It never influences a run.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

/// Entries kept; the oldest are dropped first.
pub const CAPACITY: usize = 200;
/// Per stream, the last bytes kept so memory stays bounded.
pub const OUTPUT_CAP: usize = 16 * 1024;
const TRUNCATED: &str = "[… earlier output truncated]\n";
const REDACTED: &str = "***";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityStatus {
    Running,
    Ok,
    Failed,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityFilter {
    All,
    ErrorsOnly,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitActivityEntry {
    pub id: u64,
    pub repo_root: Option<PathBuf>,
    /// Redacted argv after the program name.
    pub args: Vec<String>,
    pub status: ActivityStatus,
    pub exit_code: Option<i32>,
    pub duration_ms: Option<u64>,
    pub stdout: String,
    pub stderr: String,
    pub started_at_secs: u64,
}

impl GitActivityEntry {
    /// `git <args>` for display and copying.
    pub fn command_line(&self) -> String {
        let mut line = String::from("git");
        for arg in &self.args {
            line.push(' ');
            line.push_str(arg);
        }
        line
    }

    pub fn matches(&self, filter: ActivityFilter) -> bool {
        match filter {
            ActivityFilter::All => true,
            ActivityFilter::ErrorsOnly => self.status == ActivityStatus::Failed,
        }
    }
}

/// Bounded ring buffer of entries, oldest first.
#[derive(Clone, Debug)]
pub struct ActivityLog {
    capacity: usize,
    next_id: u64,
    entries: VecDeque<GitActivityEntry>,
}

impl Default for ActivityLog {
    fn default() -> Self {
        Self::new(CAPACITY)
    }
}

impl ActivityLog {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            next_id: 1,
            entries: VecDeque::new(),
        }
    }

    /// Adds a `Running` entry (args are redacted here) and returns its id.
    pub fn start(
        &mut self,
        repo_root: Option<PathBuf>,
        args: &[String],
        started_at_secs: u64,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        if self.entries.len() == self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(GitActivityEntry {
            id,
            repo_root,
            args: redact_args(args),
            status: ActivityStatus::Running,
            exit_code: None,
            duration_ms: None,
            stdout: String::new(),
            stderr: String::new(),
            started_at_secs,
        });
        id
    }

    /// Completes a `Running` entry. Returns false (and changes nothing) when
    /// the entry is gone, already finished, or `status` is `Running`.
    pub fn finish(
        &mut self,
        id: u64,
        status: ActivityStatus,
        exit_code: Option<i32>,
        duration_ms: u64,
        stdout: &str,
        stderr: &str,
    ) -> bool {
        if status == ActivityStatus::Running {
            return false;
        }
        let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) else {
            return false;
        };
        if entry.status != ActivityStatus::Running {
            return false;
        }
        entry.status = status;
        entry.exit_code = exit_code;
        entry.duration_ms = Some(duration_ms);
        entry.stdout = truncate_tail(&redact_text(stdout), OUTPUT_CAP);
        entry.stderr = truncate_tail(&redact_text(stderr), OUTPUT_CAP);
        true
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Entries oldest first.
    pub fn entries(&self) -> impl Iterator<Item = &GitActivityEntry> {
        self.entries.iter()
    }

    pub fn filtered(&self, filter: ActivityFilter) -> Vec<&GitActivityEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.matches(filter))
            .collect()
    }
}

/// Redacts credentials in an argv: userinfo in URLs, and values of config
/// keys that carry secrets (`-c http.extraHeader=…`).
pub fn redact_args(args: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(args.len());
    let mut after_c = false;
    for arg in args {
        let redacted = if after_c {
            redact_config(arg)
        } else if let Some(rest) = arg.strip_prefix("-c").filter(|rest| rest.contains('=')) {
            format!("-c{}", redact_config(rest))
        } else if let Some(rest) = arg.strip_prefix("--config=") {
            format!("--config={}", redact_config(rest))
        } else {
            redact_text(arg)
        };
        after_c = arg == "-c" || arg == "--config";
        out.push(redacted);
    }
    out
}

fn is_secret_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    [
        "extraheader",
        "authorization",
        "password",
        "token",
        "secret",
    ]
    .iter()
    .any(|word| key.contains(word))
}

fn redact_config(setting: &str) -> String {
    match setting.split_once('=') {
        Some((key, _)) if is_secret_key(key) => format!("{key}={REDACTED}"),
        Some((key, value)) => format!("{key}={}", redact_text(value)),
        None => redact_text(setting),
    }
}

/// Replaces `scheme://user:token@host` with `scheme://***@host` everywhere in
/// `text`.
pub fn redact_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (head, tail) = rest.split_at(at + 3);
        out.push_str(head);
        let end = tail
            .find(|c: char| c == '/' || c == '?' || c == '#' || c.is_whitespace())
            .unwrap_or(tail.len());
        let authority = &tail[..end];
        match authority.rfind('@') {
            Some(at_sign) => {
                out.push_str(REDACTED);
                out.push_str(&authority[at_sign..]);
            }
            None => out.push_str(authority),
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// Keeps the last `cap` bytes (on a char boundary), marking a cut. The result
/// is at most `cap + TRUNCATED.len()` bytes.
pub fn truncate_tail(text: &str, cap: usize) -> String {
    if text.len() <= cap {
        return text.to_owned();
    }
    let mut start = text.len() - cap;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    format!("{TRUNCATED}{}", &text[start..])
}

/// Shared, thread-safe observer. Reads are snapshots; a bumped `revision`
/// tells the UI to re-read.
pub struct ActivityRecorder {
    log: Mutex<ActivityLog>,
    revision: AtomicU64,
}

impl Default for ActivityRecorder {
    fn default() -> Self {
        Self {
            log: Mutex::new(ActivityLog::default()),
            revision: AtomicU64::new(0),
        }
    }
}

impl ActivityRecorder {
    fn with<T>(&self, f: impl FnOnce(&mut ActivityLog) -> T) -> T {
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        let value = f(&mut log);
        self.revision.fetch_add(1, Ordering::Release);
        value
    }

    pub fn begin(&self, repo_root: Option<&Path>, args: &[String]) -> u64 {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        self.with(|log| log.start(repo_root.map(Path::to_path_buf), args, now))
    }

    pub fn finish(
        &self,
        id: u64,
        status: ActivityStatus,
        exit_code: Option<i32>,
        duration_ms: u64,
        stdout: &str,
        stderr: &str,
    ) {
        self.with(|log| log.finish(id, status, exit_code, duration_ms, stdout, stderr));
    }

    pub fn clear(&self) {
        self.with(ActivityLog::clear);
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }

    /// Entries oldest first that match `filter`.
    pub fn snapshot(&self, filter: ActivityFilter) -> Vec<GitActivityEntry> {
        let log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        log.filtered(filter).into_iter().cloned().collect()
    }
}

/// The process-wide recorder.
pub fn recorder() -> &'static ActivityRecorder {
    static RECORDER: OnceLock<ActivityRecorder> = OnceLock::new();
    RECORDER.get_or_init(ActivityRecorder::default)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn url_credentials_are_redacted() {
        assert_eq!(
            redact_text("fetch https://user:tok@github.com/a/b.git now"),
            "fetch https://***@github.com/a/b.git now"
        );
        assert_eq!(redact_text("https://github.com/a"), "https://github.com/a");
    }

    #[test]
    fn extra_header_config_is_redacted() {
        let out = redact_args(&args(&[
            "-c",
            "http.extraHeader=Authorization: Bearer abc",
            "push",
        ]));
        assert_eq!(out, args(&["-c", "http.extraHeader=***", "push"]));
        let joined = redact_args(&args(&["-chttp.extraHeader=Bearer abc"]));
        assert_eq!(joined, args(&["-chttp.extraHeader=***"]));
    }

    #[test]
    fn ring_buffer_drops_oldest_and_transitions_once() {
        let mut log = ActivityLog::new(2);
        let a = log.start(None, &args(&["a"]), 1);
        let b = log.start(None, &args(&["b"]), 2);
        let c = log.start(None, &args(&["c"]), 3);
        assert_eq!(log.len(), 2);
        assert!(!log.finish(a, ActivityStatus::Ok, Some(0), 1, "", ""));
        assert!(!log.finish(b, ActivityStatus::Running, None, 1, "", ""));
        assert!(log.finish(b, ActivityStatus::Failed, Some(1), 5, "o", "e"));
        assert!(!log.finish(b, ActivityStatus::Ok, Some(0), 5, "", ""));
        assert_eq!(log.filtered(ActivityFilter::ErrorsOnly).len(), 1);
        assert_eq!(log.filtered(ActivityFilter::All).len(), 2);
        assert!(log.finish(c, ActivityStatus::Cancelled, None, 1, "", ""));
        log.clear();
        assert!(log.is_empty());
    }

    #[test]
    fn output_is_truncated_to_the_tail() {
        let big = "x".repeat(OUTPUT_CAP * 2) + "END";
        let cut = truncate_tail(&big, OUTPUT_CAP);
        assert!(cut.ends_with("END"));
        assert!(cut.len() <= OUTPUT_CAP + TRUNCATED.len());
    }

    proptest! {
        #[test]
        fn never_exceeds_capacity(cap in 1usize..20, n in 0usize..60) {
            let mut log = ActivityLog::new(cap);
            for i in 0..n {
                log.start(None, &[format!("{i}")], 0);
            }
            prop_assert!(log.len() <= cap);
            prop_assert_eq!(log.len(), n.min(cap));
        }

        #[test]
        fn truncation_is_bounded_and_keeps_tail(text in "\\PC{0,400}", cap in 1usize..64) {
            let cut = truncate_tail(&text, cap);
            prop_assert!(cut.len() <= cap + TRUNCATED.len() + 3);
            if text.len() <= cap {
                prop_assert_eq!(cut, text);
            } else {
                let tail = cut.strip_prefix(TRUNCATED).unwrap();
                prop_assert!(text.ends_with(tail));
            }
        }

        #[test]
        fn credentials_never_survive(
            user in "[a-z]{1,8}",
            secret in "[A-Za-z0-9]{6,20}",
            host in "[a-z]{1,8}\\.com",
            path in "[a-z/]{0,10}",
        ) {
            let url = format!("https://{user}:{secret}@{host}/{path}");
            let out = redact_text(&format!("remote {url} ok"));
            prop_assert!(!out.contains(&secret));
            let expected = format!("https://***@{host}");
            prop_assert!(out.contains(&expected));
            let argv = redact_args(&[
                "-c".into(),
                format!("http.extraHeader=Authorization: {secret}"),
                url,
            ]);
            prop_assert!(argv.iter().all(|a| !a.contains(&secret)));
        }
    }
}
