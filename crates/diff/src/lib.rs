//! Pure diff engine: no IO, clock, threads or randomness.
//!
//! `diff_text(old, new, &options)` interns lines to ids, runs histogram (or
//! Myers), slides changes to block edges, and groups them into hunks with
//! context. See `docs/spec/diff-engine.md`.

mod apply;
mod histogram;
mod hunks;
mod lines;
pub mod markers;
mod model;
mod myers;
mod patch;
mod slide;
mod word;

use std::sync::Arc;

pub use apply::ApplyError;
pub use model::{
    Algorithm, Change, DiffError, DiffLine, DiffNote, DiffOptions, Eol, Hunk, InlineSpans,
    LineKind, Stats, TextDiff, TextRange, Whitespace,
};
pub use patch::{Direction, Mode, PatchError, PatchSpec, Pick, build_patch};
pub use word::word_diff;

use hunks::{Buffers, build_hunks, changes_from_flags};
use lines::{intern, line_count, line_starts};
use myers::{Ctx, TooExpensive};

/// Diffs two texts. Accepts `&str`, `String` or `Arc<str>`; an `Arc` is
/// shared, not copied.
///
/// Inputs over `u32::MAX` bytes return a [`TextDiff`] marked with
/// [`DiffNote::InputTooLarge`] whose [`TextDiff::is_empty`] is `false` and
/// which [`TextDiff::apply`] and [`build_patch`] refuse explicitly. Callers
/// that want a `Result` directly can use [`try_diff_text`].
pub fn diff_text(
    old: impl Into<Arc<str>>,
    new: impl Into<Arc<str>>,
    options: &DiffOptions,
) -> TextDiff {
    diff_text_with_limit(old, new, options, u32::MAX as usize)
}

/// Diffs two texts, returning [`Err(DiffError::InputTooLarge)`] if either
/// buffer exceeds `u32::MAX` bytes.
pub fn try_diff_text(
    old: impl Into<Arc<str>>,
    new: impl Into<Arc<str>>,
    options: &DiffOptions,
) -> Result<TextDiff, DiffError> {
    try_diff_text_with_limit(old, new, options, u32::MAX as usize)
}

fn diff_text_with_limit(
    old: impl Into<Arc<str>>,
    new: impl Into<Arc<str>>,
    options: &DiffOptions,
    max_bytes: usize,
) -> TextDiff {
    let old: Arc<str> = old.into();
    let new: Arc<str> = new.into();
    match try_diff_text_with_limit(Arc::clone(&old), Arc::clone(&new), options, max_bytes) {
        Ok(diff) => diff,
        Err(DiffError::InputTooLarge) => finish(
            old,
            new,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            options,
            Some(DiffNote::InputTooLarge),
        ),
    }
}

fn try_diff_text_with_limit(
    old: impl Into<Arc<str>>,
    new: impl Into<Arc<str>>,
    options: &DiffOptions,
    max_bytes: usize,
) -> Result<TextDiff, DiffError> {
    let old: Arc<str> = old.into();
    let new: Arc<str> = new.into();
    if old.len() > max_bytes || new.len() > max_bytes {
        return Err(DiffError::InputTooLarge);
    }
    if *old == *new {
        return Ok(finish(
            old,
            new,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            options,
            None,
        ));
    }
    let old_starts = line_starts(&old);
    let new_starts = line_starts(&new);
    let (n, m) = (line_count(&old_starts), line_count(&new_starts));

    let (a, b) = intern(&old, &old_starts, &new, &new_starts, options.whitespace);
    if a == b {
        return Ok(finish(
            old,
            new,
            old_starts,
            new_starts,
            Vec::new(),
            options,
            None,
        ));
    }
    let mut ca = vec![false; n];
    let mut cb = vec![false; m];
    let mut cx = Ctx::new(options.max_work);
    let result = run(options.algorithm, &a, &b, &mut ca, &mut cb, &mut cx);
    let (changes, note) = match result {
        Ok(()) => {
            if options.indent_heuristic {
                slide::slide(&a, &slide::indents(&old, &old_starts), &mut ca);
                slide::slide(&b, &slide::indents(&new, &new_starts), &mut cb);
            }
            (changes_from_flags(&ca, &cb), None)
        }
        Err(TooExpensive) => {
            let whole = Change {
                a0: 0,
                a1: n,
                b0: 0,
                b1: m,
            };
            let changes = if n + m == 0 { Vec::new() } else { vec![whole] };
            (changes, Some(DiffNote::TooExpensive))
        }
    };
    Ok(finish(
        old, new, old_starts, new_starts, changes, options, note,
    ))
}

