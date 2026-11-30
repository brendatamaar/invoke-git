//! The screen shown when no repo tab is active: editorial header, open/clone/
//! initialize actions, unified pinned + recent repository sheet with live
//! filtering and status, status footer, and an 8×8 Bayer dither Diagonal Sweep
//! background rendered purely from design tokens.

use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};

use gpui::{
    AnyElement, App, Bounds, Corners, Edges, ElementId, FontWeight, InteractiveElement,
    IntoElement, ParentElement, PathBuilder, RenderOnce, SharedString, StatefulInteractiveElement,
    Styled, Window, canvas, div, fill, point, px, quad, size,
};
use tokens::{
    NAME_COLUMN, RADIUS_LG, RADIUS_SM, ROW_DIFF, ROW_LIST, SPACE_1, SPACE_2, SPACE_3, SPACE_4,
    SPACE_6, SPACE_8, TEXT_BODY, TEXT_BODY_MEDIUM, TEXT_CODE_SMALL, TEXT_DISPLAY, TEXT_LABEL,
    TEXT_SMALL, TOOLBAR,
};

use crate::components::{Button, Icon, IconName, Pill, PillTone};
use crate::convert::hsla;
use crate::focus;
use crate::text::TextStyleExt;
use crate::theme::ThemeExt;

type OnClick = Rc<dyn Fn(&mut Window, &mut App)>;
type OnIndex = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Logical pixel size of one square dither cell (2×2px keeps the 8×8 Bayer
/// weave silky and uniform at any window aspect ratio without overlap artifacts).
const DITHER_CELL: f32 = 2.0;
const DITHER_MAX_COLS: usize = 1_200;
const DITHER_MAX_ROWS: usize = 800;

const BAYER_8X8: [[u8; 8]; 8] = [
    [0, 32, 8, 40, 2, 34, 10, 42],
    [48, 16, 56, 24, 50, 18, 58, 26],
    [12, 44, 4, 36, 14, 46, 6, 38],
    [60, 28, 52, 20, 62, 30, 54, 22],
    [3, 35, 11, 43, 1, 33, 9, 41],
    [51, 19, 59, 27, 49, 17, 57, 25],
    [15, 47, 7, 39, 13, 45, 5, 37],
    [63, 31, 55, 23, 61, 29, 53, 21],
];

/// One merged horizontal run `[x0, x1)` on grid row `y` of the 2-tone dither
/// layer (`level`: `1` = `bg-raised`, `2` = `line`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DitherRun {
    pub x0: u16,
    pub x1: u16,
    pub y: u16,
    pub level: u8,
}

/// Ordered 8×8 Bayer threshold in `(0.0, 1.0)`.
pub fn bayer_8x8(x: usize, y: usize) -> f32 {
    (f32::from(BAYER_8X8[y & 7][x & 7]) + 0.5) / 64.0
}

/// #5 Diagonal Sweep density field in `[0.0, 1.0]` for normalized `(u, v)`:
/// an asymmetric gallery light sweep from the top-right with a subtle diagonal
/// rib, a quiet bottom-left counterweight, and a calm center behind the sheet.
pub fn diagonal_sweep_density(u: f32, v: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let d1 = (1.0 - u) * 0.78 + v * 1.12;
    let top_right = (1.0 - d1 / 0.86).clamp(0.0, 1.0).powf(2.25) * 0.80;

    let rib_dist = (u * 0.62 + v) - 0.82;
    let ray = (-(rib_dist * rib_dist) / (2.0 * 0.075 * 0.075)).exp() * u * (1.0 - v) * 0.20;

    let d2 = u * 0.96 + (1.0 - v) * 1.24;
    let bot_left = (1.0 - d2 / 0.56).clamp(0.0, 1.0).powf(2.4) * 0.56;

    // Gentle quiet mask around the center repository sheet so text stays crisp.
    let cx = (u - 0.5) / 0.36;
    let cy = (v - 0.54) / 0.38;
    let center_dist = (cx * cx + cy * cy).sqrt();
    let calm_mask = ((center_dist - 0.55) / 0.65).clamp(0.0, 1.0);
    let mask = 0.28 + 0.72 * calm_mask;

    ((top_right + ray).max(bot_left) * mask).clamp(0.0, 1.0)
}

/// Quantizes `density` in `[0.0, 1.0]` into 3 palette steps (`0` = `bg-app`,
/// `1` = `bg-raised`, `2` = `line`) via 8×8 Bayer dithering.
fn dither_level(u: f32, v: f32, x: usize, y: usize) -> u8 {
    let scaled = diagonal_sweep_density(u, v) * 2.0;
    if scaled <= 0.0 {
        return 0;
    }
    let thresh = bayer_8x8(x, y);
    if scaled <= 1.0 {
        u8::from(scaled > thresh)
    } else if (scaled - 1.0) > thresh {
        2
    } else {
        1
    }
}

