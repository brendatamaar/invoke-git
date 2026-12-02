# F0 - Verification foundation
Status: in-progress
Depends on: -
Parallel-safe with: -

## Goal
Brief bersama (`specs/BRIEF.md`), kosakata verifikasi, dan `docs/spec/verification.md` baru dengan lapisan Quint, Bend, conformance test, dan integration test; Kani dihapus dari rencana.

## Tasks
- [x] Simpan brief bersama (`specs/BRIEF.md`).
- [x] Daftarkan fase F0 sampai F6 (`docs/PLAN.md`, `docs/phases/F*.md`).
- [x] Tulis ulang `docs/spec/verification.md` (layers, vocabulary, laws, reference per law, Bend ↔ Quint map, change control, coverage records, Quint models, sequence-level conformance test, fixtures and CI); hapus "Kani targets".
- [x] Hapus Kani dari `docs/PRD.md` (hanya baris "Bounded proofs" dan daftar Testing) dan komentar `.github/workflows/ci.yml`.
- [x] Tambah catatan cakupan (`covers:`, `sync: unconfirmed`) di kepala setiap `specs/quint/*.qnt` tanpa mengubah isi model.
- [x] Tambah baris "Formal verification" di `AGENTS.md`.
- [x] Catat tujuh keputusan F0 di `docs/DECISIONS.md`.

## Definition of Done
- `cargo test -p harness --test laws_registry` lulus.
- `cargo xtask check --core` lulus.
- `grep -n -i harness docs/spec/verification.md` hanya menampilkan path atau nama crate.
- `grep -rn -i kani docs/spec docs/PRD.md .github` tidak menampilkan apa pun.
- `quint typecheck` lulus untuk setiap file di `specs/quint/` (versi pin `.github/workflows/quint.yml`).
- Fase F1 sampai F6 ada di `docs/PLAN.md` dan `docs/phases/`.

## Out of scope
Kode Rust, isi model Quint, dan CI selain komentar Kani. Bend belum dipasang (F1/F3). Arsip historis (`tasks/`, `docs/PLAN-v0.1-archive.md`) dibiarkan.

## Handoff notes
- `crates/harness/src/laws.rs` (`check_docs`) counts every table row in `verification.md` whose first cell is a bare number as a law row. New per-law tables therefore use `Law N` in the first cell; keep it that way.
- Quint 0.25.1 installed with `npm install --global @informalsystems/quint@0.25.1` (lands in `~/.local/node22/bin`, not on the default PATH). `quint typecheck` and a short `quint run --invariant allInvariants` pass for all three models after the coverage records.
- Coverage records are `sync: unconfirmed`; F1 confirms them against the code. The `covers:` lists come from the existing comments plus a code read; F1 should check Model 1's list in particular (watcher, read, queue).
- Cross-review (codex `gpt-6-luna` medium; routing asks for `gpt-6.2-sol`, which is not in the catalog): no lost laws, gaps or CI rows; one nit, the model comments still said "Spec N" and "harness". Fixed in comments only; model bodies unchanged, `quint typecheck` passes.
- Out of scope, left as is: `docs/design/screens/Review.dc.html:98` mentions a "Kani target" in sample review text of a design mock (not in the DoD grep paths). Archives (`tasks/`, `docs/PLAN-v0.1-archive.md`) also still mention Kani, as instructed.
- PRD: only the "Bounded proofs" row (now "Laws, proofs and references", Bend) and the Testing row of the build-vs-library table changed. Bend is not yet a dependency in that table beyond the Testing row; installing it (`specs/bend/README.md`, version pin) is F1/F3 work.
- Bend is not installed on this VPS yet.

- **DoD blocker (pre-existing, not from F0):** `cargo xtask check --core` passes fmt and clippy, then fails in `cargo test` on `crates/shell/tests/advanced_repos.rs:190` (`linked_worktree_with_relative_git_file_pointer_is_discovered_independently`: `wt_state.advanced.worktrees[1].is_current` is false). It fails the same way at `c81c05e` (before F0), and F0 has no diff under `crates/` (git 2.43.0 on this VPS). Every other core test passes (`cargo test --workspace` without ui/app/spike, `--no-fail-fast`). Two `crates/shell/tests/git_discovery.rs:117` tests (`JoinPathsError`) failed once in a background shell and pass with `TMPDIR=/tmp`: an environment issue, not code.
  - Question: fix the `is_current` detection for a linked worktree whose `.git` file holds a relative `gitdir:` pointer, or adjust the test? Proposed: a separate bug-fix phase (product code, `crates/shell/src/discover.rs` / the worktree read), since F0 must not change Rust code.
- Done otherwise: `cargo test -p harness --test laws_registry` passes; the harness and Kani DoD greps are clean; `quint typecheck` passes for all three models; F1–F6 are in `docs/PLAN.md` and `docs/phases/`.
