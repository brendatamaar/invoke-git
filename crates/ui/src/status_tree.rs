//! The status tree (backlog task 11): the changed files as a tree of
//! folders, in a staged and an unstaged section, with a checkbox on every
//! file and folder to stage or unstage it. The rows are a pure function of
//! the status and of which folders are collapsed, so they are tested without
//! a window; the component only draws them.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    App, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, UniformListScrollHandle, Window, div, px,
    uniform_list,
};
use invoke_core::{FileChange, StatusSnapshot};
use tokens::{
    LANE, RADIUS_MD, RADIUS_SM, ROW_LIST, SIDEBAR, SPACE_1, SPACE_2, SPACE_3, SPACE_6, SPACE_8,
    TEXT_BODY, TEXT_BODY_MEDIUM, TEXT_CODE_SMALL, TEXT_LABEL, TEXT_SMALL,
};

use crate::changes::{Section, letter};
use crate::components::{Button, CheckState, Checkbox, Icon, IconName};
use crate::convert::hsla;
use crate::focus;
use crate::scrollbar::Scrollbar;
use crate::text::TextStyleExt;
use crate::theme::ThemeExt;

/// Slot height in the virtualized status list: a standard `ROW_LIST` row plus
/// `SPACE_1` of vertical breathing room so section headers and selected rows
/// do not crowd each other.
const ROW_SLOT: f32 = ROW_LIST + SPACE_1;

/// Display mode for the changed files list. Defaults to [`StatusViewMode::File`]
/// (flat list with muted parent directory hints).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StatusViewMode {
    #[default]
    File,
    Tree,
}

/// One row of the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreeRow {
    Header {
        section: Section,
        count: usize,
    },
    Dir {
        section: Section,
        /// The folder's full path, without a trailing slash.
        path: String,
        name: String,
        depth: usize,
        expanded: bool,
        /// Files below it (in this section).
        files: usize,
    },
    File {
        section: Section,
        path: String,
        name: String,
        depth: usize,
        change: FileChange,
    },
}

/// What the user did in the tree.
#[derive(Clone, Debug, PartialEq)]
pub enum TreeAction {
    /// Show the file's diff.
    Select { section: Section, path: String },
    /// Stage (from the unstaged section) or unstage (from the staged one).
    ToggleFile { section: Section, path: String },
    /// The same for every file in a folder.
    ToggleDir { section: Section, dir: String },
    /// Fold or unfold a folder.
    Collapse { section: Section, dir: String },
    /// Stage or unstage the whole section.
    All { section: Section },
    /// Throw away every unstaged change (the unstaged section only).
    DiscardAll,
    /// Right-click on a file: its context menu, at the pointer.
    FileMenu {
        section: Section,
        path: String,
        position: gpui::Point<gpui::Pixels>,
    },
}

