# F4 - Decision invariants
Status: in-progress
Depends on: F2, F3, P15a, P16, P17, P18
Parallel-safe with: -

## Goal
Fungsi keputusan satu langkah terbukti di Bend dan dipakai sebagai acuan di conformance test level urutan (crate `harness`); undo model buatan tangan dihapus.

## Tasks
Bagian 1 (desain, hanya dokumen):
- [x] Desain di bawah ("Desain") + entri `docs/DECISIONS.md` berstatus usulan.
- [ ] Review silang read-only oleh keluarga model lain; temuan terverifikasi masuk desain, yang ditolak dicatat dengan alasan.
- [ ] **Berhenti** menunggu persetujuan user.

Bagian 2 (hanya setelah disetujui):
- [ ] Orkestrator: tetapkan format antarmuka Bend (`specs/bend/decisions/WIRE.bend` kerangka + daftar kode `fail`), lalu dua subagen worktree:
  - [ ] **bend-decisions**: `specs/bend/decisions/` (`WIRE`, `REF`, `LAWS`, `PROOF`, `RUN`), `--verdict` → `ALL PROOFS CHECK`, catatan cakupan.
  - [ ] **recorder**: perekaman, abstraksi, generator baru, dan tes abstraksi di `crates/harness`.
- [ ] Planted bug (lihat "Planted bug"), dibandingkan dengan undo model lama sebelum dihapus; hasil di Handoff notes.
- [ ] Hapus undo model buatan tangan dan toleransi yang sudah punya pengganti (sebut tiap blok).
- [ ] Registry `crates/harness/src/laws.rs` (owner + `also`, termasuk Law 15), `docs/spec/verification.md` (acuan per law, Bend ↔ Quint, level urutan), `check_docs`.
- [ ] Pemeliharaan cakupan yang tersentuh (BRIEF "Kendali perubahan").
- [ ] Review silang akhir seluruh diff oleh keluarga model lain.

## Definition of Done
- `timeout 600 bend specs/bend/decisions/PROOF.bend --verdict` menghasilkan `ALL PROOFS CHECK`; tiap file Bend punya `covers:` dan `sync:`.
- `INVOKE_BEND=required cargo test -p harness` lulus di VPS.
- `cargo test -p harness --test laws_registry` lulus.
- `cargo xtask check --core` lulus (pengecualian tiga tes pre-existing P13/P14 seperti F1–F3, jika masih gagal).
- Semua planted bug tertangkap oleh pemeriksaan baru dan tercatat (dengan perbandingan undo model lama).
- Tidak ada toleransi "the model cannot see" yang dihapus tanpa pengganti.

## Out of scope
Kode produk (`specs/BRIEF.md`, "Aturan kesetiaan"): planted bug ditanam lalu dikembalikan, temuan baru dicatat sebagai temuan. Aturan berstatus kebijakan (`R07`–`R09`, `R11`–`R26`) atau buang. Fungsi data `R27`–`R32` (sudah F3), kecuali sisi urutan Law 15 yang memang milik F4. Trace validation (F5) dan replay (F6).

## Desain

Status: **usulan** (menunggu review silang dan persetujuan user).

### 0. Ringkasan

Tujuh fungsi keputusan (`R01`–`R06`, `R10`) ditulis sebagai reference satu langkah di `specs/bend/decisions/`, dibuktikan memenuhi law-nya, lalu dipakai conformance test level urutan: selama satu urutan, recorder di `crates/harness` mencatat **input yang diamati sendiri** (bukan dari state aplikasi) dan **keputusan aplikasi** untuk setiap titik keputusan, lalu di akhir urutan mengirim semuanya sekaligus ke `RUN.bend`. Reference menghitung keputusan yang benar dan membandingkannya; satu `fail` membuat urutan gagal dan proptest memangkasnya. Twin git tetap satu-satunya penilai isi repo. Supaya keputusan guard dan undo benar-benar menerima input "tolak", generator mendapat aksi **gangguan di jendela** (proses luar bertindak antara rencana core dan pemeriksaan shell), aksi **push** ke remote bare lokal, dan **cancel** saat write berjalan.

### 1. Fungsi keputusan yang dibuktikan

Bentuk umum setiap reference: `decide_X(input) -> Decision`, dan law-nya: "untuk setiap input, `decide_X` memenuhi P". Law ditulis terhadap reference itu sendiri (seperti F1 area D), jadi `--verdict` menjamin reference memenuhi law; conformance menjamin Rust = reference pada input yang teramati.

