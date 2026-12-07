# F5 - Trace validation
Status: in-progress
Depends on: F4
Parallel-safe with: -

## Goal
Trace abstrak dari conformance test level urutan dicek terhadap model Quint, sehingga kode yang melakukan sesuatu yang tidak ada di model langsung ketahuan; `quint verify` (Apalache dan OpenJDK 17, keduanya dipin) berjalan berkala di CI. Scope model mencakup tiga model CI dan model untuk aturan berstatus **kebijakan** di `specs/CLASSIFICATION.md`.

## Tasks

### Bagian 1: Spike mekanisme dan desain (berhenti untuk persetujuan user)
- [x] **Spike mekanisme trace validation (subagent worktree):** verifikasi di VPS bagaimana trace dicek terhadap model Quint (kandidat utama: `quint compile --target tlaplus` + TLC, serta cek kemampuan native Quint `0.25.1` / Apalache `0.47.2`), buat contoh kecil end-to-end (1 trace valid diterima, 1 trace tidak valid ditolak), dan catat versi persis semua alat.
- [x] **Desain F5 (orchestrator):** dokumentasikan (1) mekanisme trace validation & versi alat, (2) pemetaan pengamatan → variabel model & aksi kode → aksi model untuk semua model (tanpa menggabungkan langkah terpisah), (3) titik pengamatan termasuk desain seam tes `shell` (bila perlu, tanpa logika bisnis di shell — Rule 2), (4) daftar pembaruan model dari kode (Model 1–3 + model kebijakan `CLASSIFICATION.md`), (5) jadwal & perintah tunggal trace validation + `quint verify`, (6) usulan crate baru (bila ada).
- [x] **Review silang read-only (keluarga model lain):** fokus pada pemetaan yang menggabungkan langkah terpisah di kode dan aksi kode tanpa padanan di model; revisi desain lalu berhenti menunggu persetujuan user.

### Bagian 2: Implementasi (hanya setelah persetujuan user)
- [ ] Perbarui Model 1–3 sesuai daftar desain & kendali perubahan `specs/BRIEF.md` (kegagalan invariant = temuan di `specs/FINDINGS.md`, jangan lemahkan invariant; model CI yang gagal disimpan di `specs/quint/explore/` sampai diputuskan user).
- [ ] Tambahkan model kebijakan baru dari `specs/CLASSIFICATION.md` ke `specs/quint/` dengan catatan cakupan.
- [ ] Implementasikan perekaman trace abstrak di `crates/harness` mengikuti pemetaan desain (+ seam tes yang disetujui).
- [ ] Sediakan perintah tunggal trace validation + job berkala di CI, serta `quint verify` berkala untuk semua model CI dengan Java & Apalache yang dipin.
- [ ] Bukti bisa gagal (planted bug di kode Rust, lalu dikembalikan): retry 2×, aksi kode tanpa padanan di model, dan urutan dua langkah ditukar.
- [ ] Perbarui `crates/harness/src/laws.rs`, `docs/spec/verification.md`, dan majukan `sync:` untuk semua model yang terkonfirmasi sesuai; jalankan DoD penuh dan review silang akhir atas seluruh diff.

## Definition of Done
- Perintah trace validation lulus di VPS untuk semua model yang dicakup.
- `quint verify` lulus untuk semua model CI dalam batas yang tercatat, atau kegagalannya tercatat sebagai bug di `specs/FINDINGS.md`.
- `cargo test -p harness --test laws_registry` lulus.
- `cargo xtask check --core` lulus.
- Semua planted bug tertangkap dan tercatat.

## Out of scope
- Kode produk, kecuali seam pengamatan tes khusus di `shell` yang disetujui user pada gerbang Bagian 1 (`specs/BRIEF.md`, "Aturan kesetiaan"; Rule 2: tanpa logika bisnis di shell).
- Fase F6 (model-to-code replay) atau perbaikan bug produk baru yang ditemukan saat memodelkan (dicatat di `specs/FINDINGS.md` untuk fase terpisah).

## Handoff notes
- Branch fase: `phase/F5` (dari `main` `e5a0795`). Dependensi `F4` (`da63bc2`, ditambah `P21` `2beb3d9` + cleanup `e5a0795`) seluruhnya `done` dan lulus DoD (`bend specs/bend/decisions/PROOF.bend --verdict` → `ALL PROOFS CHECK`).
- Spike mekanisme Bagian 1 dikerjakan oleh **Claude Opus 5.5** (`claudeAgent`, `claude-opus-5-5`, effort `high`, model terkonfirmasi sama) di worktree terpisah (`9419dda`, cherry-picked ke `phase/F5` sebagai `347ab14`), dan diverifikasi ulang langsung oleh orchestrator (**Gemini 4 Neon**, `antigravity`, `gemini-4-neon`): `./run-tlc.sh traces/valid_*.ndjson` → exit 0 (1,4 dtk TLC); `./run-tlc.sh traces/*.ndjson` → exit 1 (5/5 invalid tertolak dengan nomor baris dan state terakhir, 1,5 dtk TLC).
- Review silang read-only Desain Bagian 1 (yang ditulis orchestrator **Gemini 4 Neon**) dikerjakan lintas keluarga oleh **Claude Opus 5.5** (`claudeAgent`, `claude-opus-5-5`, effort `medium`; model terkonfirmasi sama) pada `d2b165d`: verdict **REVISI** (2 blocker, 7 major, 6 minor). Seluruh 15 masukan diverifikasi terhadap kode Rust nyata dan diterapkan pada revisi desain di bawah ini.

---

## Desain Bagian 1 (revisi pasca review silang — menunggu persetujuan user)

### §1. Mekanisme Trace Validation & Versi Alat

Detail empiris lengkap ada di `specs/quint/explore/f5-trace-spike/REPORT.md` (commit `347ab14`).

**Mekanisme terpilih: `quint compile --target tlaplus` + TLC 1.8.0 (satu proses JVM per batch model).**
1. Setiap model Quint di `specs/quint/<model>.qnt` dikompilasi sekali per eksekusi dengan `timeout 300 quint compile --target tlaplus` (sekuensial karena server Apalache Quint mengikat port `8822`).
2. Modul bantu Apalache (`Apalache.tla`, `Variants.tla`, `__apalache_folds.tla`, `__apalache_internal.tla`) diekstrak dari `apalache.jar` milik instalasi Quint yang sudah dipin.
3. Setiap model punya satu wrapper TLA+ tipis di `specs/quint/trace/<Model>Trace.tla` (+ `.cfg`) yang `EXTENDS` hasil kompilasi `.tla` + `Json` + `IOUtils`. Wrapper **tidak mengandung logika model**:
   - Memetakan setiap label aksi pada baris NDJSON ke **tepat satu** aksi model lewat `CASE ... [] OTHER -> FALSE` (tanpa catch-all; label tak dikenal langsung gagal).
   - Memeriksa observasi parsial dengan `IF <field> \in DOMAIN line THEN ... ELSE TRUE` (bukan `\/`, karena di TLA+ `\/` bercabang nondeterministik alih-alih short-circuit).
   - Mengonsumsi tepat 1 baris trace per langkah teramati `TraceNext` sehingga dua langkah kode tidak pernah bisa lebur menjadi satu langkah model (dan sebaliknya). Pengecualian tunggal yang eksplisit: pada Model 3 (`CancelTrace.tla`), sub-langkah internal proses OS git yang tak teramati (`gitStep`/`gitDies`) diizinkan sebagai closure terbatas di antara dua langkah teramati, sementara setiap langkah core/shell tetap 1 baris = 1 langkah.
   - Menilai seluruh batch trace (mis. 256 urutan dari `crates/harness`) dalam **satu** run TLC (`-workers 1 -deadlock`) via `POSTCONDITION`: exit `0` jika semua trace `ACCEPTED`, exit `1` jika minimal satu `REJECTED` (mencetak nama file, nomor baris gagal, isi baris, alasan, nomor baris terakhir yang cocok, dan state model terakhir).
