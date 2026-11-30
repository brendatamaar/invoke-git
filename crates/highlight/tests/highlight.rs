use highlight::{Capture, HighlightError, Language, Span, detect, highlight, spans_in};
use proptest::prelude::*;

fn run(lang: Language, text: &str) -> Vec<Span> {
    highlight(lang, text, &|| false).expect("highlight")
}

fn check_invariants(text: &str, spans: &[Span]) {
    let mut prev_end = 0;
    for s in spans {
        assert!(s.start < s.end, "empty span {s:?}");
        assert!(s.end <= text.len(), "span past text {s:?}");
        assert!(
            text.is_char_boundary(s.start),
            "start not on boundary {s:?}"
        );
        assert!(text.is_char_boundary(s.end), "end not on boundary {s:?}");
        assert!(s.start >= prev_end, "unsorted or overlapping at {s:?}");
        prev_end = s.end;
    }
}

/// (language, sample, expected capture, the text it must cover)
const SAMPLES: &[(Language, &str, Capture, &str)] = &[
    (
        Language::Rust,
        "fn main() { let x = 1; }\n",
        Capture::Keyword,
        "fn",
    ),
    (
        Language::Rust,
        "// note\nfn a() {}\n",
        Capture::Comment,
        "// note",
    ),
    (
        Language::TypeScript,
        "const x: number = 1;\n",
        Capture::Keyword,
        "const",
    ),
    (
        Language::TypeScript,
        "let s: string = \"hi\";\n",
        Capture::Type,
        "string",
    ),
    (
        Language::Tsx,
        "const a = <div>{\"hi\"}</div>;\n",
        Capture::String,
        "\"hi\"",
    ),
    (
        Language::JavaScript,
        "function f() { return 1; }\n",
        Capture::Keyword,
        "function",
    ),
    (
        Language::Go,
        "package main\nfunc main() {}\n",
        Capture::Keyword,
        "func",
    ),
    (
        Language::Java,
        "class A { int x = 1; }\n",
        Capture::Keyword,
        "class",
    ),
    (
        Language::Kotlin,
        "fun main() { val x = \"a\" }\n",
        Capture::Keyword,
        "fun",
    ),
    (
        Language::Kotlin,
        "val x = \"a\"\n",
        Capture::String,
        "\"a\"",
    ),
    (
        Language::Python,
        "def f():\n    return 1\n",
        Capture::Keyword,
        "def",
    ),
    (Language::Json, "{\"a\": 1}\n", Capture::Number, "1"),
    (Language::Yaml, "a: \"b\"\n", Capture::String, "\"b\""),
    (Language::Toml, "a = \"b\"\n", Capture::String, "\"b\""),
    (
        Language::Markdown,
        "# Title\n\ntext\n",
        Capture::Keyword,
        "Title",
    ),
    (
        Language::Html,
        "<div class=\"a\"></div>\n",
        Capture::Type,
        "div",
    ),
    (
        Language::Css,
        "a { color: red; } /* c */\n",
        Capture::Comment,
        "/* c */",
    ),
    (
        Language::Sql,
        "SELECT 1 FROM t;\n",
        Capture::Keyword,
        "SELECT",
    ),
    (
        Language::Bash,
        "if true; then echo \"x\"; fi\n",
        Capture::Keyword,
        "if",
    ),
    (
        Language::PowerShell,
        "function Get-X { return \"hi\" } # c\n",
        Capture::Keyword,
        "function",
    ),
    (
        Language::PowerShell,
        "$x = \"hi\" # c\n",
        Capture::Comment,
        "# c",
    ),
    (
        Language::Astro,
        "---\nconst a = 1;\n---\n<div class=\"x\">{a}</div>\n",
        Capture::Type,
        "div",
    ),
    (
        Language::Astro,
        "<p>hi</p>\n<!-- c -->\n",
        Capture::Comment,
        "<!-- c -->",
    ),
    (
        Language::Svelte,
        "{#if a}<p class=\"x\">hi</p>{/if}\n",
        Capture::Keyword,
        "if",
    ),
    (
        Language::Svelte,
        "<p class=\"x\">hi</p>\n",
        Capture::Type,
        "p",
    ),
    (
        Language::Vue,
        "<template><div v-if=\"a\">x</div></template>\n",
        Capture::Keyword,
        "v-if",
    ),
    (
        Language::Vue,
        "<template><div>x</div></template>\n",
        Capture::Type,
        "template",
    ),
    (
        Language::Scss,
        "@mixin m($x) { color: $x; }\n",
        Capture::Keyword,
        "@mixin",
    ),
    (
        Language::Scss,
        ".a { color: red; } // c\n",
        Capture::Comment,
        "// c",
    ),
    // Plain CSS inside SCSS comes from the CSS query the SCSS one inherits.
    (
        Language::Scss,
        ".a { .b { width: 10px; } }\n",
        Capture::Number,
        "10",
    ),
    (Language::Xml, "<a b=\"c\">t</a>\n", Capture::Type, "a"),
    (
        Language::Xml,
        "<a b=\"c\">t</a>\n",
        Capture::String,
        "\"c\"",
    ),
];