| ID | Reference Bend (`REF.bend`) | Meniru (Rust) | Law (`LAWS.bend`) | Law PRD |
|---|---|---|---|---|
| R02 | `index_id(skip, file) -> IndexId` dan lemma `index_id_injective` | `crates/shell/src/precondition.rs::index_id`, `content_digest` (P15a) | `id_eq(index_id(s, a), index_id(s, b)) -> bytes_eq(a, b)` untuk `s ∈ {checksum, skipHash}`; berkas dimodelkan sebagai seluruh byte (entri + flag + stat + ekstensi), trailer bebas tabrakan | 12, 8 (lemma) |
| R01 | `guard(kind, expect, disk) -> Accept \| Refuse` dengan `kind ∈ {Full, IndexOnly}` | `precondition::check` (cek `index.lock` lalu `check_values`), `IndexLock::acquire` (`take` lalu `check_values`), `acquire_index`/`check_index` (tanpa `HEAD`), `IndexLock::still_holds` | `guard_sound`: `Accept -> !disk.lock ∧ (kind = Full -> disk.head = expect.head) ∧ id_eq(index_id(disk.index), expect.index)`; `guard_complete`: kondisi itu `-> Accept` (tidak ada penolakan palsu dari guard sendiri; penolakan refresh `D4` tetap sah karena byte berubah) | 12, Rule 4 |
| R03a | `undo_plan(entry, snap) -> Replay(refs, head, index) \| Refuse(reason)` | `crates/core/src/undo.rs::plan` (+ `top`, `ref_mismatch`, `head_restore`, `current_value`, `plan_discard`, `plan_stash_store`) | `undo_overwrites_nothing`: `Replay -> ∀ r ∈ entry.refs. now(r) = after(r) ∧ head_target(snap) = entry.after_head ∧ (effect ≠ Untouched -> id_eq(snap.index, entry.after_index)) ∧ snap.phase = Clean` (stash: hanya `refs/stash`; discard: tanpa ref/index); `undo_restores_recorded`: rencana `Replay` memuat tepat ref tercatat dengan nilai `before`, kecuali `HEAD` yang dipulihkan lewat `head`; `refuse_is_named`: setiap `Refuse` membawa alasan (`NothingToUndo`, `NotUndoable`, `Changed(Ref\|Head\|Index)`, `RepoBusy`) | 8, 9 |
| R03b | `undo_replay(replay, disk_at_run, file_now) -> Run \| Fail` | `crates/shell/src/undo.rs::replay_outcome` (`precondition::check` atas `replay.expect`, `IndexLock::acquire` untuk discard dan `Rewrites` tanpa `HEAD`, `restore_discard` membandingkan byte file dengan `-discard-after`, `tree_can_hold_the_index` untuk `RewritesTree`) | `replay_guarded`: `Run -> guard(Full, replay.expect, disk) = Accept ∧ (discard -> file_now = after_bytes) ∧ (RewritesTree -> tidak ada entri ITA/skip-worktree)` | 8 |
| R03c | `entry_ok(entry) -> Bool` | `crates/core/src/undo.rs::UndoEntry::well_formed`, dipanggil `undo_codec::decode` | `decode_only_well_formed`: entri yang diterima `decode` memenuhi `after_refs` sejajar nama `point.refs`, `reversible = reversal.reversible()`, `RestoreBytes -> refs = [] ∧ head tetap`; dan `plan` atas entri `ok` tidak pernah melewatkan ref (`D5`) | 8 |
| R04 | `finish_undo(pending, takes_point, report) -> Keep \| Prune \| …` dengan `report = shell_report(killed, declined, landed, success)` | `crates/core/src/step.rs::finish_undo`; `crates/shell/src/runner.rs::run_one_on` (cabang `killed`/`declined` → `landed()` → `Succeeded`/`Cancelled`) dan `run_commit` | `prune_only_unchanged`: `Prune -> ¬landed` untuk setiap kombinasi; dua langkah di kode (laporan shell, lalu `finish_undo` core) tetap dua fungsi di Bend, law-nya atas komposisinya | 8, 13 |
| R05 | `conflict_check(expected_op, disk_phase, branch_tip_now) -> Allow \| Refuse` | `crates/core/src/conflict.rs::check_operation` (di `plan_continue`/`plan_skip`/`plan_abort`), `crates/shell/src/rebase.rs::check` (step/total, origin wajib terbaca, origin = harapan, tip branch origin untuk kontrol non-app) | `control_hits_seen_op`: `Allow -> disk_op = expected_op ∧ (rebase -> step, total, origin sama ∧ origin terbaca ∧ (¬app_run -> tip(origin.branch) = origin.tip))` | 9 |
| R06 | `push_decide(head, phase, force, tracking) -> Refuse(reason) \| Args(lease?, refspec)` lalu `push_argv(args) -> [String]` | `crates/core/src/step.rs::request_push` (lease dari snapshot, `NoRemoteValue`), cabang `WriteRequest::Push` di `dispatch` (`still_on`, `!phase.allows_local_writes() -> RepoBusy`), `crates/shell/src/git.rs` (`invocation`, `GitArgs::Push`) | `force_only_with_lease`: `force ∧ Args -> lease = (remote_ref, tracking)` dengan `tracking` = nilai tracking ref di snapshot; `no_blind_force`: argv tidak pernah memuat `--force`, `-f`, `--force-with-lease` tanpa `:<oid>`, atau refspec ber-`+`; `no_push_while_paused`: `phase ∉ {Clean, Bisecting} -> Refuse(RepoBusy)` | 10 |
| R10 | `may_kill(kind) -> Bool` dan `cancel_effect(kind, phase) -> SendCancel \| Ignore` | `crates/core/src/ops.rs::WriteRequest::may_kill`, `GitArgs::may_kill`, `crates/core/src/step.rs::cancel` (kecuali `AwaitingAuth`) | `non_atomic_never_killed`: `kind ∈ NonAtomic -> ¬may_kill(kind)` dengan `NonAtomic` = daftar tertutup dari `CLASSIFICATION.md` R10 (`Pull`, switch/checkout, rename/delete branch, reset, discard, stage/unstage file, stash, conflict control, cherry-pick, revert, rebase); `cancel_respects_kill`: `SendCancel -> may_kill ∨ phase = AwaitingAuth`; `request_and_args_agree`: `may_kill(request) = may_kill(args(request))` | 13 |

