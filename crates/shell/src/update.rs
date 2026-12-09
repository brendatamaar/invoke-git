//! The passive update check (B1): one GET to the public GitHub releases list,
//! no identifier, no telemetry, failing silently.
//!
//! The comparison and the release picking are pure (text in, value out); only
//! [`check`] and the dismissed-tag file touch the outside world.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use crate::forge::error::ForgeError;
use crate::forge::http::{Http, status_error};
use crate::forge::json::Json;

/// The public releases list of this project.
pub const RELEASES_URL: &str = "https://api.github.com/repos/brendatamaar/invoke-git/releases";

/// A semantic version: `major.minor.patch[-pre.release]`. Build metadata
/// (`+...`) is ignored, as the semver rules say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pre: Vec<PreId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum PreId {
    Num(u64),
    Text(String),
}

impl Ord for PreId {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (PreId::Num(a), PreId::Num(b)) => a.cmp(b),
            // Numeric identifiers rank below textual ones.
            (PreId::Num(_), PreId::Text(_)) => Ordering::Less,
            (PreId::Text(_), PreId::Num(_)) => Ordering::Greater,
            (PreId::Text(a), PreId::Text(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PreId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Version {
    /// Reads `1.2.3`, `v1.2.3`, `1.2.3-beta.1`, `1.2.3+build`. Anything else
    /// is `None`.
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.trim();
        let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
        let text = text.split('+').next()?;
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (text, None),
        };
        let mut parts = core.split('.');
        let major = number(parts.next()?)?;
        let minor = number(parts.next()?)?;
        let patch = number(parts.next()?)?;
        if parts.next().is_some() {
            return None;
        }
        let pre = match pre {
            None => Vec::new(),
            Some(pre) => pre
                .split('.')
                .map(|id| {
                    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                        return None;
                    }
                    Some(match number(id) {
                        Some(n) => PreId::Num(n),
                        None => PreId::Text(id.to_owned()),
                    })
                })
                .collect::<Option<Vec<_>>>()?,
        };
        Some(Version {
            major,
            minor,
            patch,
            pre,
        })
    }
}

fn number(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                // A release ranks above any of its prereleases.
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&other.pre),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// A published release worth telling the user about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub url: String,
}

/// What a check found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateStatus {
    UpToDate,
    Available(Release),
}

/// The newest non-draft release in a releases list (a JSON array). Entries
/// whose tag is not a version, or whose page is not an https link, are
/// skipped.
pub fn latest_release(json: &str) -> Option<Release> {
    let list = Json::parse(json).ok()?;
    list.as_array()?
        .iter()
        .filter(|entry| entry.get("draft").and_then(Json::as_bool) != Some(true))
        .filter_map(|entry| {
            let tag = entry.str_field("tag_name")?;
            let url = entry.str_field("html_url")?;
            if !url.starts_with("https://") {
                return None;
            }
            let version = Version::parse(tag)?;
            Some((
                version,
                Release {
                    tag: tag.to_owned(),
                    url: url.to_owned(),
                },
            ))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, release)| release)
}

/// Compares the running version with a releases list.
pub fn evaluate(current: &str, releases_json: &str) -> UpdateStatus {
    let (Some(current), Some(latest)) = (Version::parse(current), latest_release(releases_json))
    else {
        return UpdateStatus::UpToDate;
    };
    match Version::parse(&latest.tag) {
        Some(candidate) if candidate > current => UpdateStatus::Available(latest),
        _ => UpdateStatus::UpToDate,
    }
}

/// Whether to show `status` given the tag the user dismissed earlier.
pub fn visible(status: &UpdateStatus, dismissed: Option<&str>) -> Option<Release> {
    match status {
        UpdateStatus::Available(release) if dismissed != Some(release.tag.as_str()) => {
            Some(release.clone())
        }
        _ => None,
    }
}

