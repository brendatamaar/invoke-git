# F5 Bagian 1: trace validation mechanism spike

Run on the headless Linux VPS (2 cores, 3 GB RAM), 2026-12-07. This is a spike, not a CI model; it does not touch `crates/`, `specs/quint/*.qnt`, `docs/` or `.github/`.

## Recommendation

Use **`quint compile --target tlaplus` + TLC 1.8.0**. Write one handwritten TLA+ trace module per model that `EXTENDS` the compiled model and maps each trace label to exactly one model action. Read NDJSON traces with CommunityModules `Json`, check a whole batch in **one** TLC run, and report a per-trace verdict through `POSTCONDITION`.

Why this beats the native Quint options:

- **It is the only option that gets every case right.** TLC explores the model exhaustively, so nondeterminism and partial observations are handled without sampling: every branch consistent with the trace is explored.
- **Exit codes are correct and the diagnostics are step-level.** Exit 0 means every trace was accepted and exit 1 means at least one was rejected. A rejection prints the failing line, the label, why it failed, and the model state at the last line that matched.
- **It handles batches.** 256 traces take 2.7 s of TLC time in one JVM.
- **Its main cost is pinning.** See "Risks".

## What ran

| File | Role |
|---|---|
| `mini.qnt` | Model. `request`, then a 2-step `check` and `exec`; `exec` nondeterministically collides; `retry` is allowed at most once (`MaxRetry = 1`), otherwise `giveUp`. It uses sum types with payloads (`Queued(int)`, `Done(Outcome)`), records, `List`, `Set`, `match` and `foldl`. |
| `traces/*.ndjson` | Abstract traces, one line per code step: `{"action": <label>, "phase"?: <tag>}`. A missing `phase` means the state was not observed. |
| `MiniTrace.tla` / `.cfg` | TLC trace module (mapping only, no model logic). |
| `run-tlc.sh` | The recommended pipeline: check pins, compile, extract the Apalache helper modules, build the batch JSON, run TLC, print verdicts. |
| `driver.qnt`, `gen_quint_trace.py` | The native-Quint driver used only for the comparison. |

`quint typecheck mini.qnt` passes. `quint run --invariant allInvariants --max-samples 2000 --max-steps 12 mini.qnt` finds no violation.

### End-to-end result (`./run-tlc.sh traces/*.ndjson`, exit 1)

```
traces/invalid_collapsed_steps.ndjson: REJECTED at line 3 [phase |-> "Done", action |-> "exec"]: action not enabled here, or observed state differs; last matched line 2, model state [phase |-> [tag |-> "Queued", value |-> 0], runs |-> <<>>]
traces/invalid_second_retry.ndjson: REJECTED at line 8 [phase |-> "Queued", action |-> "retry"]: action not enabled here, or observed state differs; last matched line 7, model state [phase |-> [tag |-> "Collided", value |-> 1], runs |-> <<[collided |-> TRUE, attempt |-> 0], [collided |-> TRUE, attempt |-> 1]>>]
traces/invalid_swapped_order.ndjson: REJECTED at line 3 [phase |-> "Done", action |-> "exec"]: ...; last matched line 2, model state [phase |-> [tag |-> "Queued", value |-> 0], runs |-> <<>>]
traces/invalid_unknown_action.ndjson: REJECTED at line 4 [phase |-> "Checked", action |-> "forceUnlock"]: action not in model; last matched line 3, ...
traces/invalid_wrong_observation.ndjson: REJECTED at line 4 [phase |-> "Queued", action |-> "exec"]: action not enabled here, or observed state differs; last matched line 3, ...
traces/valid_give_up.ndjson: ACCEPTED (8 lines)
traces/valid_one_retry.ndjson: ACCEPTED (7 lines)
traces/valid_success.ndjson: ACCEPTED (4 lines)
traces/valid_unobserved_exec.ndjson: ACCEPTED (7 lines)
timing: compile 8.5s, tlc 1.6s, traces 9
```

- `./run-tlc.sh traces/valid_*.ndjson` gives **exit 0**.
- Each `invalid_*` trace on its own gives **exit 1**.
- `valid_unobserved_exec` leaves the collision unobserved. One branch dies at the next line and the other continues, and TLC accepts the trace with no false deadlock.
- `invalid_collapsed_steps` is the case where code merges `check` and `exec` into a single step. It is rejected because every trace line consumes exactly one model step.