4. **Mengapa opsi native Quint ditolak (terbukti di spike):**
   - `quint test`: menolak 4/4 trace valid ketika aksi mengandung `nondet` (memilih satu nilai acak tanpa backtracking).
   - `quint run`: berbasis sampling acak, exit code terbalik (`1` = diterima), dan gagal tanpa nomor baris.
   - `quint verify` (Apalache): 10–15 dtk *per trace* (256 trace ≈ 45–60 menit per model), exit `1` untuk diterima maupun ditolak, dan salah meloloskan observasi keliru pada baris terakhir.
5. **Kompatibilitas & performa terukur di VPS:** seluruh 7 model Quint yang ada (3 CI + 4 explore, termasuk ADT sum types dengan payload, record, `List`, `Set`, `match`, `foldl`) berhasil dikompilasi ke TLA+ dan hasil simulasi TLC cocok 100% dengan `quint run`. Waktu TLC untuk 1 trace = 1,4–1,5 dtk; **batch 256 trace = 2,7 dtk** (+ ~6–9 dtk kompilasi satu kali per model).

**Versi alat (dipin ketat dengan SHA-256; tidak ada JAR di git repo):**

| Alat | Versi terverifikasi di VPS | Lokasi / Pin |
|---|---|---|
| Quint | `0.25.1` (Node `v22.23.5`) | `~/.local/node22/bin/quint` (dipin di `quint.yml`) |
| OpenJDK | `17.0.21.1` (`17.0.21.1+2-1-24.04.1-Ubuntu`) | `/usr/bin/java` (`openjdk-17-jre-headless`) |
| Apalache | `0.47.2` (build `def5e8e`) | `~/.quint/apalache-dist-0.47.2/apalache/lib/apalache.jar`, sha256 `1b8b509aa52bc75ebc125e22227574742daeb20db569e54878c8c007e7229805` |
| TLC | `v1.8.0` prerelease `rev: ee917f6` | `tla2tools.jar`, sha256 `28db9aefb82351b746c3d87cfab58a9c82ae704ebcc9ee7544b79e68462d6f1b` *(lihat Q1: perlu mirror imutabel; 1.7.4 stabil tidak punya `POSTCONDITION`)* |
| CommunityModules | `202611060952` (deps jar) | `CommunityModules-deps-202611060952.jar`, sha256 `a3b27c40f1fb5085f30c6ead37e918457f8cfc62c1e50a1dc668ef592ad2b5fb` |

**Aturan batas pencarian (`MaxRequests` / `MaxOutside` / budget) agar trace panjang tidak tertolak palsu:**
- Batas pencarian buatan untuk `quint verify` (`MaxRequests`, `MaxOutside`, `userBudget`, `outsideBudget`) diletakkan **hanya pada `action step`** (yang dipakai `quint run` & `quint verify`), **bukan** di dalam aksi bernama individual (`userFileStage`, `outsideLock`, dst.) yang dipanggil oleh `<Model>Trace.tla`.
- Batas kebijakan nyata dari kode (mis. retry paling banyak 1× via `not(wasRetry)` di `step.rs:428`, atau `lock_removal == Idle`) tetap berada **di dalam aksi individual**, sehingga pelanggaran kebijakan selalu ditolak baik oleh `quint verify` maupun trace validation.

---

### §2. Pemetaan Pengamatan ke Variabel Model & Aksi Kode → Aksi Model

**Prinsip kesetiaan (anti-penggabungan & tanpa langkah gaib):**
- **Langkah core dan langkah shell SELALU terpisah.** Tidak ada satu pun label trace yang menggabungkan panggilan `shell` (IO / thread worker) dengan panggilan `core::step`. Setiap `core::step` menghasilkan 1 raw event sendiri, dan setiap sub-langkah IO di `shell` menghasilkan 1 raw event sendiri melalui seam probe (§3).
- **Aktor luar & watcher selalu berlabel eksplisit.** Di conformance test level urutan (`crates/harness`), semua gangguan eksternal (`disturb`, `outside`, `OutsideFetch`, `OutsideRemoteMoves`, `OutsideAbort`, `WhileLocked`, edit worktree) dan `DiskChanged` digerakkan langsung oleh driver, sehingga setiap aksi luar & watcher memancarkan raw event eksplisitnya sendiri.
- **Sisi `disk` vs sisi `core`:** observasi `disk` selalu dibaca langsung dari git CLI / filesystem (seperti `crates/harness/src/record.rs` F4), bukan dari `app.state`; sisi `core` diambil dari `RepoState` tepat sesudah `step()`.

#### Arsitektur Proyeksi Raw Event → Trace per Model (Tanpa Silent Drop)

Perekam di `crates/harness/src/trace.rs` merekam **satu aliran raw event kanonis** untuk setiap urutan (setiap `core::step`, setiap `ShellStep` dari probe, setiap aksi luar/watcher). Kemudian proyektor deterministik per model membentuk file NDJSON per model mengikuti tabel proyeksi tertutup berikut — **setiap raw event yang muncul pada urutan HARUS masuk salah satu kolom (aksi bernama, stutter `coreOther` yang memverifikasi variabel model tidak berubah, atau keluar-domain eksplisit)**:

