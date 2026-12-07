//! F6 model-to-code replay (`docs/phases/F6-model-to-code-replay.md`).
//!
//! - `INVOKE_REPLAY_DIR` set (`cargo xtask replay-fresh`): plays every
//!   `$INVOKE_REPLAY_DIR/<model>/*.itf.json` (fresh mode: `quiescent` is a
//!   stutter).
//! - Otherwise: plays every stored regression trace under
//!   `specs/quint/replay/traces/<model>/*.itf.json`; a `traces` directory
//!   that exists but holds no trace fails the test.
//! - Always: the inline mini traces below, so the player runs end to end
//!   even where no stored trace exists yet.
//!
//! Each trace is judged by the plain-git twin, the Bend reference
//! (`INVOKE_BEND=required` on Linux CI; skipped with a message elsewhere) and
//! the model's state at every step. Failures name the file, the step `k`,
//! the action, and expected (model) vs actual (code).

use std::fs;
use std::path::{Path, PathBuf};

use harness::replay::{Model, ReplayMode};
use harness::replay_driver::{Report, replay_text, replay_text_with_editor};

fn traces_in(dir: &Path) -> Vec<(Model, PathBuf)> {
    let mut found = Vec::new();
    for model in Model::ALL {
        let Ok(entries) = fs::read_dir(dir.join(model.dir_name())) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.ends_with(".itf.json"))
            })
            .collect();
        files.sort();
        found.extend(files.into_iter().map(|path| (model, path)));
    }
    found
}

fn play_all(dir: &Path, mode: ReplayMode) -> usize {
    let traces = traces_in(dir);
    assert!(
        !traces.is_empty(),
        "{} exists but holds no `<model>/*.itf.json` trace",
        dir.display()
    );
    let editor = Path::new(env!("CARGO_BIN_EXE_harness-rebase-editor"));
    let mut failures = Vec::new();
    for (model, path) in &traces {
        let text = fs::read_to_string(path).expect("read trace");
        let name = path.display().to_string();
        match replay_text_with_editor(*model, &name, &text, mode, Some(editor)) {
            Ok(report) => println!("replayed {name}: {report:?}"),
            Err(error) => failures.push(error),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} traces failed:\n\n{}",
        failures.len(),
        traces.len(),
        failures.join("\n\n")
    );
    traces.len()
}

#[test]
fn replays_stored_or_fresh_traces() {
    if let Some(dir) = std::env::var_os("INVOKE_REPLAY_DIR").filter(|d| !d.is_empty()) {
        let n = play_all(Path::new(&dir), ReplayMode::Fresh);
        println!("replay-fresh: {n} traces");
        return;
    }
    let stored = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("specs")
        .join("quint")
        .join("replay")
        .join("traces");
    if stored.is_dir() {
        let n = play_all(&stored, ReplayMode::Regression);
        println!("regression: {n} traces");
    } else {
        println!(
            "NOTE: {} does not exist yet; only the inline mini traces ran",
            stored.display()
        );
    }
}

// ---- inline mini traces ----------------------------------------------------------

/// A Model 5 (`notices_core.qnt`) state with only the variables the
/// projection reads.
fn m5_state(action: &str, fields: &M5) -> String {
    format!(
        r##"{{"mbt::actionTaken":"{action}","diskLock":{disk_lock},
        "core":{{"fresh":"{fresh}","notice":{{"op":{{"#bigint":"-1"}},"tag":"{notice}"}},
          "queue":[{queue}],"retry":{{"#bigint":"-1"}},
          "running":{{"cancelling":false,"id":{{"#bigint":"{running}"}},"kind":"{run_kind}"}},
          "snapLock":{snap_lock}}},
        "ev":{{"accepted":{accepted},"kind":"{kind}","outcome":"{outcome}","retried":false}}}}"##,
        disk_lock = fields.disk_lock,
        fresh = fields.fresh,
        notice = fields.notice,
        queue = if fields.queued {
            r##"{"id":{"#bigint":"0"},"kind":"Stage"}"##
        } else {
            ""
        },
        running = if fields.running { 0 } else { -1 },
        run_kind = if fields.running { "Stage" } else { "" },
        snap_lock = fields.snap_lock,
        accepted = fields.accepted,
        kind = fields.kind,
        outcome = fields.outcome,
    )
}

