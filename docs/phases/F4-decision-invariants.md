# F4 - Decision invariants
Status: done
Depends on: F2, F3, P15a, P16, P17, P18
Parallel-safe with: -

## Goal
Fungsi keputusan satu langkah terbukti di Bend dan dipakai sebagai acuan di conformance test level urutan (crate `harness`); undo model buatan tangan dihapus.

## Tasks
Bagian 1 (desain, hanya dokumen):
- [x] Desain di bawah ("Desain") + entri `docs/DECISIONS.md` berstatus usulan.
- [x] Review silang read-only oleh keluarga model lain; temuan terverifikasi masuk desain, yang ditolak dicatat dengan alasan.
- [x] **Berhenti** menunggu persetujuan user (disetujui 2026-12-03).

Bagian 2 (hanya setelah disetujui):
- [x] Orkestrator: tetapkan format antarmuka Bend (`specs/bend/decisions/WIRE.bend` kerangka + daftar kode `fail`), lalu dua subagen worktree:
  - [x] **bend-decisions**: `specs/bend/decisions/` (`WIRE`, `REF`, `LAWS`, `PROOF`, `RUN`), `--verdict` → `ALL PROOFS CHECK`, catatan cakupan.
  - [x] **recorder**: perekaman, abstraksi, generator baru, dan tes abstraksi di `crates/harness`.
- [x] Planted bug (lihat "Planted bug"), dibandingkan dengan undo model lama sebelum dihapus; hasil di Handoff notes.
- [x] Hapus undo model buatan tangan dan toleransi yang sudah punya pengganti (sebut tiap blok).
- [x] Registry `crates/harness/src/laws.rs` (owner + `also`, termasuk Law 15), `docs/spec/verification.md` (acuan per law, Bend ↔ Quint, level urutan), `check_docs`.
- [x] Pemeliharaan cakupan yang tersentuh (BRIEF "Kendali perubahan").
- [x] Review silang akhir seluruh diff oleh keluarga model lain.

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

Status: **disetujui** (Q1–Q6, 2026-12-03).

### 0. Ringkasan

Tujuh fungsi keputusan (`R01`–`R06`, `R10`) ditulis sebagai reference satu langkah di `specs/bend/decisions/`, dibuktikan memenuhi law-nya, lalu dipakai conformance test level urutan: selama satu urutan, recorder di `crates/harness` mencatat **input yang diamati sendiri** (bukan dari state aplikasi) dan **keputusan aplikasi** untuk setiap titik keputusan, lalu di akhir urutan mengirim semuanya sekaligus ke `RUN.bend`. Reference menghitung keputusan yang benar dan membandingkannya; satu `fail` membuat urutan gagal dan proptest memangkasnya. Twin git tetap satu-satunya penilai isi repo. Supaya keputusan guard dan undo benar-benar menerima input "tolak", generator mendapat aksi **gangguan di jendela** (proses luar bertindak antara rencana core dan pemeriksaan shell), aksi **push** ke remote bare lokal, dan **cancel** saat write berjalan.

### 1. Fungsi keputusan yang dibuktikan

Bentuk umum setiap reference: `decide_X(input) -> Decision`, dan law-nya: "untuk setiap input, `decide_X` memenuhi P". Law ditulis terhadap reference itu sendiri (seperti F1 area D), jadi `--verdict` menjamin reference memenuhi law; conformance menjamin Rust = reference pada input yang teramati.

Prinsip fidelitas (revisi setelah review silang): **setiap pemeriksaan di kode yang bisa menolak menjadi satu fungsi Bend tersendiri**, dan urutan pemanggilannya di kode (mis. `GitRunner::execute`) menjadi fungsi komposisi `first_refusal([...])` yang meniru urutan itu persis. Keputusan aplikasi dibandingkan dengan **fungsi mana yang pertama menolak** (atau "semua menerima"), bukan hanya terima/tolak. Dengan begitu `PreconditionChanged` dari `check_refs` tidak pernah salah dibaca sebagai penolakan guard index.

