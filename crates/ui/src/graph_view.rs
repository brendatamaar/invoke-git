//! The commit graph view (backlog task 18): a fixed-height virtualized list
//! with lanes, compact ref labels, subject, author, compact date and short
//! hash. Each visible row draws its own slice of the lanes with a canvas, so
//! the cost depends only on the rows on screen.
//!
//! When the working tree has uncommitted changes, a dashed virtual "Working
//! tree" node sits pinned at the top of the graph above `HEAD` and opens the
//! Changes view when clicked.
//!
//! The view holds the lane layout (`graph::Layout`) and renders it; it reads
//! nothing from disk. Pages of commits arrive with [`GraphView::push_page`];
//! the subject, author and date of the visible rows (and a buffer) are asked
//! for with [`GraphEvent::NeedMeta`] and delivered with
//! [`GraphView::set_meta`], so the UI thread never waits for a commit read.

use std::collections::HashMap;
use std::fmt::Display;
use std::ops::Range;

use gpui::{
    AnyElement, BorderStyle, Bounds, Context, Corners, Div, Edges, ElementId, Entity, EventEmitter,
    FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement, PathBuilder,
    Pixels, Point, Render, SharedString, StatefulInteractiveElement, Styled,
    UniformListScrollHandle, Window, anchored, canvas, deferred, div, fill, point, px, quad, size,
    uniform_list,
};
use graph::{Edge, Layout, Row};
use tokens::{
    LANE, RADIUS_SM, ROW_DIFF, ROW_GRAPH, SPACE_1, SPACE_2, SPACE_3, SPACE_4, TEXT_BODY,
    TEXT_CODE_SMALL, TEXT_SMALL,
};

use crate::components::{Icon, IconName};
use crate::convert::hsla;
use crate::focus;
use crate::ref_labels::{LabelKind, RefLabel};
use crate::resize::{ResizeEdge, ResizeHandle};
use crate::scrollbar::Scrollbar;
use crate::text::TextStyleExt;
use crate::theme::ThemeExt;

/// More lanes than this are collapsed into a `+N` marker (spec: "capped at
/// 16 lanes").
pub const MAX_LANES: u16 = 16;
const GRAPH_PAD: f32 = SPACE_2;
const STROKE: f32 = 2.0;
const DOT_R: f32 = 4.5;
const DATE_W: f32 = 82.0;
/// The narrowest the graph column gets, so its title fits.
const GRAPH_MIN_W: f32 = LANE * 4.0;
/// The Branch / Tag column on the left of the graph.
const LABELS_W: f32 = tokens::SIDEBAR * 0.5;
/// How far the user may drag each resizable column.
const LABELS_RANGE: (f32, f32) = (72.0, 360.0);
const GRAPH_MAX_W: f32 = 480.0;
const DATE_RANGE: (f32, f32) = (56.0, 160.0);

/// The widths of the fixed columns; the commit message takes the rest.
#[derive(Clone, Copy)]
struct Cols {
    labels: f32,
    graph: f32,
    date: f32,
}
/// A commit's avatar: the dot grown to hold the author's initials. It stays
/// narrower than two lanes, so it never covers a neighbouring lane's line.
const AVATAR: f32 = ROW_DIFF + 2.0;
// The lines of the lanes either side run at lane_x(c ± 1): out of reach.
const _: () = assert!(AVATAR / 2.0 < LANE);
const REMOTE_PILL_MAX_W: f32 = 104.0;
/// Rows whose metadata is requested together.
const CHUNK: usize = 128;
/// How far beyond the visible rows metadata is requested.
const AHEAD: usize = 512;
/// Labels shown in a row's Branch / Tag column; the rest show as a `+N`
/// chip and expand on hover. The same on every row, selected or not: the
/// selected row is usually `HEAD`, the one with the most refs.
const ROW_LABELS: usize = 1;

/// Room for the `+N` marker after a capped graph column.
const MARKER_W: f32 = 40.0;

/// Width of the graph column for `lanes` columns: at most [`MAX_LANES`]
/// lanes are drawn, and a history with more gets room for the `+N` marker.
pub fn graph_width(lanes: u16) -> f32 {
    let marker = if lanes > MAX_LANES { MARKER_W } else { 0.0 };
    f32::from(lanes.min(MAX_LANES)) * LANE + 2.0 * GRAPH_PAD + marker
}

/// The x of a lane's centre, from the left of the graph column.
pub fn lane_x(column: u16) -> f32 {
    GRAPH_PAD + f32::from(column) * LANE + LANE / 2.0
}

/// Which way the `HEAD` row is when it is off screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offscreen {
    Above,
    Below,
}

/// Where `HEAD` is relative to the rows on screen, from the list's scroll
/// position (`top` px down from the first row, `height` px tall). `head_row`
/// is its list row; `None` when it is not loaded yet, which is below. A
/// viewport not laid out yet (no height) shows nothing.
pub fn head_offscreen(head_row: Option<usize>, top: f32, height: f32) -> Option<Offscreen> {
    if height <= 0.0 {
        return None;
    }
    let Some(row) = head_row else {
        return Some(Offscreen::Below);
    };
    let (row_top, row_bottom) = (row as f32 * ROW_GRAPH, (row + 1) as f32 * ROW_GRAPH);
    // Half a row showing counts as visible: the user can see where it is.
    if row_bottom - ROW_GRAPH / 2.0 <= top {
        Some(Offscreen::Above)
    } else if row_top + ROW_GRAPH / 2.0 >= top + height {
        Some(Offscreen::Below)
    } else {
        None
    }
}

/// One pill: a name, and icons for where the branch lives (this clone, the
/// remote, or both). A tag lives in neither sense and has no icon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowLabel {
    /// `Remote` only for a remote branch with no local twin on the commit.
    pub kind: LabelKind,
    /// The branch name; `origin/` is dropped, since the cloud says it.
    pub name: String,
    pub local: bool,
    pub remote: bool,
    /// The remote branch by its short name (`origin/x`) when the branch is
    /// on a remote: what checking it out starts from.
    pub remote_ref: Option<String>,
}

