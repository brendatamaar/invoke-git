# PLAN

## Arsitektur ringkas

- **Workspace Rust (edition 2024, Windows-first):** UI GPUI (dipin ke Zed `v1.29.2`) + layer komponen sendiri (`crates/tokens`, `crates/ui`, `crates/app`).
- **Pure core (tanpa IO):** `crates/core` (`step(state, event) -> (state, commands)`), `crates/diff` (Myers + histogram + word diff + patch builder), `crates/graph` (lane layout + paging), `crates/highlight` (tree-sitter).
- **Shell & IO (`crates/shell`, `crates/askpass`):** semua baca repo lewat `gix`, semua tulis/jaringan/hook lewat system `git` CLI (≥ 2.40) dengan expected-value guard (`index` id, ref value, `index.lock`) dan file watcher (`notify` debounced).
- **Data flow satu arah:** UI mengirim `Event` → `core::step` menghasilkan `State` + `Command` → `shell` mengeksekusi di background thread & mengembalikan `Event` hasil; disk `.git` selalu jadi source of truth.
- **Penyimpanan lokal:** catatan review & undo stack disimpan di satu DB SQLite (`rusqlite`, bundled) di folder app data, tidak pernah di dalam `.git`.
- **Verifikasi:** lapisan Quint (model, `specs/quint/`), Bend (law, proof, reference, `specs/bend/`), conformance test level fungsi dan level urutan (`crates/harness`), dan integration test, ditambah `criterion` perf budgets (`docs/perf-budgets.toml`) via `cargo xtask`. Fase F0–F6 mengikuti `specs/BRIEF.md`; detail di `docs/spec/verification.md`.
- **Arsip historis:** protokol Phase 0 & tabel backlog v0.1 (tasks 1–26) disimpan di `docs/PLAN-v0.1-archive.md` dan `tasks/`. Detail tiap fase ada di `docs/phases/`.

## Fase

| ID | Nama | Status | Depends on | Parallel-safe with |
|----|------|--------|------------|--------------------|
| P0 | GPUI Spike | done | - | - |
| P1 | v0.1 Daily Driver (Tasks 1–25) | done | P0 | - |
| P1b | Non-Text Staging & Discard | done | P1 | P3, P5, P6, P7, P8 |
| P2 | Cherry-Pick & Revert | done | P1 | P3, P5, P6, P7, P8, P11 |
| P3 | Tags (Create, Push, Delete) | done | P1 | P1b, P2, P4a, P4b, P5, P6, P7, P8, P11 |
| P4a | Interactive Rebase Core & v0.2 Law Gate | done | P2 | P3, P5, P6, P7, P8, P11 |
| P4b | Interactive Rebase Editor UI | done | P4a | P3, P5, P6, P7, P8, P9, P10, P11 |
| P5 | Blame & File History | done | P1 | P1b, P2, P3, P4a, P4b, P7, P8, P9, P10, P11 |
| P6 | Commit Search | done | P1 | P1b, P2, P3, P4a, P4b, P7, P8, P9, P10, P11 |
| P7 | Reflog View | done | P1 | P1b, P2, P3, P4a, P4b, P5, P6, P8, P9, P10, P11 |
| P8 | Forge Auth & Repo List (GitHub/GitLab) | done | P1 | P1b, P2, P3, P4a, P4b, P5, P6, P7, P10, P11 |
| P9 | Pull Requests & Merge Requests | done | P8 | P4b, P5, P6, P7, P10, P11 |
| P10 | Worktrees, Submodules & Git LFS | done | P1 | P4b, P5, P6, P7, P8, P9, P11 |
| P11 | Bundled MinGit Fallback (Windows) | done | P1 | P2, P3, P4a, P4b, P5, P6, P7, P8, P9, P10 |
| P12a | Daily-driver UI and UX overhaul | done | P1b, P3, P4b, P5, P6, P7, P9, P10, P11 | - |
| P12 | Pre-Release Dogfood & Public Release Gate | todo | P12a | - |
| F0 | Verification foundation | done | - | - |
| F1 | Exploratory formalization | done | F0 | P13, P14 |
| F2 | Invariant vs policy classification | done | F1 | - |
| F3 | Function-level conformance | done | F1, P19 | P13, P14, P15a, P15b, P16, P17, P18, P20 |
| F4 | Decision invariants | done | F2, F3, P15a, P16, P17, P18 | - |
| F5 | Trace validation | done | F4 | - |
| F6 | Model-to-code replay | done | F5 | - |
| P13 | Linked worktree relative gitdir pointer (bug) | done | F0 | P14, F1, F3, P15a, P15b, P16, P17, P18, P19, P20 |
| P14 | git_discovery tests with Windows paths on Unix (bug) | done | F0 | P13, F1, F3, P15a, P15b, P16, P17, P18, P19, P20 |
| P15a | Stale-lock safety, IndexLock::replace & index.skipHash (bug) | done | F2 | P13, P14, P16, P17, P19, P20, F3 |
| P15b | Check-then-spawn guard gap, collision class & hunk stale-diff (bug) | done | F2, P15a | P13, P14, P16, P17, P19, P20, F3 |
| P16 | Cancel safety & undo retention (bug) | done | F2 | P13, P14, P15a, P15b, P17, P18, P19, P20, F3 |
| P17 | Conflict/rebase origin, AbortRequested split & pause: Other gate (bug) | done | F2 | P13, P14, P15a, P15b, P16, P18, P19, P20, F3 |
| P18 | Exact index undo (git add -N) & UndoEntry validation (bug) | done | F2, P15a | P13, P14, P16, P17, P19, P20, F3 |
| P19 | Diff & patch data fixes (bug) | done | F2 | P13, P14, P15a, P15b, P16, P17, P18, P20 |
| P20 | Notice & banner lifecycle fixes (bug) | done | F2 | P13, P14, P15a, P15b, P16, P17, P18, P19, F3 |
| P21 | F4 product findings (patch skip, stash ITA, undo prune) (bug) | done | F4 | - |
| P22 | Close remaining open findings (F5-1, F5-2, F5-3, B-R3, B-C5) (bug) | in-progress | F6 | - |

## Review Windows

P2, P3, P5, P6, dan P7 memiliki implementasi core, shell, dan UI. `cargo xtask check` lulus sebelum perubahan UI dengan 256 urutan model-based, dan lulus pada gabungan akhir dengan `INVOKE_HARNESS_CASES=16`. `cargo build -p app` dan smoke test pembukaan repo fixture dengan profil terisolasi juga lulus. Pengguna melaporkan seluruh verifikasi manual Windows lulus. Hasil dicatat di Handoff notes tiap fase.

P1b, P8, P10, dan P11 (2026-11-25) lulus cross-review lintas model tanpa blocker dan lulus verifikasi manual Windows oleh pengguna (termasuk perbaikan `repo_picker` `.size_full()` di `89db033`), lalu di-merge ke `main`.

P9 (2026-11-25) lulus cross-review lintas model 3 ronde tanpa blocker/medium, lulus `cargo xtask check` + `forge_pr` (8/8), dan lulus seluruh tahap verifikasi manual Windows oleh pengguna (termasuk perbaikan layout `AccountsView` & pesan 403 GitHub di `041f55d`), lalu di-merge ke `main`.

P12a (2026-11-26) lulus verifikasi Windows (`cargo xtask check` dengan `INVOKE_HARNESS_CASES=16`, smoke test native termasuk 200% scaling), serta cross-review lintas model (5 edge case diperbaiki di `f893e51`), lalu di-merge ke `main`.
