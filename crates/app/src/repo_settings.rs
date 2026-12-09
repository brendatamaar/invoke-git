//! B7: the "Repo" menu in the repo header: identity (`user.name` /
//! `user.email`, local with the global value as the fallback), open the
//! repo on its forge, and quick tools (terminal, file manager, edit
//! `.gitignore` / `.git/config`, fetch all and prune). It only renders and
//! sends work to `shell::quick`; the launch commands are built by pure
//! helpers below.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use gpui::{
    AnchoredPositionMode, AppContext, Context, Entity, EventEmitter, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, Styled, Subscription, Window,
    anchored, deferred, div, point, px,
};
use invoke_core::{forge_web_url, normalize_identity};
use shell::quick::{Identity, IdentityKey, RemoteInfo};
use tokens::{DIALOG, RADIUS_LG, Rgba, SPACE_2, SPACE_4, SPACE_6, TEXT_SMALL, TEXT_TITLE};
use ui::convert::{hsla, shadows};
use ui::{Button, EditorEvent, IconName, TextEditor, TextStyleExt, ThemeExt};

use crate::session::RepoSession;
use crate::settings_view;

/// A process to start: program, arguments and working directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
}

/// Splits a setting such as `code --wait` or `"C:\Program Files\x.exe" -n`
/// into program and arguments. Double quotes group; no escapes.
pub fn split_command(text: &str) -> Option<(String, Vec<String>)> {
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut started = false;
    for c in text.chars() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
                started = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if started {
                    parts.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            c => {
                current.push(c);
                started = true;
            }
        }
    }
    if started {
        parts.push(current);
    }
    let mut parts = parts.into_iter();
    let program = parts.next().filter(|p| !p.is_empty())?;
    Some((program, parts.collect()))
}

/// The terminal to open in `dir`: the configured command, else a platform
/// fallback (Windows: a new `cmd` console).
pub fn terminal_launch(setting: &str, dir: &Path, windows: bool) -> Launch {
    if let Some((program, args)) = split_command(setting) {
        return Launch {
            program,
            args,
            cwd: Some(dir.to_owned()),
        };
    }
    if windows {
        Launch {
            program: "cmd.exe".into(),
            args: vec!["/C".into(), "start".into(), "".into(), "cmd.exe".into()],
            cwd: Some(dir.to_owned()),
        }
    } else if cfg!(target_os = "macos") {
        Launch {
            program: "open".into(),
            args: vec!["-a".into(), "Terminal".into(), dir.display().to_string()],
            cwd: None,
        }
    } else {
        Launch {
            program: "x-terminal-emulator".into(),
            args: Vec::new(),
            cwd: Some(dir.to_owned()),
        }
    }
}

/// The editor opening `file`: the configured command with the file as the
/// last argument, else Notepad on Windows or the system opener.
pub fn editor_launch(setting: &str, file: &Path, windows: bool) -> Launch {
    let (program, mut args) = split_command(setting).unwrap_or_else(|| {
        if windows {
            ("notepad.exe".into(), Vec::new())
        } else if cfg!(target_os = "macos") {
            ("open".into(), vec!["-t".into()])
        } else {
            ("xdg-open".into(), Vec::new())
        }
    });
    args.push(file.display().to_string());
    Launch {
        program,
        args,
        cwd: file.parent().map(Path::to_owned),
    }
}

