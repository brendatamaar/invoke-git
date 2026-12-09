# PLAN_BETA — Beta Release Readiness

Rencana kerja untuk fitur dan polish **di luar `docs/PLAN.md`** yang dibutuhkan agar Invoke Git siap dirilis sebagai **Windows x64 Beta** (`v0.3.0-beta.1`).

Dokumen ini melengkapi `docs/PLAN.md` (seluruh fitur v0.1–v0.3, formal verification `F0`–`F6`, dan bugfix `P13`–`P22` sudah `done`; `P12` adalah dogfood & public release gate setelah beta ini).

---

## Prinsip & Batasan Arsitektur

Semua fase di bawah wajib mengikuti `AGENTS.md`:
1. **Pure core / pure model dulu:** State navigasi, skema & codec settings, komparasi semver update, ring-buffer git activity, pembentuk aturan `.gitignore`, dan builder URL commit/repo forge ditulis murni (tanpa IO) dengan unit test + `proptest`.
2. **IO hanya di `shell` / OS adapter:** Semua write Git baru (reset dari graph, merge/rebase dari sidebar, remote add/edit/remove, delete remote branch, apply patch) tetap lewat `git` CLI dengan expected-state guard & cek `index.lock`.
3. **UI memakai `crates/tokens`:** Tidak ada warna, ukuran, atau spacing hard-coded.
4. **Tanpa crate baru tanpa persetujuan:** Manfaatkan dependensi yang sudah ada di workspace (`reqwest`, `rusqlite`, `windows-sys`, `gpui`, dll.).
5. **Non-goals tetap berlaku:** Tanpa telemetry, tanpa login wall, tanpa embedded terminal/editor (hanya shortcut membuka Explorer / Terminal / External Editor milik OS).
6. **Verifikasi formal (Bend & Quint):** Tidak perlu menulis spec Bend atau Quint baru untuk fitur UI/ergonomi beta (`B1`–`B5`, mayoritas `B6`–`B7`); cukup `proptest` + unit/integration test. Namun sesuai `specs/BRIEF.md`, jika perubahan di `B2`, `B6`, atau `B7` menyentuh fungsi Rust yang tercantum di header `covers:` pada `specs/bend/` atau `specs/quint/` (mis. menambah cabang keputusan write/undo di `core::step`), lakukan pemeliharaan *sync* dalam commit terpisah dan pastikan conformance test serta `.github/workflows/quint.yml` tetap hijau.

---

## Ringkasan Fase Beta

| ID | Nama | Item User | Status | Depends on | Parallel-safe with |
|----|------|-----------|--------|------------|--------------------|
| B1 | Window Fullscreen, Crash Log, Diagnostics & Update Alert | #2, #3, #4 | done | - | B2, B3, B4, B5, B6, B7 |
| B2 | Settings Panel & Persisted Preferences | #1 | done | - | B1, B3, B4, B5, B6, B7 |
| B3 | Global Back/Forward Navigation & Shortcuts Cheat Sheet | #5, #6 | done | - | B1, B2, B4, B5, B6, B7 |
| B4 | Git Activity / Output Log Drawer (Read-Only) | #13 | done | - | B1, B2, B3, B5, B6, B7 |
| B5 | Workspace Ergonomics: Drag-and-Drop, Tab Menu, Zoom & File Filter | #7, #12 | done | B2 (zoom/pref) | B1, B3, B4, B6, B7 |
| B6 | Context Menu File & Commit Graph (History) | #8, #9 | done | B2 (external editor) | B1, B3, B4, B5, B7 |
| B7 | Sidebar Upgrades & Repository Settings / Quick Menu | #10, #11 | done | B2 (external editor) | B1, B3, B4, B5, B6 |
| B8 | Beta Packaging, Verification & Release Tag (`v0.3.0-beta.1`) | Gate | todo | B1–B7 | - |

> Catatan paralelisme: `B1`–`B4` dapat dikerjakan paralel sepenuhnya. `B5`–`B7` menyentuh area UI berbeda (`workspace`/`tabs`, `repo_view`/`history_view`, `branch_panel`/repo menu) dan hanya membaca struct preferences dari `B2`.

---

## Detail Fase

### B1 — Window Fullscreen, Crash Log, Diagnostics & Update Alert
**Mencakup:** #2 Crash Log & Diagnostics, #3 Update Alert tanpa telemetry, #4 Window State Persistence (fullscreen).

- **Window Fullscreen (`crates/app/src/main.rs`):**
  - Buka window utama langsung dalam mode **maximized / fullscreen** (menggantikan `Bounds::centered(1400×900)` yang hardcoded).
  - Tetap hormati work area taskbar Windows (`WindowBounds::Maximized`) agar titlebar & taskbar OS tetap usable.
