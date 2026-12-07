# F5 - Trace validation
Status: in-progress
Depends on: F4
Parallel-safe with: -

## Goal
Trace abstrak dari conformance test level urutan dicek terhadap model Quint, sehingga kode yang melakukan sesuatu yang tidak ada di model langsung ketahuan; `quint verify` (Apalache dan OpenJDK 17, keduanya dipin) berjalan berkala di CI. Scope model mencakup tiga model CI dan model untuk aturan berstatus **kebijakan** di `specs/CLASSIFICATION.md`.

## Tasks

### Bagian 1: Spike mekanisme dan desain (berhenti untuk persetujuan user)
- [ ] **Spike mekanisme trace validation (subagent worktree):** verifikasi di VPS bagaimana trace dicek terhadap model Quint (kandidat utama: `quint compile --target tlaplus` + TLC, serta cek kemampuan native Quint `0.25.1` / Apalache `0.47.2`), buat contoh kecil end-to-end (1 trace valid diterima, 1 trace tidak valid ditolak), dan catat versi persis semua alat.
- [ ] **Desain F5 (orchestrator):** dokumentasikan (1) mekanisme trace validation & versi alat, (2) pemetaan pengamatan → variabel model & aksi kode → aksi model untuk semua model (tanpa menggabungkan langkah terpisah), (3) titik pengamatan termasuk desain seam tes `shell` (bila perlu, tanpa logika bisnis di shell — Rule 2), (4) daftar pembaruan model dari kode (Model 1–3 + model kebijakan `CLASSIFICATION.md`), (5) jadwal & perintah tunggal trace validation + `quint verify`, (6) usulan crate baru (bila ada).
- [ ] **Review silang read-only (keluarga model lain):** fokus pada pemetaan yang menggabungkan langkah terpisah di kode dan aksi kode tanpa padanan di model; revisi desain lalu berhenti menunggu persetujuan user.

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
- Spike mekanisme Bagian 1 dikerjakan oleh **Claude Opus 5.5** (`claudeAgent`, `claude-opus-5-5`, effort `high`, model terkonfirmasi sama) di worktree terpisah (`9419dda`, cherry-picked ke `phase/F5` sebagai `347ab14`), dan diverifikasi ulang langsung oleh orchestrator (`./run-tlc.sh traces/valid_*.ndjson` → exit 0, 1,4 dtk TLC; `./run-tlc.sh traces/*.ndjson` → exit 1, 5/5 invalid tertolak dengan nomor baris dan state terakhir, 1,5 dtk TLC).

---

## Desain Bagian 1 (menunggu review silang & persetujuan user)

### §1. Mekanisme Trace Validation & Versi Alat

Detail empiris lengkap ada di `specs/quint/explore/f5-trace-spike/REPORT.md` (commit `347ab14`).

**Mekanisme terpilih: `quint compile --target tlaplus` + TLC 1.8.0 (satu proses JVM per batch model).**
1. Setiap model Quint di `specs/quint/<model>.qnt` dikompilasi sekali per eksekusi dengan `timeout 300 quint compile --target tlaplus` (secara sekuensial karena server Apalache Quint mengikat port `8822`).
2. Modul bantu Apalache (`Apalache.tla`, `Variants.tla`, `__apalache_folds.tla`, `__apalache_internal.tla`) diekstrak dari `apalache.jar` milik instalasi Quint yang sudah dipin.
3. Setiap model punya satu wrapper TLA+ tipis di `specs/quint/trace/<Model>Trace.tla` (+ `.cfg`) yang `EXTENDS` hasil kompilasi `.tla` + `Json` + `IOUtils`. Wrapper **tidak mengandung logika model**:
   - Memetakan setiap label aksi pada baris NDJSON ke **tepat satu** aksi model lewat `CASE ... [] OTHER -> FALSE` (tanpa catch-all; label tak dikenal langsung gagal).
   - Memeriksa observasi parsial dengan `IF <field> \in DOMAIN line THEN ... ELSE TRUE` (bukan `\/`, karena di TLA+ `\/` bercabang nondeterministik alih-alih short-circuit).
   - Mengonsumsi tepat 1 baris trace per langkah `TraceNext` sehingga dua langkah kode tidak pernah bisa lebur menjadi satu langkah model (dan sebaliknya).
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
- Batas pencarian buatan untuk `quint verify` (`MaxRequests`, `MaxOutside`, `userBudget`, `outsideBudget`) diletakkan **hanya pada `action step`** (yang dipakai `quint run` & `quint verify`), **bukan** di dalam aksi bernomor/bernama individual (`userFileStage`, `outsideLock`, dst.) yang dipanggil oleh `<Model>Trace.tla`.
- Batas kebijakan nyata dari kode (mis. retry paling banyak 1× via `not(wasRetry)` di `step.rs:428`, atau `lock_removal == Idle`) tetap berada **di dalam aksi individual**, sehingga pelanggaran kebijakan selalu ditolak baik oleh `quint verify` maupun trace validation.

---

### §2. Pemetaan Pengamatan ke Variabel Model & Aksi Kode → Aksi Model

**Prinsip kesetiaan (anti-penggabungan & tanpa langkah gaib):**
- **Dua langkah di kode tetap dua baris di trace NDJSON.** Setiap pemanggilan `core::step` menghasilkan 1 baris trace untuk transisi core; setiap sub-langkah IO nyata di `shell` (mis. `CheckLock` vs `CheckValues` vs `LockAcquire` vs `GitRun` vs `LockInstall`; `ReadHeadIndex` vs `ReadLock`; `CancelFlagSet` vs `CancelPoll` vs `CancelSignalled`) menghasilkan baris trace sendiri lewat probe observasi (§3).
- **Aktor luar & watcher selalu berlabel eksplisit.** Di conformance test (`crates/harness`), semua gangguan eksternal (`disturb`, `outside`, `OutsideFetch`, `OutsideRemoteMoves`, `OutsideAbort`, `WhileLocked`) dan `DiskChanged` digerakkan langsung oleh `World`/`App`, sehingga setiap aksi luar dan watcher memancarkan label aksinya sendiri (bukan langkah tak teramati).
- **Nilai interning konsisten:** `HEAD`, `index_id`, `remote`/`tracking` tip, dan `origin` di-intern menjadi bilangan bulat monoton per urutan (`0, 1, 2, ...`) atau perubahan relatif — tidak pernah diambil dari state internal aplikasi untuk sisi `disk` (sisi `disk` selalu diamati langsung dari git CLI / filesystem seperti `crates/harness/src/record.rs` F4; sisi `core`/`snap` diambil dari `RepoState` sesudah `step()`).

#### Ringkasan Cakupan 5 Model terhadap 17 Aturan `kebijakan` (`specs/CLASSIFICATION.md`)

