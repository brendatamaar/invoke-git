# Bend: laws, proofs and references

Read `specs/BRIEF.md` first. Vocabulary (brief, "Kosakata"): a **law** is a behaviour rule, stated formally in `LAWS.bend`; a **proof** proves it in `PROOF.bend`; a **reference** is a Bend function run as the source of truth by conformance tests. Bend holds invariants (data functions and one-step decision functions); policies and interleavings belong to the Quint models (`specs/quint/`).

## Version

- Bend **2.0.40** (`bend version`), installed into `~/.bend/bin` (pinned in `.github/workflows/ci.yml` by release URL and sha256 `c9ff8d67bd903fb6ad9a26b43d8a62c01021de82a44d55ce4a3dcd4732113d6b`).
- Lean **4.34.0** (`leanprover/lean4:v4.34.0` via `elan` in `~/.elan/bin`), required by `bend --verdict` to build and run the BendTT kernel (pinned in `.github/workflows/ci.yml` `bend-proofs` job).
- Set `BEND_NO_TELEMETRY=1`: otherwise `bend` sends its version, OS and CPU type to bend-lang.com once a day.
- Linux only. On Linux CI `INVOKE_BEND=required` fails when Bend is missing; on Windows/macOS conformance tests skip with a `SKIPPED` message (`docs/spec/verification.md`).

## Layout

- `diff/` — PRD Laws 1, 2, 3, diff side of Law 7, and Stage/Unstage (`R30`, `also` Law 15): `WIRE.bend`, `REF.bend`, `LAWS.bend`, `PROOF.bend`, `RUN.bend` (invoked by `crates/diff/tests/conformance.rs`).
- `graph/` — PRD Law 14: `WIRE.bend`, `REF.bend`, `LAWS.bend`, `PROOF.bend`, `RUN.bend` (invoked by `crates/graph/tests/conformance.rs`).
- `decisions/` — one-step decisions `R01`–`R06`, `R10` and the sequence side of Law 15 (F4): `WIRE.bend`, `REF.bend`, `LAWS.bend`, `PROOF.bend`, `RUN.bend` (mode 40, invoked by the `harness` recorder).
- `LAWS.bend` states the laws; nobody but the user changes a law (`specs/BRIEF.md`, "Kendali perubahan").
- `PROOF.bend` imports `LAWS.bend` and proves each law with a def of the same name.
- `RUN.bend` is the IO conformance runner (reads binary LEB128 batches from stdin, imports `WIRE.bend` and `REF.bend` directly); not a proof file.
- `explore/<area>/`: exploratory laws and proofs from F1; not checked by CI.
- Each Bend file starts with a coverage record (`covers:` Rust files and functions, `sync:` commit or `unconfirmed`).

## Running

```bash
export PATH="$HOME/.elan/bin:$HOME/.bend/bin:$PATH" BEND_NO_TELEMETRY=1
timeout 600 bend specs/bend/diff/PROOF.bend --verdict       # ALL PROOFS CHECK
timeout 600 bend specs/bend/graph/PROOF.bend --verdict      # ALL PROOFS CHECK
timeout 600 bend specs/bend/decisions/PROOF.bend --verdict  # ALL PROOFS CHECK
INVOKE_BEND=required cargo test -p diff --test conformance
INVOKE_BEND=required cargo test -p graph --test conformance
INVOKE_BEND=required cargo test -p harness --test decision_conformance --test model_based
```

`INVOKE_BEND`: `required` (fail if missing), unset (run if found, else skip with `SKIPPED`), `off` (always skip); any other value fails. Optional env vars: `INVOKE_BEND_CASES` (default `256`), `INVOKE_BEND_TIMEOUT` (seconds, default `300`), `PROPTEST_RNG_SEED`.

A guarantee comes only from `--verdict`. No `@unsafe`, `def f?` or foreign code in laws and proofs (enforced by CI on all `*.bend` except `RUN.bend` and `explore/`). Read `bend guide` and `bend base` before writing Bend.
