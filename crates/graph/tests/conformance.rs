//! Function-level conformance for PRD Law 14 (F3): the real
//! `graph::Layout` is checked against the Bend checker in
//! `specs/bend/graph/` (`REF.bend` `check_layout`, proved sound against the
//! Law 14 statement in `LAWS.bend`).
//!
//! Each batch lays out random DAGs with page size 7, serialises every commit,
//! every row of `layout.rows()` (column, colour, flags, width, `edges_in`,
//! `edges_out`, `passing`) and `lane_targets()` with ids interned to small
//! numbers, and sends the batch to `RUN.bend` in one process (wire format:
//! `WIRE.bend`). Safeguards: two canary cases that must fail, every frame
//! read back in Rust before it is sent, coverage
//! thresholds, `pre` verdicts fail the test, golden vectors with known
//! verdicts, and an echo round trip (at most 40 cases). See `common/bend.rs` for `INVOKE_BEND`,
//! `INVOKE_BEND_TIMEOUT`; `INVOKE_BEND_CASES` sets the batch size (default
//! 256) and `PROPTEST_RNG_SEED` fixes the seed.

mod common;

use std::collections::HashMap;
use std::path::PathBuf;

use common::bend::{self, Verdict};
use common::{dag, layout_pages};
use graph::{Commit, Layout};
use proptest::strategy::{Strategy, ValueTree};
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

const PAGE: usize = 7;
const MODE_ECHO: u64 = 0;
const MODE_LAW14: u64 = 14;
const DEFAULT_CASES: usize = 256;
/// Most Bend calls spent shrinking a failing case.
const SHRINK_CALLS: usize = 32;

fn run_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../specs/bend/graph/RUN.bend")
}

// ---------------------------------------------------------------- wire model

#[derive(Clone, Debug, PartialEq, Eq)]
struct WEdge {
    col: u64,
    color: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct WCommit {
    id: u64,
    parents: Vec<u64>,
    truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct WRow {
    col: u64,
    color: u64,
    merge: bool,
    truncated: bool,
    width: u64,
    ins: Vec<WEdge>,
    outs: Vec<WEdge>,
    passing: Vec<WEdge>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct WCase {
    commits: Vec<WCommit>,
    rows: Vec<WRow>,
    lanes: Vec<Option<u64>>,
}

/// Interns commit ids to 0, 1, 2, ... in order of first appearance.
#[derive(Default)]
struct Interner(HashMap<u32, u64>);

impl Interner {
    fn id(&mut self, id: u32) -> u64 {
        let next = self.0.len() as u64;
        *self.0.entry(id).or_insert(next)
    }
}

fn edge(e: &graph::Edge) -> WEdge {
    WEdge {
        col: u64::from(e.column),
        color: u64::from(e.color),
    }
}

/// The case as Rust laid it out: all commits, ALL rows, the open lanes.
fn wire_case(commits: &[Commit<u32>], layout: &Layout<u32>) -> WCase {
    let mut ids = Interner::default();
    let wcommits = commits
        .iter()
        .map(|c| WCommit {
            id: ids.id(c.id),
            parents: c.parents.iter().map(|&p| ids.id(p)).collect(),
            truncated: c.truncated,
        })
        .collect();
    let rows = layout
        .rows()
        .iter()
        .enumerate()
        .map(|(i, row)| WRow {
            col: u64::from(row.column),
            color: u64::from(row.color),
            merge: row.merge,
            truncated: row.truncated,
            width: u64::from(row.width),
            ins: layout.edges_in(row).iter().map(edge).collect(),
            outs: layout.edges_out(row).iter().map(edge).collect(),
            passing: layout
                .passing(i)
                .expect("passing of an existing row")
                .iter()
                .map(|&(col, color)| WEdge {
                    col: u64::from(col),
                    color: u64::from(color),
                })
                .collect(),
        })
        .collect();
    let lanes = layout
        .lane_targets()
        .iter()
        .map(|t| t.map(|id| ids.id(id)))
        .collect();
    WCase {
        commits: wcommits,
        rows,
        lanes,
    }
}

fn rust_case(commits: &[Commit<u32>]) -> WCase {
    wire_case(commits, &layout_pages(commits, PAGE))
}

/// `rust_case`, with a panic inside `Layout` (laying out, or reading rows,
/// edges and `passing` back) turned into an error for that case only.
fn try_case(commits: &[Commit<u32>]) -> Result<WCase, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| rust_case(commits))).map_err(|e| {
        e.downcast_ref::<String>()
            .cloned()
            .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_else(|| "non-string panic".to_string())
    })
}