#[derive(Clone)]
struct M5 {
    disk_lock: bool,
    fresh: &'static str,
    notice: &'static str,
    queued: bool,
    running: bool,
    snap_lock: bool,
    accepted: bool,
    kind: &'static str,
    outcome: &'static str,
}

const IDLE: M5 = M5 {
    disk_lock: false,
    fresh: "Fresh",
    notice: "None",
    queued: false,
    running: false,
    snap_lock: false,
    accepted: false,
    kind: "",
    outcome: "",
};

fn m5_trace(states: &[(&str, M5)]) -> String {
    let body: Vec<String> = states.iter().map(|(a, s)| m5_state(a, s)).collect();
    format!(
        r##"{{"vars":["core","diskLock","ev"],"states":[{}]}}"##,
        body.join(",")
    )
}

fn play_inline(model: Model, name: &str, text: &str) -> Report {
    replay_text(model, name, text, ReplayMode::Regression).unwrap_or_else(|e| panic!("{e}"))
}

/// Model 5, P20 C1 / R23 (case #19 a): a failed read sets `ReadFailed`, and
/// the fresh read the next disk change asks for clears it. The read fails
/// for real (corrupt `HEAD` while the shell reads), and a whole-file stage
/// then runs to `Ok`.
#[test]
fn inline_m5_read_failed_clears_on_fresh_then_stage_succeeds() {
    let text = m5_trace(&[
        ("init", IDLE),
        (
            "diskChanged",
            M5 {
                fresh: "Pending",
                ..IDLE
            },
        ),
        (
            "readFails",
            M5 {
                fresh: "Failed",
                notice: "ReadFailed",
                ..IDLE
            },
        ),
        (
            "diskChanged",
            M5 {
                fresh: "Pending",
                notice: "ReadFailed",
                ..IDLE
            },
        ),
        ("readLands", IDLE),
        (
            "userRequest",
            M5 {
                running: true,
                accepted: true,
                kind: "Stage",
                ..IDLE
            },
        ),
        (
            "coreOther",
            M5 {
                running: true,
                ..IDLE
            },
        ),
        (
            "opFinished",
            M5 {
                fresh: "Pending",
                notice: "Ok",
                outcome: "Ok",
                ..IDLE
            },
        ),
        (
            "readLands",
            M5 {
                notice: "Ok",
                ..IDLE
            },
        ),
        ("userDismiss", IDLE),
    ]);
    let report = play_inline(Model::NoticesCore, "inline/m5_read_failed.itf.json", &text);
    assert_eq!(report.steps, 10);
    assert!(report.twin_checks >= 8, "{report:?}");
}

/// The comparison is not vacuous: the same run judged against a model that
/// expects the error notice to survive the fresh read fails at that step,
/// naming expected and actual (P20 C1 the other way round).
#[test]
fn inline_m5_wrong_expectation_is_caught_at_its_step() {
    let text = m5_trace(&[
        ("init", IDLE),
        (
            "diskChanged",
            M5 {
                fresh: "Pending",
                ..IDLE
            },
        ),
        (
            "readFails",
            M5 {
                fresh: "Failed",
                notice: "ReadFailed",
                ..IDLE
            },
        ),
        (
            "diskChanged",
            M5 {
                fresh: "Pending",
                notice: "ReadFailed",
                ..IDLE
            },
        ),
        (
            "readLands",
            M5 {
                notice: "ReadFailed",
                ..IDLE
            },
        ),
    ]);
    let error = replay_text(
        Model::NoticesCore,
        "inline/m5_wrong.itf.json",
        &text,
        ReplayMode::Regression,
    )
    .expect_err("a wrong model expectation must fail the replay");
    assert!(error.contains("k=4"), "{error}");
    assert!(error.contains("readLands"), "{error}");
    assert!(
        error.contains(r##"expected "ReadFailed" (model), actual "None" (code)"##),
        "{error}"
    );
}

/// Unknown actions fail loudly, before anything runs.
#[test]
fn inline_unknown_action_is_refused() {
    let text = m5_trace(&[("init", IDLE), ("teleport", IDLE)]);
    let error = replay_text(
        Model::NoticesCore,
        "inline/bad.itf.json",
        &text,
        ReplayMode::Regression,
    )
    .expect_err("unknown action");
    assert!(error.contains("unknown model action"), "{error}");
    assert!(error.contains("k=1"), "{error}");
}