| Raw event di `crates/harness` | Model 1 (`refresh_vs_user`) | Model 2 (`fetch_vs_local`) | Model 3 (`cancel`, di-slice per op) | Model 4 (`rebase_flow`) | Model 5 (`notices_core`) |
|---|---|---|---|---|---|
| `CoreStep(File/Files/Stage/Unstage/Commit/OtherWrite)` (diterima ke queue) | `userFileStage` / `userPatchStage` / `userCommit` / `userDiscardPatch` / `userDiscardPath` / `userUndo` / `userRunGitPlain` | `coreOther` (kecuali `PushRequested` → `userRequestPush`, `FetchRequested` → `userRequestFetch`) | di luar slice op | `userStartRebase`/`userContinue`/`userSkip`/`userAbort`/`userRebaseCancel`/`userResolve`/`userReplay`/`userForcePush` atau `coreOther` | `userRequest(kind)` |
| `CoreStep(*Requested)` ditolak upfront (`refuse_because`) | `coreOther` (verifikasi queue/running/freshness tak berubah) | `userRequestPush` (jika Push ditolak) / `coreOther` | di luar slice op | `userEditPlan`/`userAbort`/`userControl`/`userForcePush` atau `coreOther` | `userRefused` |
| `CoreStep(RebasePlanEdited)` / `RebaseCancelRequested` (pada `Editing`/`Idle`/`Done`/`Aborted`) | `coreOther` (queue/running tak berubah; pada `Queued` `RebaseCancelRequested` memanggil `cancel` → `userCancelQueued`) | `coreOther` | di luar slice op | `userEditPlan` / `userRebaseCancel` | `coreOther` (atau `userCancel` jika membatalkan op di `Queued`) |
| `CoreStep(OpCancelRequested)` | `userCancelQueued` (jika di queue) / `coreOther` (jika running) | `coreOther` | `userCancel` (dalam slice op) | `userCancelQueued` (jika di queue) / `coreOther` | `userCancel` |
| `CoreStep(RemoveStaleLockRequested)` | `userRemoveStaleLock` | `coreOther` | di luar slice op | `coreOther` | `userRemoveLock` (membersihkan `notice` jika diterima, `Refused` jika ditolak, `step.rs:478,482`) |
| `CoreStep(StaleLockRemoved)` | `coreStaleLockRemoved` | `coreOther` | di luar slice op | `coreOther` (+ `requestRead`) | `diskChanged` (`fresh = Pending`) |
| `CoreStep(NoticeDismissed)` (termasuk `app.rs:1325`) | `coreOther` | `coreOther` | di luar slice op | `coreOther` | `userDismiss` |
| `CoreStep(OpProgress)` (`git.rs:266,301` → `app.rs:373`) | `coreOther` | `coreOther` | `coreOther` (dalam slice op) | `coreOther` | `coreOther` |
| `CoreStep(UndoSnapshotTaken)` | `coreUndoSnapshotTaken` | `coreOther` | di luar slice op (sebelum `init` slice) | `coreUndoSnapshotTaken` | `coreOther` |
| `CoreStep(DiskChanged)` / `RefreshRequested` | `watcherFire` / `userRefresh` | `coreOther` | di luar slice op | `watcherEvent` / `userRefresh` | `diskChanged` |
| `CoreStep(StateRead)` / `ReadFailed` | `coreStateRead` / `coreReadFailed` | `coreStateRead` (hanya update `snapTracking`) / `coreOther` | di luar slice op | `coreStateRead` / `coreReadFailed` | `readLands` / `readFails` |
| `CoreStep(OpFinished)` | `coreOpFinished` | `coreOpFinished` (untuk Push/Fetch) / `coreOther` | `coreOpFinished` (menutup slice op) | `coreOpFinished` | `opFinished` |
| `ShellStep(ReadHeadIndex, ReadLock)` | `shellReadIndex`, `shellReadLock` | di luar domain (di-drop eksplisit) | di luar slice op | `shellRead` (saat `ReadLock`) | di luar domain |
| `ShellStep(UndoSnapStart/End, CheckLock, CheckValues, CheckExtra, RebaseCheck, SequencerRecheck, LockAcquire, PatchCheck, GitSpawned, GitExited, LockVerify, LockInstall, WorktreeInstall, LockReleased, RemoveLockDone)` | Dipetakan 1:1 sesuai **Tabel Urutan Shell per Jenis Write** di bawah | `shellFetchDone` / `shellPushDone` / `localTipMoved` (saat `GitExited` mengubah `local`/`remote`/`tracking`) | `shellCancel`, `shellPoll`, `shellCheckCancel`, `shellOutcome` (dalam slice op) | `shellUndoSnapshot`, `shellCheck`, `shellRecheck`, `gitRun` (hanya untuk op rebase/conflict/replay/push) | di luar domain (core melihat `OpFinished`) |
| Aksi luar (`WorktreeEdit`, `OutsideLock`, `OutsideRelease`, `OutsideCrash`, `OutsideCommit`, `OutsideCheckout`, `OutsideRefresh`, `OutsideITA`, `OutsideFetch`, `RemoteMoves`, `OutsideRebase*`, `OutsideAbort`) | `outsideWorktreeEdit`, `outsideLock`, `outsideRelease`, `outsideCrash` | `remoteMoves`, `outsideFetch`, `userCommit` (bila `local` pindah) | di luar slice op | `outsideContinue`/`Skip`/`Resolve`/`Abort`/`RebaseDir`/`RebaseDetach`/`Merge` | `lockFlip` (saat lock disk berubah) |

**Aturan slicing Model 3 (`cancel.qnt`):** setiap operasi `RunGit` yang menerima `OpCancelRequested` (atau skenario terarah `CancelSoon`/`cancel_after_file`) di-slice dari titik mulai `RunGit` (sesudah `UndoSnapshotTaken` jika `takes_undo_point`) sampai `CoreStep(OpFinished)` menjadi satu file trace tersendiri `cancel/trace-<seq>-op<id>.ndjson`. Dengan demikian Model 3 tetap single-op namun memvalidasi setiap pembatalan di dalam urutan multi-op.

---

#### Ringkasan Cakupan 5 Model terhadap 17 Aturan `kebijakan` (`specs/CLASSIFICATION.md`)

| # | Model Quint (`specs/quint/`) | Kebijakan tercakup | Ketergantungan Bend (`verification.md`) | Trace validation (`crates/harness`) |
|---|---|---|---|---|
| 1 | `refresh_vs_user.qnt` (Model 1, diperbarui dari `queue_guard.qnt` + P15a/P15b/P21) | `R08` (Law 11), `R09` (Law 12), `R12`, `R13`, `R14`, `R15`, `R16`, `R17` | `R01`, `R02` | Ya — semua urutan `model_based` + skenario terarah (`RemoveStaleLock`, double-collision retry, lock window) |
| 2 | `fetch_vs_local.qnt` (Model 2, diselaraskan ke PRD Law 10 / `M2-1`) | `R07` (Law 10) | `R06` | Ya — semua urutan `model_based` + skenario terarah (`FetchRequested` + `PushRequested`) |
| 3 | `cancel.qnt` (Model 3, diperbarui dari `cancel_updated.qnt` + P16) | `R11`, `R13` (lock sisa cancel), `R19` | `R04`, `R10` (`may_kill` diambil langsung dari Bend/kode) | Ya — setiap slice op yang dibatalkan di `model_based`, `decision_conformance`, dan `trace_conformance` |
| 4 | `rebase_flow.qnt` (Model 4 baru, dipromosikan dari `explore/b-phases/rebase_flow.qnt` + P17) | `R08` (Law 11 fase), `R12` (`B-R3`), `R20`, `R21`, `R22` | `R05`, `R01`, `R06` | Ya — semua urutan `InteractiveRebase` & `Replay` + skenario `RebaseCancelRequested` / `NoCommit` terarah |
| 5 | `notices_core.qnt` + `notices.qnt` (Model 5 baru, dipromosikan dari `explore/c-notices/notices.qnt` + P20) | `R23`, `R24`, `R25` | — | **Core (`notices_core.qnt`):** Ya — semua urutan `model_based` + skenario terarah (`ReadFailed`, retry 2×, `PushRejected`, `NoticeDismissed`). **UI (`notices.qnt`):** `quint run` + `quint verify` saja (`crates/app` GPUI tidak berjalan di headless Linux — dinyatakan jujur). |