fn put_bool(out: &mut Vec<u8>, b: bool) {
    bend::leb128(out, u64::from(b));
}

fn put_len(out: &mut Vec<u8>, n: usize) {
    bend::leb128(out, n as u64);
}

fn put_edges(out: &mut Vec<u8>, es: &[WEdge]) {
    put_len(out, es.len());
    for e in es {
        bend::leb128(out, e.col);
        bend::leb128(out, e.color);
    }
}

fn put_case(out: &mut Vec<u8>, k: &WCase) {
    put_len(out, k.commits.len());
    for c in &k.commits {
        bend::leb128(out, c.id);
        put_len(out, c.parents.len());
        for &p in &c.parents {
            bend::leb128(out, p);
        }
        put_bool(out, c.truncated);
    }
    put_len(out, k.rows.len());
    for r in &k.rows {
        bend::leb128(out, r.col);
        bend::leb128(out, r.color);
        put_bool(out, r.merge);
        put_bool(out, r.truncated);
        bend::leb128(out, r.width);
        put_edges(out, &r.ins);
        put_edges(out, &r.outs);
        put_edges(out, &r.passing);
    }
    put_len(out, k.lanes.len());
    for lane in &k.lanes {
        match lane {
            None => bend::leb128(out, 0),
            Some(t) => {
                bend::leb128(out, 1);
                bend::leb128(out, *t);
            }
        }
    }
}

/// `specs/bend/graph/WIRE.bend` frame.
fn frame(mode: u64, cases: &[WCase]) -> Vec<u8> {
    let mut out = b"IGCF".to_vec();
    bend::leb128(&mut out, 1);
    bend::leb128(&mut out, mode);
    put_len(&mut out, cases.len());
    for k in cases {
        put_case(&mut out, k);
    }
    out
}

// ---------------------------------------------------------------- batches

fn batch_size() -> usize {
    match std::env::var("INVOKE_BEND_CASES") {
        Err(_) => DEFAULT_CASES,
        Ok(v) => match v.trim().parse::<usize>() {
            Ok(n) if n > 0 => n,
            _ => panic!("law 14: INVOKE_BEND_CASES={v:?} is not a positive number"),
        },
    }
}

fn seed() -> u64 {
    match std::env::var("PROPTEST_RNG_SEED") {
        Ok(v) => v
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("PROPTEST_RNG_SEED={v:?} is not a number")),
        Err(_) => std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0),
    }
}

fn runner(seed: u64) -> TestRunner {
    let mut bytes = [0u8; 32];
    bytes[..8].copy_from_slice(&seed.to_le_bytes());
    TestRunner::new_with_rng(
        Config::default(),
        TestRng::from_seed(RngAlgorithm::ChaCha, &bytes),
    )
}

type Tree = Box<dyn ValueTree<Value = Vec<Commit<u32>>>>;

/// `n` random DAGs, with their value trees for shrinking.
fn batch(seed: u64, n: usize) -> Vec<Tree> {
    let mut runner = runner(seed);
    let strategy = dag().boxed();
    (0..n)
        .map(|_| strategy.new_tree(&mut runner).expect("dag() never rejects"))
        .collect()
}

fn effective(c: &WCommit) -> usize {
    if c.truncated { 0 } else { c.parents.len() }
}