| ID | Reference Bend (`REF.bend`) | Meniru (Rust) | Law (`LAWS.bend`) | Law PRD |
|---|---|---|---|---|
| R02 | `index_id(file) -> IndexId` dan lemma `index_id_injective` | `crates/shell/src/precondition.rs::index_id`, `content_digest` (P15a) | `id_eq(index_id(a), index_id(b)) -> body_eq(a, b)` dengan `body` = byte sebelum trailer (entri + flag + stat + ekstensi); trailer bukan nol = SHA-1 `body` (bebas tabrakan), trailer nol (`skipHash`) = digest `body` yang sama, jadi kedua bentuk memberi id yang sama untuk `body` yang sama | 12, 8 (lemma) |
| R01a | `lock_free(lock) -> Pass \| Refuse(Lock)` | `precondition::check` (`index.lock` ada → tolak) | `Pass -> ¬lock` | 12 |
| R01b | `values(expect, found) -> Pass \| Refuse(Head \| Index)` dan `index_only(expect, found)` | `precondition::check_values` (`HEAD` dulu, lalu index), `check_index` (tanpa `HEAD`) | `Pass -> head sama ∧ id_eq(index)`; dan sebaliknya (tidak menolak palsu atas byte yang sama; refresh `D4` mengubah byte, jadi tolak-nya sah) | 12, Rule 4 |
| R01c | `acquire(lock, expect, found)` = `take(lock)` lalu `values` | `IndexLock::acquire`, `acquire_index` (`take`: `AlreadyExists` → `PreconditionChanged`) | `Pass -> lock milik kita ∧ values Pass` | 12 |
| R01d | `still_holds(ours, expect_index, found)` | `IndexLock::still_holds` (`ensure_ours` lalu `check_index`) | `Pass -> index.lock masih file kita ∧ id_eq(index)` (law ini justru mensyaratkan lock **ada**; terpisah dari `R01a`) | 12 |
| R01e | `refs_ok(expected_refs, found)`, `stash_ok(index, id, found)`, `file_ok(expect_file, found_version)` | `precondition::check_refs`, `check_stash`, `crates/shell/src/discard.rs` (`file_version` vs `expect_file` dan blob `-discard`, termasuk mode dan absen vs kosong) | `Pass -> nilai = harapan` per pemeriksaan | 9, 7, Rule 4 |
| R01 | `execute_prechecks(args, inputs) -> FirstRefusal(which) \| AllPass` | urutan `GitRunner::execute` (`check` → staging/discard → `check_refs` → `check_stash` → `rebase::check` → per-jenis), `StagingRunner`/`DiscardRunner` (`acquire`/`acquire_index` lalu `still_holds`), `run_one_on` (cek ulang `check` untuk sequencer), `run_commit` (`acquire`) | `AllPass -> ` konjungsi semua law di atas; `FirstRefusal(x)` → `x` memang gagal dan semua sebelum `x` lulus | 12, Rule 4 |
| R03a | `undo_plan(entry, snap) -> Replay(refs, head, effect, stash?, discard?) \| Refuse(reason)` | `crates/core/src/undo.rs::plan` dengan urutan persis: `top` (`NothingToUndo`/`NotUndoable`), `ref_mismatch` → `Changed(Ref)`, `StashStore` → `plan_stash_store` (**tanpa** cek `Phase::Clean`), `phase ≠ Clean` → `RepoBusy`, `Discard` → `plan_discard`, `after_head` → `Changed(Head)`, `head_restore`, `RestoreBytes` + head → `Changed(Head)`, per ref `current_value ≠ after` → `Changed(Ref)`, index → `Changed(Index)` | `undo_overwrites_nothing`: `Replay` (non-stash, non-discard) `-> ∀ r. now(r) = after(r) ∧ head_target = after_head ∧ (effect ≠ Untouched -> id_eq(index, after_index)) ∧ phase = Clean`; stash: `refs/stash` sama; discard: phase Clean, tanpa ref/index; `undo_restores_recorded`: `refs` rencana = ref tercatat dengan nilai `before` kecuali `HEAD` lewat `head` | 8, 9 |
| R03b | `undo_replay(replay, inputs_at_run) -> FirstRefusal(which) \| Run` | `crates/shell/src/undo.rs::replay_outcome`: `precondition::check(expect)` → stash (`restore_stash`: `stash` teratas = `expect_top`) → discard (`IndexLock::acquire`, `restore_discard`: byte+mode file = `-discard-after`) → `RestoreBytes` → `RewritesTree` + `tree_can_hold_the_index` (gagal sebagai `ErrorClass::Expected`, **bukan** `PreconditionChanged`) → `acquire` bila `Rewrites` tanpa `HEAD` → transaksi `update-ref` dengan nilai lama (CAS per ref) | `Run -> ` semua pemeriksaan lulus; `RefuseFlags` terpisah dari `Refuse(Precondition)` | 8 |
| R03c | `entry_ok(entry) -> Bool` | `crates/core/src/undo.rs::UndoEntry::well_formed`, dipanggil `undo_codec::decode` | `decode_only_well_formed` + `plan` atas entri `ok` tidak pernah melewatkan ref (`D5`) | 8 |
| R04a | `shell_report(killed, declined, success, landed) -> Succeeded \| Cancelled \| Failed` | `crates/shell/src/runner.rs::run_one_on` (`landed()` **hanya** di cabang `¬success ∧ (killed ∨ declined)`), `run_commit` (commit yang masuk = `Succeeded`), `landed` (per jenis; tidak terbaca → `true`) | `cancel_lost_race_is_success`: `(killed ∨ declined) ∧ landed -> Succeeded` | 13 |
| R04b | `finish_undo(pending, request, report) -> Settle \| Prune(op) \| Rewind \| Restore \| Keep` | `crates/core/src/step.rs::finish_undo` (semua cabang, termasuk `Replaying` undo yang berhasil memangkas entri yang di-undo) | `prune_only_unchanged`: untuk `pending ∈ {Recording, Taken}`, `Prune -> report ≠ Succeeded`; komposisi dengan `R04a`: `Prune ∧ (killed ∨ declined) -> ¬landed`. Kasus `¬killed ∧ ¬declined ∧ ¬success` (git sendiri gagal) **tidak** dijamin oleh kode: law-nya memuat asumsi lingkungan bernama `git_failure_is_atomic` (git yang gagal tanpa dibunuh tidak memublikasikan tulisannya), dan asumsi itu dicek di level urutan pada setiap `Failed` (lihat §2) | 8, 13 |
| R05a | `check_operation(expected, disk_op) -> Pass \| Refuse(NotInProgress \| PhaseChanged)` + gerbang `plan_continue` (`continue_gate`: `Unresolved`, `StagedChanges`), `plan_skip` (`can_skip`), `plan_abort` | `crates/core/src/conflict.rs` (`check_operation`, `plan_continue`, `plan_skip`, `plan_abort`, `continue_gate`) | `control_hits_seen_op`: `Pass -> disk_op = expected` (termasuk `origin` sebagai nilai, `None` dibandingkan apa adanya) | 9 |
| R05b | `rebase_check(args, markers, branch_tip) -> Pass \| Refuse(Step \| OriginUnreadable \| Origin \| Tip \| Patch \| Busy)` | `crates/shell/src/rebase.rs::check` (merge/cherry-pick/revert → `Ok` tanpa baca disk; `InteractiveRebase` → fase harus Clean + `check_plan`; `git am` → operasi sama; rebase → step/total, origin terbaca, origin = harapan, `check_refs` tip branch hanya bila `¬app_run`) | `Pass ∧ rebase -> step, total sama ∧ origin terbaca ∧ origin = harapan ∧ (¬app_run -> tip sama)` | 9 |
| R06a | `request_push(head, tracking, force) -> Refuse(NotRead \| NoBranch \| NoRemoteValue) \| Enqueue(lease?)` | `crates/core/src/step.rs::request_push` (saat event, atas snapshot) | `force_only_with_lease`: `force ∧ Enqueue -> lease = (remote_ref, tracking_snapshot)`; `¬force -> lease = None` | 10 |
| R06b | `dispatch_push(head, phase) -> Refuse(BranchChanged \| RepoBusy) \| Run` | cabang `WriteRequest::Push` di `dispatch` (`still_on`, lalu `allows_local_writes`) | `no_push_while_paused`: `Run -> phase ∈ {Clean, Bisecting}` (penolakan saat berhenti bisa `NoBranch` dari R06a karena rebase memisahkan `HEAD`, atau `BranchChanged`/`RepoBusy` dari R06b; law-nya "tidak pernah `Run`", bukan alasan tertentu) | 10 |
| R06c | `push_argv(local, to, lease, set_upstream) -> [String]` | `crates/shell/src/git.rs::invocation` (`GitArgs::Push`, sudah `pub`) | `no_blind_force`: tidak ada `--force`, `-f`, `--force-with-lease` tanpa `:<oid>`, atau refspec ber-`+`; lease di argv = lease di args | 10 |
| R10 | `may_kill(request)`, `args_may_kill(args)`, `cancel(running_phase?, queued?, request) -> SendCancel \| Ignore \| DropQueued` | `crates/core/src/ops.rs::WriteRequest::may_kill`, `GitArgs::may_kill`, `crates/core/src/step.rs::cancel` (`AwaitingAuth` pengecualian, `Cancelling` → tidak kirim ulang, antrean → dibuang) | `non_atomic_never_killed`: `kind ∈ NonAtomic -> ¬may_kill`; `cancel_respects_kill`: `SendCancel -> may_kill ∨ AwaitingAuth`; `request_and_args_agree` hanya untuk request yang punya `GitArgs` (bukan `Undo`, `Stage`, `Unstage`, `Discard`, `File`, `Files`) | 13 |

