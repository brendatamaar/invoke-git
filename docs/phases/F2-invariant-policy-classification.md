# F2 - Invariant vs policy classification
Status: todo
Depends on: F1
Parallel-safe with: F3

## Goal
User memutuskan aturan mana yang invariant (Bend) dan mana yang kebijakan (Quint); law baru dicatat di PRD dan `DECISIONS.md` sesuai kendali perubahan di `specs/BRIEF.md`.

## Tasks
- [ ] Diisi saat fase dimulai, lihat prompt fase.

## Definition of Done
- Setiap aturan di `specs/FINDINGS.md` diberi kelas (invariant atau kebijakan) dengan keputusan user tercatat di `docs/DECISIONS.md`.
- `cargo test -p harness --test laws_registry` lulus (tabel law di PRD dan `docs/spec/verification.md` tetap sinkron).
- `cargo xtask check --core` lulus.

## Out of scope
Kode produk, kecuali prompt fase memintanya (`specs/BRIEF.md`, "Aturan kesetiaan"). Pekerjaan fase berikutnya di tabel fase `docs/PLAN.md`.

## Handoff notes
