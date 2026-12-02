# F3 - Function-level conformance
Status: review
Depends on: F1, P19
Parallel-safe with: P13, P14, P15a, P15b, P16, P17, P18, P20

## Goal
Law 1, 2, 3, sisi diff law 7, dan law 14 terbukti di Bend; fungsi Rust diuji terhadap reference Bend untuk input yang sama. Proptest langsung law 1, 2, 3, dan 14 dihapus setelah conformance test penggantinya terbukti bisa gagal.

## Tasks
Bagian 1 (desain, hanya dokumen):
- [x] Desain di bawah ("Desain") + entri `docs/DECISIONS.md` berstatus usulan.
- [x] Review silang read-only oleh keluarga model lain; temuan terverifikasi masuk desain, yang ditolak dicatat dengan alasan.
- [x] **Berhenti** menunggu persetujuan user. Disetujui 2026-12-02.

Bagian 2 (hanya setelah disetujui):
- [x] D1 (subagen worktree "diff"): `specs/bend/diff/` (`WIRE`, `REF`, `LAWS`, `PROOF`, `RUN`) dan `crates/diff/tests/conformance.rs`, termasuk Stage/Unstage (`R30`) sebagai `also` Law 15.
- [x] G1 (subagen worktree "graph"): `specs/bend/graph/` (file sama) dan `crates/graph/tests/conformance.rs`.
- [x] Planted bug per area (lihat "Planted bug"), hasilnya dicatat di Handoff notes.
- [x] Orkestrator: `crates/harness/src/laws.rs`, `docs/spec/verification.md` (tabel law, reference per law, Bend targets, Fixtures and CI), CI Bend, `specs/bend/README.md`.
- [x] Hapus proptest langsung yang tercantum di "Proptest" (setelah langkah di atas lulus), sebut nama tiap tes di commit.
- [x] Review silang akhir oleh keluarga model lain.

## Definition of Done
- `timeout 600 bend specs/bend/diff/PROOF.bend --verdict` dan `timeout 600 bend specs/bend/graph/PROOF.bend --verdict` mencetak `ALL PROOFS CHECK`; tiap file Bend punya `covers:` dan `sync:`.
- `INVOKE_BEND=required cargo xtask check --core` lulus di VPS dengan Bend terpasang. **Pengecualian (disetujui user):** sama seperti F1/F2, boleh gagal hanya pada tiga tes pre-existing P13/P14 (`linked_worktree_with_relative_git_file_pointer_is_discovered_independently`, `app_folder_match_ignores_case_when_asked`, `the_apps_own_mingit_on_path_is_not_a_system_git`).
- `cargo test -p harness --test laws_registry` lulus.
- Setiap planted bug terlihat gagal di conformance test yang tepat, dicatat di Handoff notes, lalu dikembalikan.
- Di CI Linux conformance gagal jika Bend tidak ada (`INVOKE_BEND=required`); di Windows/macOS skip dengan pesan jelas.

## Out of scope
Kode produk, kecuali prompt fase memintanya (`specs/BRIEF.md`, "Aturan kesetiaan"). Pekerjaan fase berikutnya di tabel fase `docs/PLAN.md`. Owner Law 15 (F4). Kebijakan kolom/warna lane.

## Desain

Status: **disetujui user** (2026-12-02), termasuk ketiga usulan di Handoff notes.

### Dua pendekatan reference

- **A, replika:** Bend meniru algoritma Rust persis (Myers + histogram + heuristik indent + slide, atau penempatan lane persis), dan conformance membandingkan keluaran Rust dan Bend byte demi byte.
- **B, pemeriksa:** Bend punya fungsi pemeriksa (`check_*`) yang menilai keluaran Rust terhadap law. Isi pemeriksa dibuktikan: (1) *sound*: jika `check` menerima, pernyataan law berlaku untuk input itu (pemeriksa tidak bisa menerima semuanya); (2) *witness*: reference Bend sederhana (diff prefix/suffix satu hunk dari `specs/bend/explore/e-data/diff.bend`, penempatan lane dari `graph.bend`) selalu diterima pemeriksa untuk semua input, jadi law terbukti bisa dipenuhi dan pemeriksa tidak terlalu ketat.
- **Hibrida:** pakai B untuk bagian yang keluarannya tidak unik, A (perbandingan persis) untuk bagian yang keluarannya unik.