Catatan:
- `R03` adalah tiga langkah di kode (decode saat baca DB, `plan` di `dispatch` atas snapshot, `replay_outcome` di shell atas disk saat jalan), jadi tiga fungsi; `R04` dua (laporan shell, `finish_undo` core); `R05` dua (core saat event/dispatch, shell saat run); `R06` tiga (event, dispatch, argv). Law komposisi dibuktikan di atasnya.
- `SnapshotForUndo` (`crates/shell/src/undo.rs::try_snapshot`) juga punya pemeriksaan (lock, `HEAD` target, `check_refs`, index); ia dimodelkan sebagai `snapshot_prechecks` dengan bentuk `R01` dan law yang sama, karena gangguan bisa jatuh sebelum snapshot.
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
| **identitas index** | byte `.git/index` dibaca harness; `body` = semua byte sebelum trailer (lebar hash repo), di-intern apa adanya (bukan hash) → `Nat`; trailer nol/tidak dicatat terpisah. Dengan begitu file yang sama dengan `skipHash` mati atau hidup memberi identitas yang sama, seperti `index_id` | `IndexFile{body: Nat, skip: Bool}`; `Absent` bila tidak ada |
| entri index + flag | `git ls-files --stage --debug` (flag ITA/skip-worktree/assume-unchanged) | hanya untuk twin dan tes `R03b` `RewritesTree` |
| lock | harness sendiri yang membuat/menghapus `.git/index.lock`; diverifikasi `exists()` saat gangguan | `Bool` |
| fase | penanda `.git/` (`MERGE_HEAD`, `rebase-merge/`, `CHERRY_PICK_HEAD`, …) dibaca harness; `rebase-merge/{msgnum,end,head-name,orig-head}` untuk step/total/origin | `Phase` |
| versi file worktree (discard) | `fs::symlink_metadata` + `fs::read`: `Absent \| File{bytes, mode}` (absen ≠ kosong, mode eksekusi ikut) → intern | `Maybe<(Nat, Mode)>` |
| ref yang diharapkan, stash teratas | `for-each-ref` + `git rev-parse -q --verify refs/stash` / `stash list` | `Nat` |
| "landed" (R04) | ref/`HEAD` berubah **atau** entri index (+flag, `ls-files --stage --debug`) berubah; perubahan stat saja **bukan** landed | `Bool` |
| tracking ref | `refs/remotes/origin/<b>` dari `for-each-ref` | `Nat` |
| jenis request | dari transisi yang dibangkitkan (bukan dari aplikasi) | enum tertutup |

Identitas index **berbasis seluruh byte file**, bukan tree (`write-tree`) dan bukan daftar entri. Alasannya: `IndexId` Rust adalah checksum seluruh file (atau digest isi saat `skipHash`), jadi perubahan stat saja (`git status` refresh, `D4`) mengubahnya; abstraksi berbasis tree akan buta terhadap itu (inilah sumber toleransi "the model cannot see" sekarang) dan juga buta terhadap flag ITA (`D1`). Sebaliknya, abstraksi tidak memasukkan `mtime` berkas index karena `index_id` pasca-P15a tidak memakainya; kalau suatu saat Rust kembali memakai `mtime`, tes `R02` di bawah gagal.

**Keputusan aplikasi** (dari keluaran, tabel pemetaan tertutup, varian tak dikenal → panic, bukan default):

