use gpui::{
    App, AppContext, ClickEvent, Context, CursorStyle, ElementId, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, RenderOnce, Role, SharedString, StatefulInteractiveElement,
    Styled, Window, div, px, relative,
};
use tokens::{
    RADIUS_MD, RADIUS_SM, ROW_DIFF, ROW_LIST, SPACE_1, SPACE_2, SPACE_3, TEXT_BODY_MEDIUM,
    TEXT_SMALL,
};

use crate::components::{Icon, IconName, Spinner, clamp_fraction};
use crate::convert::hsla;
use crate::focus;
use crate::text::TextStyleExt;
use crate::theme::ThemeExt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    /// `accent` fill. At most one per view (Commit, Push).
    Primary,
    /// `bg-raised` fill with a hairline border, `bg-hover` on hover.
    Secondary,
    /// `danger` fill. Only after a description of what will change.
    Danger,
    /// No fill, `ink-muted` label, `bg-hover` + `ink` on hover.
    Ghost,
    /// Quiet destructive trigger: `ink-muted` at rest, `danger` text + `bg-hover` on hover.
    DangerGhost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonSize {
    /// Standard 28px (`ROW_LIST`) button.
    #[default]
    Default,
    /// Dense 20px (`ROW_DIFF`) button for inline toolbars, headers and rows.
    Compact,
}

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// The chevron end of a split button: opens the choices for the main action.
struct MenuSegment {
    id: ElementId,
    tooltip: SharedString,
    disabled: bool,
    on_click: ClickHandler,
}

/// A button with a text label (28px by default, 20px when `.compact()`).
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    icon: Option<IconName>,
    shortcut: Option<SharedString>,
    tooltip: Option<SharedString>,
    kind: ButtonKind,
    size: ButtonSize,
    full_width: bool,
    square: bool,
    disabled: bool,
    on_click: Option<ClickHandler>,
    menu: Option<MenuSegment>,
    menu_open: bool,
    loading: bool,
    progress: Option<f32>,
    on_cancel: Option<ClickHandler>,
}

/// Hover group of a loading button that can be cancelled.
const BUSY_GROUP: &str = "button-busy";

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            shortcut: None,
            tooltip: None,
            kind: ButtonKind::Secondary,
            size: ButtonSize::Default,
            full_width: false,
            square: false,
            disabled: false,
            on_click: None,
            menu: None,
            menu_open: false,
            loading: false,
            progress: None,
            on_cancel: None,
        }
    }

    /// The action is under way: a spinner takes the icon's place and the
    /// button stops taking clicks, without fading like a disabled one. The
    /// label should say what is happening ("Pulling…").
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// While loading, how far along it is, drawn as a hairline along the
    /// bottom edge. Only for a percentage git reported.
    pub fn progress(mut self, fraction: Option<f32>) -> Self {
        self.progress = fraction;
        self
    }

    /// While loading, hovering shows "Cancel" in the label's place and a
    /// click runs `handler`.
    pub fn on_cancel(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_cancel = Some(Box::new(handler));
        self
    }

    /// Makes this a split button: a chevron joined to its right end opens
    /// the choices, while the rest of the button runs the main action. The
    /// chevron has its own `disabled`, so the choices stay reachable when
    /// the action itself is not.
    pub fn menu(
        mut self,
        id: impl Into<ElementId>,
        tooltip: impl Into<SharedString>,
        disabled: bool,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.menu = Some(MenuSegment {
            id: id.into(),
            tooltip: tooltip.into(),
            disabled,
            on_click: Box::new(handler),
        });
        self
    }

    /// Flips the split-button chevron to point up while its dropdown is open.
    pub fn menu_open(mut self, open: bool) -> Self {
        self.menu_open = open;
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Optional keyboard shortcut hint shown quietly beside the label.
    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// Explains an icon-only action or provides detail about a visible label.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    pub fn kind(mut self, kind: ButtonKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn primary(self) -> Self {
        self.kind(ButtonKind::Primary)
    }

    pub fn danger(self) -> Self {
        self.kind(ButtonKind::Danger)
    }

    pub fn ghost(self) -> Self {
        self.kind(ButtonKind::Ghost)
    }

    pub fn danger_ghost(self) -> Self {
        self.kind(ButtonKind::DangerGhost)
    }

    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    /// 20px tall (`ROW_DIFF`), tighter padding, small medium label.
    pub fn compact(self) -> Self {
        self.size(ButtonSize::Compact)
    }

    /// As wide as it is tall, for an icon-only button beside a field that
    /// should not carry a text button's side padding.
    pub fn square(mut self) -> Self {
        self.square = true;
        self
    }

    /// Expands to fill the parent's width (e.g. Commit action or menu row).
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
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

