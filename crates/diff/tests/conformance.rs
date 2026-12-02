//! Function-level conformance (F3): the real diff functions are judged by
//! the Bend reference in `specs/bend/diff/` for the same inputs.
//!
//! Each owner test builds a batch of generated cases, encodes them with the
//! wire format of `specs/bend/diff/WIRE.bend`, runs `RUN.bend` once, and
//! requires `ok` for every case and `fail` for one known-bad canary case.
//! A failing case is shrunk (at most 32 more Bend calls) and printed with
//! the seed (`PROPTEST_RNG_SEED` replays it).
//!
//! Environment: `INVOKE_BEND` (`required` | unset | `off`),
//! `INVOKE_BEND_TIMEOUT` (seconds, default 300), `INVOKE_BEND_CASES`
//! (cases per batch, default 256). See `specs/bend/README.md`.
//!
//! Translator safeguards (not proven, so checked here): every text is split
//! by this file's own splitter (not `crates/diff/src/lines.rs`) and must
//! join back to the same bytes; every patch is tokenized strictly and must
//! render back to the same bytes; `echo_round_trips_every_batch` checks
//! the reader in Bend; the golden vectors pin known verdicts.

mod common;

use std::collections::HashMap;
use std::fmt::Debug;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use common::bend::{self, Verdict};
use common::{POOL, Text, algorithm, any_pair, bits, options, patch_pair, text, text_sized};
use diff::{
    Algorithm, DiffNote, DiffOptions, Direction, Eol, Hunk, LineKind, Mode, PatchError, PatchSpec,
    Pick, TextDiff, Whitespace, build_patch, diff_text,
};
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

const MODE_ECHO: u64 = 0;
const MODE_LAW1: u64 = 1;
const MODE_LAW2: u64 = 2;
const MODE_LAW3: u64 = 3;
const MODE_LAW7: u64 = 7;
const MODE_R30: u64 = 15;
/// `max_work` is sent capped: Bend's numbers are unary, and only whether
/// the line count exceeds it matters to the reference.
const MAX_WORK_CAP: u64 = 1000;
const PATH: &str = "f.txt";

fn run_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../specs/bend/diff/RUN.bend")
}

fn batch_size() -> usize {
    match std::env::var("INVOKE_BEND_CASES") {
        Err(_) => 256,
        Ok(v) => match v.trim().parse::<usize>() {
            Ok(n) if n > 0 => n,
            _ => panic!("INVOKE_BEND_CASES={v:?} is not a positive number"),
        },
    }
}

fn new_runner() -> (TestRunner, u64) {
    let seed = match std::env::var("PROPTEST_RNG_SEED") {
        Ok(s) => s
            .trim()
            .parse::<u64>()
            .unwrap_or_else(|_| panic!("PROPTEST_RNG_SEED={s:?} is not a u64")),
        Err(_) => SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1),
    };
    let mut bytes = [0u8; 32];
    bytes[..8].copy_from_slice(&seed.to_le_bytes());
    let rng = TestRng::from_seed(RngAlgorithm::ChaCha, &bytes);
    (TestRunner::new_with_rng(Config::default(), rng), seed)
}

fn panic_text(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else {
        "panic".to_string()
    }
}

// ---- the test's own line splitter ------------------------------------------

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

fn eol_code(e: Eol) -> u64 {
    match e {
        Eol::Lf => 0,
        Eol::CrLf => 1,
        Eol::None => 2,
    }
}

// ---- one case's numbers ---------------------------------------------------

/// The numbers of one case and its interning table (equal ids <=> equal
/// line bytes, without the line ending).
struct Case {
    law: u8,
    ns: Vec<u64>,
    ids: HashMap<String, u64>,
    names: Vec<String>,
}

impl Case {
    fn new(law: u8) -> Self {
        Case {
            law,
            ns: Vec::new(),
            ids: HashMap::new(),
            names: Vec::new(),
        }
    }

    fn n(&mut self, v: impl TryInto<u64>) {
        let v = v.try_into().unwrap_or_else(|_| unreachable!());
        self.ns.push(v);
    }

    fn id(&mut self, content: &str) -> u64 {
        if let Some(id) = self.ids.get(content) {
            return *id;
        }
        let id = self.names.len() as u64;
        self.ids.insert(content.to_string(), id);
        self.names.push(content.to_string());
        id
    }

    fn line(&mut self, content: &str, eol: Eol) {
        let id = self.id(content);
        self.n(id);
        self.n(eol_code(eol));
    }

    /// Splits, interns and writes a text; the safeguard: the lines must
    /// join back to the same bytes, and an LF line never ends in `\r`.
    fn text(&mut self, text: &str) {
        let lines = split(text);
        let mut joined = String::new();
        for (content, eol) in &lines {
            if *eol == Eol::Lf && content.ends_with('\r') {
                panic!(
                    "law {}: translator: line {content:?} ends in \\r but was split as LF",
                    self.law
                );
            }
            joined.push_str(content);
            joined.push_str(eol.as_str());
        }
        if joined != text {
            panic!(
                "law {}: translator: split lines do not join back to {text:?}",
                self.law
            );
        }
        self.n(lines.len());
        for (content, eol) in &lines {
            self.line(content, *eol);
        }
        // De-intern the numbers just written and compare again.
        let start = self.ns.len() - 2 * lines.len();
        let mut back = String::new();
        for pair in self.ns[start..].chunks(2) {
            back.push_str(&self.names[pair[0] as usize]);
            back.push_str(match pair[1] {
                0 => "\n",
                1 => "\r\n",
                _ => "",
            });
        }
        if back != text {
            panic!(
                "law {}: translator: interned lines do not read back as {text:?}",
                self.law
            );
        }
    }

