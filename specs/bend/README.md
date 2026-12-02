# Bend: laws, proofs and references

Read `specs/BRIEF.md` first. Vocabulary (brief, "Kosakata"): a **law** is a behaviour rule, stated formally in `LAWS.bend`; a **proof** proves it in `PROOF.bend`; a **reference** is a Bend function run as the source of truth by conformance tests. Bend holds invariants (data functions and one-step decision functions); policies and interleavings belong to the Quint models (`specs/quint/`).

## Version

- Bend **2.0.40** (`bend version`), installed with `curl -fsSL https://bend-lang.com/install.sh | sh` into `~/.bend/bin`. Pin this version in CI when Bend checks are wired in (F3).
- Lean **4.34.0** (`leanprover/lean4:v4.34.0` via `elan` in `~/.elan/bin`), required by `bend --verdict` to build and run the BendTT kernel. Pin this toolchain alongside Bend in F3 Linux CI.
- Set `BEND_NO_TELEMETRY=1`: otherwise `bend` sends its version, OS and CPU type to bend-lang.com once a day.
- Linux only. On Linux CI a check that needs Bend fails when Bend is missing; on Windows it skips with a clear message (`docs/spec/verification.md`).

## Layout

- `LAWS.bend` states the laws; nobody but the user changes a law (`specs/BRIEF.md`, "Kendali perubahan").
- `PROOF.bend` imports `LAWS.bend` and proves each law with a def of the same name.
- `explore/<area>/`: exploratory laws and proofs from F1; not checked by CI.
- Each law file starts with a coverage record (`covers:` Rust files and functions, `sync:` commit or `unconfirmed`).

## Running

```bash
export PATH="$HOME/.elan/bin:$HOME/.bend/bin:$PATH" BEND_NO_TELEMETRY=1
timeout 600 bend PROOF.bend             # check; ALL PROOFS CHECK or SOME PROOFS FAIL
timeout 600 bend PROOF.bend --verdict   # recheck with the proven kernel: the only guarantee
```

A guarantee comes only from `--verdict`. No `@unsafe`, `def f?` or foreign code in laws and proofs. Read `bend guide` and `bend base` before writing Bend.