/// Coverage thresholds for a batch (design safeguard 7): at least 10% of
/// the rows are merges, at least 5% of the cases have a truncated commit,
/// and some case leaves a lane open for a parent outside the pages.
fn check_coverage(cases: &[WCase]) {
    let rows: usize = cases.iter().map(|k| k.commits.len()).sum();
    let merges: usize = cases
        .iter()
        .flat_map(|k| &k.commits)
        .filter(|c| effective(c) > 1)
        .count();
    let truncated = cases
        .iter()
        .filter(|k| k.commits.iter().any(|c| c.truncated))
        .count();
    let outside = cases
        .iter()
        .filter(|k| k.lanes.iter().any(Option::is_some))
        .count();
    assert!(
        merges * 10 >= rows,
        "law 14: coverage: {merges} merge rows of {rows} (< 10%)"
    );
    assert!(
        truncated * 20 >= cases.len(),
        "law 14: coverage: {truncated} of {} cases have a truncated commit (< 5%)",
        cases.len()
    );
    assert!(
        outside > 0,
        "law 14: coverage: no case has a parent outside the pages"
    );
    let row_colors: std::collections::BTreeSet<u64> = cases
        .iter()
        .flat_map(|k| &k.rows)
        .map(|r| r.color)
        .collect();
    let in_colors: std::collections::BTreeSet<u64> = cases
        .iter()
        .flat_map(|k| &k.rows)
        .flat_map(|r| &r.ins)
        .map(|e| e.color)
        .collect();
    let out_colors: std::collections::BTreeSet<u64> = cases
        .iter()
        .flat_map(|k| &k.rows)
        .flat_map(|r| &r.outs)
        .map(|e| e.color)
        .collect();
    let pass_colors: std::collections::BTreeSet<u64> = cases
        .iter()
        .flat_map(|k| &k.rows)
        .flat_map(|r| &r.passing)
        .map(|e| e.color)
        .collect();
    assert!(
        row_colors.len() >= 2
            && in_colors.len() >= 2
            && out_colors.len() >= 2
            && pass_colors.len() >= 2,
        "law 14: coverage: need >= 2 distinct colours in rows ({}), ins ({}), outs ({}), passing ({})",
        row_colors.len(),
        in_colors.len(),
        out_colors.len(),
        pass_colors.len()
    );
}

/// A known-bad copy of a case (design safeguard 6): one arriving edge moved
/// one column to the right. Taken from the first case with an arriving edge,
/// or a fixed DAG if none has one.
fn canary(cases: &[WCase]) -> WCase {
    let mut bad = cases
        .iter()
        .find(|k| k.rows.iter().any(|r| !r.ins.is_empty()))
        .cloned()
        .unwrap_or_else(|| rust_case(&merge_dag()));
    let row = bad
        .rows
        .iter_mut()
        .find(|r| !r.ins.is_empty())
        .expect("canary source has an arriving edge");
    row.ins[0].col += 1;
    bad
}

/// A second known-bad copy: one passing lane gets another colour, so a
/// translator that loses colours (every lane looks alike) is caught.
fn colour_canary(cases: &[WCase]) -> WCase {
    let mut bad = cases
        .iter()
        .find(|k| k.rows.iter().any(|r| !r.passing.is_empty()))
        .cloned()
        .unwrap_or_else(|| rust_case(&merge_dag()));
    let row = bad
        .rows
        .iter_mut()
        .find(|r| !r.passing.is_empty())
        .expect("colour canary source has a passing lane");
    row.passing[0].color += 1;
    bad
}

// ---------------------------------------------------------------- decode check

