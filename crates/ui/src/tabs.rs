//! The repo tab bar: a scrollable tab strip with edge fades, stepper buttons,
//! a searchable open-repository picker, and compact icon-only utility controls.

use std::rc::Rc;

use gpui::{
    Anchor, App, ElementId, Focusable, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    ParentElement, Pixels, Point, RenderOnce, Role, ScrollEvent, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Window, anchored, deferred, div, linear_color_stop,
    linear_gradient, point, px,
};
use tokens::{
    RADIUS_MD, RADIUS_SM, ROW_DIFF, ROW_LIST, SIDEBAR, SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_6,
    TEXT_BODY_MEDIUM, TEXT_SMALL, TOOLBAR, Theme,
};

use crate::components::{
    Button, Divider, Icon, IconName, menu_surface, menu_window_margin, text_tooltip,
};
use crate::convert::hsla;
use crate::focus;
use crate::text::TextStyleExt;
use crate::text_editor::TextEditor;
use crate::theme::{ThemeExt, set_theme};

/// Sub-pixel tolerance used to decide whether the strip overflows or can scroll.
const SCROLL_EPSILON: f32 = 1.0;
const MIN_STEP_PX: f32 = 140.0;
const MAX_STEP_PX: f32 = 280.0;
const DEFAULT_STEP_PX: f32 = 180.0;
const PICKER_MAX_VISIBLE_ROWS: f32 = 10.0;

/// What one tab shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabItem {
    /// The repo's folder name.
    pub title: SharedString,
    pub path: SharedString,
    /// Current branch or detached-HEAD summary shown in the tab picker.
    pub branch: SharedString,
    /// A short state hint after the title, such as the number of changed
    /// files. Empty for none.
    pub badge: SharedString,
}

/// Pure scroll-affordance state derived from a horizontal scroll handle's
/// current `offset.x` (`<= 0`) and `max_offset.x` (`>= 0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScrollAffordance {
    pub overflowing: bool,
    pub can_left: bool,
    pub can_right: bool,
}

/// Computes whether the tab strip overflows and which directions can scroll.
pub fn scroll_affordance(offset_x: f32, max_offset_x: f32) -> ScrollAffordance {
    let max_x = max_offset_x.max(0.0);
    if max_x <= SCROLL_EPSILON {
        return ScrollAffordance {
            overflowing: false,
            can_left: false,
            can_right: false,
        };
    }
    let scrolled_left = (-offset_x).clamp(0.0, max_x);
    ScrollAffordance {
        overflowing: true,
        can_left: scrolled_left > SCROLL_EPSILON,
        can_right: (max_x - scrolled_left) > SCROLL_EPSILON,
    }
}

/// Horizontal scroll step in logical pixels for a single stepper click.
pub fn tab_scroll_step(viewport_width: f32) -> f32 {
    if viewport_width <= 0.0 {
        DEFAULT_STEP_PX
    } else {
        (viewport_width * 0.6).clamp(MIN_STEP_PX, MAX_STEP_PX)
    }
}

/// Clamps `current_x + delta_x` into the GPUI horizontal scroll range `[-max_x, 0]`.
pub fn clamped_scroll_x(current_x: f32, delta_x: f32, max_offset_x: f32) -> f32 {
    let max_x = max_offset_x.max(0.0);
    (current_x + delta_x).clamp(-max_x, 0.0)
}

/// Case-insensitive multi-term filter over open tabs (`title`, `branch`, `path`).
pub fn filter_tab_indices(items: &[TabItem], query: &str) -> Vec<usize> {
    let terms: Vec<String> = query
        .split_whitespace()
        .filter(|tok| !tok.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    if terms.is_empty() {
        return (0..items.len()).collect();
    }
    items
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            let title = item.title.to_ascii_lowercase();
            let branch = item.branch.to_ascii_lowercase();
            let path = item.path.to_ascii_lowercase();
            terms
                .iter()
                .all(|term| title.contains(term) || branch.contains(term) || path.contains(term))
        })
        .map(|(idx, _)| idx)
        .collect()
}

