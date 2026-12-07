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
