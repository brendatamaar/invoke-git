# F1 - Exploratory formalization
Status: todo
Depends on: F0, P13, P14
Parallel-safe with: -

## Goal
Formalisasi area bertahap di Quint dan calon invariant di Bend, dengan temuan dicatat di `specs/FINDINGS.md`. Catatan cakupan model Quint yang ada dikonfirmasi (`sync:` maju dari `unconfirmed`).

## Tasks
- [ ] Diisi saat fase dimulai, lihat prompt fase.

## Definition of Done
- `quint typecheck` dan `quint run --invariant allInvariants` lulus untuk setiap file di `specs/quint/` (versi pin `.github/workflows/quint.yml`).
- `timeout 600 bend specs/bend/PROOF.bend --verdict` lulus untuk setiap calon invariant yang ditulis.
- `specs/FINDINGS.md` ada; setiap temuan punya counterexample yang sudah di-replay ke kode nyata.
- `cargo xtask check --core` lulus.

## Out of scope
Kode produk, kecuali prompt fase memintanya (`specs/BRIEF.md`, "Aturan kesetiaan"). Pekerjaan fase berikutnya di tabel fase `docs/PLAN.md`.

## Handoff notes
