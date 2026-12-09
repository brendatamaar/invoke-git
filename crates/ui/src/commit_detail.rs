//! The commit inspector beside the graph (task 19): compact Notion/Linear
//! header with inline ref pills, click-to-copy hash, consolidated Actions menu,
//! close button, single-line metadata strip (clickable parent pills), and a
//! collapsible flat changed-files list. Selecting a file opens its diff in the
//! center pane of the History view.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Point, RenderOnce, SharedString, StatefulInteractiveElement, Styled,
    Window, deferred, div, px, uniform_list,
};
use invoke_core::FileChange;
use tokens::{
    LANE, RADIUS_MD, RADIUS_SM, ROW_DIFF, ROW_LIST, SIDEBAR, SPACE_1, SPACE_2, SPACE_3, SPACE_4,
    TEXT_BODY, TEXT_CODE_SMALL, TEXT_LABEL, TEXT_SMALL, TEXT_TITLE,
};

use crate::changes::letter;
use crate::components::{Button, Icon, IconName, MenuItem, menu_label, menu_surface, text_tooltip};
use crate::convert::hsla;
use crate::focus;
use crate::graph_view::{compact_row_labels, ref_label_pill};
use crate::ref_labels::RefLabel;
use crate::scrollbar::Scrollbar;
use crate::status_tree::split_repo_path;
use crate::text::TextStyleExt;
use crate::theme::ThemeExt;

/// Aligned 36px top bar height matching the graph pane's sub-header.
pub const PANE_BAR_H: f32 = 36.0;

/// The subject (first line) and the body of a commit message: the body
/// starts after the blank lines that follow the subject and loses trailing
/// whitespace. Line endings of either kind are accepted.
pub fn split_message(message: &str) -> (String, String) {
    let message = message.replace("\r\n", "\n").replace('\r', "\n");
    let (subject, rest) = message.split_once('\n').unwrap_or((message.as_str(), ""));
    (
        subject.trim_end().to_owned(),
        rest.trim_start_matches('\n').trim_end().to_owned(),
    )
}

/// A commit id as the design shows it: the first seven characters.
pub fn short_hash(hash: &str) -> &str {
    let end = hash
        .char_indices()
        .nth(7)
        .map_or(hash.len(), |(index, _)| index);
    &hash[..end]
}

/// Up to two uppercase initials for the compact author monogram badge.
pub fn author_initials(name: &str) -> String {
    let mut parts = name
        .split_whitespace()
        .filter_map(|word| word.chars().next());
    match (parts.next(), parts.next()) {
        (Some(first), Some(second)) => format!("{}{}", first.to_uppercase(), second.to_uppercase()),
        (Some(first), None) => {
            let mut chars = name.trim().chars();
            let a = chars.next().unwrap_or(first);
            match chars.next() {
                Some(b) => format!("{}{}", a.to_uppercase(), b.to_uppercase()),
                None => a.to_uppercase().to_string(),
            }
        }
        _ => "?".to_owned(),
    }
}

/// Picks the concise relative date for display, falling back to `full` when empty.
pub fn format_commit_date(relative: &str, full: &str) -> String {
    if relative.is_empty() {
        full.to_owned()
    } else {
        relative.to_owned()
    }
}

/// Returns basenames that appear more than once in `files`, so a flat file
/// list can stay clean by showing filenames alone unless disambiguation is needed.
pub fn duplicate_basenames(files: &[CommitFile]) -> HashSet<String> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for file in files {
        let (_, name) = split_repo_path(&file.path);
        *counts.entry(name).or_default() += 1;
    }
    counts
        .into_iter()
        .filter(|&(_, count)| count > 1)
        .map(|(name, _)| name.to_owned())
        .collect()
}

/// What a file row shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitFile {
    pub path: SharedString,
    pub change: FileChange,
}

