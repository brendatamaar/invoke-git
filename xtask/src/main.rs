mod bench;
mod fixtures;
mod json;
mod metadata;
mod package;
mod quint;
mod replay;

use std::env;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

const UI_PACKAGES: [&str; 4] = ["ui", "app", "spike-diff", "spike-graph"];

fn main() -> ExitCode {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    let result = match args.as_slice() {
        [command] if command == "check" => check(false),
        // Core only: skip the GPUI crates everywhere (Linux and macOS CI).
        [command, flag] if command == "check" && flag == "--core" => check(true),
        [command] if command == "package-windows" => package::package_windows(),
        [command] if command == "fixtures" => write_fixtures(),
        // Benchmarks against the ceilings in docs/perf-budgets.toml (task 25).
        [command] if command == "bench-check" => bench::bench_check(false),
        // Also the benchmarks of the `ui` crate (GPUI is built: Windows).
        [command, flag] if command == "bench-check" && flag == "--ui" => bench::bench_check(true),
        // F5: trace validation + bounded exhaustive Quint verification.
        [command] if command == "quint-check" => quint::quint_check(),
        [command] if command == "trace-check" => quint::trace_check(None),
        [command, flag, model] if command == "trace-check" && flag == "--model" => {
            quint::trace_check(model.to_str())
        }
        [command] if command == "quint-verify" => quint::quint_verify(None),
        [command, flag, model] if command == "quint-verify" && flag == "--model" => {
            quint::quint_verify(model.to_str())
        }
        // F6: regression traces from the Quint models, and fresh random traces
        // replayed on the real code (manual, Linux).
        [command, rest @ ..] if command == "replay-extract" => replay::extract_cli(rest),
        [command, rest @ ..] if command == "replay-fresh" => replay::fresh_cli(rest),
        _ => {
            eprintln!(
                "Usage: cargo xtask check [--core] | cargo xtask fixtures | cargo xtask package-windows | cargo xtask bench-check [--ui] | cargo xtask quint-check | cargo xtask trace-check [--model <name>] | cargo xtask quint-verify [--model <name>] | cargo xtask replay-extract [--model <name>] [--case <id>] | cargo xtask replay-fresh [--model <name>] [--samples <N>]"
            );
            return ExitCode::FAILURE;
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xtask: {error}");
            ExitCode::FAILURE
        }
    }
}

/// fmt, clippy and tests for the workspace. UI crates are skipped on a
/// headless Linux machine, or everywhere when `core_only` is set.
fn check(core_only: bool) -> Result<(), String> {
    let lock_path = env::temp_dir().join("invoke-git-check.lock");
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|error| format!("open check lock {} failed: {error}", lock_path.display()))?;
    eprintln!("xtask: acquiring check lock {}", lock_path.display());
    lock.lock()
        .map_err(|error| format!("acquire check lock failed: {error}"))?;

    let headless_linux = cfg!(target_os = "linux")
        && ["DISPLAY", "WAYLAND_DISPLAY"]
            .iter()
            .all(|name| env::var_os(name).is_none_or(|value| value.is_empty()));
    let sccache = Command::new("sccache")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    let cargo = || {
        let mut command =
            Command::new(env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo")));
        command.current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join(".."));
        if headless_linux && env::var_os("CARGO_BUILD_JOBS").is_none() {
            command.env("CARGO_BUILD_JOBS", "2");
        }
        if sccache {
            command.env("RUSTC_WRAPPER", "sccache");
        } else if env::var_os("RUSTC_WRAPPER").is_some_and(|wrapper| wrapper == "sccache") {
            command.env_remove("RUSTC_WRAPPER");
        }
        command
    };

    let output = cargo()
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| format!("cargo metadata failed: {error}"))?;
    if !output.status.success() {
        return Err(format!("cargo metadata failed: {}", output.status));
    }
    let json = std::str::from_utf8(&output.stdout)
        .map_err(|error| format!("workspace package discovery failed: {error}"))?;
    let packages = metadata::package_names(json)
        .ok_or("workspace package discovery failed: invalid Cargo metadata")?;

    let skip_ui = core_only || headless_linux;
    if skip_ui {
        eprintln!("xtask: core only, skipping {}", UI_PACKAGES.join(", "));
    }
    let excluded = |package: &str| skip_ui && UI_PACKAGES.contains(&package);
    let mut fmt = cargo();
    fmt.arg("fmt");
    let mut workspace = vec!["--workspace"];
    for package in &packages {
        if excluded(package) {
            workspace.extend(["--exclude", package]);
        } else {
            fmt.args(["-p", package]);
        }
    }
    run("cargo fmt", fmt.arg("--check"))?;
    run(
        "cargo clippy",
        cargo()
            .arg("clippy")
            .args(&workspace)
            .args(["--all-targets", "--", "-D", "warnings"]),
    )?;
    run("cargo test", cargo().arg("test").args(&workspace))?;
    quint::check_app_no_trace_probe(&Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))?;

    if cfg!(windows) && !core_only {
        let mut ui_check = cargo();
        ui_check.arg("check");
        let mut found = false;
        for package in ["ui", "app"] {
            if packages.contains(&package) {
                ui_check.args(["-p", package]);
                found = true;
            }
        }
        if found {
            run("cargo check (Windows UI)", &mut ui_check)?;
        } else {
            eprintln!("xtask: Windows UI check skipped (ui and app are not workspace members)");
        }
    }
    Ok(())
}

/// Writes the Phase 0 diff fixtures into the gitignored `fixtures/diff/`.
fn write_fixtures() -> Result<(), String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("fixtures")
        .join("diff");
    fs::create_dir_all(&dir)
        .map_err(|error| format!("create {} failed: {error}", dir.display()))?;
    let generated = fixtures::generate();
    for (name, lines) in [("old.rs", &generated.old), ("new.rs", &generated.new)] {
        let path = dir.join(name);
        // LF endings on every platform, so both files match byte for byte.
        let mut text = lines.join("\n");
        text.push('\n');
        fs::write(&path, text)
            .map_err(|error| format!("write {} failed: {error}", path.display()))?;
        eprintln!("xtask: wrote {} ({} lines)", path.display(), lines.len());
    }
    eprintln!(
        "xtask: {} lines modified, {} deleted, {} inserted ({} changed)",
        generated.modified,
        generated.deleted,
        generated.inserted,
        generated.modified + generated.deleted + generated.inserted
    );
    Ok(())
}

fn run(step: &str, command: &mut Command) -> Result<(), String> {
    eprintln!("xtask: {step}");
    let status = command
        .status()
        .map_err(|error| format!("{step} failed: {error}"))?;
    if !status.success() {
        return Err(format!("{step} failed: {status}"));
    }
    Ok(())
}