/// Starts `launch` without waiting for it.
pub fn spawn(launch: &Launch) -> Result<(), String> {
    let mut command = Command::new(&launch.program);
    command
        .args(&launch.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(cwd) = &launch.cwd {
        command.current_dir(cwd);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("could not start {}: {error}", launch.program))
}

/// The web page of the repo: `origin` first, else the first remote that is
/// on a known forge.
pub fn forge_page(remotes: &[RemoteInfo]) -> Option<String> {
    remotes
        .iter()
        .find(|r| r.name == "origin")
        .into_iter()
        .chain(remotes.iter())
        .find_map(|r| forge_web_url(&r.url))
}

/// What the identity dialog shows under the fields.
pub fn fallback_text(identity: &Identity) -> String {
    let show = |value: &Option<String>| value.clone().unwrap_or_else(|| "not set".into());
    format!(
        "Global: {} <{}>. An empty field uses the global value.",
        show(&identity.global_name),
        show(&identity.global_email)
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Dialog {
    Identity,
    Status { text: String, error: bool },
}

pub struct RepoMenu {
    session: Entity<RepoSession>,
    open: bool,
    dialog: Option<Dialog>,
    name: Entity<TextEditor>,
    email: Entity<TextEditor>,
    /// What was last read, so a save can refuse when disk moved.
    identity: Identity,
    remotes: Vec<RemoteInfo>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<()> for RepoMenu {}

impl RepoMenu {
    pub fn new(session: Entity<RepoSession>, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| TextEditor::new("user.name", 1, cx).single_line());
        let email = cx.new(|cx| TextEditor::new("user.email", 1, cx).single_line());
        let subscriptions = [&name, &email]
            .into_iter()
            .map(|field| {
                cx.subscribe(field, |this, _, event: &EditorEvent, cx| match event {
                    EditorEvent::Changed => cx.notify(),
                    EditorEvent::Submit => this.save_identity(cx),
                })
            })
            .collect();
        Self {
            session,
            open: false,
            dialog: None,
            name,
            email,
            identity: Identity::default(),
            remotes: Vec::new(),
            _subscriptions: subscriptions,
        }
    }

    pub fn dismiss_overlay(&mut self, cx: &mut Context<Self>) -> bool {
        if self.dialog.take().is_some() {
            cx.notify();
            return true;
        }
        if self.open {
            self.open = false;
            cx.notify();
            return true;
        }
        false
    }

    fn workdir(&self, cx: &Context<Self>) -> PathBuf {
        self.session.read(cx).discovered.paths.workdir.clone()
    }

    fn git_dir(&self, cx: &Context<Self>) -> PathBuf {
        self.session.read(cx).discovered.paths.git_dir.clone()
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        self.open = !self.open;
        if self.open {
            // Read the remotes for "Open on forge" while the menu shows.
            let ops = self.session.read(cx).quick.clone();
            cx.spawn(async move |this, cx| {
                let list = cx
                    .background_executor()
                    .spawn(async move { ops.list_remotes() })
                    .await;
                this.update(cx, |this, cx| {
                    this.remotes = list.unwrap_or_default();
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }

    fn status(&mut self, text: impl Into<String>, error: bool, cx: &mut Context<Self>) {
        self.dialog = Some(Dialog::Status {
            text: text.into(),
            error,
        });
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        cx.notify();
    }

    fn open_identity(&mut self, cx: &mut Context<Self>) {
        let ops = self.session.read(cx).quick.clone();
        self.dialog = Some(Dialog::Identity);
        cx.spawn(async move |this, cx| {
            let identity = cx
                .background_executor()
                .spawn(async move { ops.read_identity() })
                .await;
            this.update(cx, |this, cx| {
                this.name.update(cx, |e, cx| {
                    e.set_text(identity.local_name.as_deref().unwrap_or(""), cx)
                });
                this.email.update(cx, |e, cx| {
                    e.set_text(identity.local_email.as_deref().unwrap_or(""), cx)
                });
                this.identity = identity;
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn save_identity(&mut self, cx: &mut Context<Self>) {
        if self.dialog != Some(Dialog::Identity) {
            return;
        }
        let (Ok(name), Ok(email)) = (
            normalize_identity(self.name.read(cx).text()),
            normalize_identity(self.email.read(cx).text()),
        ) else {
            return;
        };
        let before = self.identity.clone();
        let ops = self.session.read(cx).quick.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    ops.write_local_identity(
                        IdentityKey::Name,
                        before.local_name.as_deref(),
                        name.as_deref(),
                    )?;
                    ops.write_local_identity(
                        IdentityKey::Email,
                        before.local_email.as_deref(),
                        email.as_deref(),
                    )
                })
                .await;
            this.update(cx, |this, cx| match result {
                Ok(()) => this.status("Identity saved for this repository.", false, cx),
                Err(error) => this.status(error, true, cx),
            })
            .ok();
        })
        .detach();
    }

    fn fetch_all(&mut self, cx: &mut Context<Self>) {
        if self.session.read(cx).state.ops.running.is_some() {
            self.status(
                "Another operation is running. Try again when it finishes.",
                true,
                cx,
            );
            return;
        }
        self.status(
            "Fetching all remotes and pruning deleted branches…",
            false,
            cx,
        );
        let ops = self.session.read(cx).quick.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { ops.fetch_prune(None) })
                .await;
            this.update(cx, |this, cx| match result {
                Ok(text) if text.is_empty() => this.status("Fetched. Nothing to prune.", false, cx),
                Ok(text) => this.status(text, false, cx),
                Err(error) => this.status(error, true, cx),
            })
            .ok();
        })
        .detach();
    }

    fn launch(&mut self, launch: Launch, cx: &mut Context<Self>) {
        if let Err(error) = spawn(&launch) {
            self.status(error, true, cx);
        }
    }

    fn run(&mut self, tool: Tool, cx: &mut Context<Self>) {
        self.open = false;
        let settings = settings_view::current(cx);
        let windows = cfg!(windows);
        match tool {
            Tool::Identity => self.open_identity(cx),
            Tool::Forge => {
                if let Some(url) = forge_page(&self.remotes) {
                    cx.open_url(&url);
                }
            }
            Tool::Terminal => {
                let launch =
                    terminal_launch(&settings.external_terminal, &self.workdir(cx), windows);
                self.launch(launch, cx);
            }
            Tool::Reveal => {
                let dir = self.workdir(cx);
                if windows {
                    self.launch(
                        Launch {
                            program: "explorer.exe".into(),
                            args: vec![dir.display().to_string()],
                            cwd: None,
                        },
                        cx,
                    );
                } else {
                    cx.reveal_path(&dir);
                }
            }
            Tool::Gitignore => {
                let file = self.workdir(cx).join(".gitignore");
                if !file.exists()
                    && let Err(error) = std::fs::write(&file, "")
                {
                    self.status(format!("could not create .gitignore: {error}"), true, cx);
                    return;
                }
                self.launch(editor_launch(&settings.external_editor, &file, windows), cx);
            }
            Tool::GitConfig => {
                let file = self.git_dir(cx).join("config");
                self.launch(editor_launch(&settings.external_editor, &file, windows), cx);
            }
            Tool::FetchAll => self.fetch_all(cx),
        }
        cx.notify();
    }
}

#[derive(Clone, Copy)]
enum Tool {
    Identity,
    Forge,
    Terminal,
    Reveal,
    Gitignore,
    GitConfig,
    FetchAll,
}

impl RepoMenu {
    fn render_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let entity = cx.entity();
        let forge = forge_page(&self.remotes);
        let item = |id: &'static str, icon: IconName, label: &'static str, tool: Tool| {
            let entity = entity.clone();
            ui::MenuItem::new(id, icon, label)
                .on_click(move |_, _, cx| entity.update(cx, |this, cx| this.run(tool, cx)))
        };
        let close = cx.entity();
        let menu = ui::menu_surface("repo-menu", 220., cx)
            .absolute()
            .right(px(0.))
            .top(px(SPACE_6 + SPACE_2))
            .on_mouse_down_out(move |_, _, cx| {
                cx.stop_propagation();
                close.update(cx, |this, cx| {
                    this.open = false;
                    cx.notify();
                });
            })
            .child(ui::menu_label("REPOSITORY", cx))
            .child(item(
                "repo-identity",
                IconName::Pencil,
                "Identity (user.name / email)…",
                Tool::Identity,
            ))
            .child(
                item(
                    "repo-forge",
                    IconName::Cloud,
                    "Open repo on GitHub / GitLab",
                    Tool::Forge,
                )
                .disabled(forge.is_none()),
            )
            .child(ui::menu_label("QUICK TOOLS", cx))
            .child(item(
                "repo-terminal",
                IconName::Laptop,
                "Open in Terminal",
                Tool::Terminal,
            ))
            .child(item(
                "repo-reveal",
                IconName::Worktree,
                "Reveal in Explorer",
                Tool::Reveal,
            ))
            .child(item(
                "repo-gitignore",
                IconName::FileText,
                "Edit .gitignore",
                Tool::Gitignore,
            ))
            .child(item(
                "repo-gitconfig",
                IconName::FileText,
                "Edit .git/config",
                Tool::GitConfig,
            ))
            .child(item(
                "repo-fetch-all",
                IconName::Fetch,
                "Fetch all & prune",
                Tool::FetchAll,
            ));
        deferred(menu).with_priority(1)
    }

    fn render_dialog(
        &self,
        dialog: &Dialog,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = cx.palette();
        let (title, body) = match dialog {
            Dialog::Identity => {
                let name_ok = normalize_identity(self.name.read(cx).text()).is_ok();
                let email_ok = normalize_identity(self.email.read(cx).text()).is_ok();
                let save = cx.entity();
                let cancel = cx.entity();
                (
                    "Repository identity",
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(SPACE_2))
                        .child(self.name.clone())
                        .child(self.email.clone())
                        .child(
                            div()
                                .text_style(&TEXT_SMALL, cx)
                                .text_color(hsla(p.ink_faint))
                                .child(fallback_text(&self.identity)),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(SPACE_2))
                                .child(
                                    Button::new("identity-save", "Save")
                                        .primary()
                                        .disabled(!name_ok || !email_ok)
                                        .on_click(move |_, _, cx| {
                                            save.update(cx, |this, cx| this.save_identity(cx))
                                        }),
                                )
                                .child(Button::new("identity-cancel", "Cancel").ghost().on_click(
                                    move |_, _, cx| cancel.update(cx, |this, cx| this.close(cx)),
                                )),
                        ),
                )
            }
            Dialog::Status { text, error } => {
                let close = cx.entity();
                (
                    if *error {
                        "Could not finish"
                    } else {
                        "Repository"
                    },
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(SPACE_2))
                        .child(
                            div()
                                .max_h(px(240.))
                                .overflow_hidden()
                                .text_style(&TEXT_SMALL, cx)
                                .text_color(hsla(if *error { p.danger } else { p.ink }))
                                .child(text.clone()),
                        )
                        .child(div().flex().child(
                            Button::new("repo-status-close", "Close").on_click(move |_, _, cx| {
                                close.update(cx, |this, cx| this.close(cx))
                            }),
                        )),
                )
            }
        };
        let (backdrop_close, header_close, key_close) = (cx.entity(), cx.entity(), cx.entity());
        let viewport = window.viewport_size();
        deferred(
            anchored()
                .position_mode(AnchoredPositionMode::Window)
                .position(point(px(0.), px(0.)))
                .child(
                    div()
                        .id("repo-dialog-backdrop")
                        .w(viewport.width)
                        .h(viewport.height)
                        .flex()
                        .items_center()
                        .justify_center()
                        .p(px(SPACE_6))
                        .bg(hsla(Rgba::new(0, 0, 0, 0.45)))
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                            backdrop_close.update(cx, |this, cx| this.close(cx));
                        })
                        .child(
                            div()
                                .id("repo-dialog")
                                .occlude()
                                .flex()
                                .flex_col()
                                .w(px(DIALOG))
                                .gap(px(SPACE_4))
                                .p(px(SPACE_6))
                                .rounded(px(RADIUS_LG))
                                .bg(hsla(p.bg_panel))
                                .border_1()
                                .border_color(hsla(p.line))
                                .shadow(shadows(p.shadow_overlay))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_key_down(move |event: &KeyDownEvent, _, cx| {
                                    if event.keystroke.key == "escape" {
                                        cx.stop_propagation();
                                        key_close.update(cx, |this, cx| this.close(cx));
                                    }
                                })
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_style(&TEXT_TITLE, cx)
                                                .text_color(hsla(p.ink))
                                                .child(title),
                                        )
                                        .child(
                                            Button::new("repo-dialog-close", "")
                                                .tooltip("Close dialog")
                                                .icon(IconName::Close)
                                                .ghost()
                                                .compact()
                                                .on_click(move |_, _, cx| {
                                                    header_close
                                                        .update(cx, |this, cx| this.close(cx));
                                                }),
                                        ),
                                )
                                .child(body),
                        ),
                ),
        )
    }
}