/// Reads a frame back in Rust, independently of `frame`/`put_case`
/// (translator safeguard: the bytes say exactly what the case says).
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn nat(&mut self) -> u64 {
        let mut n = 0u64;
        let mut shift = 0;
        loop {
            let b = *self.bytes.get(self.at).unwrap_or_else(|| {
                panic!("law 14: frame ends inside a number at byte {}", self.at)
            });
            self.at += 1;
            n |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return n;
            }
            shift += 7;
        }
    }

    fn flag(&mut self) -> bool {
        match self.nat() {
            0 => false,
            1 => true,
            other => panic!("law 14: flag {other} at byte {}", self.at),
        }
    }

    fn edges(&mut self) -> Vec<WEdge> {
        (0..self.nat())
            .map(|_| WEdge {
                col: self.nat(),
                color: self.nat(),
            })
            .collect()
    }

    fn case(&mut self) -> WCase {
        let commits = (0..self.nat())
            .map(|_| WCommit {
                id: self.nat(),
                parents: (0..self.nat()).map(|_| self.nat()).collect(),
                truncated: self.flag(),
            })
            .collect();
        let rows = (0..self.nat())
            .map(|_| WRow {
                col: self.nat(),
                color: self.nat(),
                merge: self.flag(),
                truncated: self.flag(),
                width: self.nat(),
                ins: self.edges(),
                outs: self.edges(),
                passing: self.edges(),
            })
            .collect();
        let lanes = (0..self.nat())
            .map(|_| self.flag().then(|| self.nat()))
            .collect();
        WCase {
            commits,
            rows,
            lanes,
        }
    }
}

/// Encode, read back, and require the same cases.
fn checked_frame(mode: u64, cases: &[WCase]) -> Vec<u8> {
    let bytes = frame(mode, cases);
    let mut r = Reader {
        bytes: &bytes,
        at: 0,
    };
    let magic: Vec<u64> = (0..4).map(|_| r.nat()).collect();
    assert_eq!(magic, [73, 71, 67, 70], "law 14: frame magic");
    assert_eq!((r.nat(), r.nat()), (1, mode), "law 14: frame version/mode");
    let n = r.nat() as usize;
    assert_eq!(n, cases.len(), "law 14: frame case count");
    for (i, k) in cases.iter().enumerate() {
        let back = r.case();
        assert!(
            &back == k,
            "law 14: case {i} does not survive encoding (translator bug)"
        );
    }
    assert_eq!(r.at, bytes.len(), "law 14: bytes left after the last case");
    bytes
}

fn verdicts(mode_cases: &[WCase]) -> Vec<Verdict> {
    bend::run(
        &run_file(),
        &checked_frame(MODE_LAW14, mode_cases),
        mode_cases.len(),
    )
}

/// Shrink a Bend-rejected case: one Bend call per candidate, at most
/// `SHRINK_CALLS`. Only candidates that still fail in Bend count, so a Bend
/// failure cannot shrink into an unrelated Rust panic.
fn shrink(
    mut tree: impl ValueTree<Value = Vec<Commit<u32>>>,
    mut verdict: Verdict,
) -> (Vec<Commit<u32>>, Verdict, usize) {
    let mut calls = 0;
    let mut smallest = tree.current();
    if !tree.simplify() {
        return (smallest, verdict, calls);
    }
    while calls < SHRINK_CALLS {
        let candidate = tree.current();
        let same_failure = match try_case(&candidate) {
            Ok(case) => {
                calls += 1;
                match verdicts(&[case]).remove(0) {
                    v @ Verdict::Fail(_) => Some(v),
                    _ => None,
                }
            }
            Err(_) => None,
        };
        let next = match same_failure {
            Some(v) => {
                smallest = candidate;
                verdict = v;
                tree.simplify()
            }
            None => tree.complicate(),
        };
        if !next {
            break;
        }
    }
    (smallest, verdict, calls)
}

/// Shrink a case whose `Layout` panicked in Rust, keeping only candidates
/// that still panic.
fn shrink_panic(
    mut tree: impl ValueTree<Value = Vec<Commit<u32>>>,
    mut err: String,
) -> (Vec<Commit<u32>>, String) {
    let mut smallest = tree.current();
    if !tree.simplify() {
        return (smallest, err);
    }
    for _ in 0..SHRINK_CALLS {
        let candidate = tree.current();
        let next = match try_case(&candidate) {
            Err(e) => {
                smallest = candidate;
                err = e;
                tree.simplify()
            }
            Ok(_) => tree.complicate(),
        };
        if !next {
            break;
        }
    }
    (smallest, err)
}

// ---------------------------------------------------------------- tests

