//! The window's root view: repo tabs, the welcome screen, and the setup
//! screen when git is missing. It owns the tab list and the sessions; every
//! repo's own state lives in its `RepoSession`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    AppContext, ClipboardItem, Context, Entity, ExternalPaths, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, PathPromptOptions, Pixels, Point,
    Render, Styled, Subscription, Window, actions, anchored, deferred, div, px,
};
use invoke_core::Event;
use shell::{DiscoverError, Discovered, Git, RepoProbe, git::SetupError};
use tokens::{
    DIALOG, RADIUS_LG, SIDEBAR, SPACE_1, SPACE_4, SPACE_6, SPACE_8, TEXT_BODY, TEXT_DISPLAY, Theme,
};
use ui::convert::{hsla, shadows};
use ui::{
    Banner, BannerKind, Button, Divider, EditorEvent, IconName, MenuItem, RecentRepo, Summary,
    TabBar, TabItem, TextEditor, TextStyleExt, ThemeExt, Welcome, filter_recent_indices,
    menu_surface, parent_folder_label, set_theme, set_zoom, time,
};

use crate::about_view;
use crate::activity_view::ActivityView;
use crate::clone_view::{CloneView, CloneViewEvent};
use crate::command_palette::{CommandPalette, PaletteAction, PaletteEvent, PaletteItem};
use crate::diagnostics::{self, DiagInfo};
use crate::paths;
use crate::persist::{self, RecentEntry, Saved};
use crate::repo_view::{RepoView, RepoViewEvent};
use crate::session::RepoSession;
use crate::settings::{self, AppSettings, PullModePref};
use crate::settings_view::{self, SettingsEvent, SettingsGlobal, SettingsView};
use crate::setup;
use crate::shortcuts_view::ShortcutsView;
use crate::tabs::{Active, Tabs};

actions!(
    invoke_git,
    [
        OpenRepository,
        InitRepository,
        NewTab,
        CloseTab,
        NextTab,
        PreviousTab,
        Refresh,
        FocusNext,
        FocusPrev,
        OpenPalette,
        OpenSettings,
        ToggleSearch,
        ToggleSidebar,
        UndoLast,
        PushNow,
        JumpToHead,
        NavBack,
        NavForward,
        ToggleShortcuts,
        DismissOverlay,
        ZoomIn,
        ZoomOut,
        ZoomReset
    ]
);

fn display_path(path: &std::path::Path) -> String {
    let text = path.display().to_string();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        text
    }
}

