//! The diff viewer (backlog task 10): split and unified layouts of one
//! file's diff in a virtualized list, with line numbers, add and remove
//! colours, syntax colours and word-level change marks.
//!
//! It only renders what it is given (`Content`) and sends nothing back:
//! computing the diff and the highlight is the caller's job, on a
//! background thread. Rows are a fixed `row-diff` tall, so the list is a
//! `uniform_list`, and every row is built from data already in memory: the
//! syntax spans cover the whole file, so scrolling or dragging the
//! scrollbar never waits for a highlight.

use std::collections::BTreeSet;
use std::sync::Arc;

use diff::{DiffLine, DiffNote, Eol, LineKind, TextDiff};
use gpui::{
    AnyElement, App, Context, DispatchPhase, Div, ElementId, EventEmitter, FontWeight,
    HighlightStyle, InteractiveElement, IntoElement, ListAlignment, ListOffset, ListState,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, PathBuilder, Render,
    Role, ScrollDelta, ScrollEvent, SharedString, StatefulInteractiveElement, Styled, StyledText,
    Toggled, Window, canvas, deferred, div, list, point, px,
};
use highlight::{Capture, Span};
use tokens::{
    RADIUS_LG, RADIUS_MD, RADIUS_SM, ROW_DIFF, ROW_LIST, SIDEBAR, SPACE_1, SPACE_2, SPACE_3,
    SPACE_4, SPACE_6, SPACE_8, TEXT_BODY, TEXT_BODY_MEDIUM, TEXT_CODE, TEXT_CODE_SMALL, TEXT_SMALL,
    TOOLBAR, Theme,
};

use crate::code_text::{expand_tabs, expanded_offset, merge_styles};
use crate::components::{
    Banner, BannerKind, Button, Divider, Icon, IconName, MenuItem, Pill, PillTone, Segmented,
    menu_label, menu_surface, text_tooltip,
};
use crate::convert::hsla;
use crate::diff_rows::{Layout, Row, hunk_header, hunk_line_label, hunk_stats, rows};
use crate::focus;
use crate::resize::HANDLE_WIDTH;
use crate::scrollbar::{HorizontalScrollbar, Scrollbar};
use crate::status_tree::split_repo_path;
use crate::text::TextStyleExt;
use crate::theme::ThemeExt;

/// Width of the slot where line-staging checkboxes will go (task 11).
const SELECT_SLOT: f32 = 24.0;
/// Width of a line number column.
const NUMBER_W: f32 = 36.0;
/// Width of one digit of the code font (JetBrains Mono: 0.6 em at 13 px),
/// rounded up.
const DIGIT_W: f32 = 8.0;
/// Width of the `+` / `−` column.
const SIGN_W: f32 = 14.0;
const NO_NEWLINE: &str = "  \\ No newline at end of file";
const SPLIT_RATIO_MIN: f32 = 0.25;
const SPLIT_RATIO_MAX: f32 = 0.75;
/// Height of a hunk header row (generous enough for 24px action buttons).
const HUNK_HEADER_H: f32 = ROW_LIST + SPACE_1 + 2.0;

/// Clamps horizontal scroll offset to `[0, max(0, content_w - viewport_w)]`.
pub fn clamp_scroll_x(scroll_x: f32, content_w: f32, viewport_w: f32) -> f32 {
    if !scroll_x.is_finite() || !content_w.is_finite() || !viewport_w.is_finite() {
        return 0.0;
    }
    let max_scroll = (content_w - viewport_w).max(0.0);
    scroll_x.clamp(0.0, max_scroll)
}

/// Computes the left pane width in Split diff mode for a ratio clamped to `[0.25, 0.75]`.
pub fn split_left_width(total_w: f32, ratio: f32) -> f32 {
    if !total_w.is_finite() || total_w <= 1.0 {
        return 0.0;
    }
    let clamped = if ratio.is_finite() {
        ratio.clamp(SPLIT_RATIO_MIN, SPLIT_RATIO_MAX)
    } else {
        0.5
    };
    ((total_w - 1.0) * clamped).round()
}

/// What the viewer shows.
pub enum Content {
    /// Waiting for the diff to be computed.
    Loading,
    /// A message instead of a diff: no file selected, binary, not text.
    Message(SharedString),
    FileMessage {
        path: SharedString,
        text: SharedString,
        mode: StageMode,
    },
    Text(Box<DiffData>),
}

/// One file's diff, with the syntax spans of both sides.
/// What the diff can be used for: read only, or the source of a stage or an
/// unstage (the checkboxes and hunk buttons appear).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StageMode {
    #[default]
    ReadOnly,
    /// Index to worktree: selected changes can be staged.
    Stage,
    /// `HEAD` to index: selected changes can be unstaged.
    Unstage,
}

/// What a stage request needs to know about the sides the diff was made
/// from (see `shell::DiffInputs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputsMeta {
    pub based_on: invoke_core::IndexId,
    /// What `HEAD` was when the sides were read.
    pub head: invoke_core::Head,
    pub executable: bool,
    pub old_exists: bool,
    pub new_exists: bool,
    /// The git blob id of the worktree file's bytes (a discard expects it).
    pub new_blob: Option<invoke_core::Oid>,
}

/// A request from the diff: stage or unstage a part of the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiffEvent {
    /// Stage or unstage the entire file currently shown in the viewer.
    ToggleFile,
    /// Every change in the hunk (an index into the hunks as shown).
    Hunk { hunk: usize },
    /// The selected lines of one hunk.
    Lines { hunk: usize, lines: Vec<usize> },
    /// Throw away every unstaged change of the file (an unstaged diff only).
    DiscardFile,
    /// Throw away the unstaged changes of one hunk.
    DiscardHunk { hunk: usize },
    /// Throw away the selected unstaged lines of one hunk.
    DiscardLines { hunk: usize, lines: Vec<usize> },
    /// P10: request `git lfs pull` for the currently shown LFS pointer file.
    PullLfs,
    /// Open the Blame view for the currently shown file.
    Blame,
    /// Open the File History view for the currently shown file.
    FileHistory,
}

/// P10: Git LFS metadata shown as a badge and banner in the diff viewer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LfsDiffInfo {
    /// Human-readable summary (e.g. `"Git LFS pointer · 12.1 KiB · sha256:4d7a214614ab"`).
    pub summary: SharedString,
    /// True when the file in the worktree is still an un-smudged pointer.
    pub is_pointer: bool,
}

pub struct DiffData {
    pub path: SharedString,
    pub mode: StageMode,
    pub inputs: Option<InputsMeta>,
    pub lfs: Option<LfsDiffInfo>,
    pub diff: TextDiff,
    /// Spans over `diff.old` and `diff.new`; empty for plain text.
    pub old_spans: Arc<[Span]>,
    pub new_spans: Arc<[Span]>,
}

/// How many unchanged lines surround each change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Around {
    #[default]
    Three,
    Ten,
    WholeFile,
}

impl Around {
    const ALL: [Around; 3] = [Around::Three, Around::Ten, Around::WholeFile];

    fn lines(self) -> u32 {
        match self {
            Around::Three => 3,
            Around::Ten => 10,
            Around::WholeFile => u32::MAX,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Around::Three => "Compact",
            Around::Ten => "Expanded",
            Around::WholeFile => "Full file",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Around::Three => "Default surrounding context",
            Around::Ten => "Expanded surrounding context",
            Around::WholeFile => "Show every unchanged line",
        }
    }
}

pub struct DiffView {
    content: Content,
    layout: Layout,
    allow_split: bool,
    around: Around,
    rows: Vec<Row>,
    /// Width of a line number column: as many digits as the longest number.
    number_w: f32,
    /// Selected changed lines as (hunk, line), for line staging.
    selection: BTreeSet<(usize, usize)>,
    scroll: ListState,
    hunk_rows: Vec<usize>,
    navigated_hunk: usize,
    /// Horizontal pan offset in logical pixels (Unified view, or left side of Split).
    scroll_x: f32,
    /// Independent horizontal pan offset for the right side of Split view.
    scroll_x_right: f32,
    /// Widest rendered code line in logical pixels (all lines, for Unified).
    max_line_px: f32,
    /// Widest rendered code line on the left side of Split (`Context` / `Removed`).
    max_left_px: f32,
    /// Widest rendered code line on the right side of Split (`Context` / `Added`).
    max_right_px: f32,
    /// Measured origin x of the diff list viewport (to route Shift+Scroll to left/right split side).
    list_origin_x: f32,
    /// Measured width of the diff list viewport (excluding vertical scrollbar).
    list_w: f32,
    /// Left/right divider ratio for `Layout::Split` (`0.25..=0.75`).
    split_ratio: f32,
    /// Active drag state for the split divider: `(start_x, start_ratio)`.
    split_drag: Option<(f32, f32)>,
    /// When true, show Blame and File history buttons in the toolbar when a file is loaded.
    show_file_insights: bool,
    context_menu_open: bool,
    actions_menu_open: bool,
}