/// Folds `origin/<branch>` into `<branch>` when both are on the commit, so
/// a branch in step with origin is one pill with two icons instead of two
/// pills. A branch only on origin is named without the `origin/`; a branch
/// on another remote keeps that remote's name, as the cloud alone would
/// not tell which remote it is.
pub fn compact_row_labels(labels: &[RefLabel]) -> Vec<RowLabel> {
    let is_local = |label: &RefLabel| matches!(label.kind, LabelKind::Current | LabelKind::Local);
    let on_origin = |branch: &str| {
        labels
            .iter()
            .find(|other| {
                other.kind == LabelKind::Remote
                    && other.name.strip_prefix("origin/") == Some(branch)
            })
            .map(|other| other.name.clone())
    };
    let has_local = |branch: &str| {
        labels
            .iter()
            .any(|other| is_local(other) && other.name == branch)
    };
    labels
        .iter()
        .filter_map(|label| match label.kind {
            LabelKind::Current | LabelKind::Local => {
                let remote_ref = on_origin(&label.name);
                Some(RowLabel {
                    kind: label.kind,
                    name: label.name.clone(),
                    local: true,
                    remote: remote_ref.is_some(),
                    remote_ref,
                })
            }
            LabelKind::Remote => match label.name.strip_prefix("origin/") {
                Some(branch) if has_local(branch) => None,
                Some(branch) => Some(RowLabel {
                    kind: LabelKind::Remote,
                    name: branch.to_owned(),
                    local: false,
                    remote: true,
                    remote_ref: Some(label.name.clone()),
                }),
                None => Some(RowLabel {
                    kind: LabelKind::Remote,
                    name: label.name.clone(),
                    local: false,
                    remote: true,
                    remote_ref: Some(label.name.clone()),
                }),
            },
            LabelKind::Tag => Some(RowLabel {
                kind: LabelKind::Tag,
                name: label.name.clone(),
                local: false,
                remote: false,
                remote_ref: None,
            }),
        })
        .collect()
}

/// What a row shows besides its graph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowMeta {
    pub subject: SharedString,
    /// Shown as the initials in the commit's avatar, and named on hover.
    pub author: SharedString,
    /// Named on hover beside the author.
    pub co_authors: Vec<SharedString>,
    pub date: SharedString,
}

/// What hovering a commit's avatar says: its author, then who it credits.
pub fn avatar_tooltip(author: &str, co_authors: &[SharedString]) -> String {
    if co_authors.is_empty() {
        return author.to_owned();
    }
    let names = co_authors
        .iter()
        .map(|name| name.as_ref())
        .collect::<Vec<_>>()
        .join(", ");
    format!("{author}\nCo-authored by {names}")
}

pub enum GraphEvent {
    /// These rows are (or are about to be) on screen and have no metadata.
    NeedMeta(Range<usize>),
    /// The user selected a row.
    Selected(usize),
    /// The user clicked the dashed "Working tree" node at the top of the graph.
    OpenWorkingChanges,
    /// The user picked a branch in a row's expanded labels: check it out
    /// (the listener decides what that means for its kind).
    CheckoutLabel {
        row: usize,
        label: RowLabel,
    },
    RowMenu {
        row: usize,
        position: Point<Pixels>,
    },
}

enum Status {
    Loading,
    Ready,
    /// The walk finished and found no commits.
    Empty,
    Failed(SharedString),
}

pub struct GraphView<I> {
    layout: Layout<I>,
    ids: Vec<I>,
    meta: Vec<Option<RowMeta>>,
    /// One flag per [`CHUNK`] rows: metadata asked for.
    requested: Vec<bool>,
    labels: HashMap<String, Vec<RefLabel>>,
    head: Option<I>,
    working_changes: usize,
    selected: Option<(usize, I)>,
    pending_selection: Option<I>,
    hover: Option<usize>,
    /// The row whose labels are expanded over the rows below it (hovered).
    labels_open: Option<usize>,
    /// A refresh walk is running: the old graph stays until its first page.
    refreshing: bool,
    status: Status,
    /// The widest row so far, in columns: the graph column's width.
    max_width: u16,
    /// Column widths the user dragged; `graph_w` is `None` while it follows
    /// the widest row.
    labels_w: f32,
    graph_w: Option<f32>,
    date_w: f32,
    scroll: UniformListScrollHandle,
}

impl<I: Copy + Eq + Display + 'static> EventEmitter<GraphEvent> for GraphView<I> {}

impl<I: Copy + Eq + Display + 'static> Default for GraphView<I> {
    fn default() -> Self {
        Self::new()
    }
}