#[test]
fn every_language_has_a_sample() {
    for lang in Language::ALL {
        assert!(
            SAMPLES.iter().any(|s| s.0 == lang),
            "no sample for {lang:?}"
        );
    }
}

#[test]
fn each_grammar_highlights_its_sample() {
    for &(lang, text, capture, covered) in SAMPLES {
        let spans = run(lang, text);
        check_invariants(text, &spans);
        let hit = spans
            .iter()
            .any(|s| s.capture == capture && text[s.start..s.end].contains(covered));
        assert!(
            hit,
            "{lang:?}: no {capture:?} span over {covered:?} in {spans:?}"
        );
    }
}

#[test]
fn highlighting_is_deterministic() {
    let text = "fn main() { let s = \"a\"; } // c\n";
    assert_eq!(run(Language::Rust, text), run(Language::Rust, text));
}

#[test]
fn utf8_text_snaps_to_char_boundaries() {
    let text = "let s = \"héllo wörld ✓\"; // ünï\n";
    for lang in Language::ALL {
        check_invariants(text, &run(lang, text));
    }
}

#[test]
fn too_many_bytes_is_refused() {
    let text = " ".repeat(highlight::MAX_BYTES + 1);
    assert_eq!(
        highlight(Language::Rust, &text, &|| false),
        Err(HighlightError::TooLarge)
    );
}

#[test]
fn too_many_lines_is_refused() {
    let text = "\n".repeat(highlight::MAX_LINES);
    assert_eq!(
        highlight(Language::Rust, &text, &|| false),
        Err(HighlightError::TooLarge)
    );
}

#[test]
fn cancel_stops_work() {
    let text = "fn a() {}\n".repeat(20_000);
    assert_eq!(
        highlight(Language::Rust, &text, &|| true),
        Err(HighlightError::Cancelled)
    );
}

#[test]
fn cancel_during_query_stops_work() {
    use std::cell::Cell;
    let text = "fn a() { let x = \"s\"; }\n".repeat(4_000);
    // Count the polls of a full run, then cancel on the very last one. The
    // parse finishes before the query starts, so the last poll is the query's.
    let polls = Cell::new(0usize);
    highlight(Language::Rust, &text, &|| {
        polls.set(polls.get() + 1);
        false
    })
    .expect("full run");
    let total = polls.get();
    assert!(total > 1, "expected several polls, got {total}");
    polls.set(0);
    assert_eq!(
        highlight(Language::Rust, &text, &|| {
            polls.set(polls.get() + 1);
            polls.get() >= total
        }),
        Err(HighlightError::Cancelled)
    );
}

#[test]
fn spans_in_returns_touching_spans() {
    let text = "fn a() {} // c\nfn b() {}\n";
    let spans = run(Language::Rust, text);
    let all = spans_in(&spans, 0..text.len());
    assert_eq!(all, &spans[..]);
    assert!(spans_in(&spans, 3..3).is_empty());
    let first_line = spans_in(&spans, 0..15);
    assert!(first_line.iter().all(|s| s.start < 15));
    assert!(first_line.iter().any(|s| s.capture == Capture::Comment));
    let second = spans_in(&spans, 15..text.len());
    assert!(second.iter().all(|s| s.end > 15));
    assert!(!second.is_empty());
}