- **App Version & Crash Log (`crates/app/Cargo.toml`, `crates/app/src/diagnostics.rs`):**
  - Naikkan versi `crates/app` dari `0.0.0` ke `0.3.0-beta.1` (terbaca via `env!("CARGO_PKG_VERSION")`).
  - Pasang panic hook di startup yang menulis crash report (versi app, OS, pesan panic, backtrace jika tersedia, tanpa token/credential) ke `%APPDATA%\Invoke Git\logs\crash-<timestamp>.log` (rolling, simpan maks N file terakhir).
  - Tambahkan dialog/aksi **About & Diagnostics** (akses dari Settings & Command Palette): tampilkan versi app, versi & sumber Git (`System` vs `Bundled MinGit`), lokasi data/log folder, tombol *Open Logs Folder*, tombol *Copy Diagnostics*, dan link *Report Bug* (GitHub Issues).
- **Update Alert Tanpa Telemetry (`crates/shell/src/update.rs`, `crates/app/src/workspace.rs`):**
  - Pure semver/prerelease comparator (`0.3.0-beta.1` < `0.3.0-beta.2` < `0.3.0`) dengan `proptest`.
  - Cek pasif satu kali saat startup (bisa dimatikan di Settings; tanpa mengirim ID unik/telemetry, hanya `GET https://api.github.com/repos/brendatamaar/invoke-git/releases` dengan `User-Agent: invoke-git/<ver>`).
  - Jika ada versi lebih baru, tampilkan pill/banner non-blocking di top bar dengan tombol **Download / View Release** dan tombol dismiss (ingat versi yang di-dismiss agar tidak muncul berulang).
  - Sediakan juga aksi manual *"Check for updates"* di Settings & Command Palette.

**DoD B1:**
- Window langsung terbuka maximized di Windows; panic hook terbukti menulis file log ter-redact di unit test; semver comparator lulus `proptest`; mock test update check (ada update / sudah terbaru / offline / gagal HTTP) lulus; `cargo xtask check` lulus.

---

### B2 — Settings Panel & Persisted Preferences
**Mencakup:** #1 Settings Panel.

- **Pure Settings Model & Codec (`crates/app/src/settings.rs`):**
  - Struct `AppSettings` yang disimpan di `%APPDATA%\Invoke Git\settings.json` (atau format teks deterministik konsisten dengan `persist.rs`; rusak/hilang selalu fallback ke default aman tanpa menghalangi startup).
  - Isi settings:
    - **Appearance:** Theme (`System` / `Light` / `Dark`), UI zoom scale (`0.85..=1.50`), font size diff.
    - **Diff Defaults:** Layout (`Split` / `Unified`), word wrap, whitespace ignore, context lines.
    - **Git Behavior:** Default pull strategy (`Merge` / `Rebase`), auto-stash pull (`bool`), custom Git binary path (opsional, override auto-detect), background auto-fetch interval (`Off` / `5m` / `10m` / `15m`).
    - **External Tools:** External editor command/path (mis. VS Code / Cursor / Zed / auto-detect), terminal command (Windows Terminal / PowerShell / cmd).
    - **Updates & Diagnostics:** Toggle cek update otomatis saat startup, tombol *Check for updates now*, tombol *Open data folder*, tombol *Copy diagnostics*.
- **Settings UI (`crates/app/src/settings_view.rs`):**
  - Modal / layar Settings dapat dibuka lewat `Ctrl+,`, ikon gear di top bar, dan Command Palette (`Open Settings`).
  - Perubahan langsung diterapkan ke sesi aktif (theme, zoom, diff default) dan tersimpan ke disk.
  - Akses cepat ke manajemen **Forge Accounts** (GitHub/GitLab) dari dalam tab/section Settings.

**DoD B2:**
- Round-trip encode/decode `AppSettings` + fallback input korup lulus `proptest`/unit test; seluruh preferensi bertahan setelah restart app; `cargo xtask check` lulus.

---

### B3 — Global Back/Forward Navigation & Shortcuts Cheat Sheet
**Mencakup:** #5 Back/Forward Navigation (global + hapus tombol Back lokal), #6 Keyboard Shortcuts Cheat Sheet.