/// The rows for `status`: unstaged first, then staged. Show both section
/// counts while any files are changed. Folders in `collapsed` hide their files.
pub fn tree_rows(status: &StatusSnapshot, collapsed: &HashSet<(Section, String)>) -> Vec<TreeRow> {
    let mut rows = Vec::new();
    if status.entries.is_empty() {
        return rows;
    }
    for section in [Section::Unstaged, Section::Staged] {
        let files: Vec<(&str, &FileChange)> = match section {
            Section::Unstaged => status
                .unstaged()
                .map(|(path, change)| (path.0.as_str(), change))
                .collect(),
            Section::Staged => status
                .staged()
                .map(|(path, change)| (path.0.as_str(), change))
                .collect(),
        };
        rows.push(TreeRow::Header {
            section,
            count: files.len(),
        });
        // Files under each folder.
        let mut below: HashMap<&str, usize> = HashMap::new();
        for (path, _) in &files {
            let mut end = 0;
            while let Some(at) = path[end..].find('/') {
                end += at;
                *below.entry(&path[..end]).or_default() += 1;
                end += 1;
            }
        }
        // Folders open on the way to the current file, outermost first.
        let mut open: Vec<&str> = Vec::new();
        for (path, change) in files {
            let parts: Vec<&str> = path.split('/').collect();
            let dirs = &parts[..parts.len() - 1];
            // Keep the folders this file shares with the previous one.
            let shared = open
                .iter()
                .zip(dirs)
                .take_while(|(open, part)| open.rsplit('/').next() == Some(**part))
                .count();
            // A folder path matches only if every level matches; `shared`
            // counted names, so confirm with full paths.
            let mut keep = 0;
            let mut prefix_end = 0;
            for (depth, part) in dirs.iter().enumerate().take(shared) {
                prefix_end += part.len() + usize::from(depth > 0);
                if depth < open.len() && open[depth] == &path[..prefix_end] {
                    keep = depth + 1;
                } else {
                    break;
                }
            }
            open.truncate(keep);
            // Open the new folders, unless a parent is folded.
            let mut hidden = open
                .iter()
                .any(|dir| collapsed.contains(&(section, (*dir).to_owned())));
            let mut end = open.last().map_or(0, |dir| dir.len() + 1);
            for (depth, part) in dirs.iter().enumerate().skip(open.len()) {
                let dir_end = end + part.len();
                let dir = &path[..dir_end];
                open.push(dir);
                if !hidden {
                    let folded = collapsed.contains(&(section, dir.to_owned()));
                    rows.push(TreeRow::Dir {
                        section,
                        path: dir.to_owned(),
                        name: (*part).to_owned(),
                        depth,
                        expanded: !folded,
                        files: below[dir],
                    });
                    hidden = folded;
                }
                end = dir_end + 1;
            }
            if !hidden {
                rows.push(TreeRow::File {
                    section,
                    path: path.to_owned(),
                    name: parts[parts.len() - 1].to_owned(),
                    depth: dirs.len(),
                    change: change.clone(),
                });
            }
        }
    }
    rows
}

/// Splits a repo-relative path into `(parent_dir, file_name)`.
pub(crate) fn split_repo_path(path: &str) -> (Option<&str>, &str) {
    match path.rsplit_once('/') {
        Some((dir, name)) if !dir.is_empty() => (Some(dir), name),
        _ => (None, path),
    }
}

/// Flat file rows for `status` (`File` mode): staged first (when non-empty),
/// then unstaged (when non-empty). Every file sits at `depth: 0` with its
/// basename in `name` and full path in `path`.
pub fn file_rows(status: &StatusSnapshot) -> Vec<TreeRow> {
    let mut rows = Vec::new();
    if status.entries.is_empty() {
        return rows;
    }
    for section in [Section::Staged, Section::Unstaged] {
        let files: Vec<(&str, &FileChange)> = match section {
            Section::Staged => status
                .staged()
                .map(|(path, change)| (path.0.as_str(), change))
                .collect(),
            Section::Unstaged => status
                .unstaged()
                .map(|(path, change)| (path.0.as_str(), change))
                .collect(),
        };
        if files.is_empty() {
            continue;
        }
        rows.push(TreeRow::Header {
            section,
            count: files.len(),
        });
        for (path, change) in files {
            let (_, name) = split_repo_path(path);
            rows.push(TreeRow::File {
                section,
                path: path.to_owned(),
                name: name.to_owned(),
                depth: 0,
                change: change.clone(),
            });
        }
    }
    rows
}