impl EventEmitter<DiffEvent> for DiffView {}

impl Default for DiffView {
    fn default() -> Self {
        Self::new()
    }
}

impl DiffView {
    pub fn new() -> Self {
        Self {
            content: Content::Message("No file selected".into()),
            layout: Layout::default(),
            allow_split: true,
            around: Around::default(),
            rows: Vec::new(),
            number_w: NUMBER_W,
            selection: BTreeSet::new(),
            scroll: ListState::new(0, ListAlignment::Top, px(200.)),
            hunk_rows: Vec::new(),
            navigated_hunk: 0,
            scroll_x: 0.0,
            scroll_x_right: 0.0,
            max_line_px: 0.0,
            max_left_px: 0.0,
            max_right_px: 0.0,
            list_origin_x: 0.0,
            list_w: 0.0,
            split_ratio: 0.5,
            split_drag: None,
            show_file_insights: false,
            context_menu_open: false,
            actions_menu_open: false,
        }
    }

    /// Shows compact Blame and File history triggers inside the diff toolbar.
    pub fn with_file_insights(mut self) -> Self {
        self.show_file_insights = true;
        self
    }

    /// Sets the initial diff layout (`Layout::Split` or `Layout::Unified`).
    pub fn with_layout(mut self, layout: Layout) -> Self {
        self.layout = if self.allow_split {
            layout
        } else {
            Layout::Unified
        };
        self
    }

    /// Sets the initial surrounding context (`Around::Three`, `Around::Ten`, or `Around::WholeFile`).
    pub fn with_around(mut self, around: Around) -> Self {
        self.around = around;
        self
    }

    /// Controls whether the `Split` layout option is available in the toolbar.
    /// When false, the viewer stays in `Unified` and hides the Split switcher.
    pub fn with_allow_split(mut self, allow: bool) -> Self {
        self.allow_split = allow;
        if !allow {
            self.layout = Layout::Unified;
        }
        self
    }

    pub fn set_allow_split(&mut self, allow: bool, cx: &mut Context<Self>) {
        if self.allow_split == allow {
            return;
        }
        self.allow_split = allow;
        if !allow && self.layout != Layout::Unified {
            self.layout = Layout::Unified;
            let hunk = self.navigated_hunk;
            self.rebuild();
            self.show_hunk(hunk, cx);
        }
        self.clamp_horizontal();
        cx.notify();
    }

    pub fn layout(&self) -> Layout {
        self.layout
    }

    pub fn set_content(&mut self, content: Content, cx: &mut Context<Self>) {
        self.content = content;
        self.selection.clear();
        self.scroll_x = 0.0;
        self.scroll_x_right = 0.0;
        self.context_menu_open = false;
        self.actions_menu_open = false;
        self.rebuild();
        self.scroll_to_top();
        cx.notify();
    }

    pub fn set_layout(&mut self, layout: Layout, cx: &mut Context<Self>) {
        let layout = if self.allow_split {
            layout
        } else {
            Layout::Unified
        };
        let had_menu = self.context_menu_open || self.actions_menu_open;
        self.context_menu_open = false;
        self.actions_menu_open = false;
        if self.layout != layout {
            self.layout = layout;
            let hunk = self.navigated_hunk;
            self.rebuild();
            self.clamp_horizontal();
            self.show_hunk(hunk, cx);
            cx.notify();
        } else if had_menu {
            cx.notify();
        }
    }

    fn unified_viewport_w(&self) -> f32 {
        if self.list_w <= 0.0 {
            return 0.0;
        }
        (self.list_w - (SELECT_SLOT + 2.0 * self.number_w + SIGN_W)).max(0.0)
    }

    fn split_side_viewport_w(&self, left: bool) -> f32 {
        if self.list_w <= 1.0 {
            return 0.0;
        }
        let left_w = split_left_width(self.list_w, self.split_ratio);
        let side_w = if left {
            left_w
        } else {
            (self.list_w - left_w - 1.0).max(0.0)
        };
        (side_w - (SELECT_SLOT + self.number_w + SIGN_W)).max(0.0)
    }

    fn clamp_horizontal(&mut self) {
        match self.layout {
            Layout::Unified => {
                self.scroll_x =
                    clamp_scroll_x(self.scroll_x, self.max_line_px, self.unified_viewport_w());
                self.scroll_x_right = 0.0;
            }
            Layout::Split => {
                self.scroll_x = clamp_scroll_x(
                    self.scroll_x,
                    self.max_left_px,
                    self.split_side_viewport_w(true),
                );
                self.scroll_x_right = clamp_scroll_x(
                    self.scroll_x_right,
                    self.max_right_px,
                    self.split_side_viewport_w(false),
                );
            }
        }
    }

    fn set_scroll_x(&mut self, next: f32, cx: &mut Context<Self>) {
        let (max_px, vp_w) = match self.layout {
            Layout::Unified => (self.max_line_px, self.unified_viewport_w()),
            Layout::Split => (self.max_left_px, self.split_side_viewport_w(true)),
        };
        let clamped = clamp_scroll_x(next, max_px, vp_w);
        if (clamped - self.scroll_x).abs() >= 0.5 {
            self.scroll_x = clamped;
            cx.notify();
        }
    }

    fn set_scroll_x_right(&mut self, next: f32, cx: &mut Context<Self>) {
        let clamped = clamp_scroll_x(next, self.max_right_px, self.split_side_viewport_w(false));
        if (clamped - self.scroll_x_right).abs() >= 0.5 {
            self.scroll_x_right = clamped;
            cx.notify();
        }
    }

    fn set_split_ratio(&mut self, ratio: f32, cx: &mut Context<Self>) {
        let clamped = ratio.clamp(SPLIT_RATIO_MIN, SPLIT_RATIO_MAX);
        if (clamped - self.split_ratio).abs() >= 0.002 {
            self.split_ratio = clamped;
            self.clamp_horizontal();
            cx.notify();
        }
    }

    pub fn set_around(&mut self, around: Around, cx: &mut Context<Self>) {
        let had_menu = self.context_menu_open || self.actions_menu_open;
        self.context_menu_open = false;
        self.actions_menu_open = false;
        if self.around != around {
            self.around = around;
            self.selection.clear();
            self.rebuild();
            self.scroll_to_top();
            cx.notify();
        } else if had_menu {
            cx.notify();
        }
    }

    fn toggle_context_menu(&mut self, cx: &mut Context<Self>) {
        self.context_menu_open = !self.context_menu_open;
        self.actions_menu_open = false;
        cx.notify();
    }

    fn toggle_actions_menu(&mut self, cx: &mut Context<Self>) {
        self.actions_menu_open = !self.actions_menu_open;
        self.context_menu_open = false;
        cx.notify();
    }

    fn scroll_to_top(&self) {
        self.scroll.scroll_to(ListOffset {
            item_ix: 0,
            offset_in_item: px(0.),
        });
    }

    /// Recomputes the hunks for the chosen context and the rows for the layout.
    fn rebuild(&mut self) {
        self.navigated_hunk = 0;
        self.hunk_rows.clear();
        let Content::Text(data) = &mut self.content else {
            self.rows.clear();
            self.scroll.reset(0);
            self.max_line_px = 0.0;
            self.max_left_px = 0.0;
            self.max_right_px = 0.0;
            return;
        };
        if data.diff.note.is_none() {
            data.diff.hunks = data.diff.hunks_with_context(self.around.lines());
        }
        self.rows = rows(&data.diff, self.layout);
        self.scroll.reset(self.rows.len());
        self.number_w = number_width(&data.diff);
        let (mut max_all, mut max_left, mut max_right) = (0usize, 0usize, 0usize);
        for l in data.diff.hunks.iter().flat_map(|h| h.lines.iter()) {
            let extra = if l.eol == Eol::None {
                NO_NEWLINE.len()
            } else {
                0
            };
            let len = expand_tabs(data.diff.line_text(l)).chars().count() + extra;
            max_all = max_all.max(len);
            match l.kind {
                LineKind::Context => {
                    max_left = max_left.max(len);
                    max_right = max_right.max(len);
                }
                LineKind::Removed => max_left = max_left.max(len),
                LineKind::Added => max_right = max_right.max(len),
            }
        }
        let to_px = |chars: usize| {
            if chars == 0 {
                0.0
            } else {
                chars as f32 * DIGIT_W + SPACE_4
            }
        };
        self.max_line_px = to_px(max_all);
        self.max_left_px = to_px(max_left);
        self.max_right_px = to_px(max_right);
        self.hunk_rows.extend(
            self.rows
                .iter()
                .enumerate()
                .filter_map(|(index, row)| matches!(row, Row::HunkHeader { .. }).then_some(index)),
        );
    }

