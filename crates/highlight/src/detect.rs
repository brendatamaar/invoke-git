//! Language detection: `.gitattributes` `linguist-language`, then exact file
//! name, then file extension, then shebang. Everything arrives as data.
//!
//! Contract (`L` linguist, `N` name, `E` extension, `S` shebang):
//!
//! ```text
//! detect(p, Some(l), f) = L(l)                         -- exclusive
//! detect(p, None,    f) = N(base p) <|> E(base p) <|> S(f)
//! ```
//!
//! The tables are plain `const` slices searched linearly, so tests can check
//! them for duplicates and coverage.

/// The shipped grammars. `Tsx` is the TypeScript grammar's JSX variant; the
/// rest are one per language. New variants go at the end (the query cache
/// is indexed by discriminant).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Language {
    Rust,
    TypeScript,
    Tsx,
    JavaScript,
    Go,
    Java,
    Kotlin,
    Python,
    Json,
    Yaml,
    Toml,
    Markdown,
    Html,
    Css,
    Sql,
    Bash,
    PowerShell,
    Astro,
    Svelte,
    Vue,
    Scss,
    Xml,
}

/// `E`: file extension (without the dot, lowercase) to language.
const EXTENSIONS: &[(&str, Language)] = &[
    ("rs", Language::Rust),
    ("ts", Language::TypeScript),
    ("mts", Language::TypeScript),
    ("cts", Language::TypeScript),
    ("tsx", Language::Tsx),
    ("js", Language::JavaScript),
    ("mjs", Language::JavaScript),
    ("cjs", Language::JavaScript),
    ("jsx", Language::JavaScript),
    ("go", Language::Go),
    ("java", Language::Java),
    ("kt", Language::Kotlin),
    ("kts", Language::Kotlin),
    ("py", Language::Python),
    ("pyi", Language::Python),
    ("pyw", Language::Python),
    ("bzl", Language::Python),
    ("bazel", Language::Python),
    ("json", Language::Json),
    ("jsonc", Language::Json),
    ("json5", Language::Json),
    ("webmanifest", Language::Json),
    ("ipynb", Language::Json),
    ("code-workspace", Language::Json),
    ("arb", Language::Json),
    ("yaml", Language::Yaml),
    ("yml", Language::Yaml),
    ("toml", Language::Toml),
    ("md", Language::Markdown),
    ("markdown", Language::Markdown),
    ("mdx", Language::Markdown),
    ("mkd", Language::Markdown),
    ("rmd", Language::Markdown),
    ("html", Language::Html),
    ("htm", Language::Html),
    ("xhtml", Language::Html),
    ("ejs", Language::Html),
    ("hbs", Language::Html),
    ("css", Language::Css),
    ("less", Language::Css),
    ("pcss", Language::Css),
    ("sql", Language::Sql),
    ("psql", Language::Sql),
    ("ddl", Language::Sql),
    ("dml", Language::Sql),
    ("sh", Language::Bash),
    ("bash", Language::Bash),
    ("zsh", Language::Bash),
    ("ksh", Language::Bash),
    ("ash", Language::Bash),
    ("dash", Language::Bash),
    ("env", Language::Bash),
    ("ps1", Language::PowerShell),
    ("psm1", Language::PowerShell),
    ("psd1", Language::PowerShell),
    ("astro", Language::Astro),
    ("svelte", Language::Svelte),
    ("vue", Language::Vue),
    ("scss", Language::Scss),
    ("xml", Language::Xml),
    ("svg", Language::Xml),
    ("plist", Language::Xml),
    ("csproj", Language::Xml),
    ("xaml", Language::Xml),
    ("xsd", Language::Xml),
    ("xsl", Language::Xml),
    ("xslt", Language::Xml),
];

/// `N`, ASCII-case-insensitive part: exact file names (lowercase here).
const NAMES: &[(&str, Language)] = &[
    (".bashrc", Language::Bash),
    (".bash_profile", Language::Bash),
    (".bash_login", Language::Bash),
    (".bash_logout", Language::Bash),
    (".zshrc", Language::Bash),
    (".zprofile", Language::Bash),
    (".zshenv", Language::Bash),
    (".profile", Language::Bash),
    (".env", Language::Bash),
    ("cargo.lock", Language::Toml),
    ("pipfile", Language::Toml),
    ("poetry.lock", Language::Toml),
    ("uv.lock", Language::Toml),
    ("flake.lock", Language::Json),
    (".eslintrc", Language::Json),
    (".prettierrc", Language::Json),
    (".babelrc", Language::Json),
    (".swcrc", Language::Json),
    (".jshintrc", Language::Json),
    (".clang-format", Language::Yaml),
    (".clang-tidy", Language::Yaml),
    ("sconstruct", Language::Python),
    ("sconscript", Language::Python),
];

