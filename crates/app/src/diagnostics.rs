//! Crash logs and the diagnostics summary (B1).
//!
//! Redaction, the report text and the log-rotation rule are pure; only
//! [`install_panic_hook`] and [`write_crash_log`] touch the disk. Nothing
//! here is ever sent anywhere: the user copies the summary themselves.

use std::path::{Path, PathBuf};

use crate::persist;

/// Crash logs kept in the logs folder; older ones are deleted.
pub const MAX_CRASH_LOGS: usize = 10;

/// The app's version (`Cargo.toml`).
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where "Report Bug" goes.
pub const ISSUES_URL: &str = "https://github.com/brendatamaar/invoke-git/issues/new";

const REDACTED: &str = "[redacted]";

/// Token prefixes of the forges we talk to.
const TOKEN_PREFIXES: [&str; 8] = [
    "github_pat_",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "glpat-",
    "gldt-",
];

/// Query/assignment keys whose value is a secret.
const SECRET_KEYS: [&str; 9] = [
    "token",
    "access_token",
    "refresh_token",
    "password",
    "passwd",
    "secret",
    "client_secret",
    "code",
    "api_key",
];

fn is_separator(c: char) -> bool {
    c.is_whitespace() || matches!(c, '"' | '\'' | ',' | '<' | '>' | '(' | ')' | '[' | ']')
}

/// Removes URL credentials (`https://user:pw@host` becomes `https://***@host`),
/// known forge tokens, `Bearer`/`token` header values and secret-looking
/// `key=value` pairs from `text`. Idempotent.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    let mut hide_next = false;
    let flush = |word: &mut String, out: &mut String, hide_next: &mut bool| {
        if word.is_empty() {
            return;
        }
        if *hide_next {
            out.push_str(REDACTED);
            *hide_next = false;
        } else {
            let lowered = word.to_ascii_lowercase();
            *hide_next = matches!(lowered.as_str(), "bearer" | "token" | "basic");
            out.push_str(&redact_word(word));
        }
        word.clear();
    };
    for c in text.chars() {
        if is_separator(c) {
            flush(&mut word, &mut out, &mut hide_next);
            out.push(c);
        } else {
            word.push(c);
        }
    }
    flush(&mut word, &mut out, &mut hide_next);
    out
}

fn redact_word(word: &str) -> String {
    let word = redact_url_credentials(word);
    let word = redact_token_prefixes(&word);
    redact_pairs(&word)
}

fn redact_url_credentials(word: &str) -> String {
    let Some(at) = word.find("://") else {
        return word.to_owned();
    };
    let (head, rest) = word.split_at(at + 3);
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    match authority.rfind('@') {
        Some(i) => format!(
            "{head}***@{}{}",
            &authority[i + 1..],
            redact_url_credentials(tail)
        ),
        None => format!("{head}{authority}{}", redact_url_credentials(tail)),
    }
}

fn redact_token_prefixes(word: &str) -> String {
    let mut out = String::new();
    let mut rest = word;
    'scan: while !rest.is_empty() {
        for prefix in TOKEN_PREFIXES {
            if rest.starts_with(prefix) {
                let run = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
                    .unwrap_or(rest.len());
                out.push_str(REDACTED);
                rest = &rest[run..];
                continue 'scan;
            }
        }
        let c = rest.chars().next().unwrap_or(' ');
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

fn redact_pairs(word: &str) -> String {
    if !word.contains('=') {
        return word.to_owned();
    }
    let mut out = String::new();
    let mut rest = word;
    loop {
        let end = rest.find(['&', '?']).unwrap_or(rest.len());
        let (piece, tail) = rest.split_at(end);
        match piece.split_once('=') {
            Some((key, value))
                if SECRET_KEYS.contains(&key.to_ascii_lowercase().as_str())
                    && value != REDACTED =>
            {
                out.push_str(key);
                out.push('=');
                out.push_str(REDACTED);
            }
            _ => out.push_str(piece),
        }
        let Some(sep) = tail.chars().next() else {
            break;
        };
        out.push(sep);
        rest = &tail[1..];
    }
    out
}

/// Which git the app uses, for the summary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitInfo {
    Found {
        version: String,
        /// "System" or "Bundled MinGit".
        source: &'static str,
    },
    Missing,
}