- **Audit Tombol Back Lokal yang Ditemukan (untuk Dihapus / Digantikan Global):**
  Dari pengecekan kode saat ini, ditemukan tombol Back lokal berikut:
  1. `crates/app/src/file_insights.rs:215` — `Button::new("file-insights-back", "Back to diff")` (`FileInsightsEvent::Back`)
  2. `crates/app/src/history_view.rs:584` — `Button::new("history-file-back", "← Back to graph")`
  3. `crates/app/src/repo_view.rs:1573` — `Button::new("reflog-back-workspace", "← Back to History")`
  4. `crates/app/src/review_view.rs:909` — `Button::new("review-back", "Back to changes")` (`ReviewEvent::Back`)
  5. `crates/app/src/rebase_view.rs:575, 605` — `Button::new("rebase-error-back", "Back to History")` dan `Button::new("rebase-idle-back", "Back to History")` (`RebaseViewEvent::BackToHistory`)
  6. `crates/app/src/pr_view.rs:1433` — `Button::new("pr-create-back", "Back to list")` *(konversi menjadi bagian dari nav history atau ganti label "Cancel" jika khusus batal form)*
  7. `crates/app/src/forge_accounts.rs:860` — `Button::new("forge-token-back", "Back")` *(sub-step form token dalam modal akun; evaluasi apakah tetap "Cancel" atau masuk nav stack)*
- **Global Navigation Stack (`crates/app/src/nav_history.rs`):**
  - Pure bounded stack per repo tab (`NavHistory<NavTarget>`, kapasitas mis. 64) dengan operasi `visit`, `back`, `forward`, `can_back`, `can_forward`, dan deduplikasi target berturut-turut yang identik.
  - `NavTarget` mencakup: `Changes { selected_file }`, `History { selected_commit }`, `FileInsights { path, mode }`, `Review`, `PullRequests { creating }`, `Reflog`, `Rebase`, `Conflicts`.
  - Tombol global **Back (`←`)** dan **Forward (`→`)** di top bar / header repo dengan state disabled saat ujung stack.
  - Keybinding `Alt+Left` / `Alt+Right` serta tombol mouse `MouseButton::Navigate(Back / Forward)` di GPUI.
  - Hapus semua tombol Back lokal yang sudah digantikan oleh navigasi global (bersihkan event/wiring mati agar tidak ada duplikasi kontrol).
- **Keyboard Shortcuts Cheat Sheet (`crates/app/src/shortcuts_view.rs`):**
  - Modal ringkas dibuka lewat `Ctrl+/` (dan Command Palette), mengelompokkan semua shortcut aktif (Workspace & Tabs, Navigation, Changes & Staging, History & Graph, Diff Viewer) dari satu sumber definisi agar tidak out-of-sync dengan `main.rs`.

**DoD B3:**
- `NavHistory` lulus `proptest` (push, back, forward, truncate forward stack saat visit baru, batas kapasitas); tidak ada lagi tombol Back lokal duplikat di layar utama repo; `Alt+Left`/`Alt+Right` & mouse side-buttons berfungsi; modal shortcuts tampil rapi di Light/Dark theme; `cargo xtask check` lulus.

---

### B4 — Git Activity / Output Log Drawer (Read-Only)
**Mencakup:** #13 Git Activity / Output Log (Read-Only Drawer).

- **Pure Ring Buffer (`crates/core/src/activity.rs` atau `crates/app/src/activity_log.rs`):**
  - Simpan N entri terakhir (mis. 200) per repo/workspace: `timestamp`, `command` (args yang sudah di-redact credential/URL token), `status` (`Running` / `Ok` / `Failed` / `Cancelled`), `exit_code`, `duration_ms`, dan cuplikan `stdout`/`stderr` (terutama output hook `pre-commit`, `commit-msg`, `pre-push`).
- **Shell Instrumentation (`crates/shell/src/git.rs`):**
  - Emit event aktivitas saat `git` CLI mulai dan selesai dieksekusi (non-blocking, tidak mengubah semantik error/guard).
  - Redaksi otomatis password/token pada URL remote (`https://user:token@host` → `https://***@host`).
- **Read-Only Drawer UI (`crates/app/src/activity_view.rs`):**
  - Toggle via status bar / tombol di header / Command Palette (`Toggle Git Activity Log`).
  - Daftar command yang bisa di-expand untuk melihat output `stdout`/`stderr` lengkap, filter *All / Errors only*, tombol *Copy output*, dan *Clear*.

**DoD B4:**
- Unit test & `proptest` untuk ring buffer dan redaksi URL/token; kegagalan hook `pre-commit` / `push` terlihat jelas di drawer; `cargo xtask check` lulus.

---

### B5 — Workspace Ergonomics: Drag-and-Drop, Tab Menu, Zoom & File Filter
**Mencakup:** #7 Drag-and-Drop Folder ke Window, #12 Tab Bar & Workspace Ergonomics.