Catatan:
- `R03` dipecah menjadi tiga fungsi karena di kode ia tiga langkah terpisah (decode saat baca DB, `plan` di `dispatch` atas snapshot, `replay_outcome` di shell atas disk saat jalan). Satu langkah atomik di kode = satu fungsi Bend; law komposisi (`undo_end_to_end`: `Run` hanya jika `plan` dan `replay` sama-sama menerima) dibuktikan di atas ketiganya.
- `R01` dipakai ulang oleh `R03b`, `R05` (shell `rebase::check` didahului `precondition::check` untuk sequencer di `run_one_on`) dan `R04` (commit di bawah `IndexLock`).
- Isi daftar `NonAtomic` di `R10` adalah bagian dari law, jadi menambah jenis request baru ke daftar `true` tanpa mengubah law membuat conformance gagal; mengubah daftarnya butuh kendali perubahan.
- Kasus D4 (refresh isi sama → tolak) **bukan** pelanggaran `R01`: law ditulis atas byte, dan `R16` (toleransi refresh) adalah kebijakan Quint. Reference tidak dilonggarkan untuk refresh.

### 2. Abstraksi

Prinsip: **input dari pengamatan harness sendiri, keputusan dari keluaran aplikasi.** Kalau input diambil dari `RepoState` aplikasi, pemeriksaan hanya membandingkan aplikasi dengan dirinya. Satu-satunya data yang diambil dari aplikasi adalah apa yang ia putuskan (dan, untuk tes abstraksi, apa yang ia catat).

**Nilai abstrak** (semua `Nat`, di-intern per urutan oleh `Interner` di recorder; 0 = tidak ada):

| Konsep | Diamati dengan | Nilai Bend |
|---|---|---|
| oid commit/ref | `git for-each-ref --format='%(refname) %(objectname)'` dan `git rev-parse` di repo aplikasi (git CLI, bukan gix) | oid → `Nat` |
| nama ref | string ref penuh; `HEAD` = 0, `refs/stash` = 1 (seperti F1) | `Nat` |
| `HEAD` | `git symbolic-ref -q HEAD` + `rev-parse -q --verify HEAD` → `Branch(name, oid) \| Detached(oid) \| Unborn(name)` | tipe `Head` |
| **identitas index** | byte **seluruh** `.git/index` dibaca harness (tanpa trailer jika trailer nol), di-hash SHA-1 oleh harness sendiri → intern | `IndexFile{content: Nat, skip: Bool}`; `Absent` bila tidak ada |
| entri index + flag | `git ls-files --stage --debug` (flag ITA/skip-worktree/assume-unchanged) | hanya untuk twin dan tes `R03b` `RewritesTree` |
| lock | harness sendiri yang membuat/menghapus `.git/index.lock`; diverifikasi `exists()` saat gangguan | `Bool` |
| fase | penanda `.git/` (`MERGE_HEAD`, `rebase-merge/`, `CHERRY_PICK_HEAD`, …) dibaca harness; `rebase-merge/{msgnum,end,head-name,orig-head}` untuk step/total/origin | `Phase` |
| byte file worktree (discard) | `fs::read` → intern | `Nat` |
| tracking ref | `refs/remotes/origin/<b>` dari `for-each-ref` | `Nat` |
| jenis request | dari transisi yang dibangkitkan (bukan dari aplikasi) | enum tertutup |