Keluaran diff tidak unik: banyak edit script valid untuk pasangan teks yang sama, dan Rust memilih satu lewat heuristik (FINDINGS E, "Myers/histogram diabstraksikan"). Replika A mengunci heuristik itu: setiap perubahan heuristik (indent, slide, fallback budget) menjadi kegagalan conformance padahal law tetap berlaku, dan replika Myers lengkap di Bend mahal dibuktikan. Karena itu A ditolak sebagai pemilik law 1, 3, dan 14.

### Pilihan per law

| Law | Pendekatan | Yang dibuktikan di Bend | Yang dicek conformance |
| --- | --- | --- | --- |
| Law 1 | B + paritas `apply` | `apply` (memeriksa `Context` dan `Removed` byte-per-byte, `R29`); sound: `apply(d, a) == Some(b)` ⇒ sisi lama `d` cocok dengan `a` di posisi hunk dan sisi baru = `b`; witness: `apply(ref_diff(a, b), a) == Some(b)` | (1) `apply_bend(rust_diff(a, b), a) == b`; (2) `rust_diff.apply(a) == Ok(b)`; (3) paritas `R29`: untuk basis `a'` yang dimutasi (isi baris konteks/hapus atau EOL diubah), hasil `rust_diff.apply(a')` (Ok/Err) sama dengan `apply_bend(rust_diff, a')`. Hanya diff eksak; diff non-eksak tidak dinilai law 1, penolakan `build_patch` atasnya tetap unit test P19 |
| Law 2 | A (keluaran unik: kosong) | `ref_diff(a, a)` kosong dengan `note = None` untuk semua `a`, termasuk `2 * len(a) > max_work` (`R27`) | Diff Rust untuk `(a, a)`: tanpa hunk, statistik nol, `note == None`, untuk semua opsi (whitespace, blank lines, algoritma) dan `max_work` kecil (E1). `InputTooLarge` (`R28`, > 4 GiB) tidak bisa dibuat murah di batch, jadi tetap di unit test `crates/diff/src/lib.rs::p19_input_too_large_is_not_silently_empty` dan dicatat begitu di `verification.md` |
| Law 3 | B | Pernyataan semantik terpisah (`LAWS.bend`): untuk tiap hunk dan tiap baris, `old_no`/`new_no` menunjuk baris `a`/`b` yang isinya dan EOL-nya sama, dan baris di antara hunk sama di kedua sisi dengan selisih offset tetap. `check_hunks` dibuktikan *sound* terhadap pernyataan itu, plus witness. `check_hunks` mewajibkan: `start ≥ 1` bila `len > 0`, `start ≤ total` bila `len = 0` (konvensi git: baris sebelumnya), `old_no`/`new_no ≥ 1` dan berurutan, hunk berurutan dan tidak tumpang tindih, jarak antar hunk dan ekor sama di kedua sisi, tiap hunk punya baris non-konteks, `stats` = hitungan baris. Tanpa `Nat.sub` yang jenuh (`0 - 1 = 0`): cek `≥ 1` dulu, lalu kurangi | `check_hunks(a, b, rust_diff(a, b))` dan juga untuk `hunks_with_context(context + 2)`, untuk diff eksak, termasuk `max_work` kecil (jalur `TooExpensive`) |
| Law 7 (sisi diff) | Hibrida | `expected(direction, d, sel)`: teks sumber dengan hanya perubahan terpilih diterapkan (unik walau patch tidak unik); `expressible(d, sel)`: ada/tidaknya hasil valid tanpa mengubah baris tak terpilih (baris `Eol::None` hanya boleh baris terakhir); `apply_patch` + `recount`; sound: `apply_patch(p, src) == expected` ∧ header cocok hitungan ⇒ hanya baris terpilih berubah | Untuk `Direction::Discard` atas diff Rust: `Err(UnexpressibleSelection)` ⇔ `!expressible` (dibandingkan persis); `Ok(None)` ⇔ seleksi tidak mengubah apa pun; `Ok(Some(p))` ⇒ header file sesuai `old_exists`/`new_exists`/`mode` (diparse ketat), `old_len`/`new_len` = recount Bend, `old_start` dan `new_start` (offset `delta` antar hunk, konvensi panjang 0, `≥ 1` bila `len > 0`) benar, `apply_patch_bend(p, src) == expected`, hasilnya teks valid (`Eol::None` hanya di baris terakhir), penanda `\ No newline` tepat di tempat yang dibutuhkan |
| Law 14 | B | Pernyataan semantik terpisah (`LAWS.bend`): tiap commit punya tepat satu baris, urutannya sama dengan input, dan tiap parent efektif terhubung oleh satu lane yang turun dari baris commit ke baris parent (atau tetap terbuka sampai akhir bila parent di luar halaman), tanpa dot lain di lane itu. `check_layout` dibuktikan *sound* terhadapnya. `check_layout` adalah satu lintasan atas-ke-bawah O(N·W) yang menyimpan lane aktif `(kolom, target, warna)`: di tiap baris, `edges_in` harus **persis** semua lane aktif yang menunggu commit ini (tanpa duplikat kolom), `passing` harus **persis** sisa lane aktif (tidak ada di `row.column`), `merge`/`truncated` sesuai, `edges_out` = parent efektif dan membuka/menyambung lane; di akhir, sisa lane hanya menunggu parent di luar halaman. Jumlah baris Rust (`layout.rows()` seluruhnya) = jumlah commit. Witness: reference penempatan lane multi-langkah (bukan hanya `R32` satu langkah) selalu diterima di bawah kontrak caller | `check_layout(dag, rust_layout(dag, page = 7))` dengan semua `layout.rows()` diserialisasi, prakondisi (topologis, id unik, tanpa self-parent, parent tanpa duplikat; E6–E8) dicek Bend dan dilaporkan terpisah |

