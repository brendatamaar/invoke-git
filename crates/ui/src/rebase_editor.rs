//! Interactive rebase editor component (P4b): a reorderable list of commits
//! with drag-to-reorder, up/down controls, per-commit action picker
//! (`pick`, `squash`, `fixup`, `edit`, `drop`), and live plan validation.
//!
//! All colours, typography, spacing, radii and row heights come from `tokens`.
//! The model (`RebaseEditorModel`) is pure and tested independently of GPUI.

use gpui::prelude::FluentBuilder;
use gpui::{
    AnchoredPositionMode, Context, CursorStyle, ElementId, EventEmitter, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Pixels, Point, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, anchored, deferred, div, point, px,
};
use invoke_core::{Oid, PlanError, RebaseAction, RebasePlan};
use tokens::{
    RADIUS_MD, RADIUS_SM, ROW_DIFF, ROW_LIST, SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_6, SPACE_8,
    TEXT_BODY, TEXT_BODY_MEDIUM, TEXT_CODE_SMALL, TEXT_SMALL, TEXT_TITLE,
};

use crate::components::{
    Banner, BannerKind, Button, Pill, PillTone, menu_surface, menu_window_margin,
};
use crate::convert::hsla;
use crate::focus;
use crate::text::TextStyleExt;
use crate::theme::ThemeExt;

/// All supported interactive rebase actions in menu order.
pub const ALL_ACTIONS: [RebaseAction; 5] = [
    RebaseAction::Pick,
    RebaseAction::Squash,
    RebaseAction::Fixup,
    RebaseAction::Edit,
    RebaseAction::Drop,
];

/// Short label for an action badge or dropdown item.
pub const fn action_label(action: RebaseAction) -> &'static str {
    match action {
        RebaseAction::Pick => "pick",
        RebaseAction::Squash => "squash",
        RebaseAction::Fixup => "fixup",
        RebaseAction::Edit => "edit",
        RebaseAction::Drop => "drop",
    }
}

/// One-line explanation shown in the action dropdown.
pub const fn action_description(action: RebaseAction) -> &'static str {
    match action {
        RebaseAction::Pick => "Keep this commit as it is",
        RebaseAction::Squash => "Meld into the previous kept commit",
        RebaseAction::Fixup => "Meld into previous and discard message",
        RebaseAction::Edit => "Pause after applying so you can amend",
        RebaseAction::Drop => "Remove this commit from history",
    }
}

/// Plain-English explanation of a [`PlanError`].
pub const fn plan_error_message(error: PlanError) -> &'static str {
    match error {
        PlanError::Empty => "There are no commits to rebase.",
        PlanError::ContainsUpstream => "The upstream commit cannot be part of the rebase plan.",
        PlanError::DuplicateCommit => "A commit appears more than once in the plan.",
        PlanError::MissingSquashTarget => {
            "The first kept commit cannot be squashed or fixed up. Change it to pick or edit, or move another kept commit above it."
        }
    }
}

/// One commit row in the interactive rebase editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RebaseRow {
    pub oid: Oid,
    pub short_hash: SharedString,
    pub subject: SharedString,
    pub author: SharedString,
    pub action: RebaseAction,
}

impl RebaseRow {
    pub fn new(
        oid: Oid,
        subject: impl Into<SharedString>,
        author: impl Into<SharedString>,
    ) -> Self {
        let hex = oid.as_hex();
        let short = hex[..7.min(hex.len())].to_owned();
        Self {
            oid,
            short_hash: short.into(),
            subject: subject.into(),
            author: author.into(),
            action: RebaseAction::Pick,
        }
    }
}

/// Summary counts of actions currently selected in the plan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActionCounts {
    pub pick: usize,
    pub squash: usize,
    pub fixup: usize,
    pub edit: usize,
    pub drop: usize,
}

impl ActionCounts {
    /// Commits in the plan before the rebase.
    pub const fn total(&self) -> usize {
        self.pick + self.squash + self.fixup + self.edit + self.drop
    }

