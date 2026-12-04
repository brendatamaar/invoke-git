# P21 - F4 product findings (patch skip, stash ITA, undo prune) (bug)
Status: done
Depends on: F4
Parallel-safe with: -

## Goal
Perbaiki ketiga temuan kode produk yang ditemukan selama F4 (`Finding B`, `Finding A`, `Finding C`) beserta satu temuan klasifikasi error dari investigasi kegagalan Nightly CI, cabut seluruh workaround sementara di `crates/harness`, dan pastikan pemeliharaan cakupan Bend (`specs/bend/decisions/`) tetap `in sync`.

## Tasks
- [x] **Temuan B (Law 8, prioritas tinggi):** tambahkan pemeriksaan `self.skip.remove(&op)` pada cabang `Command::ApplyPatchToIndex` di `crates/app/src/session.rs` (serupa dengan `Command::RunGit` dan `Command::ApplyPatchToWorktree`) agar patch tidak pernah mengubah `.git/index` setelah `SnapshotForUndo` gagal. Cabut workaround `patch_after_failed_snapshot` / `applied_anyway` di `crates/harness/src/{app,world}.rs`, tambah tes regresi di `crates/harness/tests/decision_conformance.rs`, dan catat checklist verifikasi Windows (headless Linux tidak mem-build `crates/app`).
- [x] **Temuan A + Nightly (`classify.rs`, kebijakan `R17`):** tambahkan marker penolakan git yang belum terpetakan di `crates/shell/src/classify.rs` (`"not uptodate. Cannot merge"` / `"Cannot save the current worktree state"` untuk `git stash` dengan entri intent-to-add, serta `"would be removed by"` untuk `git switch`/`checkout` yang menolak menghapus file untracked — penyebab kegagalan Nightly 2026-12-03 & 2026-12-04). Cabut workaround sementara di `crates/harness/src/world.rs`, dan tambah unit + integration test yang terbukti gagal tanpa perbaikan.
- [x] **Temuan C (`UndoRunner::prune` saat `index.lock` dipegang):** tambahkan antrean `deferred_prunes` di `crates/shell/src/undo.rs::UndoRunner` agar `prune` tetap tidak menulis ke `.git/` saat `index.lock` dipegang (menjaga Law 12), tetapi menyapu ref yatim `refs/invoke-git/undo/*` secara otomatis pada `prune` atau `try_snapshot` berikutnya setelah lock bebas (sesudah cek prakondisi lulus). Tambah integration test di `crates/shell/tests/undo.rs` yang terbukti gagal tanpa perbaikan.
- [x] **Investigasi Nightly CI:** catat hasil audit log GitHub Actions Nightly (`47257402064`, `47003708282`), dan perbaiki guard loop `interactive_rebase` di `crates/harness/src/world.rs` bila `rebase --skip` gagal tanpa memajukan step.
- [x] **Pemeliharaan & dokumentasi:** perbarui `docs/spec/verification.md` (hapus Temuan A/B/C dari `Known gaps`), catat keputusan teknis `deferred_prunes` di `docs/DECISIONS.md`, jalankan pemeliharaan cakupan `specs/bend/decisions/` (`try_snapshot` tersentuh → pastikan `in sync`, majukan `sync:`, `bend PROOF.bend --verdict`), dan review silang akhir.

## Definition of Done
- Setiap tes regresi untuk Temuan A, B (sisi harness), dan C terbukti gagal tanpa perbaikan dan lulus sesudah perbaikan.
- Tidak ada lagi workaround `finding:` untuk Temuan A atau B di `crates/harness/src/{app,world}.rs`.
- `timeout 600 bend specs/bend/decisions/PROOF.bend --verdict` → `ALL PROOFS CHECK` dan `sync:` terkonfirmasi `in sync`.
- `INVOKE_BEND=required cargo xtask check --core` lulus (EXIT 0).
- Review silang read-only lintas keluarga model lulus tanpa blocker.
- Checklist verifikasi Windows untuk `crates/app/src/session.rs` dan F4 tercatat di Handoff notes.

## Out of scope
- Memulai F5 (trace validation).
- Kegagalan `crates/shell/tests/advanced_repos.rs` di job CI Windows pada `main` (`47094867546`, pre-existing di luar F4/P21; dicatat di Handoff notes).