Identitas index **berbasis seluruh byte file**, bukan tree (`write-tree`) dan bukan daftar entri. Alasannya: `IndexId` Rust adalah checksum seluruh file (atau digest isi saat `skipHash`), jadi perubahan stat saja (`git status` refresh, `D4`) mengubahnya; abstraksi berbasis tree akan buta terhadap itu (inilah sumber toleransi "the model cannot see" sekarang) dan juga buta terhadap flag ITA (`D1`). Sebaliknya, abstraksi tidak memasukkan `mtime` berkas index karena `index_id` pasca-P15a tidak memakainya; kalau suatu saat Rust kembali memakai `mtime`, tes `R02` di bawah gagal.

**Keputusan aplikasi** (dari keluaran, tabel pemetaan tertutup, varian tak dikenal → panic, bukan default):

| Titik keputusan | Yang dibaca dari aplikasi |
|---|---|
| guard (`R01`) | `OpFinished` hasil `Command::RunGit`/`ApplyPatchToIndex`/`ApplyPatchToWorktree`/`ReplayUndo`: `Failed(PreconditionChanged)` dengan disk (fingerprint `.git` + worktree) tidak berubah → `Refuse`; selain itu → `Accept`. `PreconditionChanged` dengan disk berubah → panic "abstraction" (guard tidak boleh menolak setelah menulis) |
| undo plan (`R03a`) | `Notice::Refused{reason}` saat `UndoRequested` → `Refuse(reason)`; `Command::ReplayUndo(replay)` terkirim → `Replay(replay.refs, replay.head, replay.index_effect)` |
| undo replay (`R03b`) | hasil `ReplayUndo`: `Failed(PreconditionChanged)` tanpa perubahan disk → `Fail`; `Succeeded`/`Failed(Expected)` (git menolak checkout) → `Run` |
| decode (`R03c`) | per entri undo yang tersimpan: hasil `undo_codec::decode(encode(entry))` dan dari baris rusak yang dibangkitkan (lihat tes) |
| finish_undo (`R04`) | jumlah entri `state.undo.entries` + perintah `PruneUndo([op])` setelah `OpFinished`; `landed` diamati harness: fingerprint `HEAD`/ref/index sebelum vs sesudah run |
| conflict/rebase (`R05`) | `Notice::Refused{ConflictRefusal::…}` dari core, atau `Failed(PreconditionChanged)` dari shell tanpa perubahan disk, atau run berjalan |
| push (`R06`) | `Notice::Refused` atau `Command::RunGit{args: GitArgs::Push{..}}` → argv lewat fungsi render yang sama dengan shell (`shell::git` invocation, diekspos `pub` hanya bila sudah ada; kalau tidak, render dari `GitArgs` di recorder dan argv di-cek juga oleh unit test shell yang sudah ada) |
| cancel (`R10`) | apakah `Command::CancelOp(op)` dikeluarkan core setelah `OpCancelRequested` |

**Tes abstraksi** (abstraksi tidak terbukti, jadi ia diuji; masing-masing harus pernah gagal pada bug yang ditanam di recorder sendiri):

1. `interner_is_injective_and_stable` (proptest): byte sama → `Nat` sama; berbeda → berbeda; urutan intern tidak mempengaruhi kesamaan.
2. `index_identity_sees_every_byte`: fixture git sungguhan; (a) `git update-index --refresh` setelah `touch` file mengubah identitas walau `write-tree` sama; (b) restage isi beda ukuran sama mengubahnya; (c) `git add -N` mengubahnya; (d) dengan `index.skipHash=true` identitas tetap mengikuti isi. Varian recorder berbasis `write-tree` harus gagal di (a) dan (c).
3. `rust_index_id_partitions_like_bytes` (`R02` di level urutan): untuk setiap pasangan keadaan index yang teramati dalam satu urutan, `precondition::index_id(a) == index_id(b) ⇔ identitas_harness(a) == identitas_harness(b)`. Dikirim ke Bend sebagai kasus `R02` (bukan dicek di Rust) supaya keputusan "sama/beda" dinilai reference.
4. `observed_expect_matches_command_expect`: di setiap `RunGit`/`ApplyPatch…`/`ReplayUndo`, `expect` yang dibawa perintah harus sama dengan pengamatan harness **sebelum** gangguan (head sama; index: partisi sama seperti tes 3). Gagal = core merencanakan atas state yang bukan disk (Law 11) atau abstraksi salah; keduanya harus diselidiki, tidak ditoleransi.
5. `recorded_entry_matches_observation`: setiap entri baru di `state.undo.entries` diabstraksikan dan dibandingkan dengan entri yang dibangun recorder dari pengamatan (nama ref ⊇ ref yang berubah, nilai `before`/`after` = pengamatan, `after_head`, `after_index` = identitas teramati, kelas `Reversal` = tabel transisi → kelas yang sekarang ada sebagai `Hint`). Bug pencatatan (mis. `settle_undo` mengambil nilai `after` yang salah) gagal di sini dengan penanda `abstraction:`.
6. `decision_mapping_is_total`: semua varian `Refusal`, `ConflictRefusal`, `ErrorClass`, `OpOutcome` dipetakan; `match` tanpa `_`.
7. Wire: `decode(encode(f)) == Some{f}` dibuktikan di `PROOF.bend` (seperti F3) + tes echo dari Rust.