/// Compact folder-grouped rows for `status` (`Tree` mode): collapses deep
/// single-child folder chains (e.g. `web/src/folio/components`) into one
/// folder row per leaf directory and omits empty sections.
pub fn compact_tree_rows(
    status: &StatusSnapshot,
    collapsed: &HashSet<(Section, String)>,
) -> Vec<TreeRow> {
    let mut rows = Vec::new();
    if status.entries.is_empty() {
        return rows;
    }
    for section in [Section::Staged, Section::Unstaged] {
        let files: Vec<(&str, &FileChange)> = match section {
            Section::Staged => status
                .staged()
                .map(|(path, change)| (path.0.as_str(), change))
                .collect(),
            Section::Unstaged => status
                .unstaged()
                .map(|(path, change)| (path.0.as_str(), change))
                .collect(),
        };
        if files.is_empty() {
            continue;
        }
        rows.push(TreeRow::Header {
            section,
            count: files.len(),
        });
        let mut dir_order: Vec<&str> = Vec::new();
        let mut by_dir: HashMap<&str, Vec<(&str, &FileChange)>> = HashMap::new();
        for (path, change) in files {
            let (dir, _) = split_repo_path(path);
            let key = dir.unwrap_or("");
            if !by_dir.contains_key(key) {
                dir_order.push(key);
            }
            by_dir.entry(key).or_default().push((path, change));
        }
        for dir in dir_order {
            let Some(group) = by_dir.remove(dir) else {
                continue;
            };
            if dir.is_empty() {
                for (path, change) in group {
                    rows.push(TreeRow::File {
                        section,
                        path: path.to_owned(),
                        name: path.to_owned(),
                        depth: 0,
                        change: change.clone(),
                    });
                }
                continue;
            }
            let folded = collapsed.contains(&(section, dir.to_owned()));
            rows.push(TreeRow::Dir {
                section,
                path: dir.to_owned(),
                name: dir.to_owned(),
                depth: 0,
                expanded: !folded,
                files: group.len(),
            });
            if !folded {
                for (path, change) in group {
                    let (_, name) = split_repo_path(path);
                    rows.push(TreeRow::File {
                        section,
                        path: path.to_owned(),
                        name: name.to_owned(),
                        depth: 1,
                        change: change.clone(),
                    });
                }
            }
        }
    }
    rows
}

type OnAction = Rc<dyn Fn(TreeAction, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct StatusTree {
    rows: Rc<[TreeRow]>,
    selected: Option<(Section, SharedString)>,
    empty_title: Option<SharedString>,
    empty_hint: Option<SharedString>,
    flat_hints: bool,
    on_action: OnAction,
}

impl StatusTree {
    pub fn new(
        rows: Vec<TreeRow>,
        selected: Option<(Section, SharedString)>,
        on_action: impl Fn(TreeAction, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            rows: rows.into(),
            selected,
            empty_title: None,
            empty_hint: None,
            flat_hints: false,
            on_action: Rc::new(on_action),
        }
    }

    /// Shows the muted parent directory path beside each filename (used in `File` mode).
    pub fn flat_hints(mut self, flat_hints: bool) -> Self {
        self.flat_hints = flat_hints;
        self
    }

    /// Custom heading shown when the tree has no visible rows.
    pub fn empty_title(mut self, title: impl Into<SharedString>) -> Self {
        self.empty_title = Some(title.into());
        self
    }

    /// Custom subtitle shown when there are no changed files.
    pub fn empty_hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.empty_hint = Some(hint.into());
        self
    }
}