/// Law 14 owner: every commit is placed exactly once and every parent edge
/// runs down to its parent's row, for random DAGs laid out by the real
/// `Layout` (checked by the proven Bend checker).
#[test]
fn law_14_every_commit_placed_once_edges_point_down_per_bend() {
    if bend::bend_available().is_none() {
        return;
    }
    let seed = seed();
    let n = batch_size();
    let mut trees = batch(seed, n);
    let dags: Vec<Vec<Commit<u32>>> = trees.iter().map(ValueTree::current).collect();
    // A case whose layout panics in Rust is reported after Bend has judged
    // the others, so one crash does not hide what Bend says.
    let mut sent = Vec::new();
    let mut cases = Vec::new();
    let mut panicked = Vec::new();
    for (i, d) in dags.iter().enumerate() {
        match try_case(d) {
            Ok(case) => {
                sent.push(i);
                cases.push(case);
            }
            Err(e) => panicked.push((i, e)),
        }
    }
    check_coverage(&cases);
    let colour = colour_canary(&cases);
    cases.push(canary(&cases));
    cases.push(colour);
    let start = std::time::Instant::now();
    let got = verdicts(&cases);
    println!(
        "law 14: {} cases + 2 canaries, {} rows, one Bend call: {:?}",
        sent.len(),
        cases.iter().map(|k| k.rows.len()).sum::<usize>(),
        start.elapsed()
    );
    let n_sent = sent.len();
    match &got[n_sent] {
        Verdict::Fail(_) => {}
        other => {
            panic!("law 14: canary (edge moved to another column) got {other:?}, expected fail")
        }
    }
    match &got[n_sent + 1] {
        Verdict::Fail(_) => {}
        other => panic!("law 14: canary (passing lane recoloured) got {other:?}, expected fail"),
    }
    for (&i, verdict) in sent.iter().zip(got) {
        match verdict {
            Verdict::Ok => {}
            Verdict::Pre(code) => panic!(
                "law 14: case {i} breaks the caller contract (pre {code}): generator bug, \
                 seed {seed}\n{:?}",
                dags[i]
            ),
            Verdict::Fail(_) => {
                let tree = trees.swap_remove(i);
                let (small, verdict, calls) = shrink(tree, verdict);
                panic!(
                    "law 14: Bend rejects the layout (verdict {verdict:?}; see REF.bend \
                     check_rows codes); seed {seed} (PROPTEST_RNG_SEED), case {i}, \
                     shrunk with {calls} Bend calls to {} commits:\n{small:?}",
                    small.len()
                );
            }
        }
    }
    if let Some((i, e)) = panicked.into_iter().next() {
        let tree = trees.swap_remove(i);
        let (small, err) = shrink_panic(tree, e);
        panic!(
            "law 14: Layout panicked on case {i} ({err}); seed {seed} (PROPTEST_RNG_SEED), \
             shrunk to {} commits:\n{small:?}",
            small.len()
        );
    }
}

/// Translator safeguard 4: Bend decodes a batch and encodes it again; the
/// bytes must be the ones sent. Capped at 40 cases (matches diff's echo) so
/// holding both decoded and re-encoded byte lists stays well within VPS RAM.
#[test]
fn echo_round_trips_every_batch() {
    if bend::bend_available().is_none() {
        return;
    }
    let seed = seed();
    let cases: Vec<WCase> = batch(seed, batch_size().min(40))
        .iter()
        .map(|t| rust_case(&t.current()))
        .collect();
    let sent = checked_frame(MODE_ECHO, &cases);
    let back = bend::run_echo(&run_file(), &sent);
    assert!(
        back == sent,
        "echo: Bend re-encoded {} bytes, sent {} (seed {seed}); first difference at byte {:?}",
        back.len(),
        sent.len(),
        back.iter().zip(&sent).position(|(a, b)| a != b)
    );
}

fn commit(id: u32, parents: &[u32]) -> Commit<u32> {
    Commit {
        id,
        parents: parents.to_vec(),
        truncated: false,
    }
}

/// A merge whose second parent comes later on its own lane.
fn merge_dag() -> Vec<Commit<u32>> {
    vec![
        commit(0, &[1, 2]),
        commit(1, &[3]),
        commit(2, &[3]),
        commit(3, &[]),
    ]
}

