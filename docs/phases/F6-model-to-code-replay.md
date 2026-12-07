# F6 - Model-to-code replay
Status: in-progress
Depends on: F5
Parallel-safe with: -

## Goal
Interleaving langka yang hampir mustahil dibangkitkan secara acak diambil dari model Quint, lalu dijalankan pada kode sungguhan lewat conformance test level urutan (`crates/harness`). Ini melengkapi F5 dari arah sebaliknya: F5 menangkap kode yang melakukan sesuatu yang tidak ada di model, F6 menangkap kode yang gagal melakukan sesuatu yang diharuskan model.

## Tasks

### Bagian 1: Desain (berhenti untuk persetujuan user)
- [x] **Desain F6 (orchestrator):** dokumentasikan (1) sumber trace & daftar interleaving langka paling bernilai per model (dari temuan F1 & F5), (2) penerjemahan trace 1:1 ke aksi termasuk injeksi tengah-shell lewat seam `trace-probe` F5, (3) penilaian dengan twin git + reference Bend + perbandingan state abstrak per langkah (+ spesifikasi 3+ planted bugs), (4) jadwal trace regresi di CI Linux & trace baru berkala, dan (5) usulan crate baru (jika ada).
- [ ] **Review silang read-only (keluarga model lain):** review Desain Bagian 1, revisi bila ada temuan, lalu **berhenti** dan tunggu persetujuan user (termasuk untuk seam & keputusan crate baru).

### Bagian 2: Implementasi (hanya setelah disetujui user)
- [ ] **Pengambil trace & kumpulan trace regresi (subagent `extractor`, worktree terpisah):** perintah manual `cargo xtask replay-extract` (+ `replay-fresh`) dan kumpulan trace ITF regresi tersimpan di `specs/quint/replay/traces/`.
- [ ] **Penerjemah & pemutar trace (subagent `player`, worktree terpisah):** perluasan seam step-hook opt-in `crates/shell/src/probe.rs` (bila disetujui), parser ITF & penerjemah 1:1 + unit test penerjemah + pemutar trace (`crates/harness/tests/model_replay.rs`) dengan penilaian twin git, reference Bend, dan state abstrak per langkah.
- [ ] **Bukti bisa gagal (planted bugs di kode Rust, lalu dikembalikan):** minimal 3 planted bugs wajib (shell tanpa cek ulang setelah proses luar menulis, cancel tengah operasi meninggalkan state tak bisa dilanjutkan/dipulihkan, dan notice error tertimpa sukses operasi lain), dengan catatan khusus untuk bug yang hanya tertangkap replay (bukan urutan acak).
- [ ] **Registry, CI, dan `docs/spec/verification.md` (orchestrator):** perbarui owner / `also` di `crates/harness/src/laws.rs`, tabel Fixtures and CI, bagian conformance test level urutan, dan celah yang masih terbuka setelah F6.
- [ ] **Pemeliharaan akhir (orchestrator):** jalankan pemeliharaan sesuai kendali perubahan `specs/BRIEF.md` untuk **semua** model Quint dan law Bend; catat status (`in sync`, `updated`, `bug`, `blocked`) dan majukan `sync:` hanya untuk yang terkonfirmasi sesuai.
- [ ] **Review silang akhir (keluarga model lain, seluruh arsitektur verifikasi F0–F6):** fokus pada lapisan tumpang tindih, celah model vs kode yang masih terbuka, dan pemeriksaan yang belum pernah terlihat gagal; lalu jalankan DoD penuh.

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
- Desain Bagian 1 ditulis oleh orchestrator (**Gemini 4 Neon**); menunggu review silang read-only lintas keluarga (**Claude Opus 5.5**) sebelum diajukan ke gerbang persetujuan user.

---

## Desain Bagian 1 (draft awal — sebelum review silang)

### §1. Sumber Trace & Daftar Interleaving Langka

#### Mekanisme ekstraksi trace dari model Quint
Semua model Quint tetap menjadi sumber kebenaran interleaving (`specs/quint/{refresh_vs_user,fetch_vs_local,cancel,notices_core}.qnt` dan `specs/quint/explore/rebase_flow.qnt`). Pengambilan trace menggunakan dua jalur resmi Quint `0.25.1` (keduanya menghasilkan format standar **ITF JSON**, `.itf.json`):