// --- detection ---
//
// The spec tables below restate `docs` Part 1 independently of `src/detect.rs`;
// the proptests use them as the oracle for the contract
//   detect(p, Some(l), f) = L(l)
//   detect(p, None,    f) = N(base p) <|> E(base p) <|> S(f)

use Language::*;

/// `E`: every extension the spec names.
const EXTS: &[(&str, Language)] = &[
    ("rs", Rust),
    ("ts", TypeScript),
    ("mts", TypeScript),
    ("cts", TypeScript),
    ("tsx", Tsx),
    ("js", JavaScript),
    ("mjs", JavaScript),
    ("cjs", JavaScript),
    ("jsx", JavaScript),
    ("go", Go),
    ("java", Java),
    ("kt", Kotlin),
    ("kts", Kotlin),
    ("py", Python),
    ("pyi", Python),
    ("pyw", Python),
    ("bzl", Python),
    ("bazel", Python),
    ("json", Json),
    ("jsonc", Json),
    ("json5", Json),
    ("webmanifest", Json),
    ("ipynb", Json),
    ("code-workspace", Json),
    ("arb", Json),
    ("yaml", Yaml),
    ("yml", Yaml),
    ("toml", Toml),
    ("md", Markdown),
    ("markdown", Markdown),
    ("mdx", Markdown),
    ("mkd", Markdown),
    ("rmd", Markdown),
    ("html", Html),
    ("htm", Html),
    ("xhtml", Html),
    ("ejs", Html),
    ("hbs", Html),
    ("css", Css),
    ("less", Css),
    ("pcss", Css),
    ("sql", Sql),
    ("psql", Sql),
    ("ddl", Sql),
    ("dml", Sql),
    ("sh", Bash),
    ("bash", Bash),
    ("zsh", Bash),
    ("ksh", Bash),
    ("ash", Bash),
    ("dash", Bash),
    ("env", Bash),
    ("ps1", PowerShell),
    ("psm1", PowerShell),
    ("psd1", PowerShell),
    ("astro", Astro),
    ("svelte", Svelte),
    ("vue", Vue),
    ("scss", Scss),
    ("xml", Xml),
    ("svg", Xml),
    ("plist", Xml),
    ("csproj", Xml),
    ("xaml", Xml),
    ("xsd", Xml),
    ("xsl", Xml),
    ("xslt", Xml),
];

/// `N`: (file name, language, matches ignoring ASCII case).
const NAMES: &[(&str, Language, bool)] = &[
    (".bashrc", Bash, true),
    (".bash_profile", Bash, true),
    (".bash_login", Bash, true),
    (".bash_logout", Bash, true),
    (".zshrc", Bash, true),
    (".zprofile", Bash, true),
    (".zshenv", Bash, true),
    (".profile", Bash, true),
    (".env", Bash, true),
    ("Cargo.lock", Toml, true),
    ("Pipfile", Toml, true),
    ("poetry.lock", Toml, true),
    ("uv.lock", Toml, true),
    ("flake.lock", Json, true),
    (".eslintrc", Json, true),
    (".prettierrc", Json, true),
    (".babelrc", Json, true),
    (".swcrc", Json, true),
    (".jshintrc", Json, true),
    (".clang-format", Yaml, true),
    (".clang-tidy", Yaml, true),
    ("SConstruct", Python, true),
    ("SConscript", Python, true),
    ("BUILD", Python, false),
    ("WORKSPACE", Python, false),
    ("BUILD.bazel", Python, false),
    ("WORKSPACE.bazel", Python, false),
];