    fn show_hunk(&mut self, hunk: usize, cx: &mut Context<Self>) {
        if let Some(&row) = self.hunk_rows.get(hunk) {
            self.navigated_hunk = hunk;
            self.scroll.scroll_to(ListOffset {
                item_ix: row,
                offset_in_item: px(0.),
            });
            cx.notify();
        }
    }

    fn render_toolbar(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let ring = focus::ring_color(cx);
        let mut left = div()
            .flex()
            .flex_1()
            .min_w(px(SIDEBAR / 2.0))
            .items_center()
            .gap(px(SPACE_2))
            .overflow_hidden();
        let mode = match &self.content {
            Content::Text(data) => data.mode,
            Content::FileMessage { mode, .. } => *mode,
            _ => StageMode::ReadOnly,
        };
        left = left.children(match mode {
            StageMode::Stage => Some(Pill::new("Unstaged").compact()),
            StageMode::Unstage => Some(Pill::new("Staged").tone(PillTone::Success).compact()),
            StageMode::ReadOnly => None,
        });
        let file_path = match &self.content {
            Content::Text(data) => Some(data.path.clone()),
            Content::FileMessage { path, .. } => Some(path.clone()),
            _ => None,
        };
        if let Some(path) = file_path {
            let (dir, name) = split_repo_path(path.as_ref());
            let mut crumb = div().flex().min_w(px(0.)).items_center().overflow_hidden();
            if let Some(dir) = dir {
                crumb = crumb
                    .child(
                        div()
                            .min_w(px(0.))
                            .truncate()
                            .text_style(&TEXT_BODY, cx)
                            .text_color(hsla(p.ink_muted))
                            .child(dir.to_owned()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_style(&TEXT_BODY, cx)
                            .text_color(hsla(p.ink_faint))
                            .child("/"),
                    );
            }
            crumb = crumb.child(
                div()
                    .flex_none()
                    .text_style(&TEXT_BODY_MEDIUM, cx)
                    .font_weight(FontWeight(600.0))
                    .text_color(hsla(p.ink))
                    .child(name.to_owned()),
            );
            left = left.child(crumb);
        }
        if let Content::Text(data) = &self.content {
            let stats = data.diff.stats;
            left = left
                .children(data.lfs.as_ref().map(|_| Pill::new("LFS").compact()))
                .child(
                    div()
                        .flex_none()
                        .text_style(&TEXT_CODE_SMALL, cx)
                        .text_color(hsla(p.add_ink))
                        .child(format!("+{}", stats.added)),
                )
                .child(
                    div()
                        .flex_none()
                        .text_style(&TEXT_CODE_SMALL, cx)
                        .text_color(hsla(p.remove_ink))
                        .child(format!("−{}", stats.removed)),
                );
        }
        let layout_view = cx.entity();
        let has_file = matches!(self.content, Content::Text(_) | Content::FileMessage { .. });
        let can_discard = match &self.content {
            Content::Text(data) => data.mode == StageMode::Stage,
            Content::FileMessage { mode, .. } => *mode == StageMode::Stage,
            _ => false,
        };
        let show_insights = self.show_file_insights && has_file;

        // Compact context dropdown ("3 lines ▾") instead of a wide 3-way segmented control.
        let toggle_ctx = cx.entity();
        let close_ctx = cx.entity();
        let ctx_id = ElementId::from("diff-context-menu");
        let ctx_handle = focus::handle(&ctx_id, window, cx);
        let hover_bg = hsla(p.bg_hover);
        let hover_ink = hsla(p.ink);
        let mut ctx_trigger = div()
            .id(ctx_id)
            .track_focus(&ctx_handle)
            .tab_stop(true)
            .flex()
            .items_center()
            .gap(px(SPACE_1 + 2.0))
            .h(px(ROW_LIST))
            .px(px(SPACE_3 - 2.0))
            .rounded(px(RADIUS_MD))
            .border_1()
            .border_color(hsla(if self.context_menu_open {
                p.line_control
            } else {
                p.line
            }))
            .bg(hsla(if self.context_menu_open {
                p.bg_hover
            } else {
                p.bg_raised
            }))
            .text_style(&TEXT_BODY_MEDIUM, cx)
            .text_color(hsla(p.ink))
            .cursor_pointer()
            .focus_visible(move |style| focus::inset_ring(style, ring))
            .tooltip(|_, cx| text_tooltip("Diff context".into(), cx))
            .on_click(move |_, _, cx| {
                toggle_ctx.update(cx, |view, cx| view.toggle_context_menu(cx));
            })
            .child(Icon::new(IconName::Lines).small().color(p.ink_muted))
            .child(self.around.label())
            .child(
                Icon::new(if self.context_menu_open {
                    IconName::ChevronUp
                } else {
                    IconName::ChevronDown
                })
                .small()
                .color(p.ink_muted),
            );
        if !self.context_menu_open {
            ctx_trigger = ctx_trigger.hover(move |s| s.bg(hover_bg).text_color(hover_ink));
        }

        let ctx_popover = self.context_menu_open.then(|| {
            let mut menu = menu_surface("diff-context-popover", SIDEBAR - SPACE_4, cx)
                .absolute()
                .top(px(ROW_LIST + SPACE_1))
                .right(px(0.))
                .on_mouse_down_out(move |_, _, cx| {
                    cx.stop_propagation();
                    close_ctx.update(cx, |view, cx| {
                        view.context_menu_open = false;
                        cx.notify();
                    });
                })
                .child(menu_label("DIFF CONTEXT", cx));
            for (index, around) in Around::ALL.into_iter().enumerate() {
                let active = around == self.around;
                let pick = cx.entity();
                menu = menu.child(
                    MenuItem::new(("diff-around-opt", index), IconName::Lines, around.label())
                        .description(around.description())
                        .active(active)
                        .on_click(move |_, _, cx| {
                            pick.update(cx, |view, cx| view.set_around(around, cx));
                        }),
                );
            }
            deferred(menu)
        });

        // Secondary file actions menu ("⋯": Blame, File history, Discard file).
        let actions_menu = (show_insights || can_discard).then(|| {
            let toggle_actions = cx.entity();
            let close_actions = cx.entity();
            let blame_view = cx.entity();
            let history_view = cx.entity();
            let discard_view = cx.entity();
            let popover = self.actions_menu_open.then(|| {
                let mut menu = menu_surface("diff-actions-popover", SIDEBAR, cx)
                    .absolute()
                    .top(px(ROW_LIST + SPACE_1))
                    .right(px(0.))
                    .on_mouse_down_out(move |_, _, cx| {
                        cx.stop_propagation();
                        close_actions.update(cx, |view, cx| {
                            view.actions_menu_open = false;
                            cx.notify();
                        });
                    })
                    .child(menu_label("FILE ACTIONS", cx));
                if show_insights {
                    menu = menu
                        .child(
                            MenuItem::new("diff-file-blame", IconName::FileText, "Blame")
                                .description("View line-by-line authorship")
                                .on_click(move |_, _, cx| {
                                    blame_view.update(cx, |view, cx| {
                                        view.actions_menu_open = false;
                                        cx.emit(DiffEvent::Blame);
                                        cx.notify();
                                    });
                                }),
                        )
                        .child(
                            MenuItem::new("diff-file-history", IconName::History, "File history")
                                .description("Browse commits touching this file")
                                .on_click(move |_, _, cx| {
                                    history_view.update(cx, |view, cx| {
                                        view.actions_menu_open = false;
                                        cx.emit(DiffEvent::FileHistory);
                                        cx.notify();
                                    });
                                }),
                        );
                }
                if show_insights && can_discard {
                    menu = menu.child(div().py(px(SPACE_1 / 2.0)).child(Divider::horizontal()));
                }
                if can_discard {
                    menu = menu.child(
                        MenuItem::new("diff-discard-file", IconName::Trash, "Discard file")
                            .description("Revert unstaged edits in this file")
                            .danger()
                            .on_click(move |_, _, cx| {
                                discard_view.update(cx, |view, cx| {
                                    view.actions_menu_open = false;
                                    cx.emit(DiffEvent::DiscardFile);
                                    cx.notify();
                                });
                            }),
                    );
                }
                deferred(menu)
            });

            div()
                .relative()
                .flex_none()
                .child(
                    Button::new("diff-actions-menu", "")
                        .icon(IconName::More)
                        .tooltip("File actions")
                        .ghost()
                        .square()
                        .on_click(move |_, _, cx| {
                            toggle_actions.update(cx, |view, cx| view.toggle_actions_menu(cx));
                        }),
                )
                .children(popover)
        });

        let toggle_file_btn = (mode != StageMode::ReadOnly).then(|| {
            let toggle_view = cx.entity();
            let label = match mode {
                StageMode::Stage => "Stage",
                StageMode::Unstage => "Unstage",
                StageMode::ReadOnly => "",
            };
            Button::new("diff-toggle-file", label).on_click(move |_, _, cx| {
                toggle_view.update(cx, |_, cx| cx.emit(DiffEvent::ToggleFile));
            })
        });
        let is_text = matches!(self.content, Content::Text(_));

        let controls = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(SPACE_2))
            .children(toggle_file_btn)
            .children(is_text.then(|| {
                div()
                    .relative()
                    .flex_none()
                    .child(ctx_trigger)
                    .children(ctx_popover)
            }))
            .children((is_text && self.allow_split).then(|| {
                Segmented::new(
                    "diff-layout",
                    vec!["Split".into(), "Unified".into()],
                    match self.layout {
                        Layout::Split => 0,
                        Layout::Unified => 1,
                    },
                    move |index, _, cx| {
                        layout_view.update(cx, |view, cx| {
                            view.set_layout(
                                if index == 0 {
                                    Layout::Split
                                } else {
                                    Layout::Unified
                                },
                                cx,
                            )
                        })
                    },
                )
            }))
            .children(actions_menu);
        let count = self.hunk_rows.len();
        let hunk = self.navigated_hunk;
        let previous = cx.entity();
        let next = cx.entity();
        file_toolbar(cx)
            .child(left)
            .child(controls)
            .children((count > 1).then(|| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_1))
                    .child(
                        Button::new("previous-hunk", "Previous change")
                            .ghost()
                            .disabled(hunk == 0)
                            .on_click(move |_, _, cx| {
                                previous.update(cx, |view, cx| {
                                    view.show_hunk(hunk.saturating_sub(1), cx);
                                })
                            }),
                    )
                    .child(
                        div()
                            .text_style(&TEXT_SMALL, cx)
                            .text_color(hsla(p.ink_muted))
                            .child(format!("{} / {count}", hunk + 1)),
                    )
                    .child(
                        Button::new("next-hunk", "Next change")
                            .ghost()
                            .disabled(hunk + 1 >= count)
                            .on_click(move |_, _, cx| {
                                next.update(cx, |view, cx| {
                                    view.show_hunk(hunk + 1, cx);
                                })
                            }),
                    )
            }))
    }

    fn message(&self, text: SharedString, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .text_style(&TEXT_BODY, cx)
            .text_color(hsla(cx.palette().ink_muted))
            .child(text)
            .into_any_element()
    }

    /// One row of the list. Word-level marks are computed on demand for hunks
    /// that scroll into view.
    fn render_row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Content::Text(data) = &mut self.content else {
            return div().h(px(ROW_DIFF));
        };
        match self.rows.get(index) {
            Some(Row::Unified { hunk, .. }) | Some(Row::Split { hunk, .. }) => {
                data.diff.fill_inline(*hunk);
            }
            _ => {}
        }
        let theme = cx.ui_theme().theme();
        let p = cx.palette();
        let ring = focus::ring_color(cx);
        let view = cx.entity();
        let data = &*data;
        let rows = &self.rows;
        let selection = &self.selection;
        let number_w = self.number_w;
        let scroll_x = self.scroll_x;
        let scroll_x_right = self.scroll_x_right;
        let total_hunks = self.hunk_rows.len();
        let active_hunk = (total_hunks > 1).then_some(self.navigated_hunk);
        let split_left = (self.layout == Layout::Split && self.list_w > 1.0)
            .then(|| split_left_width(self.list_w, self.split_ratio));
        match rows.get(index) {
            Some(Row::HunkHeader { hunk }) => hunk_row(
                data,
                &view,
                selection,
                p,
                ring,
                *hunk,
                total_hunks,
                active_hunk == Some(*hunk),
                window,
                cx,
            ),
            Some(Row::Unified { hunk, line }) => unified_row(
                data,
                &view,
                selection,
                number_w,
                scroll_x,
                active_hunk == Some(*hunk),
                theme,
                p,
                ring,
                *hunk,
                *line,
                window,
                cx,
            ),
            Some(Row::Split { hunk, left, right }) => split_row(
                data,
                &view,
                selection,
                number_w,
                scroll_x,
                scroll_x_right,
                split_left,
                active_hunk == Some(*hunk),
                theme,
                p,
                ring,
                *hunk,
                *left,
                *right,
                window,
                cx,
            ),
            None => div().h(px(ROW_DIFF)),
        }
    }
}