impl<I: Copy + Eq + Display + 'static> GraphView<I> {
    pub fn new() -> Self {
        Self {
            layout: Layout::new(),
            ids: Vec::new(),
            meta: Vec::new(),
            requested: Vec::new(),
            labels: HashMap::new(),
            head: None,
            working_changes: 0,
            selected: None,
            pending_selection: None,
            hover: None,
            labels_open: None,
            refreshing: false,
            status: Status::Loading,
            max_width: 0,
            labels_w: LABELS_W,
            graph_w: None,
            date_w: DATE_W,
            scroll: UniformListScrollHandle::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub fn id_at(&self, row: usize) -> Option<&I> {
        self.ids.get(row)
    }

    pub fn selected(&self) -> Option<(usize, &I)> {
        self.selected.as_ref().map(|(row, id)| (*row, id))
    }

    /// Shows a dashed virtual "Working tree" node above `HEAD` when `count > 0`.
    pub fn set_working_changes(&mut self, count: usize, cx: &mut Context<Self>) {
        if self.working_changes != count {
            self.working_changes = count;
            cx.notify();
        }
    }

    fn working_offset(&self) -> usize {
        usize::from(self.working_changes > 0)
    }

    /// Starts over (a new repo, or the first load): everything is dropped.
    pub fn begin(&mut self, cx: &mut Context<Self>) {
        *self = Self {
            labels: std::mem::take(&mut self.labels),
            head: self.head,
            working_changes: self.working_changes,
            scroll: self.scroll.clone(),
            ..Self::new()
        };
        cx.notify();
    }

    /// A refresh walk is starting: the graph on screen stays until its first
    /// page arrives, and then the scroll position stays on the same commit.
    pub fn begin_refresh(&mut self) {
        self.refreshing = true;
    }

    /// Adds the next page of commits (children first).
    pub fn push_page(&mut self, commits: &[graph::Commit<I>], cx: &mut Context<Self>) {
        let mut anchor = None;
        if self.refreshing {
            self.refreshing = false;
            anchor = self.top_row().and_then(|row| self.ids.get(row).copied());
            self.layout = Layout::new();
            self.ids.clear();
            self.meta.clear();
            self.requested.clear();
            self.max_width = 0;
        }
        let before = self.layout.len();
        self.layout.push_page(commits);
        self.ids.extend(commits.iter().map(|c| c.id));
        self.meta.resize(self.ids.len(), None);
        self.requested.resize(self.ids.len().div_ceil(CHUNK), false);
        for row in &self.layout.rows()[before..] {
            self.max_width = self.max_width.max(row.width);
        }
        if let Some((_, id)) = self.selected {
            self.selected = self
                .ids
                .iter()
                .position(|candidate| *candidate == id)
                .map(|row| (row, id));
        }
        if let Some(anchor) = anchor {
            let row = self.ids.iter().position(|id| *id == anchor).unwrap_or(0);
            self.scroll_to_row(row);
        }
        self.status = Status::Ready;
        if let Some(id) = self.pending_selection
            && let Some(offset) = commits.iter().position(|commit| commit.id == id)
        {
            let row = before + offset;
            self.select(row, cx);
            self.scroll_to_row(row);
        }
        cx.notify();
    }

    /// The walk is over. An empty history shows a message.
    pub fn finish(&mut self, commits: usize, cx: &mut Context<Self>) {
        if commits == 0 {
            self.status = Status::Empty;
        }
        cx.notify();
    }

    pub fn fail(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        if self.ids.is_empty() {
            self.status = Status::Failed(message.into());
        }
        cx.notify();
    }

    /// Delivers metadata for rows starting at `start`.
    pub fn set_meta(&mut self, start: usize, metas: Vec<Option<RowMeta>>, cx: &mut Context<Self>) {
        for (offset, meta) in metas.into_iter().enumerate() {
            if let Some(slot) = self.meta.get_mut(start + offset) {
                *slot = meta;
            }
        }
        cx.notify();
    }

    /// The labels (by commit id as hex) and the commit `HEAD` is on.
    pub fn set_refs(
        &mut self,
        labels: HashMap<String, Vec<RefLabel>>,
        head: Option<I>,
        cx: &mut Context<Self>,
    ) {
        self.labels = labels;
        self.head = head;
        cx.notify();
    }

    pub fn select(&mut self, row: usize, cx: &mut Context<Self>) {
        if let Some(id) = self.ids.get(row) {
            self.pending_selection = None;
            self.selected = Some((row, *id));
            cx.emit(GraphEvent::Selected(row));
            cx.notify();
        }
    }

    /// Clears the current commit selection (if any).
    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        if self.selected.take().is_some() || self.pending_selection.take().is_some() {
            cx.notify();
        }
    }

    /// Select immediately when the row is loaded, or as soon as its page arrives.
    pub fn reveal(&mut self, id: I, cx: &mut Context<Self>) {
        match self.ids.iter().position(|candidate| *candidate == id) {
            Some(row) => {
                self.select(row, cx);
                self.scroll_to_row(row);
                if self.refreshing {
                    self.pending_selection = Some(id);
                }
            }
            None => {
                self.selected = None;
                self.pending_selection = Some(id);
                cx.notify();
            }
        }
    }

    fn set_hover(&mut self, row: usize, hovered: bool, cx: &mut Context<Self>) {
        let next = if hovered {
            Some(row)
        } else if self.hover == Some(row) {
            None
        } else {
            self.hover
        };
        if next != self.hover {
            // Moving onto another row folds the expanded labels away. (While
            // the pointer is on them they hide every row, so no row is
            // hovered then; that is not a reason to fold them.)
            if next.is_some() && next != self.labels_open {
                self.labels_open = None;
            }
            self.hover = next;
            cx.notify();
        }
    }

    fn set_labels_open(&mut self, row: Option<usize>, cx: &mut Context<Self>) {
        if self.labels_open != row {
            self.labels_open = row;
            cx.notify();
        }
    }

    fn top_row(&self) -> Option<usize> {
        let top = -f32::from(self.scroll.0.borrow().base_handle.offset().y);
        let list_row = (top / ROW_GRAPH).floor().max(0.0) as usize;
        (!self.ids.is_empty()).then(|| {
            list_row
                .saturating_sub(self.working_offset())
                .min(self.ids.len() - 1)
        })
    }

    fn scroll_to_row(&self, row: usize) {
        let list_row = row + self.working_offset();
        self.scroll
            .0
            .borrow()
            .base_handle
            .set_offset(point(px(0.), px(-(list_row as f32) * ROW_GRAPH)));
    }

    /// Asks for the metadata of the rows around `range` that nobody asked
    /// for yet.
    fn request_meta(&mut self, range: &Range<usize>, cx: &mut Context<Self>) {
        if self.ids.is_empty() || range.is_empty() {
            return;
        }
        let from = range.start.saturating_sub(AHEAD) / CHUNK;
        let to = ((range.end + AHEAD).min(self.ids.len())).div_ceil(CHUNK);
        for chunk in from..to.min(self.requested.len()) {
            if !self.requested[chunk] {
                self.requested[chunk] = true;
                let start = chunk * CHUNK;
                cx.emit(GraphEvent::NeedMeta(
                    start..(start + CHUNK).min(self.ids.len()),
                ));
            }
        }
    }

    fn head_column(&self) -> u16 {
        let Some(head) = self.head else {
            return 0;
        };
        self.ids
            .iter()
            .position(|id| *id == head)
            .and_then(|row| self.layout.row(row))
            .map_or(0, |row| row.column.min(MAX_LANES - 1))
    }

    fn render_working_row(
        &self,
        cols: Cols,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let graph_w = cols.graph;
        let p = cx.palette();
        let ring = focus::ring_color(cx);
        let warning = hsla(p.warning);
        let panel = hsla(p.bg_panel);
        let hover_fill = hsla(p.bg_hover);
        let col = self.head_column();
        let count = self.working_changes;
        let badge_text = if count == 1 {
            "1 uncommitted".to_owned()
        } else {
            format!("{count} uncommitted")
        };
        let this = cx.entity();
        let row_id = ElementId::from("graph-working-row");
        let handle = focus::handle(&row_id, window, cx);

        div()
            .id(row_id)
            .track_focus(&handle)
            .tab_stop(true)
            .flex()
            .items_center()
            .h(px(ROW_GRAPH))
            .w_full()
            .pl(px(SPACE_2))
            .pr(px(SPACE_3))
            .cursor_pointer()
            .focus_visible(move |style| focus::ring(style, ring))
            .hover(move |style| style.bg(hover_fill))
            .on_click(move |_, _, cx| {
                this.update(cx, |_, cx| cx.emit(GraphEvent::OpenWorkingChanges));
            })
            .child(labels_cell(cols.labels, None))
            .child(
                div().flex_none().relative().w(px(graph_w)).h_full().child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            paint_working_node(window, bounds, col, warning, panel);
                        },
                    )
                    .absolute()
                    .size_full(),
                ),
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
                            .text_style(&TEXT_BODY, cx)
                            .text_color(hsla(p.ink_muted))
                            .child("Working tree"),
                    )
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .h(px(ROW_DIFF - 2.0))
                            .px(px(SPACE_1 + 2.0))
                            .rounded(px(RADIUS_SM))
                            .bg(hsla(p.warning_soft))
                            .text_style(&TEXT_CODE_SMALL, cx)
                            .font_weight(FontWeight(500.0))
                            .text_color(hsla(p.warning))
                            .child(badge_text),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .text_style(&TEXT_SMALL, cx)
                    .font_weight(FontWeight(500.0))
                    .text_color(hsla(p.accent))
                    .child("Open Changes →"),
            )
            .into_any_element()
    }

    fn render_rows(
        &mut self,
        range: Range<usize>,
        cols: Cols,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let offset = self.working_offset();
        let commit_start = range.start.saturating_sub(offset);
        let commit_end = range.end.saturating_sub(offset).min(self.ids.len());
        self.request_meta(&(commit_start..commit_end), cx);

        let p = cx.palette();
        let ring = focus::ring_color(cx);
        let lane_colors: [Hsla; 8] = std::array::from_fn(|i| hsla(p.lane(i)));
        let hover_color = self
            .hover
            .and_then(|row| self.layout.row(row))
            .map(|row| row.color);
        let has_working = self.working_changes > 0;
        let warning = hsla(p.warning);
        let this = cx.entity();

        range
            .map(|list_index| {
                if has_working && list_index == 0 {
                    return self.render_working_row(cols, window, cx);
                }
                let index = list_index - offset;
                let Some(row) = self.layout.row(index).copied() else {
                    return div().h(px(ROW_GRAPH)).into_any_element();
                };
                let id = self.ids[index];
                let is_head = self.head == Some(id);
                let is_selected = self.selected.as_ref().is_some_and(|(r, _)| *r == index);
                let is_hovered = self.hover == Some(index);
                let palette = Paint {
                    lanes: lane_colors,
                    panel: hsla(if is_selected { p.bg_raised } else { p.bg_panel }),
                    accent: hsla(p.accent),
                    warning,
                };
                let meta = self.meta[index].clone();
                // A commit with its author read shows an avatar in place of
                // its dot; a merge keeps the small hollow dot.
                let avatar = meta
                    .as_ref()
                    .filter(|_| !row.merge && row.column < MAX_LANES)
                    .map(|meta| {
                        let ring = if is_head || is_selected {
                            palette.accent
                        } else {
                            palette.panel
                        };
                        commit_avatar(
                            index,
                            row.column,
                            meta,
                            lane_color(&palette, hover_color, row.color),
                            ring,
                            is_head || is_selected,
                            cx,
                        )
                    });
                let dot = Dot {
                    row,
                    head: is_head,
                    selected: is_selected,
                    dirty_above: has_working && is_head,
                    dim: hover_color,
                    avatar: avatar.is_some(),
                };
                let edges_in: Vec<Edge> = self.layout.edges_in(&row).to_vec();
                let edges_out: Vec<Edge> = self.layout.edges_out(&row).to_vec();
                let passing = self.layout.passing(index).unwrap_or_default();
                let key = id.to_string();
                let labels = self.labels.get(&key).cloned().unwrap_or_default();
                let (select, hover) = (this.clone(), this.clone());
                let menu = this.clone();
                let strip = labels_strip(
                    index,
                    &labels,
                    self.labels_open == Some(index),
                    this.clone(),
                    p,
                    cx,
                );
                let row_id = ElementId::from(("graph-row", index));
                let handle = focus::handle(&row_id, window, cx);
                let mut line = div()
                    .id(row_id)
                    .track_focus(&handle)
                    .tab_stop(true)
                    .relative()
                    .flex()
                    .items_center()
                    .h(px(ROW_GRAPH))
                    .w_full()
                    .pl(px(SPACE_2))
                    .pr(px(SPACE_3))
                    .cursor_pointer()
                    .focus_visible(move |style| focus::ring(style, ring))
                    .on_click(move |_, _, cx| select.update(cx, |view, cx| view.select(index, cx)))
                    .on_mouse_down(MouseButton::Right, move |event, _, cx| {
                        menu.update(cx, |view, cx| {
                            view.select(index, cx);
                            cx.emit(GraphEvent::RowMenu {
                                row: index,
                                position: event.position,
                            });
                        });
                    })
                    .on_hover(move |hovered: &bool, _, cx| {
                        hover.update(cx, |view, cx| view.set_hover(index, *hovered, cx))
                    });
                line = if is_selected {
                    line.bg(hsla(p.bg_raised)).child(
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
                    let hover_fill = hsla(p.bg_hover);
                    line.hover(move |style| style.bg(hover_fill))
                };
                let merge_ink = if row.merge && !is_selected {
                    p.ink_muted
                } else {
                    p.ink
                };
                let date_ink = if is_selected || is_hovered {
                    p.ink_muted
                } else {
                    p.ink_faint
                };
                line.child(labels_cell(cols.labels, strip))
                    .child(graph_cell(
                        cols.graph, palette, dot, edges_in, edges_out, passing, row.width, avatar,
                        cx,
                    ))
                    .child(subject_cell(meta.as_ref(), merge_ink, is_selected, cx))
                    .child(text_cell(
                        cols.date,
                        meta.as_ref().map(|m| m.date.clone()),
                        date_ink,
                        true,
                        cx,
                    ))
                    .into_any_element()
            })
            .collect()
    }
}