/// `L`: aliases and canonical names, plus names with no grammar.
const LINGUIST: &[(&str, Option<Language>)] = &[
    ("Rust", Some(Rust)),
    ("rs", Some(Rust)),
    ("TypeScript", Some(TypeScript)),
    ("ts", Some(TypeScript)),
    ("TSX", Some(Tsx)),
    ("JavaScript", Some(JavaScript)),
    ("js", Some(JavaScript)),
    ("Go", Some(Go)),
    ("Java", Some(Java)),
    ("Kotlin", Some(Kotlin)),
    ("kt", Some(Kotlin)),
    ("Python", Some(Python)),
    ("py", Some(Python)),
    ("JSON", Some(Json)),
    ("JSON with Comments", Some(Json)),
    ("jsonc", Some(Json)),
    ("json5", Some(Json)),
    ("YAML", Some(Yaml)),
    ("yml", Some(Yaml)),
    ("TOML", Some(Toml)),
    ("Markdown", Some(Markdown)),
    ("md", Some(Markdown)),
    ("mdx", Some(Markdown)),
    ("HTML", Some(Html)),
    ("CSS", Some(Css)),
    ("SQL", Some(Sql)),
    ("Shell", Some(Bash)),
    ("zsh", Some(Bash)),
    ("shellscript", Some(Bash)),
    ("PowerShell", Some(PowerShell)),
    ("pwsh", Some(PowerShell)),
    ("Astro", Some(Astro)),
    ("Svelte", Some(Svelte)),
    ("Vue", Some(Vue)),
    ("SCSS", Some(Scss)),
    ("XML", Some(Xml)),
    ("svg", Some(Xml)),
    ("Ruby", None),
    ("Text", None),
    ("", None),
];

const SHEBANGS: &[(&str, Option<Language>)] = &[
    ("#!/bin/sh", Some(Bash)),
    ("#!/usr/bin/env bash", Some(Bash)),
    ("#!/bin/zsh", Some(Bash)),
    ("#!/usr/bin/env dash", Some(Bash)),
    ("#!/bin/ksh -e", Some(Bash)),
    ("#!/bin/ash", Some(Bash)),
    ("#!/usr/bin/python3.11", Some(Python)),
    ("#!/usr/bin/env python3.12", Some(Python)),
    ("#!/usr/bin/env -S uv run --script", Some(Python)),
    ("#!/usr/bin/env node", Some(JavaScript)),
    ("#!/usr/bin/env tsx", Some(TypeScript)),
    ("#!/usr/bin/env ts-node", Some(TypeScript)),
    ("#!/usr/bin/env pwsh", Some(PowerShell)),
    ("#!/usr/bin/powershell -NoProfile", Some(PowerShell)),
    ("#!/usr/bin/perl", None),
    ("not a shebang", None),
];

fn spec_name(base: &str) -> Option<Language> {
    let lower = base.to_ascii_lowercase();
    NAMES
        .iter()
        .find(|(n, _, ci)| {
            if *ci {
                n.to_ascii_lowercase() == lower
            } else {
                *n == base
            }
        })
        .map(|r| r.1)
        .or_else(|| lower.starts_with(".env.").then_some(Bash))
}

fn spec_ext(base: &str) -> Option<Language> {
    let (stem, ext) = base.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    let ext = ext.to_ascii_lowercase();
    EXTS.iter().find(|(e, _)| *e == ext).map(|r| r.1)
}

/// Flip the case of ASCII letters by the bits of `mask`.
fn mix_case(s: &str, mask: u64) -> String {
    s.chars()
        .enumerate()
        .map(|(i, c)| {
            if mask >> (i % 64) & 1 == 1 {
                if c.is_ascii_lowercase() {
                    c.to_ascii_uppercase()
                } else {
                    c.to_ascii_lowercase()
                }
            } else {
                c
            }
        })
        .collect()
}

/// A file name: a table name (case mixed where the spec allows), a
/// `.env.<x>` name, a stem with a known/junk/no extension, or a dotfile.
fn base_strategy() -> impl Strategy<Value = String> {
    let ext = prop_oneof![
        (0..EXTS.len(), any::<u64>()).prop_map(|(i, m)| mix_case(EXTS[i].0, m)),
        "[0-9]{1,3}",
    ];
    prop_oneof![
        (0..NAMES.len(), any::<u64>()).prop_map(|(i, m)| {
            let (n, _, ci) = NAMES[i];
            if ci { mix_case(n, m) } else { n.to_string() }
        }),
        (ext.clone(), any::<u64>()).prop_map(|(e, m)| mix_case(&format!(".env.{e}"), m)),
        ("[a-z]{1,6}", prop::option::of(ext)).prop_map(|(s, e)| match e {
            Some(e) => format!("{s}.{e}"),
            None => s,
        }),
        "\\.[a-z]{1,8}",
    ]
}