/// A plain text tooltip, for any element with an id.
pub fn text_tooltip(text: SharedString, cx: &mut App) -> gpui::AnyView {
    cx.new(|_| ButtonTooltip(text)).into()
}

struct ButtonTooltip(SharedString);

impl Render for ButtonTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        div()
            .px(px(SPACE_2))
            .py(px(SPACE_1))
            .rounded(px(RADIUS_SM))
            .border_1()
            .border_color(hsla(p.line))
            .bg(hsla(p.bg_raised))
            .text_style(&TEXT_SMALL, cx)
            .text_color(hsla(p.ink))
            .child(self.0.clone())
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette();
        // A loading button only acts when it can be cancelled; until then it
        // neither fades nor takes clicks.
        let cancel = self.on_cancel.filter(|_| self.loading);
        let (disabled, on_click) = if self.loading {
            (cancel.is_none(), cancel)
        } else {
            (self.disabled, self.on_click)
        };
        let handle = focus::handle_with_tab_stop(&self.id, !disabled, window, cx);
        let (height, pad_x, radius) = match self.size {
            ButtonSize::Default => (ROW_LIST, SPACE_3, RADIUS_MD),
            ButtonSize::Compact => (ROW_DIFF + SPACE_1, SPACE_2, RADIUS_SM),
        };
        let mut button = div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(if self.label.is_empty() {
                self.tooltip.clone().unwrap_or_default()
            } else {
                self.label.clone()
            })
            .track_focus(&handle)
            .tab_stop(!disabled)
            .flex()
            .items_center()
            .justify_center()
            .gap(px(SPACE_1))
            .whitespace_nowrap()
            .h(px(height))
            .px(px(pad_x))
            .rounded(px(radius));
        button = if self.full_width {
            button.w_full()
        } else if self.square {
            button.flex_none().w(px(height)).px(px(0.))
        } else {
            button.flex_none()
        };
        button = match self.size {
            ButtonSize::Default => button.text_style(&TEXT_BODY_MEDIUM, cx),
            ButtonSize::Compact => button
                .text_style(&TEXT_SMALL, cx)
                .font_weight(FontWeight(500.0)),
        };
        let icon_color = match self.kind {
            ButtonKind::Primary => p.on_accent,
            ButtonKind::Secondary => p.ink_muted,
            ButtonKind::Danger => p.on_danger,
            ButtonKind::Ghost => p.ink_muted,
            ButtonKind::DangerGhost => p.danger,
        };
        button = match self.kind {
            ButtonKind::Primary => button.bg(hsla(p.accent)).text_color(hsla(p.on_accent)),
            ButtonKind::Secondary => button
                .bg(hsla(p.bg_raised))
                .border_1()
                .border_color(hsla(p.line))
                .text_color(hsla(p.ink)),
            ButtonKind::Danger => button.bg(hsla(p.danger)).text_color(hsla(p.on_danger)),
            ButtonKind::Ghost => button.text_color(hsla(p.ink_muted)),
            ButtonKind::DangerGhost => button.text_color(hsla(p.danger)),
        };
        let mut content: Vec<gpui::AnyElement> = Vec::new();
        if self.loading {
            let spinner = Spinner::new("button-spinner").color(icon_color);
            content.push(if self.size == ButtonSize::Compact {
                spinner.small().into_any_element()
            } else {
                spinner.into_any_element()
            });
        } else if let Some(icon) = self.icon {
            let icon_el = if self.size == ButtonSize::Compact {
                Icon::new(icon).small().color(icon_color)
            } else {
                Icon::new(icon).color(icon_color)
            };
            content.push(icon_el.into_any_element());
        }
        if !self.label.is_empty() {
            if let Some(description) = self.tooltip.as_ref().filter(|text| **text != self.label) {
                button = button.aria_description(description.clone());
            }
            content.push(self.label.into_any_element());
        }
        button = if self.loading && !disabled {
            // "Cancel" fades in over the label on hover; the label keeps the
            // width, so the button does not jump.
            button
                .group(BUSY_GROUP)
                .relative()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(SPACE_1))
                        .group_hover(BUSY_GROUP, |style| style.opacity(0.))
                        .children(content),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .opacity(0.)
                        .group_hover(BUSY_GROUP, |style| style.opacity(1.))
                        .child("Cancel"),
                )
        } else {
            button.children(content)
        };
        if let Some(fraction) = self.progress.filter(|_| self.loading) {
            let fill = match self.kind {
                ButtonKind::Primary => p.on_accent,
                ButtonKind::Danger => p.on_danger,
                _ => p.accent,
            };
            // Inset by the corner radius so the square ends stay inside the
            // rounded outline.
            button = button.relative().child(
                div()
                    .absolute()
                    .left(px(radius))
                    .right(px(radius))
                    .bottom(px(1.))
                    .h(px(SPACE_1 / 2.0))
                    .child(
                        div()
                            .h_full()
                            .w(relative(clamp_fraction(fraction)))
                            .rounded(px(RADIUS_SM))
                            .bg(hsla(fill)),
                    ),
            );
        }
        if let Some(shortcut) = self.shortcut.filter(|_| !self.loading) {
            button = button.child(
                div()
                    .flex_none()
                    .pl(px(SPACE_1))
                    .text_style(&TEXT_SMALL, cx)
                    .text_color(hsla(match self.kind {
                        ButtonKind::Primary => p.on_accent,
                        ButtonKind::Danger => p.on_danger,
                        _ => p.ink_faint,
                    }))
                    .child(shortcut),
            );
        }
        if let Some(text) = self.tooltip {
            button = button.tooltip(move |_, cx| text_tooltip(text.clone(), cx));
        }
        let compact = self.size == ButtonSize::Compact;
        let kind = self.kind;
        let loading = self.loading;
        let main_part = move |button, cx: &App| {
            if loading && disabled {
                // Busy and not cancellable: no hover, no click, no fade.
                gpui::IntoElement::into_any_element(button)
            } else {
                interactive(button, kind, compact, disabled, on_click, cx)
            }
        };
        let Some(menu) = self.menu else {
            return main_part(button, cx);
        };

        // Split: a shared outer wrapper carries the unified border/outline so
        // hovering either half lights up the full button outline cleanly.
        let is_secondary = kind == ButtonKind::Secondary;
        if is_secondary {
            button = button.border_0().h_full().rounded_none();
        } else {
            button = button.rounded_tr(px(0.)).rounded_br(px(0.));
        }
        let main = main_part(button, cx);
        let menu_focus = focus::handle_with_tab_stop(&menu.id, !menu.disabled, window, cx);
        let tooltip = menu.tooltip.clone();
        let mut chevron = div()
            .id(menu.id)
            .role(Role::Button)
            .aria_label(menu.tooltip)
            .track_focus(&menu_focus)
            .tab_stop(!menu.disabled)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .px(px(SPACE_1))
            .child(
                Icon::new(if self.menu_open {
                    IconName::ChevronUp
                } else {
                    IconName::ChevronDown
                })
                .small()
                .color(icon_color),
            )
            .tooltip(move |_, cx| text_tooltip(tooltip.clone(), cx));
        chevron = if is_secondary {
            chevron.h_full().bg(hsla(p.bg_raised))
        } else {
            let chevron = chevron
                .h(px(height))
                .rounded_tr(px(radius))
                .rounded_br(px(radius));
            match kind {
                ButtonKind::Primary => chevron
                    .bg(hsla(p.accent))
                    .border_l_1()
                    .border_color(hsla(seam(p.on_accent))),
                ButtonKind::Danger => chevron
                    .bg(hsla(p.danger))
                    .border_l_1()
                    .border_color(hsla(seam(p.on_danger))),
                ButtonKind::Secondary | ButtonKind::Ghost | ButtonKind::DangerGhost => chevron,
            }
        };
        let chevron_disabled = menu.disabled;
        let chevron = interactive(
            chevron,
            kind,
            compact,
            chevron_disabled,
            Some(menu.on_click),
            cx,
        );
        if is_secondary {
            let hover_border = hsla(p.line_control);
            let mut wrapper = div()
                .flex()
                .flex_none()
                .items_center()
                .h(px(height))
                .rounded(px(radius))
                .border_1()
                .border_color(hsla(p.line))
                .bg(hsla(p.bg_raised))
                .overflow_hidden()
                .child(main)
                .child(div().flex_none().w(px(1.)).h_full().bg(hsla(p.line)))
                .child(chevron);
            if !(disabled && chevron_disabled) {
                wrapper = wrapper.hover(move |style| style.border_color(hover_border));
            }
            return wrapper.into_any_element();
        }
        div()
            .flex()
            .flex_none()
            .items_center()
            .child(main)
            .child(chevron)
            .into_any_element()
    }
}

