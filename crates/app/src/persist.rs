//! The open tabs, remembered between runs in a small text file: the format
//! is pure (text in, text out); only [`load`] and [`save`] touch the disk.
//!
//! ```text
//! invoke-git tabs v1
//! active 1
//! C:\work\one
//! C:\work\two
//! ```

use std::path::{Path, PathBuf};

use crate::paths;

const HEADER: &str = "invoke-git tabs v1";
const RECENT_HEADER: &str = "invoke-git recent v1";
const RECENT_HEADER_V2: &str = "invoke-git recent v2";

/// How many unpinned recently opened or closed repositories to remember.
pub const MAX_RECENT: usize = 10;

/// One saved recent repository entry, with pin state and last-opened Unix time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentEntry {
    pub path: PathBuf,
    pub pinned: bool,
    pub last_opened: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saved {
    pub paths: Vec<PathBuf>,
    /// Index into `paths` of the selected tab; none for the welcome screen.
    pub active: Option<usize>,
}

pub fn encode(saved: &Saved) -> String {
    let mut text = format!("{HEADER}\n");
    if let Some(active) = saved.active {
        text.push_str(&format!("active {active}\n"));
    }
    for path in &saved.paths {
        // A path with a line break cannot be written on one line, and a
        // path that is not UTF-8 cannot be written as text: skip both.
        if let Some(path) = path.to_str().filter(|p| !p.contains(['\n', '\r'])) {
            text.push_str(path);
            text.push('\n');
        }
    }
    text
}

/// Reads what [`encode`] wrote. Anything unreadable gives an empty list:
/// a damaged file must never stop the app from starting.
pub fn decode(text: &str) -> Saved {
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) {
        return Saved::default();
    }
    let mut active = None;
    let mut paths = Vec::new();
    for (position, line) in lines.enumerate() {
        match line.strip_prefix("active ") {
            Some(index) if position == 0 => active = index.trim().parse::<usize>().ok(),
            _ if line.is_empty() => {}
            _ => paths.push(PathBuf::from(line)),
        }
    }
    let active = active.filter(|index| *index < paths.len());
    Saved { paths, active }
}

/// `%APPDATA%\Invoke Git\tabs.txt` on Windows, `$XDG_CONFIG_HOME` or
/// `~/.config` elsewhere. `INVOKE_GIT_DATA_DIR` replaces the folder (for
/// tests, and for anyone who wants a throwaway profile).
pub fn file() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join("tabs.txt"))
}

/// The app's data folder (see [`file`]): where the tabs, the notes and
/// whatever comes next are kept. Never inside a repository.
pub fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("INVOKE_GIT_DATA_DIR") {
        return Some(PathBuf::from(dir));
    }
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".config")))?;
    Some(base.join("Invoke Git"))
}

/// The notes database.
pub fn notes_file() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join("notes.sqlite"))
}

/// The file remembering recently opened/closed repositories, newest first.
pub fn recent_file() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join("recent.txt"))
}

#[cfg(test)]
pub fn encode_recent(recent: &[PathBuf]) -> String {
    let mut text = format!("{RECENT_HEADER}\n");
    for path in recent.iter().take(MAX_RECENT) {
        if let Some(path) = path.to_str().filter(|p| !p.contains(['\n', '\r'])) {
            text.push_str(path);
            text.push('\n');
        }
    }
    text
}

pub fn decode_recent(text: &str) -> Vec<PathBuf> {
    let mut lines = text.lines();
    if lines.next() != Some(RECENT_HEADER) {
        return Vec::new();
    }
    let mut recent: Vec<PathBuf> = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let path = PathBuf::from(line);
        if !recent
            .iter()
            .any(|existing| paths::same_repo(existing, &path))
        {
            recent.push(path);
            if recent.len() >= MAX_RECENT {
                break;
            }
        }
    }
    recent
}

