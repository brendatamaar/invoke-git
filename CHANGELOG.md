# Changelog

All notable changes to Invoke Git. Versions follow [SemVer](https://semver.org/);
a `-beta.N` suffix marks a pre-release.

## [Unreleased]

### Added
- Direct push with smart review safety checks: Push split button in the header
  and **Push now** (`Ctrl+Shift+P` / Command Palette) push routine small
  feature-branch commits directly, while automatically opening Review with a
  reason banner for force pushes, unresolved to-do notes, protected branches
  (`main` by default), new branches, diverged branches, or >5 commits.
- **Review before push** (`Always` / `Smart` / `Required only`) and
  **Protected branches** settings in Settings → Git.

### Fixed
- Undoing twice no longer drops something staged outside the app (a `git add`
  in a terminal or editor) between the two operations. The second undo is now
  refused with "index changed", as the first already was. Any outside command
  that rewrites the index refuses it too, even a plain refresh.
- A staged deletion is shown when the file was added again with `git add -N`
  and is also gone from disk (`git status` shows `DD`).
- Staging or unstaging a hunk or lines is refused when `HEAD` moved after the
  diff was shown (a commit or a branch switch in a terminal), even when that
  left the index as it was. Before, unstaging could stage a reversal of the
  new commit. The app says so and reads the diff again.

## [0.3.0-beta.1]

First public beta, Windows x64 (portable folder, unsigned).

### Added
- Window opens maximized; crash log written to `%APPDATA%\Invoke Git\logs`;
  About & Diagnostics with Copy Diagnostics and Open Logs Folder.
- Passive update alert (one GET to the GitHub releases list, no telemetry,
  can be turned off in Settings).
- Settings panel (Ctrl+P) with persisted preferences, zoom, external editor
  and terminal.
- Back/forward navigation, keyboard shortcuts cheat sheet (Ctrl+/) and a
  command palette (Ctrl+K) that closes with Esc or the X button.
- Git Activity drawer (read-only log of the git commands the app ran).
- Tab context menu, drag and drop, changes file filter.
- File and commit context menus: ignore, reveal, open in editor, save and apply
  patches, reset soft/mixed/hard, checkout detached, compare with HEAD,
  create branch or tag here, open on forge.
- Sidebar upgrades and a repository settings quick menu.
- Interactive rebase editor redesign: action picker popover, per-action colour
  strip, indented squash/fixup rows, struck-through drops, summary chips with
  the resulting commit count.

### Changed
- Context menus keep a 16px gap from the window edge.
- Esc dismisses the topmost menu or dialog.

### Known limitations
- Windows x64 only; the build is not code signed, so SmartScreen warns on first run.
- Portable folder, no installer and no auto-update (the app only tells you a new version exists).
