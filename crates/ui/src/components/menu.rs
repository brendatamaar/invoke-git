//! Unified popover menu surface, section label, and stacked 2-line [`MenuItem`].
//!
//! Every dropdown and context menu in Invoke Git uses [`MenuItem`] so all items
//! share the same left icon slot, `body-medium` (`ink`) action title, optional
//! `small` (`ink-faint`) description, and tokenised hover / active / danger states.

use gpui::{
    App, ClickEvent, CursorStyle, Div, Edges, ElementId, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Pixels, RenderOnce, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use tokens::{
    RADIUS_LG, RADIUS_MD, ROW_DIFF, ROW_LIST, SPACE_1, SPACE_2, SPACE_4, TEXT_BODY_MEDIUM,
    TEXT_LABEL, TEXT_SMALL,
};

use crate::components::{Icon, IconName};
use crate::convert::{hsla, shadows};
use crate::focus;
use crate::text::TextStyleExt;
use crate::theme::ThemeExt;

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Standard floating menu container (`bg-raised`, `line`, `radius-lg`, `shadow-overlay`).
pub fn menu_surface(id: impl Into<ElementId>, min_w: f32, cx: &App) -> Stateful<Div> {
    let p = cx.palette();
    div()
        .id(id)
        .occlude()
        .flex()
        .flex_col()
        .min_w(px(min_w))
        .gap(px(SPACE_1 / 2.0))
        .p(px(SPACE_1))
        .rounded(px(RADIUS_LG))
        .border_1()
        .border_color(hsla(p.line))
        .bg(hsla(p.bg_raised))
        .shadow(shadows(p.shadow_overlay))
}

/// Gap kept between a floating menu and the window edge (taskbar, title bar)
/// when `anchored().snap_to_window_with_margin(..)` has to shift it.
pub fn menu_window_margin() -> Edges<Pixels> {
    Edges::all(px(SPACE_4))
}

/// Uppercase `label` section heading inside a popover menu.
pub fn menu_label(text: impl Into<SharedString>, cx: &App) -> Div {
    let p = cx.palette();
    div()
        .px(px(SPACE_2))
        .pt(px(SPACE_1 + 1.0))
        .pb(px(SPACE_1 / 2.0))
        .text_style(&TEXT_LABEL, cx)
        .text_color(hsla(p.ink_faint))
        .child(text.into())
}

/// A left-aligned menu row with an outline icon, `body-medium` action title,
/// and optional `small` description underneath.
#[derive(IntoElement)]
pub struct MenuItem {
    id: ElementId,
    icon: IconName,
    label: SharedString,
    description: Option<SharedString>,
    shortcut: Option<SharedString>,
    active: bool,
    danger: bool,
    disabled: bool,
    on_click: Option<ClickHandler>,
}

impl MenuItem {
    pub fn new(id: impl Into<ElementId>, icon: IconName, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon,
            label: label.into(),
            description: None,
            shortcut: None,
            active: false,
            danger: false,
            disabled: false,
            on_click: None,
        }
    }

    pub fn description(mut self, text: impl Into<SharedString>) -> Self {
        let text = text.into();
        if !text.is_empty() {
            self.description = Some(text);
        }
        self
    }

    /// A key hint (`Enter`, `F2`) shown faint at the row's right end. Only
    /// pass a shortcut that is really wired.
    pub fn shortcut(mut self, hint: impl Into<SharedString>) -> Self {
        let hint = hint.into();
        if !hint.is_empty() {
            self.shortcut = Some(hint);
        }
        self
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for MenuItem {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette();
        let ring = focus::ring_color(cx);
        let handle = focus::handle_with_tab_stop(&self.id, !self.disabled, window, cx);
        let has_desc = self.description.is_some();

        let icon_color = if self.danger {
            p.danger
        } else if self.active {
            p.accent
        } else {
            p.ink_muted
        };
        let title_color = if self.danger {
            p.danger
        } else if self.active {
            p.accent
        } else {
            p.ink
        };

        let mut text_col = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .gap(px(1.0))
            .child(
                div()
                    .truncate()
                    .text_style(&TEXT_BODY_MEDIUM, cx)
                    .text_color(hsla(title_color))
                    .child(self.label.clone()),
            );
        if let Some(desc) = self.description.clone() {
            text_col = text_col.child(
                div()
                    .truncate()
                    .text_style(&TEXT_SMALL, cx)
                    .text_color(hsla(p.ink_faint))
                    .child(desc),
            );
        }

        let mut row = div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.label)
            .track_focus(&handle)
            .tab_stop(!self.disabled)
            .flex()
            .w_full()
            .gap(px(SPACE_2))
            .px(px(SPACE_2))
            .rounded(px(RADIUS_MD));
        row = if has_desc {
            row.items_start().py(px(SPACE_1 + 2.0))
        } else {
            row.items_center().min_h(px(ROW_LIST)).py(px(SPACE_1))
        };
        if self.active {
            row = row.bg(hsla(p.accent_soft));
        }

        row = row
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(SPACE_4))
                    .h(px(ROW_DIFF))
                    .child(Icon::new(self.icon).small().color(icon_color)),
            )
            .child(text_col)
            .children(self.shortcut.map(|hint| {
                div()
                    .flex_none()
                    .pl(px(SPACE_2))
                    .text_style(&TEXT_SMALL, cx)
                    .text_color(hsla(p.ink_faint))
                    .child(hint)
            }))
            .children(self.active.then(|| {
                div()
                    .flex_none()
                    .pl(px(SPACE_1))
                    .text_style(&TEXT_SMALL, cx)
                    .font_weight(FontWeight(600.0))
                    .text_color(hsla(p.accent))
                    .child("✓")
            }));

        if self.disabled {
            return row.opacity(0.42).cursor(CursorStyle::OperationNotAllowed);
        }

        let hover_bg = hsla(if self.danger {
            p.remove_bg
        } else if self.active {
            p.accent_soft
        } else {
            p.bg_hover
        });
        row = row
            .cursor_pointer()
            .focus_visible(move |style| focus::inset_ring(style, ring))
            .hover(move |style| style.bg(hover_bg))
            .active(|style| style.opacity(0.85));

        match self.on_click {
            Some(handler) => row.on_click(move |event, window, cx| handler(event, window, cx)),
            None => row,
        }
    }
}