#[derive(Clone, Copy)]
struct Paint {
    lanes: [Hsla; 8],
    panel: Hsla,
    accent: Hsla,
    warning: Hsla,
}

#[derive(Clone, Copy)]
struct Dot {
    row: Row,
    head: bool,
    selected: bool,
    /// When the virtual working-tree node sits above HEAD, draw a dashed
    /// connector from the top of this row into HEAD's dot.
    dirty_above: bool,
    /// When a row is hovered, lanes of other colours fade.
    dim: Option<u8>,
    /// An avatar is laid over the dot's place, so no dot is painted.
    avatar: bool,
}

/// The Branch / Tag cell at the start of a row.
fn labels_cell(width: f32, strip: Option<AnyElement>) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .w(px(width))
        .pr(px(SPACE_2))
        .children(strip)
}

/// A commit's dot grown into a circle with its author's initials, in the
/// lane's colour, centred where the dot would be. `ring` outlines it: the
/// accent for HEAD and the selected commit, else the row's background so
/// the lane's line stops cleanly at its edge. Hovering it names the author
/// and the co-authors.
fn commit_avatar(
    row: usize,
    column: u16,
    meta: &RowMeta,
    fill_color: Hsla,
    ring: Hsla,
    emphasized: bool,
    cx: &gpui::App,
) -> AnyElement {
    let p = cx.palette();
    let tip = avatar_tooltip(&meta.author, &meta.co_authors);
    let avatar = div()
        .id(ElementId::from(("graph-avatar", row)))
        .absolute()
        .left(px(lane_x(column) - AVATAR / 2.0))
        .top(px((ROW_GRAPH - AVATAR) / 2.0))
        .size(px(AVATAR))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full();
    // HEAD and the selected commit get the thick accent ring; the rest a
    // hairline, which leaves the initials the most room.
    let avatar = if emphasized {
        avatar.border_2()
    } else {
        avatar.border_1()
    };
    avatar
        .border_color(ring)
        .bg(fill_color)
        .text_style(&tokens::TEXT_LABEL, cx)
        .font_weight(FontWeight(700.0))
        .text_color(hsla(p.on_accent))
        .tooltip(move |_, cx| crate::components::text_tooltip(tip.clone().into(), cx))
        .child(crate::commit_detail::author_initials(&meta.author))
        .into_any_element()
}

fn paint_dashed_vline(window: &mut Window, x: Pixels, from: Pixels, to: Pixels, color: Hsla) {
    let mut y = f32::from(from);
    let end = f32::from(to);
    while y < end {
        let seg_end = (y + 2.5).min(end);
        let origin = point(x - px(STROKE / 2.0), px(y));
        window.paint_quad(fill(
            Bounds::new(origin, size(px(STROKE), px(seg_end - y))),
            color,
        ));
        y += 5.0;
    }
}