/// Computes run-length merged horizontal strips for the 2-tone Diagonal Sweep
/// dither on a `cols × rows` grid.
pub fn dither_runs(cols: usize, rows: usize) -> Vec<DitherRun> {
    if cols == 0 || rows == 0 {
        return Vec::new();
    }
    let mut runs = Vec::new();
    let cols_f = cols as f32;
    let rows_f = rows as f32;
    for y in 0..rows {
        let v = (y as f32 + 0.5) / rows_f;
        let mut x = 0;
        while x < cols {
            let level = dither_level((x as f32 + 0.5) / cols_f, v, x, y);
            if level > 0 {
                let start = x;
                x += 1;
                while x < cols && dither_level((x as f32 + 0.5) / cols_f, v, x, y) == level {
                    x += 1;
                }
                runs.push(DitherRun {
                    x0: start as u16,
                    x1: x as u16,
                    y: y as u16,
                    level,
                });
            } else {
                x += 1;
            }
        }
    }
    runs
}

struct CachedDither {
    cols: usize,
    rows: usize,
    runs: Arc<[DitherRun]>,
}

fn cached_dither_runs(cols: usize, rows: usize) -> Arc<[DitherRun]> {
    static CACHE: OnceLock<Mutex<Option<CachedDither>>> = OnceLock::new();
    let lock = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = lock.lock() {
        if let Some(cached) = guard.as_ref()
            && cached.cols == cols
            && cached.rows == rows
        {
            return cached.runs.clone();
        }
        let runs: Arc<[DitherRun]> = dither_runs(cols, rows).into();
        *guard = Some(CachedDither {
            cols,
            rows,
            runs: runs.clone(),
        });
        return runs;
    }
    dither_runs(cols, rows).into()
}

/// Concise parent folder name shown beside a repository title (for example
/// `crm-emi` for `C:\Users\Acer\Documents\project\crm-emi\rep-fe`).
pub fn parent_folder_label(path: &str) -> String {
    let trimmed = path.trim_end_matches(['\\', '/']);
    let Some(sep) = trimmed.rfind(['\\', '/']) else {
        return String::new();
    };
    let parent = trimmed[..sep].trim_end_matches(['\\', '/']);
    if parent.is_empty() {
        return "/".to_owned();
    }
    match parent.rfind(['\\', '/']) {
        Some(prev) => parent[prev + 1..].to_owned(),
        None => parent.to_owned(),
    }
}

/// One repository row shown on the welcome screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentRepo {
    pub title: SharedString,
    pub folder: SharedString,
    pub path: SharedString,
    pub branch: Option<SharedString>,
    pub ahead: u32,
    pub behind: u32,
    pub changed: usize,
    pub phase: Option<SharedString>,
    pub opened: Option<SharedString>,
    pub pinned: bool,
}

/// Pure case-insensitive multi-term filter over recent repositories.
/// Pinned matches always precede unpinned matches while preserving input order
/// within each group.
pub fn filter_recent_indices(items: &[RecentRepo], query: &str) -> Vec<usize> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(str::to_lowercase)
        .filter(|tok| !tok.is_empty())
        .collect();

    let matches = |item: &RecentRepo| -> bool {
        if tokens.is_empty() {
            return true;
        }
        let title = item.title.to_lowercase();
        let folder = item.folder.to_lowercase();
        let path = item.path.to_lowercase();
        let branch = item
            .branch
            .as_ref()
            .map(|b| b.to_lowercase())
            .unwrap_or_default();
        tokens.iter().all(|tok| {
            title.contains(tok)
                || folder.contains(tok)
                || path.contains(tok)
                || branch.contains(tok)
        })
    };

    let mut pinned = Vec::new();
    let mut unpinned = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if !matches(item) {
            continue;
        }
        if item.pinned {
            pinned.push(index);
        } else {
            unpinned.push(index);
        }
    }
    pinned.extend(unpinned);
    pinned
}

#[derive(IntoElement)]
pub struct Welcome {
    on_open: OnClick,
    on_init: OnClick,
    on_clone: Option<OnClick>,
    recent: Vec<RecentRepo>,
    visible: Option<Vec<usize>>,
    selected: Option<usize>,
    filter_input: Option<AnyElement>,
    filter_query: SharedString,
    on_open_recent: Option<OnIndex>,
    on_toggle_pin: Option<OnIndex>,
    on_remove_recent: Option<OnIndex>,
    version: Option<SharedString>,
    git_version: Option<SharedString>,
    notices: Vec<AnyElement>,
}

