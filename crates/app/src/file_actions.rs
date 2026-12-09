//! Pure helpers for the file and commit context menus (B6): the `.gitignore`
//! rule a menu entry adds, appending it without duplicates, and the web URLs
//! of a commit on GitHub or GitLab. No IO: the shell reads the remote and
//! writes the file.

/// What "Add to .gitignore" ignores.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IgnoreRule {
    /// This one file, anchored at the repo root.
    File(String),
    /// Every file with this extension (without the dot).
    Extension(String),
    /// A whole folder, anchored at the repo root.
    Folder(String),
}

/// Escapes what git would read as pattern syntax.
fn escape(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 2);
    for (i, c) in path.char_indices() {
        let special =
            matches!(c, '*' | '?' | '[' | '\\') || (c == ' ' && i + c.len_utf8() == path.len());
        if special {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

impl IgnoreRule {
    /// The rules offered for the repo path `path` (forward slashes): the file,
    /// its extension when it has one, and its folder when it is in one.
    pub fn options_for(path: &str) -> Vec<IgnoreRule> {
        let path = path.trim_matches('/');
        let mut rules = Vec::new();
        if path.is_empty() {
            return rules;
        }
        rules.push(IgnoreRule::File(path.to_owned()));
        let (dir, name) = match path.rsplit_once('/') {
            Some((dir, name)) => (Some(dir), name),
            None => (None, path),
        };
        if let Some((stem, ext)) = name.rsplit_once('.')
            && !stem.is_empty()
            && !ext.is_empty()
        {
            rules.push(IgnoreRule::Extension(ext.to_owned()));
        }
        if let Some(dir) = dir.filter(|dir| !dir.is_empty()) {
            rules.push(IgnoreRule::Folder(dir.to_owned()));
        }
        rules
    }

    /// The line written to `.gitignore`.
    pub fn line(&self) -> String {
        match self {
            IgnoreRule::File(path) => format!("/{}", escape(path)),
            IgnoreRule::Extension(ext) => format!("*.{}", escape(ext)),
            IgnoreRule::Folder(dir) => format!("/{}/", escape(dir)),
        }
    }

    pub fn label(&self) -> String {
        match self {
            IgnoreRule::File(path) => format!("Ignore {}", path.rsplit('/').next().unwrap_or(path)),
            IgnoreRule::Extension(ext) => format!("Ignore *.{ext}"),
            IgnoreRule::Folder(dir) => format!("Ignore folder {dir}/"),
        }
    }
}

/// `existing` with `rule` added as its own line, or `None` when a line says
/// the same already (nothing to write). Keeps the file's line endings and
/// makes sure the old last line ends first.
pub fn append_gitignore_rule(existing: &str, rule: &str) -> Option<String> {
    let rule = rule.trim();
    if rule.is_empty() || existing.lines().any(|line| line.trim() == rule) {
        return None;
    }
    let eol = if existing.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut out = existing.to_owned();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push_str(eol);
    }
    out.push_str(rule);
    out.push_str(eol);
    Some(out)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Forge {
    GitHub,
    GitLab,
}

/// The `(host, path)` of a remote URL: `https://`, `http://`, `ssh://` and
/// the `user@host:org/repo` form. SSH ports are dropped (they are not web
/// ports); HTTP ports are kept.
fn split_remote(url: &str) -> Option<(String, String)> {
    let url = url.trim();
    if url.is_empty() || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let (host, path) = if let Some((scheme, rest)) = url.split_once("://") {
        let (authority, path) = rest.split_once('/')?;
        let authority = authority.rsplit('@').next()?;
        let host = match scheme {
            "https" | "http" => authority,
            "ssh" | "git" | "git+ssh" | "ssh+git" => authority.split(':').next()?,
            _ => return None,
        };
        (host, path)
    } else {
        let (authority, path) = url.split_once(':')?;
        (authority.rsplit('@').next()?, path.trim_start_matches('/'))
    };
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let host_ok = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'));
    let segments: Vec<&str> = path.split('/').collect();
    let path_ok = segments.len() >= 2
        && segments
            .iter()
            .all(|s| !s.is_empty() && *s != "." && *s != "..");
    (host_ok && path_ok).then(|| (host.to_ascii_lowercase(), path.to_owned()))
}

fn forge_of(host: &str) -> Option<Forge> {
    let name = host.split(':').next().unwrap_or(host);
    if name == "github.com" || name == "www.github.com" {
        Some(Forge::GitHub)
    } else if name == "gitlab.com" || name.split('.').any(|part| part.contains("gitlab")) {
        Some(Forge::GitLab)
    } else {
        None
    }
}

/// The repository's page on its forge, for a GitHub, GitLab.com or
/// self-hosted GitLab (a host with `gitlab` in its name) remote.
#[allow(dead_code)] // wanted by the repo quick menu (B7)
pub fn repo_web_url(remote_url: &str) -> Option<String> {
    let (host, path) = split_remote(remote_url)?;
    forge_of(&host)?;
    Some(format!("https://{host}/{path}"))
}

/// The commit's page on the forge; `oid` must be 7 to 64 hex digits.
pub fn commit_web_url(remote_url: &str, oid: &str) -> Option<String> {
    let (host, path) = split_remote(remote_url)?;
    if !(7..=64).contains(&oid.len()) || !oid.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let oid = oid.to_ascii_lowercase();
    Some(match forge_of(&host)? {
        Forge::GitHub => format!("https://{host}/{path}/commit/{oid}"),
        Forge::GitLab => format!("https://{host}/{path}/-/commit/{oid}"),
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const OID: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn rules_offered_depend_on_the_path() {
        assert_eq!(
            IgnoreRule::options_for("a.log"),
            [
                IgnoreRule::File("a.log".into()),
                IgnoreRule::Extension("log".into())
            ]
        );
        assert_eq!(
            IgnoreRule::options_for("build/out/x.o"),
            [
                IgnoreRule::File("build/out/x.o".into()),
                IgnoreRule::Extension("o".into()),
                IgnoreRule::Folder("build/out".into())
            ]
        );
        // A dot file has no extension.
        assert_eq!(
            IgnoreRule::options_for(".env"),
            [IgnoreRule::File(".env".into())]
        );
    }

    #[test]
    fn rule_lines() {
        assert_eq!(IgnoreRule::File("a/b.txt".into()).line(), "/a/b.txt");
        assert_eq!(IgnoreRule::Extension("log".into()).line(), "*.log");
        assert_eq!(IgnoreRule::Folder("target".into()).line(), "/target/");
        assert_eq!(IgnoreRule::File("#x".into()).line(), "/#x");
        assert_eq!(IgnoreRule::File("a*b".into()).line(), "/a\\*b");
    }

    #[test]
    fn append_adds_once() {
        assert_eq!(
            append_gitignore_rule("", "*.log").as_deref(),
            Some("*.log\n")
        );
        assert_eq!(
            append_gitignore_rule("a\nb", "*.log").as_deref(),
            Some("a\nb\n*.log\n")
        );
        assert_eq!(
            append_gitignore_rule("a\r\n", "*.log").as_deref(),
            Some("a\r\n*.log\r\n")
        );
        assert_eq!(append_gitignore_rule("x\n*.log\n", "*.log"), None);
        assert_eq!(append_gitignore_rule("x\r\n*.log  \r\n", "*.log"), None);
    }

    #[test]
    fn urls_for_each_forge_and_scheme() {
        let want = format!("https://github.com/o/r/commit/{OID}");
        for url in [
            "git@github.com:o/r.git",
            "https://github.com/o/r.git",
            "https://user@github.com/o/r",
            "ssh://git@github.com:22/o/r.git",
        ] {
            assert_eq!(
                commit_web_url(url, OID).as_deref(),
                Some(want.as_str()),
                "{url}"
            );
        }
        let want = format!("https://gitlab.com/g/s/r/-/commit/{OID}");
        for url in ["git@gitlab.com:g/s/r.git", "https://gitlab.com/g/s/r.git"] {
            assert_eq!(
                commit_web_url(url, OID).as_deref(),
                Some(want.as_str()),
                "{url}"
            );
        }
        assert_eq!(
            commit_web_url("ssh://git@gitlab.corp.example:2222/a/b.git", OID).as_deref(),
            Some(format!("https://gitlab.corp.example/a/b/-/commit/{OID}").as_str())
        );
        assert_eq!(
            repo_web_url("https://gitlab.corp.example:8443/a/b.git").as_deref(),
            Some("https://gitlab.corp.example:8443/a/b")
        );
        assert_eq!(
            repo_web_url("git@github.com:o/r.git").as_deref(),
            Some("https://github.com/o/r")
        );
    }

    #[test]
    fn unknown_or_bad_remotes_give_nothing() {
        assert_eq!(commit_web_url("git@example.com:o/r.git", OID), None);
        assert_eq!(commit_web_url("/local/path", OID), None);
        assert_eq!(commit_web_url("https://github.com/only", OID), None);
        assert_eq!(commit_web_url("https://github.com/o/r", "xyz"), None);
        assert_eq!(commit_web_url("", OID), None);
        assert_eq!(repo_web_url("file:///a/b"), None);
    }

    proptest! {
        #[test]
        fn append_never_duplicates(existing in "[a-z*/.\n]{0,40}", rule in "[a-z*/.]{1,10}") {
            if let Some(next) = append_gitignore_rule(&existing, &rule) {
                prop_assert!(next.starts_with(&existing));
                prop_assert_eq!(next.lines().filter(|l| l.trim() == rule).count(),
                    existing.lines().filter(|l| l.trim() == rule).count() + 1);
                // A second append is a no-op.
                prop_assert_eq!(append_gitignore_rule(&next, &rule), None);
            } else {
                prop_assert!(existing.lines().any(|l| l.trim() == rule));
            }
        }

        #[test]
        fn rule_lines_are_never_empty_or_comments(path in "[a-zA-Z0-9_./#! -]{1,20}") {
            for rule in IgnoreRule::options_for(&path) {
                let line = rule.line();
                prop_assert!(!line.is_empty());
                prop_assert!(line.starts_with('/') || line.starts_with("*."));
            }
        }

        #[test]
        fn web_urls_follow_the_shape(
            host in prop::sample::select(vec!["github.com", "gitlab.com", "gitlab.example.org"]),
            org in "[a-z][a-z0-9-]{0,8}",
            repo in "[a-z][a-z0-9_-]{0,8}",
            oid in "[0-9a-f]{7,40}",
            style in 0usize..4,
        ) {
            let remote = match style {
                0 => format!("git@{host}:{org}/{repo}.git"),
                1 => format!("https://{host}/{org}/{repo}.git"),
                2 => format!("https://{host}/{org}/{repo}"),
                _ => format!("ssh://git@{host}/{org}/{repo}.git"),
            };
            let url = commit_web_url(&remote, &oid).expect("known forge");
            let base = repo_web_url(&remote).expect("known forge");
            prop_assert_eq!(&base, &format!("https://{host}/{org}/{repo}"));
            prop_assert!(url.starts_with(&base));
            prop_assert!(url.ends_with(&oid));
            prop_assert!(!url.contains(".git"));
        }

        #[test]
        fn url_builders_never_panic(remote in ".{0,60}", oid in ".{0,50}") {
            let _ = commit_web_url(&remote, &oid);
            let _ = repo_web_url(&remote);
        }
    }
}
