# F3 - Function-level conformance
Status: in-progress
Depends on: F1, P19
Parallel-safe with: P13, P14, P15a, P15b, P16, P17, P18, P20

## Goal
Law 1, 2, 3, sisi diff law 7, dan law 14 terbukti di Bend; fungsi Rust diuji terhadap reference Bend untuk input yang sama. Proptest langsung law 1, 2, 3, dan 14 dihapus setelah conformance test penggantinya terbukti bisa gagal.

## Tasks
Bagian 1 (desain, hanya dokumen):
- [x] Desain di bawah ("Desain") + entri `docs/DECISIONS.md` berstatus usulan.
- [ ] Review silang read-only oleh keluarga model lain; temuan terverifikasi masuk desain, yang ditolak dicatat dengan alasan.
- [ ] **Berhenti** menunggu persetujuan user.

Bagian 2 (hanya setelah disetujui):
- [ ] D1 (subagen worktree "diff"): `specs/bend/diff/` (`WIRE`, `REF`, `LAWS`, `PROOF`, `RUN`) dan `crates/diff/tests/conformance.rs`.
- [ ] G1 (subagen worktree "graph"): `specs/bend/graph/` (file sama) dan `crates/graph/tests/conformance.rs`.
- [ ] Planted bug per area (lihat "Planted bug"), hasilnya dicatat di Handoff notes.
- [ ] Orkestrator: `crates/harness/src/laws.rs`, `docs/spec/verification.md` (tabel law, reference per law, Bend targets, Fixtures and CI), CI Bend, `specs/bend/README.md`.
- [ ] Hapus proptest langsung yang tercantum di "Proptest" (setelah langkah di atas lulus), sebut nama tiap tes di commit.
- [ ] Review silang akhir oleh keluarga model lain.

## Definition of Done
- `timeout 600 bend specs/bend/diff/PROOF.bend --verdict` dan `timeout 600 bend specs/bend/graph/PROOF.bend --verdict` mencetak `ALL PROOFS CHECK`; tiap file Bend punya `covers:` dan `sync:`.
- `INVOKE_BEND=required cargo xtask check --core` lulus di VPS dengan Bend terpasang. **Usulan pengecualian (butuh persetujuan user):** sama seperti F1/F2, boleh gagal hanya pada tiga tes pre-existing P13/P14 (`linked_worktree_with_relative_git_file_pointer_is_discovered_independently`, `app_folder_match_ignores_case_when_asked`, `the_apps_own_mingit_on_path_is_not_a_system_git`).
- `cargo test -p harness --test laws_registry` lulus.
- Setiap planted bug terlihat gagal di conformance test yang tepat, dicatat di Handoff notes, lalu dikembalikan.
- Di CI Linux conformance gagal jika Bend tidak ada (`INVOKE_BEND=required`); di Windows/macOS skip dengan pesan jelas.

## Out of scope
Kode produk, kecuali prompt fase memintanya (`specs/BRIEF.md`, "Aturan kesetiaan"). Pekerjaan fase berikutnya di tabel fase `docs/PLAN.md`. Owner Law 15 (F4). Kebijakan kolom/warna lane.

## Desain

Status: **usulan**, menunggu persetujuan user.

### Dua pendekatan reference

- **A, replika:** Bend meniru algoritma Rust persis (Myers + histogram + heuristik indent + slide, atau penempatan lane persis), dan conformance membandingkan keluaran Rust dan Bend byte demi byte.
- **B, pemeriksa:** Bend punya fungsi pemeriksa (`check_*`) yang menilai keluaran Rust terhadap law. Isi pemeriksa dibuktikan: (1) *sound*: jika `check` menerima, pernyataan law berlaku untuk input itu (pemeriksa tidak bisa menerima semuanya); (2) *witness*: reference Bend sederhana (diff prefix/suffix satu hunk dari `specs/bend/explore/e-data/diff.bend`, penempatan lane dari `graph.bend`) selalu diterima pemeriksa untuk semua input, jadi law terbukti bisa dipenuhi dan pemeriksa tidak terlalu ketat.
- **Hibrida:** pakai B untuk bagian yang keluarannya tidak unik, A (perbandingan persis) untuk bagian yang keluarannya unik.

Keluaran diff tidak unik: banyak edit script valid untuk pasangan teks yang sama, dan Rust memilih satu lewat heuristik (FINDINGS E, "Myers/histogram diabstraksikan"). Replika A mengunci heuristik itu: setiap perubahan heuristik (indent, slide, fallback budget) menjadi kegagalan conformance padahal law tetap berlaku, dan replika Myers lengkap di Bend mahal dibuktikan. Karena itu A ditolak sebagai pemilik law 1, 3, dan 14.