    fn maybe_no(&mut self, no: Option<u32>) {
        match no {
            None => self.n(0u64),
            Some(v) => {
                self.n(1u64);
                self.n(v);
            }
        }
    }

    fn hunks(&mut self, hunks: &[H]) {
        self.n(hunks.len());
        for h in hunks {
            self.n(h.os);
            self.n(h.ol);
            self.n(h.ns);
            self.n(h.nl);
            self.n(h.lines.len());
            for l in &h.lines {
                self.n(l.kind);
                self.maybe_no(l.old_no);
                self.maybe_no(l.new_no);
                self.line(&l.text, l.eol);
            }
        }
    }

    fn diff(&mut self, d: &D) {
        self.n(d.note);
        self.n(d.added);
        self.n(d.removed);
        self.hunks(&d.hunks);
    }
}

// ---- TextDiff as plain data (so canaries and goldens can corrupt it) --------

#[derive(Clone, Debug)]
struct DL {
    kind: u64, // 0 context, 1 added, 2 removed
    old_no: Option<u32>,
    new_no: Option<u32>,
    text: String,
    eol: Eol,
}

#[derive(Clone, Debug)]
struct H {
    os: u32,
    ol: u32,
    ns: u32,
    nl: u32,
    lines: Vec<DL>,
}

#[derive(Clone, Debug)]
struct D {
    note: u64,
    added: u32,
    removed: u32,
    hunks: Vec<H>,
}

fn hunks_of(diff: &TextDiff, hunks: &[Hunk]) -> Vec<H> {
    hunks
        .iter()
        .map(|h| H {
            os: h.old_start,
            ol: h.old_len,
            ns: h.new_start,
            nl: h.new_len,
            lines: h
                .lines
                .iter()
                .map(|l| DL {
                    kind: match l.kind {
                        LineKind::Context => 0,
                        LineKind::Added => 1,
                        LineKind::Removed => 2,
                    },
                    old_no: l.old_no,
                    new_no: l.new_no,
                    text: diff.line_text(l).to_string(),
                    eol: l.eol,
                })
                .collect(),
        })
        .collect()
}

fn diff_of(diff: &TextDiff) -> D {
    D {
        note: match diff.note {
            None => 0,
            Some(DiffNote::TooExpensive) => 1,
            Some(DiffNote::InputTooLarge) => 2,
        },
        added: diff.stats.added,
        removed: diff.stats.removed,
        hunks: hunks_of(diff, &diff.hunks),
    }
}

// ---- frames ----------------------------------------------------------------

fn frame(mode: u64, cases: &[Vec<u64>]) -> Vec<u8> {
    let mut ns: Vec<u64> = vec![73, 71, 67, 70, 1, mode, cases.len() as u64];
    for c in cases {
        ns.push(c.len() as u64);
        ns.extend_from_slice(c);
    }
    let mut out = Vec::new();
    for n in ns {
        bend::leb128(&mut out, n);
    }
    out
}

fn run_batch(law: u8, mode: u64, cases: &[Vec<u64>]) -> Vec<Verdict> {
    let input = frame(mode, cases);
    match catch_unwind(AssertUnwindSafe(|| {
        bend::run(&run_file(), &input, cases.len())
    })) {
        Ok(v) => v,
        Err(e) => panic!("law {law}: {}", panic_text(e)),
    }
}

/// What a generated case turned into: its numbers and coverage tags.
struct Built {
    ns: Vec<u64>,
    tags: Vec<&'static str>,
}

fn text_tags(tags: &mut Vec<&'static str>, texts: &[&str]) {
    if texts.iter().any(|t| t.contains("\r\n")) {
        tags.push("crlf");
    }
    if texts.iter().any(|t| !t.is_empty() && !t.ends_with('\n')) {
        tags.push("no-final-newline");
    }
}

