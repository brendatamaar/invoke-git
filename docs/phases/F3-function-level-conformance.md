# F3 - Function-level conformance
Status: in-progress
Depends on: F1, P19
Parallel-safe with: P13, P14, P15a, P15b, P16, P17, P18, P20

## Goal
Law 1, 2, 3, sisi diff law 7, dan law 14 terbukti di Bend; fungsi Rust diuji terhadap reference Bend untuk input yang sama. Proptest langsung law 1, 2, 3, dan 14 dihapus setelah conformance test penggantinya terbukti bisa gagal.

## Tasks
- [ ] Diisi saat fase dimulai, lihat prompt fase.

## Definition of Done
- `timeout 600 bend specs/bend/PROOF.bend --verdict` lulus untuk law 1, 2, 3, 7 (sisi diff), dan 14.
- Conformance test level fungsi lulus (`cargo test -p diff`, `cargo test -p graph`) dan masing-masing pernah gagal pada planted bug.
- Di CI Linux pemeriksaan gagal jika Bend tidak ada; di Windows skip dengan pesan jelas.
- `cargo test -p harness --test laws_registry` dan `cargo xtask check --core` lulus.

## Out of scope
Kode produk, kecuali prompt fase memintanya (`specs/BRIEF.md`, "Aturan kesetiaan"). Pekerjaan fase berikutnya di tabel fase `docs/PLAN.md`.

## Handoff notes
