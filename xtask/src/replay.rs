//! F6 model-to-code replay: trace extraction from the Quint models.
//!
//! - `cargo xtask replay-extract [--model <name>] [--case <id>]` writes the
//!   regression traces `specs/quint/replay/traces/<model>/<case>.itf.json`.
//!   Each case is a script in `specs/quint/replay/<model>_witnesses.qnt`
//!   (the model actions in order, guards on the state before each step, a
//!   witness on the last state). `quint run --mbt` picks every
//!   nondeterministic value and the first trace that reaches the witness is
//!   copied byte for byte; xtask only checks it (`validate_trace`).
//! - `cargo xtask replay-fresh [--model <name>] [--samples <N>]` draws new
//!   random traces from the models (`quint run --mbt --n-traces <N>
//!   --max-steps 30`) into a temporary directory with the same layout and
//!   runs `cargo test -p harness --test model_replay` on them
//!   (`INVOKE_REPLAY_DIR`).
//!
//! Both need only the Quint CLI (no Java, Apalache or TLC) and run on Linux;
//! elsewhere they print `SKIPPED` unless `INVOKE_TRACE=required`.
//!
//! Random simulation of the models does not reach these witnesses (F6
//! Bagian 2: 0 hits in 15 seeds x 2000 samples for case #1), and
//! `quint verify` (Apalache) did not finish depth 6 of `refresh_vs_user` in
//! 7 minutes, so the cases are scripted instead of searched.

use std::collections::BTreeSet;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::json::{self, Json};
use crate::quint;

/// Directory of the witness wrappers and traces, relative to the repo root.
const REPLAY_DIR: &str = "specs/quint/replay";
/// `quint run --max-samples` per extraction attempt.
const MAX_SAMPLES: u32 = 20_000;
/// Seeds tried after the manifest seed when a trace fails a pick rule.
const SEED_ATTEMPTS: u64 = 12;
/// Model actions a regression trace never takes (stutters).
const STUTTERS: [&str; 3] = ["quiescent", "coreOther", "ended"];
/// `replay-fresh` defaults.
const FRESH_SAMPLES: u32 = 10;
const FRESH_MAX_STEPS: u32 = 30;