---

#### Model 1: `specs/quint/refresh_vs_user.qnt` — Variabel, Aksi, & Urutan Shell per Jenis Write

**Variabel state:**
- `disk`: `{ idx: { ver, ... }, head, lock: Free | Ours | Foreign | Stale }` — diamati langsung dari `.git/index` (hash byte penuh), `HEAD`, dan `.git/index.lock`.
- `core`: `{ snap, snapRead, readsNext, fresh: Fresh | Pending(id) | Failed(id), queue, running, retry, lockRemoval: Idle | Removing, undoPending: Idle | Recording | Taken }` — diamati dari `app.state`.
- `shell`: `None | Some({ op, kind, phase })` — fase nyata dari probe `shell` (§3).
- `reads`: daftar `ReadState` dalam perjalanan (`stage: 0 | 1 | 2`, di mana `0` = diminta, `1` = `ReadHeadIndex` selesai, `2` = `ReadLock` selesai / `StateRead` siap masuk `coreStateRead`).
- `watch: bool`, `removeCmd: None | Pending | Done`.

**Tabel Urutan Langkah Shell per Jenis Write (100% setia pada jalur Rust nyata — bukan satu jalur seragam):**

| Jenis Write (`Kind`) | Fungsi Rust (`file:line`) | Urutan langkah shell teramati (1 baris trace per panah) | Catatan kegagalan & pelepasan lock |
|---|---|---|---|
| **`UndoSnapshot`** (bila `takes_undo_point()` true, sebelum write utama) | `crates/shell/src/undo.rs:103-163` (`try_snapshot`) | `shUndoSnap` (mencakup precheck + akuisisi/lepas `IndexLock` internal bila `save_bytes \|\| Discard`) → **`coreUndoSnapshotTaken`** (`step.rs:284`) **ATAU** (bila gagal) `app` menandai `skip` lalu **`coreOpFinished`** (`app.rs:333`) | Dipisah penuh antara langkah shell `shUndoSnap` dan langkah core `coreUndoSnapshotTaken` / `coreOpFinished`. |
| **`FileStage`** (`AddPaths` / `RestoreStagedPaths`) | `runner.rs:286,290` → `staging.rs:68-259` (`write_paths`) | `shCheckLock` → `shCheckValues` → `shAcquire` (`IndexLock::acquire`, `:101`) → `shGitRun` (1 atau 2 kali `run_child`, `:226,241`) → `shVerify` (`lock.verify`, `:257`) → `shInstall` (`lock.replace`, `:258`) | Bila gagal setelah `shAcquire`, `IndexLock::drop` memancarkan `shLockRelease`; gagal `git` memicu `still_holds` lalu klasifikasi `Expected`/`Env`/`Auth` (bukan `PreconditionChanged`, `R17`). |
| **`PatchStage`** (`ApplyPatchToIndex`) | `staging.rs:261-325` (`write_patch`) | `shAcquire` (`IndexLock::acquire_index`, `:278` — **tanpa** `precondition::check` sebelumnya!) → `shGitCheck` (`run_child` `--check`, `:298`) → `shGitRun` (`run_child` apply, `:298`) → `shInstall` (`still_holds` + `replace`, `:320`) | Bila gagal setelah `shAcquire`, `shLockRelease`; kegagalan `git apply` mengecek `still_holds` (pindah → `PreconditionChanged`, tidak → `Bug`, `R17`). |
| **`Commit`** (`GitArgs::Commit`, incl. amend) | `runner.rs:286,304,417,575-612` (`run_commit`) | `shCheckLock` → `shCheckValues` → `shCheckExtra` (`check_refs`) → `shAcquire` (`IndexLock::acquire`, `:579`) → `shGitRun` (`run_one_on` di index privat, `:594`) → `shInstall` (`still_holds` + `replace`, `:608-609`) | Jika `shGitRun` gagal/dibatalkan → `shLockRelease`. Jika `shGitRun` mendarat (`Succeeded`), **`shInstall` yang gagal tetap berakhir `Succeeded`** (`runner.rs:602-611`, commit sudah di disk). |
| **`DiscardPatch`** (`ApplyPatchToWorktree`) | `discard.rs:236-338` (`apply_outcome`) | `shCheckLock` (inline `:249`) → `shCheckValues` (inline index + file + saved undo, `:252-292`) → `shGitCheck` (`run_child` `--check`, `:306`) → `shGitRun` (`run_child` apply, `:306`) | **Tidak** pernah mengambil `IndexLock` atau `replace`. |
| **`DiscardPath`** (`GitArgs::DiscardPath`) | `runner.rs:286,295` → `discard.rs:100-234` (`discard_path`) | `shCheckLock` → `shCheckValues` → `shAcquire` (`IndexLock::acquire`, `:116`) → (`shGitRun` checkout ke scratch bila tracked, `:171`) → `shVerify` (`lock.verify`, `:231`) → `shWorktreeInstall` (`install_file`, `:233`) → `shLockRelease` (`Drop`) | Memegang `IndexLock` lalu memasang file di worktree (bukan `replace` index). |
| **`UndoReplay`** (`Command::ReplayUndo`) | `undo.rs:279-420` (`replay`) | `shCheckLock` → `shCheckValues` (HEAD + refs + index) → jalur (a) tanpa pindah HEAD: `shAcquire` → `shInstall`; jalur (b) pindah HEAD/ref: `shGitRun` (`switch`/`update-ref`) → `shAcquire` → `shInstall` (atau `shWorktreeInstall` untuk undo discard) | Urutan `shGitRun` sebelum `shAcquire` pada jalur (b) dimodelkan eksplisit mengikuti `undo.rs:279-420`! |
| **`RunGitPlain`** (`CreateBranch`, `SwitchBranch`, `DeleteBranch`, `RenameBranch`, `Stash*`, `CherryPick`, `Revert`, `InteractiveRebase`, `Continue`, `Skip`, `Abort`, `ResolveFile`, `Push`, `Fetch`, `Pull`, `Reset`) | `runner.rs:286-433`, `:695-734` | `shCheckLock` → `shCheckValues` → `shCheckExtra` (`check_refs` + `check_stash` + `rebase::check`) → (`shSequencerRecheck` hanya jika `is_sequencer`, `:695`) → `shGitRun` (1 atau 2 kali `run_child`) | Tidak memegang `IndexLock` kita; celah check→spawn (`R12`) tetap terlihat jujur. |

