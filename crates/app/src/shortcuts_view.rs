//! Keyboard shortcuts cheat sheet (`Ctrl+/`): one structured list, shown in a
//! modal. Keep it in step with the bindings in `main.rs` and the editors.

use gpui::{
    Context, EventEmitter, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    ParentElement, Render, StatefulInteractiveElement, Styled, Window, deferred, div, px,
};
use tokens::{
    DIALOG, RADIUS_LG, RADIUS_SM, Rgba, SPACE_1, SPACE_2, SPACE_3, SPACE_4, SPACE_6, SPACE_8,
    TEXT_BODY_MEDIUM, TEXT_SMALL, TEXT_TITLE,
};
use ui::convert::{hsla, shadows};
use ui::{Icon, IconName, TextStyleExt, ThemeExt};

/// One shortcut: the keys and what they do.
pub struct Shortcut {
    pub keys: &'static str,
    pub action: &'static str,
}

pub struct ShortcutGroup {
    pub title: &'static str,
    pub items: &'static [Shortcut],
}

const fn s(keys: &'static str, action: &'static str) -> Shortcut {
    Shortcut { keys, action }
}

pub const GROUPS: &[ShortcutGroup] = &[
    ShortcutGroup {
        title: "Workspace & Tabs",
        items: &[
            s("Ctrl+O", "Open repository"),
            s("Ctrl+Shift+O", "Initialize repository"),
            s("Ctrl+T", "New tab"),
            s("Ctrl+W", "Close tab"),
            s("Ctrl+Tab", "Next tab"),
            s("Ctrl+Shift+Tab", "Previous tab"),
            s("Ctrl+K", "Command palette"),
            s("Ctrl+P", "Open settings"),
            s("Ctrl+/", "Keyboard shortcuts"),
            s("Esc", "Close active menu or dialog"),
        ],
    },
    ShortcutGroup {
        title: "Navigation",
        items: &[
            s("Alt+Left", "Back"),
            s("Alt+Right", "Forward"),
            s("Ctrl+B", "Toggle sidebar"),
            s("Tab / Shift+Tab", "Move focus"),
            s("F5", "Refresh repository"),
        ],
    },
    ShortcutGroup {
        title: "Changes & Staging",
        items: &[
            s("Ctrl+F", "Filter changed files"),
            s("Ctrl+Enter", "Commit"),
            s("Ctrl+Shift+P", "Push now (with safety checks)"),
            s("Ctrl+Z", "Undo last Git operation"),
        ],
    },
    ShortcutGroup {
        title: "History & Graph",
        items: &[s("Ctrl+F", "Search commits"), s("Ctrl+H", "Jump to HEAD")],
    },
    ShortcutGroup {
        title: "Diff Viewer",
        items: &[s("Ctrl+C", "Copy selection"), s("Ctrl+A", "Select all")],
    },
];

pub struct ShortcutsView {
    open: bool,
    focus: FocusHandle,
}

pub struct ShortcutsClosed;

impl EventEmitter<ShortcutsClosed> for ShortcutsView {}

impl ShortcutsView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            open: false,
            focus: cx.focus_handle(),
        }
    }

    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            self.close(cx);
        } else {
            self.open = true;
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            cx.emit(ShortcutsClosed);
            cx.notify();
        }
    }
}

impl Render for ShortcutsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div().into_any_element();
        }
        let p = cx.palette();
        let backdrop_close = cx.entity();
        let key_close = cx.entity();
        let button_close = cx.entity();

        let mut body = div()
            .id("shortcuts-body")
            .flex()
            .flex_col()
            .gap(px(SPACE_4))
            .max_h(px(DIALOG))
            .overflow_y_scroll()
            .p(px(SPACE_4));
        for group in GROUPS {
            let mut section = div().flex().flex_col().gap(px(SPACE_1)).child(
                div()
                    .text_style(&TEXT_BODY_MEDIUM, cx)
                    .text_color(hsla(p.ink))
                    .pb(px(SPACE_1))
                    .child(group.title),
            );
            for item in group.items {
                section = section.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(SPACE_3))
                        .child(
                            div()
                                .text_style(&TEXT_SMALL, cx)
                                .text_color(hsla(p.ink_muted))
                                .child(item.action),
                        )
                        .child(
                            div()
                                .flex_none()
                                .px(px(SPACE_2))
                                .py(px(SPACE_1 / 2.0))
                                .rounded(px(RADIUS_SM))
                                .bg(hsla(p.bg_app))
                                .border_1()
                                .border_color(hsla(p.line))
                                .text_style(&TEXT_SMALL, cx)
                                .text_color(hsla(p.ink_muted))
                                .child(item.keys),
                        ),
                );
            }
            body = body.child(section);
        }

        let card = div()
            .id("shortcuts-card")
            .occlude()
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .w(px(DIALOG))
            .bg(hsla(p.bg_panel))
            .border_1()
            .border_color(hsla(p.line))
            .rounded(px(RADIUS_LG))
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
                    .gap(px(SPACE_2))
                    .px(px(SPACE_6))
                    .py(px(SPACE_3))
                    .border_b_1()
                    .border_color(hsla(p.line))
                    .child(Icon::new(IconName::Keyboard).color(p.ink_muted))
                    .child(
                        div()
                            .flex_1()
                            .text_style(&TEXT_TITLE, cx)
                            .text_color(hsla(p.ink))
                            .child("Keyboard shortcuts"),
                    )
                    .child(
                        ui::Button::new("shortcuts-close", "")
                            .icon(IconName::Close)
                            .ghost()
                            .compact()
                            .square()
                            .tooltip("Close (Esc)")
                            .on_click(move |_, _, cx| {
                                button_close.update(cx, |this, cx| this.close(cx))
                            }),
                    ),
            )
            .child(body);

        deferred(
            div()
                .id("shortcuts-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .justify_center()
                .items_start()
                .pt(px(SPACE_8 * 2.0))
                .bg(hsla(Rgba::new(0, 0, 0, 0.45)))
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    backdrop_close.update(cx, |this, cx| this.close(cx));
                })
                .child(card),
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_group_has_entries_and_no_blank_text() {
        for group in GROUPS {
            assert!(!group.items.is_empty(), "{}", group.title);
            for item in group.items {
                assert!(!item.keys.is_empty() && !item.action.is_empty());
            }
        }
    }
}