impl Welcome {
    pub fn new(
        on_open: impl Fn(&mut Window, &mut App) + 'static,
        on_init: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            on_open: Rc::new(on_open),
            on_init: Rc::new(on_init),
            on_clone: None,
            recent: Vec::new(),
            visible: None,
            selected: None,
            filter_input: None,
            filter_query: SharedString::default(),
            on_open_recent: None,
            on_toggle_pin: None,
            on_remove_recent: None,
            version: None,
            git_version: None,
            notices: Vec::new(),
        }
    }

    /// Adds the "Clone" button in the header.
    pub fn on_clone(mut self, on_clone: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_clone = Some(Rc::new(on_clone));
        self
    }

    /// Lists pinned and recent repositories in the unified sheet.
    pub fn recent(
        mut self,
        items: Vec<RecentRepo>,
        on_open: impl Fn(usize, &mut Window, &mut App) + 'static,
        on_remove: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.recent = items;
        self.on_open_recent = Some(Rc::new(on_open));
        self.on_remove_recent = Some(Rc::new(on_remove));
        self
    }

    /// Enables pinning/unpinning rows in the unified sheet.
    pub fn on_toggle_pin(
        mut self,
        on_toggle_pin: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle_pin = Some(Rc::new(on_toggle_pin));
        self
    }

    /// Sets the filtered index order and active keyboard selection cursor.
    pub fn selection(mut self, visible: Vec<usize>, selected: Option<usize>) -> Self {
        self.visible = Some(visible);
        self.selected = selected;
        self
    }

    /// Embeds the single-line filter editor in the sheet's search bar.
    pub fn filter(mut self, input: impl IntoElement, query: impl Into<SharedString>) -> Self {
        self.filter_input = Some(input.into_any_element());
        self.filter_query = query.into();
        self
    }

    /// Optional version label shown quietly next to the app wordmark.
    pub fn version(mut self, version: impl Into<SharedString>) -> Self {
        self.version = Some(version.into());
        self
    }

    /// Detected git version shown in the status footer (for example `git 2.47.1`).
    pub fn git_version(mut self, version: impl Into<SharedString>) -> Self {
        self.git_version = Some(version.into());
        self
    }

    /// An error or hint banner shown between the header and repository sheet.
    pub fn notice(mut self, notice: impl IntoElement) -> Self {
        self.notices.push(notice.into_any_element());
        self
    }
}

/// Paints the 2-tone #5 Diagonal Sweep 8×8 Bayer dither across the welcome
/// canvas using exact square 2×2px cells and strictly `p.bg_raised` + `p.line`
/// on `p.bg_app`.
fn dither_backdrop(mid_color: gpui::Hsla, high_color: gpui::Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            if w <= 0.0 || h <= 0.0 {
                return;
            }
            let cols = ((w / DITHER_CELL).ceil() as usize).clamp(1, DITHER_MAX_COLS);
            let rows = ((h / DITHER_CELL).ceil() as usize).clamp(1, DITHER_MAX_ROWS);
            let cell_w = if cols == DITHER_MAX_COLS {
                w / cols as f32
            } else {
                DITHER_CELL
            };
            let cell_h = if rows == DITHER_MAX_ROWS {
                h / rows as f32
            } else {
                DITHER_CELL
            };
            let runs = cached_dither_runs(cols, rows);
            let ox = f32::from(bounds.origin.x).round();
            let oy = f32::from(bounds.origin.y).round();
            for run in runs.iter() {
                let x0 = ox + f32::from(run.x0) * cell_w;
                let width = f32::from(run.x1 - run.x0) * cell_w;
                let y0 = oy + f32::from(run.y) * cell_h;
                let color = if run.level >= 2 {
                    high_color
                } else {
                    mid_color
                };
                window.paint_quad(fill(
                    Bounds::new(point(px(x0), px(y0)), size(px(width), px(cell_h))),
                    color,
                ));
            }
        },
    )
    .absolute()
    .inset_0()
}