| Titik keputusan | Yang dibaca dari aplikasi |
|---|---|
| prechecks shell (`R01`, `R03b`, `R05b`, snapshot) | Keluaran shell hanya `Failure{class, details}`, jadi "pemeriksaan mana yang menolak" tidak bisa dibaca dari kelas saja. Usulan: recorder **tidak** menebak dari `details`; ia membandingkan **himpunan** kemungkinan. Reference mengembalikan `FirstRefusal(x)`/`AllPass`; recorder memetakan hasil aplikasi ke kelas: `Failed(PreconditionChanged)` + disk tak berubah → `Refused`; `Failed(Expected)` dari `RewritesTree` → `RefusedFlags`; lainnya → `Ran`. Lalu `RUN.bend` memeriksa `class(reference) = class(app)`, dengan `class(FirstRefusal(x)) = Refused` kecuali `x = Flags`. Karena recorder mengamati **semua** input (lock, `HEAD`, index, ref harapan, stash, file), reference tahu persis siapa yang pertama menolak, dan kode `fail` menyebutnya. `PreconditionChanged` dengan disk berubah → panic `abstraction:` (prechecks tidak boleh menolak setelah menulis; tabrakan git di tengah run = `R17`, kebijakan, tidak dinilai) |
| undo plan (`R03a`) | `Notice::Refused{reason}` saat `UndoRequested` → `Refuse(reason)`; `Command::ReplayUndo(replay)` terkirim → `Replay(...)` (refs, head, effect, stash, discard dibandingkan persis) |
| decode (`R03c`) | per entri undo yang tersimpan: hasil `undo_codec::decode(encode(entry))` dan dari baris rusak yang dibangkitkan (lihat tes) |
| finish_undo (`R04`) | dibaca **setelah** read berikut mendarat (`Settling` → entri baru): bertambah satu entri → `Settle`; `PruneUndo([op])` untuk op itu → `Prune`; laporan shell dari `OpFinished`. `landed` diamati harness (definisi di tabel atas). Pada setiap `Failed` tanpa kill, recorder juga mencatat kasus `git_failure_is_atomic` (`landed` harus false); bila suatu saat salah, itu temuan (kode memangkas undo operasi yang mendarat), bukan toleransi |
| conflict/rebase (`R05`) | `Notice::Refused{ConflictRefusal::…}` dari core → `R05a` (alasan dibandingkan persis), atau kelas shell seperti baris pertama → `R05b` |
| push (`R06`) | `Notice::Refused(reason)` saat event → `R06a`; saat dispatch → `R06b`; `Command::RunGit{args: GitArgs::Push{..}}` → `R06c` lewat `shell::git::invocation` (sudah `pub`) |
| cancel (`R10`) | apakah `Command::CancelOp(op)` dikeluarkan core setelah `OpCancelRequested`, atau op antrean dibuang (`Cancelled` tanpa run) |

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
- **Biaya:** satu proses Bend ≈ 0,8 dtk per urutan (diukur: `RUN.bend` graph dengan frame kosong). 256 urutan ≈ 3–4 menit tambahan di CI Linux. Tetap satu proses per urutan agar pemangkasan sederhana; setiap urutan selalu dikirim (tidak ada sampling). Nightly sudah dihapus (Q2).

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

Kait di `crates/harness/src/app.rs` (sekarang `exec` sinkron dan panic pada perintah tak dikenal):
- `InWindow`: gangguan dijalankan **setelah** `SnapshotForUndo` dijawab dan **sebelum** perintah tulis (`RunGit`/`ApplyPatch…`/`ReplayUndo`) diteruskan ke shell. Varian `BeforeSnapshot` menjalankannya sebelum `SnapshotForUndo`, supaya `snapshot_prechecks` juga dilatih (snapshot yang gagal membuat run dilewati, seperti `App::skip` sekarang).
- `CancelSoon`: loop `recv_timeout` di cabang `RunGit` mengirim `Event::OpCancelRequested(op)` ke core setelah event pertama dari runner (atau segera setelah `run` dipanggil); `exec` mendapat cabang `Command::CancelOp(op)` yang memanggil `GitRunner::cancel(op)`. Tanpa dua perubahan ini `CancelSoon` tidak bisa dibuat.
- Kait hanya ada di crate `harness`; kode produk tidak berubah.

Twin: aksi luar dijalankan di kedua repo; twin hanya menjalankan write jika aplikasi menerimanya (aturan sekarang tetap). Remote bare dibandingkan sebagai bagian `Observed` (ref remote) supaya isi push dinilai twin. Nondeterminisme `CancelSoon` (git bisa selesai sebelum cancel) tidak masalah untuk pemeriksaan karena `landed` diamati; untuk pemangkasan ia bisa membuat urutan pangkasan tidak gagal lagi, jadi kasus gagal pertama (sebelum pemangkasan) dicetak lengkap beserta skrip git-nya; `crates/harness/src/model.rs` memakai `failure_persistence: None`, jadi skrip itulah artefaknya, bukan file regression.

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
| `undo_in_twin` re-base `after.index_tree` entri teratas setelah undo (`world.rs:1512`) | diganti pengamatan: recorder mengambil identitas index setelah undo untuk entri teratas baru; dicek terhadap `UndoPending::Rewinding` aplikasi lewat tes abstraksi 5 |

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

| `interactive_rebase`: force push saat rebase berhenti boleh `NoBranch \| RepoBusy` (`world.rs:1138`–`:1144`) | dua alasan diterima | `R06a`/`R06b` atas input teramati menentukan alasan yang tepat (rebase memisahkan `HEAD` → `NoBranch`) | diganti (pemeriksaan law 10 tetap: tidak pernah `Run`) |
| `finish_replay`: `Failed(_) if !twin.ok` saat continue (`world.rs:1029`) | kelas gagal apa pun selama git juga gagal | — keputusan git, dinilai twin; kelasnya kebijakan pelaporan (`R17`) | **sisa** |
| `compare_rebase_result`: `Failed(_)` vs git gagal (`world.rs:1248`) | sama | — sama | **sisa** |
| `drive_write`: `Failed(Expected)` diterima selama git juga tidak mengubah apa pun | keputusan git | — dinilai twin | **sisa** (bukan toleransi undo) |

Dicari: `cannot see`, `ambiguous`, `Either`, `mark_ambiguous`, `Failed(_)`, pola `A \| B` di `matches!`. Sisa di atas tidak dihapus.

### 6. Windows

