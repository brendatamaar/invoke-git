# Quint models

Read `specs/BRIEF.md` first. A **model** is a Quint spec of policies and interleavings; invariants of data and one-step decisions live in Bend (`specs/bend/`). The CI models and their coverage records are listed in `docs/spec/verification.md`.

## Layout

- **CI models (`specs/quint/*.qnt`):**
  - `refresh_vs_user.qnt` (Model 1) — refresh vs user writes, `IndexLock` boundary, retry ceiling, stale-lock removal, `DiscardPatch` worktree-edit collision (`P22`).
  - `fetch_vs_local.qnt` (Model 2) — fetch vs local writes, `--force-with-lease` on the last fetched snapshot (Law 10).
  - `cancel.qnt` (Model 3) — 3-step cancel, `may_kill` (`R10`), lost-race completion (`R11`, `F5-3` fixed in `P22`), undo retention (`R04`), Windows `initWindows` leftover-lock gap (`B-C5`, Law 12 prevents auto-delete; user-confirmed `RemoveStaleLockRequested` recovers).
  - `rebase_flow.qnt` (Model 4, promoted from `explore/` in `P22` per `docs/DECISIONS.md` 2026-12-08) — interactive rebase, conflict flows, `B-R3` preserved as `strict_law10NoPushWhileRebasing`.
  - `notices_core.qnt` (Model 5 core) — notice & retry queue rules (`R14`, `R23`–`R26`) at the `core::step` boundary.
  - `notices.qnt` (Model 5 full) — core + `crates/app` banner & hover lifecycle (P20 `C1`–`C4`; UI trace validation on Windows).
- **Trace validation wrappers (`specs/quint/trace/`):** 1:1 TLA+ wrappers (`RefreshTrace`, `FetchTrace`, `CancelTrace`, `RebaseFlowTrace`, `NoticesCoreTrace` `.tla` + `.cfg`) mapping each NDJSON trace label to exactly one model action (`OTHER -> FALSE`). `RefreshTrace.tla` uses a bisimulation-preserving `VIEW TraceView` (dropping ghost/invariant-only fields, derived `vers`/`heads`, `step`-only bounds, and `quiescent`-only `watch`) so multi-hundred-step traces finish in seconds; `CancelTrace.tla` allows a bounded unobserved-git closure (`gitStep`/`gitFails`/`gitDies`) between observed core/shell steps.
- **Model-to-code replay (`specs/quint/replay/`):** 5 witness modules (`*_witnesses.qnt`, importing the models unchanged with parity-checked `act` tables) and 20 regression ITF traces (`traces/<model>/<case>.itf.json`) extracted by `cargo xtask replay-extract` and replayed on real `core` + `shell` by `cargo test -p harness --test model_replay` on every push.
- **Exploratory models (`specs/quint/explore/`):**
  - `explore/{a-queue,b-phases,c-notices,f5-trace-spike}/` — frozen historical archives from F1 exploratory formalization and the F5 Bagian 1 spike (not in CI, not maintained).

## Pinned versions

- **Quint:** `0.25.1` (`npm install --global @informalsystems/quint@0.25.1`), pinned in `.github/workflows/quint.yml`.
- **Apalache:** `0.47.2` (`--apalache-version 0.47.2`), downloaded by Quint into `~/.quint/`.
- **Java:** OpenJDK **17** (`17.0.21.1` on the Linux VPS, `openjdk-17-jre-headless` on Ubuntu 24.04).
- **TLC (trace validation):** `tla2tools-1.8.0-ee917f6.jar` (`rev: ee917f6`, sha256 `28db9aefb82351b746c3d87cfab58a9c82ae704ebcc9ee7544b79e68462d6f1b`) + `CommunityModules-deps-202611060952.jar` (`202611060952`, sha256 `a3b27c40f1fb5085f30c6ead37e918457f8cfc62c1e50a1dc668ef592ad2b5fb`), fetched on demand into `~/.cache/invoke-git/f5-tools/` from immutable GitHub Release `tools-tlc-ee917f6` and SHA-256 verified before every run (no JARs committed in git).

## Running

```bash
# Full check (CI runs it on pull requests, .github/workflows/quint-check.yml): trace validation (all 5 models) + Apalache quint-verify (all 6 CI models)
cargo xtask quint-check

# Or run each half individually (optional --model <name>):
cargo xtask trace-check
cargo xtask trace-check --model refresh_vs_user
cargo xtask quint-verify
cargo xtask quint-verify --model cancel

# Random simulation (exact .github/workflows/quint.yml check):
quint typecheck <file>.qnt
quint run --invariant allInvariants --max-samples 10000 --max-steps 30 <file>.qnt

# F6 model-to-code replay: re-extract 20 regression traces or sample fresh traces
cargo xtask replay-extract
cargo xtask replay-fresh --samples 10
cargo test -p harness --test model_replay
```

Calibrated `cargo xtask quint-verify` bounds (`xtask/src/quint.rs`): `refresh_vs_user` 2 steps, `fetch_vs_local` 10 steps, `cancel` 10 steps, `rebase_flow` 3 steps, `notices_core` 6 steps, `notices` 6 steps.

`cargo xtask` starts Apalache with `JVM_ARGS=-Xss16m`: `rebase_flow` overflows the 1 MB default thread stack, which Quint reports only as `13 INTERNAL`. Set the same variable when you run `quint verify` or `quint compile --target tlaplus` by hand on that model. On Windows set `JAVA_TOOL_OPTIONS=-Xss16m` instead: `apalache-mc.bat` clears `JVM_ARGS`.

`quint compile --target tlaplus` and `quint verify` share Apalache's server on port `8822`, so `cargo xtask` acquires an exclusive lock file and runs them sequentially. On non-Linux hosts, `cargo xtask quint-check` prints `SKIPPED` unless `INVOKE_TRACE=required`.