fn paint_working_node(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    col: u16,
    warning: Hsla,
    panel: Hsla,
) {
    let cx = bounds.origin.x + px(lane_x(col));
    let top = bounds.origin.y;
    let mid = top + px(ROW_GRAPH / 2.0);
    let bottom = top + px(ROW_GRAPH);
    paint_dashed_vline(window, cx, mid + px(DOT_R), bottom, warning.opacity(0.85));
    let dot_bounds = Bounds::new(
        point(cx - px(DOT_R), mid - px(DOT_R)),
        size(px(DOT_R * 2.0), px(DOT_R * 2.0)),
    );
    window.paint_quad(quad(
        dot_bounds,
        Corners::all(px(DOT_R)),
        panel,
        Edges::all(px(1.5)),
        warning,
        BorderStyle::Dashed,
    ));
}

#[allow(clippy::too_many_arguments)]
fn graph_cell(
    width: f32,
    paint: Paint,
    dot: Dot,
    edges_in: Vec<Edge>,
    edges_out: Vec<Edge>,
    passing: Vec<(u16, u8)>,
    row_width: u16,
    avatar: Option<AnyElement>,
    cx: &gpui::App,
) -> Div {
    let p = cx.palette();
    let mut cell = div()
        .flex_none()
        .relative()
        .overflow_hidden()
        .w(px(width))
        .h_full()
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    paint_lanes(window, bounds, paint, dot, &edges_in, &edges_out, &passing)
                },
            )
            .absolute()
            .size_full(),
        );
    if row_width > MAX_LANES {
        cell = cell.child(
            div()
                .absolute()
                .right(px(0.))
                .top(px(0.))
                .h_full()
                .flex()
                .items_center()
                .text_style(&TEXT_SMALL, cx)
                .text_color(hsla(p.ink_faint))
                .child(format!("+{}", row_width - MAX_LANES)),
        );
    }
    cell.children(avatar)
}

fn lane_color(paint: &Paint, dim: Option<u8>, color: u8) -> Hsla {
    let base = paint.lanes[usize::from(color) % 8];
    match dim {
        Some(hovered) if hovered != color => base.opacity(0.3),
        _ => base,
    }
}

fn paint_lanes(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    paint: Paint,
    dot: Dot,
    edges_in: &[Edge],
    edges_out: &[Edge],
    passing: &[(u16, u8)],
) {
    let row = dot.row;
    let x = |col: u16| bounds.origin.x + px(lane_x(col));
    let top = bounds.origin.y;
    let mid = top + px(ROW_GRAPH / 2.0);
    let bottom = top + px(ROW_GRAPH);
    let drawn = |col: u16| col < MAX_LANES;
    let colour = |c: u8| lane_color(&paint, dot.dim, c);
    let vline = |window: &mut Window, col: u16, from: Pixels, to: Pixels, c: u8| {
        let origin = point(x(col) - px(STROKE / 2.0), from);
        window.paint_quad(fill(
            Bounds::new(origin, size(px(STROKE), to - from)),
            colour(c),
        ));
    };
    let curve = |window: &mut Window, from: Point<Pixels>, to: Point<Pixels>, c: u8| {
        let mut path = PathBuilder::stroke(px(STROKE));
        path.move_to(from);
        path.curve_to(to, point(from.x, to.y));
        if let Ok(path) = path.build() {
            window.paint_path(path, colour(c));
        }
    };
    for &(col, c) in passing {
        if drawn(col) {
            vline(window, col, top, bottom, c);
        }
    }
    if dot.dirty_above && drawn(row.column) {
        paint_dashed_vline(
            window,
            x(row.column),
            top,
            mid - px(DOT_R),
            paint.warning.opacity(0.85),
        );
    }
    for edge in edges_in {
        if !drawn(edge.column) {
            continue;
        }
        if edge.column == row.column {
            vline(window, row.column, top, mid, edge.color);
        } else if drawn(row.column) {
            curve(
                window,
                point(x(edge.column), top),
                point(x(row.column), mid),
                edge.color,
            );
        }
    }
    for edge in edges_out {
        if !drawn(edge.column) {
            continue;
        }
        if edge.column == row.column {
            vline(window, row.column, mid, bottom, edge.color);
        } else if drawn(row.column) {
            curve(
                window,
                point(x(row.column), mid),
                point(x(edge.column), bottom),
                edge.color,
            );
        }
    }
    if !drawn(row.column) {
        return;
    }
    // A shallow boundary: the lane ends in a short faded stub.
    if row.truncated {
        let origin = point(x(row.column) - px(STROKE / 2.0), mid);
        window.paint_quad(fill(
            Bounds::new(origin, size(px(STROKE), px(8.0))),
            colour(row.color).opacity(0.35),
        ));
    }
    if dot.avatar {
        return;
    }
    let bounds = Bounds::new(
        point(x(row.column) - px(DOT_R), mid - px(DOT_R)),
        size(px(DOT_R * 2.0), px(DOT_R * 2.0)),
    );
    let lane = colour(row.color);
    // HEAD is a ring in the accent colour; merges are hollow; the selected
    // row's dot takes the accent colour.
    let (background, border, border_color) = if dot.head {
        (paint.panel, 2.0, paint.accent)
    } else if dot.selected {
        (paint.accent, 0.0, paint.accent)
    } else if row.merge {
        (paint.panel, STROKE, lane)
    } else {
        (lane, 0.0, lane)
    };
    window.paint_quad(quad(
        bounds,
        Corners::all(px(DOT_R)),
        background,
        Edges::all(px(border)),
        border_color,
        BorderStyle::Solid,
    ));
}

fn text_cell(
    width: f32,
    text: Option<SharedString>,
    ink: tokens::Rgba,
    right: bool,
    cx: &gpui::App,
) -> Div {
    let mut cell = div()
        .flex_none()
        .w(px(width))
        .pl(px(SPACE_2))
        .truncate()
        .text_style(&TEXT_SMALL, cx)
        .text_color(hsla(ink));
    if right {
        cell = cell.text_right();
    }
    cell.child(text.unwrap_or_default())
}

