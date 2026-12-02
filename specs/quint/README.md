# Quint models

Read `specs/BRIEF.md` first. A **model** is a Quint spec of policies and interleavings; invariants of data and one-step decisions live in Bend (`specs/bend/`). The CI models are listed in `docs/spec/verification.md` ("Quint models"); each starts with a coverage record.

## Versions

- Quint **0.25.1** (`npm install --global @informalsystems/quint@0.25.1`), pinned in `.github/workflows/quint.yml`.
- `quint verify` runs **Apalache 0.47.2**, a JVM program Quint downloads into `~/.quint/` on first use. Pin it with `--apalache-version 0.47.2`.
- Java: **OpenJDK 17** (17.0.21.1 on the VPS, `openjdk-17-jre-headless` on Ubuntu 24.04), the version Apalache recommends.

## Running

```bash
quint typecheck <file>.qnt
quint run --invariant allInvariants --max-samples 10000 --max-steps 30 <file>.qnt   # as in CI: random simulation
timeout 1200 quint verify --apalache-version 0.47.2 --invariant allInvariants --max-steps 10 <file>.qnt   # bounded, exhaustive
```

`quint verify` starts an Apalache server (Java) and writes `_apalache-out/` (git-ignored). It reports a deadlock when no action is enabled; a model whose runs end must say so (a stutter step) or that report hides real counterexamples.

## Exploratory models

`explore/<area>/` holds F1's exploratory models. CI does not check them, so `quint.yml` is unaffected.