/// Generates a batch, checks coverage, runs Bend once, checks the canary,
/// and shrinks the first failing case.
fn check_law<S>(
    law: u8,
    mode: u64,
    strategy: S,
    build: impl Fn(&S::Value) -> Built,
    canary: Vec<u64>,
    thresholds: &[(&str, f64)],
) where
    S: Strategy,
    S::Value: Debug,
{
    if bend::bend_available().is_none() {
        return;
    }
    let started = Instant::now();
    let n = batch_size();
    let (mut runner, seed) = new_runner();
    let mut trees = Vec::with_capacity(n);
    let mut cases = Vec::with_capacity(n + 1);
    let mut counts: HashMap<&'static str, usize> = HashMap::new();
    for _ in 0..n {
        let tree = strategy
            .new_tree(&mut runner)
            .unwrap_or_else(|e| panic!("law {law}: generator: {e}"));
        let built = build(&tree.current());
        for t in built.tags {
            *counts.entry(t).or_default() += 1;
        }
        cases.push(built.ns);
        trees.push(tree);
    }
    if n >= 64 {
        for (tag, min) in thresholds {
            let got = counts.get(tag).copied().unwrap_or(0) as f64 / n as f64;
            if got < *min {
                panic!(
                    "law {law}: coverage: only {:.1}% of {n} cases are {tag:?} (need {:.0}%), seed {seed}",
                    got * 100.0,
                    min * 100.0
                );
            }
        }
    }
    cases.push(canary.clone());
    let verdicts = run_batch(law, mode, &cases);
    match &verdicts[n] {
        Verdict::Fail(_) => {}
        other => panic!("law {law}: the canary (a known-bad case) got {other:?}, not fail"),
    }
    if let Some(i) = verdicts[..n].iter().position(|v| *v != Verdict::Ok) {
        let first = verdicts[i].clone();
        let (value, verdict, calls) = shrink(law, mode, &mut trees[i], &build, &canary, first);
        panic!(
            "law {law}: Bend rejects case {i} of {n}: {verdict:?} (seed {seed}, {calls} shrink calls)\nminimal case: {value:#?}"
        );
    }
    eprintln!(
        "law {law}: {n} cases + canary ok in {:.1}s (seed {seed}, coverage {counts:?})",
        started.elapsed().as_secs_f64()
    );
}

fn shrink<T: ValueTree>(
    law: u8,
    mode: u64,
    tree: &mut T,
    build: &impl Fn(&T::Value) -> Built,
    canary: &[u64],
    first: Verdict,
) -> (T::Value, Verdict, usize)
where
    T::Value: Debug,
{
    let mut best = (tree.current(), first);
    let mut calls = 0;
    if !tree.simplify() {
        return (best.0, best.1, calls);
    }
    while calls < 32 {
        let value = tree.current();
        calls += 1;
        let verdict = match catch_unwind(AssertUnwindSafe(|| build(&value))) {
            Err(e) => Verdict::Fail(format!("rust-side: {}", panic_text(e))),
            Ok(built) => {
                let v = run_batch(law, mode, &[built.ns, canary.to_vec()]);
                v[0].clone()
            }
        };
        let more = if verdict != Verdict::Ok {
            best = (value, verdict);
            tree.simplify()
        } else {
            tree.complicate()
        };
        if !more {
            break;
        }
    }
    (best.0, best.1, calls)
}

// ---- law 1 -------------------------------------------------------------------

type Case13 = ((String, String), Algorithm, u32, bool, bool);

fn law13_cases() -> impl Strategy<Value = Case13> {
    (
        any_pair(),
        algorithm(),
        0..6u32,
        any::<bool>(),
        prop::bool::weighted(0.1),
    )
}

fn opts13(v: &Case13) -> DiffOptions {
    let (_, algo, context, indent, tight) = v;
    let mut opts = options(*algo, *context, *indent);
    if *tight {
        opts.max_work = 3;
    }
    opts
}

/// Bases that differ from `a` in one line: the content of the first context
/// line, the ending of the first removed line and of the last line, and the
/// content of a line outside every hunk.
fn mutations(a: &str, diff: &TextDiff) -> Vec<String> {
    let lines: Vec<&str> = a.split_inclusive('\n').collect();
    let mut targets: Vec<(usize, bool)> = Vec::new(); // (line, change content)
    let all = diff.hunks.iter().flat_map(|h| &h.lines);
    if let Some(no) = all
        .clone()
        .find(|l| l.kind == LineKind::Context)
        .and_then(|l| l.old_no)
    {
        targets.push((no as usize - 1, true));
    }
    if let Some(no) = all
        .clone()
        .find(|l| l.kind == LineKind::Removed)
        .and_then(|l| l.old_no)
    {
        targets.push((no as usize - 1, false));
    }
    if !lines.is_empty() {
        targets.push((lines.len() - 1, false));
    }
    let touched: Vec<u32> = all.filter_map(|l| l.old_no).collect();
    if let Some(i) = (0..lines.len()).find(|i| !touched.contains(&(*i as u32 + 1))) {
        targets.push((i, true));
    }
    let mut out: Vec<String> = Vec::new();
    for (i, content) in targets {
        let mut ls: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
        let line = &ls[i];
        ls[i] = if content {
            format!("~{line}")
        } else if let Some(c) = line.strip_suffix("\r\n") {
            format!("{c}\n")
        } else if let Some(c) = line.strip_suffix('\n') {
            format!("{c}\r\n")
        } else {
            format!("{line}\n")
        };
        let m = ls.concat();
        if !out.contains(&m) {
            out.push(m);
        }
    }
    out
}

