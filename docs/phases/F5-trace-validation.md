# F5 - Trace validation
Status: todo
Depends on: F4
Parallel-safe with: -

## Goal
Trace abstrak dari conformance test level urutan dicek terhadap model Quint; `quint verify` (Apalache dan OpenJDK 17, keduanya dipin) berjalan berkala di CI.

## Tasks
- [ ] Diisi saat fase dimulai, lihat prompt fase.

## Definition of Done
- `cargo test -p harness` menulis trace dan setiap trace lolos pengecekan terhadap model Quint; pengecekan pernah gagal pada planted bug.
- `timeout 1800 quint verify` lulus untuk setiap model di `specs/quint/`.
- `cargo xtask check --core` lulus.

## Out of scope
Kode produk, kecuali prompt fase memintanya (`specs/BRIEF.md`, "Aturan kesetiaan"). Pekerjaan fase berikutnya di tabel fase `docs/PLAN.md`.

## Handoff notes