- **Drag-and-Drop Folder (`crates/app/src/workspace.rs`):**
  - Tangani `ExternalPaths` drop di GPUI pada root workspace: jika folder (atau file di dalam repo) di-drop, resolve root Git-nya dan buka/fokuskan tab repo tersebut. Tampilkan drop overlay indikator saat drag masuk window.
- **Repo Tab Context Menu (`crates/app/src/workspace.rs`, `crates/app/src/tabs.rs`):**
  - Tambah pure method di `Tabs`: `close_others(index)`, `close_to_right(index)`.
  - Klik kanan pada repo tab: *Close*, *Close Others*, *Close Tabs to the Right*, *Reveal in Explorer*, *Open in Terminal*, *Copy Repo Path*.
- **UI Zoom (`Ctrl+=` / `Ctrl+-` / `Ctrl+0`):**
  - Terapkan skala zoom melalui `crates/ui` / `AppSettings` (tersimpan di `B2`), reset dengan `Ctrl+0`.
- **File Filter di Changes & Pre-Push Review:**
  - Input filter cepat berdasarkan path/nama file di status tree (Changes) dan file tree (Pre-Push Review).
  - Khusus Pre-Push Review: filter chip *All*, *Unviewed*, dan *Has To-Do*.

**DoD B5:**
- `Tabs::close_others` & `close_to_right` lulus `proptest`; filter pure logic lulus unit test; drag-and-drop, tab menu, dan zoom berfungsi di Windows; `cargo xtask check` lulus.

---

### B6 — Context Menu File & Commit Graph (History)
**Mencakup:** #8 Context Menu File, #9 Context Menu Commit Graph (History).

- **Context Menu File (Changes & Commit Detail):**
  - **Add to `.gitignore`:** pure rule builder (`IgnoreRule::File`, `IgnoreRule::Extension`, `IgnoreRule::Folder`) dengan deduplikasi agar tidak menulis entri ganda ke `.gitignore` repo.
  - **OS & Clipboard Actions:** *Reveal in Explorer*, *Open in External Editor* (pakai setting `B2`), *Copy Full Path*, *Copy Relative Path*.
  - **Export / Apply `.patch`:** *Save diff as `.patch`* (file dialog simpan patch) dan *Apply `.patch`* (lewat `git apply` dengan expected-state guard & `index.lock` check).
- **Context Menu Commit Graph (`crates/app/src/history_view.rs`, `crates/core`, `crates/shell`):**
  - **Reset current branch to this commit:** sub-menu `--soft`, `--mixed`, `--hard` (wajib dialog konfirmasi eksplisit untuk `--hard` + terintegrasi dengan undo stack).
  - **Create Branch Here**, **Create Tag Here**, **Checkout Commit (Detached HEAD)** langsung dari baris commit.
  - **Compare with HEAD:** buka diff commit terpilih vs `HEAD` di diff viewer yang sudah ada.
  - **Copy & Forge Browser:** *Copy Short Hash*, *Copy Full Hash* (sudah ada), *Copy Commit Message*, dan **Open Commit on GitHub / GitLab** (pure URL builder dari remote URL SSH/HTTPS → URL commit web).

**DoD B6:**
- Pure test + `proptest` untuk `.gitignore` rule builder & deduplikasi, serta forge commit URL builder (GitHub, GitLab.com, self-hosted GitLab, SSH & HTTPS); operasi write Git (`reset`, `apply patch`, `checkout detached`) memakai expected-state guard; `cargo xtask check` lulus.

---

### B7 — Sidebar Upgrades & Repository Settings / Quick Menu
**Mencakup:** #10 Sidebar (Branches, Remotes, Stashes), #11 Repository Settings & Quick Menu.

- **Sidebar (`crates/app/src/branch_panel.rs`, `crates/core`, `crates/shell`):**
  - **Remote Management:** *Add Remote*, *Edit Remote URL*, *Remove Remote* (dengan konfirmasi), serta *Fetch & Prune* (`git fetch --prune`).
  - **Quick Branch Ops:** Klik kanan branch lain → *Merge into current branch*, *Rebase current onto this branch*, *Delete remote branch* (dengan konfirmasi).
  - **Sidebar Quick Filter:** Input filter ringkas di atas daftar branch/remote/tag/stash untuk repo dengan banyak ref.
  - **Stash Diff Preview:** Klik entri stash menampilkan daftar file & diff isi stash (read-only lewat `git stash show -p` / `gix`) sebelum Apply/Pop/Drop.