/// A nondeterministic choice the state does not show, checked on
/// `mbt::nondetPicks` wherever the action (`*`: any action) recorded it.
#[derive(Clone, Copy, Debug)]
enum Pick {
    /// The pick equals this JSON value.
    Is(&'static str, &'static str, &'static str),
    /// The pick equals this variable in the state before the step.
    IsVar(&'static str, &'static str, &'static str),
}

#[derive(Clone, Copy, Debug)]
struct Model {
    name: &'static str,
    model_rel: &'static str,
    picks: &'static [Pick],
}

const MODELS: [Model; 5] = [
    Model {
        name: "refresh_vs_user",
        model_rel: "specs/quint/refresh_vs_user.qnt",
        // No plan refuses a request; every request is built from the current diff.
        picks: &[
            Pick::Is("*", "refuse", r##"{"#set":[]}"##),
            Pick::Is("*", "stale", "false"),
        ],
    },
    Model {
        name: "fetch_vs_local",
        model_rel: "specs/quint/fetch_vs_local.qnt",
        // The network works; every push is a forced push accepted by the core;
        // every read that lands is the newest one.
        picks: &[
            Pick::Is("shellFetchDone", "ok", "true"),
            Pick::Is("shellPushDone", "net", "true"),
            Pick::Is("userRequestPush", "force", "true"),
            Pick::Is("userRequestPush", "noUpstream", "false"),
            Pick::Is("userRequestPush", "dispatchRefused", "false"),
            Pick::Is("coreStateRead", "latest", "true"),
        ],
    },
    Model {
        name: "cancel",
        model_rel: "specs/quint/cancel.qnt",
        picks: &[],
    },
    Model {
        name: "rebase_flow",
        model_rel: "specs/quint/rebase_flow.qnt",
        // The worktree is clean when the rebase starts.
        picks: &[Pick::Is("*", "dirtyRefused", "false")],
    },
    Model {
        name: "notices_core",
        model_rel: "specs/quint/notices_core.qnt",
        // What the real code can produce (F6 design §2, Model 5).
        picks: &[
            Pick::Is("*", "drops", r##"{"#bigint":"0"}"##),
            Pick::Is("*", "isLatest", "true"),
            Pick::IsVar("readLands", "seenLock", "diskLock"),
        ],
    },
];

/// One regression case: `S_<id>`, `pre_<id>`, `stepW_<id>` and `w_<id>` in
/// the model's witness wrapper. `seed`: the first `quint run --seed` whose
/// trace passes every check (found by `replay-extract`).
#[derive(Clone, Copy, Debug)]
struct Case {
    model: &'static str,
    id: &'static str,
    seed: u64,
}

const fn case(model: &'static str, id: &'static str, seed: u64) -> Case {
    Case { model, id, seed }
}

/// The 20 cases of docs/phases/F6-model-to-code-replay.md §1, in its order,
/// then the later ones.
const CASES: [Case; 21] = [
    case("refresh_vs_user", "m1_check_to_acquire_outside_index", 1),
    case(
        "refresh_vs_user",
        "m1_commit_check_to_acquire_outside_head",
        1,
    ),
    case(
        "refresh_vs_user",
        "m1_patch_stage_stale_diff_refused_in_dispatch",
        1,
    ),
    case(
        "refresh_vs_user",
        "m1_stale_lock_removal_blocks_dispatch",
        1,
    ),
    case(
        "refresh_vs_user",
        "m1_second_remove_lock_while_pending_refused",
        1,
    ),
    case(
        "refresh_vs_user",
        "m1_whole_file_retry_once_then_collision",
        1,
    ),
    case(
        "refresh_vs_user",
        "m1_patch_stage_acquire_collision_not_bug",
        1,
    ),
    case("refresh_vs_user", "m1_read_split_lock_appears_mid_read", 1),
    case("refresh_vs_user", "m1_undo_snapshot_fails_skips_write", 1),
    case("fetch_vs_local", "m2_remote_moves_force_push_rejected", 1),
    case(
        "fetch_vs_local",
        "m2_outside_fetch_before_read_uses_snap_lease",
        2,
    ),
    case("fetch_vs_local", "m2_fetch_never_moves_local", 1),
    case("cancel", "m3_cancel_killable_commit_in_hook", 1),
    case("cancel", "m3_cancel_lost_race_after_land_keeps_undo", 1),
    case("cancel", "m3_cancel_non_killable_pull_not_killed", 1),
    case("rebase_flow", "m4_queued_skip_refused_on_swapped_origin", 1),
    case("rebase_flow", "m4_conflict_abort_not_swallowed_by_draft", 1),
    case(
        "rebase_flow",
        "m4_sequencer_recheck_catches_outside_change",
        1,
    ),
    case(
        "notices_core",
        "m5_read_failed_clears_on_fresh_keeps_other_errors",
        1,
    ),
    case(
        "notices_core",
        "m5_double_collision_surfaces_notice_no_third_try",
        1,
    ),
    case("refresh_vs_user", "m1_patch_stage_acquire_outside_head", 1),
];

// ---- command line ---------------------------------------------------------------

/// `cargo xtask replay-extract [--model <name>] [--case <id>]`.
pub fn extract_cli(args: &[OsString]) -> Result<(), String> {
    let flags = parse_flags(args, &["--model", "--case"])?;
    replay_extract(flag(&flags, "--model"), flag(&flags, "--case"))
}

/// `cargo xtask replay-fresh [--model <name>] [--samples <N>]`.
pub fn fresh_cli(args: &[OsString]) -> Result<(), String> {
    let flags = parse_flags(args, &["--model", "--samples"])?;
    let samples = match flag(&flags, "--samples") {
        None => FRESH_SAMPLES,
        Some(n) => n
            .parse::<u32>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or_else(|| format!("--samples expects a positive number, got `{n}`"))?,
    };
    replay_fresh(flag(&flags, "--model"), samples)
}

fn parse_flags(args: &[OsString], known: &[&str]) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    let mut it = args.iter();
    while let Some(name) = it.next() {
        let name = name.to_str().ok_or("non UTF-8 argument")?;
        if !known.contains(&name) {
            return Err(format!(
                "unknown argument `{name}` (expected {})",
                known.join(", ")
            ));
        }
        let value = it
            .next()
            .and_then(|v| v.to_str())
            .ok_or_else(|| format!("{name} needs a value"))?;
        if out.iter().any(|(n, _)| n == name) {
            return Err(format!("{name} given twice"));
        }
        out.push((name.to_owned(), value.to_owned()));
    }
    Ok(out)
}

fn flag<'a>(flags: &'a [(String, String)], name: &str) -> Option<&'a str> {
    flags
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
}

// ---- replay-extract ----------------------------------------------------------------

fn select_cases(model: Option<&str>, case_id: Option<&str>) -> Result<Vec<Case>, String> {
    if let Some(m) = model
        && !MODELS.iter().any(|x| x.name == m)
    {
        return Err(format!("unknown replay model `{m}`"));
    }
    let cases: Vec<Case> = CASES
        .iter()
        .copied()
        .filter(|c| model.is_none_or(|m| c.model == m))
        .filter(|c| case_id.is_none_or(|id| c.id == id))
        .collect();
    if cases.is_empty() {
        return Err(match case_id {
            Some(id) => format!(
                "no replay case `{id}`{}",
                model
                    .map(|m| format!(" in model `{m}`"))
                    .unwrap_or_default()
            ),
            None => "no replay case selected".into(),
        });
    }
    Ok(cases)
}

fn model(name: &str) -> Model {
    *MODELS
        .iter()
        .find(|m| m.name == name)
        .expect("case names a known model")
}

fn wrapper_file(model: &str) -> String {
    format!("{model}_witnesses.qnt")
}

struct QuintTool {
    quint: PathBuf,
    path_env: OsString,
}

fn quint_tool() -> Result<QuintTool, String> {
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or("HOME environment variable is not set")?;
    let (quint, path_env) = quint::find_quint(&home)?;
    quint::check_quint_version(&quint, &path_env)?;
    Ok(QuintTool { quint, path_env })
}

fn replay_extract(model_name: Option<&str>, case_id: Option<&str>) -> Result<(), String> {
    let cases = select_cases(model_name, case_id)?;
    if !quint::check_linux_or_skip("replay-extract")? {
        return Ok(());
    }
    let root = quint::repo_root();
    let replay_dir = root.join(REPLAY_DIR);
    let tool = quint_tool()?;
    let scratch = env::temp_dir().join(format!("invoke-git-replay-{}", std::process::id()));
    fs::create_dir_all(&scratch)
        .map_err(|e| format!("create {} failed: {e}", scratch.display()))?;

    let result = (|| -> Result<(), String> {
        let mut moved_seeds = Vec::new();
        for case in &cases {
            let m = model(case.model);
            let wrapper_src = read(&replay_dir.join(wrapper_file(m.name)))?;
            let model_src = read(&root.join(m.model_rel))?;
            let acts = check_parity(&model_src, &wrapper_src)
                .map_err(|e| format!("{}: {e}", wrapper_file(m.name)))?;
            let script = parse_script(&wrapper_src, case.id)?;
            check_script(&script, &acts).map_err(|e| format!("{}: {e}", case.id))?;

            let out = scratch.join(format!("{}.itf.json", case.id));
            let t0 = Instant::now();
            let mut found = None;
            let mut rejects = Vec::new();
            for seed in case.seed..case.seed + SEED_ATTEMPTS {
                let _ = fs::remove_file(&out);
                run_case(
                    &tool,
                    &replay_dir,
                    m.name,
                    case.id,
                    script.len(),
                    seed,
                    &out,
                )?;
                let text = read(&out)?;
                match validate_trace(&text, &script, &acts, m.picks) {
                    Ok(()) => {
                        found = Some((seed, text));
                        break;
                    }
                    Err(e) => rejects.push(format!("seed {seed}: {e}")),
                }
            }
            let Some((seed, text)) = found else {
                return Err(format!(
                    "{}: no trace passed the checks:\n  {}",
                    case.id,
                    rejects.join("\n  ")
                ));
            };
            let dest_dir = replay_dir.join("traces").join(m.name);
            fs::create_dir_all(&dest_dir)
                .map_err(|e| format!("create {} failed: {e}", dest_dir.display()))?;
            let dest = dest_dir.join(format!("{}.itf.json", case.id));
            fs::write(&dest, &text).map_err(|e| format!("write {} failed: {e}", dest.display()))?;
            eprintln!(
                "xtask: replay-extract {:<52} {:>2} steps  seed {seed}  ({:.1}s)",
                case.id,
                script.len(),
                t0.elapsed().as_secs_f64()
            );
            if seed != case.seed {
                moved_seeds.push(format!("{} -> seed {seed}", case.id));
            }
        }
        eprintln!("xtask: replay-extract wrote {} traces", cases.len());
        if !moved_seeds.is_empty() {
            eprintln!(
                "xtask: update the manifest seeds in xtask/src/replay.rs: {}",
                moved_seeds.join(", ")
            );
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&scratch);
    result
}

fn run_case(
    tool: &QuintTool,
    replay_dir: &Path,
    model: &str,
    case_id: &str,
    steps: usize,
    seed: u64,
    out: &Path,
) -> Result<(), String> {
    let output = Command::new("timeout")
        .arg("600")
        .arg(&tool.quint)
        .args(["run", "--mbt", "--init", "initW", "--step"])
        .arg(format!("stepW_{case_id}"))
        .arg("--seed")
        .arg(seed.to_string())
        .arg("--max-samples")
        .arg(MAX_SAMPLES.to_string())
        .arg("--max-steps")
        .arg(steps.to_string())
        .arg("--invariant")
        .arg(format!("not(w_{case_id})"))
        .arg("--out-itf")
        .arg(out)
        .arg(wrapper_file(model))
        .current_dir(replay_dir)
        .env("PATH", &tool.path_env)
        .output()
        .map_err(|e| format!("run quint for {case_id} failed: {e}"))?;
    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    // The witness is reached when its negation, the invariant, is violated.
    if !log.contains("[violation]") || !out.is_file() {
        let tail: String = log
            .lines()
            .rev()
            .take(15)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n");
        return Err(format!(
            "{case_id}: quint run (seed {seed}) did not reach the witness ({}):\n{tail}",
            output.status
        ));
    }
    Ok(())
}

// ---- replay-fresh -----------------------------------------------------------------

fn replay_fresh(model_name: Option<&str>, samples: u32) -> Result<(), String> {
    let models: Vec<Model> = match model_name {
        None => MODELS.to_vec(),
        Some(name) => vec![
            *MODELS
                .iter()
                .find(|m| m.name == name)
                .ok_or_else(|| format!("unknown replay model `{name}`"))?,
        ],
    };
    if !quint::check_linux_or_skip("replay-fresh")? {
        return Ok(());
    }
    let root = quint::repo_root();
    let tool = quint_tool()?;
    let seed = match env::var("INVOKE_REPLAY_SEED") {
        Ok(s) => s
            .parse::<u64>()
            .map_err(|_| format!("INVOKE_REPLAY_SEED must be a number, got `{s}`"))?,
        Err(_) => SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(1),
    };
    let dir = env::temp_dir().join(format!("invoke-git-replay-fresh-{}", std::process::id()));
    if dir.exists() {
        let _ = fs::remove_dir_all(&dir);
    }
    eprintln!(
        "xtask: replay-fresh seed {seed} (INVOKE_REPLAY_SEED={seed} reproduces), {samples} traces per model into {}",
        dir.display()
    );
    let result = (|| -> Result<(), String> {
        for m in &models {
            let model_dir = dir.join(m.name);
            fs::create_dir_all(&model_dir)
                .map_err(|e| format!("create {} failed: {e}", model_dir.display()))?;
            let output = Command::new("timeout")
                .arg("600")
                .arg(&tool.quint)
                .args(["run", "--mbt", "--seed"])
                .arg(seed.to_string())
                .arg("--n-traces")
                .arg(samples.to_string())
                .arg("--max-samples")
                .arg(samples.to_string())
                .arg("--max-steps")
                .arg(FRESH_MAX_STEPS.to_string())
                .arg("--out-itf")
                .arg(model_dir.join("fresh_{seq}.itf.json"))
                .arg(root.join(m.model_rel))
                .current_dir(&root)
                .env("PATH", &tool.path_env)
                .output()
                .map_err(|e| format!("run quint for {} failed: {e}", m.name))?;
            if !output.status.success() {
                return Err(format!(
                    "quint run for {} failed ({}):\n{}",
                    m.name,
                    output.status,
                    String::from_utf8_lossy(&output.stderr)
                ));
            }
            let count = fs::read_dir(&model_dir)
                .map_err(|e| format!("read {} failed: {e}", model_dir.display()))?
                .filter_map(Result::ok)
                .filter(|e| {
                    e.path()
                        .extension()
                        .is_some_and(|x| x == OsStr::new("json"))
                })
                .count();
            if count == 0 {
                return Err(format!("quint run for {} wrote no trace", m.name));
            }
            eprintln!("xtask: replay-fresh {:<16} {count} traces", m.name);
        }

        let cargo = env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
        let mut test = Command::new(cargo);
        test.current_dir(&root)
            .args([
                "test",
                "-p",
                "harness",
                "--test",
                "model_replay",
                "--",
                "--nocapture",
            ])
            .env("INVOKE_REPLAY_DIR", &dir);
        if env::var_os("CARGO_BUILD_JOBS").is_none() {
            test.env("CARGO_BUILD_JOBS", "2");
        }
        eprintln!(
            "xtask: INVOKE_REPLAY_DIR={} cargo test -p harness --test model_replay -- --nocapture",
            dir.display()
        );
        let status = test
            .status()
            .map_err(|e| format!("run cargo test failed: {e}"))?;
        if !status.success() {
            return Err(format!("model_replay on fresh traces failed: {status}"));
        }
        Ok(())
    })();
    let keep = result.is_err() || env::var_os("INVOKE_REPLAY_KEEP").is_some_and(|v| v == "1");
    if keep {
        eprintln!("xtask: kept fresh traces in {}", dir.display());
    } else {
        let _ = fs::remove_dir_all(&dir);
    }
    result
}

// ---- wrapper and model source -------------------------------------------------------

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("read {} failed: {e}", path.display()))
}

/// The text inside the braces or brackets that open at the first `open`
/// after `header` (comments skipped).
fn block<'a>(src: &'a str, header: &str, open: char, close: char) -> Result<&'a str, String> {
    let start = src
        .find(header)
        .ok_or_else(|| format!("`{header}` not found"))?;
    let rest = &src[start + header.len()..];
    let open_at = rest
        .find(open)
        .ok_or_else(|| format!("no `{open}` after `{header}`"))?;
    let body = &rest[open_at + open.len_utf8()..];
    let mut depth = 1usize;
    let mut in_comment = false;
    let mut in_string = false;
    let mut prev = '\0';
    for (i, c) in body.char_indices() {
        if in_comment {
            in_comment = c != '\n';
        } else if in_string {
            in_string = c != '"';
        } else if c == '/' && prev == '/' {
            in_comment = true;
        } else if c == '"' {
            in_string = true;
        } else if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Ok(&body[..i]);
            }
        }
        prev = c;
    }
    Err(format!("unbalanced `{open}` after `{header}`"))
}

