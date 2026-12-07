# F6 - Model-to-code replay
Status: in-progress
Depends on: F5
Parallel-safe with: -

## Goal
Interleaving langka yang hampir mustahil dibangkitkan secara acak diambil dari model Quint, lalu dijalankan pada kode sungguhan lewat conformance test level urutan (`crates/harness`). Ini melengkapi F5 dari arah sebaliknya: F5 menangkap kode yang melakukan sesuatu yang tidak ada di model, F6 menangkap kode yang gagal melakukan sesuatu yang diharuskan model.

## Tasks

### Bagian 1: Desain (berhenti untuk persetujuan user)
- [x] **Desain F6 (orchestrator):** dokumentasikan (1) sumber trace & daftar interleaving langka paling bernilai per model (dari temuan F1 & F5), (2) penerjemahan trace 1:1 ke aksi termasuk command scheduler & seam tengah-shell `trace-probe` F5, (3) penilaian dengan twin git + reference Bend + perbandingan state abstrak per langkah (+ spesifikasi 3+ planted bugs), (4) jadwal trace regresi di CI & trace baru berkala, dan (5) usulan crate baru (jika ada).
- [x] **Review silang read-only (keluarga model lain — Claude Opus 5.5):** review Desain Bagian 1 (verdict `REVISI`: 3 blocker, 5 major, 4 minor), seluruh temuan diverifikasi & diterapkan pada desain revisi di bawah; **berhenti** menunggu persetujuan user sebelum Bagian 2.