Input Bend untuk undo dibangun dari **pengamatan**, dengan nama ref dari entri aplikasi (cakupan op yang dideklarasikan) dan nilainya dari pengamatan; tes 5 memastikan keduanya konsisten.

### 3. Perekaman

- **Di mana:** `crates/harness/src/record.rs` (baru): `Recorder { interner, cases: Vec<Case> }`. `App::exec` mendapat titik kait sebelum dan sesudah `RunGit`, `ApplyPatchToIndex`, `ApplyPatchToWorktree`, `ReplayUndo`; `World` mencatat titik undo, push, cancel, dan kontrol konflik. Recorder **tidak** memutuskan apa pun: ia hanya mengamati dan menyimpan.
- **Isi satu kasus:** `kind` (fungsi keputusan), input teramati (§2), keputusan aplikasi, dan konteks untuk pesan gagal (indeks langkah, baris skrip git yang sudah ada di `World::script`).
- **Kapan dikirim:** semua kasus satu urutan dikirim **sekali** di akhir urutan, dari `StateMachineTest::teardown` (`proptest-state-machine` 0.9 menyediakannya). Panic di teardown menggagalkan kasus proptest sehingga urutan dipangkas; setiap urutan hasil pangkasan direkam ulang dari awal, jadi tidak ada state recorder yang bocor antar kasus.
- **Format kawat:** sama dengan F3: LEB128, frame `IGCF` versi 1, mode `40` (urutan keputusan), jumlah kasus, lalu `len kind field*` per kasus. `RUN.bend` menjawab satu baris per kasus: `<i> ok`, `<i> fail <code>` (keputusan aplikasi ≠ reference; `code` menyebut fungsi dan alasan), `<i> pre <code>` (input melanggar kontrak, artinya bug recorder; tidak pernah di-skip). Proses Bend dijalankan lewat salinan `common/bend.rs` F3 (`INVOKE_BEND`, `INVOKE_BEND_TIMEOUT`).
- **Pesan gagal:** `decision R01 at step 7: app Accept, Bend Refuse (lock held)` + skrip git urutan itu; penanda `decision R0x:` dipakai registry seperti `law 8:` sekarang.
- **Biaya:** satu proses Bend ≈ 0,8 dtk per urutan (diukur: `RUN.bend` graph dengan frame kosong). 256 urutan ≈ 3–4 menit tambahan di CI Linux. Tetap satu proses per urutan agar pemangkasan sederhana; nightly 10.000 urutan menambah ≈ 2,5 jam, atau memakai `INVOKE_DECISION_EVERY=n` (kirim setiap urutan ke-n) **hanya** untuk nightly. Lihat Q2.

**Generator baru** (supaya keputusan "tolak" benar-benar terjadi; tanpa ini guard selalu menerima karena tidak ada apa pun di antara rencana dan pemeriksaan):

| Transisi | Arti | Keputusan yang dilatih |
|---|---|---|
| `InWindow { write, outside }` dengan `outside ∈ {HoldLock, RestageSameSize, Refresh, OutsideCommit, IntentToAdd}` | `App` menjalankan `outside` pada repo aplikasi **dan** twin tepat sebelum shell menjalankan perintah tulis (setelah core merencanakan). `HoldLock` dilepas setelah hasil keluar dan core diberi `DiskChanged` | R01, R02, R03b, R05 |
| `UndoInWindow { outside }` | sama, untuk `ReplayUndo` | R03b |
| `OutsideIntentToAdd { file }` | `git add -N` di luar aplikasi (di kedua repo) | R03 (D1), tes abstraksi 2c |
| `OutsideRefresh` | `git update-index --refresh` setelah `touch` (D4) | R01/R03 dengan byte berubah, isi sama |
| `Push { force }`, `OutsideFetch`, `OutsideRemoteMoves` | remote bare lokal `origin` per repo (aplikasi dan twin punya remote masing-masing, dibuat identik di fixture); `OutsideRemoteMoves` mendorong commit dari klon ketiga ke kedua remote | R06; `Push` juga dibangkitkan saat cherry-pick/revert/rebase berhenti |
| `CancelSoon { write }` | `OpCancelRequested` dikirim segera setelah `RunGit` dimulai (sebelum `OpFinished` diterima) | R04, R10 |
| `ControlAfterOutsideStep` | saat rebase berhenti: proses luar melanjutkan/men-skip satu step, atau abort lalu memulai rebase branch lain sampai step yang sama, lalu aplikasi mengirim kontrol yang dilihat user | R05 |
| `skipHash` fixture | sebagian urutan (mis. 1 dari 4) dibuat dengan `index.skipHash=true` di kedua repo | R02 |