| # | Model Quint (`specs/quint/`) | Kebijakan tercakup | Ketergantungan Bend (`verification.md`) | Trace validation (`crates/harness`) |
|---|---|---|---|---|
| 1 | `refresh_vs_user.qnt` (Model 1, diperbarui dari `queue_guard.qnt` + P15a/P15b/P21) | `R08` (Law 11), `R09` (Law 12), `R12`, `R13`, `R14`, `R15`, `R16`, `R17` | `R01`, `R02` | Ya — semua urutan `model_based` + skenario terarah (`RemoveStaleLock`, retry, lock window) |
| 2 | `fetch_vs_local.qnt` (Model 2, diselaraskan ke PRD Law 10 / `M2-1`) | `R07` (Law 10) | `R06` | Ya — semua urutan `model_based` yang menyentuh `Push`/`Fetch`/`RemoteMoves` + skenario terarah (`FetchRequested` + `PushRequested`) |
| 3 | `cancel.qnt` (Model 3, diperbarui dari `cancel_updated.qnt` + P16) | `R11`, `R13` (lock sisa cancel), `R19` | `R04`, `R10` | Ya — setiap `CancelSoon` / `cancel_after_file` di `model_based` & `decision_conformance` + skenario cancel terarah |
| 4 | `rebase_flow.qnt` (Model 4 baru, dipromosikan dari `explore/b-phases/rebase_flow.qnt` + P17) | `R08` (Law 11 fase), `R20`, `R21`, `R22` | `R05`, `R01`, `R06` | Ya — semua urutan `InteractiveRebase` & `Replay` (cherry-pick/revert + `OutsideAbort`) + skenario `RebaseCancelRequested` / `NoCommit` terarah |
| 5 | `notices_core.qnt` + `notices.qnt` (Model 5 baru, dipromosikan dari `explore/c-notices/notices.qnt` + P20) | `R23`, `R24`, `R25` | — | **Core (`notices_core.qnt`):** Ya — semua urutan `model_based` + skenario `ReadFailed`/`NoticeDismissed`/`PushRejected` terarah. **UI (`notices.qnt`):** `quint run` + `quint verify` saja (`crates/app` GPUI tidak berjalan di headless Linux — dinyatakan jujur, tanpa memalsukan event UI). |

---

#### Model 1: `specs/quint/refresh_vs_user.qnt` (Refresh, OpQueue, Guard, Retry & Stale Lock)

**Pemetaan variabel state:**

| Variabel model | Sumber pengamatan di `crates/harness` |
|---|---|
| `disk.idx` (`ver`), `disk.head`, `disk.lock` (`Free \| Ours \| Foreign \| Stale`) | Observasi langsung `.git/index` (hash byte penuh via `record::observe`), `HEAD`, dan keberadaan/kepemilikan `.git/index.lock` |
| `core.snap` (`idx.ver`, `head`, `locked`), `core.snapRead`, `core.readsNext`, `core.fresh` (`Fresh \| Pending(id) \| Failed(id)`) | `app.state.snapshot`, `app.state.reads` sesudah `core::step` |
| `core.queue`, `core.running`, `core.retry`, `core.lockRemoval` (`Idle \| Removing`) | `app.state.ops.{queued, running, retry, lock_removal}` sesudah `core::step` |
| `shell` (`None \| Some({ op, kind, phase })`) | Status fase sub-langkah dari probe `shell` (§3): `UndoSnap \| CheckLock \| CheckValues \| Acquire \| GitCheck \| GitRun \| Install \| Done(outcome)` |
| `reads` (daftar `ReadState` dalam perjalanan, `stage 0 \| 1`) | Daftar `Command::ReadState` aktif + probe `ReadHeadIndex` (`stage 0 → 1`) → `ReadLock` |
| `watch` (`bool`), `removeCmd` (`bool`) | Flag pending `DiskChanged` / `Command::RemoveStaleLock` di driver |

**Pemetaan aksi kode → aksi model (1:1, tanpa penggabungan):**

