# F2 - Invariant vs policy classification
Status: done
Depends on: F1
Parallel-safe with: -

## Goal
User memutuskan aturan mana yang dikunci sebagai invariant (Bend), mana yang tetap kebijakan (Quint), dan mana yang dibuang; law baru dicatat di PRD, registry, dan `DECISIONS.md` sesuai kendali perubahan di `specs/BRIEF.md`. Agent hanya menyiapkan bahan dan mencatat keputusan — tidak memutuskan klasifikasi sendiri.

## Tasks
Bagian 1 — siapkan bahan keputusan (gerbang berhenti di akhir Bagian 1):
- [x] Tulis `specs/CLASSIFICATION.md`: tabel klasifikasi untuk setiap aturan di `specs/FINDINGS.md` (termasuk "What was missed") plus law PRD keputusan aplikasi (law 8–13, serta law data yang tersentuh temuan F1), daftar usulan law PRD baru (15+), dan daftar bug terkonfirmasi dengan usulan fase perbaikan terpisah.
- [x] Delegate review silang read-only ke keluarga model lain (Claude Opus 5.5, `routing.md`) dengan fokus aturan yang salah dikelompokkan (terutama kebijakan yang diusulkan sebagai invariant); catat masukan yang ditolak beserta alasannya.
- [x] Commit `specs/CLASSIFICATION.md`, kirim ringkasan ke user, lalu berhenti menunggu keputusan user.

Bagian 2 — catat keputusan user (hanya setelah user memberi keputusan):
- [x] Perbarui `specs/CLASSIFICATION.md` dengan keputusan akhir + tanggal (yang tidak diputuskan tetap `terbuka`).
- [x] Tambahkan ke `docs/PRD.md` hanya law baru yang disetujui eksplisit oleh user (dengan bunyi yang disetujui).
- [x] Daftarkan law baru di `crates/harness/src/laws.rs` dan tabel `docs/spec/verification.md` memakai mekanisme `Pending` (fase pemilik F4 atau F5); pastikan `cargo test -p harness --test laws_registry` lulus.
- [x] Isi tabel "Bend ↔ Quint map" dan perbarui tabel "Reference per law" di `docs/spec/verification.md`.
- [x] Tambahkan fase perbaikan baru di `docs/PLAN.md` dan `docs/phases/` untuk bug yang disetujui user diperbaiki (tanpa mengerjakan perbaikannya).
- [x] Catat entri `docs/DECISIONS.md` per keputusan klasifikasi penting dan per law baru.

## Definition of Done
- `specs/CLASSIFICATION.md` berisi keputusan user untuk setiap aturan, atau status `terbuka`.
- `cargo test -p harness --test laws_registry` lulus (tabel law di PRD dan `docs/spec/verification.md` tetap sinkron).
- `cargo xtask check --core` lulus (dengan pengecualian 3 tes pre-existing P13/P14 seperti F1, disetujui user 2026-12-02).
- Setiap law baru di PRD punya entri `docs/DECISIONS.md` dan tercatat di registry sebagai pending.

## Out of scope
Perbaikan bug / perubahan kode produk (selain pendaftaran law baru `Pending` di `crates/harness/src/laws.rs` pada Bagian 2). Bukti Bend & conformance test sungguhan (F3, F4). Trace validation & `quint verify` di CI (F5).

## Handoff notes
- Dimulai dari `1a11694` (F1 `done`). P13 dan P14 masih `todo`; baseline `cargo test -p harness --test laws_registry` lulus (8/8).
- Bagian 1 selesai (`cbfd22d`): `specs/CLASSIFICATION.md` menyusun 34 aturan (`R01`–`R34`), 1 usulan Law 15 baru + 3 amandemen/klarifikasi law lama, dan 7 usulan fase bug-fix (`P15a`, `P15b`, `P16`–`P20`). Review silang oleh Claude Opus 5.5 (`medium`): 12 masukan diterapkan, 1 ditolak sebagian dengan alasan tercatat di `specs/CLASSIFICATION.md`.
- Bagian 2 selesai (`cadc78f`, `42ab439`, `2b88aee`):
  - Seluruh 34 aturan di `specs/CLASSIFICATION.md` tercatat keputusan akhirnya (`2026-12-02`: 13 invariant Bend, 17 kebijakan Quint [termasuk PRD Law 11 & 12], 4 buang; 0 `terbuka`).
  - Law 15 baru ditambahkan ke `docs/PRD.md` dan didaftarkan `Pending { phase: "F4" }` di `crates/harness/src/laws.rs` & `docs/spec/verification.md`; `Owner::Pending` diperbarui dari `task: u8` ke `phase: &'static str`.
  - Law 7 tetap literal (`E5` → tolak discard tak valid di `P19`), Law 10 tetap "last fetched remote value" (Model 2 diselaraskan ke PRD), Law 13 kalah balapan dilaporkan `Succeeded` + simpan undo (`R04`), `R29` (`E2`) `apply` cek `Context` byte-per-byte di Bend.
  - Tabel "Bend ↔ Quint map" (6 baris: `R01`/`R02`, `R03`/`R02`, `R04`, `R05`, `R06`, `R10`) dan "Reference per law" (Law 1–15) diperbarui di `docs/spec/verification.md`.
  - 7 fase bug-fix didaftarkan (`P15a`, `P15b`, `P16`–`P20`) di `docs/PLAN.md` dan `docs/phases/`, dan 7 entri keputusan ditambahkan ke `docs/DECISIONS.md`.
- Verifikasi DoD: `cargo test -p harness --test laws_registry` lulus (8/8); `cargo xtask check --core` (`fmt`, `clippy -D warnings`, `askpass`, `diff`, `graph`, `harness`, `highlight`, `invoke-core`) + `cargo test -p shell --no-fail-fast` + `cargo test -p tokens -p xtask` seluruhnya lulus kecuali 3 kegagalan pre-existing P13/P14 yang disetujui.
- Dependensi lanjutan (disetujui user): `F3` kini bergantung pada `P19` (`Depends on: F1, P19`) dan `F4` bergantung pada `P15a, P16, P17, P18` (`Depends on: F2, F3, P15a, P16, P17, P18`).