/// The configured git binary when it works, otherwise auto-detection.
fn detect_git(settings: &AppSettings) -> Result<Git, SetupError> {
    if let Some(path) = settings.custom_git()
        && let Ok(git) = Git::detect(path)
    {
        return Ok(git);
    }
    Git::detect_with_fallback()
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn repo_probe_key(path: &Path) -> String {
    paths::comparable(path, cfg!(any(windows, target_os = "macos")))
}

/// The non-blocking strip under the tab bar about updates.
enum UpdateStrip {
    Available(shell::update::Release),
    /// Result of a manual check that found nothing newer (or failed).
    Note(String),
}

/// What the welcome screen says about the last attempt.
enum Notice {
    /// The folder is not inside a repository: offer `git init` there.
    NotARepo(PathBuf),
    Failed(String),
}

pub struct Workspace {
    git: Result<Git, SetupError>,
    tabs: Tabs<Entity<RepoView>>,
    active_repo: Option<Entity<RepoView>>,
    recent: Vec<RecentEntry>,
    recent_probes: HashMap<String, RepoProbe>,
    probe_generation: u64,
    welcome_filter: Entity<TextEditor>,
    welcome_selected: Option<usize>,
    notice: Option<Notice>,
    /// The clone dialog, shown in place of the welcome screen.
    cloning: Option<(Entity<CloneView>, Subscription)>,
    palette: Entity<CommandPalette>,
    /// Read-only Git Activity drawer and its toggle bar (B4).
    activity: Entity<ActivityView>,
    pending_search: bool,
    /// The Settings modal, when open.
    settings: Option<(Entity<SettingsView>, Subscription)>,
    pending_settings: bool,
    refocus: bool,
    pending_shortcuts: bool,
    shortcuts: Entity<ShortcutsView>,
    update_strip: Option<UpdateStrip>,
    about_open: bool,
    /// The open repo-tab context menu: tab index and pointer position.
    tab_menu: Option<(usize, Point<Pixels>)>,
    pub focus: FocusHandle,
    title: String,
    _palette_sub: Subscription,
    _welcome_filter_sub: Subscription,
}

impl Workspace {
    pub fn new(restore: Saved, open: Vec<PathBuf>, cx: &mut Context<Self>) -> Self {
        let palette = cx.new(CommandPalette::new);
        let shortcuts = cx.new(ShortcutsView::new);
        let palette_sub = cx.subscribe(&palette, |this, _, event: &PaletteEvent, cx| match event {
            PaletteEvent::Run(action) => this.run_palette_action(action.clone(), cx),
            PaletteEvent::Closed => cx.notify(),
        });
        let welcome_filter = cx.new(|cx| {
            TextEditor::new("Filter repositories by name, folder, or branch…", 1, cx)
                .single_line()
                .leading_icon(IconName::Search)
        });
        let welcome_filter_sub = cx.subscribe(
            &welcome_filter,
            |this, editor, event: &EditorEvent, cx| match event {
                EditorEvent::Changed => {
                    this.welcome_selected = if editor.read(cx).text().trim().is_empty() {
                        None
                    } else {
                        Some(0)
                    };
                    this.clamp_welcome_selection(cx);
                    cx.notify();
                }
                EditorEvent::Submit => this.open_selected_welcome(cx),
            },
        );
        let mut workspace = Self {
            git: detect_git(&settings_view::current(cx)),
            tabs: Tabs::new(),
            active_repo: None,
            recent: persist::load_recent_entries(),
            recent_probes: HashMap::new(),
            probe_generation: 0,
            welcome_filter,
            welcome_selected: None,
            notice: None,
            cloning: None,
            palette,
            activity: cx.new(|_| ActivityView::new()),
            pending_search: false,
            settings: None,
            pending_settings: false,
            refocus: false,
            pending_shortcuts: false,
            shortcuts,
            update_strip: None,
            about_open: false,
            tab_menu: None,
            focus: cx.focus_handle(),
            title: String::new(),
            _palette_sub: palette_sub,
            _welcome_filter_sub: welcome_filter_sub,
        };
        workspace.probe_recent(cx);
        workspace.start_auto_fetch(cx);
        workspace.restore(restore, open, cx);
        if settings_view::current(cx).check_updates_on_startup {
            workspace.check_for_updates(false, cx);
        }
        workspace
    }

    /// Reads lightweight branch/status summaries for recent repositories in
    /// the background (lock-free `gix` reads, one after another so startup
    /// never floods threads).
    fn probe_recent(&mut self, cx: &mut Context<Self>) {
        self.probe_generation = self.probe_generation.wrapping_add(1);
        let generation = self.probe_generation;
        let targets: Vec<(String, PathBuf)> = self
            .recent
            .iter()
            .map(|entry| (repo_probe_key(&entry.path), entry.path.clone()))
            .collect();
        if targets.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            for (key, path) in targets {
                let probe = cx
                    .background_executor()
                    .spawn(async move { shell::probe_repo(&path) })
                    .await;
                let keep_going = this
                    .update(cx, |this, cx| {
                        if this.probe_generation != generation {
                            return false;
                        }
                        if let Some(probe) = probe {
                            this.recent_probes.insert(key, probe);
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    return;
                }
            }
        })
        .detach();
    }

    /// Background fetch: wakes twice a minute and fetches every open repo
    /// once the configured interval has passed (never when it is off).
    fn start_auto_fetch(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut last = std::time::Instant::now();
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(30))
                    .await;
                let Ok(minutes) =
                    this.update(cx, |_, cx| settings_view::current(cx).auto_fetch_minutes)
                else {
                    return;
                };
                if minutes == 0 {
                    last = std::time::Instant::now();
                    continue;
                }
                if !settings::auto_fetch_due(minutes, last.elapsed().as_secs()) {
                    continue;
                }
                last = std::time::Instant::now();
                let alive = this
                    .update(cx, |this, cx| {
                        for repo in this.tabs.items().to_vec() {
                            repo.update(cx, |view, cx| view.trigger_fetch(cx));
                        }
                    })
                    .is_ok();
                if !alive {
                    return;
                }
            }
        })
        .detach();
    }

    /// One background GET of the releases list. `manual` also reports "up to
    /// date" or a failure and ignores an earlier dismissal; the startup check
    /// stays silent on both.
    fn check_for_updates(&mut self, manual: bool, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async { shell::update::check(diagnostics::APP_VERSION) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let dismissed = persist::data_dir()
                    .and_then(|dir| shell::update::read_dismissed(&dir))
                    .filter(|_| !manual);
                match &result {
                    Ok(status) => match shell::update::visible(status, dismissed.as_deref()) {
                        Some(release) => this.update_strip = Some(UpdateStrip::Available(release)),
                        None if manual => {
                            this.update_strip =
                                Some(UpdateStrip::Note("Invoke Git is up to date.".into()));
                        }
                        None => {}
                    },
                    Err(_) if manual => {
                        this.update_strip = Some(UpdateStrip::Note(
                            "Could not check for updates right now.".into(),
                        ));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.is_some() {
            return;
        }
        let view = cx.new(|cx| SettingsView::new(settings_view::current(cx), cx));
        let subscription = cx.subscribe(&view, |this, _, event: &SettingsEvent, cx| match event {
            SettingsEvent::Changed(next) => this.apply_settings(next.clone(), cx),
            SettingsEvent::Closed => {
                this.settings = None;
                this.refocus = true;
                cx.notify();
            }
        });
        view.focus_handle(cx).focus(window, cx);
        self.settings = Some((view, subscription));
        cx.notify();
    }

    /// Saves the new settings and applies what can change live.
    fn apply_settings(&mut self, next: AppSettings, cx: &mut Context<Self>) {
        let previous = settings_view::current(cx);
        settings::save(&next);
        if previous.theme != next.theme {
            let os_dark = matches!(
                cx.window_appearance(),
                gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark
            );
            set_theme(settings::resolve_theme(next.theme, os_dark), cx);
        }
        if previous.default_pull_mode != next.default_pull_mode {
            persist::set_pull_mode(match next.default_pull_mode {
                PullModePref::Merge => invoke_core::PullMode::Merge,
                PullModePref::Rebase => invoke_core::PullMode::Rebase,
            });
        }
        if previous.custom_git_path != next.custom_git_path
            && let Ok(git) = detect_git(&next)
        {
            // A half-typed path keeps the working git; new tabs use the new one.
            self.git = Ok(git);
        }
        if previous.ui_zoom != next.ui_zoom {
            set_zoom(next.ui_zoom, cx);
        }
        cx.set_global(SettingsGlobal(next));
        cx.notify();
    }

    fn dismiss_update(&mut self, cx: &mut Context<Self>) {
        if let (Some(UpdateStrip::Available(release)), Some(dir)) =
            (&self.update_strip, persist::data_dir())
        {
            shell::update::write_dismissed(&dir, &release.tag);
        }
        self.update_strip = None;
        cx.notify();
    }

    fn render_update_strip(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let strip = self.update_strip.as_ref()?;
        let banner = match strip {
            UpdateStrip::Available(release) => {
                let url = release.url.clone();
                Banner::new(
                    BannerKind::Info,
                    format!("Invoke Git {} is available.", release.tag),
                )
                .action(
                    Button::new("update-download", "Download")
                        .primary()
                        .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url))),
                )
                .action(
                    Button::new("update-dismiss", "Dismiss")
                        .ghost()
                        .on_click(cx.listener(|this, _, _, cx| this.dismiss_update(cx))),
                )
            }
            UpdateStrip::Note(text) => Banner::new(BannerKind::Info, text.clone()).action(
                Button::new("update-note-close", "Dismiss")
                    .ghost()
                    .on_click(cx.listener(|this, _, _, cx| this.dismiss_update(cx))),
            ),
        };
        Some(banner.into_any_element())
    }

    fn diag_info(&self) -> DiagInfo {
        DiagInfo::collect(self.git.as_ref().ok())
    }

    pub(crate) fn close_about(&mut self, cx: &mut Context<Self>) {
        self.about_open = false;
        cx.notify();
    }

    pub(crate) fn copy_diagnostics(&mut self, cx: &mut Context<Self>) {
        let text = diagnostics::summary(&self.diag_info());
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
    }

    pub(crate) fn open_logs_folder(&mut self, cx: &mut Context<Self>) {
        if let Some(dir) = diagnostics::logs_dir() {
            let _ = std::fs::create_dir_all(&dir);
            cx.reveal_path(&dir);
        }
    }

    pub(crate) fn report_bug(&mut self, cx: &mut Context<Self>) {
        cx.open_url(diagnostics::ISSUES_URL);
    }

    fn retry_setup(&mut self, cx: &mut Context<Self>) {
        self.git = detect_git(&settings_view::current(cx));
        cx.notify();
    }

    /// Reopens the tabs of the last run, one after the other so they keep
    /// their order. A folder that is gone is skipped.
    fn restore(&mut self, saved: Saved, open: Vec<PathBuf>, cx: &mut Context<Self>) {
        if self.git.is_err() {
            return;
        }
        cx.spawn(async move |this, cx| {
            for path in saved.paths {
                let found = cx
                    .background_executor()
                    .spawn(async move { shell::discover(&path) })
                    .await;
                let Ok(found) = found else { continue };
                if this
                    .update(cx, |this, cx| this.add_repo(found, cx))
                    .is_err()
                {
                    return;
                }
            }
            this.update(cx, |this, cx| {
                match saved.active {
                    Some(index) => this.tabs.select(index),
                    None => this.tabs.show_welcome(),
                }
                this.changed(cx);
                // Folders named on the command line report their own errors.
                for path in open {
                    this.open_path(path, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn saved(&self, cx: &gpui::App) -> Saved {
        Saved {
            paths: self
                .tabs
                .items()
                .iter()
                .map(|view| {
                    view.read(cx)
                        .session
                        .read(cx)
                        .discovered
                        .paths
                        .workdir
                        .clone()
                })
                .collect(),
            active: self.tabs.active_index(),
        }
    }

    /// Remembers the tabs and repaints.
    fn changed(&mut self, cx: &mut Context<Self>) {
        let active = self.tabs.active_item().cloned();
        if self.active_repo != active {
            if let Some(previous) = self.active_repo.take() {
                previous.update(cx, |repo, cx| repo.set_tab_visible(false, cx));
            }
            self.active_repo = active;
            if let Some(active) = &self.active_repo {
                active.update(cx, |repo, cx| repo.set_tab_visible(true, cx));
            }
        }
        persist::save(&self.saved(cx));
        cx.notify();
    }

    /// Shows the folder picker and calls `then` with the chosen folder.
    fn choose_folder(
        &mut self,
        prompt: &'static str,
        then: fn(&mut Self, PathBuf, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(prompt.into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = chosen.await
                && let Some(path) = paths.into_iter().next()
            {
                this.update(cx, |this, cx| then(this, path, cx)).ok();
            }
        })
        .detach();
    }

    pub fn choose_open(&mut self, cx: &mut Context<Self>) {
        self.choose_folder("Open repository", Self::open_path, cx);
    }

    pub fn choose_init(&mut self, cx: &mut Context<Self>) {
        self.choose_folder("Initialize repository", Self::init_path, cx);
    }

    /// Finds the repo that contains `path` and opens it in a tab.
    pub fn open_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.welcome_selected = None;
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn({
                    let path = path.clone();
                    async move { shell::discover(&path) }
                })
                .await;
            this.update(cx, |this, cx| match found {
                Ok(found) => this.add_repo(found, cx),
                Err(DiscoverError::NotARepo { .. }) => {
                    this.notice = Some(Notice::NotARepo(path));
                    this.tabs.show_welcome();
                    this.changed(cx);
                }
                Err(error) => {
                    this.notice = Some(Notice::Failed(error.to_string()));
                    this.tabs.show_welcome();
                    this.changed(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Runs `git init` in `path`, then opens it.
    pub fn init_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Ok(git) = self.git.clone() else { return };
        cx.spawn(async move |this, cx| {
            let output = cx
                .background_executor()
                .spawn({
                    let path = path.clone();
                    async move { git.command(&path).arg("init").output() }
                })
                .await;
            this.update(cx, |this, cx| match output {
                Ok(output) if output.status.success() => this.open_path(path, cx),
                Ok(output) => {
                    let text = String::from_utf8_lossy(&output.stderr).trim().to_owned();
                    this.notice = Some(Notice::Failed(format!(
                        "git init failed in {}: {text}",
                        path.display()
                    )));
                    this.changed(cx);
                }
                Err(error) => {
                    this.notice = Some(Notice::Failed(format!(
                        "Could not run git init in {}: {error}",
                        path.display()
                    )));
                    this.changed(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Opens a discovered repo in a new tab, or selects its tab if it is
    /// already open (the same folder in any spelling).
    fn add_repo(&mut self, found: Discovered, cx: &mut Context<Self>) {
        let Ok(git) = self.git.clone() else { return };
        self.notice = None;
        let workdir = found.paths.workdir.clone();
        let existing = self.tabs.position(|view| {
            paths::same_repo(
                &view.read(cx).session.read(cx).discovered.paths.workdir,
                &workdir,
            )
        });
        self.tabs.open(existing, || {
            let session = cx.new(|cx| RepoSession::new(found, git, cx));
            cx.observe(&session, |_, _, cx| cx.notify()).detach();
            let view = cx.new(|cx| RepoView::new(session, cx));
            cx.subscribe(&view, |this, _, event: &RepoViewEvent, cx| match event {
                RepoViewEvent::OpenRepo(path) => this.open_path(path.clone(), cx),
            })
            .detach();
            view
        });
        persist::record_recent_entry(&mut self.recent, workdir, now_unix());
        persist::save_recent_entries(&self.recent);
        self.changed(cx);
    }

    fn select_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        self.tabs.select(index);
        self.changed(cx);
    }

    fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(view) = self.tabs.items().get(index) {
            let workdir = view
                .read(cx)
                .session
                .read(cx)
                .discovered
                .paths
                .workdir
                .clone();
            persist::record_recent_entry(&mut self.recent, workdir, now_unix());
            persist::save_recent_entries(&self.recent);
        }
        self.tabs.close(index);
        if matches!(self.tabs.active(), Active::Welcome) {
            self.probe_recent(cx);
        }
        self.changed(cx);
    }

    fn open_recent(&mut self, index: usize, cx: &mut Context<Self>) {
        self.welcome_selected = None;
        if let Some(entry) = self.recent.get(index) {
            self.open_path(entry.path.clone(), cx);
        }
    }

    fn toggle_pin_recent(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(path) = self.recent.get(index).map(|entry| entry.path.clone())
            && persist::toggle_pin_recent(&mut self.recent, &path)
        {
            persist::save_recent_entries(&self.recent);
            cx.notify();
        }
    }

    fn remove_recent(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(path) = self.recent.get(index).map(|entry| entry.path.clone()) {
            persist::remove_recent_entry(&mut self.recent, &path);
            self.recent_probes.remove(&repo_probe_key(&path));
            persist::save_recent_entries(&self.recent);
            self.clamp_welcome_selection(cx);
            cx.notify();
        }
    }

    fn clear_recent(&mut self, cx: &mut Context<Self>) {
        if !self.recent.is_empty() {
            self.recent.clear();
            self.recent_probes.clear();
            self.welcome_selected = None;
            persist::save_recent_entries(&self.recent);
            cx.notify();
        }
    }

    fn build_recent_repos(&self, now: i64) -> Vec<RecentRepo> {
        self.recent
            .iter()
            .map(|entry| {
                let full_path = display_path(&entry.path);
                let folder = parent_folder_label(&full_path);
                let probe = self.recent_probes.get(&repo_probe_key(&entry.path));
                RecentRepo {
                    title: paths::title(&entry.path).into(),
                    folder: folder.into(),
                    path: full_path.into(),
                    branch: probe.map(|p| p.branch.clone().into()),
                    ahead: probe.map_or(0, |p| p.ahead),
                    behind: probe.map_or(0, |p| p.behind),
                    changed: probe.map_or(0, |p| p.changed),
                    phase: probe.and_then(|p| p.phase.clone().map(Into::into)),
                    opened: entry.last_opened.map(|ts| time::relative(now, ts).into()),
                    pinned: entry.pinned,
                }
            })
            .collect()
    }

    fn visible_welcome_indices(&self, cx: &gpui::App) -> (Vec<RecentRepo>, Vec<usize>, String) {
        let items = self.build_recent_repos(now_unix());
        let query = self.welcome_filter.read(cx).text().to_owned();
        let visible = filter_recent_indices(&items, &query);
        (items, visible, query)
    }

    fn clamp_welcome_selection(&mut self, cx: &gpui::App) {
        let (_, visible, _) = self.visible_welcome_indices(cx);
        self.welcome_selected = match self.welcome_selected {
            Some(_) if visible.is_empty() => None,
            Some(pos) => Some(pos.min(visible.len() - 1)),
            None => None,
        };
    }

    fn step_welcome(&mut self, delta: isize, cx: &mut Context<Self>) {
        let (_, visible, _) = self.visible_welcome_indices(cx);
        if visible.is_empty() {
            self.welcome_selected = None;
            return;
        }
        let len = visible.len();
        let next = match self.welcome_selected {
            None if delta >= 0 => 0,
            None => len - 1,
            Some(current) => {
                (current.min(len - 1) as isize + delta).rem_euclid(len as isize) as usize
            }
        };
        self.welcome_selected = Some(next);
        cx.notify();
    }

    fn open_selected_welcome(&mut self, cx: &mut Context<Self>) {
        let (_, visible, query) = self.visible_welcome_indices(cx);
        let pos = self
            .welcome_selected
            .or_else(|| (!query.trim().is_empty()).then_some(0));
        if let Some(pos) = pos
            && let Some(&repo_index) = visible.get(pos)
        {
            self.open_recent(repo_index, cx);
        }
    }

    fn toggle_pin_selected_welcome(&mut self, cx: &mut Context<Self>) {
        let (_, visible, _) = self.visible_welcome_indices(cx);
        if let Some(pos) = self.welcome_selected
            && let Some(&repo_index) = visible.get(pos)
        {
            self.toggle_pin_recent(repo_index, cx);
        }
    }

    /// Reads the selected repo again (F5), for when the watcher is not running.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Some(session) = self
            .tabs
            .active_item()
            .map(|view| view.read(cx).session.clone())
        {
            session.update(cx, |session, cx| {
                session.deliver(Event::RefreshRequested, cx)
            });
        } else {
            self.probe_recent(cx);
        }
    }

    /// Opens the clone dialog.
    fn start_clone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(git) = self.git.clone() else { return };
        let view = cx.new(|cx| CloneView::new(git, cx));
        view.update(cx, |view, cx| view.focus(window, cx));
        let subscription = cx.subscribe(&view, |this, _, event: &CloneViewEvent, cx| {
            this.cloning = None;
            if let CloneViewEvent::Cloned(path) = event {
                this.open_path(path.clone(), cx);
            }
            cx.notify();
        });
        self.cloning = Some((view, subscription));
        self.tabs.show_welcome();
        self.changed(cx);
    }

    fn show_welcome(&mut self, cx: &mut Context<Self>) {
        self.welcome_selected = None;
        self.tabs.show_welcome();
        self.probe_recent(cx);
        self.changed(cx);
    }

    fn close_active(&mut self, cx: &mut Context<Self>) {
        if let Some(index) = self.tabs.active_index() {
            self.close_tab(index, cx);
        }
    }

    fn tab_workdir(&self, index: usize, cx: &gpui::App) -> Option<PathBuf> {
        self.tabs.items().get(index).map(|view| {
            view.read(cx)
                .session
                .read(cx)
                .discovered
                .paths
                .workdir
                .clone()
        })
    }

    /// Adds closed tabs to the recent list, as closing one tab does.
    fn remember_closed(&mut self, workdirs: Vec<PathBuf>, cx: &mut Context<Self>) {
        for workdir in workdirs {
            persist::record_recent_entry(&mut self.recent, workdir, now_unix());
        }
        persist::save_recent_entries(&self.recent);
        if matches!(self.tabs.active(), Active::Welcome) {
            self.probe_recent(cx);
        }
        self.changed(cx);
    }

    fn close_other_tabs(&mut self, index: usize, cx: &mut Context<Self>) {
        let keep = self.tab_workdir(index, cx);
        let closed = self
            .tabs
            .items()
            .iter()
            .filter_map(|view| {
                let workdir = view
                    .read(cx)
                    .session
                    .read(cx)
                    .discovered
                    .paths
                    .workdir
                    .clone();
                (Some(&workdir) != keep.as_ref()).then_some(workdir)
            })
            .collect();
        self.tabs.close_others(index);
        self.remember_closed(closed, cx);
    }

    fn close_tabs_to_right(&mut self, index: usize, cx: &mut Context<Self>) {
        let closed = (index + 1..self.tabs.items().len())
            .filter_map(|i| self.tab_workdir(i, cx))
            .collect();
        self.tabs.close_to_right(index);
        self.remember_closed(closed, cx);
    }

    fn dismiss_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dismissed = if self.palette.read(cx).is_open() {
            self.palette.update(cx, |palette, cx| palette.close(cx));
            true
        } else if self.tab_menu.take().is_some() {
            cx.notify();
            true
        } else if self.about_open {
            self.about_open = false;
            cx.notify();
            true
        } else if self.settings.take().is_some() {
            self.refocus = true;
            cx.notify();
            true
        } else if let Some(repo) = self.tabs.active_item().cloned() {
            repo.update(cx, |view, cx| view.dismiss_overlay(cx))
        } else {
            false
        };
        if dismissed {
            // Clear focus from whichever button opened the menu so Esc does
            // not leave a stray focus_visible ring behind.
            self.focus.focus(window, cx);
        }
    }

    fn open_tab_menu(&mut self, index: usize, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.tab_menu = Some((index, position));
        cx.notify();
    }

    fn reveal_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(workdir) = self.tab_workdir(index, cx) {
            cx.reveal_path(&workdir);
        }
    }

    /// Opens the configured terminal (Windows Terminal by default) in the
    /// repo folder; falls back to PowerShell when that cannot start.
    fn open_tab_terminal(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(workdir) = self.tab_workdir(index, cx) else {
            return;
        };
        let dir = display_path(&workdir);
        let (program, args) =
            settings::terminal_launch(&settings_view::current(cx).external_terminal, &dir);
        let started = std::process::Command::new(&program)
            .args(&args)
            .current_dir(&workdir)
            .spawn()
            .is_ok();
        if !started {
            let _ = std::process::Command::new("powershell")
                .arg("-NoExit")
                .current_dir(&workdir)
                .spawn();
        }
    }

    fn copy_tab_path(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(workdir) = self.tab_workdir(index, cx) {
            cx.write_to_clipboard(ClipboardItem::new_string(display_path(&workdir)));
        }
    }

    /// Opens (or focuses) the repository of every dropped folder; a dropped
    /// file stands for the folder it sits in.
    fn open_dropped(&mut self, dropped: Vec<PathBuf>, cx: &mut Context<Self>) {
        for path in dropped {
            let folder = if path.is_file() {
                path.parent().map(Path::to_path_buf).unwrap_or(path)
            } else {
                path
            };
            self.open_path(folder, cx);
        }
    }

    /// `Ctrl+=` / `Ctrl+-` / `Ctrl+0`: step or reset the saved UI zoom.
    fn zoom_by(&mut self, delta: i32, cx: &mut Context<Self>) {
        let mut next = settings_view::current(cx);
        next.ui_zoom = if delta == 0 {
            1.0
        } else {
            settings::step_zoom(next.ui_zoom, delta)
        };
        self.apply_settings(next, cx);
    }

    fn render_tab_menu(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let (index, position) = self.tab_menu?;
        let count = self.tabs.items().len();
        if index >= count {
            return None;
        }
        let this = cx.entity();
        let item = |id: &'static str,
                    icon: IconName,
                    label: &'static str,
                    disabled: bool,
                    run: fn(&mut Self, usize, &mut Context<Self>)| {
            let this = this.clone();
            MenuItem::new(id, icon, label)
                .disabled(disabled)
                .on_click(move |_, _, cx| {
                    this.update(cx, |this, cx| {
                        this.tab_menu = None;
                        run(this, index, cx);
                        cx.notify();
                    })
                })
        };
        let menu = menu_surface("tab-menu", SIDEBAR - SPACE_4 * 2.0, cx)
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.tab_menu = None;
                cx.notify();
            }))
            .child(item(
                "tab-menu-close",
                IconName::Close,
                "Close",
                false,
                Self::close_tab,
            ))
            .child(item(
                "tab-menu-others",
                IconName::Collapse,
                "Close Others",
                count < 2,
                Self::close_other_tabs,
            ))
            .child(item(
                "tab-menu-right",
                IconName::ArrowRight,
                "Close Tabs to the Right",
                index + 1 >= count,
                Self::close_tabs_to_right,
            ))
            .child(div().py(px(SPACE_1 / 2.0)).child(Divider::horizontal()))
            .child(item(
                "tab-menu-reveal",
                IconName::Worktree,
                "Reveal in Explorer",
                false,
                Self::reveal_tab,
            ))
            .child(item(
                "tab-menu-terminal",
                IconName::Command,
                "Open in Terminal",
                false,
                Self::open_tab_terminal,
            ))
            .child(item(
                "tab-menu-copy",
                IconName::Copy,
                "Copy Repo Path",
                false,
                Self::copy_tab_path,
            ));
        Some(
            deferred(
                anchored()
                    .position(position)
                    .snap_to_window_with_margin(ui::menu_window_margin())
                    .child(menu),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    /// The overlay shown while files are dragged over the window.
    fn render_drop_overlay(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let p = cx.palette();
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .opacity(0.)
            .group_drag_over::<ExternalPaths>("workspace-root", |style| style.opacity(1.))
            .bg(hsla(p.accent_soft))
            .border_2()
            .border_color(hsla(p.accent))
            .child(
                div()
                    .px(px(SPACE_6))
                    .py(px(SPACE_4))
                    .rounded(px(RADIUS_LG))
                    .bg(hsla(p.bg_raised))
                    .shadow(shadows(p.shadow_overlay))
                    .text_style(&TEXT_DISPLAY, cx)
                    .text_color(hsla(p.ink))
                    .child("Drop a folder to open its repository"),
            )
            .into_any_element()
    }

    fn select_next_tab(&mut self, cx: &mut Context<Self>) {
        self.tabs.select_next();
        self.changed(cx);
    }

    fn select_previous_tab(&mut self, cx: &mut Context<Self>) {
        self.tabs.select_previous();
        self.changed(cx);
    }

    /// Routes the global shortcuts to this workspace. They are global, not tied
    /// to a focused element: a click on a button that then disappears (for
    /// example "Initialize here") must not leave the keyboard dead.
    pub fn register_actions(this: &Entity<Self>, cx: &mut gpui::App) {
        macro_rules! route {
            ($action:ty => $method:ident) => {{
                let this = this.downgrade();
                cx.on_action(move |_: &$action, cx| {
                    this.update(cx, |this, cx| this.$method(cx)).ok();
                });
            }};
        }
        route!(OpenRepository => choose_open);
        route!(InitRepository => choose_init);
        route!(NewTab => show_welcome);
        route!(CloseTab => close_active);
        route!(Refresh => refresh);
        route!(NextTab => select_next_tab);
        route!(PreviousTab => select_previous_tab);
        route!(ToggleSidebar => toggle_sidebar);
        route!(UndoLast => undo_last);
        route!(NavBack => nav_back);
        route!(NavForward => nav_forward);
    }

    /// `Ctrl+Z` outside a text field. With nothing to undo it stays silent
    /// instead of raising a refusal banner for a stray keypress.
    fn undo_last(&mut self, cx: &mut Context<Self>) {
        if let Some(repo) = self.tabs.active_item().cloned()
            && repo.read(cx).session.read(cx).state.undo.top().is_ok()
        {
            repo.update(cx, |view, cx| view.trigger_undo(cx));
        }
    }

    fn nav_back(&mut self, cx: &mut Context<Self>) {
        if let Some(repo) = self.tabs.active_item().cloned() {
            repo.update(cx, |view, cx| view.nav_back(cx));
        }
    }

    fn nav_forward(&mut self, cx: &mut Context<Self>) {
        if let Some(repo) = self.tabs.active_item().cloned() {
            repo.update(cx, |view, cx| view.nav_forward(cx));
        }
    }

    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        if let Some(repo) = self.tabs.active_item().cloned() {
            repo.update(cx, |view, cx| view.toggle_sidebar(cx));
        }
    }

    fn window_title(&self, cx: &gpui::App) -> String {
        match self.tabs.active_item() {
            Some(view) => format!(
                "{} — Invoke Git",
                paths::title(&view.read(cx).session.read(cx).discovered.paths.workdir)
            ),
            None => "Invoke Git".to_owned(),
        }
    }

    fn render_setup(&self, error: &SetupError, cx: &mut Context<Self>) -> gpui::AnyElement {
        let p = cx.palette();
        div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .p(px(SPACE_8))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(SPACE_4))
                    .w(px(DIALOG))
                    .p(px(SPACE_6))
                    .rounded(px(RADIUS_LG))
                    .bg(hsla(p.bg_panel))
                    .border_1()
                    .border_color(hsla(p.line))
                    .shadow(shadows(p.shadow_overlay))
                    .child(
                        div()
                            .text_style(&TEXT_DISPLAY, cx)
                            .text_color(hsla(p.ink))
                            .child(setup::headline()),
                    )
                    .child(
                        div()
                            .text_style(&TEXT_BODY, cx)
                            .text_color(hsla(p.ink_muted))
                            .child(setup::message(error)),
                    )
                    .child(
                        div().flex().child(
                            Button::new("setup-retry", "Check again")
                                .primary()
                                .on_click(cx.listener(|this, _, _, cx| this.retry_setup(cx))),
                        ),
                    ),
            )
            .into_any_element()
    }

    fn render_welcome(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        if let Some((view, _)) = &self.cloning {
            return view.clone().into_any_element();
        }
        let (items, visible, query) = self.visible_welcome_indices(cx);
        let selected = self
            .welcome_selected
            .filter(|_| !visible.is_empty())
            .map(|pos| pos.min(visible.len() - 1));

        let (open_ent, remove_ent, pin_ent) = (cx.entity(), cx.entity(), cx.entity());
        let mut welcome = Welcome::new(
            {
                let this = cx.entity();
                move |_, cx| this.update(cx, |this, cx| this.choose_open(cx))
            },
            {
                let this = cx.entity();
                move |_, cx| this.update(cx, |this, cx| this.choose_init(cx))
            },
        )
        .on_clone({
            let this = cx.entity();
            move |window, cx| this.update(cx, |this, cx| this.start_clone(window, cx))
        })
        .recent(
            items,
            move |index, _, cx| open_ent.update(cx, |this, cx| this.open_recent(index, cx)),
            move |index, _, cx| remove_ent.update(cx, |this, cx| this.remove_recent(index, cx)),
        )
        .on_toggle_pin(move |index, _, cx| {
            pin_ent.update(cx, |this, cx| this.toggle_pin_recent(index, cx))
        })
        .selection(visible, selected)
        .filter(self.welcome_filter.clone(), query);

        let pkg_version = env!("CARGO_PKG_VERSION");
        if pkg_version != "0.0.0" {
            welcome = welcome.version(format!("v{pkg_version}"));
        }
        if let Ok(git) = &self.git {
            let v = git.version();
            welcome = welcome.git_version(format!("git {}.{}.{}", v.major, v.minor, v.patch));
        }

        match &self.notice {
            Some(Notice::NotARepo(path)) => {
                let target = path.clone();
                welcome = welcome.notice(
                    Banner::new(
                        BannerKind::Warning,
                        format!("{} is not inside a git repository.", paths::title(path)),
                    )
                    .action(
                        Button::new("init-here", "Initialize here").on_click(
                            cx.listener(move |this, _, _, cx| this.init_path(target.clone(), cx)),
                        ),
                    ),
                );
            }
            Some(Notice::Failed(message)) => {
                welcome = welcome.notice(Banner::new(BannerKind::Error, message.clone()));
            }
            None => {}
        }

        let key_ent = cx.entity();
        let filter_entity = self.welcome_filter.clone();
        let workspace_focus = self.focus.clone();
        div()
            .flex()
            .flex_1()
            .size_full()
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let filter_focused = filter_entity.read(cx).focus_handle(cx).is_focused(window);
                let mods = &event.keystroke.modifiers;
                match event.keystroke.key.as_str() {
                    "up" => {
                        cx.stop_propagation();
                        key_ent.update(cx, |this, cx| this.step_welcome(-1, cx));
                    }
                    "down" => {
                        cx.stop_propagation();
                        key_ent.update(cx, |this, cx| this.step_welcome(1, cx));
                    }
                    "enter" if !filter_focused => {
                        cx.stop_propagation();
                        key_ent.update(cx, |this, cx| this.open_selected_welcome(cx));
                    }
                    "/" if !filter_focused && !mods.control && !mods.alt => {
                        cx.stop_propagation();
                        filter_entity.update(cx, |ed, cx| ed.focus(window, cx));
                    }
                    "p" if !filter_focused && !mods.control && !mods.alt && !mods.platform => {
                        cx.stop_propagation();
                        key_ent.update(cx, |this, cx| this.toggle_pin_selected_welcome(cx));
                    }
                    "escape" if filter_focused => {
                        cx.stop_propagation();
                        if !filter_entity.read(cx).text().is_empty() {
                            filter_entity.update(cx, |ed, cx| ed.set_text("", cx));
                        } else {
                            key_ent.update(cx, |this, cx| {
                                this.welcome_selected = None;
                                cx.notify();
                            });
                            workspace_focus.focus(window, cx);
                        }
                    }
                    "escape" => {
                        key_ent.update(cx, |this, cx| {
                            if this.welcome_selected.is_some() {
                                this.welcome_selected = None;
                                cx.notify();
                            }
                        });
                    }
                    _ => {}
                }
            })
            .child(welcome)
            .into_any_element()
    }

    fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.read(cx).is_open() {
            self.palette.update(cx, |palette, cx| palette.close(cx));
            return;
        }
        let items = self.build_palette_items(cx);
        self.palette
            .update(cx, |palette, cx| palette.open(items, window, cx));
    }

    fn open_commit_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(repo) = self.tabs.active_item().cloned() {
            repo.update(cx, |view, cx| view.toggle_search(window, cx));
        }
    }

    fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(repo) = self.tabs.active_item().cloned() {
            repo.update(cx, |view, cx| view.find_in_view(window, cx));
        }
    }

    fn build_palette_items(&self, cx: &gpui::App) -> Vec<PaletteItem> {
        let mut items = Vec::new();
        if let Some(repo) = self.tabs.active_item() {
            items.extend(repo.read(cx).palette_items(cx));
        }
        items.extend([
            PaletteItem {
                title: "Keyboard Shortcuts".into(),
                subtitle: Some("Help".into()),
                shortcut: Some("Ctrl+/".into()),
                icon: IconName::Keyboard,
                action: PaletteAction::ShowShortcuts,
            },
            PaletteItem {
                title: "Refresh repository".into(),
                subtitle: Some("Git".into()),
                shortcut: Some("F5".into()),
                icon: IconName::Refresh,
                action: PaletteAction::Refresh,
            },
            PaletteItem {
                title: "Open repository…".into(),
                subtitle: Some("Workspace".into()),
                shortcut: Some("Ctrl+O".into()),
                icon: IconName::Worktree,
                action: PaletteAction::OpenRepo,
            },
            PaletteItem {
                title: "Initialize repository…".into(),
                subtitle: Some("Workspace".into()),
                shortcut: Some("Ctrl+Shift+O".into()),
                icon: IconName::Plus,
                action: PaletteAction::InitRepo,
            },
            PaletteItem {
                title: "Clone repository…".into(),
                subtitle: Some("Workspace".into()),
                shortcut: None,
                icon: IconName::Fetch,
                action: PaletteAction::CloneRepo,
            },
            PaletteItem {
                title: "Toggle Light / Dark theme".into(),
                subtitle: Some("Appearance".into()),
                shortcut: None,
                icon: match cx.ui_theme().theme() {
                    Theme::Dark => IconName::Sun,
                    Theme::Light => IconName::Moon,
                },
                action: PaletteAction::ToggleTheme,
            },
            PaletteItem {
                title: "Open Settings".into(),
                subtitle: Some("Appearance".into()),
                shortcut: Some("Ctrl+P".into()),
                icon: IconName::Gear,
                action: PaletteAction::OpenSettings,
            },
            PaletteItem {
                title: "About & Diagnostics".into(),
                subtitle: Some("Help".into()),
                shortcut: None,
                icon: IconName::FileText,
                action: PaletteAction::About,
            },
            PaletteItem {
                title: "Check for Updates".into(),
                subtitle: Some("Help".into()),
                shortcut: None,
                icon: IconName::Refresh,
                action: PaletteAction::CheckForUpdates,
            },
            PaletteItem {
                title: "Toggle Git Activity Log".into(),
                subtitle: Some("Git".into()),
                shortcut: None,
                icon: IconName::Lines,
                action: PaletteAction::ToggleActivityLog,
            },
        ]);
        for entry in &self.recent {
            items.push(PaletteItem {
                title: format!("Open recent: {}", paths::title(&entry.path)).into(),
                subtitle: Some(display_path(&entry.path).into()),
                shortcut: None,
                icon: IconName::Worktree,
                action: PaletteAction::OpenRecent(entry.path.clone()),
            });
        }
        if !self.recent.is_empty() {
            items.push(PaletteItem {
                title: "Clear recent repositories".into(),
                subtitle: Some("Workspace".into()),
                shortcut: None,
                icon: IconName::Trash,
                action: PaletteAction::ClearRecent,
            });
        }
        items
    }

    fn run_palette_action(&mut self, action: PaletteAction, cx: &mut Context<Self>) {
        let active = self.tabs.active_item().cloned();
        match action {
            PaletteAction::OpenRepo => self.choose_open(cx),
            PaletteAction::InitRepo => self.choose_init(cx),
            PaletteAction::CloneRepo => {
                if let Ok(git) = self.git.clone() {
                    let view = cx.new(|cx| CloneView::new(git, cx));
                    let subscription =
                        cx.subscribe(&view, |this, _, event: &CloneViewEvent, cx| {
                            this.cloning = None;
                            if let CloneViewEvent::Cloned(path) = event {
                                this.open_path(path.clone(), cx);
                            }
                            cx.notify();
                        });
                    self.cloning = Some((view, subscription));
                    self.tabs.show_welcome();
                    self.changed(cx);
                }
            }
            PaletteAction::OpenRecent(path) => self.open_path(path, cx),
            PaletteAction::ClearRecent => self.clear_recent(cx),
            PaletteAction::ShowWorkingTree => {
                if let Some(repo) = active {
                    repo.update(cx, |view, cx| view.open_working_tree(cx));
                }
            }
            PaletteAction::ShowHistory => {
                if let Some(repo) = active {
                    repo.update(cx, |view, cx| view.open_history(cx));
                }
            }
            PaletteAction::ShowPullRequests => {
                if let Some(repo) = active {
                    repo.update(cx, |view, cx| view.open_pull_requests(cx));
                }
            }
            PaletteAction::ShowReflog => {
                if let Some(repo) = active {
                    repo.update(cx, |view, cx| view.open_reflog(cx));
                }
            }
            PaletteAction::ToggleSearch => {
                self.pending_search = true;
                cx.notify();
            }
            PaletteAction::JumpToHead => {
                if let Some(repo) = active {
                    repo.update(cx, |view, cx| view.jump_to_head(cx));
                }
            }
            PaletteAction::SwitchBranch(name) => {
                if let Some(repo) = active {
                    repo.update(cx, |view, cx| view.switch_branch(name, cx));
                }
            }
            PaletteAction::NewBranch => {
                if let Some(repo) = active {
                    repo.update(cx, |view, cx| view.open_new_branch(cx));
                }
            }
            PaletteAction::StashChanges => {
                if let Some(repo) = active {
                    repo.update(cx, |view, cx| view.open_stash(cx));
                }
            }
            PaletteAction::NewTag => {
                if let Some(repo) = active {
                    repo.update(cx, |view, cx| view.open_new_tag(cx));
                }
            }
            PaletteAction::Fetch => {
                if let Some(repo) = active {
                    repo.update(cx, |view, cx| view.trigger_fetch(cx));
                }
            }
            PaletteAction::Pull => {
                if let Some(repo) = active {
                    repo.update(cx, |view, cx| view.trigger_pull(cx));
                }
            }
            PaletteAction::ReviewAndPush => {
                if let Some(repo) = active {
                    repo.update(cx, |view, cx| view.open_review(cx));
                }
            }
            PaletteAction::PushNow => {
                if let Some(repo) = active {
                    repo.update(cx, |view, cx| view.push_direct(true, cx));
                }
            }
            PaletteAction::Refresh => self.refresh(cx),
            PaletteAction::ShowShortcuts => {
                self.pending_shortcuts = true;
                cx.notify();
            }
            PaletteAction::Undo => {
                if let Some(repo) = active {
                    repo.update(cx, |view, cx| view.trigger_undo(cx));
                }
            }
            PaletteAction::ResetLayout => {
                if let Some(repo) = active {
                    repo.update(cx, |view, cx| view.reset_layout(cx));
                }
            }
            PaletteAction::About => {
                self.about_open = true;
                cx.notify();
            }
            PaletteAction::CheckForUpdates => self.check_for_updates(true, cx),
            PaletteAction::ToggleTheme => {
                let next = match cx.ui_theme().theme() {
                    Theme::Dark => Theme::Light,
                    Theme::Light => Theme::Dark,
                };
                set_theme(next, cx);
            }
            PaletteAction::OpenSettings => {
                self.pending_settings = true;
                cx.notify();
            }
            PaletteAction::ToggleActivityLog => {
                self.activity.update(cx, |view, cx| view.toggle(cx));
            }
        }
    }

    fn render_tab_bar(&self, cx: &mut Context<Self>) -> TabBar {
        let repositories: Vec<_> = self
            .tabs
            .items()
            .iter()
            .map(|view| &view.read(cx).session.read(cx).discovered)
            .collect();
        let items = self
            .tabs
            .items()
            .iter()
            .zip(&repositories)
            .map(|(view, repo)| {
                let session = view.read(cx).session.read(cx);
                let workdir = &repo.paths.workdir;
                let name = paths::title(workdir);
                let same_name = repositories
                    .iter()
                    .filter(|other| paths::title(&other.paths.workdir).eq_ignore_ascii_case(&name))
                    .count()
                    > 1;
                let mut title = if same_name {
                    format!(
                        "{name} · {}",
                        workdir
                            .parent()
                            .map_or_else(|| display_path(workdir), display_path)
                    )
                } else {
                    name
                };
                if repo.paths.git_dir != repo.common_dir {
                    title.push_str(" · Worktree");
                }
                let summary = Summary::of(&session.state);
                let badge = summary.badge().into();
                TabItem {
                    title: title.into(),
                    path: display_path(workdir).into(),
                    branch: summary.head.into(),
                    badge,
                }
            })
            .collect();
        let (select, close, new, palette) = (cx.entity(), cx.entity(), cx.entity(), cx.entity());
        let settings = cx.entity();
        let menu = cx.entity();
        TabBar::new(
            items,
            self.tabs.active_index(),
            move |index, _, cx| select.update(cx, |this, cx| this.select_tab(index, cx)),
            move |index, _, cx| close.update(cx, |this, cx| this.close_tab(index, cx)),
            move |_, cx| new.update(cx, |this, cx| this.show_welcome(cx)),
        )
        .on_context(move |index, position, _, cx| {
            menu.update(cx, |this, cx| this.open_tab_menu(index, position, cx))
        })
        .on_palette(move |window, cx| palette.update(cx, |this, cx| this.open_palette(window, cx)))
        .on_settings(move |window, cx| {
            settings.update(cx, |this, cx| this.open_settings(window, cx))
        })
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.pending_shortcuts) {
            self.shortcuts.update(cx, |s, cx| s.toggle(window, cx));
        }
        if std::mem::take(&mut self.pending_search) {
            self.open_commit_search(window, cx);
        }
        if std::mem::take(&mut self.pending_settings) {
            self.open_settings(window, cx);
        }
        if std::mem::take(&mut self.refocus) {
            self.focus.focus(window, cx);
        }
        let p = cx.palette();
        let zoom = cx
            .try_global::<SettingsGlobal>()
            .map_or(1.0, |global| global.0.ui_zoom);
        let rem = px(16.0 * zoom);
        if window.rem_size() != rem {
            window.set_rem_size(rem);
        }
        let title = self.window_title(cx);
        if title != self.title {
            window.set_window_title(&title);
            self.title = title;
        }

        let root = div()
            .track_focus(&self.focus)
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrev, window, cx| window.focus_prev(cx))
            .on_action(cx.listener(|this, _: &OpenPalette, window, cx| {
                this.open_palette(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| {
                this.open_settings(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.zoom_by(1, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.zoom_by(-1, cx)))
            .on_action(cx.listener(|this, _: &ZoomReset, _, cx| this.zoom_by(0, cx)))
            .on_action(cx.listener(|this, _: &ToggleShortcuts, window, cx| {
                this.shortcuts.update(cx, |s, cx| s.toggle(window, cx));
            }))
            .on_action(cx.listener(|this, _: &DismissOverlay, window, cx| {
                this.dismiss_overlay(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSearch, window, cx| {
                this.toggle_search(window, cx);
            }))
            .on_action(cx.listener(|this, _: &JumpToHead, _, cx| {
                if let Some(repo) = this.tabs.active_item().cloned() {
                    repo.update(cx, |view, cx| view.jump_to_head(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &PushNow, _, cx| {
                if let Some(repo) = this.tabs.active_item().cloned() {
                    repo.update(cx, |view, cx| view.push_direct(true, cx));
                }
            }))
            .id("workspace-root")
            .group("workspace-root")
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.open_dropped(paths.paths().to_vec(), cx);
            }))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(hsla(p.bg_app))
            .text_color(hsla(p.ink))
            .text_style(&TEXT_BODY, cx);

        let about = self
            .about_open
            .then(|| about_view::render(&self.diag_info(), cx));
        if let Err(error) = &self.git {
            return root.child(self.render_setup(error, cx)).children(about);
        }
        let settings_overlay = self.settings.as_ref().map(|(view, _)| view.clone());
        let content = match self.tabs.active() {
            Active::Welcome => self.render_welcome(cx),
            Active::Repo(index) => self.tabs.items()[index].clone().into_any_element(),
        };
        let strip = self.render_update_strip(cx);
        root.child(self.render_tab_bar(cx))
            .children(strip)
            .child(div().flex().flex_1().min_h(px(0.)).child(content))
            .child(self.activity.clone())
            .child(self.palette.clone())
            .children(settings_overlay)
            .children(self.render_tab_menu(cx))
            .child(self.render_drop_overlay(cx))
            .child(self.shortcuts.clone())
            .children(about)
    }
}