| Label trace NDJSON | Lokasi kode Rust (`file:line`) | Aksi model Quint | Observasi yang dicek di trace |
|---|---|---|---|
| `init` | `crates/core/src/step.rs::open` (`:32`) + read awal | `init` | `core.fresh == Pending(1)` atau post-initial-read |
| `userFileStage` | `step.rs:51-62` (`Event::FileRequested` / `FilesRequested` stage/unstage → `enqueue` + `dispatch`) | `userFileStage` | `queueLen`, `runningKind`, `basedOn` |
| `userPatchStage` | `step.rs:45-50` (`Event::StageRequested` / `UnstageRequested` → `enqueue_index_write` + `dispatch`) | `userPatchStage` | `queueLen`, `runningKind`, `refused` |
| `userCommit` | `step.rs:294-301` (`Event::CommitRequested` → `enqueue` + `dispatch`) | `userCommit` | `queueLen`, `runningKind` |
| `userOtherWrite` | `step.rs` semua write lain yang masuk `OpQueue` (`Discard`, `CreateBranch`, `SwitchBranch`, `DeleteBranch`, `RenameBranch`, `Stash*`, `CherryPick`, `Revert`, `InteractiveRebase`, `Continue`, `Skip`, `Abort`, `ResolveFile`, `Push`, `Fetch`, `Undo`) → `enqueue` + `dispatch` | `userOtherWrite` | `queueLen`, `runningKind`, `usesIndexLock`, `takesUndo` |
| `userCancelQueued` | `step.rs:568-577` (`Event::OpCancelRequested` pada op di `queued`) | `userCancelQueued` | `queueLen` berkurang 1 |
| `userRemoveStaleLock` | `step.rs:469-484` (`Event::RemoveStaleLockRequested` → `remove_stale_lock`) | `userRemoveStaleLock` | `lockRemoval` (`Removing` jika diterima, `Idle` + `Refused` jika ditolak) |
| `userRefresh` | `step.rs:365` (`Event::RefreshRequested` → `request_read`) | `userRefresh` | `fresh == Pending(id)` |
| `watcherFire` | `step.rs:387-391` (`Event::DiskChanged` → `request_read`) | `watcherFire` | `fresh == Pending(id)` |
| `shellReadIndex` | `crates/shell/src/read.rs:46-49` (probe `ReadHeadIndex`) | `shellReadIndex` | `readId`, `head`, `indexVer` |
| `shellReadLock` | `read.rs:74-78` (probe `ReadLock`) + `step.rs:392` (`Event::StateRead` → `apply_read` + `dispatch`) | `shellReadLock` | `readId`, `locked`, `fresh`, `snapHead`, `snapIndex` |
| `shellReadFailed` | `read.rs:34` (`Event::ReadFailed`) + `step.rs:393-400` | `shellReadFailed` | `readId`, `fresh` |
| `shUndoSnapshot` | `crates/shell/src/undo.rs::try_snapshot` (`:103-163`) + `step.rs:284` (`UndoSnapshotTaken`) atau skip (`app.rs:333`) | `shUndoSnapshot` | `ok` (`true` → `CheckLock`/`Acquire`; `false` → `Done(PreconditionChanged)`) |
| `shCheckLock` | `crates/shell/src/precondition.rs:163-169` (probe `CheckLock`) | `shCheckLock` | `free` (`false` → `Done(PreconditionChanged)`) |
| `shCheckValues` | `precondition.rs:173-195` (probe `CheckValues`, + `check_refs`/`check_stash`/`rebase::check`) | `shCheckValues` | `ok` (`false` → `Done(PreconditionChanged)`) |
| `shAcquire` | `precondition.rs:261-272` (`IndexLock::acquire` / `acquire_index`, probe `LockAcquire`) — dipakai `write_paths`, `write_patch`, `run_commit`, `undo` byte-restore | `shAcquire` | `ok` (`true` → `disk.lock == Ours`) |
| `shGitCheck` | `crates/shell/src/staging.rs:287-310` (`git apply --cached --check`, probe `PatchCheck`) — hanya `PatchStage` | `shGitCheck` | `ok`, `class` (`PreconditionChanged` jika `still_holds` gagal, `Bug` jika tidak) |
| `shGitRun` | `crates/shell/src/runner.rs:703` (`run_child` di `run_commit` atau `run_one`, probe `GitSpawned` + `GitExited`) | `shGitRun` | `outcome`, `head`, `indexVer` |
| `shInstall` | `precondition.rs:313-355` (`IndexLock::replace` + `ensure_ours`, probe `LockInstall`) — dipakai `write_paths`, `write_patch`, `run_commit`, `undo` | `shInstall` | `outcome`, `indexVer`, `lock == Free` |
| `coreOpFinished` | `step.rs:415-453` (`Event::OpFinished` → `finish_undo`, retry whole-file ≤ 1×, `request_read`, `dispatch`) | `coreOpFinished` | `outcome`, `retried` (`bool`), `retryId`, `queueLen`, `fresh` |
| `shellRemoveLock` | `precondition.rs::remove_index_lock` (probe `RemoveLockDone`) | `shellRemoveLock` | `disk.lock == Free` |
| `coreStaleLockRemoved` | `step.rs:368-373` (`Event::StaleLockRemoved` → `lock_removal = Idle` + `request_read`) | `coreStaleLockRemoved` | `lockRemoval == Idle`, `fresh == Pending(id)` |
| `outsideWorktreeEdit` | `world.rs` `WriteFile`/`RemoveFile`/`RenameFile` (hanya menyetel `watch = true` tanpa mengubah `index`/`head`/`lock`) | `outsideWorktreeEdit` | `watch == true` |
| `outsideLock` | `app.rs::disturb(HoldLock)` / `world.rs::WhileLocked` (membuat `index.lock`) | `outsideLock` | `disk.lock == Foreign` |
| `outsideRelease` | `world.rs` melepas `index.lock` / `OutsideCommitAll` / `OutsideCheckout` / `OutsideRefresh` / `OutsideIntentToAdd` / `RestageSameSize` | `outsideRelease` | `disk.lock == Free`, `head`, `indexVer`, `kind` (`none\|rewrite\|real\|commit`) |
| `outsideCrash` | Skenario terarah: proses luar meninggalkan `index.lock` stale untuk `RemoveStaleLock` | `outsideCrash` | `disk.lock == Stale` |

*(Catatan: `shellRemoveLock` dan `coreStaleLockRemoved` dipisahkan menjadi 2 baris karena di kode `remove_index_lock` di shell adalah 1 langkah IO dan `Event::StaleLockRemoved` di core adalah 1 langkah `step()` — bisa disisipi proses luar di antaranya!)*

---

#### Model 2: `specs/quint/fetch_vs_local.qnt` (Background/Outside Fetch vs Local Commits & Force Push)

**Pemetaan variabel state:**
- `remote`: interned OID `refs/heads/<branch>` pada bare repo `origin` (diamati langsung dengan `git --git-dir=<origin> rev-parse`).
- `tracking`: interned OID `refs/remotes/origin/<branch>` di disk repo aplikasi.
- `snapTracking`: interned OID `refs/remotes/origin/<branch>` di `app.state.snapshot` (apa yang dibaca `request_push` di `step.rs:1706`).
- `local`: interned OID `refs/heads/<branch>` di disk repo aplikasi.
- `madeLocally`: jumlah/OID target yang dibuat commit lokal (ghost).
- `pendingPush`: `None | Some({ force, lease, localAtReq })` — operasi `WriteRequest::Push` yang sedang antre/berjalan.

**Pemetaan aksi kode → aksi model (1:1):**

| Label trace NDJSON | Lokasi kode Rust (`file:line`) | Aksi model Quint | Observasi dicek |
|---|---|---|---|
| `init` | `World::new` (remote bare + branch `main` sinkron) | `init` | `remote == tracking == local == snapTracking` |
| `remoteMoves` | `world.rs:507` (`remote_moves`, commit baru di bare `origin`) | `remoteMoves` | `remote` berubah, `local` & `tracking` tetap |
| `outsideFetch` | `world.rs:319` (`OutsideFetch`: `git fetch origin`) | `outsideFetch` | `tracking == remote`, `local` tetap |
| `userRequestFetch` | `step.rs:77` (`Event::FetchRequested` → `enqueue` + `dispatch`) | `userRequestFetch` | `fetchQueuedOrRunning` |
| `shellFetch` | `runner.rs` menjalankan `GitArgs::Fetch` + `OpFinished` | `shellFetch` | `tracking == remote`, `local` tetap |
| `stateRead` | `step.rs:392` (`Event::StateRead` → `apply_read`) | `stateRead` | `snapTracking == tracking` |
| `userCommit` | `runner.rs::run_commit` berhasil (atau `OutsideCommitAll` / `Amend` / `Replay` / `Rebase` / `Undo` yang memindahkan branch lokal) | `userCommit` | `local` berubah, `remote` & `tracking` tetap |
| `userRequestPush` | `step.rs:1696-1725` (`Event::PushRequested` → `request_push`: `lease = snapshot.tracking` jika `force`, atau `Refused(NoRemoteValue/NoBranch)`) | `userRequestPush` | `force`, `lease` (`snapTracking`), `acceptedOrRefused` |
| `shellPush` | `runner.rs` `GitArgs::Push` (dengan `--force-with-lease=<ref>:<lease>` untuk `force`, `git.rs`) → `OpFinished` | `shellPush` | `accepted` (`Succeeded` vs `PushRejected`), `remote`, `tracking`, `local` tetap |

---

#### Model 3: `specs/quint/cancel.qnt` (Cancel 3-Langkah, `may_kill`, `landed()`, Retensi Undo)

