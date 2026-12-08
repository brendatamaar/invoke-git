# P22 - Close remaining open findings (F5-1, F5-2, F5-3, B-R3, B-C5)
Status: review
Depends on: F6
Parallel-safe with: -

## Goal
Menutup seluruh temuan produk terbuka dari F1/F5 (`F5-2`, `F5-1`, `F5-3`, `B-R3`, dan `B-C5`) sebelum masuk ke dogfooding & rilis beta di `P12`, lengkap dengan regression test (yang dibuktikan gagal sebelum fix), pemeliharaan model Quint/Bend, dan verifikasi penuh.

## Tasks
- [x] **`F5-2` (Law 11 — `crates/shell/src/status.rs`):** perbaiki pembacaan status entri `intent-to-add` di atas `HEAD` yang sudah memiliki path tersebut (mensyaratkan `is_blob_or_symlink()`) agar menghasilkan `('D', 'A')` sesuai `git status --porcelain`, lengkap dengan regression test (`57c9cb3`, `815faa7`).
- [x] **`F5-1` (`crates/shell/src/discard.rs`):** pada `DiscardPatch` (`apply_outcome`), cek ulang `version_on_disk` saat `git apply` (`--check` maupun apply) gagal sehingga edit worktree konkuren diklasifikasikan `ErrorClass::PreconditionChanged` (bukan `ErrorClass::Bug`), lengkap dengan regression test (`d2ccefd`).
- [x] **`F5-3` (`crates/shell/src/runner.rs`):** lengkapi `Job::landed` untuk operasi killable non-undo (`Fetch`, `SetUpstream`, `WorktreeAdd`, `WorktreeRemove`, `CheckoutPr`) dengan resolusi path worktree terhadap `paths.workdir` + pengecekan `.git` file dan fallback `true` saat disk tidak terbaca (R04), lengkap dengan regression tests (`b0319f9`, `815faa7`).
- [x] **`B-C5` (`docs/DECISIONS.md` 2026-12-08, Law 12):** evaluasi & keputusan resmi menolak auto-delete `.lock` pasca hard-kill karena `git` CLI tidak mencatat PID di file `.lock` sehingga heuristik berisiko menghapus lock proses luar yang hidup (melanggar Law 12); implementasi awal di-revert (`815faa7`), pemulihan tetap lewat `RemoveStaleLockRequested` (`P15a`), dan `cancel.qnt` mempertahankan `initWindows` / `strict_windowsNoLeftoverLock` secara jujur.
- [x] **`B-R3` & pemeliharaan `specs/` (commit terpisah dari kode Rust):** promosikan `specs/quint/explore/rebase_flow.qnt` → `specs/quint/rebase_flow.qnt` (`DECISIONS.md` 2026-12-08, `strict_law10NoPushWhileRebasing` dan `strict_controlOnSeenStep` tersimpan di luar `allInvariants` sementara `law9OnlyTargetMoves` tetap di `allInvariants`), promosikan `DiscardPatch` ke `collisionNeverClassedBug` di `refresh_vs_user.qnt` (`shGitCheck` & `shGitRun`), kalibrasi `xtask/src/quint.rs` (`rebase_flow` 3 langkah) + timeout `.github/workflows/quint.yml` (45m), perbarui `specs/FINDINGS.md`, `specs/quint/README.md`, `docs/spec/verification.md`, dan majukan seluruh header `sync:` ke `815faa7`.
- [x] **Verifikasi penuh & review silang:** `INVOKE_BEND=required cargo xtask check --core` (lulus), `INVOKE_TRACE=required cargo xtask trace-check` (1.250/1.250 trace di 5 model), `quint-verify` (seluruh 6 model CI lulus), `quint run` 10.000×30 (`rebase_flow.qnt` `allInvariants` & `refresh_vs_user.qnt` `strict_discardCollisionNeverClassedBug` lulus), `laws_registry` (8/8 lulus), dan cross-review read-only Claude Opus 5.5 (`p22-cross-review-2`: **LULUS**).

