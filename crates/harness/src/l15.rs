//! Law 15 at sequence level (F4): every partial stage or unstage the app
//! applied in a sequence becomes one case in the F3 diff `Case7` layout
//! (`crates/diff/tests/conformance.rs`, `build_patch_case`), kind 15 in the
//! decision frame, judged by `specs/bend/diff/REF.bend` `expected` through
//! `specs/bend/decisions/RUN.bend`.
//!
//! The encoder is a copy of the F3 one with one change: patch headers may
//! name any path (the harness pool has spaces and non-ASCII names), so the
//! tokenizer keeps the header lines it read and renders them back as they
//! were. Lines are interned per case, as in F3.

use std::collections::HashMap;

use diff::{DiffNote, Direction, Eol, LineKind, Mode, PatchSpec, Pick, TextDiff};

/// The per-case numbers and the line table (equal ids = equal line bytes
/// without the line ending).
struct Case {
    ns: Vec<u64>,
    ids: HashMap<String, u64>,
    names: Vec<String>,
}

fn eol_code(eol: Eol) -> u64 {
    match eol {
        Eol::Lf => 0,
        Eol::CrLf => 1,
        Eol::None => 2,
    }
}

/// Cuts at `\n`; `\r\n` is CRLF; a last line without `\n` has no ending; a
/// lone `\r` is content. Independent of `crates/diff/src/lines.rs`.
fn split(text: &str) -> Vec<(&str, Eol)> {
    let mut out = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        match rest.find('\n') {
            Some(i) => {
                let line = &rest[..i];
                rest = &rest[i + 1..];
                match line.strip_suffix('\r') {
                    Some(content) => out.push((content, Eol::CrLf)),
                    None => out.push((line, Eol::Lf)),
                }
            }
            None => {
                out.push((rest, Eol::None));
                rest = "";
            }
        }
    }
    out
}

impl Case {
    fn n(&mut self, value: u64) {
        self.ns.push(value);
    }

    fn id(&mut self, content: &str) -> u64 {
        if let Some(id) = self.ids.get(content) {
            return *id;
        }
        let id = self.names.len() as u64;
        self.ids.insert(content.to_owned(), id);
        self.names.push(content.to_owned());
        id
    }

    fn line(&mut self, content: &str, eol: Eol) {
        let id = self.id(content);
        self.n(id);
        self.n(eol_code(eol));
    }

    fn text(&mut self, text: &str) {
        let lines = split(text);
        let joined: String = lines
            .iter()
            .map(|(content, eol)| format!("{content}{}", eol.as_str()))
            .collect();
        assert_eq!(
            joined, text,
            "law 15: translator: split lines do not join back"
        );
        self.n(lines.len() as u64);
        for (content, eol) in lines {
            self.line(content, eol);
        }
    }

    fn maybe_no(&mut self, no: Option<u32>) {
        match no {
            None => self.n(0),
            Some(value) => {
                self.n(1);
                self.n(u64::from(value));
            }
        }
    }

    fn diff(&mut self, diff: &TextDiff) {
        self.n(match diff.note {
            None => 0,
            Some(DiffNote::TooExpensive) => 1,
            Some(DiffNote::InputTooLarge) => 2,
        });
        self.n(u64::from(diff.stats.added));
        self.n(u64::from(diff.stats.removed));
        self.n(diff.hunks.len() as u64);
        for hunk in &diff.hunks {
            self.n(u64::from(hunk.old_start));
            self.n(u64::from(hunk.old_len));
            self.n(u64::from(hunk.new_start));
            self.n(u64::from(hunk.new_len));
            self.n(hunk.lines.len() as u64);
            for line in &hunk.lines {
                self.n(match line.kind {
                    LineKind::Context => 0,
                    LineKind::Added => 1,
                    LineKind::Removed => 2,
                });
                self.maybe_no(line.old_no);
                self.maybe_no(line.new_no);
                let text = diff.line_text(line).to_string();
                self.line(&text, line.eol);
            }
        }
    }
}

const MARKER: &str = "\\ No newline at end of file\n";

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    DiffGit(String),
    NewMode(u64),
    DelMode(u64),
    MinusA(String),
    MinusNull,
    PlusB(String),
    PlusNull,
    Hunk(u64, u64, u64, u64),
    Body(char, String, Eol),
    Marker,
}

fn mode_code(text: &str) -> Result<u64, String> {
    match text {
        "100644" => Ok(0),
        "100755" => Ok(1),
        _ => Err(format!("unknown mode {text:?}")),
    }
}

fn range(text: &str) -> Result<(u64, u64), String> {
    let (start, len) = text
        .split_once(',')
        .ok_or_else(|| format!("range without length {text:?}"))?;
    let number = |text: &str| {
        if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!("bad number {text:?}"));
        }
        text.parse::<u64>()
            .map_err(|_| format!("bad number {text:?}"))
    };
    Ok((number(start)?, number(len)?))
}