Untuk law 14, A (kolom dan warna persis) ditolak: kolom dan warna adalah kebijakan tampilan yang boleh berubah, sedangkan law hanya menuntut penempatan sekali dan edge turun ke parent. Paging, replay checkpoint, dan warna dot tetap di proptest yang dipertahankan.

Stage/Unstage (Law 15, `R30`): aturan pelebaran Stage sudah ada sejak P19 (`crates/diff/src/patch.rs`, `widen`), dan `verification.md` (Reference per law, Bend targets) menaruh conformance `R30` di F3. Memasukkannya ke F3 hanya menambah `expected` dan `expressible` untuk Stage/Unstage di reference yang sama. Usulan: **ikut F3** sebagai `also` Law 15 (owner tetap F4); jika user memilih memotong scope, `verification.md` baris 81 dan 87–89 diubah ke F4. Pertanyaan di Handoff notes.

### Batas Rust ↔ Bend

Bend tidak punya pustaka dengan C ABI, jadi Rust memanggil `bend specs/bend/<area>/RUN.bend` sebagai proses terpisah. `RUN.bend` adalah `main` IO yang membaca `/dev/stdin` dengan `File.read_bytes` (sudah dicoba: CRLF dan byte `0xff` utuh, ~1,5 s per proses) dan mencetak satu vonis per kasus. `RUN.bend` hanya mengimpor `WIRE.bend` dan `REF.bend`, yaitu definisi yang sama dengan yang dibuktikan `PROOF.bend` (bukan salinan).

**Encoding (masuk).** Biner, semua bilangan LEB128 tanpa tanda (Bend: `List<U32>` byte → `Nat`). Bingkai: magic `IGCF`, versi `1`, mode (`law1`, `law2`, `law3`, `law7`, `law14`, `echo`), jumlah kasus, lalu tiap kasus.
- Teks tidak dikirim sebagai string. Rust memotong teks menjadi baris dengan pemotong sendiri di test (bukan `crates/diff/src/lines.rs`, supaya bug di sana tidak tersembunyi): potong di `\n`; `\r\n` → `Eol::CrLf`; baris terakhir tanpa `\n` → `Eol::None`; `\r` tunggal adalah isi. Isi baris di-intern per kasus ke `Nat` (sama ⇔ byte sama). Bend menerima `Line{text: Nat, eol: Eol}` seperti model F1. Unicode, NUL, dan `\r` tunggal tidak pernah sampai ke Bend sebagai karakter, jadi tidak ada string lambat.
- Biner non-UTF-8: API `diff_text` menerima `&str`; file biner disaring shell sebelum diff, jadi di luar F3. `POOL` generator bersama ditambah `\0`, `\r` tunggal di tengah, dan `\r` di akhir baris (sekarang belum ada).
- `TextDiff` dikirim terstruktur dan lengkap: `note`, `stats`, hunk (`old_start`, `old_len`, `new_start`, `new_len`), baris (jenis, `old_no`, `new_no`, id isi, eol). Field opsional dikodekan dengan tag ada/tidak.
- Patch law 7 dikirim sebagai token mentah dari `String` Rust, diparse ketat dari awal: baris header file (`diff --git`, `new file mode`/`deleted file mode`, `---`/`+++`) sebagai token; header `@@` dengan angka *seperti tertulis*; tiap baris body (`' '`, `-`, `+`, id isi, eol); penanda `\ No newline at end of file` sebagai token. Aturan baris yang diikuti penanda: hanya satu `\n` terakhir yang dibuang, `\r` sebelumnya tetap isi (baris `"foo\r"` ber-`Eol::None` dikeluarkan `build_patch` sebagai `+foo\r\n\ No newline…`); penanda yatim atau ganda membuat tokenizer gagal. Tokenizer tidak menghitung ulang apa pun; baris yang tidak dikenal = kegagalan, bukan dilewati.
- Graph: id commit di-intern ke `Nat`; tiap kasus = commit (id, parent, `truncated`) + **semua** `layout.rows()` lewat API publik (`row`, `edges_in`, `edges_out`, `passing`), bukan hanya `0..commits.len()`, supaya baris berlebih terlihat.