fn strip_comments(src: &str) -> String {
    src.lines()
        .map(|l| l.find("//").map_or(l, |i| &l[..i]))
        .collect::<Vec<_>>()
        .join("\n")
}

fn identifiers(src: &str) -> impl Iterator<Item = &str> {
    src.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| w.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_'))
}

/// Names declared with `action <name>` in a module.
fn declared_actions(src: &str) -> BTreeSet<String> {
    let src = strip_comments(src);
    let mut out = BTreeSet::new();
    let mut words = identifiers(&src).peekable();
    while let Some(w) = words.next() {
        if w == "action"
            && let Some(name) = words.peek()
        {
            out.insert((*name).to_owned());
        }
    }
    out
}

/// The model actions named in the model's `action step = any { ... }`.
fn step_actions(model_src: &str) -> Result<BTreeSet<String>, String> {
    let declared = declared_actions(model_src);
    let body = block(model_src, "action step =", '{', '}')?;
    let body = strip_comments(body);
    let names: BTreeSet<String> = identifiers(&body)
        .filter(|w| declared.contains(*w) && *w != "step")
        .map(str::to_owned)
        .collect();
    if names.is_empty() {
        return Err("`step` names no action".into());
    }
    Ok(names)
}

/// The rows `all { name == "<n>", <guards>, <n> }` of the wrapper's
/// `act(name)`; each row's string must be the action it runs.
fn act_actions(wrapper_src: &str) -> Result<BTreeSet<String>, String> {
    let body = strip_comments(block(
        wrapper_src,
        "action act(name: str): bool =",
        '{',
        '}',
    )?);
    let mut out = BTreeSet::new();
    for row in body.split("all {").skip(1) {
        let row = row
            .split('}')
            .next()
            .ok_or("unterminated `act` row")?
            .trim();
        let label = row
            .strip_prefix("name == \"")
            .and_then(|r| r.split('"').next())
            .ok_or_else(|| format!("`act` row does not start with `name == \"...\"`: {row}"))?;
        let runs = row
            .trim_end_matches(',')
            .rsplit(',')
            .next()
            .map(str::trim)
            .unwrap_or("");
        if runs != label {
            return Err(format!(
                "`act` row `{label}` runs `{runs}`, not the action it names"
            ));
        }
        if !out.insert(label.to_owned()) {
            return Err(format!("`act` lists `{label}` twice"));
        }
    }
    Ok(out)
}