/// Strict tokenizer; an unknown line is an error, never skipped.
fn tokenize(patch: &str) -> Result<Vec<Tok>, String> {
    let lines: Vec<&str> = patch.split_inclusive('\n').collect();
    if lines.iter().any(|line| !line.ends_with('\n')) {
        return Err("patch does not end with a newline".into());
    }
    let mut toks = Vec::new();
    let mut in_hunks = false;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        if i == 1 {
            if !line.starts_with("diff --git ") {
                return Err(format!("bad first line {line:?}"));
            }
            toks.push(Tok::DiffGit(line.to_owned()));
            continue;
        }
        if line.starts_with("@@ ") {
            in_hunks = true;
            let inner = line
                .strip_prefix("@@ -")
                .and_then(|rest| rest.strip_suffix(" @@\n"))
                .ok_or_else(|| format!("bad hunk header {line:?}"))?;
            let (old, new) = inner
                .split_once(" +")
                .ok_or_else(|| format!("bad hunk header {line:?}"))?;
            let (os, ol) = range(old)?;
            let (ns, nl) = range(new)?;
            toks.push(Tok::Hunk(os, ol, ns, nl));
            continue;
        }
        if !in_hunks {
            let tok = if let Some(mode) = line
                .strip_prefix("new file mode ")
                .and_then(|rest| rest.strip_suffix('\n'))
            {
                Tok::NewMode(mode_code(mode)?)
            } else if let Some(mode) = line
                .strip_prefix("deleted file mode ")
                .and_then(|rest| rest.strip_suffix('\n'))
            {
                Tok::DelMode(mode_code(mode)?)
            } else if line == "--- /dev/null\n" {
                Tok::MinusNull
            } else if line.starts_with("--- ") {
                Tok::MinusA(line.to_owned())
            } else if line == "+++ /dev/null\n" {
                Tok::PlusNull
            } else if line.starts_with("+++ ") {
                Tok::PlusB(line.to_owned())
            } else {
                return Err(format!("unknown header line {line:?}"));
            };
            toks.push(tok);
            continue;
        }
        if line == MARKER {
            match toks.last() {
                Some(Tok::Body(_, _, Eol::None)) => {
                    toks.push(Tok::Marker);
                    continue;
                }
                _ => return Err("orphan no-newline marker".into()),
            }
        }
        let sign = line.chars().next().unwrap_or('?');
        if !matches!(sign, ' ' | '-' | '+') {
            return Err(format!("unknown line {line:?}"));
        }
        let body = &line[1..line.len() - 1];
        let tok = if lines.get(i) == Some(&MARKER) {
            Tok::Body(sign, body.to_owned(), Eol::None)
        } else if let Some(content) = body.strip_suffix('\r') {
            Tok::Body(sign, content.to_owned(), Eol::CrLf)
        } else {
            Tok::Body(sign, body.to_owned(), Eol::Lf)
        };
        toks.push(tok);
    }
    Ok(toks)
}

fn render(toks: &[Tok]) -> String {
    let mut out = String::new();
    for tok in toks {
        match tok {
            Tok::DiffGit(line) | Tok::MinusA(line) | Tok::PlusB(line) => out.push_str(line),
            Tok::NewMode(mode) => out.push_str(&format!(
                "new file mode {}\n",
                if *mode == 0 { "100644" } else { "100755" }
            )),
            Tok::DelMode(mode) => out.push_str(&format!(
                "deleted file mode {}\n",
                if *mode == 0 { "100644" } else { "100755" }
            )),
            Tok::MinusNull => out.push_str("--- /dev/null\n"),
            Tok::PlusNull => out.push_str("+++ /dev/null\n"),
            Tok::Hunk(a, b, c, d) => out.push_str(&format!("@@ -{a},{b} +{c},{d} @@\n")),
            Tok::Body(sign, text, eol) => {
                out.push(*sign);
                out.push_str(text);
                out.push_str(match eol {
                    Eol::None => "\n",
                    other => other.as_str(),
                });
            }
            Tok::Marker => out.push_str(MARKER),
        }
    }
    out
}

