# F0 - Verification foundation
Status: in-progress
Depends on: -
Parallel-safe with: -

## Goal
Brief bersama (`specs/BRIEF.md`), kosakata verifikasi, dan `docs/spec/verification.md` baru dengan lapisan Quint, Bend, conformance test, dan integration test; Kani dihapus dari rencana.

## Tasks
- [x] Simpan brief bersama (`specs/BRIEF.md`).
- [x] Daftarkan fase F0 sampai F6 (`docs/PLAN.md`, `docs/phases/F*.md`).
- [ ] Tulis ulang `docs/spec/verification.md` (layers, vocabulary, laws, reference per law, Bend ↔ Quint map, change control, coverage records, Quint models, sequence-level conformance test, fixtures and CI); hapus "Kani targets".
- [ ] Hapus Kani dari `docs/PRD.md` (hanya baris "Bounded proofs" dan daftar Testing) dan komentar `.github/workflows/ci.yml`.
- [ ] Tambah catatan cakupan (`covers:`, `sync: unconfirmed`) di kepala setiap `specs/quint/*.qnt` tanpa mengubah isi model.
- [ ] Tambah baris "Formal verification" di `AGENTS.md`.
- [ ] Catat tujuh keputusan F0 di `docs/DECISIONS.md`.

## Definition of Done
- `cargo test -p harness --test laws_registry` lulus.
- `cargo xtask check --core` lulus.
- `grep -n -i harness docs/spec/verification.md` hanya menampilkan path atau nama crate.
- `grep -rn -i kani docs/spec docs/PRD.md .github` tidak menampilkan apa pun.
- `quint typecheck` lulus untuk setiap file di `specs/quint/` (versi pin `.github/workflows/quint.yml`).
- Fase F1 sampai F6 ada di `docs/PLAN.md` dan `docs/phases/`.

## Out of scope
Kode Rust, isi model Quint, dan CI selain komentar Kani. Bend belum dipasang (F1/F3). Arsip historis (`tasks/`, `docs/PLAN-v0.1-archive.md`) dibiarkan.

## Handoff notes
