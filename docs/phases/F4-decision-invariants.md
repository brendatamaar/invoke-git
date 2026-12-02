# F4 - Decision invariants
Status: todo
Depends on: F2, F3, P15a, P16, P17, P18
Parallel-safe with: -

## Goal
Fungsi keputusan satu langkah terbukti di Bend dan dipakai sebagai acuan di conformance test level urutan (crate `harness`); undo model buatan tangan dihapus.

## Tasks
- [ ] Diisi saat fase dimulai, lihat prompt fase.

## Definition of Done
- `timeout 600 bend specs/bend/PROOF.bend --verdict` lulus untuk setiap fungsi keputusan.
- `cargo test -p harness` lulus dengan keputusan dibandingkan terhadap reference Bend, dan pernah gagal pada planted bug.
- Tabel "Bend ↔ Quint map" di `docs/spec/verification.md` terisi.
- `cargo xtask check --core` lulus.

## Out of scope
Kode produk, kecuali prompt fase memintanya (`specs/BRIEF.md`, "Aturan kesetiaan"). Pekerjaan fase berikutnya di tabel fase `docs/PLAN.md`.

## Handoff notes