fn build1(v: &Case13) -> Built {
    let ((a, b), ..) = v;
    let diff = diff_text(a.as_str(), b.as_str(), &opts13(v));
    assert!(
        diff.is_exact(),
        "law 1: the generator made a non-exact diff"
    );
    if diff.apply(a) != Ok(b.clone()) {
        panic!(
            "law 1: Rust TextDiff::apply(diff(a, b), a) != b\na = {a:?}\nb = {b:?}\n{:?}",
            diff.apply(a)
        );
    }
    let mut c = Case::new(1);
    c.text(a);
    c.text(b);
    c.diff(&diff_of(&diff));
    let muts = mutations(a, &diff);
    c.n(muts.len());
    let mut tags = Vec::new();
    for m in &muts {
        c.text(m);
        match diff.apply(m) {
            Ok(out) => {
                c.n(1u64);
                c.text(&out);
            }
            Err(_) => {
                c.n(0u64);
                if !tags.contains(&"mutation-refused") {
                    tags.push("mutation-refused");
                }
            }
        }
    }
    text_tags(&mut tags, &[a, b]);
    if diff.hunks.len() > 1 {
        tags.push("multi-hunk");
    }
    if diff.note == Some(DiffNote::TooExpensive) {
        tags.push("too-expensive");
    }
    Built { ns: c.ns, tags }
}

fn canary1() -> Vec<u64> {
    let (a, b) = ("a\nb\nc\n", "a\nB\nc\n");
    let diff = diff_text(a, b, &DiffOptions::default());
    let mut c = Case::new(1);
    c.text(a);
    c.text("a\nB\nX\n"); // not what the diff gives
    c.diff(&diff_of(&diff));
    c.n(0u64);
    c.ns
}

/// Law 1: apply(diff(a, b), a) == b, by Bend's proven `apply`; Rust's own
/// `TextDiff::apply` agrees, also on bases the diff does not fit (R29).
#[test]
fn law_1_apply_diff_gives_new_text_per_bend() {
    check_law(
        1,
        MODE_LAW1,
        law13_cases(),
        build1,
        canary1(),
        &[
            ("crlf", 0.10),
            ("no-final-newline", 0.10),
            ("multi-hunk", 0.12),
            ("mutation-refused", 0.50),
        ],
    );
}

// ---- law 2 -------------------------------------------------------------------

type Case2 = (Text, Algorithm, Whitespace, bool, bool, u32);

fn law2_cases() -> impl Strategy<Value = Case2> {
    (
        text(),
        algorithm(),
        prop_oneof![
            Just(Whitespace::Exact),
            Just(Whitespace::IgnoreChange),
            Just(Whitespace::IgnoreAll),
        ],
        any::<bool>(),
        prop::bool::weighted(0.3),
        0..6u32,
    )
}

fn build2(v: &Case2) -> Built {
    build2_text(v, &v.0.render())
}

fn build2_text(v: &Case2, a: &str) -> Built {
    let (_, algo, ws, blank, tight, context) = v;
    let opts = DiffOptions {
        algorithm: *algo,
        whitespace: *ws,
        ignore_blank_lines: *blank,
        context: *context,
        max_work: if *tight {
            3
        } else {
            DiffOptions::default().max_work
        },
        ..DiffOptions::default()
    };
    let diff = diff_text(a, a, &opts);
    let lines = split(a).len() as u64;
    assert!(2 * lines < MAX_WORK_CAP, "law 2: text too long for the cap");
    let mut c = Case::new(2);
    c.text(a);
    c.n(*context);
    c.n(opts.max_work.min(MAX_WORK_CAP));
    c.diff(&diff_of(&diff));
    let mut tags = Vec::new();
    text_tags(&mut tags, &[a]);
    if *tight && 2 * lines > 3 {
        tags.push("over-budget");
    }
    if *ws != Whitespace::Exact || *blank {
        tags.push("non-exact");
    }
    Built { ns: c.ns, tags }
}

fn canary2() -> Vec<u64> {
    let diff = diff_text("x\n", "y\n", &DiffOptions::default());
    let mut c = Case::new(2);
    c.text("x\n");
    c.n(3u64);
    c.n(MAX_WORK_CAP);
    c.diff(&diff_of(&diff));
    c.ns
}

/// Law 2: the Rust diff of (a, a) equals Bend's reference `ref_diff(a, a)`,
/// which is proven empty with no note, for every option and for a budget
/// smaller than the text (R27).
#[test]
fn law_2_diff_of_same_text_is_empty_per_bend() {
    check_law(
        2,
        MODE_LAW2,
        law2_cases(),
        build2,
        canary2(),
        &[
            ("crlf", 0.10),
            ("no-final-newline", 0.10),
            ("over-budget", 0.10),
            ("non-exact", 0.30),
        ],
    );
}

// ---- law 3 -------------------------------------------------------------------

fn build3(v: &Case13) -> Built {
    let ((a, b), _, context, ..) = v;
    let diff = diff_text(a.as_str(), b.as_str(), &opts13(v));
    assert!(
        diff.is_exact(),
        "law 3: the generator made a non-exact diff"
    );
    let wider = diff.hunks_with_context(context + 2);
    let mut c = Case::new(3);
    c.text(a);
    c.text(b);
    c.diff(&diff_of(&diff));
    c.hunks(&hunks_of(&diff, &wider));
    let mut tags = Vec::new();
    text_tags(&mut tags, &[a, b]);
    if diff.hunks.len() > 1 {
        tags.push("multi-hunk");
    }
    if diff.hunks.iter().any(|h| h.old_len == 0 || h.new_len == 0) {
        tags.push("empty-side");
    }
    if diff.note == Some(DiffNote::TooExpensive) {
        tags.push("too-expensive");
    }
    Built { ns: c.ns, tags }
}