/// Pure list update for v2 entries: records `path` with timestamp `now`,
/// preserving its `pinned` flag if it was already in the list, keeping pinned
/// entries ordered before unpinned ones, and capping unpinned entries at
/// [`MAX_RECENT`].
pub fn record_recent_entry(recent: &mut Vec<RecentEntry>, path: PathBuf, now: i64) {
    let was_pinned = recent
        .iter()
        .find(|existing| paths::same_repo(&existing.path, &path))
        .is_some_and(|existing| existing.pinned);
    recent.retain(|existing| !paths::same_repo(&existing.path, &path));
    let entry = RecentEntry {
        path,
        pinned: was_pinned,
        last_opened: Some(now),
    };
    if was_pinned {
        recent.insert(0, entry);
    } else {
        let first_unpinned = recent
            .iter()
            .position(|existing| !existing.pinned)
            .unwrap_or(recent.len());
        recent.insert(first_unpinned, entry);
    }
    trim_unpinned(recent);
}

/// Toggles the `pinned` flag of the entry at `path` and re-groups pinned
/// entries before unpinned ones.
pub fn toggle_pin_recent(recent: &mut Vec<RecentEntry>, path: &Path) -> bool {
    let Some(pos) = recent
        .iter()
        .position(|existing| paths::same_repo(&existing.path, path))
    else {
        return false;
    };
    let mut entry = recent.remove(pos);
    entry.pinned = !entry.pinned;
    if entry.pinned {
        let insert_at = recent
            .iter()
            .position(|existing| !existing.pinned)
            .unwrap_or(recent.len());
        recent.insert(insert_at, entry);
    } else {
        let first_unpinned = recent
            .iter()
            .position(|existing| !existing.pinned)
            .unwrap_or(recent.len());
        recent.insert(first_unpinned, entry);
        trim_unpinned(recent);
    }
    true
}

/// Removes every entry matching `path` (by platform path rules).
pub fn remove_recent_entry(recent: &mut Vec<RecentEntry>, path: &Path) {
    recent.retain(|existing| !paths::same_repo(&existing.path, path));
}

fn trim_unpinned(recent: &mut Vec<RecentEntry>) {
    let mut unpinned_seen = 0usize;
    recent.retain(|entry| {
        if entry.pinned {
            true
        } else {
            unpinned_seen += 1;
            unpinned_seen <= MAX_RECENT
        }
    });
}

pub fn encode_recent_entries(recent: &[RecentEntry]) -> String {
    let mut text = format!("{RECENT_HEADER_V2}\n");
    let mut unpinned_seen = 0usize;
    for entry in recent {
        if !entry.pinned {
            unpinned_seen += 1;
            if unpinned_seen > MAX_RECENT {
                continue;
            }
        }
        if let Some(path) = entry
            .path
            .to_str()
            .filter(|p| !p.contains(['\n', '\r', '\t']))
        {
            let pin = if entry.pinned { '1' } else { '0' };
            match entry.last_opened {
                Some(ts) => text.push_str(&format!("{pin}\t{ts}\t{path}\n")),
                None => text.push_str(&format!("{pin}\t\t{path}\n")),
            }
        }
    }
    text
}

/// Decodes `invoke-git recent v2` entries and migrates legacy `v1` files.
pub fn decode_recent_entries(text: &str) -> Vec<RecentEntry> {
    let mut lines = text.lines();
    match lines.next() {
        Some(RECENT_HEADER) => decode_recent(text)
            .into_iter()
            .map(|path| RecentEntry {
                path,
                pinned: false,
                last_opened: None,
            })
            .collect(),
        Some(RECENT_HEADER_V2) => {
            let mut entries: Vec<RecentEntry> = Vec::new();
            for line in lines {
                let mut parts = line.splitn(3, '\t');
                let Some(pin_str) = parts.next() else {
                    continue;
                };
                let Some(ts_str) = parts.next() else {
                    continue;
                };
                let Some(path_str) = parts.next() else {
                    continue;
                };
                if path_str.is_empty() {
                    continue;
                }
                let pinned = match pin_str {
                    "1" => true,
                    "0" => false,
                    _ => continue,
                };
                let last_opened = if ts_str.is_empty() {
                    None
                } else {
                    ts_str.parse::<i64>().ok()
                };
                let path = PathBuf::from(path_str);
                if !entries
                    .iter()
                    .any(|existing| paths::same_repo(&existing.path, &path))
                {
                    entries.push(RecentEntry {
                        path,
                        pinned,
                        last_opened,
                    });
                }
            }
            // Keep pinned entries ahead of unpinned ones.
            entries.sort_by_key(|entry| !entry.pinned);
            trim_unpinned(&mut entries);
            entries
        }
        _ => Vec::new(),
    }
}

