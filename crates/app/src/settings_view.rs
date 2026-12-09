//! The Settings panel (`Ctrl+,`): a modal over the window. It edits a copy of
//! [`AppSettings`] and reports every change; the workspace applies and saves.

use gpui::{
    App, AppContext, Context, Div, ElementId, Entity, EventEmitter, FocusHandle, Focusable, Global,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, deferred, div, px,
};
use tokens::{
    DIALOG, RADIUS_LG, Rgba, SPACE_3, SPACE_4, SPACE_6, SPACE_8, TEXT_BODY, TEXT_BODY_MEDIUM,
    TEXT_SMALL,
};
use ui::convert::{hsla, shadows};
use ui::{
    Button, CheckState, Checkbox, EditorEvent, IconName, SectionLabel, Segmented, TextEditor,
    TextStyleExt, ThemeExt,
};

use crate::forge_accounts::{AccountsEvent, AccountsView, open_service};
use crate::persist;
use crate::settings::{
    AUTO_FETCH_CHOICES, AppSettings, CONTEXT_CHOICES, DiffLayoutPref, FULL_CONTEXT, PullModePref,
    ThemePref,
};

/// The settings in force, kept as a GPUI global so any view can read them.
pub struct SettingsGlobal(pub AppSettings);

impl Global for SettingsGlobal {}

/// The current settings (defaults before [`SettingsGlobal`] is set).
pub fn current(cx: &App) -> AppSettings {
    cx.try_global::<SettingsGlobal>()
        .map(|global| global.0.clone())
        .unwrap_or_default()
}

pub enum SettingsEvent {
    Changed(AppSettings),
    Closed,
}

const ZOOM_STEPS: [f32; 5] = [0.85, 1.0, 1.15, 1.3, 1.5];
const DIFF_FONT_STEPS: [f32; 5] = [11.0, 12.0, 13.0, 14.0, 16.0];

fn nearest(steps: &[f32], value: f32) -> usize {
    steps
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - value).abs().total_cmp(&(b.1 - value).abs()))
        .map_or(0, |(index, _)| index)
}

fn labels(items: &[&str]) -> Vec<SharedString> {
    items.iter().map(|item| SharedString::from(*item)).collect()
}

fn context_label(lines: u32) -> SharedString {
    if lines >= FULL_CONTEXT {
        "Full".into()
    } else {
        lines.to_string().into()
    }
}

fn fetch_label(minutes: u32) -> SharedString {
    if minutes == 0 {
        "Off".into()
    } else {
        format!("{minutes} min").into()
    }
}

/// Reveals the app data folder in the platform file manager.
fn open_data_folder() {
    let Some(dir) = persist::data_dir() else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(program).arg(dir).spawn();
}

pub struct SettingsView {
    settings: AppSettings,
    git_path: Entity<TextEditor>,
    editor: Entity<TextEditor>,
    terminal: Entity<TextEditor>,
    accounts: Option<(Entity<AccountsView>, Subscription)>,
    focus: FocusHandle,
    _subs: Vec<Subscription>,
}

impl EventEmitter<SettingsEvent> for SettingsView {}