    /// Commits left after the rebase: squash and fixup meld into the previous
    /// kept commit and drop removes one, so only pick and edit survive.
    pub const fn resulting(&self) -> usize {
        self.pick + self.edit
    }
}

/// Pure, testable model of the interactive rebase plan being edited.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RebaseEditorModel {
    upstream: Oid,
    rows: Vec<RebaseRow>,
}

impl RebaseEditorModel {
    pub fn new(upstream: Oid, rows: Vec<RebaseRow>) -> Self {
        Self { upstream, rows }
    }

    pub fn upstream(&self) -> &Oid {
        &self.upstream
    }

    pub fn rows(&self) -> &[RebaseRow] {
        &self.rows
    }

    /// Move row at `from` to index `to`. Returns `true` when the order changed.
    pub fn move_row(&mut self, from: usize, to: usize) -> bool {
        if from >= self.rows.len() || to >= self.rows.len() || from == to {
            return false;
        }
        let row = self.rows.remove(from);
        self.rows.insert(to, row);
        true
    }

    /// Move row at `index` one slot earlier (older).
    pub fn move_up(&mut self, index: usize) -> bool {
        if index == 0 || index >= self.rows.len() {
            return false;
        }
        self.move_row(index, index - 1)
    }

    /// Move row at `index` one slot later (newer).
    pub fn move_down(&mut self, index: usize) -> bool {
        if index + 1 >= self.rows.len() {
            return false;
        }
        self.move_row(index, index + 1)
    }

    /// Set the action for row `index`. Returns `true` when it changed.
    pub fn set_action(&mut self, index: usize, action: RebaseAction) -> bool {
        let Some(row) = self.rows.get_mut(index) else {
            return false;
        };
        if row.action == action {
            return false;
        }
        row.action = action;
        true
    }

    /// Whether `index` has a kept (non-`Drop`) commit before it to squash/fixup into.
    pub fn can_squash_or_fixup(&self, index: usize) -> bool {
        if index >= self.rows.len() {
            return false;
        }
        self.rows[..index]
            .iter()
            .any(|row| row.action != RebaseAction::Drop)
    }

    /// Row-level warning when this specific row causes a validation error.
    pub fn row_warning(&self, index: usize) -> Option<&'static str> {
        let row = self.rows.get(index)?;
        if matches!(row.action, RebaseAction::Squash | RebaseAction::Fixup)
            && !self.can_squash_or_fixup(index)
        {
            return Some("Needs a kept commit above");
        }
        None
    }

    /// Validate and build a core [`RebasePlan`].
    pub fn to_plan(&self) -> Result<RebasePlan, PlanError> {
        let steps = self
            .rows
            .iter()
            .map(|row| (row.oid.clone(), row.action))
            .collect();
        RebasePlan::new(self.upstream.clone(), steps)
    }

    /// Current plan validation error, if any.
    pub fn validation_error(&self) -> Option<PlanError> {
        self.to_plan().err()
    }

    /// Counts of each action in the current plan.
    pub fn counts(&self) -> ActionCounts {
        let mut counts = ActionCounts::default();
        for row in &self.rows {
            match row.action {
                RebaseAction::Pick => counts.pick += 1,
                RebaseAction::Squash => counts.squash += 1,
                RebaseAction::Fixup => counts.fixup += 1,
                RebaseAction::Edit => counts.edit += 1,
                RebaseAction::Drop => counts.drop += 1,
            }
        }
        counts
    }
}

/// Events emitted by [`RebaseEditor`] to its host view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RebaseEditorEvent {
    /// Emitted whenever rows are reordered or an action changes.
    PlanChanged(Result<RebasePlan, PlanError>),
    /// The user clicked Start rebase.
    StartRequested,
    /// The user clicked Cancel.
    CancelRequested,
}