/// Everything the About dialog and "Copy Diagnostics" show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagInfo {
    pub app_version: String,
    pub os: String,
    pub git: GitInfo,
    pub data_dir: Option<String>,
    pub logs_dir: Option<String>,
}

impl DiagInfo {
    pub fn collect(git: Option<&shell::Git>) -> DiagInfo {
        let git = match git {
            Some(git) => {
                let v = git.version();
                GitInfo::Found {
                    version: format!("{}.{}.{}", v.major, v.minor, v.patch),
                    source: match git.source() {
                        shell::git_discovery::GitSource::System => "System",
                        shell::git_discovery::GitSource::Bundled => "Bundled MinGit",
                    },
                }
            }
            None => GitInfo::Missing,
        };
        DiagInfo {
            app_version: APP_VERSION.to_owned(),
            os: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
            git,
            data_dir: persist::data_dir().map(|d| d.display().to_string()),
            logs_dir: logs_dir().map(|d| d.display().to_string()),
        }
    }
}

/// The plain-text summary for "Copy Diagnostics". Redacted, because paths
/// and messages can carry credentials.
pub fn summary(info: &DiagInfo) -> String {
    let git = match &info.git {
        GitInfo::Found { version, source } => format!("{version} ({source})"),
        GitInfo::Missing => "not found".to_owned(),
    };
    let text = format!(
        "Invoke Git {}\nOS: {}\nGit: {}\nData folder: {}\nLogs folder: {}\n",
        info.app_version,
        info.os,
        git,
        info.data_dir.as_deref().unwrap_or("unknown"),
        info.logs_dir.as_deref().unwrap_or("unknown"),
    );
    redact(&text)
}

/// The text of one crash log.
pub fn crash_report(
    app_version: &str,
    os: &str,
    message: &str,
    location: Option<&str>,
    backtrace: &str,
) -> String {
    let text = format!(
        "Invoke Git crash report\nversion: {app_version}\nos: {os}\nmessage: {message}\nlocation: {}\n\nbacktrace:\n{backtrace}\n",
        location.unwrap_or("unknown"),
    );
    redact(&text)
}

pub fn crash_file_name(unix_secs: u64) -> String {
    format!("crash-{unix_secs}.log")
}

fn crash_number(name: &str) -> Option<u64> {
    name.strip_prefix("crash-")?
        .strip_suffix(".log")?
        .parse()
        .ok()
}

/// Which of `names` to delete so only the `keep` newest crash logs remain.
/// Names that are not crash logs are never listed.
pub fn stale_crash_logs(names: &[String], keep: usize) -> Vec<String> {
    let mut logs: Vec<(u64, &String)> = names
        .iter()
        .filter_map(|name| crash_number(name).map(|n| (n, name)))
        .collect();
    logs.sort_by(|a, b| b.cmp(a));
    logs.into_iter()
        .skip(keep)
        .map(|(_, name)| name.clone())
        .collect()
}

/// `<data dir>/logs`.
pub fn logs_dir() -> Option<PathBuf> {
    persist::data_dir().map(|dir| dir.join("logs"))
}