impl Render for RepoMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let toggle = cx.entity();
        let menu = self.open.then(|| self.render_menu(cx));
        let dialog = self
            .dialog
            .clone()
            .map(|dialog| self.render_dialog(&dialog, window, cx));
        div()
            .relative()
            .flex_none()
            .child(
                Button::new("repo-menu-button", "Repo")
                    .tooltip("Repository settings and quick tools")
                    .icon(IconName::Gear)
                    .ghost()
                    .compact()
                    .on_click(move |_, _, cx| toggle.update(cx, |this, cx| this.toggle(cx))),
            )
            .children(menu)
            .children(dialog)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_split_on_spaces_and_quotes() {
        assert_eq!(
            split_command("code --wait"),
            Some(("code".into(), vec!["--wait".into()]))
        );
        assert_eq!(
            split_command(r#""C:\Program Files\x.exe" -n "a b""#),
            Some((
                r"C:\Program Files\x.exe".into(),
                vec!["-n".into(), "a b".into()]
            ))
        );
        assert_eq!(split_command("   "), None);
        assert_eq!(split_command(""), None);
        assert_eq!(split_command(r#""""#), None);
    }

    #[test]
    fn terminal_uses_the_setting_or_the_windows_fallback() {
        let dir = Path::new("C:/repo");
        let set = terminal_launch("wt -d .", dir, true);
        assert_eq!(set.program, "wt");
        assert_eq!(set.cwd.as_deref(), Some(dir));
        let fallback = terminal_launch("", dir, true);
        assert_eq!(fallback.program, "cmd.exe");
        assert_eq!(fallback.cwd.as_deref(), Some(dir));
    }

    #[test]
    fn editors_get_the_file_last() {
        let file = Path::new("C:/repo/.gitignore");
        let set = editor_launch("code --wait", file, true);
        assert_eq!(set.program, "code");
        assert_eq!(
            set.args,
            vec!["--wait".to_string(), file.display().to_string()]
        );
        let fallback = editor_launch("", file, true);
        assert_eq!(fallback.program, "notepad.exe");
        assert_eq!(fallback.args, vec![file.display().to_string()]);
    }

    #[test]
    fn the_forge_page_prefers_origin() {
        let remote = |name: &str, url: &str| RemoteInfo {
            name: name.into(),
            url: url.into(),
        };
        let remotes = [
            remote("fork", "git@github.com:me/r.git"),
            remote("origin", "https://gitlab.com/g/r.git"),
        ];
        assert_eq!(
            forge_page(&remotes).as_deref(),
            Some("https://gitlab.com/g/r")
        );
        assert_eq!(
            forge_page(&[remote("x", "git@github.com:me/r.git")]).as_deref(),
            Some("https://github.com/me/r")
        );
        assert_eq!(
            forge_page(&[remote("origin", "https://example.com/a/b")]),
            None
        );
        assert_eq!(forge_page(&[]), None);
    }

    #[test]
    fn the_fallback_names_the_global_identity() {
        let identity = Identity {
            global_name: Some("Ada".into()),
            global_email: None,
            ..Identity::default()
        };
        let text = fallback_text(&identity);
        assert!(text.contains("Ada") && text.contains("not set"));
    }
}
