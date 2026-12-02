# F2 - Invariant vs policy classification
Status: in-progress
Depends on: F1
Parallel-safe with: F3

## Goal
User memutuskan aturan mana yang dikunci sebagai invariant (Bend), mana yang tetap kebijakan (Quint), dan mana yang dibuang; law baru dicatat di PRD, registry, dan `DECISIONS.md` sesuai kendali perubahan di `specs/BRIEF.md`. Agent hanya menyiapkan bahan dan mencatat keputusan — tidak memutuskan klasifikasi sendiri.

## Tasks
Bagian 1 — siapkan bahan keputusan (gerbang berhenti di akhir Bagian 1):
- [ ] Tulis `specs/CLASSIFICATION.md`: tabel klasifikasi untuk setiap aturan di `specs/FINDINGS.md` (termasuk "What was missed") plus law PRD keputusan aplikasi (law 8–13, serta law data yang tersentuh temuan F1), daftar usulan law PRD baru (15+), dan daftar bug terkonfirmasi dengan usulan fase perbaikan terpisah.
- [ ] Delegate review silang read-only ke keluarga model lain (Claude Opus 5.5, `routing.md`) dengan fokus aturan yang salah dikelompokkan (terutama kebijakan yang diusulkan sebagai invariant); catat masukan yang ditolak beserta alasannya.
- [ ] Commit `specs/CLASSIFICATION.md`, kirim ringkasan ke user, lalu berhenti menunggu keputusan user.

Bagian 2 — catat keputusan user (hanya setelah user memberi keputusan):
- [ ] Perbarui `specs/CLASSIFICATION.md` dengan keputusan akhir + tanggal (yang tidak diputuskan tetap `terbuka`).
- [ ] Tambahkan ke `docs/PRD.md` hanya law baru yang disetujui eksplisit oleh user (dengan bunyi yang disetujui).
- [ ] Daftarkan law baru di `crates/harness/src/laws.rs` dan tabel `docs/spec/verification.md` memakai mekanisme `Pending` (fase pemilik F4 atau F5); pastikan `cargo test -p harness --test laws_registry` lulus.
- [ ] Isi tabel "Bend ↔ Quint map" dan perbarui tabel "Reference per law" di `docs/spec/verification.md`.
- [ ] Tambahkan fase perbaikan baru di `docs/PLAN.md` dan `docs/phases/` untuk bug yang disetujui user diperbaiki (tanpa mengerjakan perbaikannya).
- [ ] Catat entri `docs/DECISIONS.md` per keputusan klasifikasi penting dan per law baru.

## Definition of Done
- `specs/CLASSIFICATION.md` berisi keputusan user untuk setiap aturan, atau status `terbuka`.
- `cargo test -p harness --test laws_registry` lulus (tabel law di PRD dan `docs/spec/verification.md` tetap sinkron).
- `cargo xtask check --core` lulus (catatan: tanyakan user apakah pengecualian 3 tes P13/P14 seperti F1 juga berlaku di F2 bila P13/P14 belum dikerjakan).
- Setiap law baru di PRD punya entri `docs/DECISIONS.md` dan tercatat di registry sebagai pending.

## Out of scope
Perbaikan bug / perubahan kode produk (selain pendaftaran law baru `Pending` di `crates/harness/src/laws.rs` pada Bagian 2). Bukti Bend & conformance test sungguhan (F3, F4). Trace validation & `quint verify` di CI (F5).

## Handoff notes
- Dimulai dari `1a11694` (F1 `done`). P13 dan P14 masih `todo`.