### Timings (`run-tlc.sh`, wall clock)

| Case | `quint compile` | TLC | Total |
|---|---|---|---|
| 1 trace | 8.5–9.3 s | 1.5 s | ~10 s |
| 9 traces, one run | 8.5 s | 1.6 s | ~10 s |
| 256 traces, one run (112 accepted, 144 rejected, all correct) | 6.5 s | **2.7 s** | 9.9 s |
| 9 traces, one process each | | | 89 s (~9.9 s each, mostly compile) |

`quint compile` time is spent starting the Apalache server. Run it once per model and batch, or cache it by the model's hash.

## Comparison

All native rows use `driver.qnt` with a generated per-trace module (`python3 -I gen_quint_trace.py <trace> <out.qnt> ./driver`). The driver checks observations on the pre-state, because Quint does not allow reading `x'` outside an assignment.

| | TLC 1.8.0 (recommended) | `quint test` (`run replay = tInit.then(n.reps(_ => tStep)).expect(accepted)`) | `quint run --init tInit --step tStep --invariant notAccepted` | `quint verify` (Apalache 0.47.2), same flags + `--max-steps n` |
|---|---|---|---|---|
| Verdicts on the 9 traces | **9/9 correct** | **4/4 valid traces falsely rejected**: `nondet` is sampled and never backtracked | 9/9 correct here | 8/9 correct. `invalid_wrong_observation` ended `NoError` with **exit 0**: the final-line mismatch lies beyond `--max-steps` |
| Nondeterminism / partial observation | Exhaustive | Broken | Probabilistic: a sample survives only if every unobserved choice is guessed right (2^-k for k binary choices) | Exhaustive (symbolic); no false deadlock on `valid_unobserved_exec` |
| Exit code meaning | 0 = accepted, 1 = rejected | 1 for both | **Inverted**: 1 (violation) = accepted, 0 = rejected | 1 for both; the outcome text (`Error` = accepted, `Deadlock` = rejected) has to be parsed |
| Step-level diagnostic | Line, label, reason, state at the last matched line | `Expect condition does not hold` only | None on rejection | A deadlock counterexample shows the last `i` (e.g. `i=6` → line 8) |
| Batch | One JVM for any number of traces | One process per trace | One process per trace | One run stops at its first counterexample, so one Apalache run per trace |
| Time per trace | ~0.01 s marginal (2.7 s for 256) | ~1.5 s | 1.5–2.2 s | **10.4–15.2 s** (256 traces ≈ 45–60 min) |
| Extra tooling | tla2tools + CommunityModules jars | none | none | none |

`quint verify` could be fixed with a terminal stutter step and `--max-steps len`, plus output parsing. It would still need one run per trace and 10+ s per trace. Calling `apalache-mc` directly is the same engine and adds nothing for traces: Apalache has no `Json`/`IOEnv`/`TLCGet`, so the trace must be inlined and each trace run separately. The `--backend rust` simulator was not tried: it would download another binary and has the same sampling limitation.

### Compatibility with the real models (Quint 0.25.1 → TLA+ → TLC)

`quint compile --target tlaplus` succeeds for all 7 models: the 3 CI models and the 4 F1 explore models. Compile times are 8.3–16.6 s, and the outputs are 163–1763 lines. Sum types compile to Apalache's `Variant`/`VariantTag`/`VariantGetUnsafe`, `foldl` compiles to `ApaFoldSeqLeft`, and `:=` compiles to `=`. TLC evaluates all of these through the helper modules in `apalache.jar` (`Apalache.tla`, `Variants.tla`, `__apalache_folds.tla`, `__apalache_internal.tla`). The riskier Apalache-only operators (`Gen`, `Guess`, `Repeat`) appear only inside those library modules, not in our compiled models.

To check that the translation is faithful, I ran `tlc -simulate num=300 -depth 30` with `INVARIANT allInvariants` on each model and compared the result with `quint run`:

- **Hold under both tools:** `cancel`, `fetch_vs_local`, `refresh_vs_user`, `rebase_flow`.
- **Violated under both tools:** `queue_guard`, `cancel_updated`, `notices`. These are the known F1 findings.

## Tool versions (exact)

