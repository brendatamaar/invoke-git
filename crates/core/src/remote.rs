//! B7: pure rules for remotes and repo identity: which names and URLs may
//! be handed to `git remote`, which `user.*` values may be written, and
//! where a recognised forge remote shows up on the web.

use crate::ids::{BranchName, NameProblem};

/// Why a typed remote name is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteNameProblem {
    /// Same rules as a branch name.
    Name(NameProblem),
    /// A remote name is one path part: no slash.
    Slash,
}

/// A remote name is a branch-like name without a slash.
pub fn validate_remote_name(name: &str) -> Result<(), RemoteNameProblem> {
    BranchName::parse(name).map_err(RemoteNameProblem::Name)?;
    if name.contains('/') {
        return Err(RemoteNameProblem::Slash);
    }
    Ok(())
}

pub fn remote_name_problem_text(problem: RemoteNameProblem) -> &'static str {
    match problem {
        RemoteNameProblem::Slash => "A remote name cannot contain a slash.",
        RemoteNameProblem::Name(NameProblem::Empty) => "Type a remote name.",
        RemoteNameProblem::Name(_) => "Use letters, digits, dashes and dots only.",
    }
}

/// Why a typed remote URL is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UrlProblem {
    Empty,
    /// Whitespace or a control character inside.
    BadCharacter,
    /// Would be read as an option by git.
    LeadingDash,
}

pub fn validate_remote_url(url: &str) -> Result<(), UrlProblem> {
    let url = url.trim();
    if url.is_empty() {
        return Err(UrlProblem::Empty);
    }
    if url.starts_with('-') {
        return Err(UrlProblem::LeadingDash);
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(UrlProblem::BadCharacter);
    }
    Ok(())
}

pub fn url_problem_text(problem: UrlProblem) -> &'static str {
    match problem {
        UrlProblem::Empty => "Type a URL.",
        UrlProblem::BadCharacter => "A URL cannot contain spaces.",
        UrlProblem::LeadingDash => "A URL cannot start with a dash.",
    }
}

/// Why a typed `user.name` / `user.email` is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdentityProblem {
    BadCharacter,
}

/// A value for `user.name` / `user.email`: trimmed; blank means "unset the
/// local value" (`None`); a newline or NUL cannot be stored.
pub fn normalize_identity(text: &str) -> Result<Option<String>, IdentityProblem> {
    let text = text.trim();
    if text.chars().any(|c| c.is_control()) {
        return Err(IdentityProblem::BadCharacter);
    }
    Ok((!text.is_empty()).then(|| text.to_owned()))
}

/// The web page of a GitHub or GitLab remote URL (`https`, scp-like or
/// `ssh://`), or `None` for any other host.
pub fn forge_web_url(remote_url: &str) -> Option<String> {
    let url = remote_url.trim();
    let (host, path) = if let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .or_else(|| url.strip_prefix("ssh://"))
        .or_else(|| url.strip_prefix("git://"))
    {
        let rest = rest.rsplit_once('@').map_or(rest, |(_, rest)| rest);
        let (host, path) = rest.split_once('/')?;
        (host.split(':').next()?, path)
    } else {
        // scp-like: git@github.com:owner/repo.git
        let rest = url.split_once('@').map_or(url, |(_, rest)| rest);
        rest.split_once(':')?
    };
    let host = host.to_ascii_lowercase();
    if host != "github.com" && host != "gitlab.com" {
        return None;
    }
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let mut parts = path.split('/');
    let owner = parts.next().filter(|p| !p.is_empty())?;
    let rest: Vec<&str> = parts.collect();
    if rest.is_empty() || rest.iter().any(|p| p.is_empty()) {
        return None;
    }
    if rest.len() > 1 && host == "github.com" {
        return None;
    }
    Some(format!("https://{host}/{owner}/{}", rest.join("/")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn remote_names() {
        assert!(validate_remote_name("origin").is_ok());
        assert!(validate_remote_name("up-stream.2").is_ok());
        assert_eq!(validate_remote_name("a/b"), Err(RemoteNameProblem::Slash));
        assert!(validate_remote_name("").is_err());
        assert!(validate_remote_name("-x").is_err());
        assert!(validate_remote_name("a b").is_err());
    }

    #[test]
    fn remote_urls() {
        assert!(validate_remote_url("https://github.com/o/r.git").is_ok());
        assert!(validate_remote_url("git@github.com:o/r.git").is_ok());
        assert!(validate_remote_url("C:/repos/x").is_ok());
        assert_eq!(validate_remote_url("  "), Err(UrlProblem::Empty));
        assert_eq!(
            validate_remote_url("--upload-pack=x"),
            Err(UrlProblem::LeadingDash)
        );
        assert_eq!(validate_remote_url("a b"), Err(UrlProblem::BadCharacter));
    }

    #[test]
    fn identity_values() {
        assert_eq!(normalize_identity("  Ada "), Ok(Some("Ada".into())));
        assert_eq!(normalize_identity("   "), Ok(None));
        assert!(normalize_identity("a\nb").is_err());
        assert!(normalize_identity("a\0b").is_err());
    }

    #[test]
    fn forge_urls() {
        for url in [
            "https://github.com/o/r.git",
            "https://user@github.com/o/r",
            "git@github.com:o/r.git",
            "ssh://git@github.com/o/r.git",
            "https://GitHub.com/o/r/",
        ] {
            assert_eq!(
                forge_web_url(url).as_deref(),
                Some("https://github.com/o/r"),
                "{url}"
            );
        }
        assert_eq!(
            forge_web_url("git@gitlab.com:g/sub/r.git").as_deref(),
            Some("https://gitlab.com/g/sub/r")
        );
        assert_eq!(forge_web_url("https://example.com/o/r.git"), None);
        assert_eq!(forge_web_url("https://github.com/o"), None);
        assert_eq!(forge_web_url("C:/repos/x"), None);
        assert_eq!(forge_web_url(""), None);
    }

    proptest! {
        #[test]
        fn accepted_urls_are_never_options_or_spaced(url in "\\PC{0,20}") {
            if validate_remote_url(&url).is_ok() {
                let t = url.trim();
                prop_assert!(!t.starts_with('-'));
                prop_assert!(!t.chars().any(|c| c.is_whitespace()));
            }
        }

        #[test]
        fn forge_urls_are_always_https_on_a_known_host(url in "\\PC{0,40}") {
            if let Some(web) = forge_web_url(&url) {
                prop_assert!(web.starts_with("https://github.com/") || web.starts_with("https://gitlab.com/"));
            }
        }

        #[test]
        fn accepted_identity_is_one_clean_line(text in "\\PC*|[a-z \\n\\x00]*") {
            if let Ok(Some(v)) = normalize_identity(&text) {
                prop_assert!(!v.chars().any(|c| c.is_control()));
                prop_assert_eq!(v.trim(), v.as_str());
            }
        }
    }
}