impl RenderOnce for StatusTree {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.rows.is_empty() {
            let p = cx.palette();
            let title = self
                .empty_title
                .unwrap_or_else(|| "Working tree clean".into());
            let hint = self
                .empty_hint
                .unwrap_or_else(|| "Modified, staged, and untracked files appear here.".into());
            return div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .items_center()
                .justify_center()
                .gap(px(SPACE_2))
                .p(px(SPACE_6))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(SPACE_8))
                        .rounded(px(RADIUS_MD))
                        .bg(hsla(p.bg_raised))
                        .border_1()
                        .border_color(hsla(p.line))
                        .child(Icon::new(IconName::Changes).color(p.ink_muted)),
                )
                .child(
                    div()
                        .text_style(&TEXT_BODY_MEDIUM, cx)
                        .text_color(hsla(p.ink))
                        .text_center()
                        .child(title),
                )
                .child(
                    div()
                        .max_w(px(SIDEBAR))
                        .text_style(&TEXT_SMALL, cx)
                        .text_color(hsla(p.ink_muted))
                        .text_center()
                        .child(hint),
                );
        }
        let scroll = window
            .use_keyed_state("status-tree-scroll", cx, |_, _| {
                UniformListScrollHandle::new()
            })
            .read(cx)
            .clone();
        let count = self.rows.len();
        let rows = self.rows.clone();
        let flat_hints = self.flat_hints;
        let (selected, on_action) = (self.selected, self.on_action);
        let list = uniform_list("status-tree", count, move |range, window, cx| {
            let p = cx.palette();
            let ring = focus::ring_color(cx);
            range
                .map(|index| match &rows[index] {
                    TreeRow::Header { section, count } => {
                        let (section, count) = (*section, *count);
                        let on_action = on_action.clone();
                        let (title, action) = match section {
                            Section::Unstaged => ("UNSTAGED", "Stage all"),
                            Section::Staged => ("STAGED", "Unstage all"),
                        };
                        div()
                            .flex()
                            .items_start()
                            .h(px(ROW_SLOT))
                            .pb(px(SPACE_1))
                            .child(
                                div()
                                    .flex()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .items_center()
                                    .justify_between()
                                    .gap(px(SPACE_1))
                                    .h(px(ROW_LIST))
                                    .px(px(SPACE_2))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_1()
                                            .min_w(px(0.))
                                            .items_center()
                                            .gap(px(SPACE_2))
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .text_style(&TEXT_LABEL, cx)
                                                    .text_color(hsla(p.ink_faint))
                                                    .child(title),
                                            )
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .px(px(SPACE_1))
                                                    .rounded(px(RADIUS_SM))
                                                    .bg(hsla(p.bg_raised))
                                                    .text_style(&TEXT_SMALL, cx)
                                                    .text_color(hsla(p.ink_muted))
                                                    .child(count.to_string()),
                                            ),
                                    )
                                    .child({
                                        let discard = on_action.clone();
                                        div()
                                            .flex()
                                            .flex_none()
                                            .items_center()
                                            .gap(px(SPACE_1))
                                            .children(
                                                (section == Section::Unstaged && count > 0).then(
                                                    || {
                                                        Button::new(("tree-discard-all", index), "")
                                                            .tooltip("Discard all unstaged changes")
                                                            .icon(IconName::Trash)
                                                            .danger_ghost()
                                                            .compact()
                                                            .on_click(move |_, window, cx| {
                                                                discard(
                                                                    TreeAction::DiscardAll,
                                                                    window,
                                                                    cx,
                                                                )
                                                            })
                                                    },
                                                ),
                                            )
                                            .children((count > 0).then(|| {
                                                Button::new(("tree-all", index), action)
                                                    .ghost()
                                                    .compact()
                                                    .on_click(move |_, window, cx| {
                                                        on_action(
                                                            TreeAction::All { section },
                                                            window,
                                                            cx,
                                                        )
                                                    })
                                            }))
                                    }),
                            )
                            .into_any_element()
                    }
                    TreeRow::Dir {
                        section,
                        path,
                        name,
                        depth,
                        expanded,
                        files,
                    } => {
                        let (section, path) = (*section, path.clone());
                        let verb = match section {
                            Section::Staged => "Unstage",
                            Section::Unstaged => "Stage",
                        };
                        let tooltip = format!("{verb} folder: {path}");

                        let (toggle, fold) = (on_action.clone(), on_action.clone());
                        let (toggle_path, fold_path) = (path.clone(), path.clone());
                        let id = ElementId::from(("tree-dir", index));
                        let handle = focus::handle(&id, window, cx);
                        let hover = hsla(p.bg_hover);
                        let dir_row = div()
                            .group("tree-dir")
                            .relative()
                            .flex()
                            .flex_1()
                            .min_w(px(0.))
                            .items_center()
                            .gap(px(SPACE_1))
                            .h(px(ROW_LIST))
                            .pl(px(SPACE_1 + *depth as f32 * SPACE_3))
                            .pr(px(SPACE_1))
                            .rounded(px(RADIUS_MD))
                            .hover(move |style| style.bg(hover))
                            .child(
                                div()
                                    .id(id)
                                    .role(gpui::Role::Button)
                                    .aria_label(format!(
                                        "{} folder {path}",
                                        if *expanded { "Collapse" } else { "Expand" }
                                    ))
                                    .track_focus(&handle)
                                    .tab_stop(true)
                                    .flex()
                                    .items_center()
                                    .gap(px(SPACE_1))
                                    .flex_1()
                                    .min_w(px(0.))
                                    .h_full()
                                    .px(px(SPACE_1))
                                    .rounded(px(RADIUS_MD))
                                    .text_style(&TEXT_CODE_SMALL, cx)
                                    .text_color(hsla(p.ink_muted))
                                    .cursor_pointer()
                                    .focus_visible(move |style| focus::ring(style, ring))
                                    .on_click(move |_, window, cx| {
                                        fold(
                                            TreeAction::Collapse {
                                                section,
                                                dir: fold_path.clone(),
                                            },
                                            window,
                                            cx,
                                        )
                                    })
                                    .child(
                                        Icon::new(if *expanded {
                                            IconName::ChevronDown
                                        } else {
                                            IconName::ChevronRight
                                        })
                                        .small()
                                        .color(p.ink_faint),
                                    )
                                    .child(
                                        div().flex_1().min_w(px(0.)).truncate().child(name.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex_none()
                                            .text_style(&TEXT_SMALL, cx)
                                            .text_color(hsla(p.ink_faint))
                                            .child(files.to_string()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .opacity(0.)
                                    .group_hover("tree-dir", |style| style.opacity(1.))
                                    .child(
                                        Button::new(("tree-dir-stage", index), verb)
                                            .tooltip(tooltip)
                                            .compact()
                                            .ghost()
                                            .on_click(move |_, window, cx| {
                                                toggle(
                                                    TreeAction::ToggleDir {
                                                        section,
                                                        dir: toggle_path.clone(),
                                                    },
                                                    window,
                                                    cx,
                                                )
                                            }),
                                    ),
                            );
                        div()
                            .flex()
                            .items_center()
                            .h(px(ROW_SLOT))
                            .child(dir_row)
                            .into_any_element()
                    }
                    TreeRow::File {
                        section,
                        path,
                        name,
                        depth,
                        change,
                    } => {
                        let (section, path) = (*section, path.clone());
                        let chosen = selected.as_ref().is_some_and(|(s, selected)| {
                            *s == section && selected.as_ref() == path
                        });
                        let is_staged = section == Section::Staged;

                        let (select, toggle) = (on_action.clone(), on_action.clone());
                        let (select_path, toggle_path) = (path.clone(), path.clone());
                        let id = ElementId::from(("tree-file", index));
                        let handle = focus::handle(&id, window, cx);
                        let colour = match change {
                            FileChange::Modified | FileChange::TypeChanged => p.warning,
                            FileChange::Added | FileChange::Untracked => p.add_ink,
                            FileChange::Deleted => p.remove_ink,
                            FileChange::Renamed { .. } => p.accent,
                        };
                        let dir_hint = flat_hints
                            .then(|| split_repo_path(&path).0.map(str::to_owned))
                            .flatten();
                        let hover = hsla(p.bg_hover);
                        let (menu, menu_path) = (on_action.clone(), path.clone());
                        let row = div()
                            .id(("tree-file-row", index))
                            .relative()
                            .flex()
                            .flex_1()
                            .min_w(px(0.))
                            .items_center()
                            .gap(px(SPACE_2))
                            .h(px(ROW_LIST))
                            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                                cx.stop_propagation();
                                menu(
                                    TreeAction::FileMenu {
                                        section,
                                        path: menu_path.clone(),
                                        position: event.position,
                                    },
                                    window,
                                    cx,
                                )
                            })
                            .pl(px(SPACE_2 + *depth as f32 * SPACE_3))
                            .pr(px(SPACE_2))
                            .rounded(px(RADIUS_MD))
                            .child(
                                Checkbox::new(
                                    ("tree-file-check", index),
                                    if is_staged {
                                        CheckState::Checked
                                    } else {
                                        CheckState::Unchecked
                                    },
                                )
                                .on_click(move |_, window, cx| {
                                    cx.stop_propagation();
                                    toggle(
                                        TreeAction::ToggleFile {
                                            section,
                                            path: toggle_path.clone(),
                                        },
                                        window,
                                        cx,
                                    )
                                }),
                            )
                            .child(
                                div()
                                    .id(id)
                                    .role(gpui::Role::Button)
                                    .aria_label(format!("Open diff for {path}"))
                                    .track_focus(&handle)
                                    .tab_stop(true)
                                    .flex()
                                    .items_center()
                                    .gap(px(SPACE_2))
                                    .flex_1()
                                    .min_w(px(0.))
                                    .h_full()
                                    .rounded(px(RADIUS_MD))
                                    .text_style(
                                        if chosen {
                                            &TEXT_BODY_MEDIUM
                                        } else {
                                            &TEXT_BODY
                                        },
                                        cx,
                                    )
                                    .text_color(hsla(p.ink))
                                    .cursor_pointer()
                                    .focus_visible(move |style| focus::ring(style, ring))
                                    .on_click(move |_, window, cx| {
                                        select(
                                            TreeAction::Select {
                                                section,
                                                path: select_path.clone(),
                                            },
                                            window,
                                            cx,
                                        )
                                    })
                                    .child(
                                        div()
                                            .flex_none()
                                            .w(px(LANE))
                                            .text_style(&TEXT_SMALL, cx)
                                            .font_weight(gpui::FontWeight(600.0))
                                            .text_color(hsla(colour))
                                            .child(letter(change)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_1()
                                            .min_w(px(0.))
                                            .items_center()
                                            .gap(px(SPACE_2))
                                            .overflow_hidden()
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .max_w(px(SIDEBAR))
                                                    .truncate()
                                                    .child(name.clone()),
                                            )
                                            .children(dir_hint.map(|dir| {
                                                div()
                                                    .flex_1()
                                                    .min_w(px(0.))
                                                    .truncate()
                                                    .text_style(&TEXT_SMALL, cx)
                                                    .text_color(hsla(p.ink_faint))
                                                    .child(dir)
                                            })),
                                    ),
                            );
                        let file_row = if chosen {
                            row.bg(hsla(p.bg_raised)).child(
                                div()
                                    .absolute()
                                    .left(px(0.))
                                    .top(px(SPACE_1))
                                    .bottom(px(SPACE_1))
                                    .w(px(focus::ACCENT_BAR_W))
                                    .rounded(px(RADIUS_SM))
                                    .bg(hsla(p.accent)),
                            )
                        } else {
                            row.hover(move |style| style.bg(hover))
                        };
                        div()
                            .flex()
                            .items_center()
                            .h(px(ROW_SLOT))
                            .child(file_row)
                            .into_any_element()
                    }
                })
                .collect()
        })
        .track_scroll(&scroll)
        .flex_1()
        .h_full();
        div()
            .flex()
            .flex_1()
            .min_h(px(0.))
            .px(px(SPACE_2))
            .child(list)
            .child(Scrollbar::new(
                "status-tree-scrollbar",
                scroll,
                count,
                ROW_SLOT,
            ))
    }
}