| Tool | Version | Where / pin |
|---|---|---|
| quint | 0.25.1 (node v22.23.5) | `~/.local/node22/bin/quint` |
| Java | OpenJDK 17.0.21.1 (build 17.0.21.1+2-1-24.04.1-Ubuntu) | `/usr/bin/java` |
| Apalache | 0.47.2, build def5e8e | `~/.quint/apalache-dist-0.47.2/apalache/lib/apalache.jar`, sha256 `1b8b509aa52bc75ebc125e22227574742daeb20db569e54878c8c007e7229805` |
| TLC (used) | v1.8.0 "Clarke" prerelease, `TLC2 Version 2026.12.06.053005 (rev: ee917f6)` | `https://github.com/tlaplus/tlaplus/releases/download/v1.8.0/tla2tools.jar`, sha256 `28db9aefb82351b746c3d87cfab58a9c82ae704ebcc9ee7544b79e68462d6f1b`, cached as `~/.cache/f5-trace-spike/tla2tools-1.8.0-20261206.jar` |
| CommunityModules (used) | 202611060952 (deps jar) | `https://github.com/tlaplus/CommunityModules/releases/download/202611060952/CommunityModules-deps-202611060952.jar`, sha256 `a3b27c40f1fb5085f30c6ead37e918457f8cfc62c1e50a1dc668ef592ad2b5fb` |
| TLC (rejected) | v1.7.4 stable, `TLC2 Version 2.19 of 08 August 2024 (rev: 5a47802)` | sha256 `936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88`. It has no `POSTCONDITION` (config parse error), and the CommunityModules 202611060952 jar fails on it with `NoClassDefFoundError` |
| jq | 1.7 | used by `run-tlc.sh` |

No jar is stored in the repo. `run-tlc.sh` downloads any missing jar into `$F5_TOOLS` (default `~/.cache/f5-trace-spike`) and refuses to run on a SHA-256 mismatch.

## Risks and caveats for the F5 design

1. **The TLC 1.8.0 asset is not immutable.** `v1.8.0` and `rolling` are prereleases whose `tla2tools.jar` is replaced by every nightly build. The SHA pin above will therefore fail once the asset changes. That failure is loud, not silent. Options:
   - mirror the exact jar in a project-owned, immutable place, such as a GitHub release asset or an Actions cache keyed by the SHA;
   - build TLC from rev `ee917f6`.

   Either option needs a decision in `DECISIONS.md`. TLC is not in the PRD build-vs-library table, but it is not a crate either. Ask the user anyway.
2. **The verdict registers require one TLC worker.** `TLCGet`/`TLCSet` are per worker, so the runner uses `-workers 1`. Trace state spaces are tiny, so this is fine.
3. **`quint compile` needs the Apalache server on port 8822.** Do not run compile or verify in parallel. Compile once per model per run.
4. **Inside a TLA+ action, `\/` means branching, not short-circuit.** Optional observation checks must use `IF ... THEN ... ELSE`. Use the same pattern in every trace module.
5. **Mapping is where fidelity lives.** Each model needs a label → action table, with exactly one action per label and no catch-all, plus a projection from observations to variables. Model actions with no code counterpart, such as outside processes and watcher events, must still appear in the trace as their own labels, or the trace module must allow them explicitly as unobserved steps. Bagian 1's design must decide this per model. Otherwise "2 code steps = 2 model steps" cannot hold.
6. **The trace wrapper is handwritten TLA+, not Quint.** Reviewers then read two languages. It stays small, with no model logic, but must be kept in sync with action names in the compiled output. Quint keeps action names as they are (`check`, `exec`, ...).
7. **The reason text is coarse.** "Action not enabled" and "observed state differs" are reported together. If needed, the trace module can split them by checking `ENABLED Act(label)` at the last matched state.

## Reproduce

```bash
cd specs/quint/explore/f5-trace-spike
./run-tlc.sh traces/*.ndjson          # exit 1, verdicts above
./run-tlc.sh traces/valid_*.ndjson    # exit 0
# native comparison (one trace):
G=$(mktemp -d); cp mini.qnt driver.qnt $G/
python3 -I gen_quint_trace.py traces/valid_success.ndjson $G/t.qnt ./driver
(cd $G && quint test --match replay t.qnt)                                                   # falsely fails
(cd $G && quint run --init tInit --step tStep --invariant notAccepted --max-steps 3 t.qnt)    # exit 1 = accepted
(cd $G && timeout 300 quint verify --apalache-version 0.47.2 --init tInit --step tStep --invariant notAccepted --max-steps 3 t.qnt)
```