**Pemetaan variabel state:**
- `kind`: `Killable` (`Commit`, `Fetch`, `Push`, `CreateBranch`, `CreateTag`, `DeleteTag`) vs `NonKillable` (`Pull`, `SwitchBranch`, `DeleteBranch`, `RenameBranch`, `Discard`, `File`, `Files`, `Stash*`, `InteractiveRebase`, `Continue`, `Skip`, `Abort`, `Undo`).
- `core`: `CRunning | CCancelling | CEnded`.
- `cancelCmd`, `cancelFlag`, `termSent`, `polled`, `alive`, `landed` (disk berubah sebelum mati).
- `outcome`: `ONone | OSucceeded | OFailed | OCancelled`.
- `undo`: `UNone | UTaken | UKept | UPruned`.
- `refLock`, `indexLock` (keberadaan lock setelah operasi berakhir).

**Pemetaan aksi kode → aksi model (1:1):**

| Label trace NDJSON | Lokasi kode Rust (`file:line`) | Aksi model Quint | Observasi dicek |
|---|---|---|---|
| `init` | Mulai satu operasi `RunGit` (sesudah `UndoSnapshotTaken` jika `takes_undo_point`) | `init` | `kind`, `undo` (`UTaken` / `UNone`), `core == CRunning` |
| `userCancel` | `step.rs:556-567` (`Event::OpCancelRequested` pada op running → cek `may_kill() \|\| AwaitingAuth`) | `userCancel` | `core` (`CCancelling` jika `may_kill`, tetap `CRunning` jika tidak!), `cancelCmd` |
| `shellCancel` | `runner.rs` `GitRunner::cancel` → `Control::cancel` (probe `CancelFlagSet`) | `shellCancel` | `cancelFlag == true` |
| `shellPoll` | `runner.rs::wait` iterasi `try_wait() == Ok(None)` (probe `CancelPoll`) | `shellPoll` | `polled == true` |
| `shellCheckCancel` | `runner.rs::wait` cek `control.is_cancelled()` → `terminate` (probe `CancelSignalled`) | `shellCheckCancel` | `termSent` |
| `gitPublish` | Disk teramati berubah (mis. marker hook `post-commit` / `landed == true` sebelum/saat exit) | `gitPublish` | `landed == true` |
| `shellFinish` | `runner.rs:703-728` (`run_one_on`: `done.killed` + `self.landed()` → `OpOutcome`) + `step.rs:415` (`OpFinished` → `finish_undo`) | `shellFinish` | `outcome` (`OSucceeded` jika `landed`, else `OCancelled`/`OFailed`), `undo` (`UKept` iff `OSucceeded` & `UTaken`, else `UPruned`), `indexLock == false` |

*(Catatan: `shellPoll` dapat berulang setiap 20 ms selama hook berjalan; dalam trace kita hanya mencatat transisi poll yang relevan atau mengizinkan stutter `shellPoll → shellCheckCancel(cancelFlag=false)` agar hook 200 ms tidak membuat trace membengkak tanpa batas — namun `shellCancel` → `shellPoll` → `shellCheckCancel` → `shellFinish` tetap selalu terpisah!)*

---

#### Model 4: `specs/quint/rebase_flow.qnt` (Interactive Rebase, Conflict Origin, `RebaseCancelRequested`, `NoCommit` Gate)

**Pemetaan variabel state:**
- `disk`: `{ phase: DClean | DRebasing | DMerging | DCherryPick | DRevert, origin, step, conflict, pause: PConflict | PEdit | PNoCommit | PNone, stagedChanges, detached, ver }` (diamati langsung dari file marker `.git/{rebase-merge,rebase-apply,MERGE_HEAD,CHERRY_PICK_HEAD,REVERT_HEAD}` dan `ls-files --unmerged` + `diff --cached --quiet`).
- `app`: `{ rebase: RIdle | REditing | RQueued | RRunning(Starting|Resuming) | RReading(Finish) | RPaused | RDone | RAborted, intent: IRun | IAbortAtPause, snap, fresh, queue, running, undo }`.
- `job`: `None | Some({ req, stage: JStart | JChecked | JRechecked | JRan(outcome) })`.

**Pemetaan aksi kode → aksi model (1:1):**

| Label trace NDJSON | Lokasi kode Rust (`file:line`) | Aksi model Quint | Observasi dicek |
|---|---|---|---|
| `init` | `open` + read awal repo clean | `init` | `disk.phase == DClean`, `app.rebase == RIdle` |
| `userEditPlan` | `step.rs:100-117` (`Event::RebasePlanEdited`) | `userEditPlan` | `app.rebase` (`REditing` atau tetap + `Refused`) |
| `userStartRebase` | `step.rs:118-133` (`Event::RebaseStartRequested`) | `userStartRebase` | `app.rebase` (`RQueued` / `RRunning(Starting)`) |
| `userAbort` | `step.rs:149-158` (`Event::AbortRequested` — tidak pernah menutup `REditing`/`RQueued`!) | `userAbort` | `app.rebase`, `app.intent`, `queueLen` |
| `userRebaseCancel` | `step.rs:159-168` (`Event::RebaseCancelRequested` — hanya milik rebase app) | `userRebaseCancel` | `app.rebase`, `app.intent`, `queueLen` |
| `userContinue` / `userSkip` | `step.rs:86-88`, `:140-146` (`ContinueRequested` / `SkipRequested` → `request_conflict`, termasuk gerbang `NoCommit` `R22`) | `userControl(KContinue \| KSkip)` | `queueLen`, `refusal` (`StagedChanges` / `Unresolved` / `PhaseChanged` / `SkipNotAvailable`) |
| `userResolve` | `step.rs:81-85` (`Event::ResolveFileRequested`) | `userResolve` | `queueLen` |
| `userReplay` | `step.rs:90-99` (`CherryPickRequested` / `RevertRequested`) | `userReplay` | `queueLen` |
| `userForcePush` | `step.rs:72-76` (`Event::PushRequested` saat rebase/konflik — harus ditolak `RepoBusy` saat terjeda) | `userForcePush` | `refusal` (`RepoBusy` / `NoBranch`) |
| `userCancelQueued` | `step.rs:568-577` (`Event::OpCancelRequested` pada op di queue) | `userCancelQueued` | `queueLen`, `app.rebase` |
| `shellUndoSnapshot` | `undo.rs::try_snapshot` + `UndoSnapshotTaken` | `shellUndoSnapshot` | `app.undo == UTaken` |
| `shellCheck` | `runner.rs:286,313` (`precondition::check` + `rebase::check` dengan `origin`, probe `RebaseCheck`) | `shellCheck` | `stage` (`JChecked` vs `JRan(OFailed)`) |
| `shellRecheck` | `runner.rs:695-699` (cek ulang kedua khusus `is_sequencer`, probe `SequencerRecheck`) | `shellRecheck` | `stage` (`JRechecked` vs `JRan(OFailed)`) |
| `gitRun` | `runner.rs:703` (`run_child` rebase/continue/skip/abort/resolve/cherry-pick/revert/push, probe `GitExited`) | `gitRun` | `disk.phase`, `disk.step`, `disk.origin`, `disk.conflict`, `outcome` |
| `opFinished` | `step.rs:415-453` (`OpFinished` → `finish_rebase` + `request_read`) | `opFinished` | `app.rebase` (`RReading(finish)` / `RIdle`), `fresh` |
| `shellRead` / `stateRead` / `readFailed` / `watcherEvent` / `userRefresh` | Sama seperti Model 1 (`read.rs` + `step.rs::apply_read` → `settle_rebase`) | `shellRead`, `stateRead`, `readFailed`, `watcherEvent`, `userRefresh` | `app.rebase` (`RPaused`/`RDone`/`RAborted`/`RIdle`), `app.snap.phase` |
| `outsideContinue` / `outsideSkip` / `outsideResolve` / `outsideAbort` / `outsideRebaseStart` / `outsideMerge` | Aksi git eksternal di `world.rs` / tes terarah (termasuk `ReplayEnd::OutsideAbort` & `r05b` origin swap) | aksi `outside*` masing-masing | `disk.phase`, `disk.origin`, `disk.step` |

