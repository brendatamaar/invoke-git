//! Runs a Bend reference (`specs/bend/<area>/RUN.bend`) as a separate
//! process: here for the sequence-level decision checks (F4,
//! `specs/bend/decisions/RUN.bend`).
//!
//! Copied from `crates/diff/tests/common/bend.rs` (F3); the copies in
//! `crates/diff/tests/common/` and `crates/graph/tests/common/` stay
//! identical to each other, this one only differs in this header.
//!
//! Protocol: the test writes one binary frame to the process's stdin (see the
//! area's `WIRE.bend`); `RUN.bend` answers one line per case (`<i> ok`,
//! `<i> fail <code>`, `<i> pre <code>`) or, in echo mode, one line
//! `echo <hex>`. Anything else (a missing or extra line, a skipped index,
//! a non-zero exit, an error on stderr, a timeout) fails the test.
#![allow(dead_code)]

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// One Bend process at a time per test binary: each Bend runtime uses every
/// core, and concurrent runs (`cargo test` runs tests in parallel)
/// slow each other down far past the timeout.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Bend's answer for one case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Ok,
    /// The law does not hold; the code says which check failed.
    Fail(String),
    /// The case breaks the caller contract (a generator bug, never skipped).
    Pre(String),
}

const SKIP: &str = "SKIPPED: bend not found (set INVOKE_BEND=required to fail)";
const DEFAULT_TIMEOUT_SECS: u64 = 300;

/// The `bend` binary to use, or `None` (after printing why) when the
/// conformance check should be skipped. `INVOKE_BEND`:
/// - `required`: `bend` must exist, else panic;
/// - unset: use `bend` if found, else skip;
/// - `off`: always skip;
/// - anything else: panic, so a typo never turns into a silent skip.
pub fn bend_available() -> Option<PathBuf> {
    let mode = std::env::var("INVOKE_BEND").ok();
    match mode.as_deref() {
        None | Some("required") => {}
        Some("off") => {
            println!("{SKIP}");
            return None;
        }
        Some(other) => panic!(
            "bend: INVOKE_BEND={other:?} is not valid; use `required`, `off`, or leave it unset"
        ),
    }
    match find_bend() {
        Some(path) => Some(path),
        None if mode.as_deref() == Some("required") => panic!(
            "bend: INVOKE_BEND=required but `bend` was not found on PATH or in ~/.bend/bin; \
             install Bend as specs/bend/README.md describes"
        ),
        None => {
            println!("{SKIP}");
            None
        }
    }
}

fn find_bend() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) {
        &["bend.exe", "bend.cmd", "bend"]
    } else {
        &["bend"]
    };
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    let bin = PathBuf::from(home).join(".bend").join("bin");
    names
        .iter()
        .map(|name| bin.join(name))
        .find(|candidate| candidate.is_file())
}

fn timeout() -> Duration {
    match std::env::var("INVOKE_BEND_TIMEOUT") {
        Err(_) => Duration::from_secs(DEFAULT_TIMEOUT_SECS),
        Ok(value) => match value.trim().parse::<u64>() {
            Ok(secs) if secs > 0 => Duration::from_secs(secs),
            _ => panic!("bend: INVOKE_BEND_TIMEOUT={value:?} is not a positive number of seconds"),
        },
    }
}

/// Run `bend <bend_file>` with `input` on stdin and return its stdout.
/// Panics on a timeout (after killing the process), a non-zero exit, or an
/// error on stderr.
fn spawn_bend(bend_file: &Path, input: &[u8]) -> String {
    let bend = find_bend().unwrap_or_else(|| panic!("bend: `bend` not found"));
    let _turn = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut child = Command::new(&bend)
        .arg(bend_file)
        .env("BEND_NO_TELEMETRY", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("bend: cannot start {}: {e}", bend.display()));
    let mut stdin = child.stdin.take().expect("stdin is piped");
    let input = input.to_vec();
    let writer = std::thread::spawn(move || {
        // A process that exits early closes its stdin; the exit status and
        // output checks below report that, not the broken pipe.
        let _ = stdin.write_all(&input);
    });
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let mut stderr = child.stderr.take().expect("stderr is piped");
    let out_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });
    let err_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr.read_to_end(&mut buf);
        buf
    });
    let limit = timeout();
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                panic!(
                    "bend: {} did not finish within {}s (INVOKE_BEND_TIMEOUT); killed",
                    bend_file.display(),
                    limit.as_secs()
                );
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => panic!("bend: waiting for {} failed: {e}", bend_file.display()),
        }
    };
    let _ = writer.join();
    let out = String::from_utf8_lossy(&out_reader.join().unwrap_or_default()).into_owned();
    let err = String::from_utf8_lossy(&err_reader.join().unwrap_or_default()).into_owned();
    if !status.success() {
        panic!(
            "bend: {} exited with {status}\nstdout:\n{out}\nstderr:\n{err}",
            bend_file.display()
        );
    }
    let lower = err.to_lowercase();
    if lower.contains("error") || lower.contains("panic") {
        panic!(
            "bend: {} reported an error on stderr:\n{err}",
            bend_file.display()
        );
    }
    out
}

/// Run a batch of `expected_cases` cases and return one verdict per case,
/// in order. Panics unless stdout is exactly `expected_cases` lines
/// `0 ..`, `1 ..`, ... in that order.
pub fn run(bend_file: &Path, input: &[u8], expected_cases: usize) -> Vec<Verdict> {
    let out = spawn_bend(bend_file, input);
    let lines: Vec<&str> = out.lines().collect();
    if lines.len() != expected_cases {
        panic!(
            "bend: expected {expected_cases} verdict lines, got {}:\n{out}",
            lines.len()
        );
    }
    lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let mut words = line.split(' ');
            let index = words.next().unwrap_or_default();
            if index != i.to_string() {
                panic!("bend: verdict line {i} has index {index:?}: {line:?}");
            }
            let verdict = match (words.next(), words.next()) {
                (Some("ok"), None) => Verdict::Ok,
                (Some("fail"), Some(code)) => Verdict::Fail(code.to_string()),
                (Some("pre"), Some(code)) => Verdict::Pre(code.to_string()),
                _ => panic!("bend: malformed verdict line {i}: {line:?}"),
            };
            if words.next().is_some() {
                panic!("bend: malformed verdict line {i}: {line:?}");
            }
            verdict
        })
        .collect()
}

/// Run an echo frame: Bend decodes it and encodes it again. Returns the
/// bytes Bend wrote back (the single stdout line `echo <hex>`).
pub fn run_echo(bend_file: &Path, input: &[u8]) -> Vec<u8> {
    let out = spawn_bend(bend_file, input);
    let lines: Vec<&str> = out.lines().collect();
    let [line] = lines.as_slice() else {
        panic!("bend: expected one echo line, got {}:\n{out}", lines.len());
    };
    let hex = line
        .strip_prefix("echo ")
        .unwrap_or_else(|| panic!("bend: malformed echo line: {line:?}"));
    if hex.len() % 2 != 0 {
        panic!("bend: odd-length echo hex: {line:?}");
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&hex[i..i + 2], 16)
                .unwrap_or_else(|_| panic!("bend: bad echo hex at {i}: {line:?}"))
        })
        .collect()
}

/// Unsigned LEB128: low 7-bit group first, high bit set on all but the last
/// byte; 0 is the single byte 0.
pub fn leb128(out: &mut Vec<u8>, mut n: u64) {
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}