pub fn ref_label_pill(
    label: &RowLabel,
    cap_remote: bool,
    p: &tokens::Palette,
    cx: &gpui::App,
) -> Div {
    let base = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(SPACE_1))
        .h(px(ROW_DIFF - 2.0))
        .px(px(SPACE_1 + 2.0))
        .rounded(px(RADIUS_SM))
        .text_style(&TEXT_SMALL, cx);
    let line = hsla(p.line);
    let mut pill = match label.kind {
        LabelKind::Current => base
            .bg(hsla(p.accent_soft))
            .text_color(hsla(p.accent))
            .font_weight(FontWeight(600.0)),
        LabelKind::Local => base
            .bg(hsla(p.bg_raised))
            .text_color(hsla(p.ink))
            .border_1()
            .border_color(line)
            .font_weight(FontWeight(500.0)),
        LabelKind::Remote => {
            let remote = base
                .text_color(hsla(p.ink_muted))
                .border_1()
                .border_color(line);
            if cap_remote {
                remote.max_w(px(REMOTE_PILL_MAX_W)).overflow_hidden()
            } else {
                remote
            }
        }
        LabelKind::Tag => base
            .text_color(hsla(p.ink_muted))
            .border_1()
            .border_dashed()
            .border_color(hsla(p.line_control)),
    };
    pill = pill.child(div().min_w(px(0.)).truncate().child(label.name.clone()));
    let icon_color = if label.kind == LabelKind::Current {
        p.accent
    } else {
        p.ink_muted
    };
    if label.local {
        pill = pill.child(Icon::new(IconName::Laptop).small().color(icon_color));
    }
    if label.remote {
        pill = pill.child(Icon::new(IconName::Cloud).small().color(icon_color));
    }
    pill
}

/// The labels a row shows in full, and the ones folded into its `+N` chip.
/// Labels come most important first (current branch, local, remote, tag),
/// so the one kept is the one that matters most.
pub fn split_row_labels(labels: Vec<RowLabel>) -> (Vec<RowLabel>, Vec<RowLabel>) {
    let mut shown = labels;
    let hidden = shown.split_off(ROW_LABELS.min(shown.len()));
    (shown, hidden)
}

/// A row's labels before its subject: the first one and a `+N` chip.
/// Hovering them (when there is more than one) expands every label as a
/// stack of pills over the rows below, at the same spot, as long as the
/// pointer stays on it; clicking one there checks it out, and double-clicking
/// a pill in the strip does too. `None` for a row
/// without labels.
fn labels_strip<I: Copy + Eq + Display + 'static>(
    row: usize,
    labels: &[RefLabel],
    open: bool,
    view: Entity<GraphView<I>>,
    p: &tokens::Palette,
    cx: &gpui::App,
) -> Option<AnyElement> {
    let all = compact_row_labels(labels);
    let (shown, hidden) = split_row_labels(all.clone());
    if shown.is_empty() {
        return None;
    }
    let expandable = all.len() > 1;
    let opener = view.clone();
    let mut strip = div()
        .id(ElementId::from(("graph-labels", row)))
        .relative()
        .flex()
        .flex_shrink(1.)
        .min_w(px(0.))
        .max_w_full()
        .items_center()
        .gap(px(SPACE_1))
        .overflow_hidden()
        // Leaving the strip does not fold the stack: the stack covers the
        // strip as soon as it opens, so the stack's own hover decides.
        .on_hover(move |hovered: &bool, _, cx| {
            if *hovered && expandable {
                opener.update(cx, |view, cx| view.set_labels_open(Some(row), cx));
            }
        });
    for (ix, label) in shown.iter().enumerate() {
        // A long name truncates inside its pill instead of pushing
        // the subject out. Double-clicking a pill checks it out (like the
        // pills in the expanded stack, which take a single click).
        let pick = view.clone();
        let target = label.clone();
        strip = strip.child(
            div()
                .id(ElementId::from(("graph-label-pill", row * 8 + ix)))
                .flex()
                .flex_shrink(1.)
                .min_w(px(0.))
                .on_click(move |event, _, cx| {
                    if event.click_count() >= 2 {
                        pick.update(cx, |_, cx| {
                            cx.emit(GraphEvent::CheckoutLabel {
                                row,
                                label: target.clone(),
                            });
                        });
                    }
                })
                .child(
                    ref_label_pill(label, true, p, cx)
                        .flex_shrink(1.)
                        .min_w(px(0.)),
                ),
        );
    }
    if !hidden.is_empty() {
        strip = strip.child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .h(px(ROW_DIFF - 2.0))
                .px(px(SPACE_1))
                .rounded(px(RADIUS_SM))
                .border_1()
                .border_color(hsla(p.line))
                .text_style(&TEXT_SMALL, cx)
                .font_weight(FontWeight(500.0))
                .text_color(hsla(p.ink_muted))
                .child(format!("+{}", hidden.len())),
        );
    }
    if open && expandable {
        strip = strip.child(labels_stack(row, &all, view, p, cx));
    }
    Some(strip.into_any_element())
}

/// Every label of a row as a column of pills, laid over the row's strip so
/// the first pill sits where it was. Only the pills: no title, no buttons.
fn labels_stack<I: Copy + Eq + Display + 'static>(
    row: usize,
    labels: &[RowLabel],
    view: Entity<GraphView<I>>,
    p: &tokens::Palette,
    cx: &gpui::App,
) -> AnyElement {
    // The stack's padding plus its border, so its first pill lands on the
    // strip's.
    let inset = SPACE_1 / 2.0 + 1.0;
    let (leave, outside) = (view.clone(), view.clone());
    let pills = labels.iter().cloned().enumerate().map(|(ix, label)| {
        let pick = view.clone();
        let pill = ref_label_pill(&label, false, p, cx);
        div()
            .id(ElementId::from(("graph-labels-pick", ix)))
            .flex()
            .cursor_pointer()
            .hover(|style| style.opacity(0.85))
            .on_click(move |_, _, cx| {
                pick.update(cx, |view, cx| {
                    view.set_labels_open(None, cx);
                    cx.emit(GraphEvent::CheckoutLabel {
                        row,
                        label: label.clone(),
                    });
                });
            })
            .child(pill)
    });
    div()
        .absolute()
        .top(px(-inset))
        .left(px(-inset))
        .child(
            deferred(
                anchored().snap_to_window().child(
                    div()
                        .id(ElementId::from(("graph-labels-stack", row)))
                        .occlude()
                        .flex()
                        .flex_col()
                        .gap(px(SPACE_1 / 2.0))
                        .p(px(SPACE_1 / 2.0))
                        .rounded(px(RADIUS_SM + 2.0))
                        .border_1()
                        .border_color(hsla(p.line))
                        .bg(hsla(p.bg_panel))
                        .shadow(crate::convert::shadows(p.shadow_overlay))
                        .on_hover(move |hovered: &bool, _, cx| {
                            if !*hovered {
                                leave.update(cx, |view, cx| view.set_labels_open(None, cx));
                            }
                        })
                        .on_mouse_down_out(move |_, _, cx| {
                            outside.update(cx, |view, cx| view.set_labels_open(None, cx));
                        })
                        .children(pills),
                ),
            )
            .with_priority(1),
        )
        .into_any_element()
}