- Pemeriksaan keputusan (pengiriman ke Bend dan tes 3 yang dinilai Bend) **hanya di Linux**. Di Windows/macOS conformance test level urutan menjalankan pemeriksaan twin git dan tes abstraksi yang murni Rust (1, 2, 4, 5, 6) saja, dan teardown mencetak `SKIPPED: decision check (Bend runs on Linux only)` sekali per tes. Recorder tetap merekam di Windows (supaya jalur kodenya sama), hanya tidak mengirim.
- `INVOKE_BEND`: sama dengan F3 (`required` gagal bila Bend tidak ada, unset → jalankan bila ada, `off` → skip dengan pesan). CI Linux core job memakai `INVOKE_BEND=required` untuk `cargo test -p harness` juga.
- Hal Windows di generator baru: `HoldLock` memakai `File::create` biasa (bukan berbagi-hapus), remote bare dengan path pendek di root temp, `index.skipHash` sama. Checklist verifikasi Windows ditulis di Handoff notes Bagian 2.

### 7. Tabel Bend ↔ Quint

| Aksi Quint | Model | Fungsi keputusan Bend |
|---|---|---|
| `shellRun` (`passes`) | `specs/quint/refresh_vs_user.qnt` (Model 1) | `lock_free`, `values` (R01a/b), `index_id` (R02) |
| `shCheckLock`, `shCheckValues`, `shAcquire` | `specs/quint/explore/a-queue/queue_guard.qnt` | `lock_free` (R01a), `values` (R01b), `acquire` (R01c), `index_id` (R02) |
| `coreOpFinished` (retry) | `queue_guard.qnt` | `execute_prechecks` (R01): percobaan kedua tetap melewati prechecks; retry-nya sendiri kebijakan `R14` |
| `shellCheck`, `shellRecheck` | `specs/quint/explore/b-phases/rebase_flow.qnt` | `lock_free`/`values` (R01a/b), `rebase_check` (R05b) |
| `userControl` | `rebase_flow.qnt` | `check_operation` + gerbang (R05a) |
| `userForcePush` | `specs/quint/fetch_vs_local.qnt` (Model 2), `rebase_flow.qnt` | `request_push` (R06a), `dispatch_push` (R06b), `push_argv` (R06c) |
| `cancel` | `specs/quint/cancel.qnt` (Model 3) | `may_kill`, `cancel` (R10) |
| `userCancel`, `shellCheckCancel` | `specs/quint/explore/b-phases/cancel_updated.qnt` | `may_kill`, `cancel` (R10) |
| `gitDies`/`ended` (undo `UPruned`/`UKept`) | `cancel_updated.qnt` | `shell_report` (R04a) + `finish_undo` (R04b) |
| — (tidak ada aksi Quint) | conformance level urutan, langkah undo | `undo_plan`, `undo_replay`, `entry_ok` (R03) |

Model Quint tidak diubah di F4 (itu F5); tabel di `verification.md` diganti dengan tabel ini.

### Planted bug (Bagian 2)

Setiap bug ditanam di kode produk, dijalankan terhadap (a) pemeriksaan baru dan (b) undo model lama (sebelum dihapus), dicatat, lalu dikembalikan.

| # | Bug yang ditanam | Diharapkan tertangkap oleh | Undo model lama |
|---|---|---|---|
| 1 | `precondition::check` tidak memeriksa `index.lock` | `decision R01a` (`InWindow{HoldLock}`) | diperkirakan **tidak** (core sudah menahan write saat lock terlihat; shell tidak pernah melihat lock) |
| 2 | `check_values` membandingkan `HEAD` saja (entri index berubah diterima) | `decision R01b` (`InWindow{RestageSameSize}`) | diperkirakan tidak (tanpa gangguan di jendela) |
| 3 | `restore_discard` tidak membandingkan byte file dengan `-discard-after` (undo diterima walau file diubah sesudahnya) | `decision R03b` | **ya** (`Expect::RefuseFile`) |
| 3b | `undo::plan` tidak membandingkan `after_index` | `decision R03a` | ya bila tidak `ambiguous`; tidak bila didahului aksi luar |
| 4 | dispatch `Push` tidak memeriksa `allows_local_writes` (force push diterima saat operasi berhenti) | `decision R06b` (`Push` saat cherry-pick/revert berhenti; `HEAD` tetap di branch, jadi `R06a` lulus) | tidak (undo model); cek inline law 10 di `interactive_rebase` tidak (rebase memisahkan `HEAD` → `NoBranch` lebih dulu) |
| 5 | `index_id` kembali ke size+mtime saat `skipHash` | `decision R02` (tes 3) | tidak |
| 6 | `WriteRequest::Pull` jadi `may_kill = true` | `decision R10` | tidak |
| 7 | `run_one_on` melaporkan `Cancelled` tanpa memanggil `landed()` | `decision R04a`/`R04b` (`CancelSoon` pada commit) | sebagian (jumlah entri berbeda bila undo diminta) |
| 8 | `rebase::check` tidak membandingkan origin | `decision R05b` (`ControlAfterOutsideStep`) | tidak |

"Harus juga tertangkap oleh undo model lama": undo model lama hanya menilai undo, jadi untuk bug 1, 2, 4–8 perbandingannya dicatat jujur sebagai "tidak tertangkap" (lihat Q3).

## Handoff notes

