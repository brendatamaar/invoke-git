# F1 - Exploratory formalization
Status: in-progress
Depends on: F0
Parallel-safe with: P13, P14

## Goal
Find likely bugs and unwritten rules by formalizing the state- and decision-heavy parts of the code: exploratory Quint models for policies and interleavings, exploratory Bend laws for candidate invariants. Main output: `specs/FINDINGS.md`. Read-only toward Rust code.

## Tasks
Preparation (orchestrator):
- [ ] Record Bend in `specs/bend/README.md`: vocabulary (see `specs/BRIEF.md`), pinned Bend version, how to run proofs.
- [ ] Record Java (OpenJDK 17) and Apalache versions in `specs/quint/README.md` and `docs/DECISIONS.md`.
- [ ] Baseline: `quint run` (as in `quint.yml`) and `quint verify --invariant allInvariants` within reasonable bounds for each CI model; record the results.

Areas (one subagent each, max two at a time, each in its own worktree, writing only to its `explore/<area>/` folder):
- [ ] A. Op queue, guard and retry (Quint, `specs/quint/explore/a-queue/`): `OpQueue`, `OpQueue::retry`, `based_on`, `PreconditionChanged` in `crates/shell/src/precondition.rs`, outside processes rewriting the index or holding `index.lock`. Guard check and git run are two separate steps, as in the code.
- [ ] B. Multi-step operations and repo phases (Quint, `specs/quint/explore/b-phases/`): rebase, cherry-pick, revert, merge, conflicts, cancel, resumable state (laws 11, 13).
- [ ] C. Notices and banners (Quint, `specs/quint/explore/c-notices/`): notice lifecycle in `crates/core/src/state.rs` and `app::linger::Linger`; state logic only, never build or run `app`.
- [ ] D. One-step decision functions (Bend, `specs/bend/explore/d-decisions/`): guard decision (including whole-file checksum `index_id` vs per-path entries) and undo decision.
- [ ] E. Data functions (Bend, `specs/bend/explore/e-data/`): selection patch, hunk header recount, end-of-file marker, lane placement; laws 1, 2, 3, diff side of 7, and 14 in exploratory form.

Merge and report (orchestrator):
- [ ] Merge the area results, re-verify each finding and its replay, write `specs/FINDINGS.md` (per finding: law/invariant, tool + status, counterexample in code terms, Rust file:line, replay result, user impact, proposed classification; plus "What was missed" and "Status of the three CI models").
- [ ] Advance `sync:` only for CI models confirmed to match the code; failing updated models stay in `specs/quint/explore/`.
- [ ] Read-only cross-review by another model family (Gemini, `routing.md`): fidelity to the code (atomic steps), no weakened law, sensible classification. Add the verified results.

## Definition of Done
- `quint typecheck` passes for every file in `specs/quint/` and `specs/quint/explore/`.
- `quint run --invariant allInvariants --max-samples 10000 --max-steps 30` passes for the three CI models, as in `quint.yml`.
- Every `PROOF.bend` in `specs/bend/explore/` runs within its time limit (`timeout 600 bend <file> --verdict`). A disproved law may fail if it is recorded in `specs/FINDINGS.md`.
- `git diff --stat 3acd572 -- crates` is empty.
- `cargo xtask check --core` passes, except the three pre-existing failures approved as a DoD exception (P13, P14; `docs/DECISIONS.md` 2026-12-02).

## Out of scope
Product code changes and bug fixes (each fix is the user's decision, in its own phase). Classification decisions (F2). Bend proofs and conformance tests for real (F3, F4). Trace validation and wiring `quint verify` into CI (F5).

## Handoff notes
- Phase start commit: `3acd572` (for the `crates` diff in the DoD).