**Encoding (keluar).** Satu baris teks per kasus: `<i> ok`, `<i> fail <kode>`, atau `<i> pre <kode>` (prakondisi). Rust menolak keluaran yang tidak persis: jumlah vonis ≠ jumlah kasus, indeks loncat, exit code ≠ 0, atau stderr berisi error → tes gagal.

**Proses.** Runner Rust selalu menjalankan `bend` dengan `BEND_NO_TELEMETRY=1` dan batas waktu (default 300 s, `INVOKE_BEND_TIMEOUT`); lewat batas, proses dibunuh dan tes gagal (`specs/BRIEF.md`).

**Batching.** Satu proses Bend menilai satu batch (default 256 kasus per law, `INVOKE_BEND_CASES` untuk mengubah). Kasus dibuat dengan `proptest::test_runner::TestRunner` dari generator yang ada (`text()`, `edited_pair()`, `any_pair()`, `options()`, `algorithm()`, `bits()`, `dag()`), dipindah ke modul bersama `tests/common/`. Jika ada kasus gagal, Rust menyusutkannya lewat `ValueTree` dengan satu panggilan Bend per kandidat (maksimal 32), lalu mencetak kasus terkecil, seed, dan vonis. Seed tetap dari `PROPTEST_RNG_SEED` jika diset.

**Pengaman translator (yang tidak terbukti).**
1. Rust: de-intern lalu gabungkan baris harus sama byte dengan teks asal, per kasus, sebelum dikirim.
2. Rust: render ulang token patch harus sama byte dengan `String` patch asal (tokenizer tidak lossy, mis. penanda EOF hilang).
3. Bend: `decode(encode(x)) == x` untuk codec LEB128 dan bingkai, dibuktikan di `WIRE.bend`.
4. Mode `echo`: Bend mendekode batch lalu menulis ulang byte-nya; Rust membandingkan dengan yang dikirim. Satu tes `echo` per area.
5. Vektor golden: beberapa kasus tetap (CRLF, tanpa newline akhir, file kosong, hunk panjang 0, merge, parent di luar halaman) dengan vonis yang diketahui.
6. Canary: tiap batch menyertakan satu kasus rusak yang diketahui (diff yang sengaja salah satu baris, layout dengan edge ke kolom lain); Bend wajib menjawab `fail` untuknya, jika tidak tes gagal.
7. Cakupan: tes gagal jika batch kurang dari ambang (mis. ≥10% kasus dengan CRLF, ≥10% tanpa newline akhir, ≥20% multi-hunk, ≥10% merge dan ≥5% truncated untuk law 14). Untuk law 7, generator memberi bobot `Pick::Lines` pada diff yang berakhir `Eol::None` supaya `UnexpressibleSelection` muncul di setiap seed, dan vektor golden memuat minimal satu kasus `UnexpressibleSelection` yang selalu ada. Angka pasti diatur di Bagian 2 sesuai distribusi generator.

### Bend tersedia atau tidak

`INVOKE_BEND`:
- `required`: `bend` harus ada dan lulus; hilang = tes gagal dengan pesan cara memasang (`specs/bend/README.md`).
- tidak diset: jalan jika `bend` ada di `PATH` atau `~/.bend/bin`; jika tidak, tes mencetak `SKIPPED: bend not found (set INVOKE_BEND=required to fail)` lalu lulus.
- `off`: selalu skip dengan pesan yang sama.
- Nilai lain (mis. `1`, `require`): tes gagal dengan pesan nilai yang sah, supaya salah ketik tidak menjadi skip.

