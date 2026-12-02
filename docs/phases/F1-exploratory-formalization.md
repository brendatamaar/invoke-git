# F1 - Exploratory formalization
Status: review
Depends on: F0
Parallel-safe with: P13, P14

## Goal
Find likely bugs and unwritten rules by formalizing the state- and decision-heavy parts of the code: exploratory Quint models for policies and interleavings, exploratory Bend laws for candidate invariants. Main output: `specs/FINDINGS.md`. Read-only toward Rust code.

## Tasks
Preparation (orchestrator):
- [x] Record Bend in `specs/bend/README.md`: vocabulary (see `specs/BRIEF.md`), pinned Bend version, how to run proofs.
- [x] Record Java (OpenJDK 17) and Apalache versions in `specs/quint/README.md` and `docs/DECISIONS.md`.
- [x] Baseline: `quint run` (as in `quint.yml`) and `quint verify --invariant allInvariants` within reasonable bounds for each CI model; record the results.

Areas (one subagent each, max two at a time, each in its own worktree, writing only to its `explore/<area>/` folder):
- [x] A. Op queue, guard and retry (Quint, `specs/quint/explore/a-queue/`): `OpQueue`, `OpQueue::retry`, `based_on`, `PreconditionChanged` in `crates/shell/src/precondition.rs`, outside processes rewriting the index or holding `index.lock`. Guard check and git run are two separate steps, as in the code.
- [x] B. Multi-step operations and repo phases (Quint, `specs/quint/explore/b-phases/`): rebase, cherry-pick, revert, merge, conflicts, cancel, resumable state (laws 11, 13).
- [x] C. Notices and banners (Quint, `specs/quint/explore/c-notices/`): notice lifecycle in `crates/core/src/state.rs` and `app::linger::Linger`; state logic only, never build or run `app`.
- [x] D. One-step decision functions (Bend, `specs/bend/explore/d-decisions/`): guard decision (including whole-file checksum `index_id` vs per-path entries) and undo decision.
- [x] E. Data functions (Bend, `specs/bend/explore/e-data/`): selection patch, hunk header recount, end-of-file marker, lane placement; laws 1, 2, 3, diff side of 7, and 14 in exploratory form.

Merge and report (orchestrator):
- [x] Merge the area results, re-verify each finding and its replay, write `specs/FINDINGS.md` (per finding: law/invariant, tool + status, counterexample in code terms, Rust file:line, replay result, user impact, proposed classification; plus "What was missed" and "Status of the three CI models").
- [x] Advance `sync:` only for CI models confirmed to match the code; failing updated models stay in `specs/quint/explore/`.
- [x] Read-only cross-review by another model family (Gemini, `routing.md`): fidelity to the code (atomic steps), no weakened law, sensible classification. Add the verified results.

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
- Baseline before exploration (Quint 0.25.1, Apalache 0.47.2, OpenJDK 17.0.21.1):
  - `quint run --invariant allInvariants --max-samples 10000 --max-steps 30`: Model 1 (`refresh_vs_user`) pass 30 s, Model 2 (`fetch_vs_local`) pass 21 s, Model 3 (`cancel`) pass 4 s.
  - `quint verify --invariant allInvariants --max-steps 10`: Model 1 and Model 2 no violation (16 s, 23 s). Model 3 reports "reached a deadlock" (the end state has no enabled action; `{"checker":{"no-deadlock":true}}` via `--apalache-config` does not silence it).
  - The Model 3 deadlock trace shows a fidelity problem, recorded for `specs/FINDINGS.md`: after `cancel`, `lockRef` and `publish` stay enabled (they do not check `ended`), so the killed process still locks and publishes; with `cleanUp` in between, `publish` renames a lock that `cleanUp` already removed and the run ends `Finished` with `ref = 1`. The model comment says nothing runs after a cancel. Invariants stay green because they do not look at this.
- Provider handoff & model provenance:
  - Claude Opus 5.5 (`claude-opus-5-5`, high) ran preparation, Areas A & D (merged `903affa`, `d1d5b7b`), and most of Areas B & C before hitting the 5-hour Claude usage limit (resets 15:40 Asia/Jakarta).
  - Gemini 4 Neon (`gemini-4-neon`, high; `routing.md` Fallback 1) resumed orchestration, re-verified all 5 Area B replays and Area C's core replay, finished & merged Areas B (`33277de`) and C (`7bacb7f`), delegated Area E to Gemini 4 Neon (`thought_level: high`, merged `88674d7`), audited Model 2, re-verified both Bend areas with Lean `4.34.0` `--verdict`, and wrote `specs/FINDINGS.md` (`222fef3`).
  - Read-only cross-reviews (both model families, `routing.md`):
    - Areas A–D & consolidation reviewed by Gemini 4 Neon (`thought_level: medium`, different family from Claude Opus 5.5 author of A–D): no blockers, 3 minor items fixed in `1398fb7`.
    - Area E & Model 2 audit reviewed by Claude Opus 5.5 (`effort: medium`, different family from Gemini 4 Neon author of E & consolidation): no blockers, 6 minor/medium wording & precision items (`M2-1` vs PRD Law 10, `E-D1b` abstraction scope, `E5` counterexample wording, `E2` doc inconsistency, `E7` single class, `E-P1`/`E-G7` structural sanity checks) fixed in the follow-up commit.
- Results & CI models:
  - 19 universal Bend laws proved and Lean `4.34.0` `--verdict` kernel-verified (6 in Area D, 13 in Area E); 34 findings consolidated in `specs/FINDINGS.md` (33 across A–E + `M2-1` from Model 2 audit).
  - None of the 3 CI models had `sync:` advanced: Model 1 (`bug`), Model 2 (out of sync at `confirm_force` / `request_push`, `M2-1`), Model 3 (`updated`/`bug`).
- DoD verification (`1398fb7`):
  - `quint typecheck` passes on all 7 `.qnt` files (`specs/quint/*.qnt` and `specs/quint/explore/*/*.qnt`).
  - `quint run --invariant allInvariants --max-samples 10000 --max-steps 30` passes on all 3 CI models.
  - `timeout 600 bend PROOF.bend --verdict` runs in <2 s for `d-decisions` (7 disproved TODOs) and `e-data` (9 disproved TODOs); scratch copies without disproved laws print `ALL PROOFS CHECK` under Lean `4.34.0`.
  - `git diff --stat 3acd572 -- crates` is empty.
  - `cargo xtask check --core` (`fmt`, `clippy -D warnings`, `askpass`, `core`, `diff`, `graph`, `harness`, `highlight`) + `cargo test -p shell --no-fail-fast` + `cargo test -p tokens -p xtask` all pass except the 3 pre-existing approved failures (`linked_worktree_with_relative_git_file_pointer_is_discovered_independently` [P13], `app_folder_match_ignores_case_when_asked` [P14], `the_apps_own_mingit_on_path_is_not_a_system_git` [P14]).
  - Note: freed 2.3 GB of temporary Cargo `target/` caches in the three merged F1 worktrees after disk reached 96 MB free.
- Windows verification checklist: recorded in `specs/FINDINGS.md` ("Windows verification checklist": B-C5, B-C1/B-C2, A7, C2–C4, D3).
- Open questions for F2: recorded in `specs/FINDINGS.md` ("What was missed (unwritten rules & spec questions for F2)"), including Law 13 lost-race cancel wording (B-C2), Law 7 EOF widening (E5), retry vs same-path outside change (A3/D2), and Bend ↔ Quint map entries for A7, B-C1/C4, B-C2, B-R1.
