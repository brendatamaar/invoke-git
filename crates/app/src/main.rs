//! Invoke Git: the binary. It wires the `ui`, `core` and `shell` crates.

#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

mod about_view;
mod activity_view;
mod auth_prompt;
mod branch_panel;
mod clone_view;
mod command_palette;
mod commit_box;
mod commit_pane;
mod commit_search;
mod conflict;
mod conflict_view;
mod diagnostics;
mod diff_load;
mod discard;
mod file_actions;
mod file_filter;
mod file_insights;
mod file_menu;
mod forge_accounts;
mod history_view;
mod linger;
mod nav_history;
mod notes_db;
mod notice;
mod paths;
mod persist;
mod pr_view;
mod rebase_view;
mod reflog_pane;
mod repo_picker;
mod repo_settings;
mod repo_view;
mod review;
mod review_view;
mod session;
mod settings;
mod settings_view;
mod setup;
mod shortcuts_view;
mod staging;
mod sync;
mod sync_view;
mod tabs;
mod workspace;

use gpui::{
    App, Bounds, KeyBinding, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size,
};

use workspace::{
    CloseTab, DismissOverlay, FocusNext, FocusPrev, InitRepository, JumpToHead, NavBack,
    NavForward, NewTab, NextTab, OpenPalette, OpenRepository, OpenSettings, PreviousTab, PushNow,
    Refresh, ToggleSearch, ToggleShortcuts, ToggleSidebar, UndoLast, Workspace, ZoomIn, ZoomOut,
    ZoomReset,
};

fn main() {
    diagnostics::install_panic_hook();
    gpui_platform::application().run(|cx: &mut App| {
        ui::init(cx);
        ui::bind_editor_keys(cx);
        // Reads honour the user's git config like git does, so Git for
        // Windows' `core.autocrlf=true` gives the same status and diffs.
        shell::use_user_config(true);
        // Saved preferences apply before the first window renders.
        let saved_settings = settings::load();
        let os_dark = matches!(
            cx.window_appearance(),
            gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark
        );
        ui::set_theme(settings::resolve_theme(saved_settings.theme, os_dark), cx);
        ui::set_zoom(saved_settings.ui_zoom, cx);
        cx.set_global(settings_view::SettingsGlobal(saved_settings));
        cx.bind_keys([
            KeyBinding::new("ctrl-p", OpenSettings, None),
            KeyBinding::new("ctrl-shift-p", PushNow, None),
            KeyBinding::new("ctrl-o", OpenRepository, None),
            KeyBinding::new("ctrl-shift-o", InitRepository, None),
            KeyBinding::new("ctrl-t", NewTab, None),
            KeyBinding::new("ctrl-w", CloseTab, None),
            KeyBinding::new("ctrl-k", OpenPalette, None),
            KeyBinding::new("ctrl-f", ToggleSearch, None),
            KeyBinding::new("ctrl-h", JumpToHead, None),
            KeyBinding::new("ctrl-b", ToggleSidebar, None),
            KeyBinding::new("f5", Refresh, None),
            KeyBinding::new("alt-left", NavBack, None),
            KeyBinding::new("alt-right", NavForward, None),
            KeyBinding::new("ctrl-/", ToggleShortcuts, None),
            KeyBinding::new("escape", DismissOverlay, None),
            KeyBinding::new("ctrl-=", ZoomIn, None),
            KeyBinding::new("ctrl-+", ZoomIn, None),
            KeyBinding::new("ctrl--", ZoomOut, None),
            KeyBinding::new("ctrl-0", ZoomReset, None),
            // Text fields bind ctrl-z in their own context, which wins while
            // one is focused, so this only undoes the last Git operation.
            KeyBinding::new("ctrl-z", UndoLast, None),
            KeyBinding::new("ctrl-tab", NextTab, None),
            KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
            KeyBinding::new("tab", FocusNext, None),
            KeyBinding::new("shift-tab", FocusPrev, None),
        ]);
        let bounds = Bounds::centered(None, size(px(1400.), px(900.)), cx);
        let restore = persist::load();
        // `invoke-git <folder>...` opens those folders too.
        let open: Vec<std::path::PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Maximized(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Invoke Git".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |window, cx| {
                let workspace = cx.new(|cx| Workspace::new(restore, open, cx));
                Workspace::register_actions(&workspace, cx);
                workspace.read(cx).focus.clone().focus(window, cx);
                workspace
            },
        )
        .expect("open the Invoke Git window");
        cx.activate(true);
    });
}