/// The on-accent ink, faint enough to separate two parts of one button.
fn seam(ink: tokens::Rgba) -> tokens::Rgba {
    tokens::Rgba { a: 0.35, ..ink }
}

/// Hover, press, focus and click for one clickable part of a button.
fn interactive(
    part: gpui::Stateful<gpui::Div>,
    kind: ButtonKind,
    compact: bool,
    disabled: bool,
    on_click: Option<ClickHandler>,
    cx: &App,
) -> gpui::AnyElement {
    if disabled {
        return part
            .opacity(0.4)
            .cursor(CursorStyle::OperationNotAllowed)
            .into_any_element();
    }
    let p = cx.palette();
    let ring = focus::ring_color(cx);
    let hover_bg = hsla(p.bg_hover);
    let hover_border = hsla(p.line_control);
    let hover_ink = hsla(p.ink);
    let hover_danger = hsla(p.danger);
    let mut part = part.cursor_pointer().focus_visible(move |style| {
        if compact {
            focus::inset_ring(style, ring)
        } else {
            focus::ring(style, ring)
        }
    });
    part = match kind {
        ButtonKind::Primary | ButtonKind::Danger => part
            .hover(|style| style.opacity(0.9))
            .active(|style| style.opacity(0.8)),
        ButtonKind::Secondary => part
            .hover(move |style| style.bg(hover_bg).border_color(hover_border))
            .active(|style| style.opacity(0.85)),
        ButtonKind::Ghost => part
            .hover(move |style| style.bg(hover_bg).text_color(hover_ink))
            .active(|style| style.opacity(0.8)),
        ButtonKind::DangerGhost => part
            .hover(move |style| style.bg(hover_bg).text_color(hover_danger))
            .active(|style| style.opacity(0.8)),
    };
    match on_click {
        Some(handler) => part
            .on_click(move |event, window, cx| handler(event, window, cx))
            .into_any_element(),
        None => part.into_any_element(),
    }
}