**Pemisahan eksplisit langkah shell vs core (tidak ada lagi aksi gabungan):**
- **Baca disk:** `shellReadIndex` (`read.rs:46-73`, termasuk markers/refs/status/stashes) → `shellReadLock` (`read.rs:74-78`, menempatkan hasil baca ke `reads` stage 2) → **`coreStateRead`** (`step.rs:392`, menjalankan `apply_read` + `dispatch`, termasuk kemungkinan `dispatch` menolak op antre dengan `Refused` dan melanjutkan loop queue!). (Gagal baca: `shellReadFailed` → **`coreReadFailed`**.)
- **Hapus stale lock:** `userRemoveStaleLock` (`step.rs:469`) → `shellRemoveLock` (`precondition.rs::remove_index_lock`) → **`coreStaleLockRemoved`** (`step.rs:368`).
- **Selesai operasi:** akhir jalur shell pada tabel di atas menghasilkan `Done(outcome)` → **`coreOpFinished`** (`step.rs:415`, menjalankan `finish_undo`, retry whole-file ≤ 1×, `request_read`, `dispatch` termasuk penolakan di dalam `dispatch`).

---

#### Model 2: `specs/quint/fetch_vs_local.qnt` (Diselaraskan ke PRD Law 10 / `M2-1`)

- **Pemisahan shell vs core:**
  - `userRequestFetch` (`step.rs:77`) → `shellFetchDone` (`runner.rs` `GitArgs::Fetch` memperbarui `tracking = remote` di disk tanpa mengubah `local`) → `coreOpFinished` → `coreStateRead` (`snapTracking = tracking`).
  - `outsideFetch` (`world.rs:319`) → `coreStateRead`.
  - `userRequestPush` (`step.rs:1696`: mengambil `lease = snapTracking` jika `force`, atau menolak `NoRemoteValue`/`NoBranch`) → `shellPushDone` (`runner.rs` `GitArgs::Push` mengecek `remote == lease` jika `force`; bila diterima `remote' = local, tracking' = local`) → `coreOpFinished` → `coreStateRead`.
  - `remoteMoves` (`world.rs:507`), `userCommit` (setiap write sukses/eksternal yang memindahkan tip branch lokal), `coreOther` (stutter untuk event non-push/fetch yang memverifikasi `remote`/`tracking`/`local` tak berubah).
- **Invariant:** `fetchNeverMovesALocalBranch` & `forcePushLeasesOnLastFetchedValue` (Law 10, `DECISIONS.md` 2026-12-02).

---

#### Model 3: `specs/quint/cancel.qnt` (Cancel 3-Langkah + `may_kill` dari R10 + Pemisahan `shellOutcome`/`coreOpFinished`)

- **Tanpa duplikasi Bend `R10`:** variabel `killable: bool` diambil langsung dari `WriteRequest::may_kill()` (`crates/core/src/ops.rs:178-230` — yang sudah dibuktikan di Bend `R10`: `Commit`, `Undo`, `Stage`, `Unstage`, `CreateBranch { switch: false }`, `CreateTag`, `DeleteTag`, `PushTag`, `DeleteRemoteTag`, `Fetch`, `Push`, `SetUpstream`, `Worktree*`, `Submodule`, `LfsPull`, `CheckoutPr` = `true`; `Pull`, `CreateBranch { switch: true }`, `SwitchBranch`, `RenameBranch`, `DeleteBranch`, `Reset`, `Discard`, `File`, `Files`, `Stash*`, `ResolveFile`, `Continue`, `Skip`, `Abort`, `CherryPick`, `Revert`, `InteractiveRebase` = `false`).
- **Pemisahan shell vs core (menutup race `cancel_after_file`):**
  1. `init` (slice dimulai saat `RunGit` mulai; `killable`, `undo: UNone | UTaken`, `core = CRunning`).
  2. `userCancel` (`step.rs:556-567`: jika `killable || awaitingAuth` → `CCancelling` + `cancelCmd = true`; jika tidak → tetap `CRunning`, `cancelCmd = false`).
  3. `shellCancel` (`runner.rs` `Control::cancel` → probe `CancelFlagSet` → `cancelFlag = true`).
  4. `shellPoll` (`runner.rs::wait` `try_wait == None` → probe `CancelPoll`; aturan perekaman deterministik: hanya memancarkan maksimal 1× `CancelPoll` saat `cancelFlag == false` dan 1× saat `cancelFlag == true` tepat sebelum `CancelSignalled`, menduplikasi-hapus poll idle berulang).
  5. `shellCheckCancel` (`runner.rs::wait` `is_cancelled()` → `terminate` → probe `CancelSignalled` → `termSent = true`).
  6. **`shellOutcome`** (`runner.rs:703-728`: thread worker mengecek `done.killed` + `self.landed()` dan memproduksi `OpOutcome`, disimpan di saluran event — **terpisah** dari `coreOpFinished` sehingga `userCancel` masih bisa terjadi di antara `shellOutcome` dan `coreOpFinished`, persis seperti `cancel_after_file` di `app.rs:357-373`!).
  7. **`coreOpFinished`** (`step.rs:415`: `core` menerima `Event::OpFinished`, menjalankan `finish_undo`, `core = CEnded`, `undo = UKept` iff `outcome == OSucceeded && UTaken`, else `UPruned`).
- **Sub-langkah internal proses OS git (`gitStep`, `gitFails`, `gitDies`):** tetap ada di `cancel.qnt` untuk `quint run` dan `quint verify`; pada `CancelTrace.tla`, diizinkan sebagai closure internal terbatas (`0..=6` langkah, HANYA `gitStep`/`gitFails`/`gitDies` — tidak pernah aksi core/shell!) sebelum setiap langkah trace teramati.

---

#### Model 4: `specs/quint/rebase_flow.qnt` (Promosi `explore/b-phases/rebase_flow.qnt` + P17)

