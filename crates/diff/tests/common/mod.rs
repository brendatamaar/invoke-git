//! Generators shared by the diff property tests (`laws.rs`, `patch.rs`) and
//! the Bend conformance tests (`conformance.rs`).
#![allow(dead_code)]

pub mod bend;

use diff::{Algorithm, DiffOptions};
use proptest::prelude::*;

/// Lines drawn from a small pool so repeats are common, with CRLF, blanks,
/// unicode, lines that look like patch headers, a NUL byte, a bare `\r`
/// inside a line and a `\r` at the end of a line (which, before `\n`, reads
/// as CRLF, and as content when it ends the file).
pub const POOL: [&str; 18] = [
    "",
    "a",
    "b",
    "}",
    "{",
    "  x",
    "\tx",
    "fn main() {",
    "é日本",
    "same",
    "same",
    "𝄞 clef",
    "-x",
    "--- y",
    "+z",
    "\0",
    "a\rb",
    "z\r",
];

#[derive(Debug, Clone)]
pub struct Text {
    pub lines: Vec<(usize, bool)>, // pool index, CRLF
    pub final_newline: bool,
}

impl Text {
    pub fn render(&self) -> String {
        let mut out = String::new();
        for (i, (pool, crlf)) in self.lines.iter().enumerate() {
            out.push_str(POOL[*pool]);
            if i + 1 != self.lines.len() || self.final_newline {
                out.push_str(if *crlf { "\r\n" } else { "\n" });
            }
        }
        out
    }
}

/// A text of up to `max_lines` lines that ends with a newline with
/// probability `final_newline`.
pub fn text_sized(max_lines: usize, final_newline: f64) -> impl Strategy<Value = Text> {
    (
        prop::collection::vec((0..POOL.len(), prop::bool::weighted(0.3)), 0..max_lines),
        prop::bool::weighted(final_newline),
    )
        .prop_map(|(lines, final_newline)| Text {
            lines,
            final_newline,
        })
}

pub fn text() -> impl Strategy<Value = Text> {
    text_sized(40, 0.5)
}

/// A text and an edited copy of it, so most lines are shared.
pub fn edited_pair() -> impl Strategy<Value = (String, String)> {
    (
        text(),
        prop::collection::vec((any::<prop::sample::Index>(), 0..3u8, 0..POOL.len()), 0..8),
        any::<bool>(),
    )
        .prop_map(|(a, edits, flip_final)| {
            let mut b = a.clone();
            for (at, kind, pool) in edits {
                let len = b.lines.len();
                match kind {
                    0 => b
                        .lines
                        .insert(if len == 0 { 0 } else { at.index(len + 1) }, (pool, false)),
                    1 if len > 0 => {
                        b.lines.remove(at.index(len));
                    }
                    _ if len > 0 => b.lines[at.index(len)] = (pool, pool % 2 == 0),
                    _ => {}
                }
            }
            b.final_newline ^= flip_final;
            (a.render(), b.render())
        })
}

pub fn any_pair() -> impl Strategy<Value = (String, String)> {
    prop_oneof![
        edited_pair(),
        (text(), text()).prop_map(|(a, b)| (a.render(), b.render())),
    ]
}

/// A short text and an edited copy, so hunks are small and numerous (the
/// staging patch tests).
pub fn patch_pair() -> impl Strategy<Value = (String, String)> {
    (
        text_sized(16, 0.6),
        prop::collection::vec((any::<prop::sample::Index>(), 0..3u8, 0..POOL.len()), 0..6),
        prop::bool::weighted(0.3),
        prop::bool::weighted(0.1),
    )
        .prop_map(|(a, edits, flip_final, unrelated)| {
            let mut b = a.clone();
            for (at, kind, pool) in edits {
                let len = b.lines.len();
                match kind {
                    0 => b
                        .lines
                        .insert(if len == 0 { 0 } else { at.index(len + 1) }, (pool, false)),
                    1 if len > 0 => {
                        b.lines.remove(at.index(len));
                    }
                    _ if len > 0 => b.lines[at.index(len)] = (pool, false),
                    _ => {}
                }
            }
            if flip_final {
                b.final_newline = !b.final_newline;
            }
            if unrelated {
                b.lines.reverse();
            }
            (a.render(), b.render())
        })
}

pub fn options(algorithm: Algorithm, context: u32, indent_heuristic: bool) -> DiffOptions {
    DiffOptions {
        algorithm,
        context,
        indent_heuristic,
        ..DiffOptions::default()
    }
}

pub fn algorithm() -> impl Strategy<Value = Algorithm> {
    prop_oneof![Just(Algorithm::Histogram), Just(Algorithm::Myers)]
}

/// A selection as per-line booleans, drawn long enough for any diff here.
pub fn bits() -> impl Strategy<Value = Vec<bool>> {
    prop::collection::vec(prop::bool::weighted(0.5), 64)
}