/// The titles over the columns, lined up with the cells of a row (which
/// sit beside the scrollbar, hence its width on the right).
fn column_header<I: 'static>(
    cols: Cols,
    auto_graph_w: f32,
    view: Entity<GraphView<I>>,
    cx: &gpui::App,
) -> Div {
    let p = cx.palette();
    let title = |text: &'static str| {
        div()
            .truncate()
            .text_style(&tokens::TEXT_LABEL, cx)
            .text_color(hsla(p.ink_faint))
            .child(text)
    };
    // A grab handle on a column's edge; it overlays the seam so the titles
    // stay lined up with the cells of a row.
    let grip = |handle: ResizeHandle, left: bool| {
        let edge = div().absolute().top(px(0.)).bottom(px(0.)).child(handle);
        if left {
            edge.left(px(SPACE_2))
        } else {
            // Pulled in from the seam so it keeps a gap before the next title.
            edge.right(px(SPACE_2))
        }
    };
    let cell = |inner: Div, width: f32| div().relative().flex_none().w(px(width)).child(inner);
    let (on_labels, on_graph, on_date) = (view.clone(), view.clone(), view);
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(ROW_DIFF + SPACE_2))
        .pl(px(SPACE_2))
        .pr(px(SPACE_3 + crate::scrollbar::WIDTH))
        .border_b_1()
        .border_color(hsla(p.line))
        .child(cell(title("BRANCH / TAG"), cols.labels).child(grip(
            ResizeHandle::new(
                "graph-resize-labels",
                cols.labels,
                LABELS_W,
                LABELS_RANGE.0,
                LABELS_RANGE.1,
                ResizeEdge::Right,
                move |width, _, cx| {
                    on_labels.update(cx, |view, cx| {
                        view.labels_w = width;
                        cx.notify();
                    });
                },
            ),
            false,
        )))
        .child(cell(title("GRAPH"), cols.graph).child(grip(
            ResizeHandle::new(
                "graph-resize-graph",
                cols.graph,
                auto_graph_w,
                GRAPH_MIN_W,
                GRAPH_MAX_W.max(auto_graph_w),
                ResizeEdge::Right,
                move |width, _, cx| {
                    on_graph.update(cx, |view, cx| {
                        // Back at the automatic width: follow the history again.
                        view.graph_w = ((width - auto_graph_w).abs() >= 0.5).then_some(width);
                        cx.notify();
                    });
                },
            ),
            false,
        )))
        .child(title("COMMIT MESSAGE").flex_1().min_w(px(0.)))
        .child(
            cell(title("DATE").pl(px(SPACE_2)).text_right(), cols.date).child(grip(
                ResizeHandle::new(
                    "graph-resize-date",
                    cols.date,
                    DATE_W,
                    DATE_RANGE.0,
                    DATE_RANGE.1,
                    ResizeEdge::Left,
                    move |width, _, cx| {
                        on_date.update(cx, |view, cx| {
                            view.date_w = width;
                            cx.notify();
                        });
                    },
                ),
                true,
            )),
        )
}

fn subject_cell(meta: Option<&RowMeta>, ink: tokens::Rgba, selected: bool, cx: &gpui::App) -> Div {
    let cell = div()
        .flex()
        .flex_1()
        .min_w(px(0.))
        .items_center()
        .overflow_hidden()
        .text_style(&TEXT_BODY, cx);
    let mut subject = div()
        .flex_1()
        .min_w(px(0.))
        .truncate()
        .text_color(hsla(ink));
    if selected {
        subject = subject.font_weight(FontWeight(500.0));
    }
    cell.child(subject.child(meta.map(|m| m.subject.clone()).unwrap_or_default()))
}

impl<I: Copy + Eq + Display + 'static> Render for GraphView<I> {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        // Wide enough for its column title even when the history is one lane.
        let auto_graph_w = graph_width(self.max_width.max(1)).max(GRAPH_MIN_W);
        let cols = Cols {
            labels: self.labels_w,
            graph: self.graph_w.unwrap_or(auto_graph_w),
            date: self.date_w,
        };
        let total_rows = self.ids.len() + self.working_offset();
        let body: AnyElement = match &self.status {
            Status::Loading => message("Reading the history…", cx),
            Status::Empty => message("No commits yet", cx),
            Status::Failed(text) => message(text.clone(), cx),
            Status::Ready => {
                let list = uniform_list(
                    "graph-rows",
                    total_rows,
                    cx.processor(move |this, range, window, cx| {
                        this.render_rows(range, cols, window, cx)
                    }),
                )
                .track_scroll(&self.scroll)
                .flex_1()
                .h_full();
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .child(column_header(cols, auto_graph_w, cx.entity(), cx))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_h(px(0.))
                            .pt(px(SPACE_1))
                            .child(list)
                            .child(Scrollbar::new(
                                "graph-scrollbar",
                                self.scroll.clone(),
                                total_rows,
                                ROW_GRAPH,
                            )),
                    )
                    .into_any_element()
            }
        };
        let chip = self.head_chip(cx);
        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(hsla(p.bg_panel))
            .child(body)
            .children(chip)
    }
}

impl<I: Copy + Eq + Display + 'static> GraphView<I> {
    /// A chip at the bottom of the list while the `HEAD` row is scrolled out
    /// of sight; clicking it brings `HEAD` back and selects it.
    fn head_chip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !matches!(self.status, Status::Ready) {
            return None;
        }
        let head = self.head?;
        let (top, height) = {
            let handle = self.scroll.0.borrow();
            (
                -f32::from(handle.base_handle.offset().y),
                f32::from(handle.base_handle.bounds().size.height),
            )
        };
        let head_row = self
            .ids
            .iter()
            .position(|id| *id == head)
            .map(|row| row + self.working_offset());
        let direction = head_offscreen(head_row, top, height)?;
        let name = self
            .labels
            .get(&head.to_string())
            .and_then(|labels| labels.iter().find(|l| l.kind == LabelKind::Current))
            .map_or_else(|| "HEAD".to_owned(), |label| label.name.clone());
        let p = cx.palette();
        let ring = focus::ring_color(cx);
        let hover_bg = hsla(p.bg_hover);
        let arrow = match direction {
            Offscreen::Above => "↑",
            Offscreen::Below => "↓",
        };
        Some(
            div()
                .absolute()
                .bottom(px(SPACE_3))
                .left(px(0.))
                .right(px(0.))
                .flex()
                .justify_center()
                .child(
                    div()
                        .id("graph-jump-to-head")
                        .role(gpui::Role::Button)
                        .aria_label(format!("Jump to {name}"))
                        .flex()
                        .items_center()
                        .gap(px(SPACE_1 + 2.0))
                        .h(px(ROW_DIFF + SPACE_1))
                        .px(px(SPACE_2 + 2.0))
                        .rounded_full()
                        .border_1()
                        .border_color(hsla(p.line_control))
                        .bg(hsla(p.bg_raised))
                        .shadow(crate::convert::shadows(p.shadow_overlay))
                        .text_style(&TEXT_SMALL, cx)
                        .font_weight(FontWeight(500.0))
                        .text_color(hsla(p.ink))
                        .cursor_pointer()
                        .hover(move |style| style.bg(hover_bg))
                        .focus_visible(move |style| focus::inset_ring(style, ring))
                        .on_click(cx.listener(move |graph, _, _, cx| graph.reveal(head, cx)))
                        .child(Icon::new(IconName::Head).small().color(p.accent))
                        .child(div().max_w(px(REMOTE_PILL_MAX_W)).truncate().child(name))
                        .child(div().text_color(hsla(p.ink_muted)).child(arrow)),
                )
                .into_any_element(),
        )
    }
}