/// GPUI interactive rebase plan editor.
pub struct RebaseEditor {
    model: RebaseEditorModel,
    source_label: SharedString,
    upstream_label: SharedString,
    /// Row index whose action picker popover is open, and where it opened.
    open_menu: Option<(usize, Point<Pixels>)>,
    /// Row index currently being dragged with the primary mouse button.
    dragging: Option<usize>,
    /// Row index currently hovered as the drop target while dragging.
    drag_target: Option<usize>,
    /// External guard (e.g., busy or uncommitted changes) disabling Start.
    start_disabled_reason: Option<SharedString>,
}

impl EventEmitter<RebaseEditorEvent> for RebaseEditor {}

impl RebaseEditor {
    pub fn new(
        model: RebaseEditorModel,
        source_label: impl Into<SharedString>,
        upstream_label: impl Into<SharedString>,
    ) -> Self {
        Self {
            model,
            source_label: source_label.into(),
            upstream_label: upstream_label.into(),
            open_menu: None,
            dragging: None,
            drag_target: None,
            start_disabled_reason: None,
        }
    }

    pub fn model(&self) -> &RebaseEditorModel {
        &self.model
    }

    pub fn set_start_disabled_reason(
        &mut self,
        reason: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        if self.start_disabled_reason != reason {
            self.start_disabled_reason = reason;
            cx.notify();
        }
    }

    fn emit_change(&mut self, cx: &mut Context<Self>) {
        cx.emit(RebaseEditorEvent::PlanChanged(self.model.to_plan()));
        cx.notify();
    }

    fn move_up(&mut self, index: usize, cx: &mut Context<Self>) {
        self.open_menu = None;
        if self.model.move_up(index) {
            self.emit_change(cx);
        }
    }

    fn move_down(&mut self, index: usize, cx: &mut Context<Self>) {
        self.open_menu = None;
        if self.model.move_down(index) {
            self.emit_change(cx);
        }
    }

    fn set_action(&mut self, index: usize, action: RebaseAction, cx: &mut Context<Self>) {
        self.open_menu = None;
        if self.model.set_action(index, action) {
            self.emit_change(cx);
        } else {
            cx.notify();
        }
    }

    fn toggle_menu(&mut self, index: usize, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.open_menu = match self.open_menu {
            Some((open, _)) if open == index => None,
            _ => Some((index, at)),
        };
        cx.notify();
    }

    /// Closes the action popover; `true` when one was open (for Esc handling).
    pub fn dismiss_overlay(&mut self, cx: &mut Context<Self>) -> bool {
        let was_open = self.open_menu.take().is_some();
        if was_open {
            cx.notify();
        }
        was_open
    }

    fn start_drag(&mut self, index: usize, cx: &mut Context<Self>) {
        self.open_menu = None;
        self.dragging = Some(index);
        self.drag_target = Some(index);
        cx.notify();
    }

    fn update_drag(&mut self, target: usize, cx: &mut Context<Self>) {
        if self.dragging.is_some() && self.drag_target != Some(target) {
            self.drag_target = Some(target);
            cx.notify();
        }
    }

    fn finish_drag(&mut self, cx: &mut Context<Self>) {
        let Some(from) = self.dragging.take() else {
            return;
        };
        let to = self.drag_target.take().unwrap_or(from);
        if self.model.move_row(from, to) {
            self.emit_change(cx);
        } else {
            cx.notify();
        }
    }

    fn cancel_drag(&mut self, cx: &mut Context<Self>) {
        if self.dragging.take().is_some() || self.drag_target.take().is_some() {
            cx.notify();
        }
    }

