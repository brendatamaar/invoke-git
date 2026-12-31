//! F5 Quint checks (`cargo xtask quint-check`, `trace-check`, `quint-verify`).
//!
//! - `trace-check`: generates abstract NDJSON traces from sequence-level
//!   conformance tests in `crates/harness`, compiles each Quint model to TLA+
//!   (`quint compile --target tlaplus`), and validates the whole batch per
//!   model in a single TLC 1.8.0 JVM run (`-workers 1 -deadlock`).
//! - `quint-verify`: runs bounded exhaustive `quint verify` (Apalache 0.47.2,
//!   OpenJDK 17) sequentially across all CI models in `specs/quint/`.
//! - `quint-check`: runs `trace-check` followed by `quint-verify`.
//!
//! Both commands acquire an exclusive lock file because Quint's Apalache
//! server binds port `8822` and cannot run concurrently on the same machine.
//! Non-Linux platforms print `SKIPPED` unless `INVOKE_TRACE=required`.

use std::env;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

const QUINT_VERSION: &str = "0.25.1";
const APALACHE_VERSION: &str = "0.47.2";
const APALACHE_JAR_SHA256: &str =
    "1b8b509aa52bc75ebc125e22227574742daeb20db569e54878c8c007e7229805";
/// Thread stack of the Apalache JVM. The recursive passes of Apalache overflow
/// the 1 MB default on `rebase_flow.qnt`, and Quint then reports only
/// `13 INTERNAL`. 2 MB is enough today; the rest is headroom.
const APALACHE_THREAD_STACK: &str = "-Xss16m";

const TLC_JAR_NAME: &str = "tla2tools-1.8.0-ee917f6.jar";
const TLC_JAR_URL: &str = "https://github.com/brendatamaar/invoke-git/releases/download/tools-tlc-ee917f6/tla2tools-1.8.0-ee917f6.jar";
const TLC_JAR_SHA256: &str = "28db9aefb82351b746c3d87cfab58a9c82ae704ebcc9ee7544b79e68462d6f1b";

const CM_JAR_NAME: &str = "CommunityModules-deps-202611060952.jar";
const CM_JAR_URL: &str = "https://github.com/brendatamaar/invoke-git/releases/download/tools-tlc-ee917f6/CommunityModules-deps-202611060952.jar";
const CM_JAR_SHA256: &str = "a3b27c40f1fb5085f30c6ead37e918457f8cfc62c1e50a1dc668ef592ad2b5fb";

const APALACHE_STD_MODULES: [&str; 4] = [
    "tla2sany/StandardModules/Apalache.tla",
    "tla2sany/StandardModules/Variants.tla",
    "tla2sany/StandardModules/__apalache_folds.tla",
    "tla2sany/StandardModules/__apalache_internal.tla",
];

/// A trace-validated Quint model and its TLA+ trace wrapper.
#[derive(Clone, Copy, Debug)]
struct TraceTarget {
    /// Subdirectory name under `INVOKE_TRACE_DIR`.
    name: &'static str,
    /// Path to `.qnt` relative to repo root.
    model_rel: &'static str,
    /// TLA+ module name emitted by `quint compile --target tlaplus`.
    tla_module: &'static str,
    /// Wrapper module stem in `specs/quint/trace/` (`.tla` and `.cfg`).
    wrapper: &'static str,
}

/// A CI Quint model verified with `quint verify` (Apalache).
#[derive(Clone, Copy, Debug)]
struct VerifyTarget {
    name: &'static str,
    model_rel: &'static str,
    invariant: &'static str,
    max_steps: u32,
}

const TRACE_TARGETS: [TraceTarget; 5] = [
    TraceTarget {
        name: "refresh_vs_user",
        model_rel: "specs/quint/refresh_vs_user.qnt",
        tla_module: "refresh_vs_user",
        wrapper: "RefreshTrace",
    },
    TraceTarget {
        name: "fetch_vs_local",
        model_rel: "specs/quint/fetch_vs_local.qnt",
        tla_module: "fetch_vs_local",
        wrapper: "FetchTrace",
    },
    TraceTarget {
        name: "cancel",
        model_rel: "specs/quint/cancel.qnt",
        tla_module: "cancel",
        wrapper: "CancelTrace",
    },
    TraceTarget {
        name: "rebase_flow",
        model_rel: "specs/quint/rebase_flow.qnt",
        tla_module: "rebase_flow",
        wrapper: "RebaseFlowTrace",
    },
    TraceTarget {
        name: "notices_core",
        model_rel: "specs/quint/notices_core.qnt",
        tla_module: "notices_core",
        wrapper: "NoticesCoreTrace",
    },
];