### Review silang Bagian 1 (2026-12-03)
Gemini 4 Neon (`antigravity`, thought_level medium; model yang dilaporkan sama). Verdict: revisi sebelum disetujui (5 blocker). Semua temuan dicek ke kode dan **diterima**:
- [blocker] R06 menggabungkan `request_push` (event) dan `dispatch` (run), dan `no_push_while_paused → RepoBusy` salah karena rebase memisahkan `HEAD` (`NoBranch` lebih dulu) → dipecah `R06a`/`R06b`/`R06c`; law menjadi "tidak pernah `Run`".
- [blocker] guard tidak memuat `check_refs`, `check_stash`, cek file discard, padahal semua `PreconditionChanged` dipetakan ke guard → tiap pemeriksaan jadi fungsi Bend sendiri + `execute_prechecks` meniru urutan `GitRunner::execute`; recorder mengamati semua inputnya.
- [blocker] R03b tanpa `restore_stash`, CAS `update-ref`, dan `tree_can_hold_the_index` = `Expected` (bukan `PreconditionChanged`) → ditambahkan, kelas `RefusedFlags` terpisah.
- [blocker] R04 `Prune -> ¬landed` salah untuk kegagalan git tanpa kill dan untuk `Replaying` → dipecah `R04a`/`R04b`, law dibatasi ke `Recording/Taken`, asumsi lingkungan `git_failure_is_atomic` dinamai dan dicek di level urutan; `landed` didefinisikan tanpa perubahan stat; dibaca setelah read `Settling`.
- [blocker] R05 menggabungkan `check_operation` (core) dan `rebase::check` (shell) yang berperilaku beda, tanpa `continue_gate`/`can_skip` → `R05a`/`R05b`.
- [major] `still_holds` justru mensyaratkan lock ada → `R01d` terpisah. Identitas index skipHash vs non-skipHash tidak konsisten → identitas = byte `body` sebelum trailer. Versi file discard kehilangan mode dan absen-vs-kosong → ditambahkan. `CancelSoon`/`InWindow` butuh kait `CancelOp` dan posisi relatif `SnapshotForUndo` → §3 + `snapshot_prechecks`.
- [minor] `StashStore` tanpa cek `Clean`, `cancel` cabang `Cancelling`/antrean, `request_and_args_agree` parsial, toleransi `NoBranch | RepoBusy` dan `Failed(_)` yang terlewat, `invocation` sudah `pub`, `failure_persistence: None`, rujukan baris re-base → semua diperbaiki di desain.
- Tidak ada temuan yang ditolak. Gate: `cargo xtask check --core` lulus di `1143acc` (EXIT 0).

### Keputusan user (2026-12-03)
Q1, Q3, Q4, Q5, Q6: disetujui sesuai usulan (Q6: asumsi `git_failure_is_atomic` di `LAWS.bend` + dicek di level urutan). Q2: nightly dihapus (2026-12-03); run panjang dijalankan manual bila perlu. Semua urutan selalu dikirim ke Bend.

### Pertanyaan untuk user (Bagian 1)
- **Q1 (scope generator):** Desain menambah transisi `InWindow`, `UndoInWindow`, `OutsideIntentToAdd`, `OutsideRefresh`, `Push`/`OutsideFetch`/`OutsideRemoteMoves` (remote bare lokal), `CancelSoon`, `ControlAfterOutsideStep`, dan fixture `skipHash`. Tanpa itu keputusan "tolak" guard/undo/push/cancel hampir tidak pernah terjadi di urutan dan planted bug 1, 2, 4–8 tidak bisa tertangkap. Usulan: setujui semuanya; `ControlAfterOutsideStep` (origin rebase lain) paling mahal dan boleh dipindah ke F6 bila ditolak, dengan `R05` sementara hanya dilatih oleh skip luar (step berubah).
- **Q2 (biaya nightly) — diputuskan: nightly dihapus.** satu proses Bend per urutan (≈ 0,8 dtk). Usulan: CI 256 urutan selalu dikirim; nightly 10.000 urutan juga dikirim (≈ 2,5 jam tambahan) — atau `INVOKE_DECISION_EVERY` untuk nightly saja. Usulan default: kirim semua.
- **Q3 (planted bug vs undo model lama):** undo model lama hanya menilai undo; untuk bug di luar undo hasilnya dicatat "tidak tertangkap oleh model lama", bukan dipaksakan. Usulan: setujui penafsiran ini.
- **Q4 (twin undo index):** twin memulihkan index dengan salinan byte, bukan `read-tree`, dan membandingkan flag entri. Ini pemeriksaan twin yang lebih ketat. Usulan: setujui.
- **Q6 (asumsi `git_failure_is_atomic`, R04):** kode tidak memeriksa `landed` saat git gagal sendiri (tanpa cancel), jadi `R04` hanya bisa dibuktikan dengan asumsi bernama bahwa git yang gagal tidak memublikasikan tulisannya. Usulan: asumsi ditulis di `LAWS.bend` (bukan melemahkan law: bunyi `R04` tetap), dan level urutan mencatat setiap pelanggaran sebagai temuan. Alternatif: perlakukan sebagai temuan sekarang dan buka fase bug (mis. panggil `landed()` juga untuk `Failed`).
- **Q5 (Law 15 owner):** owner `crates/harness/tests/decision_conformance.rs::law_15_partial_staging_changes_only_selected_lines` (nama dari registry F2): urutan yang hanya membangkitkan stage/unstage hunk/baris; setiap stage parsial yang berhasil direkam `(teks index sebelum, teks worktree, seleksi, teks index sesudah dari repo aplikasi)` dan dinilai reference diff F3 (`specs/bend/diff/REF.bend` `expected`, diimpor oleh `decisions/RUN.bend`). Usulan: setujui; `also` tetap `crates/diff/tests/conformance.rs::law_15_…`.

### Pelaksanaan Bagian 2 (2026-12-04)

**Amandemen law & asumsi disetujui user (2026-12-04, tercatat di `docs/DECISIONS.md`):**
1. **`R04b` (`prune_only_unchanged`):** berlaku untuk `UndoPending::Taken` (`crates/core/src/step.rs:806` tidak punya `tree` OID saat `Recording`); level urutan tetap menggagalkan `Recording + Succeeded` (`R04b:recording`).
2. **`git_failure_is_atomic` (Q6) & `prune_never_drops_a_landed_write`:** dikecualikan untuk kegagalan git yang berhenti pada konflik teramati di disk (fase terjeda merge/revert/cherry-pick/rebase/am **atau** entri index unmerged pada konflik `stash apply/pop`, `DECISIONS.md` 2026-11-23 & `classify.rs:116-118`). Cabang cancel (`stopped = True`) tetap mutlak `Prune -> ¬landed`.

**Planted bug (semua 9 ditanam di kode Rust, diuji dengan `INVOKE_BEND=required`, lalu dikembalikan bersih):**