/// The shared header surface for the diff, blame, and file history.
pub fn file_toolbar(cx: &App) -> Div {
    div()
        .flex()
        .flex_wrap()
        .flex_none()
        .items_center()
        .gap(px(SPACE_2))
        .min_h(px(TOOLBAR))
        .w_full()
        .px(px(SPACE_4))
        .py(px(SPACE_1))
        .border_b_1()
        .border_color(hsla(cx.palette().line))
}

impl Render for DiffView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let body: AnyElement = match &self.content {
            Content::Loading => self.message("Reading the diff…".into(), cx),
            Content::Message(text) => self.message(text.clone(), cx),
            Content::FileMessage { path, text, mode } => {
                let (_, name) = split_repo_path(path.as_ref());
                let name = name.to_owned();
                let path = path.clone();
                let text = text.clone();
                let mode = *mode;
                let toggle_view = cx.entity();
                let discard_view = cx.entity();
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
                            .items_center()
                            .gap(px(SPACE_3))
                            .w(px(SIDEBAR + SPACE_8 * 4.0))
                            .max_w_full()
                            .p(px(SPACE_8))
                            .rounded(px(RADIUS_LG))
                            .border_1()
                            .border_color(hsla(p.line))
                            .bg(hsla(p.bg_app))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(TOOLBAR))
                                    .rounded(px(RADIUS_MD))
                                    .border_1()
                                    .border_color(hsla(p.line))
                                    .bg(hsla(p.bg_raised))
                                    .child(Icon::new(IconName::FileText).color(p.accent)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(SPACE_1))
                                    .child(
                                        div()
                                            .text_style(&TEXT_BODY_MEDIUM, cx)
                                            .font_weight(FontWeight(600.0))
                                            .text_color(hsla(p.ink))
                                            .child(name),
                                    )
                                    .child(
                                        div()
                                            .text_style(&TEXT_CODE_SMALL, cx)
                                            .text_color(hsla(p.ink_faint))
                                            .child(path),
                                    ),
                            )
                            .child(
                                div()
                                    .text_style(&TEXT_SMALL, cx)
                                    .text_color(hsla(p.ink_muted))
                                    .text_center()
                                    .child(text),
                            )
                            .children((mode != StageMode::ReadOnly).then(|| {
                                let label = match mode {
                                    StageMode::Stage => "Stage file",
                                    StageMode::Unstage => "Unstage file",
                                    StageMode::ReadOnly => "",
                                };
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(SPACE_2))
                                    .pt(px(SPACE_1))
                                    .child(
                                        Button::new("file-msg-toggle", label).primary().on_click(
                                            move |_, _, cx| {
                                                toggle_view.update(cx, |_, cx| {
                                                    cx.emit(DiffEvent::ToggleFile)
                                                });
                                            },
                                        ),
                                    )
                                    .children((mode == StageMode::Stage).then(|| {
                                        Button::new("file-msg-discard", "Discard file")
                                            .danger_ghost()
                                            .on_click(move |_, _, cx| {
                                                discard_view.update(cx, |_, cx| {
                                                    cx.emit(DiffEvent::DiscardFile)
                                                });
                                            })
                                    }))
                            })),
                    )
                    .into_any_element()
            }
            Content::Text(data) if data.diff.is_empty() => {
                self.message("No differences".into(), cx)
            }
            Content::Text(data) => {
                let lfs_banner = data.lfs.as_ref().map(|lfs| {
                    let pull_view = cx.entity();
                    let mut banner = Banner::new(BannerKind::Warning, lfs.summary.clone());
                    if lfs.is_pointer {
                        banner = banner.action(Button::new("diff-lfs-pull", "Pull LFS").on_click(
                            move |_, _, cx| {
                                pull_view.update(cx, |_, cx| cx.emit(DiffEvent::PullLfs))
                            },
                        ));
                    }
                    banner
                });
                let note = match data.diff.note {
                    Some(DiffNote::TooExpensive) => Some(Banner::new(
                        BannerKind::Warning,
                        "This diff was too expensive to compute, so the whole file is shown as replaced.",
                    )),
                    Some(DiffNote::InputTooLarge) => Some(Banner::new(
                        BannerKind::Warning,
                        "This file is over 4 GiB and cannot be diffed.",
                    )),
                    None => None,
                };
                let has_banners = lfs_banner.is_some() || note.is_some();
                let banner_strip = has_banners.then(|| {
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .gap(px(SPACE_2))
                        .px(px(SPACE_3))
                        .py(px(SPACE_2))
                        .border_b_1()
                        .border_color(hsla(p.line))
                        .children(lfs_banner)
                        .children(note)
                });
                let list = list(
                    self.scroll.clone(),
                    cx.processor(|this, index, window, cx| {
                        this.render_row(index, window, cx).into_any_element()
                    }),
                )
                .flex_1()
                .h_full();
                let hunks = self.hunk_rows.len();
                let code_rows = self.rows.len().saturating_sub(hunks);
                let content_height = hunks as f32 * HUNK_HEADER_H + code_rows as f32 * ROW_DIFF;
                let measure_view = cx.entity();
                let drag_move_view = cx.entity();
                let drag_up_view = cx.entity();
                let wheel_view = cx.entity();
                let split_down_view = cx.entity();
                let hscroll_view = cx.entity();
                let split_left = (self.layout == Layout::Split && self.list_w > 1.0)
                    .then(|| split_left_width(self.list_w, self.split_ratio));
                let dragging_split = self.split_drag.is_some();
                let accent = hsla(p.accent);
                let split_divider = split_left.map(|left_w| {
                    let bar_w = if dragging_split {
                        focus::ACCENT_BAR_W
                    } else {
                        1.0
                    };
                    let bar_color = if dragging_split { p.accent } else { p.line };
                    div()
                        .id("diff-split-resize")
                        .group("diff-split-handle")
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px((left_w - HANDLE_WIDTH / 2.0).max(0.0)))
                        .w(px(HANDLE_WIDTH))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_col_resize()
                        .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            split_down_view.update(cx, |view, cx| {
                                if event.click_count >= 2 {
                                    view.split_drag = None;
                                    view.set_split_ratio(0.5, cx);
                                } else {
                                    view.split_drag =
                                        Some((f32::from(event.position.x), view.split_ratio));
                                    cx.notify();
                                }
                            });
                        })
                        .child(
                            div()
                                .w(px(bar_w))
                                .h_full()
                                .bg(hsla(bar_color))
                                .group_hover("diff-split-handle", move |s| {
                                    s.w(px(focus::ACCENT_BAR_W)).bg(accent)
                                }),
                        )
                });

                let hscroll_row = match self.layout {
                    Layout::Unified => {
                        let viewport_w = self.unified_viewport_w();
                        let show = self.list_w > 0.0 && self.max_line_px > viewport_w + 1.0;
                        let content_w = if viewport_w > 0.0 {
                            self.list_w + (self.max_line_px - viewport_w).max(0.0)
                        } else {
                            self.max_line_px
                        };
                        show.then(|| {
                            div()
                                .flex()
                                .flex_none()
                                .w_full()
                                .child(div().flex_1().min_w(px(0.)).child(
                                    HorizontalScrollbar::new(
                                        "diff-hscrollbar",
                                        self.scroll_x,
                                        content_w,
                                        move |next, _, cx| {
                                            hscroll_view
                                                .update(cx, |view, cx| view.set_scroll_x(next, cx));
                                        },
                                    ),
                                ))
                                .child(
                                    div()
                                        .flex_none()
                                        .w(px(crate::scrollbar::WIDTH))
                                        .h(px(crate::scrollbar::WIDTH))
                                        .border_t_1()
                                        .border_color(hsla(p.line))
                                        .bg(hsla(p.bg_panel)),
                                )
                        })
                    }
                    Layout::Split => {
                        let left_w = split_left.unwrap_or(0.0);
                        let right_w = (self.list_w - left_w - 1.0).max(0.0);
                        let left_vp = self.split_side_viewport_w(true);
                        let right_vp = self.split_side_viewport_w(false);
                        let left_over = self.max_left_px > left_vp + 1.0;
                        let right_over = self.max_right_px > right_vp + 1.0;
                        let show = self.list_w > 1.0 && (left_over || right_over);
                        let left_content_w = if left_vp > 0.0 {
                            left_w + (self.max_left_px - left_vp).max(0.0)
                        } else {
                            self.max_left_px
                        };
                        let right_content_w = if right_vp > 0.0 {
                            right_w + (self.max_right_px - right_vp).max(0.0)
                        } else {
                            self.max_right_px
                        };
                        let hscroll_right = cx.entity();
                        show.then(|| {
                            div()
                                .flex()
                                .flex_none()
                                .w_full()
                                .child(div().flex_none().w(px(left_w)).child(
                                    HorizontalScrollbar::new(
                                        "diff-hscrollbar-left",
                                        self.scroll_x,
                                        left_content_w,
                                        move |next, _, cx| {
                                            hscroll_view
                                                .update(cx, |view, cx| view.set_scroll_x(next, cx));
                                        },
                                    ),
                                ))
                                .child(
                                    div()
                                        .flex_none()
                                        .w(px(1.))
                                        .h(px(crate::scrollbar::WIDTH))
                                        .bg(hsla(p.line)),
                                )
                                .child(div().flex_1().min_w(px(0.)).child(
                                    HorizontalScrollbar::new(
                                        "diff-hscrollbar-right",
                                        self.scroll_x_right,
                                        right_content_w,
                                        move |next, _, cx| {
                                            hscroll_right.update(cx, |view, cx| {
                                                view.set_scroll_x_right(next, cx)
                                            });
                                        },
                                    ),
                                ))
                                .child(
                                    div()
                                        .flex_none()
                                        .w(px(crate::scrollbar::WIDTH))
                                        .h(px(crate::scrollbar::WIDTH))
                                        .border_t_1()
                                        .border_color(hsla(p.line))
                                        .bg(hsla(p.bg_panel)),
                                )
                        })
                    }
                };

                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .children(banner_strip)
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_h(px(0.))
                            .on_scroll(move |event: &ScrollEvent, _, cx| {
                                let delta_px = match event.delta {
                                    ScrollDelta::Pixels(pt) => {
                                        let dx = f32::from(pt.x);
                                        if dx.abs() > 0.1 {
                                            -dx
                                        } else if event.modifiers.shift {
                                            -f32::from(pt.y)
                                        } else {
                                            0.0
                                        }
                                    }
                                    ScrollDelta::Lines(pt) => {
                                        if pt.x.abs() > 0.01 {
                                            -pt.x * DIGIT_W * 4.0
                                        } else if event.modifiers.shift {
                                            -pt.y * DIGIT_W * 4.0
                                        } else {
                                            0.0
                                        }
                                    }
                                };
                                if delta_px.abs() > 0.1 {
                                    let pointer_x = f32::from(event.position.x);
                                    wheel_view.update(cx, |view, cx| {
                                        if view.layout == Layout::Split
                                            && view.list_w > 1.0
                                            && pointer_x
                                                > view.list_origin_x
                                                    + split_left_width(
                                                        view.list_w,
                                                        view.split_ratio,
                                                    )
                                        {
                                            view.set_scroll_x_right(
                                                view.scroll_x_right + delta_px,
                                                cx,
                                            );
                                        } else {
                                            view.set_scroll_x(view.scroll_x + delta_px, cx);
                                        }
                                    });
                                }
                            })
                            .child(
                                div()
                                    .relative()
                                    .flex()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .h_full()
                                    .child(list)
                                    .child(
                                        canvas(
                                            move |bounds, _, cx| {
                                                let w = f32::from(bounds.size.width);
                                                let ox = f32::from(bounds.origin.x);
                                                measure_view.update(cx, |view, cx| {
                                                    let moved =
                                                        (view.list_origin_x - ox).abs() >= 0.5;
                                                    let resized = (view.list_w - w).abs() >= 0.5;
                                                    if moved {
                                                        view.list_origin_x = ox;
                                                    }
                                                    if resized {
                                                        view.list_w = w;
                                                        view.clamp_horizontal();
                                                        cx.notify();
                                                    }
                                                });
                                            },
                                            move |_, _, window, _| {
                                                let move_v = drag_move_view.clone();
                                                window.on_mouse_event(
                                                    move |event: &MouseMoveEvent, phase, _, cx| {
                                                        if phase != DispatchPhase::Bubble {
                                                            return;
                                                        }
                                                        let drag = move_v.read(cx).split_drag;
                                                        let Some((start_x, start_ratio)) = drag
                                                        else {
                                                            return;
                                                        };
                                                        if !event.dragging() {
                                                            move_v.update(cx, |view, cx| {
                                                                view.split_drag = None;
                                                                cx.notify();
                                                            });
                                                            return;
                                                        }
                                                        let total_w = move_v.read(cx).list_w;
                                                        if total_w > 1.0 {
                                                            let dx = f32::from(event.position.x)
                                                                - start_x;
                                                            let next = start_ratio + dx / total_w;
                                                            move_v.update(cx, |view, cx| {
                                                                view.set_split_ratio(next, cx);
                                                            });
                                                        }
                                                    },
                                                );
                                                let up_v = drag_up_view.clone();
                                                window.on_mouse_event(
                                                    move |event: &MouseUpEvent, phase, _, cx| {
                                                        if phase == DispatchPhase::Bubble
                                                            && event.button == MouseButton::Left
                                                        {
                                                            up_v.update(cx, |view, cx| {
                                                                if view.split_drag.take().is_some()
                                                                {
                                                                    cx.notify();
                                                                }
                                                            });
                                                        }
                                                    },
                                                );
                                            },
                                        )
                                        .absolute()
                                        .size_full(),
                                    )
                                    .children(split_divider),
                            )
                            .child(Scrollbar::for_list(
                                "diff-scrollbar",
                                self.scroll.clone(),
                                content_height,
                            )),
                    )
                    .children(hscroll_row)
                    .into_any_element()
            }
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(hsla(p.bg_panel))
            .child(self.render_toolbar(window, cx))
            .child(body)
    }
}