impl Case {
    fn toks(&mut self, toks: &[Tok]) {
        self.n(toks.len() as u64);
        for tok in toks {
            match tok {
                Tok::DiffGit(_) => self.n(0),
                Tok::NewMode(mode) => {
                    self.n(1);
                    self.n(*mode);
                }
                Tok::DelMode(mode) => {
                    self.n(2);
                    self.n(*mode);
                }
                Tok::MinusA(_) => self.n(3),
                Tok::MinusNull => self.n(4),
                Tok::PlusB(_) => self.n(5),
                Tok::PlusNull => self.n(6),
                Tok::Hunk(a, b, c, d) => {
                    self.n(7);
                    for value in [a, b, c, d] {
                        self.n(*value);
                    }
                }
                Tok::Body(sign, text, eol) => {
                    self.n(8);
                    self.n(match sign {
                        ' ' => 0,
                        '-' => 1,
                        _ => 2,
                    });
                    let id = self.id(text);
                    self.n(id);
                    self.n(eol_code(*eol));
                }
                Tok::Marker => self.n(9),
            }
        }
    }
}

/// The kind-15 case of one partial stage or unstage the app was asked for:
/// `old`/`new` are the two sides the diff was made from (index and worktree
/// to stage, `HEAD` and index to unstage), `patch` what the app applied.
#[allow(clippy::too_many_arguments)]
pub fn case(
    direction: Direction,
    old: Option<&str>,
    new: Option<&str>,
    diff: &TextDiff,
    spec: &PatchSpec<'_>,
    pick: &Pick<'_>,
    patch: &str,
) -> Vec<u64> {
    let mut case = Case {
        ns: vec![15],
        ids: HashMap::new(),
        names: Vec::new(),
    };
    case.n(match direction {
        Direction::Stage => 0,
        Direction::Unstage => 1,
        Direction::Discard => 2,
    });
    case.text(old.unwrap_or_default());
    case.text(new.unwrap_or_default());
    case.diff(diff);
    case.n(u64::from(spec.old_exists));
    case.n(u64::from(spec.new_exists));
    case.n(u64::from(spec.mode == Mode::Executable));
    match pick {
        Pick::File => case.n(0),
        Pick::Hunk(hunk) => {
            case.n(1);
            case.n(*hunk as u64);
        }
        Pick::Lines { hunk, lines } => {
            case.n(2);
            case.n(*hunk as u64);
            case.n(lines.len() as u64);
            for line in *lines {
                case.n(*line as u64);
            }
        }
    }
    let toks = tokenize(patch)
        .unwrap_or_else(|error| panic!("law 15: translator: patch tokens: {error}\n{patch}"));
    assert_eq!(
        render(&toks),
        patch,
        "law 15: translator: tokens do not render back to the patch"
    );
    case.n(2);
    case.toks(&toks);
    case.ns
}

/// A known-bad kind-15 case (the F3 canary): the staged line's text in
/// the patch is not the worktree's. Bend must answer `fail`.
pub fn canary() -> Vec<u64> {
    use diff::{DiffOptions, build_patch, diff_text};
    let diff = diff_text("a\nb\n", "a\nc\n", &DiffOptions::default());
    let spec = PatchSpec {
        path: "f.txt",
        direction: Direction::Stage,
        old_exists: true,
        new_exists: true,
        mode: Mode::Regular,
    };
    let patch = build_patch(&diff, &spec, &Pick::Hunk(0))
        .expect("canary patch")
        .expect("canary patch is not empty")
        .replace("+c\n", "+c~canary\n");
    case(
        Direction::Stage,
        Some("a\nb\n"),
        Some("a\nc\n"),
        &diff,
        &spec,
        &Pick::Hunk(0),
        &patch,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use diff::{DiffOptions, build_patch, diff_text};

    /// The numbers of a one-line stage, by hand from the Case7 layout.
    #[test]
    fn case_numbers_follow_case7() {
        let diff = diff_text("a\n", "b\n", &DiffOptions::default());
        let spec = PatchSpec {
            path: "sp ace.txt",
            direction: Direction::Stage,
            old_exists: true,
            new_exists: true,
            mode: Mode::Regular,
        };
        let patch = build_patch(&diff, &spec, &Pick::Hunk(0)).unwrap().unwrap();
        let ns = case(
            Direction::Stage,
            Some("a\n"),
            Some("b\n"),
            &diff,
            &spec,
            &Pick::Hunk(0),
            &patch,
        );
        let toks = tokenize(&patch).unwrap();
        assert_eq!(render(&toks), patch);
        let head = [
            15, 0, // kind, Stage
            1, 0, 0, // old: one line "a" LF
            1, 1, 0, // new: one line "b" LF
            0, 1, 1, // diff: no note, +1 -1
            1, 1, 1, 1, 1, // one hunk 1,1 +1,1
            2, // two lines
            2, 1, 1, 0, 0, 0, // removed, old 1, no new, "a" LF
            1, 0, 1, 1, 1, 0, // added, no old, new 1, "b" LF
            1, 1, 0, // old/new exist, regular
            1, 0, // Hunk 0
            2, // a patch
        ];
        assert_eq!(&ns[..head.len()], &head);
    }
}