/// Writes `report` as `crash-<unix_secs>.log` in `dir` and prunes old logs.
pub fn write_crash_log(dir: &Path, unix_secs: u64, report: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(crash_file_name(unix_secs));
    std::fs::write(&path, report)?;
    let names: Vec<String> = std::fs::read_dir(dir)?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .collect();
    for stale in stale_crash_logs(&names, MAX_CRASH_LOGS) {
        let _ = std::fs::remove_file(dir.join(stale));
    }
    Ok(path)
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Writes a crash log for every panic, then lets the previous hook run.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(dir) = logs_dir() {
            let message = match info.payload().downcast_ref::<&str>() {
                Some(text) => (*text).to_owned(),
                None => info
                    .payload()
                    .downcast_ref::<String>()
                    .cloned()
                    .unwrap_or_else(|| "panic".to_owned()),
            };
            let location = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()));
            let backtrace = std::backtrace::Backtrace::force_capture().to_string();
            let report = crash_report(
                APP_VERSION,
                &format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
                &message,
                location.as_deref(),
                &backtrace,
            );
            let _ = write_crash_log(&dir, unix_now(), &report);
        }
        previous(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn url_credentials_are_removed() {
        let out = redact("fetch https://user:s3cretPW@github.com/a/b.git failed");
        assert_eq!(out, "fetch https://***@github.com/a/b.git failed");
        assert_eq!(redact("https://tok@host/x"), "https://***@host/x");
        assert_eq!(redact("https://host/x@y"), "https://host/x@y");
    }

    #[test]
    fn tokens_and_headers_are_removed() {
        let out = redact("Authorization: Bearer abc123def and ghp_ABCdef123456 x");
        assert!(
            !out.contains("abc123def") && !out.contains("ABCdef123456"),
            "{out}"
        );
        let out = redact("url=https://h/p?access_token=zzz111&page=2");
        assert!(!out.contains("zzz111") && out.contains("page=2"), "{out}");
        assert_eq!(redact("password=hunter2"), "password=[redacted]");
        assert_eq!(redact("plain text stays"), "plain text stays");
    }

    #[test]
    fn summary_lists_the_facts_and_nothing_secret() {
        let info = DiagInfo {
            app_version: "0.3.0-beta.1".into(),
            os: "windows x86_64".into(),
            git: GitInfo::Found {
                version: "2.45.1".into(),
                source: "Bundled MinGit",
            },
            data_dir: Some("C:\\Users\\a\\AppData\\Roaming\\Invoke Git".into()),
            logs_dir: Some("C:\\Users\\a\\AppData\\Roaming\\Invoke Git\\logs".into()),
        };
        let text = summary(&info);
        for want in [
            "0.3.0-beta.1",
            "windows x86_64",
            "2.45.1 (Bundled MinGit)",
            "logs",
        ] {
            assert!(text.contains(want), "{text}");
        }
        let missing = DiagInfo {
            git: GitInfo::Missing,
            ..info
        };
        assert!(summary(&missing).contains("Git: not found"));
    }

    #[test]
    fn only_the_newest_crash_logs_are_kept() {
        let names: Vec<String> = [
            "crash-9.log",
            "crash-10.log",
            "crash-2.log",
            "notes.txt",
            "crash-x.log",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(stale_crash_logs(&names, 2), vec!["crash-2.log".to_owned()]);
        assert!(stale_crash_logs(&names, 3).is_empty());
        assert_eq!(stale_crash_logs(&names, 0).len(), 3);
    }

    #[test]
    fn a_crash_log_is_written_redacted_and_rotated() {
        let dir = std::env::temp_dir().join(format!("ig-crash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for n in 1..=12u64 {
            let report = crash_report(
                "0.3.0-beta.1",
                "windows x86_64",
                "push failed for https://me:topsecretPW@host/r.git",
                Some("src/main.rs:1:1"),
                "bt",
            );
            let path = write_crash_log(&dir, n, &report).unwrap();
            let text = std::fs::read_to_string(path).unwrap();
            assert!(!text.contains("topsecretPW"), "{text}");
            assert!(text.contains("https://***@host/r.git"));
        }
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left.len(), MAX_CRASH_LOGS);
        assert!(!left.contains(&"crash-1.log".to_owned()));
        assert!(left.contains(&"crash-12.log".to_owned()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    proptest! {
        #[test]
        fn url_passwords_never_survive(
            user in "US[a-z0-9]{6}",
            pass in "PW[a-z0-9]{8}",
            path in "[a-z/]{0,12}",
        ) {
            let text = format!("error: https://{user}:{pass}@example.org/{path} end");
            let out = redact(&text);
            prop_assert!(!out.contains(&pass), "{}", out);
            prop_assert!(!out.contains(&user), "{}", out);
        }

        #[test]
        fn forge_tokens_never_survive(body in "[A-Za-z0-9]{12,30}", which in 0usize..TOKEN_PREFIXES.len()) {
            let token = format!("{}{body}", TOKEN_PREFIXES[which]);
            let out = redact(&format!("auth {token} done"));
            prop_assert!(!out.contains(&body), "{}", out);
        }

        #[test]
        fn redaction_is_idempotent_and_total(text in "\\PC{0,120}") {
            let once = redact(&text);
            prop_assert_eq!(redact(&once), once);
        }
    }
}