Owner law 1, 2, 3, 14 adalah `#[test]` biasa (tidak `#[ignore]`) dengan pesan gagal `law N: …`, dan `markers` di `crates/harness/src/laws.rs` diisi untuk law 1, 2, 3, 14 (sekarang `&[]`, jadi `laws_registry` belum memeriksa penandanya). Owner yang skip di Windows/macOS tetap berjalan di job Linux.

### CI

- Job **Core** adalah matrix `[ubuntu-latest, macos-latest]`; semua langkah Bend dan `INVOKE_BEND=required` dibatasi `if: runner.os == 'Linux'`. Di Linux: pasang Bend 2.0.40 yang dipin (aset rilis dengan versi dan sha256 tetap, bukan `install.sh` terbaru; URL pasti ditentukan di Bagian 2), cache `~/.bend`, `BEND_NO_TELEMETRY=1`, `INVOKE_BEND=required`, lalu `cargo xtask check --core` seperti sekarang.
- Job baru **Bend proofs** Linux: Bend 2.0.40 + Lean 4.34.0 lewat `elan` (cache `~/.elan` dan `~/.bend/bendtt`; build pertama ~4,5 menit), jalankan `timeout 600 bend specs/bend/<area>/PROOF.bend --verdict` untuk `diff` dan `graph`, gagal jika keluarannya bukan `ALL PROOFS CHECK`. Job ini juga menolak `@unsafe`, `def …?`, dan `foreign` di file Bend selain `RUN.bend` (grep, `specs/BRIEF.md`).
- Windows dan macOS: tanpa Bend, `INVOKE_BEND` tidak diset, conformance skip dengan pesan.
- Tabel "Fixtures and CI" di `verification.md` diperbarui: baris `Bend proofs + function-level conformance` dari `planned (F3)` menjadi aktif.

### Proptest

Dihapus (setelah conformance pengganti lulus dan terlihat gagal pada planted bug):
- `crates/diff/tests/laws.rs`: `law_1_apply_diff_gives_new_text`, `law_2_diff_of_same_text_is_empty`, `law_3_hunk_numbers_map_to_real_lines`. Yang mereka cek dan tidak lewat Bend (`TextDiff::apply` Rust, `note`, `hunks_with_context`, `stats`) pindah ke conformance law 1–3 di atas.
- `crates/graph/tests/layout_props.rs`: `edges_point_down_to_the_parent`.

Dipertahankan:
- `crates/diff/tests/laws.rs`: `myers_edit_count_is_minimal`, `histogram_is_a_valid_edit_script`, `out_of_budget_is_still_correct`, `word_spans_leave_the_same_text_outside`.
- `crates/diff/tests/patch.rs`: `staging_every_hunk_gives_the_new_text`, `unstaging_every_hunk_gives_the_old_text`, `discarding_every_hunk_gives_the_index_text`, `a_hunk_pick_equals_all_its_lines`, semua unit test dan regresi `p19_*`. Juga `line_selection_gives_exactly_the_selected_change`, `discarding_a_hunk_keeps_the_other_hunks`, `header_counts_match_the_body`: mereka juga mencakup Stage/Unstage (Law 15, F4) dan keputusan F0 hanya menyebut law 1, 2, 3, 14. Usulan: tinjau ulang di F4.
- `crates/graph/tests/layout_props.rs`: `paging_does_not_change_the_layout`, `replayed_lanes_match_the_live_lanes`, `waited_parents_stay_waited_for`, `dot_colour_follows_its_lane`, semua unit test.

### Registry dan dokumen

- `crates/harness/src/laws.rs`: owner law 1, 2, 3 → `crates/diff/tests/conformance.rs::law_{1,2,3}_…`; law 14 → `crates/graph/tests/conformance.rs::law_14_…`; law 7 owner tetap `crates/shell/tests/discard.rs::law_7_discard_changes_only_selected_lines`, `also` sisi diff diganti `crates/diff/tests/conformance.rs::law_7_discard_patch_matches_the_bend_reference` (dua proptest `patch.rs` tetap ada tetapi bukan lagi `also`).
- `docs/spec/verification.md`: tabel law, "Reference per law", Bend targets, dan "Fixtures and CI"; first cell tabel selain tabel law tetap `Law N` agar `check_docs` lulus.

### Planted bug