### Pilihan per law

| Law | Pendekatan | Yang dibuktikan di Bend | Yang dicek conformance |
| --- | --- | --- | --- |
| Law 1 | B | `apply` (memeriksa `Context` dan `Removed` byte-per-byte, `R29`); sound: `apply(d, a) == Some(b)` ⇒ sisi lama `d` cocok dengan `a` di posisi hunk dan sisi baru = `b`; witness: `apply(ref_diff(a, b), a) == Some(b)` | `apply_bend(rust_diff(a, b), a) == b` untuk diff eksak. Diff non-eksak tidak dinilai law 1 (tidak terdefinisi); penolakan `build_patch` atasnya tetap unit test P19 |
| Law 2 | A (keluaran unik: kosong) | `ref_diff(a, a)` kosong untuk semua `a`, termasuk `2 * len(a) > max_work` (`R27`) | Diff Rust untuk `(a, a)` tidak punya hunk dan statistik nol, untuk semua opsi (whitespace, blank lines, algoritma) dan `max_work` kecil (E1) |
| Law 3 | B | `check_hunks`: hunk berurutan dan tidak tumpang tindih; `old_len`/`new_len` = hitungan baris; baris sisi lama = `a[old_start..]`, sisi baru = `b[new_start..]`, dengan konvensi git untuk hunk panjang 0 (start = baris sebelumnya); sound + witness | `check_hunks(a, b, rust_diff(a, b))` untuk diff eksak, termasuk `max_work` kecil (jalur `TooExpensive`) |
| Law 7 (sisi diff) | Hibrida | `expected(direction, d, sel)`: teks sumber dengan hanya perubahan terpilih diterapkan (unik walau patch tidak unik); `expressible(d, sel)`: ada/tidaknya hasil valid tanpa mengubah baris tak terpilih (baris `Eol::None` hanya boleh baris terakhir); `apply_patch` + `recount`; sound: `apply_patch(p, src) == expected` ∧ header cocok hitungan ⇒ hanya baris terpilih berubah | Untuk `Direction::Discard` atas diff Rust: `Err(UnexpressibleSelection)` ⇔ `!expressible` (dibandingkan persis); `Ok(None)` ⇔ seleksi tidak mengubah apa pun; `Ok(Some(p))` ⇒ header = recount Bend, `apply_patch_bend(p, src) == expected`, penanda `\ No newline` tepat di tempat yang dibutuhkan |
| Law 14 | B | `check_layout`: satu baris per commit dengan urutan sama; `merge`/`truncated` sesuai; jumlah edge keluar = parent efektif; tiap edge keluar turun di kolomnya tanpa dot di lane itu, lewat `passing` dengan warna sama, dan tiba tepat di baris parent dengan warna sama, atau tidak pernah tiba bila parent di luar halaman; tiap edge masuk berasal dari edge keluar di atasnya (baru, belum dicek proptest); sound + witness: penempatan lane reference (`R32`, induksi satu langkah) selalu diterima di bawah kontrak caller | `check_layout(dag, rust_layout(dag, page = 7))`, dengan prakondisi (topologis, id unik, tanpa self-parent, parent tanpa duplikat; E6–E8) dicek Bend dan dilaporkan terpisah |

Untuk law 14, A (kolom dan warna persis) ditolak: kolom dan warna adalah kebijakan tampilan yang boleh berubah, sedangkan law hanya menuntut penempatan sekali dan edge turun ke parent. Paging, replay checkpoint, dan warna dot tetap di proptest yang dipertahankan.

Konvensi untuk Stage/Unstage (Law 15, `R30`) bukan bagian F3. Pertanyaan untuk user ada di Handoff notes.

### Batas Rust ↔ Bend

Bend tidak punya pustaka dengan C ABI, jadi Rust memanggil `bend specs/bend/<area>/RUN.bend` sebagai proses terpisah. `RUN.bend` adalah `main` IO yang membaca `/dev/stdin` dengan `File.read_bytes` (sudah dicoba: CRLF dan byte `0xff` utuh, ~1,5 s per proses) dan mencetak satu vonis per kasus. `RUN.bend` hanya mengimpor `WIRE.bend` dan `REF.bend`, yaitu definisi yang sama dengan yang dibuktikan `PROOF.bend` (bukan salinan).