fn dirs_strategy() -> impl Strategy<Value = Vec<String>> {
    prop::collection::vec("[a-zA-Z0-9_. -]{1,6}", 0..3)
}

fn join(dirs: &[String], base: &str, sep: char) -> String {
    let mut path = String::new();
    for d in dirs {
        path.push_str(d);
        path.push(sep);
    }
    path.push_str(base);
    path
}

#[test]
fn detection_examples() {
    assert_eq!(detect("a/b.rs", None, None), Some(Rust));
    assert_eq!(detect("a\\B.RS", None, None), Some(Rust));
    assert_eq!(detect("x.rs", Some("Python"), None), Some(Python));
    assert_eq!(detect("x.rs", Some("Ruby"), None), None);
    assert_eq!(
        detect("run", None, Some("#!/usr/bin/env python3")),
        Some(Python)
    );
    assert_eq!(detect("run", None, Some("#!/bin/bash -e")), Some(Bash));
    assert_eq!(
        detect("run", None, Some("#!/usr/bin/env -S node --x")),
        Some(JavaScript)
    );
    assert_eq!(detect("run", None, Some("#!/usr/bin/perl")), None);
    assert_eq!(detect("run", None, Some("# hi")), None);
    assert_eq!(detect(".bashrc", None, None), Some(Bash));
    assert_eq!(detect("x.rs", None, Some("#!/bin/sh")), Some(Rust));
    assert_eq!(detect("Makefile", None, None), None);
    assert_eq!(detect(".rs", None, None), None);
    // Name beats extension: `lock` is no extension, `.env.json` is Bash.
    assert_eq!(detect("a/Cargo.lock", None, None), Some(Toml));
    assert_eq!(detect("cargo.LOCK", None, None), Some(Toml));
    assert_eq!(detect(".env.json", None, None), Some(Bash));
    assert_eq!(detect(".ENV.Local", None, None), Some(Bash));
    assert_eq!(detect(".zshrc", None, Some("#!/usr/bin/perl")), Some(Bash));
    // Bazel names are exact: a lowercase `build` is not guessed.
    assert_eq!(detect("pkg/BUILD", None, None), Some(Python));
    assert_eq!(detect("pkg/build", None, None), None);
    assert_eq!(detect("Workspace", None, None), None);
    assert_eq!(detect("build.bazel", None, None), Some(Python));
    assert_eq!(detect("x.code-workspace", None, None), Some(Json));
    assert_eq!(detect("icon.SVG", None, None), Some(Xml));
    assert_eq!(detect("app.csproj", None, None), Some(Xml));
    assert_eq!(detect("Profile.ps1", None, None), Some(PowerShell));
    assert_eq!(detect("a.vue", Some(" vue "), None), Some(Vue));
    assert_eq!(detect("a.scss", Some("Less"), None), None);
}