Satu per kasus, di worktree, dikembalikan setelah terlihat gagal:
1. `patch.rs`: penanda `\ No newline at end of file` tidak ditulis → `law_7_…` gagal.
2. `patch.rs`: header hunk off-by-one (`old_len + 1`) → `law_7_…` gagal (recount Bend).
3. `hunks.rs`: `old_start` off-by-one, termasuk `0` untuk hunk di awal file (kasus yang lolos bila `Nat.sub` jenuh) → `law_3_…` gagal.
7. `apply.rs`: cek `Context` (R29) dihapus → paritas `apply` di `law_1_…` gagal.
8. `layout.rs`: lane commit root/truncated tidak dibebaskan (lane "zombie" di `passing`) → `law_14_…` gagal.
4. `layout.rs`: commit ditempatkan dua kali (atau lane tidak dibebaskan) → `law_14_…` gagal.
5. Translator: CRLF dipotong sebagai LF di pemotong test → pengaman 1 atau `echo` gagal.
6. `lib.rs`: jalur `TooExpensive` untuk `(a, a)` mengembalikan whole-file replace (E1 dihidupkan lagi) → `law_2_…` gagal.

### Risiko conformance lulus tanpa benar-benar menguji

| Risiko | Penangkal |
| --- | --- |
| Bend tidak jalan, tes skip diam-diam | `INVOKE_BEND=required` di CI Linux dan DoD; pesan `SKIPPED` eksplisit |
| Bend crash atau mencetak sebagian | Jumlah dan urutan vonis wajib persis, exit code dicek |
| Pemeriksa terlalu longgar | Lemma *sound* terhadap pernyataan semantik terpisah di `LAWS.bend` (bukan tautologi `check = check`), canary tiap batch, planted bug |
| Bend `Nat.sub` jenuh menyamarkan off-by-one | Cek `≥ 1` sebelum mengurangi; planted bug 3 |
| Pemeriksa terlalu ketat atau law tak terpenuhi | Lemma *witness* |
| Translator lossy | Pengaman 1–5; diff dikirim lengkap (`old_no`, `new_no`, `stats`, `note`); tokenizer patch ketat |
| Generator melenceng (kasus remeh, prakondisi dilanggar) | Ambang cakupan; prakondisi dilaporkan `pre` dan membuat tes gagal, tidak di-skip |
| Runner memakai definisi berbeda dari yang dibuktikan | `RUN.bend` hanya mengimpor `REF.bend`/`WIRE.bend`; job `--verdict` di CI |
| Versi Bend berubah | Versi dan checksum dipin |
| Bend menggantung | Timeout + kill di runner |
| `INVOKE_BEND` salah ketik | Nilai tak dikenal = gagal |

## Handoff notes

### 2026-12-02 — Bagian 1

- Gate dependensi: P19 DoD diulang (`cargo test -p diff -p shell --no-fail-fast`); hanya tiga kegagalan pre-existing P13/P14.
- Pertanyaan untuk user:
  1. DoD F3 memakai pengecualian tiga tes P13/P14 yang sama seperti F1/F2? Usulan: ya.
  2. Proptest law 7/header (`line_selection_gives_exactly_the_selected_change`, `discarding_a_hunk_keeps_the_other_hunks`, `header_counts_match_the_body`) tetap di F3 dan ditinjau ulang di F4? Usulan: ya.
  3. Conformance `R30` (Stage/Unstage, Law 15) ikut F3 sebagai `also` Law 15 (owner tetap F4), sesuai `verification.md`? Usulan: ya. Alternatif: potong scope ke Discard saja dan pindahkan baris `verification.md` 81 dan 87–89 ke F4.
- Review silang (Gemini 4 Neon, read-only): 7 temuan, semua diverifikasi di kode dan diterima: (1) paritas `TextDiff::apply` Rust / R29; (2) diff dikirim lengkap (`old_no`/`new_no`/`stats`/`note`), `Nat.sub` jenuh, cek `hunks_with_context`; (3) tokenizer patch: `\r` sebelum penanda EOF, cek `new_start`, header file ketat; (4) `check_layout` satu lintasan dengan `edges_in`/`passing` persis, semua baris, pernyataan semantik terpisah untuk lemma *sound*; (5) `INVOKE_BEND` nilai tak dikenal, telemetry + timeout di runner, gating matrix CI, grep `@unsafe`, `markers` registry; (6) `note == None` law 2, `InputTooLarge` tetap unit test; (7) `POOL` tanpa `\0`/`\r`, flake `UnexpressibleSelection`, alasan `R30` keliru. Tidak ada yang ditolak. Planted bug ditambah (7, 8).