1. **Jalur utama — `quint run --mbt --out-itf` (simulasi terarah dengan `--invariant "not(<witness>)"` dan `--seed`):**
   - Terverifikasi langsung di VPS dengan Quint `0.25.1`: `--mbt` menyematkan `"mbt::actionTaken": "<namaAksi>"` dan `"mbt::nondetPicks": { ... }` pada **setiap state** dalam `.itf.json`.
   - Dengan `--seed <tetap>`, ekstraksi 100% deterministik dan cepat (milidetik–detik, tanpa JVM/Apalache), serta menghasilkan label aksi eksak tanpa perlu menebak dari diff state.
2. **Jalur simbolik — `quint verify --apalache-version 0.47.2 --out-itf` (untuk interleaving sangat dalam/langka yang jarang dicapai simulasi acak, mis. skenario `A7`):**
   - Dijalankan sekuensial dengan lock port `8822` yang sama seperti `xtask/src/quint.rs` dan `timeout`.
   - Karena `quint verify` tidak menulis `mbt::actionTaken`, setiap model yang membutuhkan witness simbolik memiliki modul wrapper witness tipis di `specs/quint/replay/<model>_witnesses.qnt` yang meng-`import` model CI **tanpa mengubah 1 baris pun di `specs/quint/*.qnt`** (mematuhi kendali perubahan `specs/BRIEF.md`), menambahkan satu variabel ghost `replayAction: str` yang disetel 1:1 di setiap cabang aksi serta definisi predikat witness `w_*`. Dengan begitu, baik trace dari `quint run --mbt` maupun `quint verify` selalu membawa label aksi eksplisit.
3. **Perintah manual ekstraktor:**
   - `cargo xtask replay-extract [--model <nama>] [--case <id>]` — mengekstrak ulang kumpulan trace regresi ke `specs/quint/replay/traces/<model>/<case>.itf.json` dengan manifest `specs/quint/replay/manifest.toml` (atau tabel terstruktur di `xtask/src/replay.rs`) yang mencatat model, witness, jalur (`run`/`verify`), seed/bound, dan commit `sync:`.
   - `cargo xtask replay-fresh [--model <nama>] [--samples <N>]` — mengambil trace acak baru dari model (`quint run --mbt --n-traces <N> --max-steps 30`) ke direktori temporer lalu langsung menjalankannya lewat pemutar trace `crates/harness`, sebagai mode penjelajahan berkala.

#### Daftar 20 interleaving langka paling bernilai (dari temuan F1 & F5)

Seluruh 20 kasus berikut menargetkan perilaku yang **harus lulus** pada kode sehat saat ini (berasal dari bug F1 yang telah diperbaiki di P15a–P21 dan invariant F5). Celah/bug yang sengaja masih terbuka (`F5-1`, `B-R3`, `B-C5`, UI `notices.qnt`) **tidak** dijadikan kasus regresi hijau yang dilemahkan; statusnya dicatat eksplisit sebagai *known gaps*.

