# F6 - Model-to-code replay
Status: todo
Depends on: F5
Parallel-safe with: -

## Goal
Trace dari model checker Quint dijalankan pada kode sungguhan, terutama interleaving langka yang jarang dibangkitkan conformance test level urutan.

## Tasks
- [ ] Diisi saat fase dimulai, lihat prompt fase.

## Definition of Done
- Replay trace model checker berjalan di `cargo test -p harness` dan lulus; replay pernah gagal pada planted bug.
- `cargo xtask check --core` lulus.

## Out of scope
Kode produk, kecuali prompt fase memintanya (`specs/BRIEF.md`, "Aturan kesetiaan"). Pekerjaan fase berikutnya di tabel fase `docs/PLAN.md`.

## Handoff notes
