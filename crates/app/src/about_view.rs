//! The "About & Diagnostics" dialog (B1). It only renders what
//! [`DiagInfo`] holds and forwards clicks; the work happens in `Workspace`.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Styled,
    deferred, div, px,
};
use tokens::{
    DIALOG, RADIUS_LG, Rgba, SPACE_2, SPACE_3, SPACE_4, SPACE_6, TEXT_BODY, TEXT_DISPLAY,
    TEXT_SMALL,
};
use ui::convert::{hsla, shadows};
use ui::{Button, TextStyleExt, ThemeExt};

use crate::diagnostics::{DiagInfo, GitInfo};
use crate::workspace::Workspace;

fn fact(label: &str, value: String, cx: &mut Context<Workspace>) -> AnyElement {
    let p = cx.palette();
    div()
        .flex()
        .gap(px(SPACE_3))
        .child(
            div()
                .flex_none()
                .w(px(96.))
                .text_style(&TEXT_SMALL, cx)
                .text_color(hsla(p.ink_muted))
                .child(label.to_owned()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_style(&TEXT_BODY, cx)
                .text_color(hsla(p.ink))
                .child(value),
        )
        .into_any_element()
}

pub fn render(info: &DiagInfo, cx: &mut Context<Workspace>) -> AnyElement {
    let p = cx.palette();
    let git = match &info.git {
        GitInfo::Found { version, source } => format!("{version} ({source})"),
        GitInfo::Missing => "not found".to_owned(),
    };
    let dialog = div()
        .occlude()
        .flex()
        .flex_col()
        .gap(px(SPACE_4))
        .w(px(DIALOG))
        .p(px(SPACE_6))
        .rounded(px(RADIUS_LG))
        .bg(hsla(p.bg_panel))
        .border_1()
        .border_color(hsla(p.line))
        .shadow(shadows(p.shadow_overlay))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .text_style(&TEXT_DISPLAY, cx)
                .text_color(hsla(p.ink))
                .child("About & Diagnostics"),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(SPACE_2))
                .child(fact("Version", info.app_version.clone(), cx))
                .child(fact("OS", info.os.clone(), cx))
                .child(fact("Git", git, cx))
                .child(fact(
                    "Data folder",
                    info.data_dir.clone().unwrap_or_else(|| "unknown".into()),
                    cx,
                ))
                .child(fact(
                    "Logs folder",
                    info.logs_dir.clone().unwrap_or_else(|| "unknown".into()),
                    cx,
                )),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(SPACE_2))
                .child(
                    Button::new("about-copy", "Copy Diagnostics")
                        .primary()
                        .on_click(cx.listener(|this, _, _, cx| this.copy_diagnostics(cx))),
                )
                .child(
                    Button::new("about-logs", "Open Logs Folder")
                        .on_click(cx.listener(|this, _, _, cx| this.open_logs_folder(cx))),
                )
                .child(
                    Button::new("about-report", "Report Bug")
                        .on_click(cx.listener(|this, _, _, cx| this.report_bug(cx))),
                )
                .child(
                    Button::new("about-close", "Close")
                        .ghost()
                        .on_click(cx.listener(|this, _, _, cx| this.close_about(cx))),
                ),
        );
    deferred(
        div()
            .id("about-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(hsla(Rgba::new(0, 0, 0, 0.45)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.close_about(cx)),
            )
            .child(dialog),
    )
    .with_priority(2)
    .into_any_element()
}
