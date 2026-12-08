# P22 - Close remaining open findings (F5-1, F5-2, F5-3, B-R3, B-C5)
Status: in-progress
Depends on: F6
Parallel-safe with: -

## Goal
Menutup seluruh temuan produk terbuka dari F1/F5 (`F5-2`, `F5-1`, `F5-3`, `B-R3`, dan `B-C5`) sebelum masuk ke dogfooding & rilis beta di `P12`, lengkap dengan regression test (yang dibuktikan gagal sebelum fix), pemeliharaan model Quint/Bend, dan verifikasi penuh.

## Tasks
- [ ] **`F5-2` (Law 11 — `crates/shell/src/read.rs`):** perbaiki pembacaan status entri `intent-to-add` di atas `HEAD` yang sudah memiliki path tersebut agar menghasilkan `('D', 'A')` (bukan `(' ', 'A')`) sesuai `git status --porcelain`, lengkap dengan regression test.
- [ ] **`F5-1` (`crates/shell/src/discard.rs`):** pada `DiscardPatch` (`apply_outcome`), cek ulang file worktree saat `git apply` gagal sehingga edit worktree konkuren diklasifikasikan `ErrorClass::PreconditionChanged` (bukan `ErrorClass::Bug`), lengkap dengan regression test.
- [ ] **`F5-3` (`crates/shell/src/runner.rs`):** lengkapi `Job::landed` untuk operasi killable non-undo (`Fetch`, `SetUpstream`, `WorktreeAdd`, `WorktreeRemove`, `CheckoutPr`, dll.) agar lost-race cancel yang sudah mengubah ref/disk melaporkan `OpOutcome::Succeeded` (`R11`), lengkap dengan regression test.
- [ ] **`B-C5` (`crates/shell/src/runner.rs` & `tree.rs`):** tambahkan pembersihan aman leftover lock yang dibuat oleh proses git yang di-hard-kill (Windows `TerminateJobObject` / Unix `SIGKILL` escalation) hanya bila lock baru muncul setelah spawn dan proses anak sudah mati (`wait` selesai), lengkap dengan unit/integration test di Linux + checklist verifikasi Windows.
- [ ] **`B-R3` & pemeliharaan `specs/` (commit terpisah dari kode Rust):** promosikan `specs/quint/explore/rebase_flow.qnt` → `specs/quint/rebase_flow.qnt` (`DECISIONS.md` 2026-12-08, `strict_law10NoPushWhileRebasing` tetap tersimpan), promosikan `strict_discardCollisionNeverClassedBug` di `refresh_vs_user.qnt`, perbarui `cancel.qnt`, `xtask/src/{quint,replay}.rs`, `specs/quint/replay/rebase_flow_witnesses.qnt`, `specs/FINDINGS.md`, `docs/spec/verification.md`, dan majukan `sync:`.
- [ ] **Verifikasi penuh & review silang:** `INVOKE_BEND=required cargo xtask check --core`, `INVOKE_TRACE=required cargo xtask quint-check`, `cargo test -p harness --test laws_registry`, dan review silang read-only lintas keluarga.

## Definition of Done
- Semua regression test untuk `F5-2`, `F5-1`, `F5-3`, dan `B-C5` lulus (terbukti gagal sebelum fix).
- `INVOKE_BEND=required cargo xtask check --core` lulus.
- `INVOKE_TRACE=required cargo xtask quint-check` lulus (termasuk `rebase_flow.qnt` yang dipromosikan ke CI).
- `cargo test -p harness --test laws_registry` lulus.
- Seluruh header `sync:` Bend & Quint terbarukan, `specs/FINDINGS.md` & `docs/spec/verification.md` mencerminkan status terbaru.

## Out of scope
- Rilis beta / pembuatan tag & artifact Windows (`P12`).
- Pembangunan atau pengujian `crates/ui` / `crates/app` di VPS headless Linux (`AGENTS.md`).

## Handoff notes
- Branch fase: `phase/P22` dari `main` (`b0026bc`).
- Keputusan user (2026-12-08): tutup semua temuan terbuka dulu di `P22` (`B-R3` = trade-off disetujui & promosi `rebase_flow.qnt` ke CI, `B-C5` = tambah pembersihan aman di `P22` + verifikasi Windows di `P12`); jangan rilis beta dulu.