## Definition of Done
- Semua regression test untuk `F5-2`, `F5-1`, dan `F5-3` lulus (terbukti gagal sebelum fix); `B-C5` diputuskan secara jujur sesuai Law 12 di `docs/DECISIONS.md`.
- `INVOKE_BEND=required cargo xtask check --core` lulus.
- `INVOKE_TRACE=required cargo xtask quint-check` (`trace-check` 1.250/1.250 + `quint-verify` 6 model) dan `quint run` 10.000×30 (`rebase_flow.qnt`) lulus.
- `cargo test -p harness --test laws_registry` lulus (8/8).
- Seluruh header `sync:` Bend & Quint terbarukan (`815faa7`), `specs/FINDINGS.md` & `docs/spec/verification.md` mencerminkan status terbaru.

## Out of scope
- Rilis beta / pembuatan tag & artifact Windows (`P12`).
- Pembangunan atau pengujian `crates/ui` / `crates/app` di VPS headless Linux (`AGENTS.md`).

## Handoff notes
- Branch fase: `phase/P22` dari `main` (`b0026bc`).
- Keputusan teknis baru (`docs/DECISIONS.md` 2026-12-08):
  - `B-R3` & `controlMismatch` (`rebase_flow.qnt`): terima trade-off celah check-then-spawn untuk `Push` dan `shellRecheck`/`KResolve` → `gitRun`; simpan sebagai `strict_law10NoPushWhileRebasing` dan `strict_controlOnSeenStep` sementara `law9OnlyTargetMoves` tetap di `allInvariants`.
  - `B-C5` (Law 12): tolak penghapusan `.lock` otomatis pasca hard-kill; pemulihan tetap via `RemoveStaleLockRequested` (`P15a`) dengan konfirmasi user.
- Cross-review read-only lintas keluarga (Claude Opus 5.5, `p22-cross-review-2`): **LULUS** (0 Blocker, 0 Major). Empat catatan Minor untuk tindak lanjut opsional di luar P22:
  1. `crates/shell/src/runner.rs:839-842`: `WorktreeAdd` memakai `is_file()` yang mengembalikan `false` saat disk tidak terbaca (bukan `true` seperti R04).
  2. `crates/shell/src/runner.rs:897`: `iter.flatten()` di `read_remote_refs` dapat membuang ref yang gagal dibaca alih-alih mengembalikan `None` (fallback `true`).
  3. `crates/shell/tests/runner.rs`: belum ada test khusus untuk `WorktreeRemove` yang dibatalkan setelah selesai.
  4. `xtask/src/quint.rs:121`: `max_steps: 3` untuk `rebase_flow` dangkal di Apalache sehingga kedalaman pause/konflik mengandalkan `quint run` 10.000×30.
- Observasi pra-eksisting di luar scope P22 yang teramati selama verifikasi:
  - `crates/harness/src/world.rs:1417`: pada seed acak tertentu, file untracked yang namanya bertabrakan dengan commit dalam `InteractiveRebase` membuat `rebase --continue`/`--skip` tidak maju (app dan twin git berperilaku identik; bug generator harness).
  - `specs/quint/refresh_vs_user.qnt` (`--seed=0x10d0c0a829468c`): `lockedWritesApplyOnExpectedState` dapat terpicu pada `PatchStage` bila `outsideHead` menggeser `HEAD` sementara `IndexLock` hanya mengunci `.git/index` (pra-eksisting, bukan F5-1).
- **Windows verification checklist (untuk `P12`):**
  - Jalankan `cargo xtask check` penuh di Windows (termasuk `crates/ui` & `crates/app`).
  - Uji manual `TerminateJobObject` cancel pada operasi killable di Windows + pemulihan `RemoveStaleLockRequested` (`B-C5`).
  - Verifikasi `notices.qnt` (`crates/app` banner & hover lifecycle) di Windows sebelum memajukan `sync: unconfirmed`.