### 2026-12-02 — Persetujuan

User menyetujui desain dan ketiga usulan: (1) pengecualian DoD tiga tes P13/P14; (2) tiga proptest law 7/header di `patch.rs` tetap sampai F4; (3) conformance `R30` (Stage/Unstage) ikut F3 sebagai `also` Law 15, owner tetap F4. Bagian 2 dimulai.

### 2026-12-03 — Bagian 2 (selesai → `review`)

- **Posisi saat resume (setelah Claude Opus 5.5 kena limit 5 jam):** CI Bend sudah ter-commit (`a60a186`); worktree D1 (`6e43ee3`) selesai sampai soundness proofs (kurang witness Law 1 & Law 3 dan planted bugs); worktree G1 (`de9f0c8` + 2 file uncommitted) selesai sampai semua proof + serialisasi `bend.rs` + `try_case` (kurang cleanup `DUMP_FRAME`, batas memori `echo`, dan planted bugs). Dilanjutkan di Antigravity (`gemini-4-neon`).
- **Diselesaikan:**
  - Witness proofs `law1_ref_diff_witness` & `law3_ref_diff_witness` ditambahkan dan dibuktikan di `specs/bend/diff/{LAWS,PROOF}.bend` (`b6382f9`), lalu D1 & G1 di-merge ke `main` (`e91ee86`, `42e06c7`).
  - G1 dibersihkan (`fb30553`: hapus `DUMP_FRAME`, batasi `echo_round_trips_every_batch` ke `min(40)` kasus seperti `diff` agar muat di RAM VPS 3,7 GB; Law 14 tetap 256 kasus + 2 canary).
  - Registry, coverage records (`sync: 42e06c7`), dan dokumen diperbarui (`5573b5f`): `crates/harness/src/laws.rs`, `docs/spec/verification.md`, `specs/bend/README.md`, serta perbaikan komentar baris 2 `specs/bend/diff/PROOF.bend` agar tidak memicu grep CI.
  - 4 proptest langsung dihapus di commit terpisah (`00db17f`): `law_1_apply_diff_gives_new_text`, `law_2_diff_of_same_text_is_empty`, `law_3_hunk_numbers_map_to_real_lines`, `edges_point_down_to_the_parent`.
  - Setelah limit Claude Opus 5.5 reset, dua commit bonus dari subagen D1 & G1 di-cherry-pick ke `main`: `5425c05` (3 bukti R30 widening: `r30_stage_widen_keeps_text`, `r30_unstage_widen_only_adds`, `r30_unstage_never_refuses`) dan `7abc322` (pembacaan balik frame Rust + canary warna kedua di `crates/graph/tests/conformance.rs`).
- **Hasil Planted Bug (semua gagal di tes target lalu dikembalikan):**
  1. `patch.rs` hapus `\ No newline at end of file` → `law_7_discard_patch_matches_the_bend_reference` gagal (`Fail("patch-c26")`).
  2. `patch.rs` header `old_len + 1` → `law_7_discard_patch_matches_the_bend_reference` gagal (`Fail("patch-c21")` pada `old_len == 0`, dan `Fail("patch-c23")` recount Bend pada `old_len > 0`).
  3. `hunks.rs` `old_start` off-by-one (`0` saat `old_len > 0`) → `law_3_hunk_numbers_map_to_real_lines_per_bend` gagal (`Fail("c1")`).
  4. `layout.rs` commit ditempatkan dua kali → `law_14_every_commit_placed_once_edges_point_down_per_bend` gagal (`Fail("4")`).
  5. Translator `conformance.rs` potong CRLF sebagai LF → `the_splitter_and_tokenizer_keep_every_byte` gagal (`split lines do not join back to "a\r\n"`).
  6. `lib.rs` hidupkan lagi E1 (`TooExpensive` pada `(a, a)`) → `law_2_diff_of_same_text_is_empty_per_bend` gagal (`Fail("not-the-empty-diff")`).
  7. `apply.rs` hapus cek `Context` (R29) → `law_1_apply_diff_gives_new_text_per_bend` gagal (`Fail("apply-parity")`).
  8. `layout.rs` lane zombie pada commit root/truncated → `law_14_every_commit_placed_once_edges_point_down_per_bend` gagal (`Fail("6")`).
  9. Serializer `graph/tests/conformance.rs` geser kolom `passing + 1` → `law_14_every_commit_placed_once_edges_point_down_per_bend` gagal (`Fail("6")`).
  10. Encoder `graph/tests/conformance.rs` (`put_edges`) menulis semua warna edge sebagai `0` → lolos sebelum `7abc322`, lalu ditangkap oleh pembacaan balik frame (`checked_frame`) + canary warna kedua (`colour_canary`); jalur `wire_case` juga dijaga oleh ambang >= 2 warna berbeda di `check_coverage` dan asersi langsung pada `merge_dag()` di `golden_vectors_get_known_verdicts`.