#[cfg(test)]
mod tests {
    use invoke_core::{RepoPath, StatusEntry};
    use proptest::prelude::*;

    use super::*;

    fn entry(path: &str, staged: bool) -> StatusEntry {
        let change = Some(FileChange::Modified);
        StatusEntry {
            path: RepoPath(path.into()),
            staged: if staged { change.clone() } else { None },
            unstaged: if staged { None } else { change },
        }
    }

    fn status(paths: &[&str], staged: bool) -> StatusSnapshot {
        StatusSnapshot::from_entries(paths.iter().map(|p| entry(p, staged)))
    }

    fn names(rows: &[TreeRow]) -> Vec<String> {
        rows.iter()
            .map(|row| match row {
                TreeRow::Header { section, count } => format!("# {section:?} {count}"),
                TreeRow::Dir {
                    name,
                    depth,
                    expanded,
                    files,
                    ..
                } => format!(
                    "{}{name}/ {}{files}",
                    "  ".repeat(*depth),
                    if *expanded { "" } else { "+" }
                ),
                TreeRow::File { name, depth, .. } => format!("{}{name}", "  ".repeat(*depth)),
            })
            .collect()
    }

    #[test]
    fn folders_group_their_files() {
        let rows = tree_rows(
            &status(
                &["a.rs", "src/b.rs", "src/c.rs", "src/deep/d.rs", "z.rs"],
                false,
            ),
            &HashSet::new(),
        );
        assert_eq!(
            names(&rows),
            vec![
                "# Unstaged 5",
                "a.rs",
                "src/ 3",
                "  b.rs",
                "  c.rs",
                "  deep/ 1",
                "    d.rs",
                "z.rs",
                "# Staged 0",
            ]
        );
    }