#[derive(Clone, Copy)]
enum HunkBtnKind {
    Secondary,
    Primary,
    Danger,
}

#[allow(clippy::too_many_arguments)]
fn hunk_action_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    tooltip: Option<String>,
    kind: HunkBtnKind,
    p: &tokens::Palette,
    ring: gpui::Hsla,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Stateful<Div> {
    let id = id.into();
    let label = label.into();
    let handle = focus::handle(&id, window, cx);
    let hover_bg = hsla(p.bg_hover);
    let hover_border = hsla(p.line_control);
    let remove_bg = hsla(p.remove_bg);
    let danger_border = hsla(p.danger);
    let mut btn = div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .track_focus(&handle)
        .tab_stop(true)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .h(px(SPACE_6))
        .px(px(SPACE_2 + 2.0))
        .rounded(px(RADIUS_MD))
        .text_style(&TEXT_SMALL, cx)
        .font_weight(FontWeight(500.0))
        .whitespace_nowrap()
        .cursor_pointer()
        .focus_visible(move |style| focus::inset_ring(style, ring))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| on_click(window, cx))
        .child(label);
    btn = match kind {
        HunkBtnKind::Secondary => btn
            .bg(hsla(p.bg_panel))
            .border_1()
            .border_color(hsla(p.line))
            .text_color(hsla(p.ink))
            .hover(move |s| s.bg(hover_bg).border_color(hover_border)),
        HunkBtnKind::Primary => btn
            .bg(hsla(p.accent))
            .text_color(hsla(p.on_accent))
            .hover(|s| s.opacity(0.9)),
        HunkBtnKind::Danger => btn
            .bg(hsla(p.bg_panel))
            .border_1()
            .border_color(hsla(p.line))
            .text_color(hsla(p.danger))
            .hover(move |s| s.bg(remove_bg).border_color(danger_border)),
    };
    if let Some(tip) = tooltip {
        let tip: SharedString = tip.into();
        btn = btn.tooltip(move |_, cx| text_tooltip(tip.clone(), cx));
    }
    btn
}