## Handoff notes
- Dibuat dari tindak lanjut di luar scope F4 atas persetujuan user (2026-12-04).
- **Audit Nightly CI (`gh api`):**
  - Run `47257402064` (2026-12-04, `main` `35882316`): gagal karena `BranchSwitchRequested` mendapat `"error: The following untracked working tree files would be removed by checkout:"` yang diklasifikasikan `ErrorClass::Bug` di `crates/shell/src/classify.rs` (diperbaiki di P21).
  - Run `47003708282` (2026-12-03, `c4b7a92f`): dua kegagalan — (1) error `classify.rs` `"would be removed by checkout"` yang sama; (2) `"rebase failed to advance"` pada `InteractiveRebase` ketika file untracked memblokir `git rebase --skip` sehingga loop `world.rs` mengulang `continue`/`skip` di step yang sama.
  - Catatan sampingan di `main` (`47094867546`): job `Windows (everything)` gagal pada 7 tes worktree di `crates/shell/tests/advanced_repos.rs` (di luar scope P21, perlu dicek di mesin Windows).
- **Bukti gagal-lalu-lulus (RED → GREEN):**
  - Temuan B (`p21_failed_undo_snapshot_skips_index_patch`): RED gagal `index must stay untouched when SnapshotForUndo failed`; GREEN lulus setelah fix (`2acce06`, `852506c`).
  - Temuan A + Nightly (`classify::tests::real_messages_classify` & `stash::stash_save_with_intent_to_add_entry_is_classified_expected`): RED gagal `class: Bug`; GREEN lulus (`f4930e9`, `e53ebc5`).
  - Temuan C (`undo::prune_defers_while_index_lock_is_held_and_cleans_up_once_free`): RED gagal `deferred prune ref 70 must be deleted once the lock is free`; GREEN lulus (`c67f347`).
- **Pemeliharaan cakupan (`specs/bend/decisions/`):** `crates/shell/src/undo.rs::try_snapshot` hanya menambah `flush_deferred_prunes()` sesudah `drop(lock)` di akhir snapshot (tidak mengubah keputusan `snapshot_prechecks`); status **`in sync`**, `sync:` dimajukan ke `ed39e53` (`9626ff2`).
- **Review silang read-only:** Claude Opus 5.5 (`claude-opus-5-5`, effort medium) — **Verdict: LULUS** (0 blocker, 0 major, 4 minor). Keempat saran minor diterapkan di `ed39e53`: hapus marker over-broad `"Cannot save the current worktree state"` dari `classify.rs` (+ tes negatif `Bug`), pindahkan `flush_deferred_prunes()` setelah `drop(lock)` di akhir `try_snapshot`, lengkapi tes `undo.rs` (cek ref 71 saat terkunci + jalur sweep dari `prune()`), dan catat `stat(...)` saat guard rebase macet memicu abort.
- **Gerbang DoD final (`9626ff2`):**
  - `timeout 600 bend specs/bend/decisions/PROOF.bend --verdict` → `ALL PROOFS CHECK`
  - `INVOKE_BEND=required cargo xtask check --core` → **EXIT 0** (`fmt`, `clippy`, seluruh suite core termasuk `diff`/`graph`/`decisions` conformance + 256 urutan `model_based`)
- **Checklist verifikasi Windows (`crates/app/src/session.rs` tidak di-build di VPS headless Linux):**
  - [ ] `cargo check -p app` / `cargo xtask check` kompilasi bersih tanpa warning pada `crates/app/src/session.rs` (`Command::ApplyPatchToIndex` memakai `self.skip.clone()` + `skip.lock().is_ok_and(|mut skip| skip.remove(&op))`).
  - [ ] Uji manual/Windows: saat `index.lock` sempat aktif ketika stage hunk diminta sehingga `SnapshotForUndo` gagal, pastikan tidak ada perubahan yang masuk ke `.git/index` sesudah lock dilepas dan banner error cocok dengan keadaan disk.
  - [ ] Jalankan `cargo test -p shell --test stash --test undo` dan `cargo test -p harness` di Windows.