---

#### Model 5: `specs/quint/notices_core.qnt` (Trace-Validated) & `specs/quint/notices.qnt` (Full Core+App, `quint run` + `quint verify`)

**Mengapa dipecah dua modul (lapisan murni + lapisan app):**
- `crates/harness` hanya menjalankan `core` + `shell` (tanpa `crates/app` GPUI di headless Linux).
- `notices_core.qnt` memodelkan seluruh transisi `RepoState.notice`, `OpQueue.retry`, `Freshness`, dan `Event::NoticeDismissed` di `crates/core/src/step.rs` — dan **100% trace-validated** dari urutan nyata `crates/harness`.
- `notices.qnt` mengimpor/memperluas `notices_core.qnt` dengan state `RepoView` (`stuck`, `read_failed_notice`, `dismiss_stuck`/`dismiss_read_failed`/`dismiss_success`, `Linger` 2 dtk, `success_timer` 5 dtk, `SyncStrip::lock_held`, `BranchPanel`/`CommitBox` guard P20) — dan diperiksa dengan `quint run` + `quint verify` di CI (tanpa memalsukan trace UI di headless Linux).

**Pemetaan aksi kode → `notices_core.qnt` (1:1):**

| Label trace NDJSON | Lokasi kode Rust (`file:line`) | Aksi model Quint | Observasi dicek |
|---|---|---|---|
| `init` | `step.rs::open` | `init` | `notice == None`, `fresh == Pending` |
| `userRequest` | `step.rs` setiap event user yang `enqueue` (`File`/`Files` → `"Stage"`, `Fetch` → `"Fetch"`, `Push` → `"Push"`, lainnya → `"Other"`) | `userRequest(kind)` | `notice` (`Refused` sebelumnya dibersihkan!), `running.id`, `queueLen` |
| `userRefused` | `step.rs::refuse_because` (mis. patch kosong, nama branch tidak valid, `Undo` kosong, `RemoveStaleLock` ditolak) | `userRefused` | `notice == Refused` |
| `userCancel` | `step.rs::cancel` (queued → `Notice::OpEnded(Cancelled)`; running killable → `cancelling = true`) | `userCancel` | `notice`, `running.cancelling` |
| `userDismiss` | `step.rs:366` (`Event::NoticeDismissed` — termasuk yang dikirim `App::request` di `app.rs:1325`) | `userDismiss` | `notice == None` |
| `opFinished` | `step.rs:415-453` (`Event::OpFinished`: retry pertama whole-file senyap tanpa mengubah `notice`; tabrakan kedua → `OpEnded(Collision)`; push ditolak `Expected` → `PushRejected`; lainnya → `OpEnded(Ok\|Failed\|Cancelled)`) | `opFinished` | `notice.tag`, `retry`, `fresh == Pending` |
| `readFails` | `step.rs:393-400` (`Event::ReadFailed` untuk `latest == read`) | `readFails` | `fresh == Failed`, `notice == ReadFailed` |
| `readLands` | `step.rs:589-614` (`Event::StateRead` → `apply_read`: jika `read >= latest`, `fresh = Fresh` dan **`Notice::ReadFailed` dibersihkan** [P20 `C1`], notice lain bertahan!) | `readLands` | `fresh`, `notice.tag` (tidak pernah `ReadFailed` saat `Fresh`), `snapLock` |
| `diskChanged` | `step.rs:387-391`, `:365`, `:368` (`DiskChanged`, `RefreshRequested`, `StaleLockRemoved` → `request_read`) | `diskChanged` | `fresh == Pending` |

---

#### Audit Lengkap: Tidak Ada Aksi Kode `crates/harness` yang Hilang Diam-Diam

| Event / Command / Transition di `crates/harness` | Status pemetaan |
|---|---|
| Semua `Event::*Requested` tulis (Stage, Unstage, File, Files, Discard, Commit, Branch*, Tag*, Stash*, CherryPick, Revert, InteractiveRebase, Reset, Continue, Skip, Abort, RebaseCancel, ResolveFile, Push, Fetch, Pull, Undo, RemoveStaleLock) | Dipetakan 1:1 di Model 1 (`userFileStage`/`userPatchStage`/`userCommit`/`userOtherWrite`/`userRemoveStaleLock`) & Model 5 (`notices_core`); subset relevan dipetakan juga di Model 2 (`Push`/`Fetch`/`Commit`), Model 3 (`Cancel`), Model 4 (`Rebase`/`Conflict`/`Push`). |
| `Event::DiskChanged`, `StateRead`, `ReadFailed`, `RefreshRequested`, `StaleLockRemoved`, `UndoSnapshotTaken`, `OpFinished`, `OpCancelRequested`, `NoticeDismissed` | Seluruhnya dipetakan 1:1 ke aksi eksplisit di model yang relevan (termasuk `App::request` yang mengirim `NoticeDismissed` terlebih dahulu di `app.rs:1325`). |
| `Event::OpProgress`, `Event::AuthNeeded`, `Event::AuthAnswered`, `Event::UndoStackRestored` | Tidak dibangkitkan oleh `crates/harness` saat ini (UI progress/askpass/SQLite restore); di luar proyeksi 5 model, dicatat eksplisit di Known gaps. |
| `Command::PruneUndo` | Side-effect pembersihan ref undo (`refs/invoke-git/undo/*`); tidak mengubah `OpQueue`/`HEAD`/`index`/`index.lock`; dijaga Bend `R04b` + integration test `shell/tests/undo.rs` (P21). |
| `Transition::WriteFile`, `RemoveFile`, `RenameFile` | Dipetakan ke `outsideWorktreeEdit` di Model 1 (menyetel `watch = true` tanpa mengubah `index`/`head`/`lock`) sehingga `DiskChanged(Worktree)` berikutnya selalu sah di trace. |
| `Transition::InWindow`, `UndoInWindow`, `WhileLocked`, `OutsideCommitAll`, `OutsideCheckout`, `OutsideRefresh`, `OutsideIntentToAdd`, `OutsideFetch`, `OutsideRemoteMoves`, `ReplayEnd::OutsideAbort`, `CancelSoon` | Seluruhnya memancarkan label aktor luar / cancel eksplisit pada titik eksekusi persisnya di `app.rs` / `world.rs`. |