| # | Bug yang ditanam | Pemeriksaan baru (Bend) | Undo model lama (sebelum dihapus) |
|---|---|---|---|
| 1 | `crates/shell/src/precondition.rs::check` tidak mengecek `index.lock` | **Tertangkap**: `decision R01a:lock:accept at step 1: R01 execute_prechecks` (`r01_ref_only_write_refuses_lock_and_index_change_in_window`) | Tidak tertangkap (hanya menilai undo) |
| 2 | `crates/shell/src/precondition.rs::check_values` mengabaikan `found.index != expect.index` | **Tertangkap**: `decision R01b:index:accept at step 2: R01 execute_prechecks` (`r01_ref_only_write_refuses_lock_and_index_change_in_window`) | Tidak tertangkap |
| 3 | `crates/shell/src/discard.rs::restore_discard` mengabaikan edit file pasca-discard (cek `version_on_disk` & `install_file` `after`) | **Tertangkap**: `decision R03b:discard:accept at step 2: R03b undo_replay` (diverifikasi langsung setelah undo model lama dihapus) | **Tertangkap**: `law 8: the discarded file was changed afterwards, undo must not overwrite it, the app answered Succeeded` (`Expect::RefuseFile`) |
| 3b | `crates/core/src/undo.rs::plan` mengabaikan `disk.index != entry.after_index` (sesudah `OutsideRefresh`) | **Tertangkap**: `decision R03a:index:accept at step 7: R03a undo_plan` | **Tidak tertangkap** (setelah `OutsideRefresh`, `ambiguous = true` → `Expect::Either` meloloskan `Succeeded`) |
| 4 | `crates/core/src/step.rs` cabang `WriteRequest::Push` melewati cek `allows_local_writes()` | **Tertangkap**: `decision R06b at step 5: R06b dispatch_push` (`r06b_force_push_refused_while_cherry_pick_paused`) | Tidak tertangkap |
| 5 | `crates/shell/src/precondition.rs::index_id` fallback ke `(size, mtime)` saat `index.skipHash=true` | **Tertangkap**: `decision R02 failed at case 15: Fail("R02")` (`abstraction::rust_index_id_partitions_like_bytes`, dengan mtime dipin di `app_index_id`) | Tidak tertangkap |
| 6 | `crates/core/src/ops.rs::WriteRequest::may_kill` mengembalikan `true` untuk `WriteRequest::Pull` | **Tertangkap**: `decision R10:may-kill at step 0: R10 cancel` (`r10_pull_is_never_killed_on_cancel`) | Tidak tertangkap |
| 7 | `crates/shell/src/runner.rs::run_one_on` melaporkan `Cancelled` tanpa memanggil `self.landed()` | **Tertangkap**: `decision R04a at step 2: R04 finish_undo` (`r04_cancel_after_commit_lands_reports_succeeded_and_keeps_undo` via `post-commit` hook) | Tidak tertangkap |
| 8 | `crates/shell/src/rebase.rs::check` tidak membandingkan `origin` | **Tertangkap**: `decision R05b:origin:accept at step 4: R01 execute_prechecks` (`r05b_rebase_control_refuses_swapped_origin`) | Tidak tertangkap |

**Blok undo model lama & toleransi yang dihapus dari `crates/harness/src/world.rs` (commit `6f0ddbf`):**
1. `Entry::ambiguous` beserta komentar `"the model cannot see"` dan inisialisasi `ambiguous: false` di `push_entry`.
2. `Kind::Discard.after` (hanya dipakai `expectation()`).
3. `enum Expect` (`Refuse`, `RefuseFile`, `Accept`, `Either`).
4. `World::mark_ambiguous` dan seluruh 9 titik panggilnya (`outside`, `outside_disturb`, `mirror_window`, `drive_write` cabang stash-ITA, `drive_write` cabang `Failed` + komentar finding 1, `recover_from_conflicts`, `finish_replay` abort + komentar `"the model cannot see"`, `control_after_outside_abort`, `interactive_rebase` cabang gagal, `drive_undo` cabang `Failed(Expected)`).
5. `World::expectation`.
6. Tabel keputusan `match (&expect, &outcome)` di `World::drive_undo` (diganti mirroring twin untuk `Succeeded` + verifikasi penolakan checkout git pada `Failed(Expected)`; keputusan terima/tolak/alasan dinilai Bend `R03a`/`R03b`).
7. Re-base `top.after.index_tree` di `undo_in_twin` (diganti observasi recorder + tes abstraksi 5).
8. Toleransi `Outcome::Refused(Refusal::NoBranch | Refusal::RepoBusy)` di `interactive_rebase` (diperketat menjadi `Outcome::Refused(Refusal::NoBranch)` karena rebase memisahkan `HEAD`, sedangkan `RepoBusy` diuji di `finish_replay`).

**Toleransi sisa yang TIDAK dihapus (tidak punya pengganti di Bend):**
- `check_state_against_disk`: `refs/invoke-git/` boleh tertinggal satu read (`R08` / Law 11).
- `finish_replay`: `Outcome::Failed(_) if !twin.ok` (keputusan git + kebijakan pelaporan `R17`).
- `compare_rebase_result`: `Outcome::Failed(_) && !run.ok` (`R17`).
- `drive_write`: `Failed(Expected)` diterima selama git juga tidak mengubah apa pun (keputusan git, dinilai twin).