    #[test]
    fn a_folded_folder_hides_what_is_below_it() {
        let mut collapsed = HashSet::new();
        collapsed.insert((Section::Unstaged, "src".to_owned()));
        let rows = tree_rows(
            &status(&["src/b.rs", "src/deep/d.rs", "z.rs"], false),
            &collapsed,
        );
        assert_eq!(
            names(&rows),
            vec!["# Unstaged 3", "src/ +2", "z.rs", "# Staged 0"]
        );
    }

    #[test]
    fn a_folder_with_the_same_name_in_two_places_is_two_folders() {
        let rows = tree_rows(&status(&["a/x/1.rs", "b/x/2.rs"], false), &HashSet::new());
        let dirs = rows
            .iter()
            .filter(|row| matches!(row, TreeRow::Dir { name, .. } if name == "x"))
            .count();
        assert_eq!(dirs, 2);
    }

    #[test]
    fn staged_and_unstaged_have_their_own_sections() {
        let snapshot = StatusSnapshot::from_entries([entry("a.rs", false), entry("b.rs", true)]);
        let rows = tree_rows(&snapshot, &HashSet::new());
        assert_eq!(
            names(&rows),
            vec!["# Unstaged 1", "a.rs", "# Staged 1", "b.rs"]
        );
        assert!(tree_rows(&StatusSnapshot::default(), &HashSet::new()).is_empty());
    }