proptest! {
    /// D3 + D4: the linguist name decides alone; otherwise name, then
    /// extension, then shebang, for every combination.
    #[test]
    fn detection_order(
        dirs in dirs_strategy(),
        base in base_strategy(),
        attr in prop::option::of(0..LINGUIST.len()),
        shebang in prop::option::of(0..SHEBANGS.len()),
    ) {
        let path = join(&dirs, &base, '/');
        let first_line = shebang.map(|i| SHEBANGS[i].0);
        let got = detect(&path, attr.map(|i| LINGUIST[i].0), first_line);

        let expected = match attr {
            Some(a) => LINGUIST[a].1,
            None => spec_name(&base)
                .or_else(|| spec_ext(&base))
                .or_else(|| shebang.and_then(|i| SHEBANGS[i].1)),
        };
        prop_assert_eq!(got, expected, "path {:?}", path);
    }

    /// D5: extension, case-insensitive names and linguist names ignore
    /// ASCII case; linguist names also ignore surrounding whitespace.
    #[test]
    fn detection_ignores_case(
        e in 0..EXTS.len(),
        n in 0..NAMES.len(),
        l in 0..LINGUIST.len(),
        mask in any::<u64>(),
        pad in "[ \t]{0,2}",
        pad2 in "[ \t\n]{0,2}",
    ) {
        let ext = mix_case(EXTS[e].0, mask);
        prop_assert_eq!(detect(&format!("f.{ext}"), None, None), Some(EXTS[e].1));

        let (name, lang, ci) = NAMES[n];
        if ci {
            prop_assert_eq!(detect(&mix_case(name, mask), None, None), Some(lang));
        }

        let alias = format!("{pad}{}{pad2}", mix_case(LINGUIST[l].0, mask));
        prop_assert_eq!(detect("f", Some(&alias), None), LINGUIST[l].1);
    }

    /// D6: only the file name counts, whatever the directory separator.
    #[test]
    fn detection_ignores_directory(
        dirs in dirs_strategy(),
        base in base_strategy(),
        shebang in prop::option::of(0..SHEBANGS.len()),
    ) {
        let line = shebang.map(|i| SHEBANGS[i].0);
        let bare = detect(&base, None, line);
        prop_assert_eq!(detect(&join(&dirs, &base, '/'), None, line), bare);
        prop_assert_eq!(detect(&join(&dirs, &base, '\\'), None, line), bare);
    }

    /// D1 + D2: detection never panics on arbitrary input (any Unicode,
    /// either separator, empty) and gives the same answer twice.
    #[test]
    fn detection_total(
        path in prop_oneof!["\\PC{0,30}", "[a-z./\\\\ é]{0,20}", "(?s:.){0,20}"],
        attr in prop::option::of(prop_oneof!["\\PC{0,10}", "(?s:.){0,10}"]),
        line in prop::option::of(prop_oneof!["\\PC{0,30}", "#![a-z/ -]{0,20}", "(?s:.){0,30}"]),
    ) {
        let a = detect(&path, attr.as_deref(), line.as_deref());
        let b = detect(&path, attr.as_deref(), line.as_deref());
        prop_assert_eq!(a, b);
    }
}

// --- span invariants ---

const FRAGMENTS: &[&str] = &[
    "fn ",
    "let ",
    "{",
    "}",
    "(",
    ")",
    "\"",
    "'",
    "/*",
    "*/",
    "//",
    "<",
    ">",
    "</",
    "#",
    "\n",
    " ",
    "1",
    "0x",
    "é",
    "✓",
    "日本",
    "\u{1F600}",
    "def ",
    ":",
    "=",
    "[",
    "]",
    "```",
    "---",
    "SELECT ",
    "if ",
    "fi",
    "$",
    "${",
    "`",
    "\\",
    "\r\n",
    "\t",
];

fn text_strategy() -> impl Strategy<Value = String> {
    prop_oneof![
        "\\PC{0,200}",
        prop::collection::vec(prop::sample::select(FRAGMENTS), 0..60).prop_map(|v| v.concat()),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// For every grammar and any text (valid or not), spans are non-empty,
    /// sorted, non-overlapping, in range and on char boundaries.
    #[test]
    fn spans_are_well_formed(lang in 0..Language::ALL.len(), text in text_strategy()) {
        let spans = highlight(Language::ALL[lang], &text, &|| false).expect("highlight");
        check_invariants(&text, &spans);
    }

    /// `spans_in` returns exactly the spans that touch the range.
    #[test]
    fn spans_in_matches_filter(text in text_strategy(), a in 0usize..300, b in 0usize..300) {
        let spans = highlight(Language::Rust, &text, &|| false).expect("highlight");
        let range = a.min(b)..a.max(b);
        let expected: Vec<Span> = spans
            .iter()
            .copied()
            .filter(|s| s.start < range.end && s.end > range.start)
            .collect();
        prop_assert_eq!(spans_in(&spans, range), &expected[..]);
    }
}