- **Hasil DoD:**
  - `timeout 600 bend specs/bend/diff/PROOF.bend --verdict` → `ALL PROOFS CHECK` (12 law: 8 awal + 3 R30 widening `5425c05` + `r30_widen_keeps_length`).
  - `timeout 600 bend specs/bend/graph/PROOF.bend --verdict` → `ALL PROOFS CHECK` (3 law).
  - Grep CI (`@unsafe|def ...?|foreign` pada non-`RUN.bend`, non-`explore`) bersih; semua 10 file Bend punya `covers:` & `sync: 42e06c7` (tidak ada perubahan di `crates/{diff,graph}/src` setelah `0be1038`).
  - `INVOKE_BEND=required cargo xtask check --core` lulus `fmt`, `clippy -D warnings`, `askpass`, `core`, `diff` (8/8 conformance + sisa tes), `graph` (3/3 conformance + sisa tes), `highlight`, `harness` (`laws_registry` 8/8 + 256 `model_based_sequences`), dan seluruh tes `tokens`/`xtask`/`shell` kecuali 3 kegagalan pre-existing Linux `P13`/`P14` (sesuai pengecualian user).
  - `INVOKE_BEND=off` mencetak `SKIPPED: bend not found (set INVOKE_BEND=required to fail)`; `INVOKE_BEND=bogus` gagal dengan pesan nilai yang sah.
- **Review lintas keluarga:**
  - Kode D1/G1/CI yang ditulis Claude Opus 5.5 (`a60a186`, `9e520d0..6e43ee3`, `60d7526..de9f0c8`) diaudit Gemini 4 Neon (diperbaiki: komentar `@unsafe` di `PROOF.bend:2`, istilah `harness` di `bend.rs:21`, batas memori `echo` G1, witness & planted bugs).
  - Setelah limit Claude reset, seluruh perubahan F3 (termasuk commit Gemini `b6382f9..812c38a`, CI `a60a186`, dan cherry-pick `5425c05`/`7abc322`) direview lintas keluarga (read-only) oleh Claude Opus 5.5 → **verdict: `minor`** (tanpa blocker, tidak ada law/tes yang melemah). Semua 4 temuan `minor` dan 3 `nit` langsung diperbaiki dan diverifikasi ulang: (1) tambah law + bukti `r30_widen_keeps_length` di `specs/bend/diff/{LAWS,PROOF}.bend`; (2) tambah ambang >= 2 warna berbeda (`rows`/`ins`/`outs`/`passing`) di `check_coverage` serta asersi kesetaraan warna `wire_case` vs `Layout` pada `merge_dag()`; (3) perbarui `docs/spec/verification.md` & Handoff notes; (4) wajibkan exit code 0 pada `bend --verdict`, pin `elan-init.sh` v4.5.0 + sha256 + `--proto '=https' --tlsv1.2`, dan ekstrak `.github/scripts/install-bend.sh`; (5) perbaiki `shrink` di `graph/tests/conformance.rs` agar kegagalan Bend tidak menyusut menjadi panic Rust + tambah `shrink_panic`; (6) tambah ambang `"too-expensive"` (2%) pada Law 3.
- **Celah jujur yang dicatat:** (a) recount header patch (`to_hunks`/`apply_patch`) diperiksa saat runtime Bend (menangkap planted bug #2 `patch-c23`) dan belum menjadi law terpisah (`h1` di `law7_patch_result_sound` tidak dipakai); (b) pembaca kasus bertipe di `WIRE.bend` diuji lewat `echo` (bukti mencakup LEB128 + framing), dan lem verdict di `RUN.bend` tidak dibuktikan.
- **Catatan disk/worktree:** `target/` di dua worktree F3 (`t3-43513358-3ef56305fd0db42b`, `t3-89359f36-3108fd733745da66`) telah dibersihkan; dua worktree tersebut siap dihapus setelah F3 `done`.