    /// The action picker for row `index`, drawn above everything at `at`.
    ///
    /// A transparent window-sized backdrop closes it on an outside click; the
    /// menu is clamped to stay `menu_window_margin` away from the window edges.
    fn action_popover(
        &self,
        index: usize,
        current: RebaseAction,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = cx.palette();
        let ring = focus::ring_color(cx);
        let viewport = window.viewport_size();
        let margin = menu_window_margin().top;
        let width = px(SPACE_8 * 8.0);
        let item_h = ROW_LIST + SPACE_4;
        let height = px(item_h * ALL_ACTIONS.len() as f32 + SPACE_3);
        let left = at.x.min(viewport.width - width - margin).max(margin);
        let top = if at.y + height + margin > viewport.height {
            (at.y - height - px(SPACE_2)).max(margin)
        } else {
            at.y + px(SPACE_1)
        };

        let mut menu = menu_surface("rebase-action-menu", SPACE_8 * 8.0, cx)
            .w(width)
            .absolute()
            .left(left)
            .top(top)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        for action in ALL_ACTIONS {
            let chosen = current == action;
            let accent = action_accent(action, p);
            let pick_ent = cx.entity();
            let pick_id = ElementId::from(("rebase-pick-action", index * 8 + action as usize));
            let pick_focus = focus::handle(&pick_id, window, cx);
            let hover_bg = hsla(p.bg_hover);
            menu = menu.child(
                div()
                    .id(pick_id)
                    .track_focus(&pick_focus)
                    .tab_stop(true)
                    .flex()
                    .items_center()
                    .gap(px(SPACE_2))
                    .px(px(SPACE_2))
                    .py(px(SPACE_1 + 2.0))
                    .rounded(px(RADIUS_MD))
                    .cursor_pointer()
                    .when(chosen, |item| item.bg(hsla(p.bg_hover)))
                    .hover(move |style| style.bg(hover_bg))
                    .focus_visible(move |style| focus::ring(style, ring))
                    .on_click(move |_, _, cx| {
                        pick_ent.update(cx, |this, cx| this.set_action(index, action, cx));
                    })
                    .child(
                        div()
                            .flex_none()
                            .size(px(8.))
                            .rounded_full()
                            .bg(hsla(accent)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .child(
                                div()
                                    .text_style(&TEXT_BODY_MEDIUM, cx)
                                    .text_color(hsla(accent))
                                    .child(action_label(action)),
                            )
                            .child(
                                div()
                                    .text_style(&TEXT_SMALL, cx)
                                    .text_color(hsla(p.ink_faint))
                                    .child(action_description(action)),
                            ),
                    )
                    .children(chosen.then(|| {
                        div()
                            .flex_none()
                            .text_style(&TEXT_BODY_MEDIUM, cx)
                            .text_color(hsla(p.accent))
                            .child("✓")
                    })),
            );
        }

        let close = cx.entity();
        deferred(
            anchored()
                .position_mode(AnchoredPositionMode::Window)
                .position(point(px(0.), px(0.)))
                .child(
                    div()
                        .id("rebase-action-backdrop")
                        .relative()
                        .w(viewport.width)
                        .h(viewport.height)
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                            close.update(cx, |this, cx| {
                                this.dismiss_overlay(cx);
                            });
                        })
                        .child(menu),
                ),
        )
        .with_priority(2)
    }
}

/// Solid colour of an action (left strip, dots): neutral for pick, accent for the
/// two melds, warning for edit and the removal ink for drop.
fn action_accent(action: RebaseAction, p: &tokens::Palette) -> tokens::Rgba {
    match action {
        RebaseAction::Pick => p.ink_faint,
        RebaseAction::Squash | RebaseAction::Fixup => p.accent,
        RebaseAction::Edit => p.warning,
        RebaseAction::Drop => p.remove_ink,
    }
}

fn action_colors(action: RebaseAction, p: &tokens::Palette) -> (tokens::Rgba, tokens::Rgba) {
    match action {
        RebaseAction::Pick => (p.bg_raised, p.ink),
        RebaseAction::Squash | RebaseAction::Fixup => (p.accent_soft, p.accent),
        RebaseAction::Edit => (p.warning_soft, p.warning),
        RebaseAction::Drop => (p.remove_bg, p.remove_ink),
    }
}