const VERIFY_TARGETS: [VerifyTarget; 6] = [
    VerifyTarget {
        name: "refresh_vs_user",
        model_rel: "specs/quint/refresh_vs_user.qnt",
        invariant: "allInvariants",
        max_steps: 2,
    },
    VerifyTarget {
        name: "fetch_vs_local",
        model_rel: "specs/quint/fetch_vs_local.qnt",
        invariant: "allInvariants",
        max_steps: 10,
    },
    VerifyTarget {
        name: "cancel",
        model_rel: "specs/quint/cancel.qnt",
        invariant: "allInvariants",
        max_steps: 10,
    },
    VerifyTarget {
        name: "rebase_flow",
        model_rel: "specs/quint/rebase_flow.qnt",
        invariant: "allInvariants",
        max_steps: 3,
    },
    VerifyTarget {
        name: "notices_core",
        model_rel: "specs/quint/notices_core.qnt",
        invariant: "allInvariants",
        max_steps: 6,
    },
    VerifyTarget {
        name: "notices",
        model_rel: "specs/quint/notices.qnt",
        invariant: "allInvariants",
        max_steps: 6,
    },
];

/// Runs `trace-check` followed by `quint-verify`.
pub fn quint_check() -> Result<(), String> {
    trace_check(None)?;
    quint_verify(None)?;
    Ok(())
}

/// Generates traces from `crates/harness` and validates every model batch with TLC.
pub fn trace_check(only_model: Option<&str>) -> Result<(), String> {
    if !check_linux_or_skip("trace-check")? {
        return Ok(());
    }
    let _lock = acquire_quint_lock()?;
    let root = repo_root();
    let tools = resolve_tools(true)?;

    let targets: Vec<TraceTarget> = select_trace_targets(only_model)?;

    let keep_traces = env::var_os("INVOKE_TRACE_KEEP").is_some_and(|v| v == "1");
    let reuse_dir = env::var_os("INVOKE_TRACE_REUSE")
        .is_some_and(|v| v == "1")
        .then(|| env::var_os("INVOKE_TRACE_DIR").map(PathBuf::from))
        .flatten();

    let (trace_dir, cleanup_traces) = match reuse_dir {
        Some(dir) => {
            eprintln!(
                "xtask: trace-check reusing existing traces in {}",
                dir.display()
            );
            (dir, false)
        }
        None => {
            let dir = env::temp_dir().join(format!("invoke-git-traces-{}", std::process::id()));
            if dir.exists() {
                let _ = fs::remove_dir_all(&dir);
            }
            fs::create_dir_all(&dir)
                .map_err(|e| format!("create trace dir {} failed: {e}", dir.display()))?;
            generate_traces(&root, &dir)?;
            (dir, !keep_traces)
        }
    };

    let result = (|| -> Result<(), String> {
        let mut total_traces = 0usize;
        let mut failures = Vec::new();

        for target in &targets {
            let model_trace_dir = trace_dir.join(target.name);
            let files = collect_ndjson(&model_trace_dir)?;
            if files.is_empty() {
                return Err(format!(
                    "model `{}` produced 0 traces in {}",
                    target.name,
                    model_trace_dir.display()
                ));
            }
            let report = validate_model(&root, &tools, *target, &files)?;
            total_traces += report.total;
            eprintln!(
                "xtask: trace-check {:<16} {}/{} accepted (compile {:.1}s, tlc {:.1}s)",
                target.name, report.accepted, report.total, report.compile_secs, report.tlc_secs
            );
            if !report.rejected.is_empty() {
                for line in &report.rejected {
                    eprintln!("  {line}");
                }
                failures.push(format!(
                    "{}: {}/{} rejected",
                    target.name,
                    report.rejected.len(),
                    report.total
                ));
            }
        }

        if !failures.is_empty() {
            return Err(format!("trace validation failed ({})", failures.join(", ")));
        }
        eprintln!(
            "xtask: trace-check passed ({total_traces} traces across {} models)",
            targets.len()
        );
        Ok(())
    })();

    if cleanup_traces {
        let _ = fs::remove_dir_all(&trace_dir);
    } else if keep_traces {
        eprintln!("xtask: kept traces in {}", trace_dir.display());
    }
    result
}