/// Paints the Helix Staff logo rune (`crates/app/assets/invoke-git.svg`) at
/// `TOOLBAR` (40px) size using strictly palette tokens.
fn helix_logo(cx: &App) -> impl IntoElement {
    let p = cx.palette();
    let tile_bg = hsla(p.bg_raised);
    let tile_border = hsla(p.line_control);
    let hole_bg = hsla(p.bg_app);
    let strand_main = hsla(p.ink);
    let strand_dim = hsla(p.ink_muted);

    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            let s = w.min(h) / 128.0;
            let pt =
                |x: f32, y: f32| point(bounds.origin.x + px(x * s), bounds.origin.y + px(y * s));

            // Rounded tile with hairline rim
            window.paint_quad(quad(
                bounds,
                Corners::all(px(RADIUS_LG)),
                tile_bg,
                Edges::all(px(1.0)),
                tile_border,
                gpui::BorderStyle::Solid,
            ));

            // Back braided strand (dim)
            let mut back = PathBuilder::stroke(px(10.0 * s));
            back.move_to(pt(40.0, 94.0));
            back.cubic_bezier_to(pt(88.0, 52.0), pt(40.0, 70.0), pt(88.0, 74.0));
            back.cubic_bezier_to(pt(64.0, 30.0), pt(88.0, 36.0), pt(72.0, 30.0));
            if let Ok(path) = back.build() {
                window.paint_path(path, strand_dim);
            }

            // Front braided strand
            let mut front = PathBuilder::stroke(px(10.0 * s));
            front.move_to(pt(88.0, 94.0));
            front.cubic_bezier_to(pt(40.0, 52.0), pt(88.0, 70.0), pt(40.0, 74.0));
            front.cubic_bezier_to(pt(64.0, 30.0), pt(40.0, 36.0), pt(56.0, 30.0));
            if let Ok(path) = front.build() {
                window.paint_path(path, strand_main);
            }

            // Central `main` spine
            let mut spine = PathBuilder::stroke(px(9.5 * s));
            spine.move_to(pt(64.0, 102.0));
            spine.line_to(pt(64.0, 34.0));
            if let Ok(path) = spine.build() {
                window.paint_path(path, strand_main);
            }

            // Hollow `HEAD` ring
            let ring_r = 12.5 * s;
            let ring_bounds = Bounds::new(
                point(
                    bounds.origin.x + px(64.0 * s - ring_r),
                    bounds.origin.y + px(30.0 * s - ring_r),
                ),
                size(px(ring_r * 2.0), px(ring_r * 2.0)),
            );
            window.paint_quad(quad(
                ring_bounds,
                Corners::all(px(ring_r)),
                hole_bg,
                Edges::all(px(5.5 * s)),
                strand_main,
                gpui::BorderStyle::Solid,
            ));
        },
    )
    .flex_none()
    .size(px(TOOLBAR))
}

impl RenderOnce for Welcome {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette();
        let ring = focus::ring_color(cx);
        let (on_open, on_init, on_clone) = (self.on_open, self.on_init, self.on_clone);

        let visible_indices = self
            .visible
            .unwrap_or_else(|| filter_recent_indices(&self.recent, &self.filter_query));
        let total_count = self.recent.len();
        let visible_count = visible_indices.len();

        // Fixed column widths derived from design tokens
        let col_branch_w = 152.0;
        let col_status_w = 176.0;
        let col_opened_w = 72.0;
        let col_actions_w = ROW_DIFF * 2.0 + SPACE_1;
        let sheet_width = NAME_COLUMN * 3.0 + SPACE_8 * 2.0;

        let hover_bg = hsla(p.bg_hover);
        let btn_hover_bg = hsla(p.bg_panel);
        let hover_ink = hsla(p.ink);
        let line_color = hsla(p.line);

        let mut rows_el = div()
            .id("welcome-recent-list")
            .flex()
            .flex_col()
            .max_h(px(TOOLBAR * 9.0))
            .overflow_y_scroll();