#[allow(clippy::too_many_arguments)]
fn hunk_row(
    data: &DiffData,
    view: &gpui::Entity<DiffView>,
    selection: &BTreeSet<(usize, usize)>,
    p: &tokens::Palette,
    ring: gpui::Hsla,
    hunk: usize,
    total_hunks: usize,
    active: bool,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let h = &data.diff.hunks[hunk];
    let raw_header: SharedString = hunk_header(h).into();
    let label = hunk_line_label(h);
    let (added, removed) = hunk_stats(h);

    let mut row = div()
        .relative()
        .flex()
        .items_center()
        .gap(px(SPACE_2))
        .h(px(HUNK_HEADER_H))
        .w_full()
        .px(px(SPACE_3))
        .bg(hsla(p.bg_raised))
        .border_t_1()
        .border_b_1()
        .border_color(hsla(p.line))
        .text_style(&TEXT_SMALL, cx)
        .text_color(hsla(if active { p.ink } else { p.ink_muted }));
    if active {
        row = row.child(
            div()
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .w(px(focus::ACCENT_BAR_W))
                .bg(hsla(p.accent)),
        );
    }
    if total_hunks > 1 {
        let nav_view = view.clone();
        row = row
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                nav_view.update(cx, |view, cx| view.show_hunk(hunk, cx));
            });
    }
    let mut range_el = div()
        .id(ElementId::from(("hunk-range-label", hunk)))
        .flex_1()
        .min_w(px(0.))
        .truncate()
        .tooltip(move |_, cx| text_tooltip(raw_header.clone(), cx))
        .child(label);
    if active {
        range_el = range_el.font_weight(FontWeight(500.0));
    }
    row = row
        .children((total_hunks > 1).then(|| {
            div()
                .flex_none()
                .px(px(SPACE_1 + 1.0))
                .rounded(px(RADIUS_SM))
                .bg(hsla(if active { p.accent } else { p.bg_panel }))
                .text_style(&TEXT_SMALL, cx)
                .font_weight(FontWeight(if active { 600.0 } else { 500.0 }))
                .text_color(hsla(if active { p.on_accent } else { p.ink_faint }))
                .child(format!("{} / {total_hunks}", hunk + 1))
        }))
        .child(range_el)
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(SPACE_1 + 2.0))
                .text_style(&TEXT_CODE_SMALL, cx)
                .children(
                    (added > 0)
                        .then(|| div().text_color(hsla(p.add_ink)).child(format!("+{added}"))),
                )
                .children((removed > 0).then(|| {
                    div()
                        .text_color(hsla(p.remove_ink))
                        .child(format!("−{removed}"))
                })),
        );
    let verb = match data.mode {
        StageMode::ReadOnly => return row,
        StageMode::Stage => "Stage",
        StageMode::Unstage => "Unstage",
    };
    let selected = selection.range((hunk, 0)..(hunk + 1, 0)).count();
    let all_view = view.clone();
    row = row.child(hunk_action_button(
        ("hunk-all", hunk),
        format!("{verb} hunk"),
        Some(format!("{verb} all changes in this hunk")),
        HunkBtnKind::Secondary,
        p,
        ring,
        move |_, cx| all_view.update(cx, |view, cx| view.request_hunk(hunk, cx)),
        window,
        cx,
    ));
    if selected > 0 {
        let lines_view = view.clone();
        let tip = match data.mode {
            StageMode::Stage => "Stage only the selected lines in this hunk".into(),
            StageMode::Unstage => "Unstage the unchecked lines in this hunk".into(),
            StageMode::ReadOnly => String::new(),
        };
        row = row.child(hunk_action_button(
            ("hunk-lines", hunk),
            format!("{verb} selected ({selected})"),
            Some(tip),
            HunkBtnKind::Primary,
            p,
            ring,
            move |_, cx| lines_view.update(cx, |view, cx| view.request_lines(hunk, cx)),
            window,
            cx,
        ));
    }
    if data.mode == StageMode::Stage {
        if selected > 0 {
            let discard_view = view.clone();
            row = row.child(hunk_action_button(
                ("hunk-discard-lines", hunk),
                format!("Discard selected ({selected})"),
                Some("Discard only the selected lines in this hunk".into()),
                HunkBtnKind::Danger,
                p,
                ring,
                move |_, cx| {
                    discard_view.update(cx, |view, cx| view.request_discard_lines(hunk, cx))
                },
                window,
                cx,
            ));
        }
        let discard_view = view.clone();
        row = row.child(hunk_action_button(
            ("hunk-discard", hunk),
            "Discard hunk",
            Some("Discard all unstaged changes in this hunk".into()),
            HunkBtnKind::Danger,
            p,
            ring,
            move |_, cx| discard_view.update(cx, |view, cx| view.request_discard_hunk(hunk, cx)),
            window,
            cx,
        ));
    }
    row
}

/// Whether a changed line's gutter checkbox appears checked:
/// - In `StageMode::Stage` (unstaged), lines start unchecked and checking marks them to stage.
/// - In `StageMode::Unstage` (staged), lines start checked (already staged) and unchecking marks
///   them to unstage.
pub fn line_checkbox_checked(mode: StageMode, selected: bool) -> bool {
    match mode {
        StageMode::Stage => selected,
        StageMode::Unstage => !selected,
        StageMode::ReadOnly => false,
    }
}