Twin: aksi luar dijalankan di kedua repo; twin hanya menjalankan write jika aplikasi menerimanya (aturan sekarang tetap). Remote bare dibandingkan sebagai bagian `Observed` (ref remote) supaya isi push dinilai twin. Nondeterminisme `CancelSoon` (git bisa selesai sebelum cancel) tidak masalah untuk pemeriksaan karena `landed` diamati; untuk pemangkasan ia bisa membuat urutan pangkasan tidak gagal lagi, jadi kegagalan dicetak lengkap sebelum pemangkasan (`PROPTEST` regression file tetap dipakai).

### 4. Pembagian dengan twin git

| Dinilai Bend (keputusan) | Dinilai twin git (isi) |
|---|---|
| terima/tolak write di guard; alasannya (lock, `HEAD`, index) | isi index (tree **dan** flag entri via `ls-files --stage --debug`), worktree, semua ref, objek, ref remote |
| undo boleh/tidak dan alasannya; ref mana dan ke nilai apa yang direncanakan dipulihkan | hasil undo di disk: twin memulihkan sendiri dari salinan sebelum operasi (ref dengan `update-ref`, index dengan **salinan byte** `.git/index` sebelum operasi, bukan `read-tree`, supaya flag ITA ikut dinilai) |
| titik undo disimpan/dipangkas setelah cancel | apakah repo berubah oleh operasi yang di-cancel (twin menjalankan op yang sama tanpa cancel hanya jika aplikasi melaporkan `Succeeded`) |
| kontrol konflik/rebase boleh/tidak | hasil continue/skip/abort |
| push ditolak atau argv dengan lease | ref di remote bare setelah push |
| request boleh di-kill atau tidak | — |

Tidak ada perbandingan isi konkret yang dipindah ke Bend. Satu-satunya perubahan di twin adalah pemulihan index undo dengan salinan byte (lebih ketat, bukan lebih longgar) dan perbandingan flag entri; keduanya pemeriksaan twin, bukan Bend.

### 5. Pengganti undo model buatan tangan

Yang dihapus adalah **bagian keputusan** model (`enum Expect`, `World::expectation`, `Entry::ambiguous`, `World::mark_ambiguous`, tabel `match (&expect, &outcome)` di `drive_undo`). Bagian yang melakukan undo di twin (`undo_in_twin`, `Kind` untuk ref/stash/discard, `footprint`) **tetap**, karena itu acuan isi (twin), dikurangi menjadi data yang twin perlukan.

| Blok sekarang (`crates/harness/src/world.rs`) | Pengganti |
|---|---|
| `expectation()` → `Refuse("NothingToUndo")` (stack kosong) | `R03a` (`top` → `NothingToUndo`); stack recorder dicek sama panjang dengan stack aplikasi (sudah ada di `check_undo_bookkeeping`) |
| `Kind::Irreversible` → `Refuse("NotUndoable")` | `R03a` (`Reversible::No`) + tes abstraksi 5 (kelas `Reversal` per transisi) |
| `Kind::Discard` → `Accept`/`RefuseFile` dari byte file | `R03a` `plan_discard` + `R03b` (byte file = `-discard-after`, diamati harness) |
| `Kind::StashDrop` → `refs/stash` bergerak? | `R03a` `plan_stash_store` |
| `Kind::Refs{index_dependent}` → `HEAD`/footprint/tree bergerak? | `R03a` (ref tercatat, `after_head`, `after_index` dengan identitas **byte**) + tes abstraksi 5 (footprint ⊆ ref tercatat) |
| `Expect::Either` karena `ambiguous` | dihapus: dengan identitas byte, keputusan atas index yang ditulis ulang proses luar menjadi pasti (`Refuse(Changed(Index))` atau `Accept`), tidak ada "bisa dua-duanya" |
| `(Accept\|Either, Failed(Expected))` → git menolak checkout, twin juga harus menolak | **tetap** di twin (itu keputusan git, bukan aplikasi); Bend hanya menilai bahwa replay boleh dijalankan (`R03b` = `Run`) |
| `push_entry` re-base `after.index_tree` setelah undo | diganti pengamatan: recorder mengambil identitas index setelah undo untuk entri teratas baru; dicek terhadap `UndoPending::Rewinding` aplikasi lewat tes abstraksi 5 |