        if visible_indices.is_empty() {
            let empty_text = if total_count == 0 {
                "No repositories yet. Open, clone, or initialize a folder to begin.".to_owned()
            } else {
                format!("No repositories match \"{}\".", self.filter_query.trim())
            };
            rows_el = rows_el.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .py(px(SPACE_8))
                    .px(px(SPACE_4))
                    .text_style(&TEXT_BODY, cx)
                    .text_color(hsla(p.ink_muted))
                    .child(empty_text),
            );
        } else {
            let section_bar = |label: &'static str, cx: &App| {
                div()
                    .flex()
                    .items_center()
                    .h(px(ROW_LIST))
                    .px(px(SPACE_4))
                    .bg(hsla(p.bg_app))
                    .border_b_1()
                    .border_color(line_color)
                    .text_style(&TEXT_LABEL, cx)
                    .text_color(hsla(p.ink_muted))
                    .child(label)
            };
            let has_pinned = visible_indices
                .iter()
                .any(|&idx| self.recent.get(idx).is_some_and(|r| r.pinned));
            if has_pinned {
                rows_el = rows_el.child(section_bar("PINNED", cx));
            }
            let mut saw_recent_sep = false;

            for (pos, &repo_index) in visible_indices.iter().enumerate() {
                let Some(item) = self.recent.get(repo_index) else {
                    continue;
                };

                if has_pinned && !item.pinned && !saw_recent_sep {
                    saw_recent_sep = true;
                    rows_el = rows_el.child(section_bar("RECENT", cx));
                }

                let is_selected = self.selected == Some(pos);
                let row_id = ElementId::from(("welcome-recent", repo_index));
                let row_handle = focus::handle(&row_id, window, cx);
                let pin_id = ElementId::from(("welcome-recent-pin", repo_index));
                let pin_handle = focus::handle(&pin_id, window, cx);
                let remove_id = ElementId::from(("welcome-recent-remove", repo_index));
                let remove_handle = focus::handle(&remove_id, window, cx);

                let open_cb = self.on_open_recent.clone();
                let pin_cb = self.on_toggle_pin.clone();
                let remove_cb = self.on_remove_recent.clone();

                // Repository name + parent folder
                let leading_icon = if item.pinned {
                    Icon::new(IconName::StarFilled).color(p.accent)
                } else {
                    Icon::new(IconName::Worktree).color(if is_selected {
                        p.ink
                    } else {
                        p.ink_muted
                    })
                };
                let mut repo_col = div()
                    .flex()
                    .flex_1()
                    .min_w(px(0.))
                    .items_center()
                    .gap(px(SPACE_2))
                    .child(leading_icon)
                    .child(
                        div()
                            .flex_none()
                            .max_w(px(NAME_COLUMN))
                            .truncate()
                            .text_style(&TEXT_BODY_MEDIUM, cx)
                            .text_color(hsla(p.ink))
                            .child(item.title.clone()),
                    );
                if !item.folder.is_empty() {
                    repo_col = repo_col.child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .text_style(&TEXT_CODE_SMALL, cx)
                            .text_color(hsla(p.ink_faint))
                            .child(item.folder.clone()),
                    );
                }

                // Aligned Branch column
                let mut branch_col = div()
                    .flex()
                    .flex_none()
                    .w(px(col_branch_w))
                    .min_w(px(0.))
                    .items_center()
                    .gap(px(SPACE_1))
                    .overflow_hidden();
                if let Some(branch) = &item.branch {
                    branch_col = branch_col
                        .child(Icon::new(IconName::Branch).small().color(p.ink_muted))
                        .child(
                            div()
                                .min_w(px(0.))
                                .truncate()
                                .text_style(&TEXT_CODE_SMALL, cx)
                                .text_color(hsla(p.ink_muted))
                                .child(branch.clone()),
                        );
                }

                // Aligned Status column (quiet when clean)
                let mut status_col = div()
                    .flex()
                    .flex_none()
                    .w(px(col_status_w))
                    .items_center()
                    .gap(px(SPACE_2))
                    .overflow_hidden();
                if let Some(phase) = &item.phase {
                    status_col = status_col
                        .child(Pill::new(phase.clone()).tone(PillTone::Warning).compact());
                } else {
                    if item.ahead > 0 {
                        status_col = status_col.child(
                            div()
                                .flex_none()
                                .whitespace_nowrap()
                                .text_style(&TEXT_SMALL, cx)
                                .font_weight(FontWeight(500.0))
                                .text_color(hsla(p.accent))
                                .child(format!("↑{} to push", item.ahead)),
                        );
                    }
                    if item.changed > 0 {
                        status_col = status_col.child(
                            Pill::new(format!("{} changed", item.changed))
                                .tone(PillTone::Neutral)
                                .compact(),
                        );
                    } else if item.behind > 0 {
                        status_col = status_col.child(
                            Pill::new(format!("↓{} behind", item.behind))
                                .tone(PillTone::Neutral)
                                .compact(),
                        );
                    }
                }

                // Aligned Opened column
                let opened_col = div()
                    .flex_none()
                    .w(px(col_opened_w))
                    .flex()
                    .justify_end()
                    .text_style(&TEXT_SMALL, cx)
                    .text_color(hsla(p.ink_faint))
                    .children(item.opened.clone());

                // Actions column (pin star + trash, shown on hover/selection)
                let mut actions_col = div()
                    .flex()
                    .flex_none()
                    .w(px(col_actions_w))
                    .items_center()
                    .justify_end()
                    .gap(px(SPACE_1));

                if let Some(pin_cb) = pin_cb {
                    let (star_icon, star_color) = if item.pinned {
                        (IconName::StarFilled, p.accent)
                    } else {
                        (IconName::Star, p.ink_muted)
                    };
                    let pin_btn = div()
                        .id(pin_id)
                        .track_focus(&pin_handle)
                        .tab_stop(true)
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(ROW_DIFF))
                        .rounded(px(RADIUS_SM))
                        .cursor_pointer()
                        .when(!is_selected, |el| el.opacity(0.0))
                        .group_hover("welcome-row", |style| style.opacity(1.0))
                        .hover(move |style| style.opacity(1.0).bg(btn_hover_bg))
                        .focus_visible(move |style| focus::inset_ring(style.opacity(1.0), ring))
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            pin_cb(repo_index, window, cx);
                        })
                        .child(Icon::new(star_icon).small().color(star_color));
                    actions_col = actions_col.child(pin_btn);
                }

                if let Some(remove_cb) = remove_cb {
                    let remove_btn = div()
                        .id(remove_id)
                        .track_focus(&remove_handle)
                        .tab_stop(true)
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(ROW_DIFF))
                        .rounded(px(RADIUS_SM))
                        .cursor_pointer()
                        .when(!is_selected, |el| el.opacity(0.0))
                        .group_hover("welcome-row", |style| style.opacity(1.0))
                        .hover(move |style| {
                            style.opacity(1.0).bg(btn_hover_bg).text_color(hover_ink)
                        })
                        .focus_visible(move |style| focus::inset_ring(style.opacity(1.0), ring))
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            remove_cb(repo_index, window, cx);
                        })
                        .child(Icon::new(IconName::Trash).small().color(p.ink_muted));
                    actions_col = actions_col.child(remove_btn);
                }

                let is_last = pos + 1 == visible_count;
                let mut row = div()
                    .id(row_id)
                    .group("welcome-row")
                    .track_focus(&row_handle)
                    .tab_stop(true)
                    .relative()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_3))
                    .h(px(TOOLBAR))
                    .px(px(SPACE_4))
                    .cursor_pointer()
                    .when(!is_last, |el| el.border_b_1().border_color(line_color))
                    .focus_visible(move |style| focus::inset_ring(style, ring))
                    .child(repo_col)
                    .child(branch_col)
                    .child(status_col)
                    .child(opened_col)
                    .child(actions_col);

                row = if is_selected {
                    row.bg(hsla(p.bg_raised)).child(
                        div()
                            .absolute()
                            .left(px(0.))
                            .top(px(0.))
                            .bottom(px(0.))
                            .w(px(focus::ACCENT_BAR_W))
                            .bg(hsla(p.accent)),
                    )
                } else {
                    row.hover(move |style| style.bg(hover_bg))
                };

                if let Some(open_cb) = open_cb {
                    row = row.on_click(move |_, window, cx| open_cb(repo_index, window, cx));
                }

                rows_el = rows_el.child(row);
            }
        }

        // Editorial header: Helix Staff + Invoke Git on left, real Buttons on right
        let (greeting, subtitle) = if total_count > 0 {
            (
                "Welcome back",
                "Pick a repository to continue, or start a new one.",
            )
        } else {
            (
                "Welcome to Invoke Git",
                "Open, clone, or initialize a repository to begin.",
            )
        };
        let mut brand_top = div().flex().items_baseline().gap(px(SPACE_2)).child(
            div()
                .text_style(&TEXT_DISPLAY, cx)
                .text_color(hsla(p.ink))
                .child(greeting),
        );
        if let Some(ver) = self.version {
            brand_top = brand_top.child(
                div()
                    .text_style(&TEXT_CODE_SMALL, cx)
                    .text_color(hsla(p.ink_faint))
                    .child(ver),
            );
        }

        let header = div()
            .flex()
            .flex_wrap()
            .items_end()
            .justify_between()
            .gap(px(SPACE_4))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_4))
                    .child(helix_logo(cx))
                    .child(
                        div().flex().flex_col().child(brand_top).child(
                            div()
                                .text_style(&TEXT_BODY, cx)
                                .text_color(hsla(p.ink_muted))
                                .child(subtitle),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(SPACE_2))
                    .child(
                        Button::new("welcome-open", "Open repository")
                            .primary()
                            .icon(IconName::Worktree)
                            .on_click(move |_, window, cx| on_open(window, cx)),
                    )
                    .children(on_clone.map(|on_clone| {
                        Button::new("welcome-clone", "Clone")
                            .icon(IconName::Branch)
                            .on_click(move |_, window, cx| on_clone(window, cx))
                    }))
                    .child(
                        Button::new("welcome-init", "Initialize")
                            .icon(IconName::Plus)
                            .on_click(move |_, window, cx| on_init(window, cx)),
                    ),
            );

        // Search bar at top of sheet
        let search_bar = div()
            .flex()
            .items_center()
            .min_h(px(TOOLBAR))
            .px(px(SPACE_4))
            .py(px(SPACE_2))
            .border_b_1()
            .border_color(line_color)
            .child(
                div().flex_1().min_w(px(0.)).child(match self.filter_input {
                    Some(input) => input,
                    None => div()
                        .flex()
                        .items_center()
                        .gap(px(SPACE_2))
                        .px(px(SPACE_2))
                        .py(px(SPACE_1))
                        .rounded(px(RADIUS_SM))
                        .bg(hsla(p.bg_app))
                        .border_1()
                        .border_color(hsla(p.line_control))
                        .child(Icon::new(IconName::Search).small().color(p.ink_faint))
                        .child(
                            div()
                                .text_style(&TEXT_BODY, cx)
                                .text_color(hsla(p.ink_faint))
                                .child("Filter repositories by name, folder, or branch…"),
                        )
                        .into_any_element(),
                }),
            );

        // Aligned column header
        let col_head = div()
            .flex()
            .items_center()
            .gap(px(SPACE_3))
            .h(px(ROW_LIST))
            .px(px(SPACE_4))
            .border_b_1()
            .border_color(line_color)
            .text_style(&TEXT_LABEL, cx)
            .text_color(hsla(p.ink_muted))
            .child(div().flex_1().min_w(px(0.)).child("REPOSITORY"))
            .child(div().flex_none().w(px(col_branch_w)).child("BRANCH"))
            .child(div().flex_none().w(px(col_status_w)).child("STATUS"))
            .child(
                div()
                    .flex_none()
                    .w(px(col_opened_w))
                    .flex()
                    .justify_end()
                    .child("OPENED"),
            )
            .child(div().flex_none().w(px(col_actions_w)));

        let sheet = div()
            .flex()
            .flex_col()
            .w_full()
            .rounded(px(RADIUS_LG))
            .bg(hsla(p.bg_panel))
            .border_1()
            .border_color(line_color)
            .overflow_hidden()
            .child(search_bar)
            .child(col_head)
            .child(rows_el);

        let hint = |key: &'static str, label: &'static str| {
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_1))
                .child(
                    div()
                        .text_style(&TEXT_CODE_SMALL, cx)
                        .text_color(hsla(p.ink_muted))
                        .child(key),
                )
                .child(
                    div()
                        .text_style(&TEXT_SMALL, cx)
                        .text_color(hsla(p.ink_faint))
                        .child(label),
                )
        };

        let footer = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap(px(SPACE_4))
            .h(px(ROW_LIST))
            .w_full()
            .px(px(SPACE_4))
            .bg(hsla(p.bg_panel))
            .border_t_1()
            .border_color(line_color)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_4))
                    .child(hint("↑ ↓", "select"))
                    .child(hint("Enter", "open"))
                    .child(hint("P", "pin"))
                    .child(hint("Ctrl+Shift+O", "initialize")),
            )
            .children(self.git_version.map(|git_ver| {
                div()
                    .flex_none()
                    .text_style(&TEXT_CODE_SMALL, cx)
                    .text_color(hsla(p.ink_faint))
                    .child(git_ver)
            }));

        div()
            .flex()
            .flex_col()
            .flex_1()
            .size_full()
            .bg(hsla(p.bg_app))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_h(px(0.))
                    .items_center()
                    .justify_center()
                    .p(px(SPACE_8))
                    .overflow_hidden()
                    .child(dither_backdrop(hsla(p.bg_raised), line_color))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_col()
                            .gap(px(SPACE_6))
                            .w(px(sheet_width))
                            .max_w_full()
                            .child(header)
                            .children(self.notices)
                            .child(sheet),
                    ),
            )
            .child(footer)
    }
}