/// The checkbox slot of a changed line; context lines and read-only diffs
/// have an empty slot.
#[allow(clippy::too_many_arguments)]
fn select_cell(
    data: &DiffData,
    view: &gpui::Entity<DiffView>,
    selection: &BTreeSet<(usize, usize)>,
    p: &tokens::Palette,
    ring: gpui::Hsla,
    hunk: usize,
    line: usize,
    kind: LineKind,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Div {
    let slot = div()
        .flex_none()
        .w(px(SELECT_SLOT))
        .flex()
        .items_center()
        .justify_center();
    if data.mode == StageMode::ReadOnly || kind == LineKind::Context {
        return slot;
    }
    let selected = selection.contains(&(hunk, line));
    let on = line_checkbox_checked(data.mode, selected);
    let change = &data.diff.hunks[hunk].lines[line];
    let action = match data.mode {
        StageMode::Stage => "Select",
        StageMode::Unstage => "Unstage",
        StageMode::ReadOnly => "",
    };
    let label = if let Some(number) = change.new_no {
        format!("{action} added line {number}")
    } else {
        format!(
            "{action} removed line {}",
            change.old_no.unwrap_or_default()
        )
    };
    let view = view.clone();
    let id = ElementId::from((SharedString::from(format!("line-check-{hunk}")), line));
    let handle = focus::handle(&id, window, cx);
    let mark = hsla(p.on_accent);
    let accent = hsla(p.accent);
    let hover_bg = hsla(p.bg_hover);
    let mut box_el = div()
        .id(id)
        .role(Role::CheckBox)
        .aria_label(label)
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .track_focus(&handle)
        .tab_stop(true)
        .flex()
        .items_center()
        .justify_center()
        .size(px(SPACE_3 + 2.0))
        .rounded(px(RADIUS_SM - 1.0))
        .border_1()
        .border_color(hsla(if on { p.accent } else { p.line_control }))
        .bg(hsla(if on { p.accent } else { p.bg_panel }))
        .cursor_pointer()
        .focus_visible(move |style| focus::inset_ring(style, ring))
        .on_click(move |_, _, cx| view.update(cx, |view, cx| view.toggle_line(hunk, line, cx)))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    if !on {
                        return;
                    }
                    let mut path = PathBuilder::stroke(px(1.75));
                    let (x, y) = (bounds.origin.x, bounds.origin.y);
                    let (w, h) = (bounds.size.width, bounds.size.height);
                    path.move_to(point(x + w * 0.18, y + h * 0.52));
                    path.line_to(point(x + w * 0.42, y + h * 0.74));
                    path.line_to(point(x + w * 0.82, y + h * 0.28));
                    if let Ok(path) = path.build() {
                        window.paint_path(path, mark);
                    }
                },
            )
            .size_full(),
        );
    box_el = if on {
        box_el.hover(|style| style.opacity(0.9))
    } else {
        box_el.hover(move |style| style.bg(hover_bg).border_color(accent))
    };
    slot.child(box_el)
}

/// The width of the line number columns: room for the longest number the
/// hunks show, at least three digits.
fn number_width(diff: &TextDiff) -> f32 {
    let longest = diff
        .hunks
        .iter()
        .map(|h| (h.old_start + h.old_len).max(h.new_start + h.new_len))
        .max()
        .unwrap_or(0);
    let digits = longest.to_string().len().max(3);
    digits as f32 * DIGIT_W + SPACE_2
}

/// The fill behind a line of `kind`.
fn fill(kind: LineKind, p: &tokens::Palette) -> tokens::Rgba {
    match kind {
        LineKind::Added => p.add_bg,
        LineKind::Removed => p.remove_bg,
        LineKind::Context => p.bg_panel,
    }
}

fn sign(kind: LineKind) -> &'static str {
    match kind {
        LineKind::Added => "+",
        LineKind::Removed => "−",
        LineKind::Context => "",
    }
}

fn sign_color(kind: LineKind, p: &tokens::Palette) -> tokens::Rgba {
    match kind {
        LineKind::Added => p.add_ink,
        LineKind::Removed => p.remove_ink,
        LineKind::Context => p.ink_faint,
    }
}

fn gutter_fill(kind: LineKind, p: &tokens::Palette) -> Option<tokens::Rgba> {
    match kind {
        LineKind::Added => Some(p.add_bg_strong),
        LineKind::Removed => Some(p.remove_bg_strong),
        LineKind::Context => None,
    }
}

fn gutter_edge(kind: LineKind, p: &tokens::Palette) -> Option<gpui::Hsla> {
    match kind {
        LineKind::Added => Some(hsla(p.add_ink).opacity(0.55)),
        LineKind::Removed => Some(hsla(p.remove_ink).opacity(0.55)),
        LineKind::Context => None,
    }
}

fn number_cell(number: Option<u32>, width: f32, kind: LineKind, p: &tokens::Palette) -> Div {
    let color = match kind {
        LineKind::Added => p.add_ink,
        LineKind::Removed => p.remove_ink,
        LineKind::Context => p.ink_faint,
    };
    div()
        .flex_none()
        .w(px(width))
        .whitespace_nowrap()
        .pr(px(SPACE_2))
        .text_right()
        .text_color(hsla(color))
        .child(number.map(|n| n.to_string()).unwrap_or_default())
}

fn sign_cell(kind: LineKind, p: &tokens::Palette) -> Div {
    div()
        .flex_none()
        .w(px(SIGN_W))
        .text_center()
        .font_weight(FontWeight(600.0))
        .text_color(hsla(sign_color(kind, p)))
        .child(sign(kind))
}

fn gutter_shell(kind: LineKind, p: &tokens::Palette) -> Div {
    let mut shell = div().relative().flex().flex_none().h_full();
    if let Some(bg) = gutter_fill(kind, p) {
        shell = shell.bg(hsla(bg));
    }
    if let Some(edge) = gutter_edge(kind, p) {
        shell = shell.child(
            div()
                .absolute()
                .right_0()
                .top_0()
                .bottom_0()
                .w(px(focus::ACCENT_BAR_W))
                .bg(edge),
        );
    }
    shell
}

fn base_row(cx: &gpui::App) -> Div {
    div()
        .flex()
        .h(px(ROW_DIFF))
        .w_full()
        .text_style(&TEXT_CODE, cx)
}