- **Diperbarui terhadap P17:**
  - `Operation::Rebase` membawa `origin` (`conflict.rs:29`, `rebase.rs:122`); `B-R1` tertutup.
  - Pisahkan `userAbort` (`Event::AbortRequested`, `step.rs:149`) dan `userRebaseCancel` (`Event::RebaseCancelRequested`, `step.rs:159`); `B-R2` tertutup.
  - Tambah `pause: PNone | PConflict | PEdit | PNoCommit` + `stagedChanges: bool` dan gerbang `ContinueGate::StagedChanges` (`conflict.rs:265-281`); `R22` tertutup.
  - Tambah fase `DCherryPick` dan `DRevert` untuk transisi `Replay` di `crates/harness`.
  - **Perbaikan jalur non-sequencer (temuan review #2):** `shellCheck` (`precondition::check` + `rebase::check` bila sequencer) → `JChecked`; hanya jenis `is_sequencer` (`InteractiveRebase`, `GuardedRebase`, dan `Continue`/`Skip`/`Abort` pada `Rebase`/`Apply`) yang wajib melewati `shellRecheck` (`JChecked → JRechecked → gitRun`, `runner.rs:695`), sedangkan non-sequencer (`CherryPick`, `Revert`, `ResolveFile`, `Push`, dan `Continue`/`Abort` pada `Merge`/`CherryPick`/`Revert`) langsung `JChecked → gitRun`!
  - **Perbaikan `userForcePush` (temuan review #7):** `userForcePush` (`step.rs:1696`) hanya menolak `NotRead`/`NoBranch`/`NoRemoteValue` upfront; penolakan `RepoBusy` saat rebase/konflik terjadi di dalam **`dispatch`** (`step.rs:1122`, termasuk pada `coreStateRead` / `coreOpFinished` setelah op sebelumnya selesai).
  - **Pemisahan shell vs core:** `shellUndoSnapshot` → `coreUndoSnapshotTaken`, `gitRun` → `coreOpFinished`, `shellRead` → `coreStateRead` / `coreReadFailed`.

---

#### Model 5: `specs/quint/notices_core.qnt` (Trace-Validated) & `specs/quint/notices.qnt` (Full Core+App, `quint run` + `quint verify`)

- **`notices_core.qnt` (lapisan murni `core`, 100% trace-validated oleh TLC):**
  - Mencakup `userRequest(kind)`, `userRefused`, `userCancel`, `userRemoveLock` (`step.rs:478,482`), `userDismiss` (`Event::NoticeDismissed`), `opFinished` (termasuk retry senyap 1×, tabrakan ke-2 → `Collision`, `PushRejected`), `readFails`, `readLands` (P20 `C1`: membersihkan `Notice::ReadFailed` saat `fresh == Fresh`, mempertahankan notice lain), `diskChanged`, dan `coreOther`.
  - **Penolakan di dalam `dispatch` (temuan review #7):** `dispatch` di `notices_core.qnt` (dan `notices.qnt`) memodelkan loop `while` `step.rs:822-1486` yang dapat menolak op di kepala antrean dengan `Notice::Refused` (`StaleDiff`, `RepoBusy`, `BranchChanged`, `NothingToUndo`, `StashGone`, `Conflict`, dll.) dan lanjut memeriksa op berikutnya — tidak lagi mengabaikan penolakan `dispatch`!
- **`notices.qnt` (lapisan full `core` + `crates/app`, diperiksa `quint run` + `quint verify`):**
  - Memperluas `notices_core.qnt` dengan `RepoView` P20 (`stuck`, `read_failed_notice`, `dismissStuck`/`dismissReadFailed`/`dismissSuccess`, `Linger` 2 dtk, `success_timer` 5 dtk, `SyncStrip::lock_held`, guard `BranchPanel`/`CommitBox` hanya mengirim `NoticeDismissed` bila `notice != ReadFailed`).
  - Tidak memalsukan trace UI dari headless Linux; dinyatakan eksplisit di `docs/spec/verification.md`.

---

### §3. Titik Pengamatan & Desain Seam Tes `shell`

1. **Cargo feature opt-in `trace-probe` di `crates/shell/Cargo.toml`** (default **off**; hanya diaktifkan oleh `crates/harness/Cargo.toml`).
   - *Catatan resolver 3:* build `--workspace` menyatukan fitur sehingga `trace-probe` ikut terkompilasi pada build workspace, **tetapi** build aplikasi tunggal (`cargo build -p app`, build rilis Windows) **tidak** bergantung pada `harness` sehingga tidak menyertakan `trace-probe`. Sebagai pengaman permanen, CI akan memeriksa `cargo tree -p app -e features` tidak memuat `trace-probe`.
2. **Modul tipis `crates/shell/src/probe.rs`** (di bawah `#[cfg(feature = "trace-probe")]`):
   - `pub enum ShellStep`: `ReadHeadIndex`, `ReadLock { locked: bool }`, `UndoSnapDone { ok: bool }`, `CheckLock { free: bool }`, `CheckValues { ok: bool }`, `CheckRefs { ok: bool }`, `CheckStash { ok: bool }`, `RebaseCheck { ok: bool }`, `SequencerRecheck { ok: bool }`, `LockAcquire { ok: bool }`, `LockVerify { ok: bool }`, `GitSpawned { tag: RunTag }`, `GitExited { tag: RunTag, success: bool, killed: bool }`, `CancelFlagSet`, `CancelPoll { cancel_flag: bool }`, `CancelSignalled`, `LockInstall { ok: bool }`, `WorktreeInstall { ok: bool }`, `LockReleased`, `ShellOutcome { outcome: OpOutcome }`, `RemoveLockDone`.
   - **Tanpa `Mutex` di jalur panas & aman untuk thread `Job` (temuan review minor #2):** sink menggunakan **`std::sync::mpsc::Sender<ShellStep>`** (non-blocking, tidak menggeser timing balapan cancel 20 ms!) yang disimpan di `thread_local!` dan dipasang ulang pada awal closure thread worker `GitRunner::run` (diwariskan lewat `Option<mpsc::Sender<ShellStep>>` di `Job` / `Control`).
   - **`probe::emit(step: ShellStep)` mengembalikan `()` (unit)** — secara statis tidak mungkin mengubah keputusan, error, atau alur kontrol. **Nol logika bisnis di `shell` (Rule 2 terjaga penuh).**
3. **Titik `probe::emit(...)` lengkap di `crates/shell` (menutup seluruh temuan review #2, #3, #4, #5):**
   - `crates/shell/src/read.rs`: setelah baca `head` + `index_id` + markers/refs/status/stashes (`:73` → `ReadHeadIndex`), setelah cek `index.lock` (`:78` → `ReadLock`).
   - `crates/shell/src/undo.rs`: di akhir `try_snapshot` pada jalur `Ok` maupun `Err` (`UndoSnapDone { ok }`).
   - `crates/shell/src/precondition.rs`: `check` (`:169` → `CheckLock`), `check_values` (`:194` → `CheckValues`), `check_refs` (`CheckRefs`), `check_stash` (`CheckStash`), `IndexLock::acquire`/`acquire_index` (`:264, :271` → `LockAcquire { ok }` pada `Ok` & `Err`), `IndexLock::verify`/`still_holds` (`LockVerify { ok }`), `IndexLock::replace` (`LockInstall { ok }` pada **semua** jalur keluar), `IndexLock::drop` (`:433` → `LockReleased` bila `self.path.is_some()`), `remove_index_lock` (`RemoveLockDone`).
   - `crates/shell/src/rebase.rs`: di akhir jalur sequencer `rebase::check` (`:134` → `RebaseCheck { ok }`, pada `Ok` & `Err`; tidak dipancarkan pada early return `_ => Ok(())` di `:88`).
   - `crates/shell/src/runner.rs`: di dalam **`run_child`** (`:854`, dengan `RunTag` dari pemanggil — sehingga `staging.rs:201,300`, `discard.rs:171,306`, `undo.rs`, dan `runner.rs:703` SEMUANYA memancarkan `GitSpawned`/`GitExited`!), setelah recheck `is_sequencer` (`:699` → `SequencerRecheck { ok }`), di `Control::cancel` (`CancelFlagSet`), di `wait()` (`CancelPoll` terdeduplikasi per transisi `cancel_flag`, `CancelSignalled`), dan setelah `run_one_on` menghitung `OpOutcome` (`ShellOutcome`).
   - `crates/shell/src/discard.rs`: inline lock & index/file check di `apply_outcome` (`:249-292` → `CheckLock`, `CheckValues`), dan `install_file` (`WorktreeInstall { ok }`).
4. **Catat di `docs/DECISIONS.md` (lihat Q2).**

---

### §4. Daftar Pembaruan Model & Bukti Bisa Gagal (Planted Bugs)

#### Pembaruan model (ditulis dari kode `main` `e5a0795`)
1. **`specs/quint/refresh_vs_user.qnt` (Model 1):** menyerap `queue_guard.qnt` + P15a (`lockRemoval`, `StaleLockRemoved`, `ensure_ours`) + P15b (`PatchStage` & `Commit` di bawah `IndexLock`, `still_holds` klasifikasi `R17`, `diff_is_current` gate `R15`) + P21 (`ApplyPatchToIndex` skip setelah snapshot gagal) + urutan shell per jenis write (§2) + penolakan di dalam `dispatch` + pemisahan `shellReadIndex`/`shellReadLock`/`coreStateRead` + `outsideWorktreeEdit` + `quiescent`.
2. **`specs/quint/fetch_vs_local.qnt` (Model 2):** selaraskan ke PRD Law 10 (`DECISIONS.md` 2026-12-02: `snapTracking` saat `PushRequested`, tanpa `reviewed` terpisah), pisahkan `shellFetchDone`/`shellPushDone` vs `coreOpFinished` vs `coreStateRead`, tambah `outsideFetch` dan `quiescent`.
3. **`specs/quint/cancel.qnt` (Model 3):** menyerap `cancel_updated.qnt` + P16 (`killable` dari `may_kill` Bend `R10`, `landed()` → `OSucceeded` + `UKept`), pisahkan `shellOutcome` vs `coreOpFinished`, dan `CancelTrace.tla` mengizinkan closure internal terbatas hanya untuk `gitStep`/`gitFails`/`gitDies`.
4. **`specs/quint/rebase_flow.qnt` (Model 4 baru):** promosi `explore/b-phases/rebase_flow.qnt` + P17 (`Operation::Rebase.origin`, `RebaseCancelRequested`, `RebasePause::NoCommit` / `StagedChanges`), tambah `DCherryPick`/`DRevert`, jalur non-sequencer `JChecked → gitRun`, `Push` `RepoBusy` di `dispatch`, dan pemisahan shell vs core.
5. **`specs/quint/notices_core.qnt` + `specs/quint/notices.qnt` (Model 5 baru):** promosi `explore/c-notices/notices.qnt` + P20 (`apply_read` bersihkan `ReadFailed`, `dismiss` terpisah, slot banner `read_failed` terpisah, `panelDismiss` tidak hapus `ReadFailed`), tambah `dispatch` refusals dan `userRemoveLock`.

#### Spesifikasi 3 Planted Bug Wajib di Bagian 2 (Dijamin Tertangkap oleh Desain di Atas)
1. **Retry dijalankan 2× (padahal model hanya mengizinkan 1×):**
   - Skenario di `crates/harness/tests/trace_conformance.rs` mendukung **antrean gangguan jendela berulang** (`VecDeque<Window>` pada `App::windows`) sehingga whole-file `AddPaths` menabrak `HoldLock` pada percobaan 1 (memicu retry ke-1) **dan** menabrak `HoldLock` lagi pada percobaan ke-2 (retry).
   - Bug yang ditanam: hapus syarat `!was_retry` di `crates/core/src/step.rs:428`.
   - Hasil yang dijamin tertangkap: pada `coreOpFinished` percobaan ke-2, trace mencatat `retried: true` (upaya ke-3); Model 1 (`coreOpFinished` mensyaratkan `not(wasRetry)`) dan Model 5 (`notices_core`) **langsung menolak trace pada baris tersebut**.
2. **Aksi kode yang tidak ada di model:**
   - Bug yang ditanam: pada salah satu cabang nyata (mis. `crates/core/src/step.rs` atau `crates/shell/src/precondition.rs`), tambahkan emisi aksi tak dimodelkan (mis. `ShellStep::BypassGuard` yang diproyeksikan ke label `"bypassGuard"`).
   - Hasil yang dijamin tertangkap: wrapper `<Model>Trace.tla` mengeksekusi `CASE ... [] OTHER -> FALSE` dan **menolak dengan alasan `"action not in model"`** pada baris persisnya.
3. **Urutan dua langkah ditukar:**
   - Bug yang ditanam (dua langkah yang keduanya diprobe): tukar urutan `precondition::check` (`CheckLock` ↔ `CheckValues` di `crates/shell/src/precondition.rs:163-170`) **dan** tukar `IndexLock::acquire` ↔ `run_child` di `crates/shell/src/staging.rs::write_paths` (keduanya memancarkan `shAcquire` dan `shGitRun`).
   - Hasil yang dijamin tertangkap: trace memancarkan `[shCheckValues, shCheckLock]` atau `[shGitRun, shAcquire]` yang tidak enabled pada fase model saat itu → **TLC langsung menolak pada baris pertama yang tertukar**.

---

### §5. Jadwal & Perintah Tunggal

1. **Perintah tunggal lokal & CI (di `xtask`):**
   - **`cargo xtask trace-check`** (Linux; di Windows/macOS skip dengan pesan `SKIPPED`, gagal keras bila `INVOKE_TRACE=required`):
     1. Menjalankan `INVOKE_TRACE_DIR=<tmp> cargo test -p harness --test model_based --test decision_conformance --test trace_conformance` untuk menulis trace NDJSON abstrak per model (`<tmp>/<model>/trace-*.ndjson`).
     2. Memverifikasi SHA-256 `tla2tools.jar`, `CommunityModules-deps.jar`, dan `apalache.jar` (cache di `~/.cache/invoke-git/f5-tools`, gagal keras jika mismatch).
     3. Mengompilasi tiap model secara sekuensial (`quint compile --target tlaplus`), menggabungkan batch NDJSON langsung di Rust (tanpa `jq`), lalu menjalankan 1 proses TLC per model (`-workers 1 -deadlock`).
     4. Exit `0` hanya jika 100% trace di semua model `ACCEPTED`.
   - **`cargo xtask quint-verify`** (Linux): menjalankan `timeout 1800 quint verify --apalache-version 0.47.2 --invariant allInvariants --max-steps <bound>` secara sekuensial untuk seluruh model CI di `specs/quint/*.qnt`.
   - **Pengaman fitur produksi (di `xtask check` / CI):** pastikan `cargo tree -p app -e features` tidak memuat `trace-probe`.
2. **Workflow CI GitHub Actions:**
   - **Setiap push (tetap seperti sekarang):** `.github/workflows/quint.yml` menjalankan `quint typecheck` + `quint run --max-samples 10000 --max-steps 30` pada `specs/quint/*.qnt`.
   - **Berkala (baru — `.github/workflows/quint-nightly.yml`):** cron malam Linux (`ubuntu-latest`) + `workflow_dispatch` dengan OpenJDK 17, Quint `0.25.1`, Apalache `0.47.2`, dan TLC `1.8.0` + `CommunityModules` yang dipin menjalankan `INVOKE_TRACE=required cargo xtask trace-check` dan `cargo xtask quint-verify`.

---

### §6. Usulan Crate Baru

- **Tidak ada crate Rust baru** di luar tabel build-vs-library PRD (penulisan NDJSON & penggabungan batch JSON dikerjakan langsung dengan `std::fmt`/`std::io`, konsisten dengan `DECISIONS.md` 2026-11-24).
- **Alat eksternal non-crate baru (khusus Linux CI & VPS, tidak masuk git tree, dipin SHA-256):** `tla2tools.jar` (TLC `v1.8.0` `rev: ee917f6`) dan `CommunityModules-deps-202611060952.jar` (lihat Q1).

---

### §7. Pertanyaan Gerbang Bagian 1 (Menunggu Persetujuan User)

- **Q1 (Pinning TLC 1.8.0):** Aset upstream `tlaplus/tlaplus` `v1.8.0` bersifat mutable (ditimpa tiap nightly), sedangkan TLC `1.7.4` stabil tidak memiliki `POSTCONDITION` dan tidak kompatibel dengan `CommunityModules`. Usulan: **(A — direkomendasikan)** simpan salinan imutabel `tla2tools-1.8.0-ee917f6.jar` + `CommunityModules-deps-202611060952.jar` sebagai aset release khusus (tag `tools-tlc-ee917f6`) di repo GitHub `brendatamaar/invoke-git` (tetap dicek SHA-256, tidak masuk git tree), atau **(B)** build TLC dari commit `ee917f6` di CI + cache. Dicatat di `docs/DECISIONS.md`.
- **Q2 (Seam observasi `shell/trace-probe`):** Setujukah menambah Cargo feature opt-in `trace-probe` (default off; diverifikasi tidak masuk `cargo tree -p app -e features`; pakai `mpsc::Sender<ShellStep>` non-blocking dan `emit(...) -> ()` tanpa logika bisnis — mematuhi Rule 2) pada `crates/shell`? Dicatat di `docs/DECISIONS.md`.
- **Q3 (Penanganan model yang gagal invariant akibat temuan/residual terbuka — kendali perubahan `specs/BRIEF.md`):** Beberapa properti pada model yang setia pada kode saat ini diketahui masih gagal karena residual/trade-off terbuka (`A3`/`D2` retry `DECISIONS 2026-12-01`, `CommitRequested` tanpa `based_on` residual P15b, `OtherWrite` non-locked `R12`, konfirmasi lock hidup P15a, `B-C5` Windows hard-kill di Model 3, dan `B-R3` push-window di Model 4).
  - **(A — default sesuai `specs/BRIEF.md:56,66` & prompt F5 Bagian 2 #1):** **Jangan** melemahkan atau mengeluarkan invariant mana pun dari `allInvariants`. Model yang gagal invariant-nya karena residual terbuka tetap disimpan di `specs/quint/explore/` (tidak di-commit sebagai model CI yang hijau palsu) dan kegagalannya dicatat di `specs/FINDINGS.md` hingga bug/kebijakannya diputuskan user; sementara `specs/quint/*.qnt` hanya memuat model yang 100% invariant-nya lulus `quint verify`.
  - **(B — alternatif, butuh persetujuan eksplisit user + entri `DECISIONS.md`):** Ubah secara sadar bunyi intent invariant CI untuk mencerminkan keputusan trade-off yang sudah disetujui (`DECISIONS 2026-12-01`, `P15a`/`P15b` `2026-12-03`, dan cakupan Unix untuk CI Linux `B-C5`) agar seluruh 5 model masuk CI `specs/quint/*.qnt` dan lulus `quint verify`, sambil menyimpan versi invariant lebih ketat sebagai properti terpisah (`strict_*`) atau di `explore/`.
- **Q4 (Jadwal berkala):** Jalankan `.github/workflows/quint-nightly.yml` harian di GitHub Actions (`ubuntu-latest`, ~15–25 menit/malam), atau mingguan + `workflow_dispatch` di GitHub Actions dan harian di VPS?

---

### Checklist Review Silang Bagian 1
- **Reviewer:** Claude Opus 5.5 (`claudeAgent`, `claude-opus-5-5`, effort `medium`; berbeda keluarga dari penulis desain **Gemini 4 Neon**).
- **Verdict awal (`d2b165d`):** **REVISI** (2 blocker, 7 major, 6 minor).
- **Status seluruh temuan (15/15 diterima & diterapkan pada revisi ini):**
  1. `[blocker]` Tabel proyeksi tertutup per model + `coreOther` stutter + `OpProgress` nyata + slicing per-op Model 3 → ditambahkan di §2.
  2. `[blocker]` `GitSpawned`/`GitExited` di dalam `run_child` (mencakup staging/discard/undo/runner); `LockInstall{ok}` di semua jalur keluar `replace` + `LockReleased` di `Drop`; jalur non-sequencer `JChecked → gitRun` di Model 4 → diterapkan di §2 & §3.
  3. `[major]` Pisahkan `CheckLock`, `CheckValues`, `CheckRefs`, `CheckStash`, `RebaseCheck` → diterapkan di §2 & §3.
  4. `[major]` Tabel urutan langkah shell per jenis write (`FileStage`, `PatchStage`, `Commit`, `DiscardPatch`, `DiscardPath`, `UndoReplay`, `RunGitPlain`) → diterapkan di §2.
  5. `[major]` Pisahkan semua aksi shell vs core (`shellReadLock`→`coreStateRead`, `shUndoSnap`→`coreUndoSnapshotTaken`/`coreOpFinished`, `shellOutcome`→`coreOpFinished`, `shellFetchDone`/`shellPushDone`→`coreOpFinished`) → diterapkan di §2.
  6. `[major]` Model 3 mengambil `killable` dari `WriteRequest::may_kill()` (Bend `R10`, tidak menduplikasi daftar) + closure internal terbatas hanya untuk `gitStep`/`gitFails`/`gitDies` di `CancelTrace.tla` → diterapkan di §2.
  7. `[major]` Modelkan penolakan di dalam `dispatch` di Model 1 & Model 5; koreksi `Push` `RepoBusy` ke `dispatch` (`step.rs:1122`) di Model 4 → diterapkan di §2.
  8. `[major]` Spesifikasi konkret 3 planted bug (antrean `VecDeque<Window>` untuk double collision retry 2×; label tak dimodelkan; swap `CheckLock`↔`CheckValues` dan `LockAcquire`↔`GitSpawned`) → diterapkan di §4.
  9. `[major]` Q3 default dijadikan **Opsi A** (tanpa melemahkan invariant, sesuai `specs/BRIEF.md` & F5 Bagian 2 #1); Opsi B hanya atas persetujuan eksplisit user + `DECISIONS.md` → diterapkan di §7.
  10. `[minor ×6]` Catatan resolver 3 + cek `cargo tree -p app -e features`; `mpsc::Sender` non-blocking + instalasi thread-local per `Job`; aturan deduplikasi `CancelPoll`; `run_commit` install gagal tetap `Succeeded`; `read_state` markers/refs/stash di `ReadHeadIndex`; `R12` (`B-R3`) di baris Model 4 → seluruhnya diterapkan.