**Penambahan skenario terarah di `crates/harness/tests/trace_conformance.rs`** (agar 100% aksi di 5 model dilatih oleh trace nyata, bukan hanya yang kebetulan muncul di `model_based` acak):
- Skenario `RemoveStaleLock` (stale lock → `RemoveStaleLockRequested` → `shellRemoveLock` → `StaleLockRemoved` → read → write) untuk Model 1.
- Skenario `FetchRequested` (app fetch) + `PushRequested { force: true }` + `RemoteMoves` untuk Model 2.
- Skenario `CancelSoon` (killable commit, non-killable pull, dan `cancel_after_file` post-commit landed) untuk Model 3.
- Skenario `RebaseCancelRequested` + `AbortRequested` saat `Editing` + `NoCommit` staged refusal (`R22`) untuk Model 4.
- Skenario `ReadFailed` → recovery (`C1`), double collision retry (`I5`/`I6`), `PushRejected`, dan `NoticeDismissed` untuk Model 5 (`notices_core`).

---

### §3. Titik Pengamatan & Desain Seam Tes `shell`

Beberapa langkah model terjadi **di dalam satu pemanggilan fungsi `shell`** (`precondition::check`, `IndexLock::acquire` → `replace`, `read_state`, `rebase::check` → `is_sequencer` recheck → `run_child`, `wait()` cancel poll). Tanpa titik pengamatan di dalam `shell`, `crates/harness` hanya melihat awal & akhir fungsi `shell`, yang akan melanggar aturan kesetiaan ("langkah yang dua di kode harus tetap dua di trace").

**Desain seam pengamatan (mematuhi Architecture Rule 2 — nol logika bisnis di `shell`):**
1. **Cargo feature opt-in `trace-probe` di `crates/shell/Cargo.toml`** (default **off**; hanya diaktifkan oleh `crates/harness/Cargo.toml` via `shell = { path = "../shell", features = ["trace-probe"] }`).
   - Build produksi (`crates/app`) tidak bergantung pada `harness` sehingga kode probe tidak terkompilasi sama sekali di binary rilis (0 overhead, 0 risiko perubahan perilaku).
2. **Modul tipis `crates/shell/src/probe.rs`** (hanya dikompilasi di bawah `#[cfg(feature = "trace-probe")]`):
   - `pub enum ShellStep` (enum data murni berisi fakta IO yang baru terjadi: `ReadHeadIndex`, `ReadLock { locked }`, `CheckLock { free }`, `CheckValues { ok }`, `RebaseCheck { ok }`, `SequencerRecheck { ok }`, `LockAcquire { ok }`, `PatchCheck { ok }`, `GitSpawned`, `GitExited { success, killed }`, `CancelFlagSet`, `CancelPoll`, `CancelSignalled`, `LockInstall { ok }`, `RemoveLockDone`).
   - Satu helper fungsi `pub(crate) fn emit(step: ShellStep)` yang memanggil sink thread-local / scoped `Arc<dyn Fn(ShellStep) + Send + Sync>` bila terpasang (dan no-op jika `None`).
   - **Tipe kembalian `emit` adalah `()` (unit)** — probe secara statis tidak mungkin mengembalikan keputusan, mengubah error, memblokir, atau menunda eksekusi. **Nol logika bisnis di `shell` (Rule 2 terjaga penuh).**
   - Untuk thread worker `GitRunner` (`runner.rs` spawn thread per job), `Job` hanya mewarisi `Option<Probe>` (clone `Arc`) agar event dari thread git (`CheckLock`, `CheckValues`, `RebaseCheck`, `SequencerRecheck`, `LockAcquire`, `GitSpawned`, `CancelPoll`, `CancelSignalled`, `GitExited`, `LockInstall`) terkirim ke perekam trace urutan yang sama secara thread-safe (`Mutex<TraceRecorder>`).
3. **Titik `probe::emit(...)` persis di `crates/shell`:**
   - `crates/shell/src/read.rs`: setelah baca `head` + `index_id` (`:49` → `ReadHeadIndex`), setelah cek `index.lock` (`:78` → `ReadLock`).
   - `crates/shell/src/precondition.rs`: setelah cek `lock.exists()` di `check` (`:169` → `CheckLock`), setelah `check_values` (`:194` → `CheckValues`), setelah `IndexLock::acquire`/`acquire_index` (`:264, :271` → `LockAcquire`), setelah `IndexLock::replace` (`:354` → `LockInstall`), setelah `remove_index_lock` (`RemoveLockDone`).
   - `crates/shell/src/staging.rs`: setelah `git apply --cached --check` (`:305` → `PatchCheck`).
   - `crates/shell/src/rebase.rs`: di akhir `rebase::check` (`:134` → `RebaseCheck`).
   - `crates/shell/src/runner.rs`: setelah recheck `is_sequencer` (`:699` → `SequencerRecheck`), sebelum/sesudah `run_child` (`:703` → `GitSpawned` / `GitExited`), di `Control::cancel` (`CancelFlagSet`), dan di `wait()` (`CancelPoll` / `CancelSignalled`).
4. **Catat di `docs/DECISIONS.md` (lihat Q2):** keputusan menambahkan feature `shell/trace-probe` read-only (`()`) sebagai seam observasi F5.

---

### §4. Daftar Pembaruan Model (Ditulis dari Kode Saat Ini Pasca P15a–P21)

Semua perubahan di bawah disusun dari pembacaan langsung kode pada `main` (`e5a0795`), bukan dari hasil pemeriksaan:

1. **`specs/quint/refresh_vs_user.qnt` (Model 1 — menggantikan versi atomik lama):**
   - Menyerap arsitektur `explore/a-queue/queue_guard.qnt` dan memperbaruinya terhadap **P15a, P15b, P21**:
     - Pisahkan `shellRun` atomik menjadi `shUndoSnapshot` → `shCheckLock` → `shCheckValues` → `shAcquire` → `shGitCheck` (hanya `PatchStage`) → `shGitRun` → `shInstall` sesuai jalur nyata tiap jenis write (`FileStage`, `PatchStage`, `Commit`, `OtherWrite`).
     - P15b: `PatchStage` (`staging.rs::write_patch`) dan `Commit` (`runner.rs::run_commit`) kini memegang `IndexLock` di atas index privat (`shAcquire` → ... → `shInstall`), dan kegagalan `git apply` mengecek `lock.still_holds` sebelum klasifikasi (`A1`, `A2` window, `A5` tertutup); `OtherWrite` (`run_one`) tetap tanpa `IndexLock` (celah `R12` tercatat jujur).
     - P15a: tambah `lockRemoval: Idle | Removing`, `userRemoveStaleLock` (wajib `fresh_disk()` + `HeldByOther` + antrean kosong + `Idle`), `dispatch` tertahan saat `Removing`, `shellRemoveLock` → `coreStaleLockRemoved`, dan `shInstall` mengecek `ensure_ours` (`A6` stale-read & `A7` tertutup).
     - P21: `shUndoSnapshot` yang gagal membatalkan eksekusi write termasuk `PatchStage` (`ApplyPatchToIndex` skip).
     - Retry whole-file `OpQueue::retry` (`R14`): `coreOpFinished` mengantre ulang sekali di depan saat `!wasRetry && FileStage && PreconditionChanged` (`attempt <= 2`), `dispatch` membebaskan `based_on` khusus `retry`.
     - Pisahkan `read_state` menjadi `shellReadIndex` → `shellReadLock` + `shellReadFailed`.
     - Tambah `outsideWorktreeEdit` (memicu `watch` tanpa mengubah `index`/`head`) dan `quiescent` stutter.
   - **Pemisahan jujur invariant vs temuan/trade-off terbuka (lihat Q3):**
     - Invariant yang harus lulus: `noWriteUnderForeignLock` (Law 12), `neverClobbersLock` (`A7`), `retryAtMostOnce` (`R14`), `runningMatches` (`R09`), `snapshotIsDisk` (Law 11 / `R08`), `collisionNeverClassedBug` (`R17`), `lockedWritesApplyOnExpectedState` (`FileStage`/`PatchStage`/`Commit`), `progressIfQuietGated` (`R15`, dengan gate `diff_is_current` P15b).
     - Properti yang sudah diketahui melanggar pada kode saat ini (dan **tidak** dilemahkan diam-diam — lihat `specs/FINDINGS.md` & `DECISIONS.md`): `noOverwriteOfUnseenChange` (`A3`/`D2`, trade-off `DECISIONS 2026-12-01`), `commitHasOnlySeenContent` varian queue-wait (residual (3) P15b: `CommitRequested` tanpa `based_on`), `writesApplyOnExpectedState` untuk `OtherWrite` non-locked (`run_one`), dan `neverRemovesLiveLock` varian user mengonfirmasi lock hidup lama (residual P15a). Lihat Q3 untuk cara penanganannya di `allInvariants` CI.

2. **`specs/quint/fetch_vs_local.qnt` (Model 2 — selaraskan ke PRD Law 10 / `M2-1`):**
   - Sesuai keputusan eksplisit user 2026-12-02 (`DECISIONS.md` baris 67): hapus variabel `reviewed` terpisah dan pakai `snapTracking` (nilai tracking terakhir yang dibaca ke `snapshot` saat `PushRequested`, `step.rs:1704-1712`).
   - Pisahkan `userRequestFetch` → `shellFetch`, tambah `outsideFetch`, `stateRead`, `userRequestPush` → `shellPush` (normal & force), dan `quiescent`.
   - Invariant `fetchNeverMovesALocalBranch` & `forcePushLeasesOnLastFetchedValue` (Law 10).

3. **`specs/quint/cancel.qnt` (Model 3 — menggantikan versi 1-langkah lama):**
   - Menyerap `explore/b-phases/cancel_updated.qnt` dan memperbaruinya terhadap **P16**:
     - Model cancel 3-langkah (`userCancel` → `shellCancel` → `shellPoll` → `shellCheckCancel` → `gitDies` → `shellFinish`).
     - P16 `R10`: `Pull` (`Merge`/`Rebase`) dan write non-atomik memiliki `may_kill == false` (sehingga `userCancel` tidak mengirim `CancelOp` saat tidak `AwaitingAuth` — `B-C1`/`B-C4` tertutup!).
     - P16 `R04`/`R11`: `shellFinish` mengecek `landed` (`runner.rs:711`) dan melaporkan `OSucceeded` + `UKept` bila tulis sudah mendarat (`B-C2` tertutup!).
   - **Catatan jujur Windows `B-C5` (lihat Q3):** di `platform == Unix` seluruh invariant (`law13NeverHalfWritten`, `law13CancelledMeansUnchanged`, `law8ChangedKeepsUndo`, `noLeftoverLock`, `nothingRunsAfterOutcome`) lulus; di `platform == Windows`, `noLeftoverLock` gagal (`B-C5` belum diverifikasi/diperbaiki di Windows).

4. **`specs/quint/rebase_flow.qnt` (Model 4 baru, dipromosikan dari `explore/b-phases/rebase_flow.qnt`):**
   - Diperbarui terhadap **P17**:
     - `Operation::Rebase` membawa `origin`, dicek di `check_operation` dan `rebase::check` (`B-R1` tertutup!).
     - Pisahkan `userAbort` (`Event::AbortRequested`) dan `userRebaseCancel` (`Event::RebaseCancelRequested`) (`B-R2` tertutup!).
     - Tambah `pause: PNoCommit` + `stagedChanges` + `continueGate` menolak `StagedChanges` (`R22` tertutup!).
     - Tambah fase `DCherryPick`/`DRevert` agar cocok dengan transisi `Replay` di `crates/harness`.
   - **Catatan jujur residual P17 / `B-R3`:** jika saat `quint verify` ditemukan pelanggaran baru (mis. `B-R3` celah check→spawn `Push` di `run_one`, atau `Reading + AbortAtPause` origin mismatch dari catatan P17), kita **tidak melemahkan invariant** — dicatat sebagai bug di `specs/FINDINGS.md` dan bila model CI gagal invariant-nya, disimpan di `specs/quint/explore/` sesuai aturan prompt Bagian 2 #1.

5. **`specs/quint/notices_core.qnt` + `specs/quint/notices.qnt` (Model 5 baru, dipromosikan dari `explore/c-notices/notices.qnt`):**
   - Diperbarui terhadap **P20**:
     - `readLands` membersihkan `Notice::ReadFailed` saat `fresh` kembali `Fresh` (`C1` tertutup!).
     - `RepoView::dismiss` dipecah menjadi `dismissStuck`, `dismissReadFailed`, `dismissSuccess` (`C2` tertutup!).
     - Slot banner `read_failed` dipisah dari `stuck` (tampil bersamaan, `ReadFailed` tidak tertutup `stuck`), dan `panelDismiss` tidak menghapus `Notice::ReadFailed` (`C3` tertutup!).
     - `show_success` mempertahankan `hovered` saat pointer di atas banner (`C4` tertutup).
   - `notices_core.qnt` berisi bagian murni `core` (trace-validated oleh TLC + `quint verify`); `notices.qnt` menambahkan lapisan `app` (`RepoView`, `Linger`, `SyncStrip`) untuk `quint run` + `quint verify`.