fn message(text: impl Into<SharedString>, cx: &gpui::App) -> AnyElement {
    div()
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .px(px(SPACE_4))
        .text_style(&TEXT_BODY, cx)
        .text_color(hsla(cx.palette().ink_muted))
        .child(text.into())
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn the_graph_column_grows_with_the_lanes_up_to_the_cap() {
        assert_eq!(graph_width(1), LANE + 2.0 * GRAPH_PAD);
        assert_eq!(graph_width(16), 16.0 * LANE + 2.0 * GRAPH_PAD);
        // Beyond the cap the width stops growing and a marker gets its room.
        assert_eq!(graph_width(691), graph_width(17));
        assert_eq!(graph_width(17), graph_width(16) + MARKER_W);
    }

    #[test]
    fn lanes_are_one_lane_width_apart() {
        assert_eq!(lane_x(1) - lane_x(0), LANE);
        assert_eq!(lane_x(0), GRAPH_PAD + LANE / 2.0);
    }

    #[test]
    fn compact_labels_fold_matching_origin_into_local_branch() {
        let labels = vec![
            RefLabel {
                name: "main".into(),
                kind: LabelKind::Current,
            },
            RefLabel {
                name: "origin/main".into(),
                kind: LabelKind::Remote,
            },
            RefLabel {
                name: "origin/other".into(),
                kind: LabelKind::Remote,
            },
            RefLabel {
                name: "v1.0".into(),
                kind: LabelKind::Tag,
            },
        ];
        let compact = compact_row_labels(&labels);
        let shown: Vec<_> = compact
            .iter()
            .map(|l| (l.name.as_str(), l.local, l.remote))
            .collect();
        assert_eq!(
            shown,
            vec![
                ("main", true, true),
                ("other", false, true),
                ("v1.0", false, false),
            ]
        );
    }

    #[test]
    fn the_avatar_names_the_author_then_the_co_authors() {
        assert_eq!(avatar_tooltip("Ada", &[]), "Ada");
        assert_eq!(
            avatar_tooltip("Ada", &["Bo".into(), "Cy".into()]),
            "Ada\nCo-authored by Bo, Cy"
        );
    }

    #[test]
    fn head_is_offscreen_only_when_less_than_half_of_it_shows() {
        let height = ROW_GRAPH * 10.0;
        // On screen, at the top and at the bottom edge.
        assert_eq!(head_offscreen(Some(0), 0.0, height), None);
        assert_eq!(head_offscreen(Some(9), 0.0, height), None);
        // Scrolled past it, or it is further down.
        assert_eq!(
            head_offscreen(Some(0), ROW_GRAPH, height),
            Some(Offscreen::Above)
        );
        assert_eq!(
            head_offscreen(Some(10), 0.0, height),
            Some(Offscreen::Below)
        );
        // Half of it still shows: visible.
        assert_eq!(head_offscreen(Some(0), ROW_GRAPH / 2.0 - 1.0, height), None);
        // Not loaded yet: below. Not laid out yet: nothing to say.
        assert_eq!(head_offscreen(None, 0.0, height), Some(Offscreen::Below));
        assert_eq!(head_offscreen(Some(50), 0.0, 0.0), None);
    }

    #[test]
    fn a_branch_on_another_remote_keeps_the_remote_name() {
        let labels = vec![
            RefLabel {
                name: "main".into(),
                kind: LabelKind::Local,
            },
            RefLabel {
                name: "upstream/main".into(),
                kind: LabelKind::Remote,
            },
        ];
        let compact = compact_row_labels(&labels);
        assert_eq!(compact.len(), 2);
        assert_eq!((compact[0].local, compact[0].remote), (true, false));
        assert_eq!(compact[1].name, "upstream/main");
    }

    #[test]
    fn a_row_at_rest_keeps_the_current_branch_and_folds_the_rest() {
        let label = |name: &str, kind| RowLabel {
            kind,
            name: name.into(),
            local: true,
            remote: false,
            remote_ref: None,
        };
        let labels = vec![
            label("development", LabelKind::Current),
            label("dev-brenda", LabelKind::Local),
        ];
        let (shown, hidden) = split_row_labels(labels.clone());
        assert_eq!(shown, vec![labels[0].clone()]);
        assert_eq!(hidden, vec![labels[1].clone()]);
    }

    proptest! {
        #[test]
        fn row_labels_are_split_without_loss_or_reorder(
            names in prop::collection::vec("[a-z]{1,8}", 0..6),
        ) {
            let labels: Vec<RowLabel> = names
                .iter()
                .map(|name| RowLabel {
                    kind: LabelKind::Local,
                    name: name.clone(),
                    local: true,
                    remote: false,
                    remote_ref: None,
                })
                .collect();
            let (shown, hidden) = split_row_labels(labels.clone());
            let mut joined = shown.clone();
            joined.extend(hidden);
            prop_assert_eq!(joined, labels.clone());
            prop_assert_eq!(shown.len(), labels.len().min(ROW_LABELS));
        }

        #[test]
        fn compact_labels_never_grows_and_preserves_every_local_and_tag(
            locals in prop::collection::vec("[a-z]{1,8}", 0..4),
            remotes in prop::collection::vec("[a-z]{1,8}", 0..4),
            tags in prop::collection::vec("v[0-9]{1,3}", 0..3),
        ) {
            let mut labels = Vec::new();
            for (ix, name) in locals.iter().enumerate() {
                labels.push(RefLabel {
                    name: name.clone(),
                    kind: if ix == 0 { LabelKind::Current } else { LabelKind::Local },
                });
            }
            for name in &remotes {
                labels.push(RefLabel {
                    name: format!("origin/{name}"),
                    kind: LabelKind::Remote,
                });
            }
            for name in &tags {
                labels.push(RefLabel {
                    name: name.clone(),
                    kind: LabelKind::Tag,
                });
            }
            let compact = compact_row_labels(&labels);
            prop_assert!(compact.len() <= labels.len());
            let kept_locals = compact
                .iter()
                .filter(|l| matches!(l.kind, LabelKind::Current | LabelKind::Local))
                .count();
            let kept_tags = compact.iter().filter(|l| l.kind == LabelKind::Tag).count();
            prop_assert_eq!(kept_locals, locals.len());
            prop_assert_eq!(kept_tags, tags.len());
            // Every remote branch is still shown: by its own pill, or by the
            // cloud on its local twin's.
            for name in &remotes {
                prop_assert!(compact.iter().any(|l| l.remote && &l.name == name));
            }
            // Only a branch names where it lives.
            for l in &compact {
                prop_assert_eq!(l.local, matches!(l.kind, LabelKind::Current | LabelKind::Local));
                prop_assert!(l.kind != LabelKind::Tag || !l.remote);
            }
        }
    }
}