| # | Model | ID Kasus Regresi | Interleaving Langka (Witness) | Sumber F1/F5 & Law/Rule |
|---|---|---|---|---|
| 1 | Model 1 (`refresh_vs_user`) | `m1_check_to_acquire_outside_index` | `FileStage` melewati `shCheckLock` + `shCheckValues`, lalu `outsideOther` mengubah `.git/index` tepat sebelum `shAcquire` → `IndexLock::acquire` menolak (`PreconditionChanged`), git tidak dijalankan | `A1`, `P15b`, `R01c`, Law 12 (**target Planted Bug #1**) |
| 2 | Model 1 | `m1_commit_check_to_acquire_outside_head` | `Commit` melewati `shCheckValues` + `shCheckRefs`, lalu `outsideOther` menggeser `HEAD` sebelum `shAcquire` → ditolak sebelum `git commit` berjalan | `A2`, `P15b`, `R01c`, Rule 4 |
| 3 | Model 1 | `m1_lock_clobber_still_holds` | `FileStage` sukses `shAcquire`, lalu proses luar menukar `index.lock` sebelum `shVerify`/`shInstall` → `IndexLock::verify` / `still_holds` gagal (`ok=false`), `.git/index` tidak rusak | `A7` (shell half), `P15a`, Law 12 |
| 4 | Model 1 | `m1_stale_lock_removal_blocks_dispatch` | Snapshot menunjukkan `HeldByOther`; `userRemoveStaleLock` berjalan (`Removing`) sementara `userFileStage` antre → `dispatch` menahan write sampai `shellRemoveLock` + `coreStaleLockRemoved` + baca segar | `A6`, `A7`, `P15a`, Law 12 |
| 5 | Model 1 | `m1_second_remove_lock_while_pending_refused` | `userRemoveStaleLock` kedua saat `fresh == Pending` (baca pasca-hapus belum mendarat) dan proses luar sudah mengambil lock baru → ditolak `Refused(NoStaleLock)`, lock hidup tidak dihapus | `A6`, `P15a`, Law 12 |
| 6 | Model 1 | `m1_whole_file_retry_once_then_collision` | Whole-file `FileStage` menabrak `outsideLock` pada percobaan 1 (retry senyap `retried=true`) lalu menabrak `outsideLock` lagi pada percobaan 2 → berhenti (tidak retry ke-2) dan melaporkan `PreconditionChanged` | `R14`, F5 planted bug #1 |
| 7 | Model 1 | `m1_patch_stage_collision_not_bug` | `PatchStage` (`ApplyPatchToIndex`) menabrak perubahan luar tepat di jendela `shAcquire` / `shGitCheck` → diklasifikasikan `PreconditionChanged`, bukan `ErrorClass::Bug` | `A5`, `P15b`, `R17`, Law 15 |
| 8 | Model 1 | `m1_read_split_lock_appears_mid_read` | `outsideLock` muncul tepat di antara `shellReadIndex` (`ReadHeadIndex`) dan `shellReadLock` (`ReadLock`) → `coreStateRead` melihat `snapLocked=true` sehingga write berikutnya ditahan | Law 11, Law 12 |
| 9 | Model 1 | `m1_undo_snapshot_fails_skips_write` | Proses luar mengubah index sebelum `shUndoSnap` pada write yang mengambil titik undo → snapshot gagal `PreconditionChanged`, write di-skip tanpa menyentuh git | `P21`, `R01`, Law 8 |
| 10 | Model 2 (`fetch_vs_local`) | `m2_remote_moves_force_push_rejected` | `userRequestFetch` → `shellFetchDone` → `coreStateRead` (`snapTracking=r0`) → `remoteMoves` (`r1`) → `userCommit` → `userRequestPush(force=true)` → ditolak remote (`accepted=false`, lease `r0`) | Law 10, `R06`, `R07` |
| 11 | Model 2 | `m2_outside_fetch_before_read_uses_snap_lease` | `remoteMoves` (`r1`) → `outsideFetch` (`tracking=r1`, tetapi `coreStateRead` belum mendarat sehingga `snapTracking=r0`) → `userRequestPush(force=true)` memakai lease `r0` (snapshot, bukan disk) → ditolak sampai read mendarat | `M2-1`, Law 10, `R07` |
| 12 | Model 2 | `m2_fetch_never_moves_local` | `remoteMoves` + `userCommit` + `userRequestFetch` → `shellFetchDone` memperbarui `tracking` tanpa memindahkan `local` | Model 2 `fetchNeverMovesALocalBranch` |
| 13 | Model 3 (`cancel`) | `m3_cancel_killable_commit_in_hook` | `Commit` (`killable=true`, `hasUndo=true`) terhenti di `pre-commit` hook → `userCancel` → `shellCancel` → `shellPoll` → `shellCheckCancel` → `shellOutcome(OCancelled)` → `coreOpFinished`: HEAD/index utuh, tanpa lock, undo diprune (`UPruned`) | Law 13, `R10`, `R04` |
| 14 | Model 3 | `m3_cancel_lost_race_after_land_keeps_undo` | `Commit` (`killable=true`, `hasUndo=true`) sudah mendarat di HEAD lalu terhenti di `post-commit` hook → `userCancel` → `shellCancel` → `shellCheckCancel` → `landed() == true` → `shellOutcome(OSucceeded)` → `coreOpFinished` menjaga undo (`UKept`) | `B-C2`, `P16`, `R11`, Law 8, Law 13 |
| 15 | Model 3 | `m3_cancel_non_killable_pull_not_killed` | `Pull` (`killable=false`, `hasUndo=true`) sedang berjalan → `userCancel` diabaikan (`core=CRunning`, `cancelCmd=false`), tidak ada `CancelFlagSet`/`CancelSignalled`, operasi selesai utuh/resumable | `B-C1`, `B-C4`, `P16`, `R10`, Law 13 (**target Planted Bug #2**) |
| 16 | Model 4 (`explore/rebase_flow`) | `m4_queued_skip_refused_on_swapped_origin` | Rebase paused pada cabang `a` (step 1/2), `userSkip` antre saat read pending; proses luar `outsideAbort` + rebase cabang `b` (step 1/2) → `coreStateRead` → `dispatch` menolak `Skip` karena `origin` beda | `B-R1`, `P17`, `R05a`, Law 9 |
| 17 | Model 4 | `m4_conflict_abort_not_swallowed_by_draft` | Draft rebase terbuka (`REditing`) + proses luar memicu konflik `DMerging` → `userAbort` meng-abort merge (`MERGE_HEAD` hilang), sedangkan `userRebaseCancel` hanya menutup draft | `B-R2`, `P17` |
| 18 | Model 4 | `m4_sequencer_recheck_catches_outside_change` | `RebaseContinue` melewati `shellCheck` (`RebaseCheck`), lalu proses luar mengubah index/state tepat sebelum `shellRecheck` (`SequencerRecheck`) → ditolak sebelum `git rebase --continue` | `R05b`, `runner.rs:723` (**target tambahan Planted Bug #1**) |
| 19 | Model 5 (`notices_core`) | `m5_read_failed_clears_on_fresh_keeps_other_errors` | (a) `readFails` → `Notice::ReadFailed` → `diskChanged` → `readLands(Fresh)` membersihkan `ReadFailed`; (b) error notice non-`ReadFailed` (`Failed`/`Collision`/`Refused`) bertahan melewati `readLands(Fresh)` dan `userRequest` non-`Refused` | `C1`, `P20`, `R23`, `R24`, `R25` (**target Planted Bug #3 — lapisan core**) |
| 20 | Model 5 | `m5_double_collision_surfaces_notice_no_third_try` | Whole-file `Stage` tabrakan ke-1 (retry senyap, `notice=None`) → tabrakan ke-2 (`retry=-1`, `notice=Collision`) → `userDismiss` membersihkan notice | `R14`, `R25` |

---

### §2. Penerjemahan Trace ke Aksi & Perluasan Seam Tengah-Shell

#### Prinsip 1:1 (kebalikan F5)
- Setiap langkah trace ITF `(action, nondetPicks, targetState)` diterjemahkan ke **tepat satu** aksi konkret pada pemutar (`crates/harness/src/replay.rs`).
- Aksi yang tidak ada dalam tabel pemetaan model menyebabkan **panic segera** (`unknown model action`), bukan dilewati diam-diam.
- Aksi `quiescent` (hanya ada di model untuk mencegah deadlock `quint verify`) dan `coreOther` ditolak pada trace regresi yang dipilih (atau pada mode `--fresh`, `quiescent` hanya diverifikasi sebagai stutter tanpa mengubah state kode/disk).

#### Perluasan seam `crates/shell/src/probe.rs` (injeksi deterministik di tengah operasi shell)
Di F5, `crates/shell/src/probe.rs` menyediakan `probe::emit(step: ShellStep) -> ()` di bawah Cargo feature opt-in `trace-probe` (off by default, absen dari `crates/app`, diverifikasi `cargo tree -p app -e features`). Saat ini `emit` hanya mengirim ke `mpsc::Sender<ShellStep>` non-blocking.

Untuk menjalankan interleaving **di tengah operasi shell** (misalnya `outsideOther` tepat setelah `CheckValues` dan sebelum `LockAcquire`, atau `outsideLock` tepat setelah `ReadHeadIndex` dan sebelum `ReadLock`, atau `userCancel` tepat setelah `GitSpawned`), F6 mengusulkan perluasan minimal pada `crates/shell/src/probe.rs` (tetap di bawah `#[cfg(feature = "trace-probe")]`):

```rust
pub type StepHook = Arc<dyn Fn(&ShellStep) + Send + Sync>;
```
- `probe::install_with_hook(sender: Option<Sender<ShellStep>>, hook: Option<StepHook>) -> ProbeGuard` (mewarisi `hook` yang sama ke worker thread `GitRunner::run` persis seperti `sender` di F5).
- Di `probe::emit(step: ShellStep)`: kirim `step` ke `sender` (jika ada) lalu panggil `hook(&step)` (jika ada). **`emit` tetap mengembalikan `()` (unit)** — secara statis mustahil mengubah nilai kembali, keputusan, atau cabang kontrol di `shell`. **Rule 2 tetap utuh 100% (nol logika bisnis di `shell`).**
- **Cara kerja penjadwalan aksi tengah-shell:**
  - Ketika pemutar trace melihat urutan langkah ITF seperti `[..., shCheckValues, outsideOther, shAcquire, ...]`, pemutar mengenali bahwa `outsideOther` terjadi **saat operasi shell sedang berjalan** tepat setelah `ShellStep::CheckValues`.
  - Pemutar memasang `StepHook` satu-kali (berbasis antrean `VecDeque<(ShellStepMatcher, Box<dyn FnOnce() + Send>)>`) pada `App` sebelum mengeksekusi perintah `Command` shell terkait.
  - Saat thread shell mencapai `probe::emit(ShellStep::CheckValues { ok: true })`, hook memicu aksi `outsideOther` di repo nyata (dan mencatatnya pada twin git bila relevan) secara sinkron **sebelum** shell melanjutkan ke baris berikutnya (`IndexLock::acquire`).
  - Untuk **Model 3 (`cancel`)**, operasi `Commit` menggunakan `pre-commit` atau `post-commit` hook berbasis file sentinel (mengikuti pola `crates/shell/tests/runner.rs::slow_hook`) yang menunggu dilepaskan; hook pada `ShellStep::GitSpawned` / `CancelPoll` memicu `Event::OpCancelRequested` (`userCancel`) dan `GitRunner::cancel` (`shellCancel`) secara deterministik tanpa `sleep` rapuh.

#### Tabel pemetaan kebalikan 1:1 (ringkas per model)

| Model | Aksi Model (ITF) | Aksi Kode Nyata (`crates/harness`) |
|---|---|---|
| **Model 1** | `userFileStage` / `userPatchStage` / `userCommit` / `userDiscardPatch` / `userDiscardPath` / `userUndo` / `userRunGitPlain` | Kirim `Event::{FileRequested, StageRequested, CommitRequested, DiscardRequested, UndoRequested, ...}` ke `core::step` |
| | `userCancelQueued` / `userRemoveStaleLock` / `userRefresh` / `watcherFire` | Kirim `Event::{OpCancelRequested, RemoveStaleLockRequested, RefreshRequested, DiskChanged}` ke `core::step` |
| | `shellReadIndex` → `shellReadLock` → `coreStateRead` | Jalankan `shell::read::read_event` (dengan hook bila ada `outside*` antara `ReadHeadIndex` & `ReadLock`) lalu serahkan `Event::StateRead` ke `core::step` |
| | `shUndoSnap` → `coreUndoSnapshotTaken` | Jalankan `UndoRunner::snapshot` lalu serahkan `Event::UndoSnapshotTaken` (atau `OpFinished` bila gagal) ke `core::step` |
| | `shCheckLock` / `shCheckValues` / `shCheckRefs` / `shCheckStash` / `shRebaseCheck` / `shSequencerRecheck` / `shAcquire` / `shGitCheck` / `shGitRun` / `shVerify` / `shInstall` / `shWorktreeInstall` / `shLockRelease` | Diverifikasi 1:1 terhadap aliran `ShellStep` yang dipancarkan oleh `GitRunner`/`StagingRunner`/`DiscardRunner`/`UndoRunner`; setiap `outside*` di antaranya disuntikkan via `StepHook` tepat pada titik probe sebelumnya |
| | `coreOpFinished` / `shellRemoveLock` / `coreStaleLockRemoved` | Serahkan `Event::OpFinished` / jalankan `precondition::remove_index_lock` / serahkan `Event::StaleLockRemoved` ke `core::step` |
| | `outsideWorktreeEdit` / `outsideLock` / `outsideRelease` / `outsideCrash` / `outsideOther` | Mutasi nyata di repo (`fs::write`, tulis/hapus `.git/index.lock`, `git add`/`git commit` eksternal) + sinkronkan twin git bila perlu |
| **Model 2** | `remoteMoves` / `outsideFetch` / `userCommit` | Push dari klon ke-3 ke bare remote / `git fetch` luar / commit lokal |
| | `userRequestFetch` / `userRequestPush` | Kirim `Event::{FetchRequested, PushRequested { force }}` ke `core::step` |
| | `shellFetchDone` / `shellPushDone` / `coreOpFinished` / `coreStateRead` | Jalankan `GitRunner` (`Fetch`/`Push`), serahkan `Event::OpFinished`, lalu `read_event` → `Event::StateRead` |
| **Model 3** | `init(killable, hasUndo)` | Siapkan operasi `Commit` (`killable=true`, `pre-commit` atau `post-commit` hook sesuai apakah trace mencapai `landed=true`) atau `Pull` (`killable=false`) dengan/tanpa titik undo |
| | `userCancel` → `shellCancel` → `shellPoll` → `shellCheckCancel` → `shellOutcome` → `coreOpFinished` | `Event::OpCancelRequested` → `GitRunner::cancel` → verifikasi probe `CancelFlagSet`, `CancelPoll`, `CancelSignalled`, `ShellOutcome` → `Event::OpFinished` |
| | `gitStep` / `gitFails` / `gitDies` | Dikendalikan secara deterministik oleh fase hook (`pre-commit` vs `post-commit` vs exit gagal) sesuai `pc`/`landed`/`ownFailure` target di trace ITF |
| **Model 4** | `userEditPlan` / `userStartRebase` / `userContinue` / `userSkip` / `userAbort` / `userRebaseCancel` / `userResolve` / `userReplay` / `userForcePush` | Kirim event rebase/konflik/push terkait ke `core::step` |
| | `shellUndoSnapshot` / `shellCheck` / `shellRecheck` / `gitRun` / `shellRead` | Jalankan runner shell nyata dengan verifikasi probe `RebaseCheck` / `SequencerRecheck` / `GitSpawned` + `StepHook` untuk gangguan `outside*` di antaranya |
| | `outsideContinue` / `outsideSkip` / `outsideResolve` / `outsideAbort` / `outsideRebaseDir` / `outsideMerge` | Jalankan perintah `git` eksternal yang bersesuaian di repo nyata |
| **Model 5** | `userRequest` / `userRefused` / `userCancel` / `userRemoveLock` / `userDismiss` / `opFinished` / `readFails` / `readLands` / `diskChanged` | Kirim event terkait ke `core::step` (didukung repo nyata + gangguan `HoldLock`/read error untuk memicu hasil `Ok`/`Failed`/`Collision`/`Cancelled`/`Rejected` yang diminta trace) |

**Tes unit penerjemah (`crates/harness/src/itf.rs` & `crates/harness/src/replay.rs`):**
- Parsing ITF: `#bigint` (positif/negatif), `#set`, `#tup`, sum type `{"tag", "value"}`, escape string JSON, `mbt::actionTaken` & `replayAction`, serta penolakan JSON rusak / tipe tidak cocok.
- Penerjemahan: verifikasi setiap label aksi valid di 5 model memetakan ke tepat satu varian rencana aksi, dan label asing (`"unknownAction"`) ditolak keras.

---

### §3. Penilaian (Oracles) & Rencana Bukti Bisa Gagal (Planted Bugs)

Setiap trace yang diputar oleh `crates/harness/tests/model_replay.rs` dinilai serentak oleh **tiga acuan**:

1. **Twin git (oracle isi repo):** setelah setiap langkah stabil (setiap titik tenang pasca-`coreOpFinished` / `coreStateRead` / `outside*`), bandingkan isi index (`ls-files --stage --debug`), `HEAD`, semua branch & remote ref, isi worktree, dan ketiadaan `index.lock` tertinggal terhadap repo twin git (menggunakan pembanding yang sama di `crates/harness/src/world.rs`).
2. **Reference Bend (`specs/bend/decisions/RUN.bend`, Linux):** `App` tetap menyalakan `Recorder` F4 selama replay; pada teardown setiap trace replay, seluruh titik keputusan (`R01`–`R06`, `R10`, Law 15) dikirim dalam 1 batch ke `specs/bend/decisions/RUN.bend` (wajib lulus saat `INVOKE_BEND=required` di CI Linux; skip jelas di Windows/macOS).
3. **Perbandingan state abstrak vs state model ITF di setiap langkah:** pada setiap langkah `k` (`0..len(states)`), pemutar memproyeksikan state nyata (disk + `core::RepoState` + hasil `ShellStep` yang baru dipancarkan) menggunakan proyektor/interner yang konsisten dengan F5 `crates/harness/src/trace.rs`, lalu membandingkan field teramati terhadap `states[k]` dari file ITF:
   - Model 1: `disk.lock`, kesesuaian relasi ID `head`/`indexVer`, `core.fresh`, `queue.length()`, `running` ada/tidak, `retry` ada/tidak, `lockRemoval`, `ok`/`free`/`outcome` langkah shell.
   - Model 2: kesesuaian relasi ID `remote`/`tracking`/`snapTracking`/`local`, `force`, `lease`, `accepted`.
   - Model 3: `core` (`CRunning`/`CCancelling`/`CEnded`), `cancelCmd`, `cancelFlag`, `termSent`, `landed`, `outcome`, `undo` (`UNone`/`UTaken`/`UKept`/`UPruned`), `indexLock`.
   - Model 4: `disk.phase`, `origin`, `step`, `pause`, `app.rebase`, `app.fresh`, `app.notice`.
   - Model 5: `core.fresh`, `core.queue.length()`, `core.running.id != -1`, `core.retry != -1`, `core.removingLock`, `core.notice.tag`.
   - Ketidakcocokan pada langkah `k` langsung menggagalkan tes dengan mencetak: nama file trace ITF, nomor langkah `k`, aksi model, nilai diharapkan (dari ITF), dan nilai aktual (dari kode).

#### Spesifikasi 3+ Planted Bugs Wajib (Bagian 2)

| # | Bug yang Ditanam di Kode Rust (lalu dikembalikan) | Kasus Replay yang Menangkap | Mengapa Terbukti Bernilai (vs Urutan Acak) |
|---|---|---|---|
| **1** | **Shell menjalankan git tanpa mengecek ulang setelah proses luar menulis:** hapus pemeriksaan `check_values` di dalam `IndexLock::acquire` (`crates/shell/src/precondition.rs`) **dan** (uji terpisah) hapus `SequencerRecheck` di `crates/shell/src/runner.rs:723` | `m1_check_to_acquire_outside_index` & `m4_sequencer_recheck_catches_outside_change` | **Hanya tertangkap replay (tidak tertangkap urutan acak `model_based`)**: urutan acak hanya menyuntikkan gangguan `InWindow` *sebelum* `precondition::check`, tidak pernah di celah sub-milidetik antara `CheckValues` dan `LockAcquire` / `SequencerRecheck`. |
| **2** | **Cancel di tengah operasi meninggalkan state yang tidak bisa dilanjutkan atau dipulihkan:** ubah `WriteRequest::may_kill()` (`crates/core/src/ops.rs`) agar `GitArgs::Pull` menjadi killable (`true`) **dan** (uji terpisah) ubah `finish_undo` (`crates/core/src/step.rs`) / `Job::landed()` (`crates/shell/src/runner.rs`) agar cancel pasca-mendarat membuang undo point | `m3_cancel_non_killable_pull_not_killed` & `m3_cancel_lost_race_after_land_keeps_undo` | **Menangkap race deterministik yang nyaris mustahil di urutan acak**: `m3_cancel_lost_race_after_land_keeps_undo` memaksa cancel mendarat tepat setelah commit menulis `HEAD` (di dalam `post-commit` hook), sementara `m3_cancel_non_killable_pull_not_killed` memaksa cancel tepat saat `Pull` berjalan. |
| **3** | **Notice error tertimpa sukses operasi lain (lapisan `core` di Linux):** ubah `apply_read` (`crates/core/src/step.rs:608`) dari `if matches!(state.notice, Some(Notice::ReadFailed { .. })) { state.notice = None; }` menjadi `state.notice = None;` (sehingga sukses operasi baca `StateRead` menimpa `Notice::OpEnded(Failed)` / `Notice::Refused`), **dan** (uji terpisah) ubah `enqueue` (`crates/core/src/step.rs:506`) agar menghapus semua notice termasuk `Failed` | `m5_read_failed_clears_on_fresh_keeps_other_errors` | **Catatan transparansi arsitektur:** di `crates/core/src/step.rs:437-449`, `state.notice` adalah slot tunggal yang memang diganti oleh `Event::OpFinished(Succeeded)`; perlindungan agar *banner* error (`RepoView::stuck`) tidak tertimpa *banner* sukses operasi lain (`RepoView::success`) berada di `crates/app/src/repo_view.rs` (`specs/quint/notices.qnt`, P20 `C2`), yang tidak bisa di-build/run pada VPS headless Linux (`AGENTS.md`). Bug #3 menguji sisi `core` yang dapat dijalankan di Linux (`apply_read` + `enqueue`), sedangkan sisi `crates/app` tetap dicatat pada celah terbuka & checklist Windows. |

---

### §4. Jadwal & Integrasi CI

1. **Kumpulan trace regresi tetap (setiap push di CI Linux):**
   - 20 file `.itf.json` disimpan di `specs/quint/replay/traces/<model>/<case>.itf.json` (ukurannya kecil, masing-masing ~3–25 KB).
   - Dijalankan oleh `cargo test -p harness --test model_replay` — yang **otomatis berjalan di setiap push di CI Linux** (di dalam job `core` `.github/workflows/ci.yml` lewat `cargo xtask check --core` bersama `INVOKE_BEND=required`).
   - Karena file ITF sudah tersedia di repo, job CI `core` **tidak** perlu memasang Quint, Node, Java, atau TLC; waktu tambahannya hanya beberapa detik.
   - Kasus Model 3 yang bergantung pada sinyal POSIX (`SIGTERM` + shell hook) diberi `#[cfg(unix)]` (berjalan di Linux & macOS; dicatat di checklist Windows), sedangkan kasus Model 1, 2, 4, 5 berjalan lintas platform (dengan Bend check aktif di Linux dan `SKIPPED` jelas di Windows/macOS).
2. **Trace baru berkala dari model:**
   - Disediakan lewat perintah manual Linux **`cargo xtask replay-fresh [--model <nama>] [--samples <N>]`** (default mis. 10 trace baru per model dari `quint run --mbt --max-steps 30`, diputar langsung lewat `crates/harness`).
   - Konsisten dengan keputusan `docs/DECISIONS.md` 2026-12-07 Q4 (F5): **tanpa cron / tanpa workflow GitHub Actions baru** agar tidak memakai menit GHA berkala. (Bila user ingin menambahkan cron GHA khusus untuk `replay-fresh`, opsi itu dicantumkan di Q4 di bawah.)

---

### §5. Usulan Crate Baru

- **Rekomendasi: TIDAK ada crate baru** di luar tabel build-vs-library `docs/PRD.md`.
  - Parser JSON/ITF minimal (~220 baris pure Rust, tanpa `unsafe`) ditulis langsung di `crates/harness/src/itf.rs` (hanya mendukung nilai JSON standar + tag ITF `#bigint`, `#set`, `#tup`, dan sum type `tag`/`value`), lengkap dengan unit test parser.
  - Konsisten dengan `xtask` (nol dependensi eksternal) dan F5 (`DECISIONS.md` 2026-12-07).
- **Alternatif (bila user lebih memilih crate):** menambahkan `serde` + `serde_json` khusus pada `crates/harness/Cargo.toml` (keduanya sudah ada secara transitif di `Cargo.lock` lewat `reqwest`/Zed, tetapi tidak tercantum di tabel build-vs-library PRD).

---

### §6. Pertanyaan Gerbang Bagian 1 (Menunggu Persetujuan User setelah Review Silang)

1. **Q1 — Perluasan seam `crates/shell/src/probe.rs` (`StepHook`):** Apakah disetujui memperluas modul opt-in `trace-probe` di `crates/shell/src/probe.rs` dengan `StepHook` (`Arc<dyn Fn(&ShellStep) + Send + Sync>`, tetap mengembalikan `()` tanpa logika bisnis / Rule 2, tetap di bawah `#[cfg(feature = "trace-probe")]`, dan dijaga absen dari `crates/app` oleh `cargo tree -p app -e features`) untuk menyuntikkan gangguan `outside*` & sinkronisasi cancel tepat di tengah operasi shell?
2. **Q2 — Crate baru untuk membaca ITF:** Pilih **(A — Rekomendasi)** nol crate baru dengan parser ITF minimal pure Rust di `crates/harness/src/itf.rs` + unit test penuh, atau **(B)** tambah `serde` + `serde_json` ke `crates/harness/Cargo.toml`?
3. **Q3 — Cakupan Planted Bug #3 di headless Linux:** Apakah disetujui memverifikasi Planted Bug #3 di Linux pada lapisan `core` (`apply_read` tidak menghapus error non-`ReadFailed` saat baca sukses + `enqueue` tidak menghapus `Failed` saat op baru masuk), sembari mencatat secara eksplisit bahwa lapisan banner `RepoView::stuck` vs `success` (`crates/app`, `notices.qnt`) tidak dapat dijalankan di headless Linux dan masuk checklist Windows?
4. **Q4 — Jadwal trace baru berkala:** Pilih **(A — Rekomendasi, konsisten dengan F5 Q4)** perintah manual Linux `cargo xtask replay-fresh` tanpa cron GHA (sementara 20 trace regresi tetap jalan di setiap push CI Linux lewat `cargo xtask check --core`), atau **(B)** tambahkan workflow cron mingguan di GitHub Actions untuk `replay-fresh`?
