//! Token text styles applied to GPUI elements.

use gpui::{App, FontFeatures, FontWeight, Global, Styled, px};
use tokens::{FontFamily, TextStyle};

use crate::theme::ThemeExt;

pub trait TextStyleExt: Styled + Sized {
    /// Family, size, line height and weight of a token text style. Letter
    /// spacing is not applied: GPUI's text style has no tracking. Code
    /// styles turn font ligatures off: a diff must show `->` and `!=` as
    /// typed, not as one joined glyph.
    fn text_style(self, style: &TextStyle, cx: &App) -> Self {
        let family = cx.ui_theme().family(style.family);
        let zoom = zoom(cx);
        let styled = self
            .font_family(family)
            .text_size(px(style.font_size * zoom))
            .line_height(px(style.line_height * zoom))
            .font_weight(FontWeight(f32::from(style.font_weight)));
        match style.family {
            FontFamily::Mono => styled.font_features(FontFeatures::disable_ligatures()),
            FontFamily::Sans => styled,
        }
    }
}

impl<T: Styled + Sized> TextStyleExt for T {}

/// The UI zoom factor (`Ctrl+=` / `Ctrl+-`): scales every token text style.
struct UiZoom(f32);

impl Global for UiZoom {}

/// The current zoom factor, 1.0 until [`set_zoom`] is called.
pub fn zoom(cx: &App) -> f32 {
    cx.try_global::<UiZoom>().map_or(1.0, |zoom| zoom.0)
}

/// Sets the zoom factor and repaints every window.
pub fn set_zoom(zoom: f32, cx: &mut App) {
    cx.set_global(UiZoom(zoom));
    cx.refresh_windows();
}