/// Flags changed lines. Lines whose id occurs only on one side can never be
/// matched, so they are flagged up front and left out of the real diff; this
/// keeps the anchor search from rescanning the whole file once per change.
fn run(
    algorithm: Algorithm,
    a: &[u32],
    b: &[u32],
    ca: &mut [bool],
    cb: &mut [bool],
    cx: &mut Ctx,
) -> Result<(), TooExpensive> {
    if a == b {
        return Ok(());
    }
    let ids = a.iter().chain(b).max().map_or(0, |max| *max as usize + 1);
    let mut in_a = vec![false; ids];
    let mut in_b = vec![false; ids];
    for &id in a {
        in_a[id as usize] = true;
    }
    for &id in b {
        in_b[id as usize] = true;
    }
    // Indexes of the lines that survive, and their ids.
    let keep_a: Vec<usize> = (0..a.len()).filter(|&i| in_b[a[i] as usize]).collect();
    let keep_b: Vec<usize> = (0..b.len()).filter(|&j| in_a[b[j] as usize]).collect();
    let small_a: Vec<u32> = keep_a.iter().map(|&i| a[i]).collect();
    let small_b: Vec<u32> = keep_b.iter().map(|&j| b[j]).collect();
    let mut small_ca = vec![false; small_a.len()];
    let mut small_cb = vec![false; small_b.len()];
    cx.spend((a.len() + b.len()) as u64)?;
    match algorithm {
        Algorithm::Histogram => {
            histogram::histogram(&small_a, &small_b, &mut small_ca, &mut small_cb, cx)?
        }
        Algorithm::Myers => myers::myers(&small_a, &small_b, &mut small_ca, &mut small_cb, cx)?,
    }
    ca.fill(true);
    cb.fill(true);
    for (&i, &changed) in keep_a.iter().zip(&small_ca) {
        ca[i] = changed;
    }
    for (&j, &changed) in keep_b.iter().zip(&small_cb) {
        cb[j] = changed;
    }
    Ok(())
}

fn finish(
    old: Arc<str>,
    new: Arc<str>,
    old_starts: Vec<u32>,
    new_starts: Vec<u32>,
    changes: Vec<Change>,
    options: &DiffOptions,
    note: Option<DiffNote>,
) -> TextDiff {
    let mut diff = TextDiff {
        old,
        new,
        hunks: Vec::new(),
        stats: Stats::default(),
        note,
        changes,
        old_starts,
        new_starts,
        whitespace: options.whitespace,
        ignore_blank_lines: options.ignore_blank_lines,
    };
    let (hunks, stats) = diff.hunks_for(options.context as usize);
    diff.hunks = hunks;
    diff.stats = stats;
    diff
}

impl TextDiff {
    /// The hunks with `context` lines around each change, without recomputing
    /// the diff (the viewer's "expand" asks for this).
    pub fn hunks_with_context(&self, context: u32) -> Vec<Hunk> {
        self.hunks_for(context as usize).0
    }

    fn hunks_for(&self, context: usize) -> (Vec<Hunk>, Stats) {
        let buffers = Buffers {
            old: &self.old,
            old_starts: &self.old_starts,
            new: &self.new,
            new_starts: &self.new_starts,
        };
        build_hunks(&self.changes, &buffers, context, self.ignore_blank_lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn p19_input_too_large_is_not_silently_empty() {
        assert_eq!(
            try_diff_text_with_limit("a\n", "b\n", &DiffOptions::default(), 1).unwrap_err(),
            DiffError::InputTooLarge
        );
        assert_eq!(
            try_diff_text_with_limit("aa", "aa", &DiffOptions::default(), 1).unwrap_err(),
            DiffError::InputTooLarge
        );
        let diff = diff_text_with_limit("a\n", "b\n", &DiffOptions::default(), 1);
        assert_eq!(diff.note, Some(DiffNote::InputTooLarge));
        assert!(
            !diff.is_empty(),
            "InputTooLarge must not masquerade as an empty diff"
        );
        assert_eq!(
            diff.apply("a\n"),
            Err(ApplyError::InputTooLarge),
            "apply must reject InputTooLarge instead of returning Ok(old)"
        );
        let spec = PatchSpec {
            path: "f.txt",
            direction: Direction::Stage,
            old_exists: true,
            new_exists: true,
            mode: Mode::Regular,
        };
        assert_eq!(
            build_patch(&diff, &spec, &Pick::File),
            Err(PatchError::InputTooLarge),
            "build_patch must reject InputTooLarge instead of returning Ok(None)"
        );
    }
}