#[allow(clippy::too_many_arguments)]
fn unified_row(
    data: &DiffData,
    view: &gpui::Entity<DiffView>,
    selection: &BTreeSet<(usize, usize)>,
    nw: f32,
    scroll_x: f32,
    active_hunk: bool,
    theme: Theme,
    p: &tokens::Palette,
    ring: gpui::Hsla,
    hunk: usize,
    line: usize,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Div {
    let l = &data.diff.hunks[hunk].lines[line];
    let gutter = gutter_shell(l.kind, p)
        .child(select_cell(
            data, view, selection, p, ring, hunk, line, l.kind, window, cx,
        ))
        .child(number_cell(l.old_no, nw, l.kind, p))
        .child(number_cell(l.new_no, nw, l.kind, p))
        .child(sign_cell(l.kind, p));
    base_row(cx)
        .relative()
        .bg(hsla(fill(l.kind, p)))
        .children(active_hunk.then(|| {
            div()
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .w(px(focus::ACCENT_BAR_W))
                .bg(hsla(p.accent))
        }))
        .child(gutter)
        .child(code_cell(data, theme, p, l, scroll_x))
}

#[allow(clippy::too_many_arguments)]
fn split_row(
    data: &DiffData,
    view: &gpui::Entity<DiffView>,
    selection: &BTreeSet<(usize, usize)>,
    nw: f32,
    scroll_x_left: f32,
    scroll_x_right: f32,
    split_left: Option<f32>,
    active_hunk: bool,
    theme: Theme,
    p: &tokens::Palette,
    ring: gpui::Hsla,
    hunk: usize,
    left: Option<usize>,
    right: Option<usize>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> Div {
    let lines = &data.diff.hunks[hunk].lines;
    let half = |index: Option<usize>,
                left_side: bool,
                fixed_w: Option<f32>,
                scroll_x: f32,
                window: &mut Window,
                cx: &mut gpui::App|
     -> Div {
        let size_div = |d: Div| match fixed_w {
            Some(w) => d.flex_none().w(px(w)).overflow_hidden(),
            None => d.flex_1().min_w(px(0.)).overflow_hidden(),
        };
        let Some(index) = index else {
            // Nothing on this side: a blank cell.
            return size_div(div().h_full().bg(hsla(p.bg_app)));
        };
        let l = &lines[index];
        let number = if left_side { l.old_no } else { l.new_no };
        let gutter = gutter_shell(l.kind, p)
            .child(select_cell(
                data, view, selection, p, ring, hunk, index, l.kind, window, cx,
            ))
            .child(number_cell(number, nw, l.kind, p))
            .child(sign_cell(l.kind, p));
        size_div(div().flex().h_full().bg(hsla(fill(l.kind, p))))
            .child(gutter)
            .child(code_cell(data, theme, p, l, scroll_x))
    };
    let left_half = half(left, true, split_left, scroll_x_left, window, cx);
    let right_half = half(right, false, None, scroll_x_right, window, cx);
    base_row(cx)
        .relative()
        .children(active_hunk.then(|| {
            div()
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .w(px(focus::ACCENT_BAR_W))
                .bg(hsla(p.accent))
        }))
        .child(left_half)
        .child(div().flex_none().w(px(1.)).h_full().bg(hsla(p.line)))
        .child(right_half)
}

/// The text of one line, coloured and with its word-level changes marked.
fn code_cell(
    data: &DiffData,
    theme: Theme,
    p: &tokens::Palette,
    line: &DiffLine,
    scroll_x: f32,
) -> Div {
    let raw = data.diff.line_text(line);
    let text = expand_tabs(raw);
    let has_tabs = text.len() != raw.len();
    let shift = |offset: usize| {
        if has_tabs {
            expanded_offset(raw, offset)
        } else {
            offset
        }
    };

    let spans = match line.kind {
        LineKind::Removed => &data.old_spans,
        _ => &data.new_spans,
    };
    let absolute = line.text.as_range();
    let syntax: Vec<_> = highlight::spans_in(spans, absolute.clone())
        .iter()
        .filter_map(|span| {
            let start = span.start.max(absolute.start) - absolute.start;
            let end = span.end.min(absolute.end) - absolute.start;
            (start < end).then(|| (shift(start)..shift(end), span.capture))
        })
        .collect();
    let changed: Vec<_> = line
        .inline
        .as_ref()
        .map(|inline| {
            inline
                .0
                .iter()
                .map(|range| shift(range.start as usize)..shift(range.end as usize))
                .collect()
        })
        .unwrap_or_default();

    let strong = match line.kind {
        LineKind::Added => Some(hsla(p.add_bg_strong)),
        LineKind::Removed => Some(hsla(p.remove_bg_strong)),
        LineKind::Context => None,
    };
    let mut highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> =
        merge_styles(text.len(), &syntax, &changed)
            .into_iter()
            .map(|(range, style)| {
                let style = HighlightStyle {
                    color: style.capture.map(|c: Capture| hsla(c.token(theme))),
                    background_color: if style.changed { strong } else { None },
                    ..Default::default()
                };
                (range, style)
            })
            .collect();

    let mut text = text;
    if line.eol == Eol::None {
        let start = text.len();
        text.push_str(NO_NEWLINE);
        highlights.push((
            start..text.len(),
            HighlightStyle {
                color: Some(hsla(p.ink_faint)),
                font_weight: Some(FontWeight(400.0)),
                ..Default::default()
            },
        ));
    }

    div()
        .flex_1()
        .min_w(px(0.))
        .pl(px(SPACE_2))
        .overflow_hidden()
        .child(
            div()
                .ml(px(-scroll_x))
                .whitespace_nowrap()
                .text_color(hsla(p.ink))
                .child(StyledText::new(text).with_highlights(highlights)),
        )
}

/// Diffs two texts for the viewer, with no syntax colours yet. CPU only:
/// call it off the UI thread (a large file takes tens of milliseconds).
pub fn compute(path: &str, old: &str, new: &str) -> DiffData {
    DiffData {
        path: path.to_owned().into(),
        mode: StageMode::ReadOnly,
        inputs: None,
        lfs: None,
        diff: diff::diff_text(old, new, &diff::DiffOptions::default()),
        old_spans: Arc::from(Vec::new()),
        new_spans: Arc::from(Vec::new()),
    }
}

/// The syntax spans of both sides (`old` and `new` are `diff.old` and
/// `diff.new`), parsed whole so highlighting is
/// right across hunk boundaries. Plain text (no grammar for `path`, a file
/// over the size limit) gives empty lists. CPU only, and slow on a huge
/// file (about 0.7 s for 1.5 MB of Rust): call it off the UI thread and
/// deliver the result with [`DiffView::set_spans`]. The two sides are parsed
/// at the same time.
pub fn highlight_sides(path: &str, old: &str, new: &str) -> (Arc<[Span]>, Arc<[Span]>) {
    let first_line = new.lines().next().or_else(|| old.lines().next());
    let Some(language) = highlight::detect(path, None, first_line) else {
        return (Arc::from(Vec::new()), Arc::from(Vec::new()));
    };
    let parse = |text: &str| -> Arc<[Span]> {
        highlight::highlight(language, text, &|| false)
            .map(Arc::from)
            .unwrap_or_else(|_| Arc::from(Vec::new()))
    };
    std::thread::scope(|scope| {
        let old_spans = scope.spawn(|| parse(old));
        let new_spans = parse(new);
        (
            old_spans.join().unwrap_or_else(|_| Arc::from(Vec::new())),
            new_spans,
        )
    })
}

impl DiffView {
    /// Adds the syntax colours once they are ready. The spans must be those
    /// of the diff currently shown (see [`highlight_sides`]); the caller
    /// drops results for a file that is no longer selected.
    pub fn set_spans(&mut self, old: Arc<[Span]>, new: Arc<[Span]>, cx: &mut Context<Self>) {
        if let Content::Text(data) = &mut self.content {
            data.old_spans = old;
            data.new_spans = new;
            cx.notify();
        }
    }
}

impl DiffView {
    /// Shows new content for the same file (a refresh): the scroll position
    /// is kept, where [`DiffView::set_content`] goes back to the top.
    pub fn replace_content(&mut self, content: Content, cx: &mut Context<Self>) {
        self.content = content;
        self.selection.clear();
        self.rebuild();
        cx.notify();
    }
}

impl DiffView {
    /// The diff on show, with what a stage request needs.
    pub fn data(&self) -> Option<&DiffData> {
        match &self.content {
            Content::Text(data) => Some(data),
            _ => None,
        }
    }

    /// The selected lines of `hunk`, in order.
    pub fn selected_lines(&self, hunk: usize) -> Vec<usize> {
        self.selection
            .range((hunk, 0)..(hunk + 1, 0))
            .map(|(_, line)| *line)
            .collect()
    }

    fn toggle_line(&mut self, hunk: usize, line: usize, cx: &mut Context<Self>) {
        if !self.selection.remove(&(hunk, line)) {
            self.selection.insert((hunk, line));
        }
        cx.notify();
    }

    fn request_hunk(&mut self, hunk: usize, cx: &mut Context<Self>) {
        self.selection.clear();
        cx.emit(DiffEvent::Hunk { hunk });
        cx.notify();
    }

    fn request_discard_hunk(&mut self, hunk: usize, cx: &mut Context<Self>) {
        self.selection.clear();
        cx.emit(DiffEvent::DiscardHunk { hunk });
        cx.notify();
    }

    fn request_discard_lines(&mut self, hunk: usize, cx: &mut Context<Self>) {
        let lines = self.selected_lines(hunk);
        self.selection.clear();
        if !lines.is_empty() {
            cx.emit(DiffEvent::DiscardLines { hunk, lines });
        }
        cx.notify();
    }

    fn request_lines(&mut self, hunk: usize, cx: &mut Context<Self>) {
        let lines = self.selected_lines(hunk);
        self.selection.clear();
        if !lines.is_empty() {
            cx.emit(DiffEvent::Lines { hunk, lines });
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn scroll_x_clamps_to_available_overflow() {
        assert_eq!(clamp_scroll_x(50.0, 200.0, 400.0), 0.0);
        assert_eq!(clamp_scroll_x(-20.0, 600.0, 400.0), 0.0);
        assert_eq!(clamp_scroll_x(120.0, 600.0, 400.0), 120.0);
        assert_eq!(clamp_scroll_x(500.0, 600.0, 400.0), 200.0);
    }

    #[test]
    fn split_left_width_stays_within_quarter_bounds() {
        assert_eq!(split_left_width(801.0, 0.5), 400.0);
        assert_eq!(split_left_width(801.0, 0.0), 200.0);
        assert_eq!(split_left_width(801.0, 1.0), 600.0);
    }

    #[test]
    fn line_checkbox_reflects_staged_state_and_selection() {
        assert!(!line_checkbox_checked(StageMode::Stage, false));
        assert!(line_checkbox_checked(StageMode::Stage, true));
        assert!(line_checkbox_checked(StageMode::Unstage, false));
        assert!(!line_checkbox_checked(StageMode::Unstage, true));
        assert!(!line_checkbox_checked(StageMode::ReadOnly, false));
        assert!(!line_checkbox_checked(StageMode::ReadOnly, true));
    }

    proptest! {
        #[test]
        fn scroll_x_is_always_in_valid_range(
            scroll in -5000.0f32..5000.0,
            content in 0.0f32..5000.0,
            viewport in 0.0f32..5000.0,
        ) {
            let clamped = clamp_scroll_x(scroll, content, viewport);
            prop_assert!(clamped >= 0.0);
            prop_assert!(clamped <= (content - viewport).max(0.0) + 0.01);
        }

        #[test]
        fn split_left_width_always_leaves_room_for_both_sides(
            total in 40.0f32..4000.0,
            ratio in -2.0f32..3.0,
        ) {
            let left = split_left_width(total, ratio);
            prop_assert!(left >= 0.0);
            prop_assert!(left < total);
        }
    }
}