    #[test]
    fn file_rows_defaults_flat_and_omits_empty_sections() {
        assert_eq!(StatusViewMode::default(), StatusViewMode::File);
        let snapshot = StatusSnapshot::from_entries([
            entry("web/src/Hero.astro", false),
            entry("server/routes/admin.ts", true),
        ]);
        let rows = file_rows(&snapshot);
        assert_eq!(
            names(&rows),
            vec!["# Staged 1", "admin.ts", "# Unstaged 1", "Hero.astro"]
        );
        let only_unstaged = status(&["a/b/c.rs"], false);
        assert_eq!(
            names(&file_rows(&only_unstaged)),
            vec!["# Unstaged 1", "c.rs"]
        );
        assert!(file_rows(&StatusSnapshot::default()).is_empty());
    }

    #[test]
    fn compact_tree_collapses_folder_chains_into_leaf_groups() {
        let rows = compact_tree_rows(
            &status(
                &[
                    "README.md",
                    "web/src/folio/Hero.astro",
                    "web/src/folio/Home.astro",
                ],
                false,
            ),
            &HashSet::new(),
        );
        assert_eq!(
            names(&rows),
            vec![
                "# Unstaged 3",
                "README.md",
                "web/src/folio/ 2",
                "  Hero.astro",
                "  Home.astro",
            ]
        );
        let mut collapsed = HashSet::new();
        collapsed.insert((Section::Unstaged, "web/src/folio".to_owned()));
        let folded = compact_tree_rows(&status(&["web/src/folio/Hero.astro"], false), &collapsed);
        assert_eq!(names(&folded), vec!["# Unstaged 1", "web/src/folio/ +1"]);
    }