- **Repository Settings & Quick Menu (`crates/app/src/repo_settings.rs`):**
  - Tombol menu repo di header tab:
    - **Repo Identity:** Lihat & ubah `user.name` dan `user.email` lokal repo (serta tampilkan nilai global sebagai fallback).
    - **Open Repo on Forge:** Buka halaman repo di browser jika remote adalah GitHub/GitLab.
    - **Quick Tools:** *Open in Terminal*, *Reveal in Explorer*, *Edit `.gitignore`* (external editor), *Edit `.git/config`* (external editor), *Fetch All & Prune*.

**DoD B7:**
- Unit/integration test di `shell` untuk remote CRUD, `fetch --prune`, `user.name`/`user.email` config read/write, dan stash diff preview; semua write memakai guard; `cargo xtask check` lulus.

---

### B8 — Beta Packaging, Verification & Release Gate (`v0.3.0-beta.1`)
- Pastikan Windows `.ico` & metadata binary terpasang pada `dist\windows\invoke-git.exe`.
- Jalankan verifikasi penuh di Windows:
  - `cargo xtask check`
  - `cargo xtask bench-check --ui`
  - `cargo xtask package-windows` + smoke test portable folder (dengan dan tanpa system Git di `PATH`, login OAuth GitHub/GitLab, cek semua fitur `B1`–`B7`).
- Perbarui `README.md` dan siapkan release notes `v0.3.0-beta.1` (daftar fitur, known limitations: Windows x64 portable/unsigned, saluran lapor bug).
- Buat tag `v0.3.0-beta.1` dan lanjutkan dogfooding harian ke `P12` di `docs/PLAN.md`.

#### Handoff notes B6 (done)
Done: pure `file_actions` (ignore rules, dedup append, forge URLs; unit + proptest), `shell::file_ops`, file context menu in the Changes list (ignore, reveal, editor, copy paths, save `.patch`), commit row menu (reset soft/mixed via `ResetRequested`, create branch/tag here, copy short hash/message, open on forge).
Open spec gaps (need a decision, not guessed):
- **Reset --hard:** `ResetMode` has only Soft/Mixed on purpose (`reflog.rs`: hard rewrites worktree files, `Reversal::Refs` cannot restore them, law 8). Menu shows Hard disabled. Proposal: new `ResetMode::Hard` with a worktree-saving undo point + confirm dialog, via change control.
- **Checkout commit (detached HEAD):** no core event/`GitArgs` exists; needs core op + guarded shell run.
- **Apply .patch:** needs a guarded core write (expected index id, `index.lock`) like `ApplyPatchToWorktree`.
- **Compare with HEAD:** the diff viewer has no commit-vs-HEAD multi-file mode.
- **Commit detail file list** has no right-click menu yet (`FileTarget` + `file_menu_items` are ready, `PatchSource::Commit`).
Windows checklist: right-click file in Changes, Add to .gitignore on an untracked file, Save diff as .patch, Reveal/Open editor; right-click a commit: Reset soft/mixed (undo with Ctrl+Z), Create branch/tag here, Open on forge.
Note: parallel worktrees share one `target/`; fingerprints collide, rerun a build if errors mention foreign symbols.
Closing B6 (the five open gaps are resolved without touching `ResetMode`, law 8 stays intact):
- **Reset --hard:** `shell::quick::reset_hard` (refuses on `index.lock`/`HEAD.lock`, paused operation, moved HEAD, non-commit). Commit-row menu "Hard…" opens a destructive confirmation dialog; it is NOT on the undo stack (the warning says so).
- **Checkout detached:** `QuickOps::checkout_detached`, row menu item (needs a clean repo).
- **Apply .patch:** `QuickOps::apply_patch` (expected index id, `git apply --check` first, then apply); "Apply .patch…" in the Changes file menu via `prompt_for_paths`.
- **Compare with HEAD:** `QuickOps::compare_with_head` (`git diff <oid> HEAD`), shown read-only in a dialog (file list + coloured diff, same renderer as the B7 stash preview, not `ui::DiffView`).
- **Commit-detail file menu:** `ui::CommitDetail::on_file_menu` + `CommitPane` reuse `file_menu_items` (`PatchSource::Commit`).
Windows checklist: History → right-click a commit: Hard… (confirm text, files really reset), Checkout commit (HEAD shows detached), Compare with HEAD (list + diff, Esc closes); Changes → right-click file → Apply .patch… (pick a patch; a non-fitting patch shows git's error and changes nothing); History → click commit → right-click a changed file: Reveal, Open in editor, Copy paths, Save diff.