fn canary3() -> Vec<u64> {
    let (a, b) = ("a\nb\nc\n", "a\nB\nc\n");
    let diff = diff_text(a, b, &DiffOptions::default());
    let mut d = diff_of(&diff);
    d.hunks[0].lines[0].old_no = d.hunks[0].lines[0].old_no.map(|n| n + 1);
    let mut c = Case::new(3);
    c.text(a);
    c.text(b);
    c.diff(&d);
    c.hunks(&d.hunks);
    c.ns
}

/// Law 3: every hunk number maps to a real line with the same bytes, by
/// Bend's `check_hunks` (proven sound); also for wider context.
#[test]
fn law_3_hunk_numbers_map_to_real_lines_per_bend() {
    check_law(
        3,
        MODE_LAW3,
        law13_cases(),
        build3,
        canary3(),
        &[
            ("crlf", 0.10),
            ("no-final-newline", 0.10),
            ("multi-hunk", 0.12),
            ("empty-side", 0.05),
            ("too-expensive", 0.02),
        ],
    );
}

// ---- patches: law 7 and R30 ------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    DiffGit,
    NewMode(u64),
    DelMode(u64),
    MinusA,
    MinusNull,
    PlusB,
    PlusNull,
    Hunk(u64, u64, u64, u64),
    Body(char, String, Eol),
    Marker,
}

const MARKER: &str = "\\ No newline at end of file\n";

fn mode_code(text: &str) -> Result<u64, String> {
    match text {
        "100644" => Ok(0),
        "100755" => Ok(1),
        _ => Err(format!("unknown mode {text:?}")),
    }
}

fn number(text: &str) -> Result<u64, String> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("bad number {text:?}"));
    }
    text.parse().map_err(|_| format!("bad number {text:?}"))
}

fn range(text: &str) -> Result<(u64, u64), String> {
    let (s, l) = text
        .split_once(',')
        .ok_or_else(|| format!("range without length {text:?}"))?;
    Ok((number(s)?, number(l)?))
}