---

### §5. Jadwal & Perintah Tunggal

1. **Perintah tunggal lokal & CI (di `xtask`):**
   - **`cargo xtask trace-check`** (Linux; di Windows/macOS skip jelas dengan pesan `SKIPPED` seperti Bend, atau gagal jika `INVOKE_TRACE=required`):
     1. Menjalankan `INVOKE_TRACE_DIR=<tmp> cargo test -p harness --test model_based --test decision_conformance --test trace_conformance` sehingga `crates/harness` menulis file NDJSON abstrak per urutan & per model (`<tmp>/<model>/trace-*.ndjson`).
     2. Memverifikasi SHA-256 `tla2tools.jar`, `CommunityModules-deps.jar`, dan `apalache.jar` (mengunduh ke `~/.cache/invoke-git/f5-tools` bila belum ada; gagal keras jika hash tidak cocok).
     3. Mengompilasi tiap model secara sekuensial (`quint compile --target tlaplus`), menggabungkan batch NDJSON langsung dari Rust (tanpa bergantung pada `jq`), dan menjalankan satu proses TLC per model (`-workers 1 -deadlock`).
     4. Exit `0` hanya jika **100% trace di semua model `ACCEPTED`**; exit non-0 dengan ringkasan file + nomor baris gagal jika ada satu pun `REJECTED`.
   - **`cargo xtask quint-verify`** (Linux):
     - Menjalankan `timeout 1800 quint verify --apalache-version 0.47.2 --invariant allInvariants --max-steps <bound>` secara sekuensial untuk setiap model CI di `specs/quint/*.qnt` (bound per model dicatat di `specs/quint/README.md` & `docs/spec/verification.md`).
2. **Workflow CI GitHub Actions:**
   - **Setiap push (tetap cepat):** `.github/workflows/quint.yml` tetap menjalankan `quint typecheck` + `quint run --max-samples 10000 --max-steps 30` pada setiap model CI di `specs/quint/*.qnt` (tidak memerlukan Java/Apalache/TLC).
   - **Berkala (nightly Linux + `workflow_dispatch`):** workflow baru `.github/workflows/quint-nightly.yml` (schedule cron harian di jam sepi, mis. `0 19 * * *` UTC / 02:00 WIB, `timeout-minutes: 90`) di `ubuntu-latest` dengan OpenJDK 17 (`actions/setup-java` pinned `17`), Quint `0.25.1`, Apalache `0.47.2` (di-cache), dan TLC `1.8.0` + `CommunityModules` (verifikasi SHA-256 + cache), menjalankan:
     - Job 1: `INVOKE_TRACE=required cargo xtask trace-check` (validasi trace dari seluruh 256 urutan `model_based` + `decision_conformance` + `trace_conformance`).
     - Job 2: `cargo xtask quint-verify` (bounded exhaustive check pada seluruh model CI).
   - *Alternatif jika tidak ingin memakai menit GitHub Actions tiap malam:* cron bisa dipasang di VPS Linux via `cron` / `/schedule`, sementara `.github/workflows/quint-nightly.yml` tetap menyediakan `workflow_dispatch` (+ cron mingguan). Lihat Q4.

---

### §6. Usulan Crate Baru

- **Tidak ada crate baru di luar tabel build-vs-library PRD.**
  - Penulisan trace NDJSON di `crates/harness` dan penggabungan array JSON batch di `xtask` memakai format deterministik sederhana langsung dengan `std::fmt`/`std::io` (~60–100 baris, tanpa `serde`/`serde_json`, konsisten dengan `DECISIONS.md` 2026-11-24).
- **Alat eksternal non-crate baru (khusus Linux CI & VPS, tidak masuk repo, dipin SHA-256):**
  - `tla2tools.jar` (TLC `v1.8.0` prerelease `rev: ee917f6`) dan `CommunityModules-deps-202611060952.jar` (lihat Q1).

---

### §7. Pertanyaan Gerbang Bagian 1 (Menunggu Persetujuan User Setelah Review Silang)

- **Q1 (Pinning TLC 1.8.0):** Upstream `tlaplus/tlaplus` menimpa aset release `v1.8.0` tiap nightly, sehingga SHA-256 akan pecah jika mengunduh langsung dari upstream. Usulan: **(A — direkomendasikan)** simpan salinan imutabel `tla2tools-1.8.0-ee917f6.jar` dan `CommunityModules-deps-202611060952.jar` sebagai aset release khusus (mis. tag `tools-tlc-ee917f6`) di repo GitHub `brendatamaar/invoke-git` (tetap dicek SHA-256, tidak masuk git tree), atau **(B)** build TLC dari commit `ee917f6` di CI + cache.
- **Q2 (Seam observasi `shell/trace-probe`):** Setujukah menambah feature Cargo opt-in `trace-probe` (off di build produksi `app`, callback read-only `Fn(ShellStep) -> ()`, nol logika bisnis — mematuhi Rule 2) pada `crates/shell` agar langkah-langkah internal shell tetap terpisah di trace? Akan dicatat di `docs/DECISIONS.md`.
- **Q3 (Invariant untuk residual/temuan terbuka di Model 1, 3, 4):** Beberapa temuan F1 sengaja berstatus residual/trade-off (`A3`/`D2` retry `DECISIONS 2026-12-01`, `CommitRequested` tanpa `based_on` residual P15b, `OtherWrite` non-locked `run_one`, konfirmasi lock hidup residual P15a, serta `B-C5` Windows hard-kill pada Model 3). Usulan:
  - Di model CI (`specs/quint/*.qnt`), `allInvariants` mencakup semua invariant yang **seharusnya lulus** pada kode saat ini (mis. Model 3 `platform == Unix` di CI sementara `B-C5` Windows tetap tercatat di `FINDINGS.md` & `Known gaps`; Model 1 `lockedWritesApplyOnExpectedState` untuk write terkunci), sementara properti residual yang sengaja terbuka dinyatakan sebagai properti terpisah bernama eksplisit (mis. `knownOpen_*`, bukan dihapus atau disamarkan) agar setiap kali kita ingin mengujinya tetap terlihat jujur — **atau** apakah Anda lebih memilih menyimpan model dengan pelanggaran residual di `specs/quint/explore/` sampai semua residual ditutup di fase bug-fix baru?
- **Q4 (Jadwal berkala):** Jalankan `quint-nightly.yml` setiap malam di GitHub Actions (`ubuntu-latest`, ~15–25 menit total per malam), atau cukup mingguan + `workflow_dispatch` di GitHub Actions dan harian di VPS?

---

### Checklist Review Silang Bagian 1
- *(Akan diisi setelah review silang read-only oleh Claude Opus 5.5.)*