### Bagian 2: Implementasi (hanya setelah disetujui user)
- [x] **Pengambil trace & kumpulan trace regresi (subagent `extractor`, worktree terpisah):** perintah manual `cargo xtask replay-extract` (+ `replay-fresh`), witness wrapper (+ tes parity aksi), dan 20 trace ITF regresi tersimpan di `specs/quint/replay/traces/`.
- [x] **Penerjemah & pemutar trace (subagent `player`, worktree terpisah):** perluasan seam step-hook opt-in `crates/shell/src/probe.rs` + `runner.rs`, parser ITF pure Rust + `proptest` + unit test penerjemah, command scheduler & pemutar trace (`crates/harness/tests/model_replay.rs`) dengan penilaian twin git, reference Bend, dan state abstrak per langkah.
- [x] **Bukti bisa gagal (planted bugs di kode Rust, lalu dikembalikan):** 6/6 planted bugs (#1a, #1b, #2a, #2b, #3a, #3b) + 2 uji gagal unit (`inline_m5_wrong_expectation_is_caught_at_its_step` & `parity_check_fails_on_drift`) terbukti gagal lalu dikembalikan bersih; #1a dibuktikan hanya tertangkap replay (tidak tertangkap urutan acak `model_based`).
- [x] **Registry, CI, dan `docs/spec/verification.md` (orchestrator):** `REPLAY_TEST` ditambahkan ke `also` Laws 8–13 & 15 di `crates/harness/src/laws.rs`, tabel Fixtures and CI, Bend ↔ Quint map, bagian conformance test level urutan, dan celah terbuka setelah F6.
- [x] **Pemeliharaan akhir (orchestrator):** seluruh 3 area Bend (`diff`, `graph`, `decisions`) dan 6 model Quint diaudit terhadap `49f3492` (`in sync` / `bug` / `blocked`), `sync:` dimajukan hanya untuk yang terkonfirmasi sesuai (`notices.qnt` tetap `unconfirmed` / `blocked`).
- [x] **Review silang akhir (keluarga model lain, seluruh arsitektur verifikasi F0–F6):** Claude Opus 5.5 read-only cross-review; seluruh temuan (pencatatan bukti planted bugs, sinkronisasi 2 daftar gap `verification.md`, kelengkapan Bend ↔ Quint map, pembaruan phase doc & `specs/quint/README.md`) diselesaikan, dan DoD penuh lulus.

## Definition of Done
- Kumpulan trace regresi lulus di CI Linux (`cargo test -p harness --test model_replay`).
- `cargo test -p harness --test laws_registry` lulus.
- `cargo xtask check --core` lulus.
- Semua planted bug tertangkap dan tercatat.
- Semua model Quint dan law Bend punya status pemeliharaan dan `sync:` yang terbaru.
- `docs/spec/verification.md` mencantumkan celah yang masih terbuka setelah F6.

## Out of scope
- Kode produk, kecuali perluasan seam opt-in `trace-probe` di `crates/shell` yang disetujui user pada gerbang Bagian 1 (`specs/BRIEF.md`, "Aturan kesetiaan"; Rule 2: nol logika bisnis di shell).
- Perbaikan bug produk yang sudah tercatat terbuka (`F5-1`, `F5-2`, `F5-3`, `B-R3`, `B-C5`) — perbaikan bug selalu keputusan user pada fase terpisah.
- Pembangunan atau pengujian `crates/ui` / `crates/app` (GPUI) di VPS headless Linux (`AGENTS.md`).

## Handoff notes
- Branch fase: `phase/F6` (dari `main` `ef65f9e`). Dependensi `F5` berstatus `done` (`73e7184` + polish review `ef65f9e`); `cargo test -p harness --test laws_registry` terverifikasi lulus 8/8 sebelum mulai.
- `orchestrator_capabilities` dipanggil di awal F6: `antigravity` (`gemini-4-neon` sebagai orchestrator) dan `claudeAgent` (`claude-opus-5-5`, `claude-sonnet-5-5`, `claude-haiku-5-5`) keduanya tersedia; `codex` tidak terautentikasi.
- Review silang read-only Desain Bagian 1 (ditulis oleh **Gemini 4 Neon**, `756ac0d`) dikerjakan lintas keluarga oleh **Claude Opus 5.5** (`claudeAgent`, `claude-opus-5-5`, effort `medium`, model terkonfirmasi sama): verdict **`REVISI`** (3 blocker, 5 major, 4 minor). Seluruh 12 temuan diverifikasi terhadap kode Rust & model Quint dan diterapkan penuh pada revisi desain di bawah ini:
  - **Blocker 1–3:** Model 1 menggunakan `outsideLock`→`outsideRelease` (bukan `outsideOther`); Kasus #3 (`A7` clobber) yang tak terjangkau di model diganti dengan `m1_patch_stage_stale_diff_refused_in_dispatch` (`A4`/`R15`) dan Kasus #7 dipersempit ke jalur `shAcquire` yang nyata di model; ditambahkan desain **Command Scheduler** eksplisit (`pending_commands`) di `crates/harness` agar `RemoveStaleLock`, `ReadState`, dan `RunGit` dapat dijadwalkan di antara langkah `core::step`.
  - **Major 1–5:** `StepHook` di `probe.rs` meng-clone `Arc` keluar dari borrow `RefCell` + memakai re-entrancy guard `IN_HOOK`, dilarang blocking pada `CancelFlagSet` (mutex `ops` di `runner.rs:185-186`), dan Model 3 memakai rendezvous file sentinel di main thread (`cancel_after_file`, bukan memanggil `App` dari worker thread); Planted Bug #1 difokuskan pada `Commit` (Kasus #2, `runner.rs:637`) + `SequencerRecheck` (Kasus #18, `runner.rs:723`) agar ketiga acuan termasuk twin git gagal; Planted Bug #2a mengubah kedua `WriteRequest::may_kill` (`ops.rs:178`) dan `GitArgs::may_kill` (`ops.rs:495`); batas 1:1 pada Model 3 (`gitStep`/`pc`/`refLock`) & Model 5 (`lockFlip` + pembatasan `nondet` `drops`/`isLatest`/`seenLock`) dinyatakan eksplisit; Kasus #9 menyatakan bahwa logika `skip` di produk hidup di `crates/app/src/session.rs` (salinan di `crates/harness/src/app.rs:358-361`).
  - **Minor 1–4:** toleransi `CheckRefs` antara `UndoSnapStart` dan `UndoSnapDone` (`undo.rs:123`); wrapper `specs/quint/replay/<model>_witnesses.qnt` hanya untuk jalur `quint verify` (+ `initW` + tes CI parity aksi); judul jujur Planted Bug #3; dukungan CI Windows (`#[cfg(unix)]` & path) + `proptest` untuk parser ITF pure Rust (`AGENTS.md`).
- **Keputusan gerbang Bagian 1 terkunci (`docs/DECISIONS.md` 2026-12-07):** Q1 = Setuju (`StepHook` opt-in di `crates/shell/src/probe.rs` dengan clone `Arc` + guard `IN_HOOK`, anti-deadlock `CancelFlagSet`, absen dari `crates/app`); Q2 = A (nol crate baru — parser ITF minimal pure Rust + `proptest` di `crates/harness/src/itf.rs`); Q3 = Setuju (Planted Bug #3 di headless Linux pada lapisan `core` `apply_read` & `enqueue`, lapisan banner `crates/app` tetap checklist Windows); Q4 = A (20 trace regresi di setiap push CI lewat `cargo xtask check --core`, trace baru berkala via perintah manual Linux `cargo xtask replay-fresh` tanpa cron GHA).
- **Implementasi Bagian 2 (commit Rust vs `specs/` dipisah sesuai `specs/BRIEF.md`):**
  - Subagent `extractor` (`claudeAgent` / `claude-opus-5-5`, effort `high`, branch `t3/f6-model-replay-extractor`, cherry-picked ke `phase/F6`): `b02667c` (`specs/quint/replay/*_witnesses.qnt` + 20 trace ITF asli hasil `quint run --mbt`), `decbf0e` (`xtask/src/{replay,json}.rs` — `cargo xtask replay-extract` & `replay-fresh`, `cargo test -p xtask` 25/25 lulus termasuk tes parity `act`/`step` yang terbukti gagal pada drift).
  - Subagent `player` (`claudeAgent` / `claude-opus-5-5`, effort `high`, branch `t3/f6-replay-bagian2-harness`, cherry-picked ke `phase/F6`): `5c07a66` (`crates/shell/src/{probe,runner}.rs` `StepHook` opt-in), `2016296` (`crates/harness/src/{itf,replay}.rs` parser ITF pure Rust + `proptest` & penerjemah 1:1 5 model), `fe5681f` (`crates/harness/src/replay_driver.rs` + `crates/harness/tests/model_replay.rs`).
  - Integrasi orchestrator (**Gemini 4 Neon**): `3fd2cf7` (`specs:` syarat `and obs.ok` pada witness M1 #3), `ff03286` (`harness:` `UserPatchStage`, `OutsideCrash`, Model 2 `tracking=-1` & snapshot sync, Model 4 `rebase_flow` executor + preservasi interner `origins`, Model 5 `Collision`/`Failed`), `49f3492` (`crates/harness/src/laws.rs` `REPLAY_TEST` pada Laws 8–13 & 15), `88f219d` (`rustfmt`), `813d1c2` (`specs:` majukan header `sync:` ke `49f3492`), `06edffc` (`docs/spec/verification.md`).
- **Hasil 20/20 trace regresi (`INVOKE_BEND=required cargo test -p harness --test model_replay`):** seluruh 20 trace regresi + 3 inline tests LULUS. Rincian `disturbed_cases` (kasus F4 Bend satu-langkah yang dilewati karena proses luar mengubah disk di tengah operasi, sementara twin git & perbandingan state ITF tetap memeriksa setiap langkah): `m1_check_to_acquire_outside_index` (2), `m1_commit_check_to_acquire_outside_head` (2), `m1_whole_file_retry_once_then_collision` (4), `m2_outside_fetch_before_read_uses_snap_lease` (1), `m4_sequencer_recheck_catches_outside_change` (1); 15 trace lainnya `disturbed_cases = 0`.
- **Bukti bisa gagal — seluruh 6/6 planted bugs wajib + 2 uji gagal unit tertangkap lalu dikembalikan bersih (`git checkout -- crates/`):**
  1. **Planted Bug #1a (hanya tertangkap replay, TIDAK tertangkap urutan acak `model_based`):** hapus `check_values` di `IndexLock::acquire` (`crates/shell/src/precondition.rs:276`) → **`model_replay` GAGAL** pada 2 trace (`m1_check_to_acquire_outside_index` & `m1_commit_check_to_acquire_outside_head`, keduanya di `step k=8 (action shAcquire): field ok: expected false (model), actual true (code)` — acuan state ITF + twin/Bend), **sedangkan `INVOKE_HARNESS_CASES=16 cargo test -p harness --test model_based` LULUS 4/4 (tidak menangkap bug ini)**.
  2. **Planted Bug #1b (hanya tertangkap replay):** hapus `precondition::check` di `SequencerRecheck` (`crates/shell/src/runner.rs:724-732`) → **`model_replay` GAGAL** pada `m4_sequencer_recheck_catches_outside_change` (`step k=14 (action shellRecheck): field ok: expected false (model), actual true (code)` — acuan state ITF).
  3. **Planted Bug #2a:** ubah `WriteRequest::may_kill` (`crates/core/src/ops.rs:203`) dan `GitArgs::may_kill` (`crates/core/src/ops.rs:495`) agar `Pull` killable (`true`) → **`model_replay` GAGAL** pada `m3_cancel_non_killable_pull_not_killed` (`step k=0 (action init): field killable: expected false (model), actual true (code)` — acuan state ITF).
  4. **Planted Bug #2b (race pasca-mendarat yang nyaris mustahil di urutan acak):** ubah `Job::landed` (`crates/shell/src/runner.rs:793`) selalu `false` → **`model_replay` GAGAL** pada `m3_cancel_lost_race_after_land_keeps_undo` (`step k=5 (action shellPoll): the repo differs from the plain-git twin: app HEAD != twin HEAD` — acuan twin git).
  5. **Planted Bug #3a:** hapus guard `ReadFailed` di `apply_read` (`crates/core/src/step.rs:608`) → **`model_replay` GAGAL** pada `m5_read_failed_clears_on_fresh_keeps_other_errors` (`step k=6 (action readLands): field noticeTag: expected "Failed" (model), actual "None" (code)` — acuan state ITF).
  6. **Planted Bug #3b:** hapus guard `Refused` di `enqueue` (`crates/core/src/step.rs:506`) → **`model_replay` GAGAL** pada `m5_read_failed_clears_on_fresh_keeps_other_errors` (`step k=7 (action userRequest): field noticeTag: expected "Failed" (model), actual "None" (code)` — acuan state ITF).
  7. **Bukti gagal unit lainnya:** perbandingan state ITF per langkah dibuktikan bisa gagal oleh `crates/harness/tests/model_replay.rs::inline_m5_wrong_expectation_is_caught_at_its_step` dan `inline_unknown_action_is_refused`; tes parity tabel `act`/`step` witness dibuktikan bisa gagal pada drift oleh `xtask/src/replay.rs::tests::parity_check_fails_on_drift`.
- **Status pemeliharaan akhir (`sync:` baseline `49f3492`):**
  - `specs/bend/{diff,graph,decisions}/`: **`in sync`** (`bend PROOF.bend --verdict` → `ALL PROOFS CHECK` pada ketiga area; `sync: 49f3492`).
  - `specs/quint/{refresh_vs_user,fetch_vs_local,cancel,notices_core}.qnt`: **`in sync`** (`quint typecheck` + `quint run` 10.000×30 + F6 replay lulus; `sync: 49f3492`).
  - `specs/quint/explore/rebase_flow.qnt`: **`bug`** (3/3 F6 replay lulus & cocok kode di `49f3492`, tetapi `B-R3` `law10NoPushWhileRebasing` masih terbuka di `specs/FINDINGS.md`).
  - `specs/quint/notices.qnt`: **`blocked`** (`sync: unconfirmed (UI on Windows)` — tidak dimajukan karena `crates/app` tidak dapat dibangun/dijalankan di VPS headless Linux).
- **Review silang akhir (seluruh arsitektur verifikasi F0–F6, read-only, Claude Opus 5.5 `medium` pada `06edffc`):** mengonfirmasi pemisahan commit Rust vs `specs/`, nol crate baru, `StepHook` bersih terhadap Rule 2 & `app`, dan konsistensi `sync:`. Menemukan 1 blocker dokumentasi (bukti 6 planted bugs belum dicatat di phase doc saat review) + 2 major (sinkronisasi 2 daftar gap di `verification.md` & pembaruan status phase doc) + 2 minor (Bend ↔ Quint map `shCheckRefs`/`shRebaseCheck`/`shSequencerRecheck` & tanda frozen pada `specs/quint/README.md`) — seluruhnya telah diselesaikan.
- **Checklist verifikasi Windows (headless Linux VPS tidak membangun/menjalankan `ui`/`app`):**
  - Jalankan `cargo xtask check` penuh di Windows (memverifikasi `model_replay` 17/20 trace non-Unix lulus, 3 trace Model 3 mencetak `SKIPPED` yang jelas karena `#[cfg(unix)]`, dan `cargo tree -p app -e features` bebas `trace-probe`).
  - Verifikasi perilaku banner `RepoView::stuck` vs `success` (`specs/quint/notices.qnt`, P20 `C1`–`C4`) dan `B-C5` (`ProcessTree::terminate` leftover lock) di aplikasi Windows native.

---

## Desain Bagian 1 (disetujui user 2026-12-07 — `docs/DECISIONS.md`)

### §1. Sumber Trace & Daftar Interleaving Langka

#### Mekanisme ekstraksi trace dari model Quint
Semua model Quint tetap menjadi sumber kebenaran interleaving (`specs/quint/{refresh_vs_user,fetch_vs_local,cancel,notices_core}.qnt` dan `specs/quint/explore/rebase_flow.qnt`). Pengambilan trace menggunakan dua jalur resmi Quint `0.25.1` (keduanya menghasilkan format standar **ITF JSON**, `.itf.json`):

1. **Jalur utama — `quint run --mbt --out-itf` (simulasi terarah dengan `--invariant "not(<witness>)"` dan `--seed`):**
   - Terverifikasi langsung di VPS dengan Quint `0.25.1`: `--mbt` menyematkan `"mbt::actionTaken": "<namaAksi>"` dan `"mbt::nondetPicks": { ... }` pada **setiap state** dalam `.itf.json` langsung pada model asli (tanpa butuh modul wrapper).
   - Dengan `--seed <tetap>`, ekstraksi 100% deterministik dan cepat (milidetik–detik, tanpa JVM/Apalache), serta menghasilkan label aksi eksak tanpa perlu menebak dari diff state.
2. **Jalur simbolik — `quint verify --apalache-version 0.47.2 --out-itf` (hanya untuk interleaving yang tidak terjangkau simulasi acak):**
   - Dijalankan sekuensial dengan lock port `8822` yang sama seperti `xtask/src/quint.rs` dan `timeout`.
   - Karena `quint verify` tidak memancarkan `mbt::actionTaken`, **khusus untuk model yang memakai jalur `verify`**, disediakan modul wrapper witness tipis `specs/quint/replay/<model>_witnesses.qnt` yang meng-`import` model CI (terverifikasi `quint typecheck` lulus di Quint `0.25.1`) tanpa mengubah 1 baris pun di `specs/quint/*.qnt` (`specs/BRIEF.md`), menambahkan `initW`, `stepW`, variabel ghost `replayAction: str`, serta predikat witness `w_*`.
   - Untuk mencegah drift antara `stepW` di wrapper dan `step` di model asli, ditambahkan tes unit/CI ringan yang memverifikasi himpunan nama aksi pada `stepW` persis sama dengan `step` model aslinya.
3. **Perintah manual ekstraktor:**
   - `cargo xtask replay-extract [--model <nama>] [--case <id>]` — mengekstrak ulang kumpulan trace regresi ke `specs/quint/replay/traces/<model>/<case>.itf.json` berdasarkan manifest terstruktur (`specs/quint/replay/manifest.toml` atau tabel di `xtask/src/replay.rs`) yang mencatat model, witness, jalur (`run`/`verify`), seed/bound, dan commit `sync:`.
   - `cargo xtask replay-fresh [--model <nama>] [--samples <N>]` — mengambil trace acak baru dari model (`quint run --mbt --n-traces <N> --max-steps 30`) ke direktori temporer lalu langsung menjalankannya lewat pemutar trace `crates/harness`, sebagai mode penjelajahan berkala.

#### Daftar 20 interleaving langka paling bernilai (dari temuan F1 & F5)

Seluruh 20 kasus berikut menargetkan perilaku yang **terjangkau di model Quint** dan **harus lulus pada kode sehat saat ini** (berasal dari bug F1 yang telah diperbaiki di P15a–P21 dan invariant F5).
- Celah/bug yang sengaja masih terbuka (`F5-1`, `B-R3`, `B-C5`, UI `notices.qnt`) **tidak** dijadikan kasus regresi hijau yang dilemahkan.
- Skenario shell-half `A7` (proses luar menghapus/menukar `index.lock` yang sedang kita pegang `Ours`) **tidak terjangkau di `refresh_vs_user.qnt`** (dinyatakan eksplisit di `refresh_vs_user.qnt:79-82` karena `outsideLock` mensyaratkan `Free`) — ia tetap dijaga oleh integration test `crates/shell` dan dicatat di celah terbuka, bukan dipaksakan menjadi witness model.

| # | Model | ID Kasus Regresi | Interleaving Langka (Witness) | Sumber F1/F5 & Law/Rule |
|---|---|---|---|---|
| 1 | Model 1 (`refresh_vs_user`) | `m1_check_to_acquire_outside_index` | `FileStage` melewati `shCheckLock` + `shCheckValues`, lalu `outsideLock`→`outsideRelease` (satu proses git luar) mengubah `.git/index` tepat sebelum `shAcquire` → `IndexLock::acquire` menolak (`PreconditionChanged`), git tidak dijalankan | `A1`, `P15b`, `R01c`, Law 12 |
| 2 | Model 1 | `m1_commit_check_to_acquire_outside_head` | `Commit` melewati `shCheckValues` + `shCheckRefs`, lalu `outsideLock`→`outsideRelease` (outside `git commit`) menggeser `HEAD` sebelum `shAcquire` → ditolak sebelum `git commit` berjalan | `A2`, `P15b`, `R01c`, Rule 4 (**target utama Planted Bug #1a**) |
| 3 | Model 1 | `m1_patch_stage_stale_diff_refused_in_dispatch` | `Commit` berjalan sementara `PatchStage` antre membawa `basedOn` lama → setelah `Commit` + `coreStateRead`, `dispatch` menolak `PatchStage` dengan `Refused(StaleDiff)` | `A4`, `P15b`, `R15`, Law 15 |
| 4 | Model 1 | `m1_stale_lock_removal_blocks_dispatch` | Snapshot menunjukkan `HeldByOther`; `userRemoveStaleLock` berjalan (`Removing`, command ditahan di scheduler) sementara `userFileStage` antre → `dispatch` menahan write sampai `shellRemoveLock` + `coreStaleLockRemoved` + baca segar | `A6`, `A7` (core half), `P15a`, Law 12 |
| 5 | Model 1 | `m1_second_remove_lock_while_pending_refused` | `userRemoveStaleLock` kedua saat `fresh == Pending` (baca pasca-hapus belum mendarat) dan `outsideLock` baru aktif → ditolak `Refused(NoStaleLock)`, lock hidup tidak dihapus | `A6`, `P15a`, Law 12 |
| 6 | Model 1 | `m1_whole_file_retry_once_then_collision` | Whole-file `FileStage` menabrak `outsideLock` pada percobaan 1 (retry senyap `retried=true`) lalu menabrak `outsideLock` lagi pada percobaan 2 → berhenti (tidak retry ke-2) dan melaporkan `PreconditionChanged` | `R14`, F5 planted bug #1 |
| 7 | Model 1 | `m1_patch_stage_acquire_collision_not_bug` | `PatchStage` (`ApplyPatchToIndex`) menabrak perubahan luar (`outsideLock`→`outsideRelease` atau `outsideLock` aktif) tepat sebelum `shAcquire` → `shAcquire` berakhir `PreconditionChanged`, bukan `ErrorClass::Bug` (jalur yang nyata di model; di dalam `Ours` tidak ada race index) | `A5`, `P15b`, `R17`, Law 15 |
| 8 | Model 1 | `m1_read_split_lock_appears_mid_read` | `outsideLock` muncul tepat di antara `shellReadIndex` (`ReadHeadIndex`) dan `shellReadLock` (`ReadLock`) → `coreStateRead` melihat `snapLocked=true` sehingga write berikutnya ditahan | Law 11, Law 12 |
| 9 | Model 1 | `m1_undo_snapshot_fails_skips_write` | `outsideLock`→`outsideRelease` mengubah index sebelum `shUndoSnap` pada write bertitik undo → `UndoRunner::snapshot` gagal `PreconditionChanged`, write di-skip dan `coreOpFinished` melaporkan `PreconditionChanged`. *(Catatan: logika skip di produk ada di `crates/app/src/session.rs`; di Linux headless kasus ini menguji `UndoRunner::snapshot` + `core::step` + salinan kontrak `exec_all` di `crates/harness/src/app.rs:358-361`.)* | `P21`, `R01`, Law 8 |
| 10 | Model 2 (`fetch_vs_local`) | `m2_remote_moves_force_push_rejected` | `userRequestFetch` → `shellFetchDone` → `coreStateRead` (`snapTracking=r0`) → `remoteMoves` (`r1`) → `userCommit` → `userRequestPush(force=true)` → ditolak remote (`accepted=false`, lease `r0`) | Law 10, `R06`, `R07` |
| 11 | Model 2 | `m2_outside_fetch_before_read_uses_snap_lease` | `remoteMoves` (`r1`) → `outsideFetch` (`tracking=r1`, sementara `ReadState` ditahan sehingga `snapTracking=r0`) → `userRequestPush(force=true)` memakai lease `r0` (snapshot, bukan disk) → ditolak sampai `coreStateRead` mendarat | `M2-1`, Law 10, `R07` |
| 12 | Model 2 | `m2_fetch_never_moves_local` | `remoteMoves` + `userCommit` + `userRequestFetch` → `shellFetchDone` memperbarui `tracking` tanpa memindahkan `local` | Model 2 `fetchNeverMovesALocalBranch` |
| 13 | Model 3 (`cancel`) | `m3_cancel_killable_commit_in_hook` | `Commit` (`killable=true`, `hasUndo=true`) terhenti di `pre-commit` hook → `userCancel` → `shellCancel` → `shellPoll` → `shellCheckCancel` → `shellOutcome(OCancelled)` → `coreOpFinished`: HEAD/index utuh, tanpa lock, undo diprune (`UPruned`) | Law 13, `R10`, `R04` |
| 14 | Model 3 | `m3_cancel_lost_race_after_land_keeps_undo` | `Commit` (`killable=true`, `hasUndo=true`) sudah mendarat di HEAD lalu terhenti di `post-commit` hook → `userCancel` → `shellCancel` → `shellCheckCancel` → `landed() == true` → `shellOutcome(OSucceeded)` → `coreOpFinished` menjaga undo (`UKept`) | `B-C2`, `P16`, `R11`, Law 8, Law 13 (**target Planted Bug #2b**) |
| 15 | Model 3 | `m3_cancel_non_killable_pull_not_killed` | `Pull` (`killable=false`, `hasUndo=true`) sedang berjalan → `userCancel` diabaikan (`core=CRunning`, `cancelCmd=false`), tidak ada `CancelFlagSet`/`CancelSignalled`, operasi selesai utuh/resumable | `B-C1`, `B-C4`, `P16`, `R10`, Law 13 (**target Planted Bug #2a**) |
| 16 | Model 4 (`explore/rebase_flow`) | `m4_queued_skip_refused_on_swapped_origin` | Rebase paused pada cabang `a` (step 1/2), `userSkip` antre saat `ReadState` ditahan di scheduler; proses luar `outsideAbort` + rebase cabang `b` (step 1/2) → `coreStateRead` → `dispatch` menolak `Skip` karena `origin` beda | `B-R1`, `P17`, `R05a`, Law 9 |
| 17 | Model 4 | `m4_conflict_abort_not_swallowed_by_draft` | Draft rebase terbuka (`REditing`) + proses luar memicu konflik `DMerging` → `userAbort` meng-abort merge (`MERGE_HEAD` hilang), sedangkan `userRebaseCancel` hanya menutup draft | `B-R2`, `P17` |
| 18 | Model 4 | `m4_sequencer_recheck_catches_outside_change` | `RebaseContinue` melewati `shellCheck` (`RebaseCheck`), lalu proses luar mengubah index/state tepat sebelum `shellRecheck` (`SequencerRecheck`) → ditolak sebelum `git rebase --continue` | `R05b`, `runner.rs:723` (**target utama Planted Bug #1b**) |
| 19 | Model 5 (`notices_core`) | `m5_read_failed_clears_on_fresh_keeps_other_errors` | (a) `readFails` → `Notice::ReadFailed` → `diskChanged` → `readLands(Fresh)` membersihkan `ReadFailed`; (b) error notice non-`ReadFailed` (`Failed`/`Collision`) bertahan melewati `readLands(Fresh)` dan `userRequest` baru | `C1`, `P20`, `R23`, `R24`, `R25` (**target Planted Bug #3**) |
| 20 | Model 5 | `m5_double_collision_surfaces_notice_no_third_try` | Whole-file `Stage` tabrakan ke-1 (`lockFlip` / `HoldLock` → retry senyap, `notice=None`) → tabrakan ke-2 (`retry=-1`, `notice=Collision`) → `userDismiss` membersihkan notice | `R14`, `R25` |

---

### §2. Penerjemahan Trace ke Aksi, Command Scheduler & Perluasan Seam Tengah-Shell

#### Prinsip 1:1 & batasan eksplisit per model
- Setiap langkah trace ITF `(action, nondetPicks, targetState)` diterjemahkan ke **tepat satu** aksi konkret pada pemutar (`crates/harness/src/replay.rs`). Label aksi yang tidak ada dalam tabel pemetaan langsung memicu **panic** (`unknown model action`), tanpa fallback diam-diam.
- Aksi `quiescent` dan `coreOther` ditolak pada trace regresi (pada mode `replay-fresh`, `quiescent` hanya diverifikasi sebagai stutter tanpa mengubah state kode/disk).
- **Dua batasan non-1:1 yang dinyatakan secara jujur:**
  1. **Model 3 (`cancel.qnt`):** sub-langkah internal proses OS git (`gitStep`, `pc`, `refLock`, `cancel.qnt:153-180`) tidak dapat diamati atau dipaksa satu-per-satu di dalam `git commit` nyata. Oleh karena itu, witness Model 3 membatasi titik cancel pada titik yang dapat dipin oleh hook (`pre-commit` = sebelum publish, `post-commit` = sesudah publish), dan pembanding state melewati `pc`/`refLock` sambil memverifikasi seluruh variabel teramati (`core`, `cancelCmd`, `cancelFlag`, `termSent`, `landed`, `outcome`, `undo`, `indexLock`, `ref`, `index`).
  2. **Model 5 (`notices_core.qnt`):** pilihan `nondet` model (`drops`, `isLatest`, `seenLock` pada `notices_core.qnt:286-320`) dibatasi pada witness agar sesuai dengan hasil yang dapat diproduksi kode nyata (`drops == 0` saat tidak ada op antre yang ditolak, `isLatest == true` untuk read tunggal aktif, `seenLock == diskLock`).

#### Command Scheduler di `crates/harness` (menjawab interleaving antar-command)
`App::exec` (`crates/harness/src/app.rs:294`) saat ini mengeksekusi setiap `Command` langsung secara sinkron (kecuali `defer_reads` untuk `ReadState`). Untuk memutar interleaving yang menunda `RemoveStaleLock`, `ReadState`, `SnapshotForUndo`, atau `RunGit` di antara beberapa langkah `core::step` (Kasus #4, #5, #8, #11, #16), pemutar F6 menggunakan **Command Scheduler eksplisit** (`ReplayDriver` di `crates/harness/src/replay.rs`, berbagi `Recorder` F4 dan twin git dengan `App`):
- Setiap pemanggilan `core::step(state, event)` **tidak** langsung mengeksekusi `Command` yang dikembalikan, melainkan menyimpannya di `pending_commands: VecDeque<Command>` (dikategorikan berdasarkan jenis: `ReadState`, `RemoveStaleLock`, `SnapshotForUndo`, `WriteOp`, `CancelOp`, `PruneUndo`).
- `Command` hanya dieksekusi tepat ketika langkah shell yang bersesuaian (`shellReadIndex`, `shellRemoveLock`, `shUndoSnap`, `shCheckLock`/`shAcquire`, dst.) muncul di trace ITF.
- Urutan `Event` balikan (`StateRead`, `StaleLockRemoved`, `UndoSnapshotTaken`, `OpFinished`) disimpan di `pending_events` dan diserahkan ke `core::step` tepat ketika langkah core yang bersesuaian (`coreStateRead`, `coreStaleLockRemoved`, `coreUndoSnapshotTaken`, `coreOpFinished`) muncul di trace ITF.

#### Perluasan seam `crates/shell/src/probe.rs` (aman terhadap Rule 2, deadlock, & re-entrancy)
Di F5, `crates/shell/src/probe.rs` menyediakan `probe::emit(step: ShellStep) -> ()` di bawah Cargo feature opt-in `trace-probe` (off by default, absen dari `crates/app`, diverifikasi `cargo tree -p app -e features`). Untuk menyuntikkan aksi `outside*` **tepat di tengah operasi shell** (mis. `outsideLock`→`outsideRelease` antara `CheckValues` dan `LockAcquire`, atau `outsideLock` antara `ReadHeadIndex` dan `ReadLock`, atau antara `RebaseCheck` dan `SequencerRecheck`), F6 memperluas `probe.rs` secara minimal:

```rust
pub type StepHook = Arc<dyn Fn(&ShellStep) + Send + Sync>;
```
- `probe::install_with_hook(sender: Option<Sender<ShellStep>>, hook: Option<StepHook>) -> ProbeGuard` (mewarisi `sender` & `hook` ke worker thread `GitRunner::run`).
- **Keamanan `RefCell` & re-entrancy:** Di `probe::emit(step: ShellStep)`:
  1. Clone `Option<StepHook>` keluar dari `SINK.with(...)` sebelum borrow `RefCell` dilepas.
  2. Gunakan flag thread-local `IN_HOOK: Cell<bool>` (dengan RAII reset guard) sehingga jika hook memanggil fungsi shell lain yang juga memanggil `probe::emit` (mis. `remove_index_lock` di `precondition.rs:750`), hook tidak re-enter dan tidak pernah panic pada borrow `RefCell`.
- **Keamanan Rule 2:** `emit` tetap mengembalikan `()` (unit); secara statis mustahil mengubah keputusan, error, atau alur kontrol di `shell`.
- **Aturan anti-deadlock & `!Send` `App`:**
  - `StepHook` **dilarang** melakukan blocking wait terhadap worker thread pada `ShellStep::CancelFlagSet` (karena `GitRunner::cancel` memegang mutex `ops` di `runner.rs:185-186` sementara worker membutuhkan mutex yang sama di `runner.rs:170`).
  - `StepHook` pada worker thread **tidak pernah** memanggil `core::step` atau menyentuh `App` (`App` bukan `Send`). Hook hanya menjalankan mutasi OS/git luar (`outside*` pada filesystem/repo) atau mengirim sinyal non-blocking.
  - Khusus **Model 3 (`cancel`)**, seluruh aksi `userCancel` (`Event::OpCancelRequested`) dan `shellCancel` (`GitRunner::cancel`) dipicu dari **main thread** menggunakan rendezvous file sentinel (memperluas pola `cancel_after_file` yang sudah ada di `crates/harness/src/app.rs:383-391` + `pre-commit`/`post-commit` hook).
- **Toleransi probe internal `try_snapshot`:** `UndoRunner::try_snapshot` memancarkan `CheckRefs` di antara `UndoSnapStart` dan `UndoSnapDone` (`crates/shell/src/undo.rs:123`); pencocokan probe pada `shUndoSnap` menoleransi `CheckRefs` internal tersebut (konsisten dengan F5 `trace.rs`).

#### Tabel pemetaan kebalikan 1:1 (ringkas per model)

| Model | Aksi Model (ITF) | Aksi Kode Nyata (`crates/harness`) |
|---|---|---|
| **Model 1** | `userFileStage` / `userPatchStage` / `userCommit` / `userDiscardPatch` / `userDiscardPath` / `userUndo` / `userRunGitPlain` | Kirim `Event::{FileRequested, StageRequested, CommitRequested, DiscardRequested, UndoRequested, ...}` ke `core::step` (command masuk `pending_commands`) |
| | `userCancelQueued` / `userRemoveStaleLock` / `userRefresh` / `watcherFire` | Kirim `Event::{OpCancelRequested, RemoveStaleLockRequested, RefreshRequested, DiskChanged}` ke `core::step` |
| | `shellReadIndex` → `shellReadLock` → `coreStateRead` | Jalankan `Command::ReadState` (dengan `StepHook` pada `ReadHeadIndex` bila ada `outsideLock` di antaranya) lalu serahkan `Event::StateRead` ke `core::step` |
| | `shUndoSnap` → `coreUndoSnapshotTaken` | Jalankan `Command::SnapshotForUndo` (toleransi `CheckRefs` internal `undo.rs:123`) lalu serahkan `Event::UndoSnapshotTaken` (atau `OpFinished` bila gagal) |
| | `shCheckLock` / `shCheckValues` / `shCheckRefs` / `shCheckStash` / `shRebaseCheck` / `shSequencerRecheck` / `shAcquire` / `shGitCheck` / `shGitRun` / `shVerify` / `shInstall` / `shWorktreeInstall` / `shLockRelease` | Diverifikasi 1:1 terhadap aliran `ShellStep` yang dipancarkan runner shell; setiap `outsideLock`→`outsideRelease` / `outsideWorktreeEdit` di antaranya disuntikkan via `StepHook` tepat setelah probe sebelumnya |
| | `coreOpFinished` / `shellRemoveLock` / `coreStaleLockRemoved` | Serahkan `Event::OpFinished` / eksekusi `Command::RemoveStaleLock` / serahkan `Event::StaleLockRemoved` |
| | `outsideWorktreeEdit` / `outsideLock` / `outsideRelease` / `outsideCrash` | Mutasi nyata di repo (`fs::write`, tulis `.git/index.lock`, jalankan `git add`/`git commit` eksternal + lepas lock, atau tinggalkan lock stale) + sinkronkan twin git |
| **Model 2** | `remoteMoves` / `outsideFetch` / `userCommit` | Push dari klon ke-3 ke bare remote / `git fetch` luar / commit lokal |
| | `userRequestFetch` / `userRequestPush` | Kirim `Event::{FetchRequested, PushRequested { force }}` ke `core::step` |
| | `shellFetchDone` / `shellPushDone` / `coreOpFinished` / `coreStateRead` | Eksekusi `Command::RunGit` (`Fetch`/`Push`), serahkan `Event::OpFinished`, lalu eksekusi `Command::ReadState` → `Event::StateRead` |
| **Model 3** | `init(killable, hasUndo)` | Siapkan operasi `Commit` (`killable=true`, `pre-commit` atau `post-commit` hook sesuai `landed` target) atau `Pull` (`killable=false`) dengan/tanpa titik undo |
| | `userCancel` → `shellCancel` → `shellPoll` → `shellCheckCancel` → `shellOutcome` → `coreOpFinished` | Main thread memicu `Event::OpCancelRequested` & `GitRunner::cancel` via rendezvous file sentinel (`cancel_after_file`) → verifikasi probe `CancelFlagSet`, `CancelPoll`, `CancelSignalled`, `ShellOutcome` → `Event::OpFinished` |
| | `gitStep` / `gitFails` / `gitDies` | Dipin oleh fase hook (`pre-commit` vs `post-commit` vs exit gagal); `pc`/`refLock` tidak dibandingkan (lihat batasan di atas) |
| **Model 4** | `userEditPlan` / `userStartRebase` / `userContinue` / `userSkip` / `userAbort` / `userRebaseCancel` / `userResolve` / `userReplay` / `userForcePush` | Kirim event rebase/konflik/push terkait ke `core::step` |
| | `shellUndoSnapshot` / `shellCheck` / `shellRecheck` / `gitRun` / `shellRead` | Eksekusi command shell dari `pending_commands` dengan verifikasi probe `RebaseCheck` / `SequencerRecheck` / `GitSpawned` + `StepHook` untuk gangguan `outside*` |
| | `outsideContinue` / `outsideSkip` / `outsideResolve` / `outsideAbort` / `outsideRebaseDir` / `outsideMerge` | Jalankan perintah `git` eksternal yang bersesuaian di repo nyata |
| **Model 5** | `userRequest` / `userRefused` / `userCancel` / `userRemoveLock` / `userDismiss` / `opFinished` / `readFails` / `readLands` / `diskChanged` / **`lockFlip`** | Kirim event terkait ke `core::step` + `lockFlip` membuat/menghapus `.git/index.lock` eksternal; `drops`/`isLatest`/`seenLock` dibatasi pada nilai yang dapat direalisasikan kode nyata |

**Tes unit & `proptest` penerjemah (`crates/harness/src/itf.rs` & `crates/harness/src/replay.rs`):**
- Sesuai `AGENTS.md` (*"New pure logic gets `proptest` (prove each test can fail once)"*), parser ITF pure Rust dilengkapi **`proptest`** round-trip & fuzz (JSON string escaping, integer `#bigint` positif/negatif, nested `#set`/`#tup`/`tag`+`value`, dan penolakan input rusak).
- Unit test penerjemah memverifikasi setiap label aksi valid di 5 model memetakan ke tepat satu rencana aksi dan label asing (`"unknownAction"`) ditolak keras.

---

### §3. Penilaian (Oracles) & Rencana Bukti Bisa Gagal (Planted Bugs)

Setiap trace yang diputar oleh `crates/harness/tests/model_replay.rs` dinilai serentak oleh **tiga acuan**:

1. **Twin git (oracle isi repo):** setelah setiap langkah stabil (setiap titik tenang pasca-`coreOpFinished` / `coreStateRead` / `outside*`), bandingkan isi index (`ls-files --stage --debug`), `HEAD`, semua branch & remote ref, isi worktree, dan ketiadaan `index.lock` tertinggal terhadap repo twin git.
2. **Reference Bend (`specs/bend/decisions/RUN.bend`, Linux):** `ReplayDriver` tetap menyalakan `Recorder` F4 selama replay; pada teardown setiap trace replay, seluruh titik keputusan (`R01`–`R06`, `R10`, Law 15) dikirim dalam 1 batch ke `specs/bend/decisions/RUN.bend` (wajib lulus saat `INVOKE_BEND=required` di CI Linux; skip jelas di Windows/macOS).
3. **Perbandingan state abstrak vs state model ITF di setiap langkah:** pada setiap langkah `k` (`0..len(states)`), pemutar memproyeksikan state nyata (disk + `core::RepoState` + hasil `ShellStep`) menggunakan pemetaan ID interned yang konsisten dengan F5 `crates/harness/src/trace.rs`, lalu membandingkan seluruh field teramati terhadap `states[k]` di file ITF (kecuali `pc`/`refLock` internal git pada Model 3). Ketidakcocokan pada langkah `k` langsung menggagalkan tes dengan mencetak nama file ITF, langkah `k`, aksi model, nilai diharapkan (ITF), dan nilai aktual (kode).

#### Spesifikasi 3+ Planted Bugs Wajib (Bagian 2)

| # | Bug yang Ditanam di Kode Rust (lalu dikembalikan) | Kasus Replay yang Menangkap | Acuan yang Gagal & Nilai Tambah vs Urutan Acak |
|---|---|---|---|
| **1** | **Shell menjalankan git tanpa mengecek ulang setelah proses luar menulis:** **(1a)** hapus pengecekan ulang `HEAD`/`index` di dalam `IndexLock::acquire` (`crates/shell/src/precondition.rs`) pada jalur `Commit` (`runner.rs:637`, di mana `run_commit` tidak memverifikasi ulang `HEAD` setelah `acquire` — berbeda dari `staging.rs:264` yang masih punya `lock.verify`), **dan (1b)** hapus `SequencerRecheck` di `crates/shell/src/runner.rs:723` | `m1_commit_check_to_acquire_outside_head` (#2) & `m4_sequencer_recheck_catches_outside_change` (#18) | **Ketiga acuan gagal** (twin git melihat commit mendarat pada `HEAD` asing / rebase berjalan di atas state berubah, Bend `R01`/`R05b` gagal, dan state ITF tidak cocok). **Hanya tertangkap replay (tidak tertangkap urutan acak `model_based`)**: urutan acak hanya menyuntikkan gangguan *sebelum* `precondition::check`, tidak pernah di celah sub-milidetik antara `CheckValues` dan `LockAcquire` / `SequencerRecheck`. |
| **2** | **Cancel di tengah operasi meninggalkan state yang tidak bisa dilanjutkan atau dipulihkan:** **(2a)** ubah **kedua** `WriteRequest::may_kill()` (`crates/core/src/ops.rs:178`) **dan** `GitArgs::may_kill()` (`crates/core/src/ops.rs:495`, dipakai `runner.rs:141`) agar `Pull` menjadi killable (`true`); **dan (2b)** ubah `Job::landed()` (`crates/shell/src/runner.rs`) / `finish_undo` (`crates/core/src/step.rs`) agar commit yang sudah mendarat kehilangan undo point saat cancel | `m3_cancel_non_killable_pull_not_killed` (#15) & `m3_cancel_lost_race_after_land_keeps_undo` (#14) | **(2a)** core masuk `CCancelling`, shell membunuh `git pull`, Bend `R10` + state ITF + kondisi repo gagal; **(2b)** `outcome`/`undo` menjadi `OCancelled`/`UPruned` alih-alih `OSucceeded`/`UKept` (gagal pada Bend `R04` + state ITF). **Menangkap race deterministik yang nyaris mustahil di urutan acak.** |
| **3** | **Notice error terhapus oleh sukses baca (`apply_read`) atau permintaan baru (`enqueue`) (lapisan `core` di Linux):** **(3a)** ubah `apply_read` (`crates/core/src/step.rs:608`) menjadi `state.notice = None;` tanpa guard `ReadFailed` (sehingga sukses baca `StateRead` menimpa error notice), **dan (3b)** ubah `enqueue` (`crates/core/src/step.rs:506`) menjadi `state.notice = None;` tanpa guard `Refused` | `m5_read_failed_clears_on_fresh_keeps_other_errors` (#19) | State ITF langsung gagal (`notice.tag` menjadi `"None"` alih-alih mempertahankan error). **Catatan transparansi:** di `crates/core/src/step.rs:437-449`, `state.notice` adalah slot tunggal yang memang sengaja diganti oleh `Event::OpFinished(Succeeded)`; perlindungan agar *banner* error (`RepoView::stuck`) tidak tertimpa *banner* sukses operasi lain (`RepoView::success`) berada di `crates/app/src/repo_view.rs` (`specs/quint/notices.qnt`, P20 `C2`), yang tidak bisa di-build/run pada VPS headless Linux (`AGENTS.md`) dan tetap pada checklist Windows. |

---

### §4. Jadwal & Integrasi CI

1. **Kumpulan trace regresi tetap (setiap push di CI Linux — dan ikut berjalan di Windows/macOS):**
   - 20 file `.itf.json` disimpan di `specs/quint/replay/traces/<model>/<case>.itf.json` (~3–25 KB per file).
   - Dijalankan oleh `cargo test -p harness --test model_replay` — otomatis terpanggil pada setiap push di CI Linux (`cargo xtask check --core` dengan `INVOKE_BEND=required`), macOS (`core`), dan Windows (`ci.yml:66-68`, `cargo xtask check`).
   - Karena file ITF sudah tersedia di repo, job CI `core`/`windows` **tidak** perlu memasang Quint, Node, Java, atau TLC.
   - **Portabilitas Windows (`ci.yml:66-68`):** kasus Model 3 yang bergantung pada sinyal POSIX (`SIGTERM` + shell hook) diberi `#[cfg(unix)]` (dicatat di checklist Windows), dan seluruh pembacaan path fixture ITF menggunakan `Path::join` / pembanding path ter-normalisasi agar lulus bersih di Windows juga.
2. **Trace baru berkala dari model:**
   - Disediakan lewat perintah manual Linux **`cargo xtask replay-fresh [--model <nama>] [--samples <N>]`** (mengambil trace baru dari `quint run --mbt --max-steps 30`, diputar langsung lewat `crates/harness`).
   - Konsisten dengan `docs/DECISIONS.md` 2026-12-07 Q4 (F5): **tanpa cron / tanpa workflow GitHub Actions baru** (opsi cron tetap ditawarkan di Q4 di bawah bila user menghendakinya).

---

### §5. Usulan Crate Baru

- **Rekomendasi: TIDAK ada crate baru** di luar tabel build-vs-library `docs/PRD.md`.
  - Parser JSON/ITF minimal (~220 baris pure Rust, tanpa `unsafe`) ditulis langsung di `crates/harness/src/itf.rs`, lengkap dengan **`proptest`** dan unit test (mematuhi `AGENTS.md`).
  - Konsisten dengan `xtask` (nol dependensi eksternal) dan F5 (`DECISIONS.md` 2026-12-07).
- **Alternatif (bila user lebih memilih crate):** menambahkan `serde` + `serde_json` khusus pada `crates/harness/Cargo.toml` (keduanya sudah ada transitif di `Cargo.lock`, tetapi tidak tercantum di tabel build-vs-library PRD).

---

### §6. Pertanyaan Gerbang Bagian 1 (Menunggu Persetujuan User)

1. **Q1 — Perluasan seam `crates/shell/src/probe.rs` (`StepHook`):** Apakah disetujui memperluas modul opt-in `trace-probe` di `crates/shell/src/probe.rs` dengan `StepHook` (`Arc<dyn Fn(&ShellStep) + Send + Sync>`, mengembalikan `()`, clone keluar dari `RefCell` + guard re-entrancy `IN_HOOK`, dilarang blocking pada `CancelFlagSet`, tetap absen dari `crates/app` lewat guard `cargo tree -p app -e features`)?
2. **Q2 — Crate baru untuk membaca ITF:** Pilih **(A — Rekomendasi)** nol crate baru dengan parser ITF minimal pure Rust + `proptest` di `crates/harness/src/itf.rs`, atau **(B)** tambah `serde` + `serde_json` ke `crates/harness/Cargo.toml`?
3. **Q3 — Cakupan Planted Bug #3 di headless Linux:** Apakah disetujui memverifikasi Planted Bug #3 di Linux pada lapisan `core` (`apply_read` tidak menghapus error non-`ReadFailed` + `enqueue` tidak menghapus `Failed`), sembari mencatat secara eksplisit bahwa lapisan banner `RepoView::stuck` vs `success` (`crates/app`, `notices.qnt`) tetap pada checklist Windows?
4. **Q4 — Jadwal trace baru berkala:** Pilih **(A — Rekomendasi, konsisten dengan F5 Q4)** perintah manual Linux `cargo xtask replay-fresh` tanpa cron GHA (sementara 20 trace regresi tetap jalan di setiap push CI lewat `cargo xtask check --core`), atau **(B)** tambahkan workflow cron mingguan di GitHub Actions untuk `replay-fresh`?