/// Everything the panel prints about a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitInfo {
    pub hash: SharedString,
    pub subject: SharedString,
    pub body: SharedString,
    pub author: SharedString,
    pub date: SharedString,
    pub relative_date: SharedString,
    pub parents: Vec<SharedString>,
    pub refs: Vec<RefLabel>,
    pub files: Vec<CommitFile>,
}

impl CommitInfo {
    pub fn is_merge(&self) -> bool {
        self.parents.len() > 1
    }
}

type OnSelect = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type OnAction = Rc<dyn Fn(&mut Window, &mut App)>;
type OnSelectParent = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;
type OnFileMenu = Rc<dyn Fn(usize, Point<Pixels>, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct CommitDetail {
    info: CommitInfo,
    selected: Option<usize>,
    on_select: OnSelect,
    on_copy: OnAction,
    on_copy_short: Option<OnAction>,
    hash_menu_open: bool,
    on_toggle_hash_menu: Option<OnAction>,
    on_close_hash_menu: Option<OnAction>,
    copied_hash: bool,
    on_close: Option<OnAction>,
    actions_menu_open: bool,
    on_toggle_actions: Option<OnAction>,
    on_close_actions: Option<OnAction>,
    menu_actions: Vec<AnyElement>,
    files_collapsed: bool,
    on_toggle_files: Option<OnAction>,
    on_select_parent: Option<OnSelectParent>,
    on_file_menu: Option<OnFileMenu>,
}

impl CommitDetail {
    pub fn new(
        info: CommitInfo,
        selected: Option<usize>,
        on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
        on_copy: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            info,
            selected,
            on_select: Rc::new(on_select),
            on_copy: Rc::new(on_copy),
            on_copy_short: None,
            hash_menu_open: false,
            on_toggle_hash_menu: None,
            on_close_hash_menu: None,
            copied_hash: false,
            on_close: None,
            actions_menu_open: false,
            on_toggle_actions: None,
            on_close_actions: None,
            menu_actions: Vec::new(),
            files_collapsed: false,
            on_toggle_files: None,
            on_select_parent: None,
            on_file_menu: None,
        }
    }

    /// Right-click on a changed file: its row index and the pointer position.
    pub fn on_file_menu(
        mut self,
        handler: impl Fn(usize, Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_file_menu = Some(Rc::new(handler));
        self
    }

    pub fn copied_hash(mut self, copied: bool) -> Self {
        self.copied_hash = copied;
        self
    }

    /// Turns the hash pill into a dropdown offering Copy short hash and Copy full hash.
    pub fn hash_menu(
        mut self,
        open: bool,
        on_toggle: impl Fn(&mut Window, &mut App) + 'static,
        on_close: impl Fn(&mut Window, &mut App) + 'static,
        on_copy_short: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.hash_menu_open = open;
        self.on_toggle_hash_menu = Some(Rc::new(on_toggle));
        self.on_close_hash_menu = Some(Rc::new(on_close));
        self.on_copy_short = Some(Rc::new(on_copy_short));
        self
    }

    pub fn on_close(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }

    pub fn actions_menu(
        mut self,
        open: bool,
        on_toggle: impl Fn(&mut Window, &mut App) + 'static,
        on_close: impl Fn(&mut Window, &mut App) + 'static,
        actions: impl IntoIterator<Item = MenuItem>,
    ) -> Self {
        self.actions_menu_open = open;
        self.on_toggle_actions = Some(Rc::new(on_toggle));
        self.on_close_actions = Some(Rc::new(on_close));
        self.menu_actions
            .extend(actions.into_iter().map(IntoElement::into_any_element));
        self
    }

    pub fn files_collapsed(
        mut self,
        collapsed: bool,
        on_toggle: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.files_collapsed = collapsed;
        self.on_toggle_files = Some(Rc::new(on_toggle));
        self
    }

    pub fn on_select_parent(
        mut self,
        handler: impl Fn(SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_select_parent = Some(Rc::new(handler));
        self
    }
}

fn change_colour(change: &FileChange, p: &tokens::Palette) -> tokens::Rgba {
    match change {
        FileChange::Modified | FileChange::TypeChanged => p.warning,
        FileChange::Added | FileChange::Untracked => p.add_ink,
        FileChange::Deleted => p.remove_ink,
        FileChange::Renamed { .. } => p.accent,
    }
}

impl RenderOnce for CommitDetail {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette();
        let ring = focus::ring_color(cx);
        let hover_bg = hsla(p.bg_hover);
        let hover_border = hsla(p.line_control);
        let info = self.info;
        let (selected, on_select) = (self.selected, self.on_select);
        let on_file_menu = self.on_file_menu.clone();
        let on_copy = self.on_copy;
        let count = info.files.len();
        let short = short_hash(&info.hash).to_owned();

        // 1. Aligned 36px Inspector Top Bar
        let hash_pill = {
            let id = ElementId::from("commit-copy-hash-pill");
            let handle = focus::handle(&id, window, cx);
            let has_menu = self.on_toggle_hash_menu.is_some();
            let tip: SharedString = if has_menu {
                format!("Copy commit hash ({short})").into()
            } else {
                format!("Copy full commit hash ({short})").into()
            };
            let on_toggle_hash = self.on_toggle_hash_menu.clone();
            let on_copy_click = on_copy.clone();
            let mut pill = div()
                .id(id)
                .track_focus(&handle)
                .tab_stop(true)
                .flex_none()
                .flex()
                .items_center()
                .gap(px(SPACE_1 + 1.0))
                .h(px(ROW_DIFF + 2.0))
                .px(px(SPACE_2))
                .rounded(px(RADIUS_SM))
                .border_1()
                .text_style(&TEXT_CODE_SMALL, cx)
                .cursor_pointer()
                .focus_visible(move |style| focus::inset_ring(style, ring))
                .tooltip(move |_, cx| text_tooltip(tip.clone(), cx))
                .on_click(move |_, window, cx| {
                    if let Some(toggle) = &on_toggle_hash {
                        toggle(window, cx);
                    } else {
                        on_copy_click(window, cx);
                    }
                });
            if self.copied_hash {
                pill = pill
                    .bg(hsla(p.add_bg))
                    .border_color(hsla(p.add_bg_strong))
                    .text_color(hsla(p.add_ink))
                    .child("Copied");
            } else {
                pill = pill
                    .bg(hsla(p.bg_raised))
                    .border_color(hsla(p.line))
                    .text_color(hsla(p.ink))
                    .hover(move |s| s.bg(hover_bg).border_color(hover_border))
                    .child(short.clone())
                    .child(Icon::new(IconName::Copy).small().color(p.ink_muted))
                    .children(has_menu.then(|| {
                        Icon::new(if self.hash_menu_open {
                            IconName::ChevronUp
                        } else {
                            IconName::ChevronDown
                        })
                        .small()
                        .color(p.ink_muted)
                    }));
            }
            let on_close_hash = self.on_close_hash_menu;
            let on_copy_short = self.on_copy_short;
            let full_preview = info.hash.clone();
            let popover = (self.hash_menu_open && has_menu).then(|| {
                let on_copy_full = on_copy.clone();
                let mut menu = menu_surface("commit-hash-popover", SIDEBAR, cx)
                    .absolute()
                    .top(px(ROW_DIFF + SPACE_1 + 2.0))
                    .left(px(0.))
                    .on_mouse_down_out(move |_, window, cx| {
                        cx.stop_propagation();
                        if let Some(close) = &on_close_hash {
                            close(window, cx);
                        }
                    })
                    .child(menu_label("COPY HASH", cx));
                if let Some(copy_short) = on_copy_short {
                    menu = menu.child(
                        MenuItem::new("commit-copy-short-hash", IconName::Copy, "Copy short hash")
                            .description(short.clone())
                            .on_click(move |_, window, cx| copy_short(window, cx)),
                    );
                }
                menu = menu.child(
                    MenuItem::new("commit-copy-full-hash", IconName::Copy, "Copy full hash")
                        .description(full_preview)
                        .on_click(move |_, window, cx| on_copy_full(window, cx)),
                );
                deferred(menu)
            });
            div().relative().flex_none().child(pill).children(popover)
        };

        let mut refs_strip = div()
            .flex()
            .items_center()
            .gap(px(SPACE_1))
            .min_w(px(0.))
            .overflow_hidden();
        for label in compact_row_labels(&info.refs).iter().take(3) {
            refs_strip = refs_strip.child(ref_label_pill(label, false, p, cx));
        }

        let actions_trigger = self.on_toggle_actions.map(|on_toggle| {
            let on_close = self.on_close_actions;
            let popover = self.actions_menu_open.then(|| {
                let menu = menu_surface("commit-actions-popover", SIDEBAR + SPACE_4, cx)
                    .absolute()
                    .top(px(ROW_DIFF + SPACE_1 + 2.0))
                    .right(px(0.))
                    .on_mouse_down_out(move |_, window, cx| {
                        cx.stop_propagation();
                        if let Some(close) = &on_close {
                            close(window, cx);
                        }
                    })
                    .child(menu_label("COMMIT ACTIONS", cx))
                    .children(self.menu_actions);
                deferred(menu)
            });

            div()
                .relative()
                .flex_none()
                .child(
                    Button::new("commit-actions-trigger", "Actions")
                        .icon(IconName::More)
                        .ghost()
                        .compact()
                        .tooltip("Commit actions")
                        .on_click(move |_, window, cx| on_toggle(window, cx)),
                )
                .children(popover)
        });

        let close_btn = self.on_close.map(|on_close| {
            Button::new("commit-close-inspector", "")
                .icon(IconName::Close)
                .ghost()
                .compact()
                .square()
                .tooltip("Close commit details")
                .on_click(move |_, window, cx| on_close(window, cx))
        });

        let top_bar = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(PANE_BAR_H))
            .pl(px(SPACE_3))
            .pr(px(SPACE_2))
            .gap(px(SPACE_2))
            .border_b_1()
            .border_color(hsla(p.line))
            .bg(hsla(p.bg_panel))
            .children((!info.refs.is_empty()).then_some(refs_strip))
            .child(hash_pill)
            .child(div().flex_1().min_w(px(0.)))
            .children(actions_trigger)
            .children(close_btn);

        // 2. Notion-style Commit Identity Header + Single-Line Facts
        let mut identity = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(SPACE_2))
            .px(px(SPACE_4))
            .py(px(SPACE_3))
            .child(
                div()
                    .text_style(&TEXT_TITLE, cx)
                    .text_color(hsla(p.ink))
                    .child(info.subject.clone()),
            );
        if !info.body.is_empty() {
            identity = identity.child(
                div()
                    .id("commit-body")
                    .max_h(px(96.))
                    .overflow_y_scroll()
                    .text_style(&TEXT_BODY, cx)
                    .text_color(hsla(p.ink_muted))
                    .child(info.body.clone()),
            );
        }

        let initials = author_initials(&info.author);
        let date_label: SharedString = format_commit_date(&info.relative_date, &info.date).into();
        let full_date = info.date.clone();
        let mut facts = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(SPACE_1 + 2.0))
            .text_style(&TEXT_SMALL, cx)
            .text_color(hsla(p.ink_muted))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(SPACE_1 + 1.0))
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(18.))
                            .rounded_full()
                            .bg(hsla(p.bg_raised))
                            .border_1()
                            .border_color(hsla(p.line))
                            .text_style(&TEXT_LABEL, cx)
                            .text_color(hsla(p.ink_muted))
                            .child(initials),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight(500.0))
                            .text_color(hsla(p.ink))
                            .child(info.author.clone()),
                    ),
            )
            .child(div().text_color(hsla(p.line_control)).child("·"))
            .child(
                div()
                    .id("commit-date-label")
                    .flex_none()
                    .tooltip(move |_, cx| text_tooltip(full_date.clone(), cx))
                    .child(date_label),
            );

        if !info.parents.is_empty() {
            let mut parent_group = div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(SPACE_1 + 1.0))
                .child(if info.parents.len() > 1 {
                    "Parents"
                } else {
                    "Parent"
                });
            for (ix, parent) in info.parents.iter().enumerate() {
                let parent_full = parent.clone();
                let label = short_hash(parent).to_owned();
                let tip: SharedString = format!("Jump to parent commit {label}").into();
                let on_parent = self.on_select_parent.clone();
                let accent = hsla(p.accent);
                let pill_id = ElementId::from(("commit-parent-pill", ix));
                let handle = focus::handle(&pill_id, window, cx);
                let mut pill = div()
                    .id(pill_id)
                    .track_focus(&handle)
                    .tab_stop(on_parent.is_some())
                    .flex_none()
                    .flex()
                    .items_center()
                    .h(px(ROW_DIFF))
                    .px(px(SPACE_1 + 2.0))
                    .rounded(px(RADIUS_SM))
                    .bg(hsla(p.bg_app))
                    .border_1()
                    .border_color(hsla(p.line))
                    .text_style(&TEXT_CODE_SMALL, cx)
                    .text_color(hsla(p.ink_muted))
                    .tooltip(move |_, cx| text_tooltip(tip.clone(), cx))
                    .child(label);
                if let Some(on_parent) = on_parent {
                    pill = pill
                        .cursor_pointer()
                        .focus_visible(move |style| focus::inset_ring(style, ring))
                        .hover(move |s| {
                            s.bg(hover_bg).border_color(hover_border).text_color(accent)
                        })
                        .on_click(move |_, window, cx| {
                            on_parent(parent_full.clone(), window, cx);
                        });
                }
                parent_group = parent_group.child(pill);
            }
            facts = facts
                .child(div().text_color(hsla(p.line_control)).child("·"))
                .child(parent_group);
        }
        identity = identity.child(facts);

        // 3. Collapsible Flat Files Changed Block (matches Changes flat list!)
        let scroll = window
            .use_keyed_state("commit-files-scroll", cx, |_, _| {
                gpui::UniformListScrollHandle::new()
            })
            .read(cx)
            .clone();
        let files: Rc<[CommitFile]> = info.files.clone().into();
        let dupes: Rc<HashSet<String>> = Rc::new(duplicate_basenames(&files));
        let rows = files.clone();
        let list = uniform_list("commit-files", count, move |range, window, cx| {
            let p = cx.palette();
            let ring = focus::ring_color(cx);
            range
                .map(|index| {
                    let file = &rows[index];
                    let (dir, name) = split_repo_path(&file.path);
                    let show_dir = dupes.contains(name);
                    let full_path = file.path.clone();
                    let id = ElementId::from(("commit-file", index));
                    let handle = focus::handle(&id, window, cx);
                    let on_select = on_select.clone();
                    let hover = hsla(p.bg_hover);
                    let is_selected = selected == Some(index);
                    let mut name_row = div()
                        .flex()
                        .flex_1()
                        .min_w(px(0.))
                        .items_center()
                        .gap(px(SPACE_1 + 1.0))
                        .overflow_hidden()
                        .child({
                            let mut label = div()
                                .min_w(px(0.))
                                .truncate()
                                .text_style(&TEXT_BODY, cx)
                                .text_color(hsla(p.ink));
                            if is_selected {
                                label = label.font_weight(FontWeight(500.0));
                            }
                            label.child(name.to_owned())
                        });
                    if show_dir && let Some(dir) = dir {
                        name_row = name_row.child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .truncate()
                                .text_style(&TEXT_SMALL, cx)
                                .text_color(hsla(p.ink_faint))
                                .child(dir.to_owned()),
                        );
                    }
                    let mut row = div()
                        .id(id)
                        .track_focus(&handle)
                        .tab_stop(true)
                        .relative()
                        .flex()
                        .w_full()
                        .items_center()
                        .gap(px(SPACE_2))
                        .h(px(ROW_LIST))
                        .px(px(SPACE_2))
                        .rounded(px(RADIUS_MD))
                        .cursor_pointer()
                        .focus_visible(move |style| focus::ring(style, ring))
                        .tooltip(move |_, cx| text_tooltip(full_path.clone(), cx))
                        .child(
                            div()
                                .flex_none()
                                .w(px(LANE))
                                .text_style(&TEXT_CODE_SMALL, cx)
                                .font_weight(FontWeight(600.0))
                                .text_color(hsla(change_colour(&file.change, p)))
                                .child(letter(&file.change)),
                        )
                        .child(name_row)
                        .on_click(move |_, window, cx| on_select(index, window, cx));
                    if let Some(menu) = on_file_menu.clone() {
                        row = row.on_mouse_down(MouseButton::Right, move |event, window, cx| {
                            cx.stop_propagation();
                            menu(index, event.position, window, cx);
                        });
                    }
                    if is_selected {
                        row.bg(hsla(p.bg_raised))
                            .child(
                                div()
                                    .absolute()
                                    .left(px(0.))
                                    .top(px(SPACE_1))
                                    .bottom(px(SPACE_1))
                                    .w(px(focus::ACCENT_BAR_W))
                                    .rounded(px(RADIUS_SM))
                                    .bg(hsla(p.accent)),
                            )
                            .into_any_element()
                    } else {
                        row.hover(move |style| style.bg(hover)).into_any_element()
                    }
                })
                .collect()
        })
        .track_scroll(&scroll)
        .flex_1()
        .h_full();

        let files_header = {
            let mut header = div()
                .id("commit-files-header")
                .flex()
                .flex_none()
                .items_center()
                .h(px(30.))
                .px(px(SPACE_3))
                .gap(px(SPACE_2))
                .child(
                    Icon::new(if self.files_collapsed {
                        IconName::ChevronRight
                    } else {
                        IconName::ChevronDown
                    })
                    .small()
                    .color(p.ink_faint),
                )
                .child(
                    div()
                        .text_style(&TEXT_LABEL, cx)
                        .text_color(hsla(p.ink_faint))
                        .child("FILES CHANGED"),
                )
                .child(
                    div()
                        .flex_none()
                        .px(px(SPACE_1 + 1.0))
                        .rounded(px(RADIUS_SM))
                        .bg(hsla(p.bg_raised))
                        .text_style(&TEXT_SMALL, cx)
                        .text_color(hsla(p.ink_muted))
                        .child(count.to_string()),
                );
            if info.is_merge() {
                header = header.child(
                    div()
                        .text_style(&TEXT_SMALL, cx)
                        .text_color(hsla(p.ink_faint))
                        .child("· against the first parent"),
                );
            }
            if let Some(on_toggle) = self.on_toggle_files {
                header = header
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .on_click(move |_, window, cx| on_toggle(window, cx));
            }
            header
        };

        let files_body = (!self.files_collapsed).then(|| {
            if count == 0 {
                div()
                    .h(px(ROW_LIST))
                    .flex()
                    .items_center()
                    .px(px(SPACE_4))
                    .pb(px(SPACE_2))
                    .text_style(&TEXT_SMALL, cx)
                    .text_color(hsla(p.ink_muted))
                    .child("This commit changes no file.")
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(0.))
                    .px(px(SPACE_1 + 2.0))
                    .pb(px(SPACE_2))
                    .child(list)
                    .child(Scrollbar::new(
                        "commit-files-scrollbar",
                        scroll,
                        count,
                        ROW_LIST,
                    ))
                    .into_any_element()
            }
        });

        let mut files_block = div()
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(hsla(p.line))
            .child(files_header)
            .children(files_body);
        files_block = if self.files_collapsed {
            files_block.flex_none()
        } else {
            files_block.flex_1().min_h(px(0.))
        };

        let body = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .child(identity)
            .child(files_block);

        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h(px(0.))
            .bg(hsla(p.bg_panel))
            .child(top_bar)
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn the_subject_is_the_first_line_and_the_body_follows_the_blank_lines() {
        assert_eq!(
            split_message("Fix it\n\nBecause.\nMore.\n\n"),
            ("Fix it".to_owned(), "Because.\nMore.".to_owned())
        );
        assert_eq!(
            split_message("Only a subject\n"),
            ("Only a subject".into(), String::new())
        );
        assert_eq!(split_message(""), (String::new(), String::new()));
        // A body that starts right on the next line is kept whole.
        assert_eq!(split_message("S\nbody"), ("S".into(), "body".into()));
        // Windows line endings and trailing spaces.
        assert_eq!(
            split_message("S  \r\n\r\nline one\r\nline two\r\n"),
            ("S".into(), "line one\nline two".into())
        );
    }

    #[test]
    fn a_short_hash_is_seven_characters() {
        assert_eq!(short_hash("0123456789abcdef"), "0123456");
        assert_eq!(short_hash("abc"), "abc");
        assert_eq!(short_hash(""), "");
    }

    #[test]
    fn author_initials_handles_multi_single_and_empty_names() {
        assert_eq!(author_initials("Brendatama Akbar"), "BA");
        assert_eq!(author_initials("brendatamaar"), "BR");
        assert_eq!(author_initials("A"), "A");
        assert_eq!(author_initials("   "), "?");
    }

    #[test]
    fn commit_date_prefers_concise_relative_and_falls_back_to_full() {
        assert_eq!(
            format_commit_date("Yesterday", "2026-11-27 15:45 +07:00"),
            "Yesterday"
        );
        assert_eq!(
            format_commit_date("Nov 19", "2026-11-19 21:37 +07:00"),
            "Nov 19"
        );
        assert_eq!(
            format_commit_date("", "2026-11-19 21:37 +07:00"),
            "2026-11-19 21:37 +07:00"
        );
    }

    #[test]
    fn duplicate_basenames_flags_only_colliding_filenames() {
        let files = vec![
            CommitFile {
                path: "web/src/index.ts".into(),
                change: FileChange::Modified,
            },
            CommitFile {
                path: "server/src/index.ts".into(),
                change: FileChange::Modified,
            },
            CommitFile {
                path: "web/src/Home.astro".into(),
                change: FileChange::Added,
            },
        ];
        let dupes = duplicate_basenames(&files);
        assert!(dupes.contains("index.ts"));
        assert!(!dupes.contains("Home.astro"));
    }

    proptest! {
        /// Nothing but whitespace is lost, and the subject is one line.
        #[test]
        fn splitting_keeps_every_visible_character(message in "\\PC{0,200}(\n\\PC{0,40}){0,6}") {
            let (subject, body) = split_message(&message);
            prop_assert!(!subject.contains('\n') && !subject.contains('\r'));
            let visible = |text: &str| text.chars().filter(|c| !c.is_whitespace()).collect::<String>();
            prop_assert_eq!(visible(&message), visible(&format!("{subject}{body}")));
        }

        #[test]
        fn a_short_hash_never_splits_a_char(hash in "\\PC{0,20}") {
            let short = short_hash(&hash);
            prop_assert!(short.chars().count() <= 7);
            prop_assert!(hash.starts_with(short));
        }

        #[test]
        fn author_initials_is_always_non_empty(name in "\\PC{0,40}") {
            let initials = author_initials(&name);
            prop_assert!(!initials.is_empty());
        }
    }
}