/// Strict tokenizer for the patches `build_patch` writes for `f.txt`. It
/// counts nothing; an unknown line is an error, never skipped.
fn tokenize(patch: &str) -> Result<Vec<Tok>, String> {
    let lines: Vec<&str> = patch.split_inclusive('\n').collect();
    if lines.iter().any(|l| !l.ends_with('\n')) {
        return Err("patch does not end with a newline".into());
    }
    let mut toks = Vec::new();
    let mut in_hunks = false;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        if i == 1 {
            if line != format!("diff --git a/{PATH} b/{PATH}\n") {
                return Err(format!("bad first line {line:?}"));
            }
            toks.push(Tok::DiffGit);
            continue;
        }
        if line.starts_with("@@ ") {
            in_hunks = true;
            let inner = line
                .strip_prefix("@@ -")
                .and_then(|r| r.strip_suffix(" @@\n"))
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
            let tok = if let Some(m) = line
                .strip_prefix("new file mode ")
                .and_then(|r| r.strip_suffix('\n'))
            {
                Tok::NewMode(mode_code(m)?)
            } else if let Some(m) = line
                .strip_prefix("deleted file mode ")
                .and_then(|r| r.strip_suffix('\n'))
            {
                Tok::DelMode(mode_code(m)?)
            } else if line == format!("--- a/{PATH}\n") {
                Tok::MinusA
            } else if line == "--- /dev/null\n" {
                Tok::MinusNull
            } else if line == format!("+++ b/{PATH}\n") {
                Tok::PlusB
            } else if line == "+++ /dev/null\n" {
                Tok::PlusNull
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
        // Only the final `\n` goes when the marker follows; `\r` before it
        // is content.
        let body = &line[1..line.len() - 1];
        let tok = if lines.get(i) == Some(&MARKER) {
            Tok::Body(sign, body.to_string(), Eol::None)
        } else if let Some(c) = body.strip_suffix('\r') {
            Tok::Body(sign, c.to_string(), Eol::CrLf)
        } else {
            Tok::Body(sign, body.to_string(), Eol::Lf)
        };
        toks.push(tok);
    }
    Ok(toks)
}

fn render(toks: &[Tok]) -> String {
    let mut out = String::new();
    for t in toks {
        match t {
            Tok::DiffGit => out.push_str(&format!("diff --git a/{PATH} b/{PATH}\n")),
            Tok::NewMode(m) => out.push_str(&format!(
                "new file mode {}\n",
                if *m == 0 { "100644" } else { "100755" }
            )),
            Tok::DelMode(m) => out.push_str(&format!(
                "deleted file mode {}\n",
                if *m == 0 { "100644" } else { "100755" }
            )),
            Tok::MinusA => out.push_str(&format!("--- a/{PATH}\n")),
            Tok::MinusNull => out.push_str("--- /dev/null\n"),
            Tok::PlusB => out.push_str(&format!("+++ b/{PATH}\n")),
            Tok::PlusNull => out.push_str("+++ /dev/null\n"),
            Tok::Hunk(a, b, c, d) => out.push_str(&format!("@@ -{a},{b} +{c},{d} @@\n")),
            Tok::Body(s, text, eol) => {
                out.push(*s);
                out.push_str(text);
                out.push_str(match eol {
                    Eol::None => "\n",
                    e => e.as_str(),
                });
            }
            Tok::Marker => out.push_str(MARKER),
        }
    }
    out
}

impl Case {
    fn toks(&mut self, toks: &[Tok]) {
        self.n(toks.len());
        for t in toks {
            match t {
                Tok::DiffGit => self.n(0u64),
                Tok::NewMode(m) => {
                    self.n(1u64);
                    self.n(*m);
                }
                Tok::DelMode(m) => {
                    self.n(2u64);
                    self.n(*m);
                }
                Tok::MinusA => self.n(3u64),
                Tok::MinusNull => self.n(4u64),
                Tok::PlusB => self.n(5u64),
                Tok::PlusNull => self.n(6u64),
                Tok::Hunk(a, b, c, d) => {
                    self.n(7u64);
                    for v in [a, b, c, d] {
                        self.n(*v);
                    }
                }
                Tok::Body(s, text, eol) => {
                    self.n(8u64);
                    self.n(match s {
                        ' ' => 0u64,
                        '-' => 1,
                        _ => 2,
                    });
                    let id = self.id(text);
                    self.n(id);
                    self.n(eol_code(*eol));
                }
                Tok::Marker => self.n(9u64),
            }
        }
    }
}

/// (texts, direction choice, pick kind, hunk, line bits, executable)
type Case7 = ((String, String), u8, u8, usize, Vec<bool>, bool);

/// An old text whose last line has no newline and a new text with lines
/// after it, so selections around that line are often unexpressible.
fn eof_pair() -> impl Strategy<Value = (String, String)> {
    (
        text_sized(8, 0.0),
        prop::collection::vec(0..POOL.len(), 1..4),
        any::<bool>(),
        0..POOL.len(),
    )
        .prop_map(|(mut old, extra, keep_last, last)| {
            if old.lines.is_empty() {
                old.lines.push((1, false));
            }
            let mut new = old.clone();
            if !keep_last {
                let n = new.lines.len();
                new.lines[n - 1] = (last, false);
            }
            new.lines.extend(extra.into_iter().map(|p| (p, false)));
            new.final_newline = true;
            (old.render(), new.render())
        })
}

fn law7_cases() -> impl Strategy<Value = Case7> {
    (
        prop_oneof![3 => patch_pair(), 2 => eof_pair()],
        0..2u8,
        0..10u8,
        0..8usize,
        bits(),
        prop::bool::weighted(0.2),
    )
}

fn direction(law: u8, choice: u8) -> Direction {
    match (law, choice) {
        (7, _) => Direction::Discard,
        (_, 0) => Direction::Stage,
        _ => Direction::Unstage,
    }
}

fn dir_code(d: Direction) -> u64 {
    match d {
        Direction::Stage => 0,
        Direction::Unstage => 1,
        Direction::Discard => 2,
    }
}

/// Builds a law 7 (Discard) or R30 (Stage/Unstage) case. With `corrupt`,
/// the first added body line of the patch gets other content (canary).
fn build_patch_case(law: u8, v: &Case7, corrupt: bool) -> Built {
    let ((old, new), dchoice, kind, at, on, exec) = v;
    let dir = direction(law, *dchoice);
    let diff = diff_text(old.as_str(), new.as_str(), &DiffOptions::default());
    let spec = PatchSpec {
        path: PATH,
        direction: dir,
        old_exists: !old.is_empty(),
        new_exists: !new.is_empty(),
        mode: if *exec {
            Mode::Executable
        } else {
            Mode::Regular
        },
    };
    let lines_sel: Vec<usize>;
    let (pick, pick_ns): (Pick<'_>, Vec<u64>) = if diff.hunks.is_empty() || *kind == 0 {
        (Pick::File, vec![0])
    } else {
        let h = at % diff.hunks.len();
        if *kind < 3 {
            (Pick::Hunk(h), vec![1, h as u64])
        } else {
            lines_sel = (0..diff.hunks[h].lines.len())
                .filter(|&i| on[i % on.len()])
                .collect();
            let mut ns = vec![2, h as u64, lines_sel.len() as u64];
            ns.extend(lines_sel.iter().map(|&i| i as u64));
            (
                Pick::Lines {
                    hunk: h,
                    lines: &lines_sel,
                },
                ns,
            )
        }
    };
    let result = build_patch(&diff, &spec, &pick);
    let mut c = Case::new(law);
    c.n(dir_code(dir));
    c.text(old);
    c.text(new);
    c.diff(&diff_of(&diff));
    c.n(spec.old_exists as u64);
    c.n(spec.new_exists as u64);
    c.n(*exec as u64);
    for v in pick_ns {
        c.n(v);
    }
    let mut tags = Vec::new();
    text_tags(&mut tags, &[old, new]);
    match result {
        Err(PatchError::UnexpressibleSelection) => {
            tags.push("unexpressible");
            c.n(0u64);
        }
        Ok(None) => {
            tags.push("no-patch");
            c.n(1u64);
        }
        Ok(Some(patch)) => {
            tags.push("patch");
            // From the input, not the patch: a hunk holds a line without
            // a final newline, so the patch needs a marker.
            if diff
                .hunks
                .iter()
                .any(|h| h.lines.iter().any(|l| l.eol == Eol::None))
            {
                tags.push("marker");
            }
            let mut toks = tokenize(&patch)
                .unwrap_or_else(|e| panic!("law {law}: translator: patch tokens: {e}\n{patch}"));
            if render(&toks) != patch {
                panic!("law {law}: translator: tokens do not render back to the patch\n{patch}");
            }
            if corrupt {
                let body = toks
                    .iter_mut()
                    .find(|t| matches!(t, Tok::Body('+', ..)))
                    .expect("canary patch has an added line");
                if let Tok::Body(_, text, _) = body {
                    text.push_str("~canary");
                }
            }
            c.n(2u64);
            c.toks(&toks);
        }
        Err(e) => panic!("law {law}: build_patch failed unexpectedly: {e:?}\n{v:?}"),
    }
    Built { ns: c.ns, tags }
}

fn patch_canary(law: u8) -> Vec<u64> {
    let v: Case7 = (
        ("a\nb\n".into(), "a\nc\n".into()),
        0,
        0,
        0usize,
        vec![false; 64],
        false,
    );
    build_patch_case(law, &v, true).ns
}

/// Law 7, diff side: a Discard patch built by Rust matches Bend's reference
/// for every selection: it is refused exactly when no valid text keeps the
/// unselected lines, missing exactly when nothing is selected, and
/// otherwise its header, counts and starts are right and applying it to
/// the worktree text gives Bend's expected text.
#[test]
fn law_7_discard_patch_matches_the_bend_reference() {
    check_law(
        7,
        MODE_LAW7,
        law7_cases(),
        |v| build_patch_case(7, v, false),
        patch_canary(7),
        &[
            ("unexpressible", 0.03),
            ("patch", 0.50),
            ("marker", 0.15),
            ("crlf", 0.10),
            ("no-final-newline", 0.30),
        ],
    );
}

/// R30 (Law 15, owned by F4): Stage and Unstage patches match Bend's
/// reference the same way, with widening only where no valid text could
/// hold the selection, and Stage refusing only without a same-text twin.
#[test]
fn law_15_stage_and_unstage_patches_match_the_bend_reference() {
    check_law(
        15,
        MODE_R30,
        law7_cases(),
        |v| build_patch_case(15, v, false),
        patch_canary(15),
        &[
            ("patch", 0.50),
            ("marker", 0.15),
            ("crlf", 0.10),
            ("no-final-newline", 0.30),
        ],
    );
}

// ---- translator checks ----------------------------------------------------

/// Bend reads a batch of every case kind and writes it back byte for byte.
#[test]
fn echo_round_trips_every_batch() {
    if bend::bend_available().is_none() {
        return;
    }
    let (mut runner, seed) = new_runner();
    let mut cases: Vec<Vec<u64>> = Vec::new();
    let tag = |kind: u64, mut ns: Vec<u64>| {
        ns.insert(0, kind);
        ns
    };
    for _ in 0..8 {
        let v13 = law13_cases().new_tree(&mut runner).unwrap().current();
        cases.push(tag(1, build1(&v13).ns));
        cases.push(tag(3, build3(&v13).ns));
        let v2 = law2_cases().new_tree(&mut runner).unwrap().current();
        cases.push(tag(2, build2(&v2).ns));
        let v7 = law7_cases().new_tree(&mut runner).unwrap().current();
        cases.push(tag(7, build_patch_case(7, &v7, false).ns));
        cases.push(tag(7, build_patch_case(15, &v7, false).ns));
    }
    let input = frame(MODE_ECHO, &cases);
    let started = Instant::now();
    let back = bend::run_echo(&run_file(), &input);
    assert!(
        back == input,
        "echo: Bend wrote back {} bytes that differ from the {} sent (seed {seed})",
        back.len(),
        input.len()
    );
    eprintln!(
        "echo: {} cases, {} bytes in {:.1}s",
        cases.len(),
        input.len(),
        started.elapsed().as_secs_f64()
    );
}

#[test]
fn the_splitter_and_tokenizer_keep_every_byte() {
    for t in [
        "", "a", "a\n", "a\r\n", "a\r", "a\r\r\n", "\r\n\n", "a\rb\nc",
    ] {
        let mut c = Case::new(0);
        c.text(t);
    }
    let patch = "diff --git a/f.txt b/f.txt\n--- a/f.txt\n+++ b/f.txt\n@@ -1,1 +1,1 @@\n-foo\r\n\\ No newline at end of file\n+foo\r\n";
    let toks = tokenize(patch).unwrap();
    assert_eq!(
        toks[4],
        Tok::Body('-', "foo\r".into(), Eol::None),
        "the \\r before a marker is content"
    );
    assert_eq!(toks[6], Tok::Body('+', "foo".into(), Eol::CrLf));
    assert_eq!(render(&toks), patch);
    for bad in [
        "diff --git a/f.txt b/f.txt\n--- a/f.txt\n+++ b/f.txt\n@@ -1,1 +1,1 @@\n\\ No newline at end of file\n",
        "diff --git a/f.txt b/f.txt\n--- a/f.txt\n+++ b/f.txt\n@@ -1 +1 @@\n-a\n+b\n",
        "diff --git a/f.txt b/f.txt\nindex 0..1\n",
        "diff --git a/f.txt b/f.txt\n--- a/f.txt\n+++ b/f.txt\n@@ -1,1 +1,1 @@\n-a\n+b",
    ] {
        assert!(tokenize(bad).is_err(), "{bad:?}");
    }
}

/// Fixed cases with known verdicts: CRLF, no final newline, empty files,
/// hunks of length 0, an always-unexpressible Discard, Stage widening and
/// refusal, and known-bad cases with their failure codes.
#[test]
fn golden_vectors_have_known_verdicts() {
    if bend::bend_available().is_none() {
        return;
    }
    let pairs = [
        ("a\r\nb\r\n", "a\r\nB\r\n"),
        ("a\nb", "a\nc"),
        ("", "x\n"),
        ("x\n", ""),
        ("a\nb\n", "a\nX\nb\n"),
        ("a\nb\nc\n", "a\nc\n"),
        ("a\nb", "a\nb\n"),
    ];
    let mut cases1 = Vec::new();
    let mut cases3 = Vec::new();
    for (a, b) in pairs {
        for context in [0, 3] {
            let v: Case13 = (
                (a.into(), b.into()),
                Algorithm::Histogram,
                context,
                true,
                false,
            );
            cases1.push(build1(&v).ns);
            cases3.push(build3(&v).ns);
        }
    }
    let ok1 = cases1.len();
    cases1.push(canary1());
    cases3.push(canary3());
    let mut want = vec![Verdict::Ok; ok1];
    want.push(Verdict::Fail("apply-result".into()));
    assert_eq!(
        run_batch(1, MODE_LAW1, &cases1),
        want,
        "law 1 golden vectors"
    );
    want[ok1] = Verdict::Fail("c7".into());
    assert_eq!(
        run_batch(3, MODE_LAW3, &cases3),
        want,
        "law 3 golden vectors"
    );

    let mut cases2 = Vec::new();
    for a in ["", "a\r\nb\r\n", "a\nb", "\0\n\n  x\n", "a\r\n\n\rb"] {
        for tight in [false, true] {
            let t = Text {
                lines: Vec::new(),
                final_newline: true,
            };
            let v: Case2 = (t, Algorithm::Myers, Whitespace::Exact, false, tight, 3);
            cases2.push(build2_text(&v, a).ns);
        }
    }
    let ok2 = cases2.len();
    cases2.push(canary2());
    let mut want2 = vec![Verdict::Ok; ok2];
    want2.push(Verdict::Fail("not-the-empty-diff".into()));
    assert_eq!(
        run_batch(2, MODE_LAW2, &cases2),
        want2,
        "law 2 golden vectors"
    );

    let lines_of = |old: &str, new: &str, kind: LineKind, text: &str| -> Vec<bool> {
        let diff = diff_text(old, new, &DiffOptions::default());
        let mut on = vec![false; 64];
        for (i, l) in diff.hunks[0].lines.iter().enumerate() {
            if l.kind == kind && diff.line_text(l) == text {
                on[i] = true;
            }
        }
        on
    };
    let case = |old: &str, new: &str, d: u8, on: Vec<bool>| -> Case7 {
        ((old.into(), new.into()), d, 9, 0usize, on, false)
    };
    // Discard of `-b` (no newline in the index) with `+c`, `+b` kept.
    let unexp = case(
        "a\nb",
        "a\nc\nb\n",
        0,
        lines_of("a\nb", "a\nc\nb\n", LineKind::Removed, "b"),
    );
    let built = build_patch_case(7, &unexp, false);
    assert!(
        built.tags.contains(&"unexpressible"),
        "golden: Rust refuses"
    );
    let file = (
        ("a\nb".to_string(), "a\nb\nc\n".to_string()),
        0,
        0,
        0usize,
        vec![false; 64],
        false,
    );
    let cases7 = vec![
        built.ns,
        build_patch_case(7, &file, false).ns,
        patch_canary(7),
    ];
    assert_eq!(
        run_batch(7, MODE_LAW7, &cases7),
        vec![
            Verdict::Ok,
            Verdict::Ok,
            Verdict::Fail("patch-result".into())
        ],
        "law 7 golden vectors"
    );
    // Stage `+c` after `b` (no newline): widened with its twin. Stage `+d`
    // with no twin: refused. Unstage `-b`: widened over `+c`.
    let widen = case(
        "a\nb",
        "a\nb\nc\n",
        0,
        lines_of("a\nb", "a\nb\nc\n", LineKind::Added, "c"),
    );
    let refuse = case(
        "a\nb",
        "a\nc\nd\n",
        0,
        lines_of("a\nb", "a\nc\nd\n", LineKind::Added, "d"),
    );
    let unstage = case(
        "a\nb",
        "a\nb\nc\n",
        1,
        lines_of("a\nb", "a\nb\nc\n", LineKind::Removed, "b"),
    );
    let refused = build_patch_case(15, &refuse, false);
    assert!(
        refused.tags.contains(&"unexpressible"),
        "golden: Rust refuses"
    );
    let cases15 = vec![
        build_patch_case(15, &widen, false).ns,
        refused.ns,
        build_patch_case(15, &unstage, false).ns,
        patch_canary(15),
    ];
    assert_eq!(
        run_batch(15, MODE_R30, &cases15),
        vec![
            Verdict::Ok,
            Verdict::Ok,
            Verdict::Ok,
            Verdict::Fail("patch-result".into())
        ],
        "R30 golden vectors"
    );
}
