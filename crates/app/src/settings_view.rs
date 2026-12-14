//! The Settings panel (`Ctrl+P`): a centered two-pane modal with Settings
//! Groups on the left and the active group's controls on the right. It edits a
//! copy of [`AppSettings`] and reports every change; the workspace applies and
//! saves.

use gpui::{
    App, AppContext, Context, Div, ElementId, Entity, EventEmitter, FocusHandle, Focusable, Global,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, deferred, div, px,
};
use invoke_core::ReviewBeforePush;
use tokens::{
    DIALOG, RADIUS_LG, RADIUS_MD, ROW_LIST, Rgba, SIDEBAR, SPACE_1, SPACE_2, SPACE_3, SPACE_4,
    SPACE_6, SPACE_8, TEXT_BODY, TEXT_BODY_MEDIUM, TEXT_SMALL,
};
use ui::convert::{hsla, shadows};
use ui::{
    Button, CheckState, Checkbox, EditorEvent, Icon, IconName, Segmented, TextEditor, TextStyleExt,
    ThemeExt,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsGroup {
    Appearance,
    Diff,
    Git,
    ExternalTools,
    Accounts,
    UpdatesAndData,
}

impl SettingsGroup {
    const ALL: [Self; 6] = [
        Self::Appearance,
        Self::Diff,
        Self::Git,
        Self::ExternalTools,
        Self::Accounts,
        Self::UpdatesAndData,
    ];

    fn id(self) -> &'static str {
        match self {
            Self::Appearance => "settings-nav-appearance",
            Self::Diff => "settings-nav-diff",
            Self::Git => "settings-nav-git",
            Self::ExternalTools => "settings-nav-tools",
            Self::Accounts => "settings-nav-accounts",
            Self::UpdatesAndData => "settings-nav-updates",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Diff => "Diff",
            Self::Git => "Git",
            Self::ExternalTools => "External tools",
            Self::Accounts => "Accounts",
            Self::UpdatesAndData => "Updates & data",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Appearance => "Theme and interface scaling",
            Self::Diff => "Default diff viewer typography, layout, and whitespace",
            Self::Git => "Pull and push behaviour, executable path, and background fetch",
            Self::ExternalTools => "Editor and terminal launched from context menus",
            Self::Accounts => "Optional GitHub and GitLab connections",
            Self::UpdatesAndData => "Release alerts and local application storage",
        }
    }

    fn icon(self) -> IconName {
        match self {
            Self::Appearance => IconName::Sun,
            Self::Diff => IconName::Lines,
            Self::Git => IconName::Branch,
            Self::ExternalTools => IconName::Gear,
            Self::Accounts => IconName::Cloud,
            Self::UpdatesAndData => IconName::Refresh,
        }
    }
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
    saved: AppSettings,
    settings: AppSettings,
    group: SettingsGroup,
    protected_branches: Entity<TextEditor>,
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
        let protected_branches = field("main, release/*", settings.protected_branches.clone(), cx);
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
            cx.subscribe(
                &protected_branches,
                |this, editor, event: &EditorEvent, cx| {
                    if matches!(event, EditorEvent::Changed) {
                        let text = editor.read(cx).text().to_owned();
                        this.change(cx, |s| s.protected_branches = text);
                    }
                },
            ),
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
        let saved = settings.normalized();
        Self {
            settings: saved.clone(),
            saved,
            group: SettingsGroup::Appearance,
            protected_branches,
            git_path,
            editor,
            terminal,
            accounts: None,
            focus: cx.focus_handle(),
            _subs: subs,
        }
    }

    fn is_dirty(&self) -> bool {
        self.settings != self.saved
    }

    /// Applies `edit` to the draft copy; changes are persisted when Save is clicked.
    fn change(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut AppSettings)) {
        let mut next = self.settings.clone();
        edit(&mut next);
        let next = next.normalized();
        if next != self.settings {
            self.settings = next;
            cx.notify();
        }
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if self.is_dirty() {
            self.saved = self.settings.clone();
            cx.emit(SettingsEvent::Changed(self.settings.clone()));
        }
        cx.emit(SettingsEvent::Closed);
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
            .py(px(SPACE_3))
            .border_b_1()
            .border_color(hsla(p.line))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .gap(px(SPACE_1 / 2.0))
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
        div().w(px(DIALOG * 0.52)).child(editor.clone())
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

    fn render_sidebar(&self, cx: &Context<Self>) -> Div {
        let p = cx.palette();
        let this = cx.entity();
        let hover_bg = hsla(p.bg_hover);
        let hover_ink = hsla(p.ink);

        let mut nav = div()
            .flex()
            .flex_col()
            .gap(px(SPACE_1))
            .px(px(SPACE_3))
            .py(px(SPACE_3));

        for group in SettingsGroup::ALL {
            let active = self.group == group;
            let this = this.clone();
            let mut item = div()
                .id(group.id())
                .role(Role::Tab)
                .aria_selected(active)
                .flex()
                .items_center()
                .gap(px(SPACE_2))
                .h(px(ROW_LIST))
                .px(px(SPACE_3))
                .rounded(px(RADIUS_MD))
                .cursor_pointer()
                .text_style(&TEXT_BODY_MEDIUM, cx)
                .text_color(hsla(if active { p.accent } else { p.ink_muted }))
                .child(Icon::new(group.icon()).color(if active { p.accent } else { p.ink_muted }))
                .child(group.label())
                .on_click(move |_, _, cx| {
                    this.update(cx, |view, cx| {
                        view.group = group;
                        cx.notify();
                    });
                });
            item = if active {
                item.bg(hsla(p.accent_soft))
            } else {
                item.hover(move |s| s.bg(hover_bg).text_color(hover_ink))
            };
            nav = nav.child(item);
        }

        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(SIDEBAR - SPACE_4))
            .bg(hsla(p.bg_app))
            .border_r_1()
            .border_color(hsla(p.line))
            .child(
                div()
                    .px(px(SPACE_4))
                    .py(px(SPACE_4))
                    .border_b_1()
                    .border_color(hsla(p.line))
                    .text_style(&TEXT_BODY, cx)
                    .text_color(hsla(p.ink))
                    .child("Settings"),
            )
            .child(nav)
    }

    fn render_group_body(&mut self, cx: &mut Context<Self>) -> Div {
        let s = self.settings.clone();
        let this = cx.entity();

        let rows: Vec<Div> = match self.group {
            SettingsGroup::Appearance => {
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
                                    s.theme = [ThemePref::System, ThemePref::Light, ThemePref::Dark]
                                        [index.min(2)]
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
                vec![
                    self.row("Theme", Some("System follows the OS"), theme, cx),
                    self.row(
                        "UI zoom",
                        Some("Also adjustable with Ctrl+=, Ctrl+-, and Ctrl+0"),
                        zoom,
                        cx,
                    ),
                ]
            }
            SettingsGroup::Diff => {
                let diff_font = {
                    let this = this.clone();
                    Segmented::new(
                        "settings-diff-font",
                        labels(&["11", "12", "13", "14", "16"]),
                        nearest(&DIFF_FONT_STEPS, s.diff_font_size),
                        move |index, _, cx| {
                            this.update(cx, |view, cx| {
                                view.change(cx, |s| {
                                    s.diff_font_size = DIFF_FONT_STEPS[index.min(4)]
                                })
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
                                view.change(cx, |s| {
                                    s.diff_context_lines = CONTEXT_CHOICES[index.min(3)]
                                })
                            });
                        },
                    )
                };
                let wrap = self.toggle("settings-wrap", s.diff_word_wrap, cx, |s, v| {
                    s.diff_word_wrap = v
                });
                let whitespace =
                    self.toggle("settings-ws", s.diff_ignore_whitespace, cx, |s, v| {
                        s.diff_ignore_whitespace = v
                    });
                vec![
                    self.row("Font size", Some("Code font size in pixels"), diff_font, cx),
                    self.row("Default layout", None, layout, cx),
                    self.row("Word wrap", None, wrap, cx),
                    self.row("Ignore whitespace", None, whitespace, cx),
                    self.row("Context lines", None, context, cx),
                ]
            }
            SettingsGroup::Git => {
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
                let review_before_push = {
                    let this = this.clone();
                    Segmented::new(
                        "settings-review-before-push",
                        labels(&["Always", "Smart", "Required only"]),
                        match s.review_before_push {
                            ReviewBeforePush::Always => 0,
                            ReviewBeforePush::Smart => 1,
                            ReviewBeforePush::OnlyWhenRequired => 2,
                        },
                        move |index, _, cx| {
                            this.update(cx, |view, cx| {
                                view.change(cx, |s| {
                                    s.review_before_push = [
                                        ReviewBeforePush::Always,
                                        ReviewBeforePush::Smart,
                                        ReviewBeforePush::OnlyWhenRequired,
                                    ][index.min(2)]
                                })
                            });
                        },
                    )
                };
                let stash = self.toggle("settings-stash", s.auto_stash_pull, cx, |s, v| {
                    s.auto_stash_pull = v
                });
                vec![
                    self.row("Default pull", None, pull, cx),
                    self.row(
                        "Auto-stash on pull",
                        Some("Stash dirty files before pull and pop them after"),
                        stash,
                        cx,
                    ),
                    self.row(
                        "Review before push",
                        Some("Smart skips review for small pushes to non-protected branches; force pushes, open to-dos, and protected branches always require review"),
                        review_before_push,
                        cx,
                    ),
                    self.row(
                        "Protected branches",
                        Some("Comma-separated names or prefix/* patterns that always require review"),
                        self.text_field(&self.protected_branches),
                        cx,
                    ),
                    self.row(
                        "Git executable",
                        Some("Empty uses the git found on PATH"),
                        self.text_field(&self.git_path),
                        cx,
                    ),
                    self.row(
                        "Background fetch",
                        Some("Periodically fetch open repositories"),
                        fetch,
                        cx,
                    ),
                ]
            }
            SettingsGroup::ExternalTools => vec![
                self.row(
                    "Editor command",
                    Some("Used by Open in External Editor"),
                    self.text_field(&self.editor),
                    cx,
                ),
                self.row(
                    "Terminal command",
                    Some("Used by Open in Terminal"),
                    self.text_field(&self.terminal),
                    cx,
                ),
            ],
            SettingsGroup::Accounts => {
                let accounts_button = {
                    let this = this.clone();
                    Button::new("settings-accounts", "Forge accounts…")
                        .icon(IconName::Cloud)
                        .on_click(move |_, _, cx| {
                            this.update(cx, |view, cx| view.open_accounts(cx))
                        })
                };
                vec![self.row(
                    "GitHub / GitLab",
                    Some("Connect accounts to browse repos and manage PRs / MRs"),
                    accounts_button,
                    cx,
                )]
            }
            SettingsGroup::UpdatesAndData => {
                let updates = self.toggle(
                    "settings-updates",
                    s.check_updates_on_startup,
                    cx,
                    |s, v| s.check_updates_on_startup = v,
                );
                let data_button = Button::new("settings-data", "Open data folder")
                    .icon(IconName::Worktree)
                    .on_click(|_, _, _| open_data_folder());
                vec![
                    self.row(
                        "Check for updates on startup",
                        Some("Passive GitHub Releases check, no telemetry"),
                        updates,
                        cx,
                    ),
                    self.row(
                        "Application data",
                        Some("Settings, notes database, and crash logs"),
                        data_button,
                        cx,
                    ),
                ]
            }
        };

        div().flex().flex_col().children(rows)
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let backdrop_close = cx.entity();
        let key_entity = cx.entity();
        let close_entity = cx.entity();
        let cancel_entity = cx.entity();
        let save_entity = cx.entity();
        let dirty = self.is_dirty();

        let content = if let Some((accounts, _)) = &self.accounts {
            div().flex_1().min_h(px(0.)).child(accounts.clone())
        } else {
            let sidebar = self.render_sidebar(cx);
            let body = self.render_group_body(cx);
            let active_group = self.group;

            let right_pane = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .min_h(px(0.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(SPACE_6))
                        .py(px(SPACE_4))
                        .border_b_1()
                        .border_color(hsla(p.line))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(SPACE_1 / 2.0))
                                .child(
                                    div()
                                        .text_style(&TEXT_BODY, cx)
                                        .text_color(hsla(p.ink))
                                        .child(active_group.label()),
                                )
                                .child(
                                    div()
                                        .text_style(&TEXT_SMALL, cx)
                                        .text_color(hsla(p.ink_muted))
                                        .child(active_group.description()),
                                ),
                        )
                        .child(
                            Button::new("settings-close", "")
                                .icon(IconName::Close)
                                .ghost()
                                .square()
                                .tooltip("Close (Esc)")
                                .on_click(move |_, _, cx| {
                                    close_entity.update(cx, |view, cx| view.close(cx))
                                }),
                        ),
                )
                .child(
                    div()
                        .id("settings-scroll")
                        .flex_1()
                        .min_h(px(0.))
                        .overflow_y_scroll()
                        .px(px(SPACE_6))
                        .py(px(SPACE_3))
                        .child(body),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(SPACE_6))
                        .py(px(SPACE_3))
                        .border_t_1()
                        .border_color(hsla(p.line))
                        .child(
                            div()
                                .text_style(&TEXT_SMALL, cx)
                                .text_color(hsla(p.ink_muted))
                                .child(if dirty { "Unsaved changes" } else { "" }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(SPACE_2))
                                .child(Button::new("settings-cancel", "Cancel").ghost().on_click(
                                    move |_, _, cx| {
                                        cancel_entity.update(cx, |view, cx| view.close(cx))
                                    },
                                ))
                                .child(
                                    Button::new("settings-save", "Save")
                                        .primary()
                                        .disabled(!dirty)
                                        .on_click(move |_, _, cx| {
                                            save_entity.update(cx, |view, cx| view.save(cx))
                                        }),
                                ),
                        ),
                );

            div()
                .flex()
                .flex_1()
                .min_h(px(0.))
                .child(sidebar)
                .child(right_pane)
        };

        let card = div()
            .id(ElementId::from("settings-card"))
            .occlude()
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .w(px(DIALOG * 1.65))
            .h(px(SPACE_8 * 15.5))
            .overflow_hidden()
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
                .items_center()
                .p(px(SPACE_6))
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

    #[test]
    fn every_settings_group_has_non_empty_metadata() {
        for group in SettingsGroup::ALL {
            assert!(!group.id().is_empty());
            assert!(!group.label().is_empty());
            assert!(!group.description().is_empty());
        }
    }
}