impl Render for RebaseEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let ring = focus::ring_color(cx);
        let validation = self.model.validation_error();
        let counts = self.model.counts();
        let row_count = self.model.rows().len();
        let can_start = validation.is_none() && self.start_disabled_reason.is_none();

        let mut summary = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(SPACE_2))
            .pt(px(SPACE_1));
        for (action, count) in [
            (RebaseAction::Pick, counts.pick),
            (RebaseAction::Squash, counts.squash),
            (RebaseAction::Fixup, counts.fixup),
            (RebaseAction::Edit, counts.edit),
            (RebaseAction::Drop, counts.drop),
        ] {
            if count == 0 {
                continue;
            }
            let (chip_bg, chip_fg) = action_colors(action, p);
            summary = summary.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_1 + 2.0))
                    .px(px(SPACE_2))
                    .h(px(ROW_DIFF))
                    .rounded(px(RADIUS_SM))
                    .bg(hsla(chip_bg))
                    .border_1()
                    .border_color(hsla(p.line))
                    .text_style(&TEXT_SMALL, cx)
                    .text_color(hsla(chip_fg))
                    .child(
                        div()
                            .size(px(6.))
                            .rounded_full()
                            .bg(hsla(action_accent(action, p))),
                    )
                    .child(format!("{count} {}", action_label(action))),
            );
        }
        summary = summary.child(
            div()
                .ml(px(SPACE_2))
                .text_style(&TEXT_SMALL, cx)
                .text_color(hsla(p.ink_muted))
                .child(format!(
                    "Result: {} → {} commits",
                    counts.total(),
                    counts.resulting()
                )),
        );

        let (cancel, start) = (cx.entity(), cx.entity());
        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap(px(SPACE_3))
            .px(px(SPACE_4))
            .py(px(SPACE_3))
            .bg(hsla(p.bg_panel))
            .border_b_1()
            .border_color(hsla(p.line))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w(px(0.))
                    .gap(px(SPACE_1))
                    .child(
                        div()
                            .text_style(&TEXT_TITLE, cx)
                            .text_color(hsla(p.ink))
                            .child(format!(
                                "Rebase {} onto {}",
                                self.source_label, self.upstream_label
                            )),
                    )
                    .child(
                        div()
                            .text_style(&TEXT_SMALL, cx)
                            .text_color(hsla(p.ink_muted))
                            .child("Runs top to bottom · drag rows or use arrows to reorder"),
                    )
                    .child(summary),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(SPACE_2))
                    .child(Button::new("rebase-cancel", "Cancel").ghost().on_click(
                        move |_, _, cx| {
                            cancel.update(cx, |_, cx| cx.emit(RebaseEditorEvent::CancelRequested));
                        },
                    ))
                    .child(
                        Button::new("rebase-start", "Start rebase")
                            .primary()
                            .disabled(!can_start)
                            .on_click(move |_, _, cx| {
                                start
                                    .update(cx, |_, cx| cx.emit(RebaseEditorEvent::StartRequested));
                            }),
                    ),
            );

        let mut banners = div().flex().flex_col().flex_none().gap(px(SPACE_2));
        let mut has_banner = false;
        if let Some(error) = validation {
            banners = banners.child(Banner::new(BannerKind::Warning, plan_error_message(error)));
            has_banner = true;
        }
        if let Some(reason) = &self.start_disabled_reason {
            banners = banners.child(Banner::new(BannerKind::Warning, reason.clone()));
            has_banner = true;
        }
        let banner_strip = has_banner.then(|| {
            banners
                .px(px(SPACE_4))
                .py(px(SPACE_2))
                .bg(hsla(p.bg_panel))
                .border_b_1()
                .border_color(hsla(p.line))
        });

        let mut list = div()
            .id("rebase-row-list")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .p(px(SPACE_4))
            .gap(px(SPACE_2))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.finish_drag(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.cancel_drag(cx)),
            );

        let mut fold_target: Option<&RebaseRow> = None;
        let mut popover: Option<gpui::AnyElement> = None;
        for (index, row) in self.model.rows().iter().enumerate() {
            let is_dragged = self.dragging == Some(index);
            let is_drop_target = self.dragging.is_some()
                && self.drag_target == Some(index)
                && self.dragging != Some(index);
            let drop_above = self.dragging.is_some_and(|from| index < from);
            let row_warn = self.model.row_warning(index);
            let (badge_bg, badge_fg) = action_colors(row.action, p);
            let is_drop = row.action == RebaseAction::Drop;
            let menu_at = self
                .open_menu
                .and_then(|(open, at)| (open == index).then_some(at));
            let melds = matches!(row.action, RebaseAction::Squash | RebaseAction::Fixup)
                && fold_target.is_some();
            let effect = match row.action {
                RebaseAction::Pick | RebaseAction::Edit => {
                    fold_target = Some(row);
                    None
                }
                RebaseAction::Squash | RebaseAction::Fixup => fold_target.map(|target| {
                    format!("Combines with {} · {}", target.short_hash, target.subject)
                }),
                RebaseAction::Drop => Some("Omitted from the rebased branch".to_owned()),
            };

            let (up_ent, down_ent, menu_ent) = (cx.entity(), cx.entity(), cx.entity());

            let drag_id = ElementId::from(("rebase-drag", index));
            let drag_focus = focus::handle(&drag_id, window, cx);
            let handle = div()
                .id(drag_id)
                .track_focus(&drag_focus)
                .tab_stop(true)
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(SPACE_6))
                .h(px(ROW_LIST))
                .rounded(px(RADIUS_SM))
                .cursor(if is_dragged {
                    CursorStyle::ClosedHand
                } else {
                    CursorStyle::OpenHand
                })
                .text_style(&TEXT_BODY_MEDIUM, cx)
                .text_color(hsla(p.ink_faint))
                .hover(|style| style.bg(hsla(p.bg_hover)).text_color(hsla(p.ink)))
                .focus_visible(move |style| focus::ring(style, ring))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| this.start_drag(index, cx)),
                )
                .child("⋮⋮");

            let order_badge = div()
                .flex_none()
                .w(px(SPACE_6))
                .text_right()
                .text_style(&TEXT_CODE_SMALL, cx)
                .text_color(hsla(p.ink_faint))
                .child(format!("{}", index + 1));

            let action_id = ElementId::from(("rebase-action", index));
            let action_focus = focus::handle(&action_id, window, cx);
            let action_btn = div()
                .id(action_id)
                .track_focus(&action_focus)
                .tab_stop(true)
                .flex()
                .flex_none()
                .items_center()
                .justify_between()
                .w(px(SPACE_8 * 3.))
                .gap(px(SPACE_1))
                .h(px(ROW_LIST))
                .px(px(SPACE_2))
                .rounded(px(RADIUS_SM))
                .bg(hsla(badge_bg))
                .border_1()
                .border_color(hsla(if row_warn.is_some() {
                    p.warning
                } else {
                    p.line_control
                }))
                .cursor_pointer()
                .hover(|style| style.opacity(0.9))
                .focus_visible(move |style| focus::ring(style, ring))
                .text_style(&TEXT_BODY_MEDIUM, cx)
                .text_color(hsla(badge_fg))
                .on_click(move |event, _, cx| {
                    let at = event.position();
                    menu_ent.update(cx, |this, cx| this.toggle_menu(index, at, cx));
                })
                .child(action_label(row.action))
                .child("▾");

            let hash = div()
                .flex_none()
                .text_style(&TEXT_CODE_SMALL, cx)
                .text_color(hsla(p.ink_muted))
                .child(row.short_hash.clone());

            let subject = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .child(
                    div()
                        .truncate()
                        .text_style(&TEXT_BODY, cx)
                        .text_color(hsla(if is_drop { p.ink_muted } else { p.ink }))
                        .when(is_drop, |text| text.line_through())
                        .child(row.subject.clone()),
                )
                .children(effect.map(|effect| {
                    div()
                        .truncate()
                        .text_style(&TEXT_SMALL, cx)
                        .text_color(hsla(badge_fg))
                        .child(effect)
                }));

            let author = div()
                .flex_none()
                .max_w(px(SPACE_8 * 4.))
                .truncate()
                .text_style(&TEXT_SMALL, cx)
                .text_color(hsla(p.ink_faint))
                .child(row.author.clone());

            let warn_pill = row_warn.map(|msg| Pill::new(msg).tone(PillTone::Warning).compact());

            let arrows = div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(SPACE_1))
                .child(
                    Button::new(("rebase-up", index), "↑")
                        .ghost()
                        .disabled(index == 0)
                        .on_click(move |_, _, cx| {
                            up_ent.update(cx, |this, cx| this.move_up(index, cx));
                        }),
                )
                .child(
                    Button::new(("rebase-down", index), "↓")
                        .ghost()
                        .disabled(index + 1 >= row_count)
                        .on_click(move |_, _, cx| {
                            down_ent.update(cx, |this, cx| this.move_down(index, cx));
                        }),
                );

            let mut row_card = div()
                .id(("rebase-row", index))
                .flex()
                .flex_col()
                .relative()
                .overflow_hidden()
                .when(melds, |card| card.ml(px(SPACE_6)))
                .when(is_drop, |card| card.opacity(0.6))
                .rounded(px(RADIUS_MD))
                .border_1()
                .border_color(hsla(if is_drop_target {
                    p.accent
                } else if row_warn.is_some() {
                    p.warning
                } else {
                    p.line
                }))
                .bg(hsla(if is_dragged {
                    p.accent_soft
                } else {
                    p.bg_panel
                }))
                .on_mouse_move(cx.listener(move |this, _, _, cx| {
                    this.update_drag(index, cx);
                }));

            if is_drop_target {
                row_card = if drop_above {
                    row_card.border_t_2()
                } else {
                    row_card.border_b_2()
                };
            }

            let main_line = div()
                .flex()
                .items_center()
                .gap(px(SPACE_2))
                .px(px(SPACE_2))
                .py(px(SPACE_2))
                .child(handle)
                .child(order_badge)
                .child(action_btn)
                .child(hash)
                .child(subject)
                .children(warn_pill)
                .child(author)
                .child(arrows);

            row_card = row_card
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(3.))
                        .bg(hsla(action_accent(row.action, p))),
                )
                .child(main_line);

            if let Some(at) = menu_at {
                popover = Some(
                    self.action_popover(index, row.action, at, window, cx)
                        .into_any_element(),
                );
            }

            list = list.child(row_card);
        }

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .bg(hsla(p.bg_app))
            .child(header)
            .children(banner_strip)
            .child(list)
            .children(popover)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use proptest::prelude::*;

    use super::*;

    fn oid(n: u8) -> Oid {
        Oid::from_hex(&format!("{n:040x}")).unwrap()
    }

    fn model_of(count: u8) -> RebaseEditorModel {
        let rows = (1..=count)
            .map(|n| RebaseRow::new(oid(n), format!("Commit {n}"), "Ada"))
            .collect();
        RebaseEditorModel::new(oid(0), rows)
    }

    fn arb_action() -> impl Strategy<Value = RebaseAction> {
        prop_oneof![
            Just(RebaseAction::Pick),
            Just(RebaseAction::Squash),
            Just(RebaseAction::Fixup),
            Just(RebaseAction::Edit),
            Just(RebaseAction::Drop),
        ]
    }

    #[test]
    fn first_kept_commit_cannot_squash_or_fixup() {
        let mut model = model_of(3);
        assert_eq!(model.validation_error(), None);
        assert!(!model.can_squash_or_fixup(0));
        assert!(model.can_squash_or_fixup(1));

        assert!(model.set_action(0, RebaseAction::Squash));
        assert_eq!(
            model.validation_error(),
            Some(PlanError::MissingSquashTarget)
        );
        assert!(model.row_warning(0).is_some());

        // Dropping row 0 makes row 1 the first kept commit.
        model.set_action(0, RebaseAction::Drop);
        model.set_action(1, RebaseAction::Fixup);
        assert!(!model.can_squash_or_fixup(1));
        assert_eq!(
            model.validation_error(),
            Some(PlanError::MissingSquashTarget)
        );
        assert!(model.row_warning(1).is_some());

        // Moving row 2 (Pick) to index 0 makes row 1 (now index 2) valid.
        assert!(model.move_row(2, 0));
        assert_eq!(model.validation_error(), None);
        assert_eq!(model.row_warning(2), None);
    }

    #[test]
    fn move_up_and_down_respect_bounds() {
        let mut model = model_of(2);
        assert!(!model.move_up(0));
        assert!(!model.move_down(1));
        assert!(model.move_down(0));
        assert_eq!(model.rows()[0].oid, oid(2));
        assert_eq!(model.rows()[1].oid, oid(1));
        assert!(model.move_up(1));
        assert_eq!(model.rows()[0].oid, oid(1));
    }

    #[test]
    fn resulting_commits_keep_only_pick_and_edit() {
        let counts = ActionCounts {
            pick: 3,
            squash: 1,
            fixup: 2,
            edit: 1,
            drop: 1,
        };
        assert_eq!(counts.total(), 8);
        assert_eq!(counts.resulting(), 4);
    }

    #[test]
    fn counts_track_every_action() {
        let mut model = model_of(5);
        model.set_action(1, RebaseAction::Squash);
        model.set_action(2, RebaseAction::Fixup);
        model.set_action(3, RebaseAction::Edit);
        model.set_action(4, RebaseAction::Drop);
        assert_eq!(
            model.counts(),
            ActionCounts {
                pick: 1,
                squash: 1,
                fixup: 1,
                edit: 1,
                drop: 1,
            }
        );
    }

    proptest! {
        /// Any sequence of reorders preserves the exact set of commits without duplicates or loss.
        #[test]
        fn reorders_preserve_commit_set(
            count in 1u8..12,
            moves in prop::collection::vec((0usize..12, 0usize..12), 0..24),
        ) {
            let mut model = model_of(count);
            let original: BTreeSet<Oid> = model.rows().iter().map(|r| r.oid.clone()).collect();
            for (from, to) in moves {
                model.move_row(from, to);
            }
            let after: BTreeSet<Oid> = model.rows().iter().map(|r| r.oid.clone()).collect();
            prop_assert_eq!(model.rows().len(), usize::from(count));
            prop_assert_eq!(after, original);
        }

        /// UI validation agrees with core RebasePlan::new for every action assignment.
        #[test]
        fn validation_matches_first_kept_rule(
            actions in prop::collection::vec(arb_action(), 1..10),
        ) {
            let mut model = model_of(actions.len() as u8);
            for (i, action) in actions.iter().copied().enumerate() {
                model.set_action(i, action);
            }
            let first_kept = actions.iter().find(|a| **a != RebaseAction::Drop).copied();
            let should_fail = matches!(
                first_kept,
                Some(RebaseAction::Squash | RebaseAction::Fixup)
            );
            prop_assert_eq!(
                model.validation_error(),
                should_fail.then_some(PlanError::MissingSquashTarget)
            );
            let any_row_warn = (0..actions.len()).any(|i| model.row_warning(i).is_some());
            prop_assert_eq!(any_row_warn, should_fail);
        }

        /// The summary never loses or invents a commit: total is the row count and
        /// the result is exactly the pick and edit rows.
        #[test]
        fn summary_counts_agree_with_the_rows(
            actions in prop::collection::vec(arb_action(), 0..12),
        ) {
            let mut model = model_of(actions.len() as u8);
            for (i, action) in actions.iter().copied().enumerate() {
                model.set_action(i, action);
            }
            let counts = model.counts();
            prop_assert_eq!(counts.total(), actions.len());
            let kept = actions
                .iter()
                .filter(|a| matches!(a, RebaseAction::Pick | RebaseAction::Edit))
                .count();
            prop_assert_eq!(counts.resulting(), kept);
            prop_assert!(counts.resulting() <= counts.total());
        }
    }
}