/// Extension helper to keep conditional styling readable without importing a trait
/// into callers.
trait WhenExt: Sized {
    fn when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if condition { f(self) } else { self }
    }
}

impl<T> WhenExt for T {}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn sample_repo(title: &str, folder: &str, branch: Option<&str>, pinned: bool) -> RecentRepo {
        RecentRepo {
            title: title.to_owned().into(),
            folder: folder.to_owned().into(),
            path: format!(r"C:\work\{folder}\{title}").into(),
            branch: branch.map(|b| b.to_owned().into()),
            ahead: 0,
            behind: 0,
            changed: 0,
            phase: None,
            opened: None,
            pinned,
        }
    }

    #[test]
    fn parent_folder_extracts_immediate_parent_for_windows_and_unix() {
        assert_eq!(
            parent_folder_label(r"C:\Users\Acer\Documents\project\crm-emi\rep-fe"),
            "crm-emi"
        );
        assert_eq!(
            parent_folder_label(r"C:\Users\Acer\Documents\project\crm-emi\rep-fe\"),
            "crm-emi"
        );
        assert_eq!(parent_folder_label("/home/user/airtax/bugatti"), "airtax");
        assert_eq!(parent_folder_label(r"C:\repo"), "C:");
        assert_eq!(parent_folder_label("/repo"), "/");
        assert_eq!(parent_folder_label("repo"), "");
    }

    #[test]
    fn filter_keeps_pinned_first_and_matches_name_folder_and_branch() {
        let items = vec![
            sample_repo("astonmartin-fe", "airtax", Some("feat/login"), false),
            sample_repo("rep-fe", "crm-emi", Some("main"), true),
            sample_repo("bugatti", "airtax", Some("develop"), true),
            sample_repo("emi-be-pembayaran", "crm-emi", Some("main"), false),
        ];

        assert_eq!(filter_recent_indices(&items, ""), vec![1, 2, 0, 3]);
        assert_eq!(filter_recent_indices(&items, "airtax"), vec![2, 0]);
        assert_eq!(filter_recent_indices(&items, "feat/login"), vec![0]);
        assert_eq!(filter_recent_indices(&items, "crm main"), vec![1, 3]);
        assert!(filter_recent_indices(&items, "nonexistent").is_empty());
    }

    #[test]
    fn diagonal_sweep_has_top_right_light_and_quiet_center() {
        let top_right = diagonal_sweep_density(0.95, 0.05);
        let bot_left = diagonal_sweep_density(0.05, 0.95);
        let center = diagonal_sweep_density(0.5, 0.5);
        let top_left = diagonal_sweep_density(0.2, 0.2);
        assert!(top_right > 0.5, "top_right={top_right}");
        assert!(bot_left > 0.2, "bot_left={bot_left}");
        assert!(center < 0.12, "center={center}");
        assert!(top_left < 0.05, "top_left={top_left}");
    }

    #[test]
    fn canonical_dither_runs_are_non_empty_and_bounded() {
        let (cols, rows) = (640, 330);
        let runs = dither_runs(cols, rows);
        assert!(!runs.is_empty());
        assert!(runs.iter().any(|r| r.level == 1));
        assert!(runs.iter().any(|r| r.level == 2));
        for run in &runs {
            assert!(run.x0 < run.x1);
            assert!(usize::from(run.x1) <= cols);
            assert!(usize::from(run.y) < rows);
            assert!(matches!(run.level, 1 | 2));
        }
    }

    proptest! {
        #[test]
        fn density_stays_within_unit_interval(u in -1.0f32..2.0, v in -1.0f32..2.0) {
            let d = diagonal_sweep_density(u, v);
            prop_assert!((0.0..=1.0).contains(&d));
            prop_assert!(d.is_finite());
        }

        #[test]
        fn bayer_thresholds_stay_strictly_inside_unit_interval(x in 0usize..256, y in 0usize..256) {
            let t = bayer_8x8(x, y);
            prop_assert!(t > 0.0 && t < 1.0);
        }

        #[test]
        fn dither_runs_never_overlap_on_same_row(cols in 1usize..48, rows in 1usize..32) {
            let runs = dither_runs(cols, rows);
            for pair in runs.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                prop_assert!(a.y <= b.y);
                if a.y == b.y {
                    if a.level == b.level {
                        prop_assert!(a.x1 < b.x0);
                    } else {
                        prop_assert!(a.x1 <= b.x0);
                    }
                }
            }
        }

        #[test]
        fn filter_always_orders_pinned_before_unpinned(
            flags in proptest::collection::vec(any::<bool>(), 0..16),
            query in "[a-z ]{0,8}",
        ) {
            let items: Vec<RecentRepo> = flags
                .into_iter()
                .enumerate()
                .map(|(i, pinned)| sample_repo(&format!("repo-{i}"), "proj", Some("main"), pinned))
                .collect();
            let result = filter_recent_indices(&items, &query);
            let mut seen_unpinned = false;
            for idx in result {
                let is_pinned = items[idx].pinned;
                if !is_pinned {
                    seen_unpinned = true;
                } else {
                    prop_assert!(!seen_unpinned);
                }
            }
        }
    }
}