/// Runs `quint verify` sequentially for every CI model in `specs/quint/`.
pub fn quint_verify(only_model: Option<&str>) -> Result<(), String> {
    if !check_linux_or_skip("quint-verify")? {
        return Ok(());
    }
    let _lock = acquire_quint_lock()?;
    let root = repo_root();
    let tools = resolve_tools(false)?;

    let targets: Vec<VerifyTarget> = match only_model {
        None => VERIFY_TARGETS.to_vec(),
        Some(name) => {
            let matched: Vec<_> = VERIFY_TARGETS
                .iter()
                .copied()
                .filter(|t| t.name == name)
                .collect();
            if matched.is_empty() {
                return Err(format!("unknown quint-verify model `{name}`"));
            }
            matched
        }
    };

    for target in &targets {
        let model_path = root.join(target.model_rel);
        if !model_path.is_file() {
            return Err(format!("missing Quint model {}", model_path.display()));
        }
        eprintln!(
            "xtask: quint-verify {} (invariant={}, max-steps={})",
            target.name, target.invariant, target.max_steps
        );
        let t0 = Instant::now();
        let status = Command::new("timeout")
            .args([
                "1800",
                &tools.quint.to_string_lossy(),
                "verify",
                "--apalache-version",
                APALACHE_VERSION,
                "--invariant",
                target.invariant,
                "--max-steps",
                &target.max_steps.to_string(),
                &model_path.to_string_lossy(),
            ])
            .current_dir(&root)
            .env("PATH", &tools.path_env)
            .env("JVM_ARGS", apalache_jvm_args(env::var_os("JVM_ARGS")))
            .status()
            .map_err(|e| format!("run quint verify for {} failed: {e}", target.name))?;
        let secs = t0.elapsed().as_secs_f64();
        if !status.success() {
            return Err(format!(
                "quint verify failed for {} after {secs:.1}s ({status})",
                target.name
            ));
        }
        eprintln!("xtask: quint-verify {:<16} OK ({secs:.1}s)", target.name);
    }
    eprintln!("xtask: quint-verify passed ({} models)", targets.len());
    Ok(())
}

/// Guards that `crates/app` never pulls in the opt-in `shell/trace-probe` feature.
pub fn check_app_no_trace_probe(root: &Path) -> Result<(), String> {
    eprintln!("xtask: checking cargo tree -p app -e features (no trace-probe)");
    let cargo = env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    let output = Command::new(cargo)
        .args(["tree", "-p", "app", "-e", "features"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("cargo tree -p app -e features failed: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo tree -p app -e features failed: {}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    if stdout.contains("trace-probe") {
        return Err(
            "feature `trace-probe` leaked into `crates/app`! Check Cargo.toml dependencies.".into(),
        );
    }
    Ok(())
}

// ---- internals --------------------------------------------------------------

fn select_trace_targets(only_model: Option<&str>) -> Result<Vec<TraceTarget>, String> {
    match only_model {
        None => Ok(TRACE_TARGETS.to_vec()),
        Some(name) => {
            let matched: Vec<_> = TRACE_TARGETS
                .iter()
                .copied()
                .filter(|t| t.name == name)
                .collect();
            if matched.is_empty() {
                return Err(format!("unknown trace-check model `{name}`"));
            }
            Ok(matched)
        }
    }
}

pub(crate) fn check_linux_or_skip(name: &str) -> Result<bool, String> {
    if cfg!(target_os = "linux") {
        return Ok(true);
    }
    let required = env::var("INVOKE_TRACE")
        .map(|v| v.eq_ignore_ascii_case("required"))
        .unwrap_or(false);
    if required {
        Err(format!(
            "{name} requires Linux (INVOKE_TRACE=required is set)"
        ))
    } else {
        eprintln!("SKIPPED: {name} (runs on Linux only; set INVOKE_TRACE=required to fail)");
        Ok(false)
    }
}

pub(crate) fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .canonicalize()
        .unwrap_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))
}