/// Design safeguard 5: fixed cases with known verdicts.
#[test]
fn golden_vectors_get_known_verdicts() {
    if bend::bend_available().is_none() {
        return;
    }
    let truncated = vec![
        commit(0, &[1]),
        Commit {
            id: 1,
            parents: vec![2],
            truncated: true,
        },
    ];
    // Parents 9 and 10 are outside the pages; their lanes stay open across
    // a page edge (page size 7).
    let outside: Vec<Commit<u32>> = (0..9).map(|i| commit(i, &[i + 1, 10])).collect();
    let root = vec![commit(0, &[])];
    let octopus = vec![
        commit(0, &[1, 2, 3, 4]),
        commit(1, &[]),
        commit(2, &[]),
        commit(3, &[]),
    ];
    let good = [merge_dag(), truncated, outside, root, octopus.clone()];
    let mut cases: Vec<WCase> = good.iter().map(|d| rust_case(d)).collect();
    let mut expected = vec![Verdict::Ok; good.len()];

    // Known-bad layouts with the check_rows code they must get.
    let mut extra_row = rust_case(&merge_dag());
    let last = extra_row.rows.last().cloned().unwrap();
    extra_row.rows.push(last);
    cases.push(extra_row);
    expected.push(Verdict::Fail("1".into()));

    let mut missing_row = rust_case(&merge_dag());
    missing_row.rows.pop();
    cases.push(missing_row);
    expected.push(Verdict::Fail("2".into()));

    let mut lost_merge = rust_case(&merge_dag());
    lost_merge.rows[0].merge = false;
    cases.push(lost_merge);
    expected.push(Verdict::Fail("4".into()));

    let mut wrong_in = rust_case(&merge_dag());
    wrong_in.rows[3].ins.pop();
    cases.push(wrong_in);
    expected.push(Verdict::Fail("5".into()));

    let mut zombie = rust_case(&merge_dag());
    zombie.lanes = vec![Some(0)];
    cases.push(zombie);
    expected.push(Verdict::Fail("9".into()));

    cases.push(rust_case(&[commit(0, &[]), commit(1, &[0])]));
    expected.push(Verdict::Pre("4".into()));

    assert_eq!(
        verdicts(&cases),
        expected,
        "golden vectors: merge, truncated, outside parent, root, octopus, then bad layouts"
    );
    // The octopus golden case really fans out from one dot.
    assert_eq!(rust_case(&octopus).rows[0].outs.len(), 4);
    // `wire_case` keeps `Layout`'s own lane colours unchanged (a colour-zeroing
    // translator bug cannot slip past even if Bend sees a self-consistent layout).
    let merge = merge_dag();
    let raw = layout_pages(&merge, PAGE);
    let wired = wire_case(&merge, &raw);
    for (i, (raw_row, w_row)) in raw.rows().iter().zip(&wired.rows).enumerate() {
        assert_eq!(w_row.color, u64::from(raw_row.color), "row {i} colour");
        let raw_ins: Vec<u64> = raw
            .edges_in(raw_row)
            .iter()
            .map(|e| u64::from(e.color))
            .collect();
        let w_ins: Vec<u64> = w_row.ins.iter().map(|e| e.color).collect();
        assert_eq!(w_ins, raw_ins, "row {i} edges_in colours");
        let raw_outs: Vec<u64> = raw
            .edges_out(raw_row)
            .iter()
            .map(|e| u64::from(e.color))
            .collect();
        let w_outs: Vec<u64> = w_row.outs.iter().map(|e| e.color).collect();
        assert_eq!(w_outs, raw_outs, "row {i} edges_out colours");
        let raw_pass: Vec<u64> = raw
            .passing(i)
            .expect("passing of an existing row")
            .iter()
            .map(|&(_, color)| u64::from(color))
            .collect();
        let w_pass: Vec<u64> = w_row.passing.iter().map(|e| e.color).collect();
        assert_eq!(w_pass, raw_pass, "row {i} passing colours");
    }
    assert_ne!(
        wired.rows[1].color, wired.rows[2].color,
        "merge_dag branches must carry distinct colours"
    );
}