**Temuan kode produk dari F4 (dicatat, TIDAK diperbaiki di F4 sesuai `specs/BRIEF.md`):**
- **Temuan B (PRIORITAS TINGGI — bug nyata Law 8):** `crates/app/src/session.rs:299-313` (`Command::ApplyPatchToIndex`) lupa memeriksa `self.skip.remove(&op)` setelah `SnapshotForUndo` gagal (berbeda dari `RunGit` dan `ApplyPatchToWorktree`). Akibatnya, ketika snapshot undo gagal namun index cocok/lock bebas sesaat kemudian, `staging.apply` tetap mengubah `.git/index` tanpa titik undo sementara core sudah melaporkan operasi gagal (plus leak `OpId` di `self.skip`). **Tindak lanjut wajib:** jadwalkan fase perbaikan kecil khusus bug ini, lalu hapus *workaround* `patch_after_failed_snapshot` di `crates/harness/src/app.rs` & `crates/harness/src/world.rs`.
- **Temuan A (rendah–sedang — kebijakan `R17`):** `git stash` dengan entri intent-to-add menolak dengan `"not uptodate. Cannot merge"`, yang belum ada di `MARKERS` `crates/shell/src/classify.rs` sehingga diklasifikasikan `ErrorClass::Bug` alih-alih `Expected` (data aman; workaround sementara berpenanda `finding:` ada di `world.rs`).
- **Temuan C (rendah — ref leak):** saat `index.lock` dipegang, `UndoRunner::prune` (`crates/shell/src/undo.rs:568-570`) langsung `return` tanpa retry sehingga ref `refs/invoke-git/undo/*` tertinggal.

**Pemeliharaan cakupan & proptest `patch.rs`:**
- Seluruh file `specs/bend/decisions/{REF,WIRE,LAWS,PROOF,RUN}.bend` berstatus **`in sync`** pada commit `6f0ddbf` (tidak ada perubahan kode produk `crates/core`/`crates/shell` sejak `166692d`; sisi encoder `crates/harness/src/record.rs` & `decision_conformance.rs` terkonfirmasi cocok dan lulus `--verdict` + `INVOKE_BEND=required`).
- Tiga proptest unit di `crates/diff/src/patch.rs` (`line_selection_gives_exactly_the_selected_change`, `discarding_a_hunk_keeps_the_other_hunks`, `header_counts_match_the_body`) ditinjau dan sengaja **dipertahankan** karena cepat (<10 ms) dan memberi cakupan langsung di Windows tempat Bend tidak berjalan.

**Checklist verifikasi Windows (belum dijalankan di VPS headless Linux):**
- [ ] Jalankan `cargo test -p harness --test abstraction --test decision_conformance --test laws_registry` di Windows: pastikan semua tes abstraksi murni Rust (1, 2, 4, 5, 6) dan `laws_registry` lulus, serta teardown mencetak `SKIPPED: decision check (Bend runs on Linux only)` sekali per tes tanpa gagal.
- [ ] Jalankan `cargo test -p harness --test model_based` (32 urutan default Windows): pastikan generator baru (`HoldLock`, remote bare lokal dengan path pendek, `index.skipHash=true`, byte+mtime undo restore di twin) berjalan bersih tanpa masalah file locking atau CRLF.
- [ ] Jalankan `cargo xtask check` penuh di Windows.

**Tindak lanjut di luar F4:**
- **Nightly CI (exit 101):** `nightly.yml` dihapus atas keputusan user (2026-12-03, `DECISIONS.md`), namun 4 dari 5 run terakhir (28-11 s.d. 03-12) sempat gagal dengan exit 101 dan belum diselidiki — perlu run panjang manual (`INVOKE_HARNESS_CASES=1000`) setelah Temuan B diperbaiki agar penyebab kegagalan sebelumnya tidak hilang.

### Review silang akhir Bagian 2 (2026-12-04)
Claude Opus 5.5 (`claudeAgent`, `claude-opus-5-5`, effort `medium`; model yang dilaporkan sama). Verdict: **REVISI** (0 blocker, 1 major, 3 minor). Seluruh 4 masukan diverifikasi ke kode dan **diterima**:
1. **[major]** `conflicted` di `crates/harness/src/app.rs` sebelumnya hanya mengecek state sesudah operasi (`Paused` atau `ls-files --unmerged`), sehingga kegagalan parsial di tengah operasi yang sudah terjeda bisa lolos `R04b:atomic` → diperbaiki agar membandingkan terhadap state pra-operasi (`now.phase != run.shell.phase` atau `now_unmerged != run.unmerged`), ditambah canary `r04b_atomic_canary_refuses_non_conflict_landed_failure`.
2. **[minor]** `Known gaps` di `docs/spec/verification.md` belum mencantumkan Temuan A, B, dan C → ditambahkan.
3. **[minor]** `Run::planned` / `let _ = &run.planned;` di `crates/harness/src/app.rs` dead code → dihapus.
4. **[minor]** Tindak lanjut investigasi 4/5 kegagalan nightly (exit 101) → dicatat di Handoff notes di atas.

Selain itu, run penuh 256 urutan `cargo xtask check --core` menemukan dua bug encoder di `crates/harness/src/record.rs` pada counterexample 3 langkah (`CreateBranch(topic, switch=true) → SwitchBranch(main) → Undo`, `decision R03a:replay`): (a) `Interner::ref_name` belum mengikuti konvensi `WIRE.bend` (`2 + 2b` untuk `refs/heads/<b>`, cocok dengan `REF.bend::branch_ref`), dan (b) `uentry` memakai `Enc::refs` yang mengurutkan `point.refs`/`after_refs` alih-alih mempertahankan urutan asli (`Enc::refs_ordered`), serta satu kelalaian re-anchor di `watch_undo_stack` saat `git rebase --abort` (`step.rs::settle_rebase`). Ketiganya diperbaiki (`04ad048`, `90dbccd`) dan ditutup dengan tes regresi.

**Gerbang DoD final (2026-12-04, commit `5b42048`):**
- `timeout 600 bend specs/bend/decisions/PROOF.bend --verdict` → **ALL PROOFS CHECK** (tanpa `@unsafe`, `def f?`, atau `foreign`).
- `INVOKE_BEND=required cargo xtask check --core` → **EXIT 0** (fmt, clippy `-D warnings`, seluruh tes core termasuk 256 urutan `model_based`, 12 `decision_conformance`, 6 `abstraction`, 8 `laws_registry`, dan conformance F3 `diff`/`graph`).