impl Focusable for SettingsView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SettingsView {
    pub fn new(settings: AppSettings, cx: &mut Context<Self>) -> Self {
        let field = |placeholder: &'static str, text: String, cx: &mut Context<Self>| {
            cx.new(|cx| {
                let mut editor = TextEditor::new(placeholder, 1, cx).single_line();
                editor.set_text(&text, cx);
                editor
            })
        };
        let git_path = field(
            "Automatic (git on PATH)",
            settings.custom_git_path.clone().unwrap_or_default(),
            cx,
        );
        let editor = field(
            "Automatic (e.g. code, cursor, zed)",
            settings.external_editor.clone(),
            cx,
        );
        let terminal = field(
            "Default (Windows Terminal / PowerShell)",
            settings.external_terminal.clone(),
            cx,
        );
        let subs = vec![
            cx.subscribe(&git_path, |this, editor, event: &EditorEvent, cx| {
                if matches!(event, EditorEvent::Changed) {
                    let text = editor.read(cx).text().to_owned();
                    this.change(cx, |s| s.custom_git_path = Some(text));
                }
            }),
            cx.subscribe(&editor, |this, editor, event: &EditorEvent, cx| {
                if matches!(event, EditorEvent::Changed) {
                    let text = editor.read(cx).text().to_owned();
                    this.change(cx, |s| s.external_editor = text);
                }
            }),
            cx.subscribe(&terminal, |this, editor, event: &EditorEvent, cx| {
                if matches!(event, EditorEvent::Changed) {
                    let text = editor.read(cx).text().to_owned();
                    this.change(cx, |s| s.external_terminal = text);
                }
            }),
        ];
        Self {
            settings,
            git_path,
            editor,
            terminal,
            accounts: None,
            focus: cx.focus_handle(),
            _subs: subs,
        }
    }

    /// Applies `edit`, then reports the normalized result when it differs.
    fn change(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut AppSettings)) {
        let mut next = self.settings.clone();
        edit(&mut next);
        let next = next.normalized();
        if next != self.settings {
            self.settings = next.clone();
            cx.emit(SettingsEvent::Changed(next));
            cx.notify();
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        cx.emit(SettingsEvent::Closed);
    }

    fn open_accounts(&mut self, cx: &mut Context<Self>) {
        let Ok(service) = open_service() else { return };
        let view = cx.new(|cx| AccountsView::new(service, cx));
        let subscription = cx.subscribe(&view, |this, _, event: &AccountsEvent, cx| {
            if matches!(event, AccountsEvent::Closed) {
                // Dropping the screen also stops a sign-in still running.
                this.accounts = None;
                cx.notify();
            }
        });
        self.accounts = Some((view, subscription));
        cx.notify();
    }

    fn section(&self, title: &str, rows: Vec<Div>, cx: &Context<Self>) -> Div {
        let p = cx.palette();
        div()
            .flex()
            .flex_col()
            .gap(px(SPACE_3))
            .pb(px(SPACE_4))
            .border_b_1()
            .border_color(hsla(p.line))
            .child(SectionLabel::new(title))
            .children(rows)
    }

    fn row(
        &self,
        label: &str,
        hint: Option<&str>,
        control: impl IntoElement,
        cx: &Context<Self>,
    ) -> Div {
        let p = cx.palette();
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(SPACE_4))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .child(
                        div()
                            .text_style(&TEXT_BODY_MEDIUM, cx)
                            .text_color(hsla(p.ink))
                            .child(label.to_owned()),
                    )
                    .children(hint.map(|hint| {
                        div()
                            .text_style(&TEXT_SMALL, cx)
                            .text_color(hsla(p.ink_muted))
                            .child(hint.to_owned())
                    })),
            )
            .child(div().flex_none().child(control))
    }

    fn text_field(&self, editor: &Entity<TextEditor>) -> Div {
        div().w(px(DIALOG * 0.5)).child(editor.clone())
    }

    fn toggle(
        &self,
        id: &'static str,
        on: bool,
        cx: &mut Context<Self>,
        edit: fn(&mut AppSettings, bool),
    ) -> Checkbox {
        let this = cx.entity();
        Checkbox::new(
            id,
            if on {
                CheckState::Checked
            } else {
                CheckState::Unchecked
            },
        )
        .on_click(move |_, _, cx| {
            this.update(cx, |view, cx| view.change(cx, |s| edit(s, !on)));
        })
    }

    fn render_body(&mut self, cx: &mut Context<Self>) -> Div {
        let s = self.settings.clone();
        let this = cx.entity();

        let theme = {
            let this = this.clone();
            Segmented::new(
                "settings-theme",
                labels(&["System", "Light", "Dark"]),
                match s.theme {
                    ThemePref::System => 0,
                    ThemePref::Light => 1,
                    ThemePref::Dark => 2,
                },
                move |index, _, cx| {
                    this.update(cx, |view, cx| {
                        view.change(cx, |s| {
                            s.theme =
                                [ThemePref::System, ThemePref::Light, ThemePref::Dark][index.min(2)]
                        })
                    });
                },
            )
        };
        let zoom = {
            let this = this.clone();
            Segmented::new(
                "settings-zoom",
                labels(&["85%", "100%", "115%", "130%", "150%"]),
                nearest(&ZOOM_STEPS, s.ui_zoom),
                move |index, _, cx| {
                    this.update(cx, |view, cx| {
                        view.change(cx, |s| s.ui_zoom = ZOOM_STEPS[index.min(4)])
                    });
                },
            )
        };
        let diff_font = {
            let this = this.clone();
            Segmented::new(
                "settings-diff-font",
                labels(&["11", "12", "13", "14", "16"]),
                nearest(&DIFF_FONT_STEPS, s.diff_font_size),
                move |index, _, cx| {
                    this.update(cx, |view, cx| {
                        view.change(cx, |s| s.diff_font_size = DIFF_FONT_STEPS[index.min(4)])
                    });
                },
            )
        };
        let layout = {
            let this = this.clone();
            Segmented::new(
                "settings-layout",
                labels(&["Split", "Unified"]),
                usize::from(s.default_diff_layout == DiffLayoutPref::Unified),
                move |index, _, cx| {
                    this.update(cx, |view, cx| {
                        view.change(cx, |s| {
                            s.default_diff_layout = if index == 0 {
                                DiffLayoutPref::Split
                            } else {
                                DiffLayoutPref::Unified
                            }
                        })
                    });
                },
            )
        };
        let context = {
            let this = this.clone();
            Segmented::new(
                "settings-context",
                CONTEXT_CHOICES.iter().map(|n| context_label(*n)).collect(),
                CONTEXT_CHOICES
                    .iter()
                    .position(|n| *n == s.diff_context_lines)
                    .unwrap_or(0),
                move |index, _, cx| {
                    this.update(cx, |view, cx| {
                        view.change(cx, |s| s.diff_context_lines = CONTEXT_CHOICES[index.min(3)])
                    });
                },
            )
        };
        let pull = {
            let this = this.clone();
            Segmented::new(
                "settings-pull",
                labels(&["Merge", "Rebase"]),
                usize::from(s.default_pull_mode == PullModePref::Rebase),
                move |index, _, cx| {
                    this.update(cx, |view, cx| {
                        view.change(cx, |s| {
                            s.default_pull_mode = if index == 0 {
                                PullModePref::Merge
                            } else {
                                PullModePref::Rebase
                            }
                        })
                    });
                },
            )
        };
        let fetch = {
            let this = this.clone();
            Segmented::new(
                "settings-fetch",
                AUTO_FETCH_CHOICES.iter().map(|m| fetch_label(*m)).collect(),
                AUTO_FETCH_CHOICES
                    .iter()
                    .position(|m| *m == s.auto_fetch_minutes)
                    .unwrap_or(0),
                move |index, _, cx| {
                    this.update(cx, |view, cx| {
                        view.change(cx, |s| {
                            s.auto_fetch_minutes = AUTO_FETCH_CHOICES[index.min(3)]
                        })
                    });
                },
            )
        };

        let wrap = self.toggle("settings-wrap", s.diff_word_wrap, cx, |s, v| {
            s.diff_word_wrap = v
        });
        let whitespace = self.toggle("settings-ws", s.diff_ignore_whitespace, cx, |s, v| {
            s.diff_ignore_whitespace = v
        });
        let stash = self.toggle("settings-stash", s.auto_stash_pull, cx, |s, v| {
            s.auto_stash_pull = v
        });
        let updates = self.toggle(
            "settings-updates",
            s.check_updates_on_startup,
            cx,
            |s, v| s.check_updates_on_startup = v,
        );

        let accounts_button = {
            let this = this.clone();
            Button::new("settings-accounts", "Forge accounts…")
                .icon(IconName::Cloud)
                .on_click(move |_, _, cx| this.update(cx, |view, cx| view.open_accounts(cx)))
        };
        let data_button = Button::new("settings-data", "Open data folder")
            .icon(IconName::Worktree)
            .on_click(|_, _, _| open_data_folder());

        div()
            .flex()
            .flex_col()
            .gap(px(SPACE_4))
            .child(self.section(
                "Appearance",
                vec![
                    self.row("Theme", Some("System follows the OS"), theme, cx),
                    self.row("UI zoom", None, zoom, cx),
                ],
                cx,
            ))
            .child(self.section(
                "Diff",
                vec![
                    self.row("Font size", None, diff_font, cx),
                    self.row("Default layout", None, layout, cx),
                    self.row("Word wrap", None, wrap, cx),
                    self.row("Ignore whitespace", None, whitespace, cx),
                    self.row("Context lines", None, context, cx),
                ],
                cx,
            ))
            .child(self.section(
                "Git",
                vec![
                    self.row("Default pull", None, pull, cx),
                    self.row("Auto-stash on pull", None, stash, cx),
                    self.row(
                        "Git executable",
                        Some("Empty uses the git found on PATH"),
                        self.text_field(&self.git_path),
                        cx,
                    ),
                    self.row("Background fetch", None, fetch, cx),
                ],
                cx,
            ))
            .child(self.section(
                "External tools",
                vec![
                    self.row("Editor command", None, self.text_field(&self.editor), cx),
                    self.row(
                        "Terminal command",
                        None,
                        self.text_field(&self.terminal),
                        cx,
                    ),
                ],
                cx,
            ))
            .child(self.section(
                "Accounts",
                vec![self.row(
                    "GitHub / GitLab",
                    Some("Connect accounts to browse and clone"),
                    accounts_button,
                    cx,
                )],
                cx,
            ))
            .child(self.section(
                "Updates & data",
                vec![
                    self.row("Check for updates on startup", None, updates, cx),
                    self.row("Application data", None, data_button, cx),
                ],
                cx,
            ))
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let backdrop_close = cx.entity();
        let key_entity = cx.entity();
        let close_entity = cx.entity();

        let content = if let Some((accounts, _)) = &self.accounts {
            div().child(accounts.clone())
        } else {
            let body = self.render_body(cx);
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(SPACE_6))
                        .py(px(SPACE_3))
                        .border_b_1()
                        .border_color(hsla(p.line))
                        .child(
                            div()
                                .text_style(&TEXT_BODY, cx)
                                .text_color(hsla(p.ink))
                                .child("Settings"),
                        )
                        .child(
                            Button::new("settings-close", "Close")
                                .ghost()
                                .compact()
                                .shortcut("Esc")
                                .on_click(move |_, _, cx| {
                                    close_entity.update(cx, |view, cx| view.close(cx))
                                }),
                        ),
                )
                .child(
                    div()
                        .id("settings-scroll")
                        .max_h(px(SPACE_8 * 11.0))
                        .overflow_y_scroll()
                        .p(px(SPACE_6))
                        .child(body),
                )
        };

        let card = div()
            .id(ElementId::from("settings-card"))
            .occlude()
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .w(px(DIALOG * 1.5))
            .bg(hsla(p.bg_panel))
            .border_1()
            .border_color(hsla(p.line))
            .rounded(px(RADIUS_LG))
            .shadow(shadows(p.shadow_overlay))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_key_down(move |event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    key_entity.update(cx, |this, cx| {
                        if this.accounts.is_some() {
                            this.accounts = None;
                            cx.notify();
                        } else {
                            this.close(cx);
                        }
                    });
                }
            })
            .child(content);

        deferred(
            div()
                .id("settings-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .justify_center()
                .items_start()
                .pt(px(SPACE_8))
                .bg(hsla(Rgba::new(0, 0, 0, 0.45)))
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    backdrop_close.update(cx, |this, cx| this.close(cx));
                })
                .child(card),
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_picks_the_closest_step() {
        assert_eq!(nearest(&ZOOM_STEPS, 1.0), 1);
        assert_eq!(nearest(&ZOOM_STEPS, 1.45), 4);
        assert_eq!(nearest(&DIFF_FONT_STEPS, 13.2), 2);
    }

    #[test]
    fn labels_read_naturally() {
        assert_eq!(context_label(FULL_CONTEXT).as_ref(), "Full");
        assert_eq!(fetch_label(0).as_ref(), "Off");
        assert_eq!(fetch_label(5).as_ref(), "5 min");
    }
}