/// `N`, case-sensitive part: Bazel files. A lowercase `build` or `workspace`
/// is too often something else (a script, a directory-like file) to guess.
const EXACT_NAMES: &[(&str, Language)] = &[
    ("BUILD", Language::Python),
    ("BUILD.bazel", Language::Python),
    ("WORKSPACE", Language::Python),
    ("WORKSPACE.bazel", Language::Python),
];

/// `N`, ASCII-case-insensitive prefixes (lowercase here): `.env.local`,
/// `.env.production`, ...
const NAME_PREFIXES: &[(&str, Language)] = &[(".env.", Language::Bash)];

/// `S`: interpreter program names (after `env`). `python3.12` and friends
/// match by the `python` prefix in [`Language::from_shebang`].
const INTERPRETERS: &[(&str, Language)] = &[
    ("sh", Language::Bash),
    ("bash", Language::Bash),
    ("zsh", Language::Bash),
    ("dash", Language::Bash),
    ("ksh", Language::Bash),
    ("ash", Language::Bash),
    ("uv", Language::Python),
    ("node", Language::JavaScript),
    ("nodejs", Language::JavaScript),
    ("deno", Language::JavaScript),
    ("bun", Language::JavaScript),
    ("tsx", Language::TypeScript),
    ("ts-node", Language::TypeScript),
    ("pwsh", Language::PowerShell),
    ("powershell", Language::PowerShell),
];

/// `L`: linguist language names and common aliases (lowercase here).
const LINGUIST: &[(&str, Language)] = &[
    ("rust", Language::Rust),
    ("rs", Language::Rust),
    ("typescript", Language::TypeScript),
    ("ts", Language::TypeScript),
    ("tsx", Language::Tsx),
    ("javascript", Language::JavaScript),
    ("js", Language::JavaScript),
    ("jsx", Language::JavaScript),
    ("go", Language::Go),
    ("java", Language::Java),
    ("kotlin", Language::Kotlin),
    ("kt", Language::Kotlin),
    ("python", Language::Python),
    ("py", Language::Python),
    ("json", Language::Json),
    ("json with comments", Language::Json),
    ("jsonc", Language::Json),
    ("json5", Language::Json),
    ("yaml", Language::Yaml),
    ("yml", Language::Yaml),
    ("toml", Language::Toml),
    ("markdown", Language::Markdown),
    ("md", Language::Markdown),
    ("mdx", Language::Markdown),
    ("html", Language::Html),
    ("css", Language::Css),
    ("sql", Language::Sql),
    ("shell", Language::Bash),
    ("bash", Language::Bash),
    ("sh", Language::Bash),
    ("zsh", Language::Bash),
    ("shellscript", Language::Bash),
    ("powershell", Language::PowerShell),
    ("pwsh", Language::PowerShell),
    ("astro", Language::Astro),
    ("svelte", Language::Svelte),
    ("vue", Language::Vue),
    ("scss", Language::Scss),
    ("xml", Language::Xml),
    ("svg", Language::Xml),
];

fn lookup(table: &[(&str, Language)], key: &str) -> Option<Language> {
    table.iter().find(|(k, _)| *k == key).map(|&(_, l)| l)
}

impl Language {
    pub const ALL: [Language; 22] = [
        Language::Rust,
        Language::TypeScript,
        Language::Tsx,
        Language::JavaScript,
        Language::Go,
        Language::Java,
        Language::Kotlin,
        Language::Python,
        Language::Json,
        Language::Yaml,
        Language::Toml,
        Language::Markdown,
        Language::Html,
        Language::Css,
        Language::Sql,
        Language::Bash,
        Language::PowerShell,
        Language::Astro,
        Language::Svelte,
        Language::Vue,
        Language::Scss,
        Language::Xml,
    ];

    /// The canonical linguist name; [`Language::from_linguist_name`] maps it
    /// back to `self`.
    pub const fn linguist_name(self) -> &'static str {
        match self {
            Language::Rust => "Rust",
            Language::TypeScript => "TypeScript",
            Language::Tsx => "TSX",
            Language::JavaScript => "JavaScript",
            Language::Go => "Go",
            Language::Java => "Java",
            Language::Kotlin => "Kotlin",
            Language::Python => "Python",
            Language::Json => "JSON",
            Language::Yaml => "YAML",
            Language::Toml => "TOML",
            Language::Markdown => "Markdown",
            Language::Html => "HTML",
            Language::Css => "CSS",
            Language::Sql => "SQL",
            Language::Bash => "Shell",
            Language::PowerShell => "PowerShell",
            Language::Astro => "Astro",
            Language::Svelte => "Svelte",
            Language::Vue => "Vue",
            Language::Scss => "SCSS",
            Language::Xml => "XML",
        }
    }

    /// Match a linguist language name (`Rust`, `Shell`, `TSX`) or a common
    /// alias (`yml`, `py`), ignoring ASCII case and surrounding whitespace.
    pub fn from_linguist_name(name: &str) -> Option<Language> {
        lookup(LINGUIST, &name.trim().to_ascii_lowercase())
    }

    /// Match a file name's extension (without the dot), ignoring ASCII case.
    pub fn from_extension(ext: &str) -> Option<Language> {
        lookup(EXTENSIONS, &ext.to_ascii_lowercase())
    }

    /// Match an exact file name (no directory): `Cargo.lock`, `.zshrc`,
    /// `.env.local`, `BUILD`. ASCII-case-insensitive except the Bazel names.
    pub fn from_file_name(name: &str) -> Option<Language> {
        let lower = name.to_ascii_lowercase();
        lookup(EXACT_NAMES, name)
            .or_else(|| lookup(NAMES, &lower))
            .or_else(|| {
                NAME_PREFIXES
                    .iter()
                    .find(|(p, _)| lower.starts_with(p))
                    .map(|&(_, l)| l)
            })
    }

    /// Match a `#!` line: the interpreter, or the program after `env`.
    pub fn from_shebang(first_line: &str) -> Option<Language> {
        let rest = first_line.strip_prefix("#!")?;
        let mut words = rest.split_whitespace();
        let mut program = basename(words.next()?);
        if program == "env" {
            // `env -S uv run`, `env FOO=1 python3`: first plain word.
            program = basename(words.find(|w| !w.starts_with('-') && !w.contains('='))?);
        }
        if program.starts_with("python") {
            Some(Language::Python)
        } else {
            lookup(INTERPRETERS, program)
        }
    }
}