fn acquire_quint_lock() -> Result<File, String> {
    let lock_path = env::temp_dir().join("invoke-git-quint.lock");
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|e| format!("open quint lock {} failed: {e}", lock_path.display()))?;
    eprintln!("xtask: acquiring quint lock {}", lock_path.display());
    lock.lock()
        .map_err(|e| format!("acquire quint lock failed: {e}"))?;
    Ok(lock)
}

struct Tools {
    quint: PathBuf,
    path_env: OsString,
    apalache_jar: PathBuf,
    tla2tools_jar: Option<PathBuf>,
    cm_jar: Option<PathBuf>,
}

fn resolve_tools(need_tlc: bool) -> Result<Tools, String> {
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or("HOME environment variable is not set")?;

    let (quint, path_env) = find_quint(&home)?;
    check_quint_version(&quint, &path_env)?;
    check_java_17()?;

    let apalache_jar = home
        .join(".quint")
        .join(format!("apalache-dist-{APALACHE_VERSION}"))
        .join("apalache/lib/apalache.jar");
    if !apalache_jar.is_file() {
        return Err(format!(
            "missing {} (run `quint verify` once or install Apalache {APALACHE_VERSION})",
            apalache_jar.display()
        ));
    }
    verify_sha256(&apalache_jar, APALACHE_JAR_SHA256)?;

    let (tla2tools_jar, cm_jar) = if need_tlc {
        let tools_dir = env::var_os("F5_TOOLS")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".cache/invoke-git/f5-tools"));
        let spike_cache = home.join(".cache/f5-trace-spike");
        let tlc = ensure_jar(
            &tools_dir.join(TLC_JAR_NAME),
            &[spike_cache.join("tla2tools-1.8.0-20261206.jar")],
            TLC_JAR_URL,
            TLC_JAR_SHA256,
        )?;
        let cm = ensure_jar(
            &tools_dir.join(CM_JAR_NAME),
            &[spike_cache.join(CM_JAR_NAME)],
            CM_JAR_URL,
            CM_JAR_SHA256,
        )?;
        (Some(tlc), Some(cm))
    } else {
        (None, None)
    };

    Ok(Tools {
        quint,
        path_env,
        apalache_jar,
        tla2tools_jar,
        cm_jar,
    })
}

pub(crate) fn find_quint(home: &Path) -> Result<(PathBuf, OsString), String> {
    let current_path = env::var_os("PATH").unwrap_or_default();
    let extra_bin = home.join(".local/node22/bin");
    let mut dirs: Vec<PathBuf> = env::split_paths(&current_path).collect();
    if extra_bin.is_dir() && !dirs.iter().any(|d| d == &extra_bin) {
        dirs.insert(0, extra_bin);
    }
    let path_env = env::join_paths(&dirs).map_err(|e| format!("join PATH failed: {e}"))?;
    for dir in &dirs {
        let candidate = dir.join("quint");
        if candidate.is_file() {
            return Ok((candidate, path_env));
        }
    }
    Err(format!(
        "quint {QUINT_VERSION} not found on PATH or ~/.local/node22/bin"
    ))
}

pub(crate) fn check_quint_version(quint: &Path, path_env: &OsString) -> Result<(), String> {
    let out = Command::new(quint)
        .arg("--version")
        .env("PATH", path_env)
        .output()
        .map_err(|e| format!("run `quint --version` failed: {e}"))?;
    if !out.status.success() {
        return Err(format!("`quint --version` failed: {}", out.status));
    }
    let ver = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if ver != QUINT_VERSION {
        return Err(format!(
            "expected quint {QUINT_VERSION}, found `{ver}` ({})",
            quint.display()
        ));
    }
    Ok(())
}

/// `JVM_ARGS` for the Apalache server that Quint starts. Only the `apalache-mc`
/// launcher reads it, so other JVMs (TLC) keep their defaults. The caller's own
/// arguments come last: of two stack sizes (`-Xss` or `-XX:ThreadStackSize=`)
/// the JVM uses the later one.
fn apalache_jvm_args(inherited: Option<OsString>) -> OsString {
    let mut args = OsString::from(APALACHE_THREAD_STACK);
    if let Some(inherited) = inherited.filter(|inherited| !inherited.is_empty()) {
        args.push(" ");
        args.push(inherited);
    }
    args
}