/// `act` must cover exactly the actions of the model's `step`, so the
/// scripts can only take transitions of the model (and every one of them).
fn check_parity(model_src: &str, wrapper_src: &str) -> Result<BTreeSet<String>, String> {
    let step = step_actions(model_src)?;
    let acts = act_actions(wrapper_src)?;
    if step != acts {
        let missing: Vec<_> = step.difference(&acts).cloned().collect();
        let extra: Vec<_> = acts.difference(&step).cloned().collect();
        return Err(format!(
            "`act` differs from the model's `step`: missing {missing:?}, extra {extra:?}"
        ));
    }
    Ok(acts)
}

/// `pure val S_<case> = [ "a", "b", ... ]`.
fn parse_script(wrapper_src: &str, case_id: &str) -> Result<Vec<String>, String> {
    let body = strip_comments(block(
        wrapper_src,
        &format!("pure val S_{case_id} ="),
        '[',
        ']',
    )?);
    let script: Vec<String> = body
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .map(str::to_owned)
                .ok_or_else(|| format!("S_{case_id}: `{s}` is not a string literal"))
        })
        .collect::<Result<_, _>>()?;
    if script.is_empty() {
        return Err(format!("S_{case_id} is empty"));
    }
    for part in [
        format!("def pre_{case_id}("),
        format!("action stepW_{case_id} ="),
        format!("val w_{case_id} ="),
    ] {
        if !wrapper_src.contains(&part) {
            return Err(format!("wrapper has no `{part}`"));
        }
    }
    Ok(script)
}