**Encoding (masuk).** Biner, semua bilangan LEB128 tanpa tanda (Bend: `List<U32>` byte → `Nat`). Bingkai: magic `IGCF`, versi `1`, mode (`law1`, `law2`, `law3`, `law7`, `law14`, `echo`), jumlah kasus, lalu tiap kasus.
- Teks tidak dikirim sebagai string. Rust memotong teks menjadi baris dengan pemotong sendiri di test (bukan `crates/diff/src/lines.rs`, supaya bug di sana tidak tersembunyi): potong di `\n`; `\r\n` → `Eol::CrLf`; baris terakhir tanpa `\n` → `Eol::None`; `\r` tunggal adalah isi. Isi baris di-intern per kasus ke `Nat` (sama ⇔ byte sama). Bend menerima `Line{text: Nat, eol: Eol}` seperti model F1. Unicode, NUL, dan `\r` tunggal tidak pernah sampai ke Bend sebagai karakter, jadi tidak ada string lambat.
- Biner non-UTF-8: API `diff_text` menerima `&str`; file biner disaring shell sebelum diff, jadi di luar F3. Generator memuat multibyte UTF-8, NUL, dan `\r` tunggal.
- `TextDiff` dikirim terstruktur (hunk: `old_start`, `old_len`, `new_start`, `new_len`, baris: jenis, id isi, eol). Patch law 7 dikirim sebagai token mentah dari `String` Rust: angka header *seperti tertulis*, tiap baris body (`' '`, `-`, `+`, id isi, eol), dan token penanda `\ No newline` terpisah. Tokenizer tidak menghitung ulang apa pun.
- Graph: id commit di-intern ke `Nat`; tiap kasus = commit (id, parent, `truncated`) + baris layout Rust lewat API publik (`row`, `edges_in`, `edges_out`, `passing`).

**Encoding (keluar).** Satu baris teks per kasus: `<i> ok`, `<i> fail <kode>`, atau `<i> pre <kode>` (prakondisi). Rust menolak keluaran yang tidak persis: jumlah vonis ≠ jumlah kasus, indeks loncat, exit code ≠ 0, atau stderr berisi error → tes gagal.

**Batching.** Satu proses Bend menilai satu batch (default 256 kasus per law, `INVOKE_BEND_CASES` untuk mengubah). Kasus dibuat dengan `proptest::test_runner::TestRunner` dari generator yang ada (`text()`, `edited_pair()`, `any_pair()`, `options()`, `algorithm()`, `bits()`, `dag()`), dipindah ke modul bersama `tests/common/`. Jika ada kasus gagal, Rust menyusutkannya lewat `ValueTree` dengan satu panggilan Bend per kandidat (maksimal 32), lalu mencetak kasus terkecil, seed, dan vonis. Seed tetap dari `PROPTEST_RNG_SEED` jika diset.

**Pengaman translator (yang tidak terbukti).**
1. Rust: de-intern lalu gabungkan baris harus sama byte dengan teks asal, per kasus, sebelum dikirim.
2. Rust: render ulang token patch harus sama byte dengan `String` patch asal (tokenizer tidak lossy, mis. penanda EOF hilang).
3. Bend: `decode(encode(x)) == x` untuk codec LEB128 dan bingkai, dibuktikan di `WIRE.bend`.
4. Mode `echo`: Bend mendekode batch lalu menulis ulang byte-nya; Rust membandingkan dengan yang dikirim. Satu tes `echo` per area.
5. Vektor golden: beberapa kasus tetap (CRLF, tanpa newline akhir, file kosong, hunk panjang 0, merge, parent di luar halaman) dengan vonis yang diketahui.
6. Canary: tiap batch menyertakan satu kasus rusak yang diketahui (diff yang sengaja salah satu baris, layout dengan edge ke kolom lain); Bend wajib menjawab `fail` untuknya, jika tidak tes gagal.
7. Cakupan: tes gagal jika batch kurang dari ambang (mis. ≥10% kasus dengan CRLF, ≥10% tanpa newline akhir, ≥20% multi-hunk, ≥1 `UnexpressibleSelection` untuk law 7, ≥10% merge dan ≥5% truncated untuk law 14). Angka pasti diatur di Bagian 2 sesuai distribusi generator.

### Bend tersedia atau tidak