fn check_java_17() -> Result<(), String> {
    let out = Command::new("java")
        .arg("-version")
        .output()
        .map_err(|e| format!("run `java -version` failed: {e}"))?;
    if !out.status.success() {
        return Err(format!("`java -version` failed: {}", out.status));
    }
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if !text.contains("\"17.") {
        return Err(format!("expected OpenJDK 17, got:\n{text}"));
    }
    Ok(())
}

fn ensure_jar(
    dest: &Path,
    legacy_candidates: &[PathBuf],
    url: &str,
    expected_sha: &str,
) -> Result<PathBuf, String> {
    if dest.is_file() {
        verify_sha256(dest, expected_sha)?;
        return Ok(dest.to_path_buf());
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("create {} failed: {e}", parent.display()))?;
    }
    for candidate in legacy_candidates {
        if candidate.is_file() && verify_sha256(candidate, expected_sha).is_ok() {
            fs::copy(candidate, dest).map_err(|e| {
                format!(
                    "copy cached {} -> {} failed: {e}",
                    candidate.display(),
                    dest.display()
                )
            })?;
            verify_sha256(dest, expected_sha)?;
            return Ok(dest.to_path_buf());
        }
    }
    eprintln!("xtask: downloading {url}");
    let part = dest.with_extension("jar.part");
    let status = Command::new("timeout")
        .args(["120", "curl", "-fsSL", "-o"])
        .arg(&part)
        .arg(url)
        .status()
        .map_err(|e| format!("curl {url} failed: {e}"))?;
    if !status.success() {
        let _ = fs::remove_file(&part);
        return Err(format!("download failed ({status}): {url}"));
    }
    if let Err(err) = verify_sha256(&part, expected_sha) {
        let _ = fs::remove_file(&part);
        return Err(err);
    }
    fs::rename(&part, dest).map_err(|e| {
        format!(
            "rename {} -> {} failed: {e}",
            part.display(),
            dest.display()
        )
    })?;
    Ok(dest.to_path_buf())
}