Toleransi "the model cannot see" dan sejenisnya:

| Lokasi | Toleransi | Pengganti | Status |
|---|---|---|---|
| `world.rs:103` komentar `Entry::ambiguous` | undo boleh ditolak karena index ditulis ulang dengan isi sama | identitas index berbasis byte (§2) + `R03a` | diganti |
| `outside()` → `mark_ambiguous` (`:357`) | aksi git luar | sama | diganti |
| `drive_write` `Failed` → `mark_ambiguous` (`:807`) | run gagal bisa menulis ulang stat index | sama | diganti |
| `recover_from_conflicts` → `mark_ambiguous` (`:954`) | reset keras di kedua repo | sama | diganti |
| `finish_replay` abort, komentar "the model cannot see" (`:1043`–`:1047`) | abort menulis ulang index | sama | diganti |
| `interactive_rebase` gagal → `mark_ambiguous` (`:1240`) | rebase gagal | sama | diganti |
| `drive_undo` `Failed(Expected)` → `mark_ambiguous` (`:1424`) | checkout ditolak git, stat index bisa berubah | sama | diganti |
| `check_state_against_disk`: `refs/invoke-git/` boleh beda sampai event watcher berikutnya | prune ref undo terlambat satu read | — (kebijakan Law 11/`R08`, bukan keputusan Bend) | **sisa**, tidak dihapus |
| `verification.md` "Known gaps": undo setelah git luar boleh ditolak `Changed(Index)` | sama dengan baris pertama | diganti; teks Known gaps diperbarui menjadi "keputusan tolak adalah benar menurut `R01`/`R03`; toleransinya kebijakan `R16`" | diganti |

Tidak ada toleransi lain yang ditemukan (dicari: `cannot see`, `ambiguous`, `Either`, `either outcome`).

### 6. Windows

- Pemeriksaan keputusan (pengiriman ke Bend dan tes 3 yang dinilai Bend) **hanya di Linux**. Di Windows/macOS conformance test level urutan menjalankan pemeriksaan twin git dan tes abstraksi yang murni Rust (1, 2, 4, 5, 6) saja, dan teardown mencetak `SKIPPED: decision check (Bend runs on Linux only)` sekali per tes. Recorder tetap merekam di Windows (supaya jalur kodenya sama), hanya tidak mengirim.
- `INVOKE_BEND`: sama dengan F3 (`required` gagal bila Bend tidak ada, unset → jalankan bila ada, `off` → skip dengan pesan). CI Linux core job memakai `INVOKE_BEND=required` untuk `cargo test -p harness` juga.
- Hal Windows di generator baru: `HoldLock` memakai `File::create` biasa (bukan berbagi-hapus), remote bare dengan path pendek di root temp, `index.skipHash` sama. Checklist verifikasi Windows ditulis di Handoff notes Bagian 2.

### 7. Tabel Bend ↔ Quint

| Aksi Quint | Model | Fungsi keputusan Bend |
|---|---|---|
| `shellRun` (`passes`) | `specs/quint/refresh_vs_user.qnt` (Model 1) | `guard` (R01), `index_id` (R02) |
| `shCheckLock`, `shCheckValues`, `shAcquire` | `specs/quint/explore/a-queue/queue_guard.qnt` | `guard` (R01), `index_id` (R02) |
| `coreOpFinished` (retry) | `queue_guard.qnt` | `guard` (R01): percobaan kedua tetap melewati guard; retry-nya sendiri kebijakan `R14` |
| `shellCheck`, `shellRecheck` | `specs/quint/explore/b-phases/rebase_flow.qnt` | `guard` (R01), `conflict_check` (R05) |
| `userControl` | `rebase_flow.qnt` | `conflict_check` (R05) |
| `userForcePush` | `specs/quint/fetch_vs_local.qnt` (Model 2), `rebase_flow.qnt` | `push_decide`, `push_argv` (R06) |
| `cancel` | `specs/quint/cancel.qnt` (Model 3) | `may_kill`, `cancel_effect` (R10) |
| `userCancel`, `shellCheckCancel` | `specs/quint/explore/b-phases/cancel_updated.qnt` | `may_kill`, `cancel_effect` (R10) |
| `gitDies`/`ended` (undo `UPruned`/`UKept`) | `cancel_updated.qnt` | `finish_undo` + `shell_report` (R04) |
| — (tidak ada aksi Quint) | conformance level urutan, langkah undo | `undo_plan`, `undo_replay`, `entry_ok` (R03) |