pub fn load_recent_entries() -> Vec<RecentEntry> {
    recent_file()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .map(|text| decode_recent_entries(&text))
        .unwrap_or_default()
}

pub fn save_recent_entries(recent: &[RecentEntry]) {
    let Some(file) = recent_file() else { return };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file, encode_recent_entries(recent));
}

pub fn load() -> Saved {
    file()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .map(|text| decode(&text))
        .unwrap_or_default()
}

/// Best effort: a failure to remember the tabs is not worth an error.
pub fn save(saved: &Saved) {
    let Some(file) = file() else { return };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file, encode(saved));
}

const PULL_HEADER: &str = "invoke-git pull v1";

/// The pull the Pull button runs, chosen in its menu; one for the whole app.
pub fn encode_pull_mode(mode: invoke_core::PullMode) -> String {
    let word = match mode {
        invoke_core::PullMode::Merge => "merge",
        invoke_core::PullMode::FastForwardOnly => "ff-only",
        invoke_core::PullMode::Rebase => "rebase",
    };
    format!("{PULL_HEADER}\n{word}\n")
}

/// Anything unreadable gives the default, fast-forward when possible.
pub fn decode_pull_mode(text: &str) -> invoke_core::PullMode {
    let mut lines = text.lines();
    if lines.next() != Some(PULL_HEADER) {
        return invoke_core::PullMode::Merge;
    }
    match lines.next().map(str::trim) {
        Some("ff-only") => invoke_core::PullMode::FastForwardOnly,
        Some("rebase") => invoke_core::PullMode::Rebase,
        _ => invoke_core::PullMode::Merge,
    }
}

fn pull_mode_cell() -> &'static std::sync::Mutex<Option<invoke_core::PullMode>> {
    static MODE: std::sync::Mutex<Option<invoke_core::PullMode>> = std::sync::Mutex::new(None);
    &MODE
}

/// Read from disk once, then kept, so every tab shows the same choice.
pub fn pull_mode() -> invoke_core::PullMode {
    let Ok(mut cell) = pull_mode_cell().lock() else {
        return invoke_core::PullMode::Merge;
    };
    *cell.get_or_insert_with(|| {
        data_dir()
            .and_then(|dir| std::fs::read_to_string(dir.join("pull.txt")).ok())
            .map(|text| decode_pull_mode(&text))
            .unwrap_or(invoke_core::PullMode::Merge)
    })
}

/// Best effort, like the tabs: the choice holds for this run regardless.
pub fn set_pull_mode(mode: invoke_core::PullMode) {
    if let Ok(mut cell) = pull_mode_cell().lock() {
        *cell = Some(mode);
    }
    let Some(dir) = data_dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("pull.txt"), encode_pull_mode(mode));
}

/// A worktree's layout and draft live in the app data folder.
pub use shell::store::WorktreeUi;

#[derive(Clone)]
struct PendingUiSave {
    generation: u64,
    state: WorktreeUi,
}

fn pending_ui() -> &'static std::sync::Mutex<std::collections::HashMap<String, PendingUiSave>> {
    static LATEST: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, PendingUiSave>>,
    > = std::sync::OnceLock::new();
    LATEST.get_or_init(Default::default)
}

pub fn load_worktree_ui(workdir: &Path) -> Option<WorktreeUi> {
    let file = data_dir()?.join("workspace.sqlite");
    let key = crate::notes_db::repo_key(workdir);
    if let Some(pending) = pending_ui().lock().ok()?.get(&key) {
        return Some(pending.state.clone());
    }
    shell::store::load_worktree_ui(&file, &key)
}