type OnIndex = Rc<dyn Fn(usize, &mut Window, &mut App)>;
type OnNew = Rc<dyn Fn(&mut Window, &mut App)>;
type OnContext = Rc<dyn Fn(usize, Point<Pixels>, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct TabBar {
    items: Vec<TabItem>,
    active: Option<usize>,
    on_select: OnIndex,
    on_close: OnIndex,
    on_new: OnNew,
    on_palette: Option<OnNew>,
    on_settings: Option<OnNew>,
    on_context: Option<OnContext>,
}

impl TabBar {
    /// `active` is `None` while the welcome screen is shown.
    pub fn new(
        items: Vec<TabItem>,
        active: Option<usize>,
        on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
        on_close: impl Fn(usize, &mut Window, &mut App) + 'static,
        on_new: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            items,
            active,
            on_select: Rc::new(on_select),
            on_close: Rc::new(on_close),
            on_new: Rc::new(on_new),
            on_palette: None,
            on_settings: None,
            on_context: None,
        }
    }

    /// Adds a compact Command Palette trigger (`Ctrl+K`) on the right of the tab bar.
    pub fn on_palette(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_palette = Some(Rc::new(handler));
        self
    }

    /// Right-click on a tab: the handler gets the tab index and the pointer
    /// position so the owner can anchor a menu there.
    pub fn on_context(
        mut self,
        handler: impl Fn(usize, Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_context = Some(Rc::new(handler));
        self
    }

    /// Adds a gear button (`Ctrl+P`) that opens Settings.
    pub fn on_settings(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_settings = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for TabBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette();
        let ring = focus::ring_color(cx);
        let current_theme = cx.ui_theme().theme();
        let (next_theme, theme_tooltip, theme_icon) = match current_theme {
            Theme::Dark => (Theme::Light, "Switch to Light theme", IconName::Sun),
            Theme::Light => (Theme::Dark, "Switch to Dark theme", IconName::Moon),
        };

        let scroll = window
            .use_keyed_state("tab-bar-scroll", cx, |_, _| ScrollHandle::new())
            .read(cx)
            .clone();
        let last_active = window.use_keyed_state("tab-bar-last-active", cx, |_, _| None::<usize>);
        if *last_active.read(cx) != self.active {
            last_active.update(cx, |slot, _| *slot = self.active);
            if let Some(index) = self.active {
                scroll.scroll_to_item(index);
            }
        }
        let last_focused = window.use_keyed_state("tab-bar-last-focused", cx, |_, _| None::<usize>);
        let mut focused_tab = None;

        let picker_open_state = window.use_keyed_state("tab-bar-picker-open", cx, |_, _| false);
        let picker_filter = window.use_keyed_state("tab-bar-picker-filter", cx, |_, cx| {
            TextEditor::new("Filter open repositories…", 1, cx)
                .single_line()
                .leading_icon(IconName::Search)
                .subtle()
        });
        let picker_should_focus = window.use_keyed_state("tab-bar-picker-focus", cx, |_, _| false);

        let tab_count = self.items.len();
        if tab_count <= 1 && *picker_open_state.read(cx) {
            picker_open_state.update(cx, |open, _| *open = false);
        }
        let picker_open = *picker_open_state.read(cx);
        if picker_open && *picker_should_focus.read(cx) {
            picker_should_focus.update(cx, |flag, _| *flag = false);
            let focus_handle = picker_filter.read(cx).focus_handle(cx);
            window.focus(&focus_handle, cx);
        }

        let offset_x = f32::from(scroll.offset().x);
        let max_offset_x = f32::from(scroll.max_offset().x);
        let viewport_w = f32::from(scroll.bounds().size.width);
        let affordance = scroll_affordance(offset_x, max_offset_x);
        let step_px = tab_scroll_step(viewport_w);

        let wheel_scroll = scroll.clone();
        let mut strip = div()
            .id("tab-strip")
            .flex()
            .flex_1()
            .min_w(px(0.))
            .items_center()
            .gap(px(SPACE_1))
            .overflow_x_scroll()
            .track_scroll(&scroll)
            .on_scroll(move |event: &ScrollEvent, window, cx| {
                let delta = event.delta.pixel_delta(px(ROW_LIST));
                let dx = f32::from(delta.x);
                let dy = f32::from(delta.y);
                let scroll_delta = if dy.abs() > dx.abs() { dy } else { dx };
                if scroll_delta.abs() <= f32::EPSILON {
                    return;
                }
                let max_x = f32::from(wheel_scroll.max_offset().x);
                if max_x <= SCROLL_EPSILON {
                    return;
                }
                let current_x = f32::from(wheel_scroll.offset().x);
                let next_x = clamped_scroll_x(current_x, scroll_delta, max_x);
                wheel_scroll.set_offset(point(px(next_x), px(0.)));
                cx.stop_propagation();
                window.refresh();
            });

        for (index, item) in self.items.iter().enumerate() {
            let active = self.active == Some(index);
            let id = ElementId::from(("tab", index));
            let handle = focus::handle(&id, window, cx);
            let close_id = ElementId::from(("tab-close", index));
            let close_handle = focus::handle(&close_id, window, cx);
            if handle.is_focused(window) || close_handle.is_focused(window) {
                focused_tab = Some(index);
            }
            let on_select = self.on_select.clone();
            let on_close = self.on_close.clone();
            let hover_fill = hsla(p.bg_hover);
            let hover_ink = hsla(p.ink);
            let close_hover_bg = hsla(if active { p.bg_hover } else { p.bg_raised });

            let close_label: SharedString = format!("Close {}", item.title).into();
            let path = item.path.clone();
            let mut tab = div()
                .id(id)
                .role(Role::Tab)
                .aria_selected(active)
                .aria_label(item.title.clone())
                .tooltip(move |_, cx| text_tooltip(path.clone(), cx))
                .track_focus(&handle)
                .tab_stop(true)
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(SPACE_2))
                .h(px(ROW_LIST))
                .max_w(px(SIDEBAR))
                .pl(px(SPACE_3))
                .pr(px(SPACE_1))
                .rounded(px(RADIUS_MD))
                .text_style(&TEXT_BODY_MEDIUM, cx)
                .text_color(hsla(if active { p.ink } else { p.ink_muted }))
                .cursor_pointer()
                .focus_visible(move |style| focus::inset_ring(style, ring))
                .on_click(move |_, window, cx| on_select(index, window, cx))
                .children(active.then(|| {
                    div()
                        .flex_none()
                        .size(px(SPACE_1 + SPACE_1 / 2.0))
                        .rounded(px(RADIUS_SM))
                        .bg(hsla(p.accent))
                }))
                .child(div().min_w(px(0.)).truncate().child(item.title.clone()));

            if let Some(on_context) = self.on_context.clone() {
                tab = tab.on_mouse_down(MouseButton::Right, move |event, window, cx| {
                    cx.stop_propagation();
                    on_context(index, event.position, window, cx);
                });
            }

            tab = if active {
                tab.bg(hsla(p.bg_panel))
                    .border_1()
                    .border_color(hsla(p.line))
            } else {
                tab.hover(move |style| style.bg(hover_fill).text_color(hover_ink))
            };

            if !item.badge.is_empty() {
                tab = tab.child(
                    div()
                        .flex_none()
                        .px(px(SPACE_1))
                        .rounded(px(RADIUS_SM))
                        .bg(hsla(if active { p.accent_soft } else { p.bg_raised }))
                        .text_style(&TEXT_SMALL, cx)
                        .text_color(hsla(if active { p.accent } else { p.ink_muted }))
                        .child(item.badge.clone()),
                );
            }
            let close = div()
                .id(close_id)
                .role(Role::Button)
                .aria_label(close_label.clone())
                .tooltip(move |_, cx| text_tooltip(close_label.clone(), cx))
                .track_focus(&close_handle)
                .tab_stop(true)
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(ROW_DIFF))
                .rounded(px(RADIUS_SM))
                .text_color(hsla(p.ink_muted))
                .cursor_pointer()
                .hover(move |style| style.bg(close_hover_bg).text_color(hover_ink))
                .focus_visible(move |style| focus::inset_ring(style, ring))
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    on_close(index, window, cx);
                })
                .child("×");
            strip = strip.child(tab.child(close));
        }

        if *last_focused.read(cx) != focused_tab {
            last_focused.update(cx, |slot, _| *slot = focused_tab);
            if let Some(index) = focused_tab {
                scroll.scroll_to_item(index);
            }
        }

        let fade_opaque = hsla(p.bg_app);
        let mut fade_clear = fade_opaque;
        fade_clear.a = 0.0;

        let strip_region = div()
            .relative()
            .flex()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .items_center()
            .child(strip)
            .children(affordance.can_left.then(|| {
                div()
                    .absolute()
                    .left_0()
                    .top(px(SPACE_1))
                    .bottom(px(SPACE_1))
                    .w(px(SPACE_6))
                    .bg(linear_gradient(
                        90.0,
                        linear_color_stop(fade_opaque, 0.15),
                        linear_color_stop(fade_clear, 1.0),
                    ))
            }))
            .children(affordance.can_right.then(|| {
                div()
                    .absolute()
                    .right_0()
                    .top(px(SPACE_1))
                    .bottom(px(SPACE_1))
                    .w(px(SPACE_6))
                    .bg(linear_gradient(
                        270.0,
                        linear_color_stop(fade_opaque, 0.15),
                        linear_color_stop(fade_clear, 1.0),
                    ))
            }));

        let left_stepper = affordance.overflowing.then(|| {
            let scroll = scroll.clone();
            Button::new("tab-scroll-left", "")
                .icon(IconName::ChevronLeft)
                .tooltip("Scroll tabs left")
                .square()
                .ghost()
                .disabled(!affordance.can_left)
                .on_click(move |_, window, _| {
                    let max_x = f32::from(scroll.max_offset().x);
                    let next_x = clamped_scroll_x(f32::from(scroll.offset().x), step_px, max_x);
                    scroll.set_offset(point(px(next_x), px(0.)));
                    window.refresh();
                })
        });

        let right_stepper = affordance.overflowing.then(|| {
            let scroll = scroll.clone();
            Button::new("tab-scroll-right", "")
                .icon(IconName::ChevronRight)
                .tooltip("Scroll tabs right")
                .square()
                .ghost()
                .disabled(!affordance.can_right)
                .on_click(move |_, window, _| {
                    let max_x = f32::from(scroll.max_offset().x);
                    let next_x = clamped_scroll_x(f32::from(scroll.offset().x), -step_px, max_x);
                    scroll.set_offset(point(px(next_x), px(0.)));
                    window.refresh();
                })
        });

        let picker_control = (tab_count > 1).then(|| {
            let picker_id = ElementId::from("tab-picker-trigger");
            let picker_handle = focus::handle(&picker_id, window, cx);
            let open_toggle = picker_open_state.clone();
            let filter_reset = picker_filter.clone();
            let focus_flag = picker_should_focus.clone();
            let hover_bg = hsla(p.bg_hover);
            let pill_bg = hsla(if picker_open { p.bg_hover } else { p.bg_raised });

            let trigger = div()
                .id(picker_id)
                .role(Role::Button)
                .aria_label(format!("All open repositories ({tab_count})"))
                .tooltip(|_, cx| text_tooltip("All open repositories".into(), cx))
                .track_focus(&picker_handle)
                .tab_stop(true)
                .flex()
                .flex_none()
                .items_center()
                .gap(px(SPACE_1))
                .h(px(ROW_LIST))
                .px(px(SPACE_2))
                .rounded(px(RADIUS_MD))
                .border_1()
                .border_color(hsla(p.line))
                .bg(pill_bg)
                .text_style(&TEXT_SMALL, cx)
                .text_color(hsla(p.ink))
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg))
                .focus_visible(move |style| focus::inset_ring(style, ring))
                .on_click(move |_, window, cx| {
                    let next_open = !*open_toggle.read(cx);
                    open_toggle.update(cx, |open, _| *open = next_open);
                    if next_open {
                        filter_reset.update(cx, |editor, cx| editor.set_text("", cx));
                        focus_flag.update(cx, |flag, _| *flag = true);
                    }
                    window.refresh();
                })
                .child(format!("{tab_count} repos"))
                .child(
                    Icon::new(if picker_open {
                        IconName::ChevronUp
                    } else {
                        IconName::ChevronDown
                    })
                    .small()
                    .color(p.ink_muted),
                );

            let popover = picker_open.then(|| {
                let query = picker_filter.read(cx).text().to_owned();
                let filtered = filter_tab_indices(&self.items, &query);
                let first_match = filtered.first().copied();

                let close_on_out = picker_open_state.clone();
                let close_on_key = picker_open_state.clone();
                let select_on_enter = self.on_select.clone();
                let scroll_on_enter = scroll.clone();

                let mut list = div()
                    .id("tab-picker-list")
                    .flex()
                    .flex_col()
                    .gap(px(SPACE_1 / 2.0))
                    .max_h(px(ROW_LIST * PICKER_MAX_VISIBLE_ROWS))
                    .overflow_y_scroll();

                if filtered.is_empty() {
                    list = list.child(
                        div()
                            .px(px(SPACE_2))
                            .py(px(SPACE_3))
                            .text_style(&TEXT_SMALL, cx)
                            .text_color(hsla(p.ink_faint))
                            .child("No matching repositories"),
                    );
                } else {
                    for index in filtered {
                        let item = &self.items[index];
                        let is_active = self.active == Some(index);
                        let on_select = self.on_select.clone();
                        let on_close = self.on_close.clone();
                        let close_picker = picker_open_state.clone();
                        let scroll_target = scroll.clone();
                        let hover_bg = hsla(if is_active { p.accent_soft } else { p.bg_hover });
                        let close_hover_bg = hsla(p.bg_hover);
                        let hover_ink = hsla(p.ink);
                        let row_id = ElementId::from(("tab-picker-row", index));
                        let row_close_id = ElementId::from(("tab-picker-close", index));
                        let close_label: SharedString = format!("Close {}", item.title).into();

                        let mut row = div()
                            .id(row_id)
                            .role(Role::Button)
                            .aria_label(item.title.clone())
                            .flex()
                            .items_center()
                            .gap(px(SPACE_2))
                            .h(px(ROW_LIST))
                            .w_full()
                            .px(px(SPACE_2))
                            .rounded(px(RADIUS_MD))
                            .cursor_pointer()
                            .hover(move |style| style.bg(hover_bg))
                            .on_click(move |_, window, cx| {
                                close_picker.update(cx, |open, _| *open = false);
                                on_select(index, window, cx);
                                scroll_target.scroll_to_item(index);
                                window.refresh();
                            });

                        if is_active {
                            row = row.bg(hsla(p.accent_soft));
                        }

                        row = row
                            .child(
                                div()
                                    .flex_none()
                                    .size(px(SPACE_1 + SPACE_1 / 2.0))
                                    .rounded(px(RADIUS_SM))
                                    .bg(hsla(p.accent))
                                    .opacity(if is_active { 1.0 } else { 0.0 }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .truncate()
                                    .text_style(&TEXT_BODY_MEDIUM, cx)
                                    .text_color(hsla(if is_active { p.ink } else { p.ink_muted }))
                                    .child(item.title.clone()),
                            );

                        if !item.branch.is_empty() {
                            row = row.child(
                                div()
                                    .flex_none()
                                    .max_w(px(110.0))
                                    .truncate()
                                    .text_style(&TEXT_SMALL, cx)
                                    .text_color(hsla(p.ink_faint))
                                    .child(item.branch.clone()),
                            );
                        }

                        if !item.badge.is_empty() {
                            row = row.child(
                                div()
                                    .flex_none()
                                    .px(px(SPACE_1))
                                    .rounded(px(RADIUS_SM))
                                    .bg(hsla(if is_active { p.bg_panel } else { p.bg_app }))
                                    .text_style(&TEXT_SMALL, cx)
                                    .text_color(hsla(if is_active {
                                        p.accent
                                    } else {
                                        p.ink_muted
                                    }))
                                    .child(item.badge.clone()),
                            );
                        }

                        let row_close = div()
                            .id(row_close_id)
                            .role(Role::Button)
                            .aria_label(close_label.clone())
                            .tooltip(move |_, cx| text_tooltip(close_label.clone(), cx))
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(ROW_DIFF))
                            .rounded(px(RADIUS_SM))
                            .text_color(hsla(p.ink_muted))
                            .cursor_pointer()
                            .hover(move |style| style.bg(close_hover_bg).text_color(hover_ink))
                            .on_click(move |_, window, cx| {
                                cx.stop_propagation();
                                on_close(index, window, cx);
                            })
                            .child("×");

                        list = list.child(row.child(row_close));
                    }
                }

                let surface = menu_surface("tab-picker-surface", SIDEBAR + SPACE_4 * 4.0, cx)
                    .w(px(SIDEBAR + SPACE_4 * 4.0))
                    .gap(px(SPACE_1))
                    .on_mouse_down_out(move |_, window, cx| {
                        close_on_out.update(cx, |open, _| *open = false);
                        window.refresh();
                    })
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape" {
                            close_on_key.update(cx, |open, _| *open = false);
                            cx.stop_propagation();
                            window.refresh();
                        } else if event.keystroke.key == "enter"
                            && let Some(index) = first_match
                        {
                            close_on_key.update(cx, |open, _| *open = false);
                            select_on_enter(index, window, cx);
                            scroll_on_enter.scroll_to_item(index);
                            cx.stop_propagation();
                            window.refresh();
                        }
                    })
                    .child(picker_filter.clone())
                    .child(list);

                div()
                    .absolute()
                    .right_0()
                    .top(px(ROW_LIST + SPACE_1))
                    .child(
                        deferred(
                            anchored()
                                .anchor(Anchor::TopRight)
                                .snap_to_window_with_margin(menu_window_margin())
                                .child(surface),
                        )
                        .with_priority(2),
                    )
            });

            div()
                .relative()
                .flex_none()
                .child(trigger)
                .children(popover)
        });

        let on_new = self.on_new;
        let show_new = self.active.is_some();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(SPACE_1))
            .h(px(TOOLBAR))
            .w_full()
            .px(px(SPACE_3))
            .bg(hsla(p.bg_app))
            .children(left_stepper)
            .child(strip_region)
            .children(right_stepper)
            .children(picker_control)
            .children(show_new.then(|| {
                Button::new("tab-new", "")
                    .icon(IconName::Plus)
                    .tooltip("New tab (Ctrl+T)")
                    .square()
                    .ghost()
                    .on_click(move |_, window, cx| on_new(window, cx))
            }))
            .child(
                div()
                    .h(px(SPACE_4 + SPACE_1 / 2.0))
                    .px(px(SPACE_1))
                    .child(Divider::vertical()),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(SPACE_1 / 2.0))
                    .children(self.on_palette.map(|open_palette| {
                        Button::new("tab-palette", "")
                            .icon(IconName::Command)
                            .tooltip("Commands (Ctrl+K)")
                            .square()
                            .ghost()
                            .on_click(move |_, window, cx| open_palette(window, cx))
                    }))
                    .children(self.on_settings.map(|open_settings| {
                        Button::new("tab-settings", "")
                            .icon(IconName::Gear)
                            .tooltip("Settings (Ctrl+P)")
                            .square()
                            .ghost()
                            .on_click(move |_, window, cx| open_settings(window, cx))
                    }))
                    .child(
                        Button::new("theme-toggle", "")
                            .icon(theme_icon)
                            .tooltip(theme_tooltip)
                            .square()
                            .ghost()
                            .on_click(move |_, _, cx| set_theme(next_theme, cx)),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn tab(title: &str, branch: &str, path: &str) -> TabItem {
        TabItem {
            title: title.to_owned().into(),
            path: path.to_owned().into(),
            branch: branch.to_owned().into(),
            badge: SharedString::default(),
        }
    }

    #[test]
    fn scroll_affordance_handles_fit_edges_and_middle() {
        assert_eq!(
            scroll_affordance(0.0, 0.0),
            ScrollAffordance {
                overflowing: false,
                can_left: false,
                can_right: false,
            }
        );
        assert_eq!(
            scroll_affordance(0.0, 200.0),
            ScrollAffordance {
                overflowing: true,
                can_left: false,
                can_right: true,
            }
        );
        assert_eq!(
            scroll_affordance(-100.0, 200.0),
            ScrollAffordance {
                overflowing: true,
                can_left: true,
                can_right: true,
            }
        );
        assert_eq!(
            scroll_affordance(-200.0, 200.0),
            ScrollAffordance {
                overflowing: true,
                can_left: true,
                can_right: false,
            }
        );
    }

    #[test]
    fn filter_tab_indices_matches_title_branch_and_path() {
        let items = vec![
            tab("invoke-git", "main", "C:/dev/invoke-git"),
            tab("etaxi-fe", "dev", "C:/work/etaxi-fe"),
            tab("etaxi-be", "feat/sync", "C:/work/etaxi-be"),
            tab("kswp-fe", "fix/auth", "C:/work/kswp-fe"),
        ];
        assert_eq!(filter_tab_indices(&items, ""), vec![0, 1, 2, 3]);
        assert_eq!(filter_tab_indices(&items, "etaxi"), vec![1, 2]);
        assert_eq!(filter_tab_indices(&items, "sync"), vec![2]);
        assert_eq!(filter_tab_indices(&items, "etaxi be"), vec![2]);
        assert_eq!(filter_tab_indices(&items, "work auth"), vec![3]);
        assert!(filter_tab_indices(&items, "nonexistent").is_empty());
    }

    #[test]
    fn tab_scroll_step_clamps_to_sane_bounds() {
        assert_eq!(tab_scroll_step(0.0), DEFAULT_STEP_PX);
        assert_eq!(tab_scroll_step(100.0), MIN_STEP_PX);
        assert_eq!(tab_scroll_step(300.0), 180.0);
        assert_eq!(tab_scroll_step(1000.0), MAX_STEP_PX);
    }

    proptest! {
        #[test]
        fn clamped_scroll_x_always_stays_within_bounds(
            current in -5000.0f32..5000.0,
            delta in -2000.0f32..2000.0,
            max_x in -100.0f32..5000.0,
        ) {
            let clamped = clamped_scroll_x(current, delta, max_x);
            let upper = 0.0f32;
            let lower = -max_x.max(0.0);
            prop_assert!(clamped >= lower && clamped <= upper);
        }

        #[test]
        fn scroll_affordance_never_enables_directions_when_not_overflowing(
            offset in -1000.0f32..1000.0,
            max_x in -50.0f32..1.0,
        ) {
            let state = scroll_affordance(offset, max_x);
            prop_assert!(!state.overflowing);
            prop_assert!(!state.can_left);
            prop_assert!(!state.can_right);
        }
    }
}