`INVOKE_BEND`:
- `required`: `bend` harus ada dan lulus; hilang = tes gagal dengan pesan cara memasang (`specs/bend/README.md`).
- tidak diset: jalan jika `bend` ada di `PATH` atau `~/.bend/bin`; jika tidak, tes mencetak `SKIPPED: bend not found (set INVOKE_BEND=required to fail)` lalu lulus.
- `off`: selalu skip dengan pesan yang sama.

Owner law 1, 2, 3, 14 adalah `#[test]` biasa (tidak `#[ignore]`), jadi `laws_registry` tetap bisa memeriksanya dan pesan gagalnya memuat `law N:`. Owner yang skip di Windows/macOS tetap berjalan di job Linux.

### CI

- Job **Core** Linux (`ubuntu`): pasang Bend 2.0.40 yang dipin (aset rilis dengan versi dan sha256 tetap, bukan `install.sh` terbaru; URL pasti ditentukan di Bagian 2), cache `~/.bend`, `BEND_NO_TELEMETRY=1`, `INVOKE_BEND=required`, lalu `cargo xtask check --core` seperti sekarang.
- Job baru **Bend proofs** Linux: Bend 2.0.40 + Lean 4.34.0 lewat `elan` (cache `~/.elan` dan `~/.bend/bendtt`; build pertama ~4,5 menit), jalankan `timeout 600 bend specs/bend/<area>/PROOF.bend --verdict` untuk `diff` dan `graph`, gagal jika keluarannya bukan `ALL PROOFS CHECK`.
- Windows dan macOS: tanpa Bend, `INVOKE_BEND` tidak diset, conformance skip dengan pesan.
- Tabel "Fixtures and CI" di `verification.md` diperbarui: baris `Bend proofs + function-level conformance` dari `planned (F3)` menjadi aktif.

### Proptest

Dihapus (setelah conformance pengganti lulus dan terlihat gagal pada planted bug):
- `crates/diff/tests/laws.rs`: `law_1_apply_diff_gives_new_text`, `law_2_diff_of_same_text_is_empty`, `law_3_hunk_numbers_map_to_real_lines`.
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
3. `hunks.rs`: `old_start` off-by-one → `law_3_…` (dan `law_1_…`) gagal.
4. `layout.rs`: commit ditempatkan dua kali (atau lane tidak dibebaskan) → `law_14_…` gagal.
5. Translator: CRLF dipotong sebagai LF di pemotong test → pengaman 1 atau `echo` gagal.
6. `lib.rs`: jalur `TooExpensive` untuk `(a, a)` mengembalikan whole-file replace (E1 dihidupkan lagi) → `law_2_…` gagal.

### Risiko conformance lulus tanpa benar-benar menguji

| Risiko | Penangkal |
| --- | --- |
| Bend tidak jalan, tes skip diam-diam | `INVOKE_BEND=required` di CI Linux dan DoD; pesan `SKIPPED` eksplisit |
| Bend crash atau mencetak sebagian | Jumlah dan urutan vonis wajib persis, exit code dicek |
| Pemeriksa terlalu longgar | Lemma *sound* di `PROOF.bend`, canary tiap batch, planted bug |
| Pemeriksa terlalu ketat atau law tak terpenuhi | Lemma *witness* |
| Translator lossy | Pengaman 1–5 |
| Generator melenceng (kasus remeh, prakondisi dilanggar) | Ambang cakupan; prakondisi dilaporkan `pre` dan membuat tes gagal, tidak di-skip |
| Runner memakai definisi berbeda dari yang dibuktikan | `RUN.bend` hanya mengimpor `REF.bend`/`WIRE.bend`; job `--verdict` di CI |
| Versi Bend berubah | Versi dan checksum dipin |

## Handoff notes

### 2026-12-02 — Bagian 1

- Gate dependensi: P19 DoD diulang (`cargo test -p diff -p shell --no-fail-fast`); hanya tiga kegagalan pre-existing P13/P14.
- Pertanyaan untuk user:
  1. DoD F3 memakai pengecualian tiga tes P13/P14 yang sama seperti F1/F2? Usulan: ya.
  2. Proptest law 7/header (`line_selection_gives_exactly_the_selected_change`, `discarding_a_hunk_keeps_the_other_hunks`, `header_counts_match_the_body`) tetap di F3 dan ditinjau ulang di F4? Usulan: ya.
  3. Conformance F3 untuk `build_patch` hanya `Direction::Discard` (Law 7); Stage/Unstage (Law 15, `R30`) di F4. Usulan: ya, karena aturan pelebaran Stage masih milik F4.