fn check_script(script: &[String], acts: &BTreeSet<String>) -> Result<(), String> {
    for (k, a) in script.iter().enumerate() {
        if !acts.contains(a) {
            return Err(format!("step {} `{a}` is not a model action", k + 1));
        }
        if STUTTERS.contains(&a.as_str()) {
            return Err(format!("step {} `{a}` is a stutter", k + 1));
        }
    }
    Ok(())
}

// ---- trace checks -------------------------------------------------------------------

fn str_field<'a>(state: &'a Json, key: &str) -> Option<&'a str> {
    state.get(key).and_then(Json::as_str)
}

fn bigint(value: &Json) -> Option<&str> {
    value.get("#bigint").and_then(Json::as_str)
}

/// The contract with the trace player (crates/harness), on a trace Quint wrote:
/// state 0 is `initW`; state k (k >= 1) took `script[k - 1]`, named the same
/// in `mbt::actionTaken` and `replayAction`; no stutter; the script ran to its
/// end; the nondet picks follow the model's `Pick` rules.
fn validate_trace(
    text: &str,
    script: &[String],
    acts: &BTreeSet<String>,
    picks: &[Pick],
) -> Result<(), String> {
    let itf = json::parse(text)?;
    let status = itf
        .get("#meta")
        .and_then(|m| str_field(m, "status"))
        .unwrap_or("");
    if status != "violation" {
        return Err(format!(
            "`#meta.status` is `{status}`, not `violation` (witness not reached)"
        ));
    }
    let vars = itf.get("vars").and_then(Json::as_arr).ok_or("no `vars`")?;
    for v in [
        "replayAction",
        "replayIdx",
        "mbt::actionTaken",
        "mbt::nondetPicks",
    ] {
        if !vars.iter().any(|x| x.as_str() == Some(v)) {
            return Err(format!("`vars` lacks `{v}`"));
        }
    }
    let states = itf
        .get("states")
        .and_then(Json::as_arr)
        .ok_or("no `states`")?;
    if states.len() != script.len() + 1 {
        return Err(format!(
            "{} states, expected {} (init + {} steps)",
            states.len(),
            script.len() + 1,
            script.len()
        ));
    }
    if str_field(&states[0], "replayAction") != Some("initW") {
        return Err("state 0 `replayAction` is not `initW`".into());
    }
    for (k, state) in states.iter().enumerate().skip(1) {
        let want = script[k - 1].as_str();
        let taken = str_field(state, "mbt::actionTaken");
        let replay = str_field(state, "replayAction");
        if taken != Some(want) || replay != Some(want) {
            return Err(format!(
                "state {k}: took {taken:?} / {replay:?}, script says `{want}`"
            ));
        }
        if !acts.contains(want) || STUTTERS.contains(&want) {
            return Err(format!(
                "state {k}: `{want}` is not a non-stutter model action"
            ));
        }
        let recorded = state
            .get("mbt::nondetPicks")
            .ok_or_else(|| format!("state {k}: no `mbt::nondetPicks`"))?;
        for rule in picks {
            let (action, pick, expected) = match *rule {
                Pick::Is(a, p, v) => (a, p, json::parse(v)?),
                Pick::IsVar(a, p, var) => (
                    a,
                    p,
                    states[k - 1]
                        .get(var)
                        .cloned()
                        .ok_or_else(|| format!("state {}: no `{var}`", k - 1))?,
                ),
            };
            if action != "*" && action != want {
                continue;
            }
            let Some(choice) = recorded.get(pick) else {
                continue;
            };
            if str_field(choice, "tag") != Some("Some") {
                continue;
            }
            let value = choice
                .get("value")
                .ok_or_else(|| format!("state {k}: pick `{pick}` has no value"))?;
            if *value != expected {
                return Err(format!(
                    "state {k} ({want}): pick `{pick}` = {value}, required {expected}"
                ));
            }
        }
    }
    let last = &states[script.len()];
    let idx = last.get("replayIdx").and_then(bigint);
    if idx != Some(script.len().to_string().as_str()) {
        return Err(format!(
            "last `replayIdx` is {idx:?}, expected {}",
            script.len()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        quint::repo_root()
    }

    fn sources(m: &Model) -> (String, String) {
        let root = root();
        (
            read(&root.join(m.model_rel)).unwrap(),
            read(&root.join(REPLAY_DIR).join(wrapper_file(m.name))).unwrap(),
        )
    }

    #[test]
    fn act_tables_match_model_step_actions() {
        for m in &MODELS {
            let (model_src, wrapper_src) = sources(m);
            let acts = check_parity(&model_src, &wrapper_src)
                .unwrap_or_else(|e| panic!("{}: {e}", m.name));
            assert!(acts.len() >= 10, "{}: only {} actions", m.name, acts.len());
        }
    }

    #[test]
    fn parity_check_fails_on_drift() {
        let (model_src, wrapper_src) = sources(&MODELS[1]);
        // A step action the wrapper forgot.
        let dropped =
            wrapper_src.replace("    all { name == \"outsideFetch\", outsideFetch },\n", "");
        assert_ne!(dropped, wrapper_src);
        assert!(check_parity(&model_src, &dropped).is_err());
        // A row whose label runs another action.
        let swapped = wrapper_src.replace(
            "all { name == \"outsideFetch\", outsideFetch }",
            "all { name == \"outsideFetch\", remoteMoves }",
        );
        assert!(check_parity(&model_src, &swapped).is_err());
        // A new action in the model's step that the wrapper does not have.
        let grown = model_src.replace(
            "    outsideFetch,\n    all { nextId < MAX_ID, userCommit },",
            "    outsideFetch, coreOtherTwo,\n    all { nextId < MAX_ID, userCommit },",
        ) + "\naction coreOtherTwo = coreOther\n";
        assert!(check_parity(&grown, &wrapper_src).is_err());
    }

    #[test]
    fn manifest_lists_every_design_case() {
        let ids: BTreeSet<&str> = CASES.iter().map(|c| c.id).collect();
        assert_eq!(ids.len(), 21, "case ids are unique");
        for (model, count) in [
            ("refresh_vs_user", 10),
            ("fetch_vs_local", 3),
            ("cancel", 3),
            ("rebase_flow", 3),
            ("notices_core", 2),
        ] {
            assert_eq!(
                CASES.iter().filter(|c| c.model == model).count(),
                count,
                "{model}"
            );
        }
        for c in &CASES {
            let prefix = match c.model {
                "refresh_vs_user" => "m1_",
                "fetch_vs_local" => "m2_",
                "cancel" => "m3_",
                "rebase_flow" => "m4_",
                _ => "m5_",
            };
            assert!(c.id.starts_with(prefix), "{}", c.id);
            let m = model(c.model);
            let (model_src, wrapper_src) = sources(&m);
            let acts = check_parity(&model_src, &wrapper_src).unwrap();
            let script = parse_script(&wrapper_src, c.id).unwrap();
            check_script(&script, &acts).unwrap_or_else(|e| panic!("{}: {e}", c.id));
        }
    }

    #[test]
    fn committed_traces_keep_the_player_contract() {
        let root = root();
        for c in &CASES {
            let m = model(c.model);
            let (model_src, wrapper_src) = sources(&m);
            let acts = check_parity(&model_src, &wrapper_src).unwrap();
            let script = parse_script(&wrapper_src, c.id).unwrap();
            let path = root
                .join(REPLAY_DIR)
                .join("traces")
                .join(m.name)
                .join(format!("{}.itf.json", c.id));
            let text = read(&path).unwrap();
            validate_trace(&text, &script, &acts, m.picks)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        }
    }

    fn sample() -> (String, Vec<String>, BTreeSet<String>) {
        let text = r##"{"#meta":{"status":"violation"},
          "vars":["x","replayAction","replayIdx","mbt::actionTaken","mbt::nondetPicks"],
          "states":[
            {"x":false,"replayAction":"initW","replayIdx":{"#bigint":"0"},
             "mbt::actionTaken":"initW","mbt::nondetPicks":{}},
            {"x":true,"replayAction":"flip","replayIdx":{"#bigint":"1"},
             "mbt::actionTaken":"flip",
             "mbt::nondetPicks":{"seen":{"tag":"Some","value":false},
                                 "n":{"tag":"Some","value":{"#bigint":"0"}},
                                 "m":{"tag":"None","value":{"#tup":[]}}}}]}"##;
        let acts = ["flip", "quiescent"].map(String::from).into();
        (text.to_owned(), vec!["flip".to_owned()], acts)
    }

    #[test]
    fn trace_check_accepts_a_good_trace() {
        let (text, script, acts) = sample();
        let picks = [
            Pick::Is("*", "n", r##"{"#bigint":"0"}"##),
            Pick::IsVar("flip", "seen", "x"),
            // `None` picks are not checked.
            Pick::Is("*", "m", "true"),
        ];
        validate_trace(&text, &script, &acts, &picks).unwrap();
    }

    #[test]
    fn trace_check_rejects_contract_breaks() {
        let (text, script, acts) = sample();
        let bad = |t: &str, s: &[String], p: &[Pick]| validate_trace(t, s, &acts, p).is_err();
        // Pick rules.
        assert!(bad(
            &text,
            &script,
            &[Pick::Is("*", "n", r##"{"#bigint":"1"}"##)]
        ));
        assert!(bad(
            &text,
            &script,
            &[Pick::IsVar("flip", "seen", "replayIdx")]
        ));
        // Witness not reached.
        assert!(bad(&text.replace("violation", "ok"), &script, &[]));
        // Wrong init label, wrong action, stutter, script length.
        assert!(bad(
            &text.replacen("\"replayAction\":\"initW\"", "\"replayAction\":\"init\"", 1),
            &script,
            &[]
        ));
        assert!(bad(&text, &["other".to_owned()], &[]));
        let stutter = text.replace("\"flip\"", "\"quiescent\"");
        assert!(bad(&stutter, &["quiescent".to_owned()], &[]));
        assert!(bad(&text, &["flip".to_owned(), "flip".to_owned()], &[]));
        // actionTaken and replayAction disagree.
        assert!(bad(
            &text.replace(
                "\"mbt::actionTaken\":\"flip\"",
                "\"mbt::actionTaken\":\"flop\""
            ),
            &script,
            &[]
        ));
        // The script did not run to its end.
        assert!(bad(
            &text.replace("{\"#bigint\":\"1\"}", "{\"#bigint\":\"0\"}"),
            &script,
            &[]
        ));
    }

    #[test]
    fn script_parsing_and_flags() {
        let src = "pure val S_c = [\n  \"a\", \"b\", // x\n  \"c\",\n]\ndef pre_c(k: int): bool = true\naction stepW_c = x\nval w_c = true\n";
        assert_eq!(parse_script(src, "c").unwrap(), ["a", "b", "c"]);
        assert!(parse_script(src, "d").is_err());
        assert!(parse_script(&src.replace("val w_c", "val v_c"), "c").is_err());
        let acts: BTreeSet<String> = ["a", "b", "c", "quiescent"].map(String::from).into();
        assert!(check_script(&["a".into(), "quiescent".into()], &acts).is_err());
        assert!(check_script(&["z".into()], &acts).is_err());

        let args: Vec<OsString> = ["--model", "cancel", "--case", "x"]
            .map(OsString::from)
            .into();
        let flags = parse_flags(&args, &["--model", "--case"]).unwrap();
        assert_eq!(flag(&flags, "--model"), Some("cancel"));
        assert!(parse_flags(&args[..1], &["--model"]).is_err());
        assert!(parse_flags(&args, &["--model"]).is_err());
        assert!(select_cases(Some("nope"), None).is_err());
        assert!(select_cases(Some("cancel"), Some("m1_check_to_acquire_outside_index")).is_err());
        assert_eq!(select_cases(Some("cancel"), None).unwrap().len(), 3);
    }
}