fn verify_sha256(path: &Path, expected: &str) -> Result<(), String> {
    let out = Command::new("sha256sum")
        .arg(path)
        .output()
        .map_err(|e| format!("sha256sum {} failed: {e}", path.display()))?;
    if !out.status.success() {
        return Err(format!(
            "sha256sum {} failed: {}",
            path.display(),
            out.status
        ));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let actual = stdout.split_whitespace().next().unwrap_or("");
    if actual != expected {
        return Err(format!(
            "SHA-256 mismatch for {}: expected {expected}, got {actual}",
            path.display()
        ));
    }
    Ok(())
}

fn generate_traces(root: &Path, trace_dir: &Path) -> Result<(), String> {
    eprintln!(
        "xtask: generating traces via `crates/harness` into {}",
        trace_dir.display()
    );
    let cargo = env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    let mut cmd = Command::new(cargo);
    cmd.current_dir(root)
        .args([
            "test",
            "-p",
            "harness",
            "--test",
            "model_based",
            "--test",
            "decision_conformance",
            "--test",
            "trace_conformance",
            "--test",
            "trace_empty_continue",
        ])
        .env("INVOKE_TRACE_DIR", trace_dir);
    if env::var_os("CARGO_BUILD_JOBS").is_none() {
        cmd.env("CARGO_BUILD_JOBS", "2");
    }
    let sccache = Command::new("sccache")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if sccache {
        cmd.env("RUSTC_WRAPPER", "sccache");
    }
    let status = cmd
        .status()
        .map_err(|e| format!("run trace-generating tests failed: {e}"))?;
    if !status.success() {
        return Err(format!("trace-generating tests failed: {status}"));
    }
    Ok(())
}

fn collect_ndjson(dir: &Path) -> Result<Vec<PathBuf>, String> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("read {} failed: {e}", dir.display()))? {
        let entry = entry.map_err(|e| format!("read dir entry failed: {e}"))?;
        let path = entry.path();
        if path.is_file() && path.extension().is_some_and(|ext| ext == "ndjson") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn build_traces_json(files: &[PathBuf], out_path: &Path) -> Result<(), String> {
    let file =
        File::create(out_path).map_err(|e| format!("create {} failed: {e}", out_path.display()))?;
    let mut w = BufWriter::new(file);
    w.write_all(b"[")
        .map_err(|e| format!("write traces.json failed: {e}"))?;
    for (ti, path) in files.iter().enumerate() {
        if ti > 0 {
            w.write_all(b",\n")
                .map_err(|e| format!("write traces.json failed: {e}"))?;
        }
        let text =
            fs::read_to_string(path).map_err(|e| format!("read {} failed: {e}", path.display()))?;
        w.write_all(b"[")
            .map_err(|e| format!("write traces.json failed: {e}"))?;
        let mut count = 0usize;
        for (li, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            if !line.starts_with('{') || !line.ends_with('}') {
                return Err(format!(
                    "malformed NDJSON line in {}:{}: {line}",
                    path.display(),
                    li + 1
                ));
            }
            if count > 0 {
                w.write_all(b",")
                    .map_err(|e| format!("write traces.json failed: {e}"))?;
            }
            w.write_all(line.as_bytes())
                .map_err(|e| format!("write traces.json failed: {e}"))?;
            count += 1;
        }
        if count == 0 {
            return Err(format!("empty trace file {}", path.display()));
        }
        w.write_all(b"]")
            .map_err(|e| format!("write traces.json failed: {e}"))?;
    }
    w.write_all(b"]\n")
        .map_err(|e| format!("write traces.json failed: {e}"))?;
    w.flush()
        .map_err(|e| format!("flush traces.json failed: {e}"))?;
    Ok(())
}

struct ModelReport {
    total: usize,
    accepted: usize,
    rejected: Vec<String>,
    compile_secs: f64,
    tlc_secs: f64,
}

fn validate_model(
    root: &Path,
    tools: &Tools,
    target: TraceTarget,
    files: &[PathBuf],
) -> Result<ModelReport, String> {
    let model_src = root.join(target.model_rel);
    if !model_src.is_file() {
        return Err(format!("missing Quint model {}", model_src.display()));
    }
    let trace_spec_dir = root.join("specs/quint/trace");
    let wrapper_tla = trace_spec_dir.join(format!("{}.tla", target.wrapper));
    let wrapper_cfg = trace_spec_dir.join(format!("{}.cfg", target.wrapper));
    for path in [&wrapper_tla, &wrapper_cfg] {
        if !path.is_file() {
            return Err(format!("missing TLA+ trace wrapper {}", path.display()));
        }
    }

    let build_dir = env::temp_dir().join(format!(
        "invoke-git-tlc-{}-{}",
        target.name,
        std::process::id()
    ));
    if build_dir.exists() {
        let _ = fs::remove_dir_all(&build_dir);
    }
    fs::create_dir_all(&build_dir)
        .map_err(|e| format!("create {} failed: {e}", build_dir.display()))?;

    let result = (|| -> Result<ModelReport, String> {
        let model_copy = build_dir.join(model_src.file_name().ok_or("model path has no filename")?);
        fs::copy(&model_src, &model_copy).map_err(|e| {
            format!(
                "copy {} -> {} failed: {e}",
                model_src.display(),
                model_copy.display()
            )
        })?;

        // 1. Compile Quint -> TLA+.
        let t0 = Instant::now();
        let compile_out = Command::new("timeout")
            .args([
                "300",
                &tools.quint.to_string_lossy(),
                "compile",
                "--target",
                "tlaplus",
                &model_copy.to_string_lossy(),
            ])
            .current_dir(&build_dir)
            .env("PATH", &tools.path_env)
            .env("JVM_ARGS", apalache_jvm_args(env::var_os("JVM_ARGS")))
            .output()
            .map_err(|e| format!("quint compile for {} failed: {e}", target.name))?;
        let compile_secs = t0.elapsed().as_secs_f64();
        if !compile_out.status.success() {
            return Err(format!(
                "quint compile failed for {} ({}):\n{}",
                target.name,
                compile_out.status,
                String::from_utf8_lossy(&compile_out.stderr)
            ));
        }
        let compiled_tla = build_dir.join(format!("{}.tla", target.tla_module));
        fs::write(&compiled_tla, &compile_out.stdout)
            .map_err(|e| format!("write {} failed: {e}", compiled_tla.display()))?;

        // 2. Extract Apalache TLA+ helper modules from the pinned apalache.jar.
        let mut unzip = Command::new("unzip");
        unzip
            .args(["-q", "-j", "-o"])
            .arg(&tools.apalache_jar)
            .arg("-d")
            .arg(&build_dir)
            .args(APALACHE_STD_MODULES);
        let unzip_status = unzip
            .status()
            .map_err(|e| format!("extract Apalache modules failed: {e}"))?;
        if !unzip_status.success() {
            return Err(format!("unzip Apalache modules failed: {unzip_status}"));
        }

        // 3. Copy wrapper .tla and .cfg.
        fs::copy(
            &wrapper_tla,
            build_dir.join(format!("{}.tla", target.wrapper)),
        )
        .map_err(|e| format!("copy {} failed: {e}", wrapper_tla.display()))?;
        fs::copy(
            &wrapper_cfg,
            build_dir.join(format!("{}.cfg", target.wrapper)),
        )
        .map_err(|e| format!("copy {} failed: {e}", wrapper_cfg.display()))?;

        // 4. Assemble one batch traces.json for the model.
        let traces_json = build_dir.join("traces.json");
        build_traces_json(files, &traces_json)?;

        // 5. Run one TLC JVM over the entire batch.
        let t1 = Instant::now();
        let cp = format!(
            "{}:{}",
            tools
                .tla2tools_jar
                .as_ref()
                .expect("tla2tools jar resolved")
                .display(),
            tools.cm_jar.as_ref().expect("cm jar resolved").display()
        );
        let tlc_out = Command::new("timeout")
            .args([
                "600",
                "java",
                "-XX:+UseParallelGC",
                "-cp",
                &cp,
                "tlc2.TLC",
                "-deadlock",
                "-workers",
                "1",
                "-cleanup",
                "-config",
                &format!("{}.cfg", target.wrapper),
                target.wrapper,
            ])
            .current_dir(&build_dir)
            .env("TRACES", &traces_json)
            .output()
            .map_err(|e| format!("run TLC for {} failed: {e}", target.name))?;
        let tlc_secs = t1.elapsed().as_secs_f64();

        let log = format!(
            "{}{}",
            String::from_utf8_lossy(&tlc_out.stdout),
            String::from_utf8_lossy(&tlc_out.stderr)
        );

        let mut accepted = 0usize;
        let mut rejected = Vec::new();
        for raw in log.lines() {
            let trimmed = raw.trim();
            let Some(inner) = trimmed.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
                continue;
            };
            let Some(rest) = inner.strip_prefix("TRACE ") else {
                continue;
            };
            let mut parts = rest.splitn(2, ' ');
            let Some(idx_str) = parts.next() else {
                continue;
            };
            let Some(verdict) = parts.next() else {
                continue;
            };
            let Ok(k) = idx_str.parse::<usize>() else {
                continue;
            };
            let label = files
                .get(k.saturating_sub(1))
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| format!("trace#{k}"));
            let unescaped = verdict.replace("\\\"", "\"");
            if unescaped.starts_with("ACCEPTED") {
                accepted += 1;
            } else {
                rejected.push(format!("{label}: {unescaped}"));
            }
        }

        let code = tlc_out.status.code().unwrap_or(-1);
        match code {
            0 if rejected.is_empty() && accepted == files.len() => Ok(ModelReport {
                total: files.len(),
                accepted,
                rejected,
                compile_secs,
                tlc_secs,
            }),
            10 if !rejected.is_empty() => Ok(ModelReport {
                total: files.len(),
                accepted,
                rejected,
                compile_secs,
                tlc_secs,
            }),
            _ => Err(format!(
                "TLC error for {} (exit {code}, accepted {accepted}/{}, rejected {}):\n{log}",
                target.name,
                files.len(),
                rejected.len()
            )),
        }
    })();

    let _ = fs::remove_dir_all(&build_dir);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apalache_gets_a_larger_stack_and_the_callers_arguments_win() {
        let args = |inherited: Option<&str>| apalache_jvm_args(inherited.map(OsString::from));
        assert_eq!(args(None), "-Xss16m");
        assert_eq!(args(Some("")), "-Xss16m");
        assert_eq!(args(Some("-Xmx2g")), "-Xss16m -Xmx2g");
        // The JVM uses the last stack size it is given, in either spelling.
        for own in ["-Xss32m", "-XX:ThreadStackSize=32768"] {
            assert_eq!(args(Some(own)), format!("-Xss16m {own}").as_str());
        }
    }
}