fn basename(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// Pick the grammar for a file, or `None` for plain text.
///
/// - `linguist_language`: the value of the `linguist-language` attribute for
///   this path, if `.gitattributes` sets one. When set, it decides alone: a
///   name with no shipped grammar means plain text, and detection does not
///   fall through to the file name.
/// - `path`: the repo path, with `/` or `\` separators. Its exact file name
///   is checked first (`Cargo.lock`), then its extension.
/// - `first_line`: the first line of the file, for a shebang. Only used when
///   name and extension give nothing.
pub fn detect(
    path: &str,
    linguist_language: Option<&str>,
    first_line: Option<&str>,
) -> Option<Language> {
    if let Some(name) = linguist_language {
        return Language::from_linguist_name(name);
    }
    let file = basename(path);
    Language::from_file_name(file)
        .or_else(|| match file.rsplit_once('.') {
            // `.zshrc` has no extension in the `Path` sense.
            Some((stem, ext)) if !stem.is_empty() => Language::from_extension(ext),
            _ => None,
        })
        .or_else(|| first_line.and_then(Language::from_shebang))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn assert_unique(what: &str, keys: impl IntoIterator<Item = String>) {
        let mut seen = HashSet::new();
        for k in keys {
            assert!(seen.insert(k.clone()), "{what}: duplicate key {k:?}");
        }
    }

    /// D7: every extension, name and alias appears at most once, and keys
    /// are stored in the form they are matched in (lowercase where the match
    /// is case-insensitive), so no row is unreachable.
    #[test]
    fn tables_have_no_duplicates() {
        for (what, table) in [
            ("extensions", EXTENSIONS),
            ("linguist", LINGUIST),
            ("interpreters", INTERPRETERS),
            ("names", NAMES),
            ("name prefixes", NAME_PREFIXES),
        ] {
            assert_unique(what, table.iter().map(|(k, _)| k.to_string()));
            for (k, _) in table {
                assert_eq!(*k, k.to_ascii_lowercase(), "{what}: {k:?} not lowercase");
                assert!(!k.is_empty() && k.trim() == *k, "{what}: bad key {k:?}");
            }
        }
        // Both name tables together, compared without case: an exact row
        // must not shadow (or be shadowed by) a case-insensitive one.
        assert_unique(
            "all names",
            NAMES
                .iter()
                .chain(EXACT_NAMES)
                .map(|(k, _)| k.to_ascii_lowercase()),
        );
        // A prefix must not swallow a whole-name row.
        for (p, _) in NAME_PREFIXES {
            for (n, _) in NAMES.iter().chain(EXACT_NAMES) {
                assert!(!n.to_ascii_lowercase().starts_with(p), "{p:?} covers {n:?}");
            }
        }
        // `python*` is matched by prefix; a table row for it would be dead.
        assert!(INTERPRETERS.iter().all(|(k, _)| !k.starts_with("python")));
    }

    /// D8: every language is reachable from its canonical linguist name and
    /// from at least one extension.
    #[test]
    fn every_language_round_trips() {
        for lang in Language::ALL {
            assert_eq!(
                Language::from_linguist_name(lang.linguist_name()),
                Some(lang),
                "{lang:?}"
            );
            assert!(
                EXTENSIONS.iter().any(|&(_, l)| l == lang),
                "{lang:?} has no extension"
            );
        }
    }

    /// `ALL` lists every variant once, in discriminant order (the query
    /// cache is indexed by `lang as usize`).
    #[test]
    fn all_is_in_discriminant_order() {
        for (i, lang) in Language::ALL.iter().enumerate() {
            assert_eq!(*lang as usize, i, "{lang:?}");
        }
    }
}
