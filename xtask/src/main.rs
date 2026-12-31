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

/// Packages whose integration tests start many git processes and take minutes,
/// cheapest first. `check --quick` leaves them out and the full check runs them
/// last. Every other package's tests belong to the quick path.
const SLOW_TEST_PACKAGES: [&str; 2] = ["shell", "harness"];

fn main() -> ExitCode {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    let result = match args.as_slice() {
        // `--core`: skip the GPUI crates everywhere (Linux and macOS CI).
        // `--quick`: stop before the slow test suites.
        [command, flags @ ..]
            if command == "check" && flags.iter().all(|f| f == "--core" || f == "--quick") =>
        {
            let has = |name: &str| flags.iter().any(|flag| flag == name);
            check(has("--core"), has("--quick"))
        }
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
                "Usage: cargo xtask check [--quick] [--core] | cargo xtask fixtures | cargo xtask package-windows | cargo xtask bench-check [--ui] | cargo xtask quint-check | cargo xtask trace-check [--model <name>] | cargo xtask quint-verify [--model <name>] | cargo xtask replay-extract [--model <name>] [--case <id>] | cargo xtask replay-fresh [--model <name>] [--samples <N>]"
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
/// headless Linux machine, or everywhere when `core_only` is set. Steps run
/// cheapest first and the first failure stops the check; `quick` ends it after
/// the fast tests.
fn check(core_only: bool, quick: bool) -> Result<(), String> {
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
    let packages = metadata::packages(json)
        .ok_or("workspace package discovery failed: invalid Cargo metadata")?;

    let skip_ui = core_only || headless_linux;
    if skip_ui {
        eprintln!("xtask: core only, skipping {}", UI_PACKAGES.join(", "));
    }
    let excluded = |package: &str| skip_ui && UI_PACKAGES.contains(&package);
    let mut fmt = cargo();
    fmt.arg("fmt");
    let mut workspace = vec!["--workspace"];
    for package in packages.iter().map(|package| package.name) {
        if excluded(package) {
            workspace.extend(["--exclude", package]);
        } else {
            fmt.args(["-p", package]);
        }
    }
    run("cargo fmt", fmt.arg("--check"))?;
    quint::check_app_no_trace_probe(&Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))?;
    run(
        "cargo clippy",
        cargo()
            .arg("clippy")
            .args(&workspace)
            .args(["--all-targets", "--", "-D", "warnings"]),
    )?;
    if cfg!(windows) && !core_only && !quick {
        let mut ui_check = cargo();
        ui_check.arg("check");
        let mut found = false;
        for package in ["ui", "app"] {
            if packages.iter().any(|p| p.name == package) {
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

    // Every step selects the same packages, so features (and builds) are shared.
    // Together the steps below cover what a plain `cargo test` does.
    let test = |args: &[&str]| {
        let mut command = cargo();
        command.arg("test").args(&workspace).args(args);
        command
    };
    let [fast, slow @ ..] = test_groups(&packages, excluded);
    run(
        "cargo test (fast tests)",
        test(&["--lib", "--bins"]).args(test_flags(&fast)),
    )?;
    if quick {
        eprintln!(
            "xtask: quick check passed; not run: the {} integration tests, examples, doctests and the Windows UI check (run the full check before handover)",
            SLOW_TEST_PACKAGES.join(" and ")
        );
        return Ok(());
    }
    run(
        "cargo build (examples)",
        cargo().arg("build").args(&workspace).arg("--examples"),
    )?;
    run("cargo test (doctests)", &mut test(&["--doc"]))?;
    for (package, tests) in SLOW_TEST_PACKAGES.iter().zip(&slow) {
        // No `--test` flag would mean "test everything".
        if !tests.is_empty() {
            run(
                &format!("cargo test ({package} integration tests)"),
                test(&[]).args(test_flags(tests)),
            )?;
        }
    }
    Ok(())
}

/// Integration test names split into the fast group and one group per
/// `SLOW_TEST_PACKAGES` entry. `--test <name>` matches the name in every
/// package, so a name shared between groups is run once, by the first.
fn test_groups<'a>(
    packages: &[metadata::Package<'a>],
    excluded: impl Fn(&str) -> bool,
) -> [Vec<&'a str>; 1 + SLOW_TEST_PACKAGES.len()] {
    let mut seen = Vec::new();
    std::array::from_fn(|group| {
        let mut names = Vec::new();
        for package in packages.iter().filter(|package| !excluded(package.name)) {
            let slow = SLOW_TEST_PACKAGES.iter().position(|p| *p == package.name);
            if slow.map_or(0, |index| index + 1) == group {
                for name in &package.tests {
                    if !seen.contains(name) {
                        seen.push(*name);
                        names.push(*name);
                    }
                }
            }
        }
        names
    })
}

fn test_flags<'a>(names: &'a [&'a str]) -> impl Iterator<Item = &'a str> {
    names.iter().flat_map(|name| ["--test", name])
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use proptest::prelude::*;
    use proptest::sample::{select, subsequence};

    use super::*;

    const NAMES: [&str; 6] = ["core", "harness", "diff", "ui", "shell", "app"];

    /// Some of `NAMES` in any order, each with up to five tests from a pool
    /// small enough that names repeat within and across packages, plus the
    /// names of the excluded packages.
    fn workspace() -> impl Strategy<Value = (Vec<metadata::Package<'static>>, Vec<&'static str>)> {
        let tests = proptest::collection::vec(select(&["a", "b", "c", "d", "e", "f"][..]), 0..=5);
        let packages = subsequence(NAMES.to_vec(), 0..=NAMES.len())
            .prop_shuffle()
            .prop_flat_map(move |names| {
                let tests = proptest::collection::vec(tests.clone(), names.len());
                (Just(names), tests)
            })
            .prop_map(|(names, tests)| {
                let packages = names.into_iter().zip(tests);
                packages
                    .map(|(name, tests)| metadata::Package { name, tests })
                    .collect()
            });
        (packages, subsequence(NAMES.to_vec(), 0..=NAMES.len()))
    }

    fn group_of(package: &str) -> usize {
        match package {
            "shell" => 1,
            "harness" => 2,
            _ => 0,
        }
    }

    proptest! {
        /// Nothing is lost or run twice: every name of a selected package is
        /// in exactly one group.
        #[test]
        fn every_selected_test_is_in_exactly_one_group((packages, excluded) in workspace()) {
            let groups = test_groups(&packages, |name| excluded.contains(&name));
            for package in packages.iter().filter(|p| !excluded.contains(&p.name)) {
                for test in &package.tests {
                    let count = groups.iter().flatten().filter(|name| *name == test).count();
                    prop_assert_eq!(count, 1, "{} of {}", test, package.name);
                }
            }
        }

        /// Nothing appears that no selected package has: neither names of
        /// excluded packages only, nor names that were not in the input.
        #[test]
        fn only_tests_of_selected_packages_appear((packages, excluded) in workspace()) {
            let selected: BTreeSet<_> = packages
                .iter()
                .filter(|p| !excluded.contains(&p.name))
                .flat_map(|p| p.tests.iter().copied())
                .collect();
            for name in test_groups(&packages, |name| excluded.contains(&name)).iter().flatten() {
                prop_assert!(selected.contains(name), "{} was not selected", name);
            }
        }

        /// A test runs in the first group that has a package with that name,
        /// so a slow package's test leaves its own group only for an earlier
        /// one (where `--test <name>` runs it too).
        #[test]
        fn a_test_is_in_the_earliest_group_that_has_it((packages, excluded) in workspace()) {
            let groups = test_groups(&packages, |name| excluded.contains(&name));
            for (index, group) in groups.iter().enumerate() {
                for name in group {
                    let earliest = packages
                        .iter()
                        .filter(|p| !excluded.contains(&p.name) && p.tests.contains(name))
                        .map(|p| group_of(p.name))
                        .min();
                    prop_assert_eq!(Some(index), earliest, "{}", name);
                }
            }
        }
    }

    #[test]
    fn every_test_target_of_a_selected_package_lands_in_exactly_one_group() {
        let package = |name, tests: &[&'static str]| metadata::Package {
            name,
            tests: tests.to_vec(),
        };
        let packages = [
            package("core", &["props", "shared"]),
            package("harness", &["model_based"]),
            package("shell", &["staging", "shared"]),
            package("ui", &["view"]),
        ];
        assert_eq!(
            test_groups(&packages, |name| name == "ui"),
            [
                vec!["props", "shared"],
                vec!["staging"],
                vec!["model_based"]
            ]
        );
    }
}