    fn path() -> impl Strategy<Value = String> {
        proptest::collection::vec(
            prop_oneof![Just("a"), Just("b"), Just("c.rs"), Just("d")],
            1..5,
        )
        .prop_map(|parts| parts.join("/"))
    }

    proptest! {
        /// Unfolded, every file appears once, with a folder row before the
        /// first file below it, and the depth is the number of folders above.
        #[test]
        fn every_file_once_under_its_folders(paths in proptest::collection::btree_set(path(), 1..14)) {
            // A path cannot be both a file and a folder.
            let paths: Vec<String> = paths.into_iter().collect();
            prop_assume!(!paths.iter().any(|p| paths.iter().any(|q| q.starts_with(&format!("{p}/")))));
            let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
            let rows = tree_rows(&status(&refs, false), &HashSet::new());
            let files: Vec<&TreeRow> = rows.iter().filter(|r| matches!(r, TreeRow::File { .. })).collect();
            prop_assert_eq!(files.len(), paths.len());
            let mut seen_dirs: HashSet<String> = HashSet::new();
            for row in &rows {
                match row {
                    TreeRow::Dir { path, depth, .. } => {
                        prop_assert_eq!(*depth, path.matches('/').count());
                        seen_dirs.insert(path.clone());
                    }
                    TreeRow::File { path, depth, .. } => {
                        prop_assert_eq!(*depth, path.matches('/').count());
                        // Every ancestor folder was listed before the file.
                        let mut end = 0;
                        while let Some(at) = path[end..].find('/') {
                            end += at;
                            prop_assert!(seen_dirs.contains(&path[..end]), "{} before its folder", path);
                            end += 1;
                        }
                    }
                    TreeRow::Header { .. } => {}
                }
            }
        }

        /// Folding the top folders hides exactly their files.
        #[test]
        fn folding_hides_exactly_the_files_below(
            paths in proptest::collection::btree_set(path(), 1..14),
            fold in proptest::sample::select(vec!["a", "b", "d"]),
        ) {
            let paths: Vec<String> = paths.into_iter().collect();
            prop_assume!(!paths.iter().any(|p| paths.iter().any(|q| q.starts_with(&format!("{p}/")))));
            let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
            let mut collapsed = HashSet::new();
            collapsed.insert((Section::Unstaged, fold.to_owned()));
            let rows = tree_rows(&status(&refs, false), &collapsed);
            let shown: HashSet<&str> = rows
                .iter()
                .filter_map(|r| match r { TreeRow::File { path, .. } => Some(path.as_str()), _ => None })
                .collect();
            for p in &paths {
                let hidden = p.starts_with(&format!("{fold}/"));
                prop_assert_eq!(shown.contains(p.as_str()), !hidden, "{}", p);
            }
        }

        /// Flat `file_rows` and unfolded `compact_tree_rows` list every file exactly once.
        #[test]
        fn file_and_compact_rows_list_every_file_once(
            paths in proptest::collection::btree_set(path(), 1..14),
        ) {
            let paths: Vec<String> = paths.into_iter().collect();
            prop_assume!(!paths.iter().any(|p| paths.iter().any(|q| q.starts_with(&format!("{p}/")))));
            let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
            let snap = status(&refs, false);

            let flat = file_rows(&snap);
            let flat_files: Vec<&str> = flat
                .iter()
                .filter_map(|r| match r { TreeRow::File { path, .. } => Some(path.as_str()), _ => None })
                .collect();
            prop_assert_eq!(flat_files.len(), paths.len());
            let has_dirs = flat.iter().any(|r| matches!(r, TreeRow::Dir { .. }));
            prop_assert!(!has_dirs);

            let compact = compact_tree_rows(&snap, &HashSet::new());
            let compact_files: HashSet<&str> = compact
                .iter()
                .filter_map(|r| match r { TreeRow::File { path, .. } => Some(path.as_str()), _ => None })
                .collect();
            prop_assert_eq!(compact_files.len(), paths.len());
            for p in &paths {
                prop_assert!(compact_files.contains(p.as_str()));
            }
        }
    }
}