/// One GET of `url`; `current` is the running app version (sent only as the
/// `User-Agent`).
pub fn check_at(url: &str, current: &str) -> Result<UpdateStatus, ForgeError> {
    let http = Http::new()?;
    let agent = format!("invoke-git/{current}");
    let response = http.get(
        url,
        None,
        "application/vnd.github+json",
        &[("User-Agent", agent.as_str())],
    )?;
    if let Some(error) = status_error(&response) {
        return Err(error);
    }
    Ok(evaluate(current, &response.text()))
}

/// The real check, against [`RELEASES_URL`]. Blocking: call from a
/// background thread.
pub fn check(current: &str) -> Result<UpdateStatus, ForgeError> {
    check_at(RELEASES_URL, current)
}

/// Where the dismissed tag is kept.
pub fn dismissed_file(data_dir: &Path) -> PathBuf {
    data_dir.join("update-dismissed.txt")
}

pub fn read_dismissed(data_dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dismissed_file(data_dir)).ok()?;
    let tag = text.trim();
    (!tag.is_empty()).then(|| tag.to_owned())
}

/// Best effort: a failure only means the pill shows again next start.
pub fn write_dismissed(data_dir: &Path, tag: &str) {
    let _ = std::fs::create_dir_all(data_dir);
    let _ = std::fs::write(dismissed_file(data_dir), tag);
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::io::{Read, Write};

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn prereleases_order_below_the_release() {
        assert!(v("0.3.0-beta.1") < v("0.3.0-beta.2"));
        assert!(v("0.3.0-beta.2") < v("0.3.0"));
        assert!(v("0.3.0-beta.2") < v("0.3.0-beta.10"));
        assert!(v("0.3.0-alpha") < v("0.3.0-beta"));
        assert!(v("0.3.0-1") < v("0.3.0-alpha"));
        assert!(v("0.3.0") < v("0.3.1"));
        assert!(v("0.9.9") < v("0.10.0"));
        assert_eq!(v("v1.2.3+build5"), v("1.2.3"));
    }

    #[test]
    fn junk_is_not_a_version() {
        for bad in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "a.b.c",
            "1.2.3-",
            "1.2.3-a..b",
            "-1.2.3",
        ] {
            assert!(Version::parse(bad).is_none(), "{bad}");
        }
    }

    fn releases() -> &'static str {
        r#"[
          {"tag_name":"v9.0.0","html_url":"https://github.com/x/y/releases/tag/v9.0.0","draft":true},
          {"tag_name":"v0.3.0-beta.2","html_url":"https://github.com/x/y/releases/tag/v0.3.0-beta.2","draft":false},
          {"tag_name":"v0.2.0","html_url":"https://github.com/x/y/releases/tag/v0.2.0","draft":false},
          {"tag_name":"nightly","html_url":"https://github.com/x/y/releases/tag/nightly"}
        ]"#
    }

    #[test]
    fn picks_the_newest_non_draft_release() {
        let latest = latest_release(releases()).unwrap();
        assert_eq!(latest.tag, "v0.3.0-beta.2");
        assert!(latest.url.ends_with("v0.3.0-beta.2"));
        assert_eq!(latest_release("not json"), None);
        assert_eq!(latest_release("[]"), None);
    }

    #[test]
    fn evaluates_against_the_running_version() {
        assert!(matches!(
            evaluate("0.3.0-beta.1", releases()),
            UpdateStatus::Available(r) if r.tag == "v0.3.0-beta.2"
        ));
        assert_eq!(evaluate("0.3.0-beta.2", releases()), UpdateStatus::UpToDate);
        assert_eq!(evaluate("1.0.0", releases()), UpdateStatus::UpToDate);
        assert_eq!(evaluate("garbage", releases()), UpdateStatus::UpToDate);
    }

    #[test]
    fn a_dismissed_tag_hides_only_itself() {
        let status = evaluate("0.3.0-beta.1", releases());
        assert!(visible(&status, None).is_some());
        assert!(visible(&status, Some("v0.3.0-beta.1")).is_some());
        assert!(visible(&status, Some("v0.3.0-beta.2")).is_none());
        assert!(visible(&UpdateStatus::UpToDate, None).is_none());
    }

    #[test]
    fn dismissed_tag_round_trips_on_disk() {
        let dir = std::env::temp_dir().join(format!("ig-upd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(read_dismissed(&dir), None);
        write_dismissed(&dir, "v0.3.0-beta.2");
        assert_eq!(read_dismissed(&dir).as_deref(), Some("v0.3.0-beta.2"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Serves one canned answer on a local port; returns the URL and the
    /// request text the server saw.
    fn serve(
        status: &'static str,
        body: &'static str,
    ) -> (String, std::sync::mpsc::Receiver<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/releases", listener.local_addr().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buffer = [0u8; 4096];
                let n = stream.read(&mut buffer).unwrap_or(0);
                let _ = tx.send(String::from_utf8_lossy(&buffer[..n]).into_owned());
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        (url, rx)
    }

    #[test]
    fn mock_server_has_an_update() {
        let (url, seen) = serve("200 OK", releases());
        let status = check_at(&url, "0.3.0-beta.1").unwrap();
        assert!(matches!(status, UpdateStatus::Available(r) if r.tag == "v0.3.0-beta.2"));
        let request = seen.recv().unwrap().to_ascii_lowercase();
        assert!(
            request.contains("user-agent: invoke-git/0.3.0-beta.1"),
            "{request}"
        );
        assert!(!request.contains("authorization"));
        assert!(!request.contains("cookie"));
    }

    #[test]
    fn mock_server_is_up_to_date() {
        let (url, _) = serve("200 OK", releases());
        assert_eq!(check_at(&url, "0.3.0").unwrap(), UpdateStatus::UpToDate);
    }

    #[test]
    fn mock_server_http_failure_is_an_error() {
        let (url, _) = serve("500 Internal Server Error", "boom");
        assert_eq!(
            check_at(&url, "0.3.0").unwrap_err(),
            ForgeError::Server(500)
        );
        let (url, _) = serve("403 Forbidden", "{}");
        assert!(check_at(&url, "0.3.0").is_err());
    }

    #[test]
    fn offline_is_an_error_not_a_panic() {
        // Nothing listens on the port that was just released.
        let port = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        };
        let url = format!("http://127.0.0.1:{port}/releases");
        assert!(check_at(&url, "0.3.0").is_err());
    }

    fn arb_version() -> impl Strategy<Value = String> {
        (
            0u64..50,
            0u64..50,
            0u64..50,
            proptest::option::of("[a-z]{1,4}(\\.[0-9]{1,3})?"),
        )
            .prop_map(|(a, b, c, pre)| match pre {
                Some(pre) => format!("{a}.{b}.{c}-{pre}"),
                None => format!("{a}.{b}.{c}"),
            })
    }

    proptest! {
        #[test]
        fn ordering_is_total_and_consistent(a in arb_version(), b in arb_version(), c in arb_version()) {
            let (a, b, c) = (v(&a), v(&b), v(&c));
            prop_assert_eq!(a.cmp(&b), b.cmp(&a).reverse());
            prop_assert_eq!(a.cmp(&a), Ordering::Equal);
            if a <= b && b <= c {
                prop_assert!(a <= c);
            }
        }

        #[test]
        fn a_release_beats_its_prerelease(a in 0u64..50, b in 0u64..50, c in 0u64..50, pre in "[a-z]{1,4}\\.[0-9]{1,3}") {
            let release = v(&format!("{a}.{b}.{c}"));
            let prerelease = v(&format!("{a}.{b}.{c}-{pre}"));
            prop_assert!(prerelease < release);
        }

        #[test]
        fn parse_never_panics(text in "\\PC{0,24}") {
            let _ = Version::parse(&text);
        }

        #[test]
        fn latest_release_never_panics(text in "\\PC{0,200}") {
            let _ = latest_release(&text);
        }
    }
}