pub fn save_worktree_ui(workdir: PathBuf, state: WorktreeUi, cx: &gpui::App) {
    use std::sync::Mutex;

    let Some(dir) = data_dir() else { return };
    let file = dir.join("workspace.sqlite");
    let key = crate::notes_db::repo_key(&workdir);
    let generation = {
        let Ok(mut requested) = pending_ui().lock() else {
            return;
        };
        let generation = requested.get(&key).map_or(0, |save| save.generation + 1);
        requested.insert(key.clone(), PendingUiSave { generation, state });
        generation
    };
    cx.background_executor()
        .spawn(async move {
            // Recheck the latest generation after taking the lock that orders writes.
            static WRITING: Mutex<()> = Mutex::new(());
            let Ok(_writing) = WRITING.lock() else { return };
            let newest = pending_ui()
                .lock()
                .ok()
                .and_then(|map| map.get(&key).cloned());
            if let Some(save) = newest.filter(|save| save.generation == generation) {
                let _ = shell::store::save_worktree_ui(&file, &key, &save.state);
            }
        })
        .detach();
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn round_trips_a_typical_session() {
        let saved = Saved {
            paths: vec![PathBuf::from(r"C:\work\one"), PathBuf::from(r"C:\work\two")],
            active: Some(1),
        };
        assert_eq!(decode(&encode(&saved)), saved);
    }

    #[test]
    fn an_unreadable_pull_choice_falls_back_to_fast_forward_if_possible() {
        assert_eq!(decode_pull_mode(""), invoke_core::PullMode::Merge);
        assert_eq!(
            decode_pull_mode(&format!("{PULL_HEADER}\nsquash\n")),
            invoke_core::PullMode::Merge
        );
        assert_eq!(decode_pull_mode("rebase\n"), invoke_core::PullMode::Merge);
    }

    #[test]
    fn garbage_gives_an_empty_session() {
        assert_eq!(decode(""), Saved::default());
        assert_eq!(decode("not our file\nC:\\a\n"), Saved::default());
    }

    #[test]
    fn an_active_index_past_the_end_is_dropped() {
        let text = format!("{HEADER}\nactive 5\nC:\\a\n");
        assert_eq!(decode(&text).active, None);
        assert_eq!(decode(&text).paths.len(), 1);
    }

    #[test]
    fn recent_moves_reopened_to_front_deduplicates_and_caps() {
        let mut recent: Vec<RecentEntry> = Vec::new();
        for i in 0..15 {
            record_recent_entry(&mut recent, PathBuf::from(format!(r"C:\work\repo-{i}")), i);
        }
        assert_eq!(recent.len(), MAX_RECENT);
        assert_eq!(recent[0].path, PathBuf::from(r"C:\work\repo-14"));

        // Re-recording an existing entry (with trailing slash) moves it to front.
        record_recent_entry(&mut recent, PathBuf::from(r"C:\work\repo-10\"), 100);
        assert_eq!(recent.len(), MAX_RECENT);
        assert_eq!(recent[0].path, PathBuf::from(r"C:\work\repo-10\"));
        assert_eq!(
            recent
                .iter()
                .filter(|e| paths::same_repo(&e.path, Path::new(r"C:\work\repo-10")))
                .count(),
            1
        );

        remove_recent_entry(&mut recent, Path::new(r"C:\work\repo-10"));
        assert_eq!(recent.len(), MAX_RECENT - 1);
        assert!(
            !recent
                .iter()
                .any(|e| paths::same_repo(&e.path, Path::new(r"C:\work\repo-10")))
        );
    }

    #[test]
    fn recent_round_trips_and_ignores_garbage() {
        let items = vec![PathBuf::from(r"C:\work\one"), PathBuf::from(r"C:\work\two")];
        assert_eq!(decode_recent(&encode_recent(&items)), items);
        assert!(decode_recent("").is_empty());
        assert!(decode_recent("wrong header\nC:\\work\n").is_empty());
    }

    #[test]
    fn recent_v2_migrates_v1_preserves_pins_and_round_trips() {
        let v1 = encode_recent(&[PathBuf::from(r"C:\work\one"), PathBuf::from(r"C:\work\two")]);
        let migrated = decode_recent_entries(&v1);
        assert_eq!(
            migrated,
            vec![
                RecentEntry {
                    path: PathBuf::from(r"C:\work\one"),
                    pinned: false,
                    last_opened: None,
                },
                RecentEntry {
                    path: PathBuf::from(r"C:\work\two"),
                    pinned: false,
                    last_opened: None,
                },
            ]
        );

        let mut list = migrated;
        assert!(toggle_pin_recent(&mut list, Path::new(r"C:\work\two")));
        assert!(list[0].pinned);
        assert_eq!(list[0].path, PathBuf::from(r"C:\work\two"));

        // Re-opening a pinned repo updates its timestamp without unpinning it.
        record_recent_entry(&mut list, PathBuf::from(r"C:\work\two"), 1_700_000_000);
        assert!(list[0].pinned);
        assert_eq!(list[0].last_opened, Some(1_700_000_000));

        // Adding more than MAX_RECENT unpinned entries never evicts pinned ones.
        for i in 0..(MAX_RECENT + 5) {
            record_recent_entry(
                &mut list,
                PathBuf::from(format!(r"C:\work\extra-{i}")),
                1_700_000_001 + i as i64,
            );
        }
        assert!(list[0].pinned);
        assert_eq!(list[0].path, PathBuf::from(r"C:\work\two"));
        assert_eq!(list.iter().filter(|e| !e.pinned).count(), MAX_RECENT);

        let encoded = encode_recent_entries(&list);
        assert_eq!(decode_recent_entries(&encoded), list);
    }

    proptest! {
        #[test]
        fn recent_v2_decode_never_panics_and_round_trips(
            ops in proptest::collection::vec(("[a-z]{1,6}", any::<bool>(), 0i64..2_000_000_000), 0..25),
        ) {
            let mut entries = Vec::new();
            for (name, pin, ts) in ops {
                let path = PathBuf::from(format!("/work/{name}"));
                record_recent_entry(&mut entries, path.clone(), ts);
                if pin {
                    toggle_pin_recent(&mut entries, &path);
                }
            }
            let unpinned = entries.iter().filter(|e| !e.pinned).count();
            prop_assert!(unpinned <= MAX_RECENT);
            let mut seen_unpinned = false;
            for entry in &entries {
                if !entry.pinned {
                    seen_unpinned = true;
                } else {
                    prop_assert!(!seen_unpinned);
                }
            }
            prop_assert_eq!(decode_recent_entries(&encode_recent_entries(&entries)), entries);
        }

        #[test]
        fn round_trips_any_single_line_paths(
            paths in proptest::collection::vec("[^\r\n]{1,30}", 0..6),
            active in proptest::option::of(0usize..8),
        ) {
            let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
            let active = active.filter(|index| *index < paths.len());
            let saved = Saved { paths, active };
            prop_assert_eq!(decode(&encode(&saved)), saved);
        }

        #[test]
        fn recent_never_exceeds_cap_or_duplicates(
            names in proptest::collection::vec("[a-z]{1,6}", 0..25),
        ) {
            let mut recent: Vec<RecentEntry> = Vec::new();
            for (i, name) in names.into_iter().enumerate() {
                record_recent_entry(&mut recent, PathBuf::from(format!("/work/{name}")), i as i64);
                prop_assert!(recent.len() <= MAX_RECENT);
            }
            for (i, a) in recent.iter().enumerate() {
                for b in &recent[i + 1..] {
                    prop_assert!(!paths::same_repo(&a.path, &b.path));
                }
            }
            prop_assert_eq!(decode_recent_entries(&encode_recent_entries(&recent)), recent);
        }

        #[test]
        fn decode_never_panics(text in ".{0,200}") {
            let _ = decode(&text);
            let _ = decode_recent(&text);
            let _ = decode_pull_mode(&text);
        }

        #[test]
        fn pull_mode_round_trips(mode in 0u8..3) {
            let mode = match mode {
                0 => invoke_core::PullMode::Merge,
                1 => invoke_core::PullMode::FastForwardOnly,
                _ => invoke_core::PullMode::Rebase,
            };
            prop_assert_eq!(decode_pull_mode(&encode_pull_mode(mode)), mode);
        }
    }
}
