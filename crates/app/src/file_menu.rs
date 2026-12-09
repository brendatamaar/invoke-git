//! The right-click menu of a file (B6), shared by the Changes list and the
//! commit's file list: ignore, reveal, open in the editor, copy paths and
//! save the diff as a `.patch`. The rules live in `file_actions`; the IO in
//! `shell::file_ops`.

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{App, ClipboardItem};
use shell::file_ops::{self, PatchSource};
use shell::{Git, RepoPaths};
use ui::{IconName, MenuItem};

use crate::file_actions::{IgnoreRule, append_gitignore_rule};

/// The file a menu is about.
#[derive(Clone, Debug)]
pub struct FileTarget {
    /// Repo path with forward slashes.
    pub path: String,
    pub untracked: bool,
    pub source: PatchSource,
}

/// Called with an error message when an action fails.
pub type Report = Rc<dyn Fn(String, &mut App)>;
/// Called after any item ran, to close the menu.
pub type Close = Rc<dyn Fn(&mut App)>;

fn full_path(paths: &RepoPaths, target: &FileTarget) -> PathBuf {
    target
        .path
        .split('/')
        .fold(paths.workdir.clone(), |dir, part| dir.join(part))
}

/// The menu rows for `target`.
pub fn file_menu_items(
    target: &FileTarget,
    paths: &RepoPaths,
    git: &Git,
    editor: &str,
    report: Report,
    close: Close,
) -> Vec<MenuItem> {
    let mut items = Vec::new();
    if target.untracked {
        for (n, rule) in IgnoreRule::options_for(&target.path)
            .into_iter()
            .enumerate()
        {
            let (paths, report, close) = (paths.clone(), report.clone(), close.clone());
            let line = rule.line();
            items.push(
                MenuItem::new(("file-menu-ignore", n), IconName::Lines, rule.label())
                    .description(format!("Add {line} to .gitignore"))
                    .on_click(move |_, _, cx| {
                        if let Err(error) =
                            file_ops::add_to_gitignore(&paths, &line, append_gitignore_rule)
                        {
                            report(error, cx);
                        }
                        close(cx);
                    }),
            );
        }
    }
    let file = full_path(paths, target);
    {
        let (file, close) = (file.clone(), close.clone());
        items.push(
            MenuItem::new("file-menu-reveal", IconName::FileText, "Reveal in Explorer").on_click(
                move |_, _, cx| {
                    cx.reveal_path(&file);
                    close(cx);
                },
            ),
        );
    }
    {
        let (file, close, report) = (file.clone(), close.clone(), report.clone());
        let editor = editor.trim().to_owned();
        items.push(
            MenuItem::new(
                "file-menu-editor",
                IconName::Pencil,
                "Open in External Editor",
            )
            .description(if editor.is_empty() {
                "Uses the system default".to_owned()
            } else {
                editor.clone()
            })
            .on_click(move |_, _, cx| {
                if editor.is_empty() {
                    cx.open_with_system(&file);
                } else if let Err(error) = file_ops::open_in_editor(&editor, &file) {
                    report(error, cx);
                }
                close(cx);
            }),
        );
    }
    for (id, label, text) in [
        (
            "file-menu-copy-full",
            "Copy Full Path",
            file.display().to_string(),
        ),
        (
            "file-menu-copy-rel",
            "Copy Relative Path",
            target.path.clone(),
        ),
    ] {
        let close = close.clone();
        items.push(
            MenuItem::new(id, IconName::Copy, label).on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                close(cx);
            }),
        );
    }
    {
        let (paths, git, target, report, close) = (
            paths.clone(),
            git.clone(),
            target.clone(),
            report.clone(),
            close.clone(),
        );
        items.push(
            MenuItem::new(
                "file-menu-save-patch",
                IconName::FileText,
                "Save diff as .patch",
            )
            .on_click(move |_, _, cx| {
                save_patch(
                    paths.clone(),
                    git.clone(),
                    target.clone(),
                    report.clone(),
                    cx,
                );
                close(cx);
            }),
        );
    }
    items
}

/// Asks where to save, then writes the file's diff there.
fn save_patch(paths: RepoPaths, git: Git, target: FileTarget, report: Report, cx: &mut App) {
    let name = format!(
        "{}.patch",
        target.path.rsplit('/').next().unwrap_or("changes")
    );
    let ask = cx.prompt_for_new_path(&paths.workdir, Some(&name));
    cx.spawn(async move |cx| {
        let Ok(Ok(Some(dest))) = ask.await else {
            return;
        };
        let result = cx
            .background_executor()
            .spawn(async move {
                let text = file_ops::file_patch(&git, &paths, &target.path, &target.source)?;
                file_ops::write_text(&dest, &text)
            })
            .await;
        if let Err(error) = result {
            cx.update(|cx| report(error, cx));
        }
    })
    .detach();
}