Model Quint tidak diubah di F4 (itu F5); tabel di `verification.md` diganti dengan tabel ini.

### Planted bug (Bagian 2)

Setiap bug ditanam di kode produk, dijalankan terhadap (a) pemeriksaan baru dan (b) undo model lama (sebelum dihapus), dicatat, lalu dikembalikan.

| # | Bug yang ditanam | Diharapkan tertangkap oleh | Undo model lama |
|---|---|---|---|
| 1 | `precondition::check` tidak memeriksa `index.lock` | `decision R01` (`InWindow{HoldLock}`) | diperkirakan **tidak** (core sudah menahan write saat lock terlihat; shell tidak pernah melihat lock) |
| 2 | `check_values` membandingkan `HEAD` saja (entri index berubah diterima) | `decision R01` (`InWindow{RestageSameSize}`) | diperkirakan tidak (tanpa gangguan di jendela) |
| 3 | `plan_discard` tidak dipakai / `restore_discard` tidak membandingkan byte (undo diterima walau file diubah sesudahnya) | `decision R03b` | **ya** (`Expect::RefuseFile`) |
| 3b | `undo::plan` tidak membandingkan `after_index` | `decision R03a` | ya bila tidak `ambiguous`; tidak bila didahului aksi luar |
| 4 | dispatch `Push` tidak memeriksa `allows_local_writes` (force push diterima saat rebase berhenti) | `decision R06` (`Push` saat berhenti) | tidak (harness lama tidak membangkitkan push) |
| 5 | `index_id` kembali ke size+mtime saat `skipHash` | `decision R02` (tes 3) | tidak |
| 6 | `WriteRequest::Pull` jadi `may_kill = true` | `decision R10` | tidak |
| 7 | `finish_undo` memangkas titik saat `Cancelled` walau `landed` (shell melaporkan `Cancelled`) | `decision R04` (`CancelSoon`) | sebagian (jumlah entri berbeda bila undo diminta) |
| 8 | `rebase::check` tidak membandingkan origin | `decision R05` | tidak |

"Harus juga tertangkap oleh undo model lama": undo model lama hanya menilai undo, jadi untuk bug 1, 2, 4–8 perbandingannya dicatat jujur sebagai "tidak tertangkap" (lihat Q3).

## Handoff notes

### Pertanyaan untuk user (Bagian 1)
- **Q1 (scope generator):** Desain menambah transisi `InWindow`, `UndoInWindow`, `OutsideIntentToAdd`, `OutsideRefresh`, `Push`/`OutsideFetch`/`OutsideRemoteMoves` (remote bare lokal), `CancelSoon`, `ControlAfterOutsideStep`, dan fixture `skipHash`. Tanpa itu keputusan "tolak" guard/undo/push/cancel hampir tidak pernah terjadi di urutan dan planted bug 1, 2, 4–8 tidak bisa tertangkap. Usulan: setujui semuanya; `ControlAfterOutsideStep` (origin rebase lain) paling mahal dan boleh dipindah ke F6 bila ditolak, dengan `R05` sementara hanya dilatih oleh skip luar (step berubah).
- **Q2 (biaya nightly):** satu proses Bend per urutan (≈ 0,8 dtk). Usulan: CI 256 urutan selalu dikirim; nightly 10.000 urutan juga dikirim (≈ 2,5 jam tambahan) — atau `INVOKE_DECISION_EVERY` untuk nightly saja. Usulan default: kirim semua.
- **Q3 (planted bug vs undo model lama):** undo model lama hanya menilai undo; untuk bug di luar undo hasilnya dicatat "tidak tertangkap oleh model lama", bukan dipaksakan. Usulan: setujui penafsiran ini.
- **Q4 (twin undo index):** twin memulihkan index dengan salinan byte, bukan `read-tree`, dan membandingkan flag entri. Ini pemeriksaan twin yang lebih ketat. Usulan: setujui.
- **Q5 (Law 15 owner):** owner `crates/harness/tests/decision_conformance.rs::law_15_partial_staging_changes_only_selected_lines` (nama dari registry F2): urutan yang hanya membangkitkan stage/unstage hunk/baris; setiap stage parsial yang berhasil direkam `(teks index sebelum, teks worktree, seleksi, teks index sesudah dari repo aplikasi)` dan dinilai reference diff F3 (`specs/bend/diff/REF.bend` `expected`, diimpor oleh `decisions/RUN.bend`). Usulan: setujui; `also` tetap `crates/diff/tests/conformance.rs::law_15_…`.
