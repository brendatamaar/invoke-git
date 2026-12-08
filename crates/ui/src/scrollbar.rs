//! A vertical scrollbar for a `uniform_list`: a track and a thumb that can
//! be dragged. GPUI has none at the pinned revision (the Phase 0 spike drew
//! its own; this is that code made reusable).
//!
//! Dragging jumps the list straight to the pointer, with no work at all
//! per move, so a top-to-bottom drag through a huge list stays smooth: the
//! rows it lands on are built from data that is already in memory.

use std::rc::Rc;

use gpui::{
    App, Bounds, DispatchPhase, ElementId, InteractiveElement, IntoElement, ListState, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, RenderOnce, Styled,
    UniformListScrollHandle, Window, canvas, div, point, px,
};
use tokens::{RADIUS_SM, SPACE_1, SPACE_3, SPACE_6};

use crate::convert::hsla;
use crate::theme::ThemeExt;

/// Track width in logical pixels.
pub const WIDTH: f32 = SPACE_3;
/// The thumb never gets shorter than this, so it stays easy to grab.
pub const MIN_THUMB: f32 = SPACE_6;

/// Where the thumb sits for one frame. All values are in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thumb {
    pub top: f32,
    pub height: f32,
    /// The room the thumb can move in: `track - height`.
    pub room: f32,
    /// How far the content can scroll: `content - track`.
    pub max_scroll: f32,
}

/// The thumb for a track of `track` px showing content `content` px tall,
/// scrolled down by `scroll_top` px. `None` when everything fits.
pub fn thumb(track: f32, content: f32, scroll_top: f32) -> Option<Thumb> {
    if track <= 0.0 || content <= track {
        return None;
    }
    let height = (track * track / content).max(MIN_THUMB).min(track);
    let max_scroll = content - track;
    let room = track - height;
    let scroll = scroll_top.clamp(0.0, max_scroll);
    Some(Thumb {
        top: scroll / max_scroll * room,
        height,
        room,
        max_scroll,
    })
}

/// How far down to scroll so the thumb's top is at `thumb_top` px (the
/// inverse of [`thumb`]); clamped to the scrollable range.
pub fn scroll_for_thumb_top(thumb: &Thumb, thumb_top: f32) -> f32 {
    if thumb.room <= 0.0 {
        return 0.0;
    }
    thumb_top.clamp(0.0, thumb.room) / thumb.room * thumb.max_scroll
}

/// Where the thumb is grabbed when a press lands on the track at `local`
/// px from its top: inside the thumb it keeps that offset, on bare track the
/// thumb jumps to be centred on the pointer.
pub fn grab_offset(thumb: &Thumb, local: f32) -> f32 {
    if (thumb.top..thumb.top + thumb.height).contains(&local) {
        local - thumb.top
    } else {
        thumb.height / 2.0
    }
}

#[derive(Default)]
struct State {
    track: Bounds<Pixels>,
    /// While dragging: where inside the thumb it was grabbed.
    drag: Option<f32>,
}

#[derive(Clone)]
enum ScrollTarget {
    Uniform(UniformListScrollHandle),
    Variable(ListState),
}

impl ScrollTarget {
    fn scroll_top(&self) -> f32 {
        match self {
            Self::Uniform(handle) => -f32::from(handle.0.borrow().base_handle.offset().y),
            Self::Variable(state) => -f32::from(state.scroll_px_offset_for_scrollbar().y),
        }
    }

    fn scroll_to(&self, top: f32) {
        match self {
            Self::Uniform(handle) => handle
                .0
                .borrow()
                .base_handle
                .set_offset(point(px(0.), px(-top))),
            Self::Variable(state) => state.set_offset_from_scrollbar(point(px(0.), px(-top))),
        }
    }
}

#[derive(IntoElement)]
pub struct Scrollbar {
    id: ElementId,
    target: ScrollTarget,
    content_height: f32,
}

impl Scrollbar {
    /// For the `uniform_list` tracked by `handle`, with `items` rows of
    /// `row_height` px.
    pub fn new(
        id: impl Into<ElementId>,
        handle: UniformListScrollHandle,
        items: usize,
        row_height: f32,
    ) -> Self {
        Self {
            id: id.into(),
            target: ScrollTarget::Uniform(handle),
            content_height: items as f32 * row_height,
        }
    }

    /// For a variable-height `gpui::list` tracked by `state`, with known
    /// `content_height` in logical pixels.
    pub fn for_list(id: impl Into<ElementId>, state: ListState, content_height: f32) -> Self {
        Self {
            id: id.into(),
            target: ScrollTarget::Variable(state),
            content_height,
        }
    }
}

impl RenderOnce for Scrollbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette();
        let state =
            window.use_keyed_state((self.id.clone(), "scrollbar"), cx, |_, _| State::default());
        let track_height = f32::from(state.read(cx).track.size.height);
        let content = self.content_height;
        let current = thumb(track_height, content, self.target.scroll_top());
        let dragging = state.read(cx).drag.is_some();
        let thumb_color = if dragging {
            p.ink_faint
        } else {
            p.line_control
        };

        let measure = state.clone();
        let (down_state, down_target) = (state.clone(), self.target.clone());
        let (move_state, move_target) = (state.clone(), self.target.clone());
        let up_state = state.clone();

        let thumb_hover = hsla(p.ink_faint);
        let scrollable = current.is_some();
        let thumb_id = ElementId::from((self.id.clone(), "thumb"));
        let mut track = div()
            .id(self.id)
            .flex_none()
            .w(px(WIDTH))
            .h_full()
            .relative();
        if scrollable {
            track = track.cursor_pointer();
        }
        track
            .child(
                canvas(
                    move |bounds, _, cx| {
                        measure.update(cx, |state, _| state.track = bounds);
                    },
                    move |_, _, window, _| {
                        let (state, target) = (move_state.clone(), move_target.clone());
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                            if phase != DispatchPhase::Bubble {
                                return;
                            }
                            state.update(cx, |state, cx| {
                                let Some(grab) = state.drag else { return };
                                if !event.dragging() {
                                    // Released outside the window.
                                    state.drag = None;
                                    cx.notify();
                                    return;
                                }
                                let track = f32::from(state.track.size.height);
                                let Some(t) = thumb(track, content, 0.0) else {
                                    return;
                                };
                                let local = f32::from(event.position.y - state.track.origin.y);
                                target.scroll_to(scroll_for_thumb_top(&t, local - grab));
                                cx.notify();
                            });
                        });
                        let state = up_state.clone();
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                            if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                                state.update(cx, |state, cx| {
                                    if state.drag.take().is_some() {
                                        cx.notify();
                                    }
                                });
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(current.map(|t| {
                div()
                    .id(thumb_id)
                    .absolute()
                    .top(px(t.top))
                    .left(px(SPACE_1 / 2.0))
                    .w(px(WIDTH - SPACE_1))
                    .h(px(t.height))
                    .rounded(px(RADIUS_SM))
                    .bg(hsla(thumb_color))
                    .hover(move |style| style.bg(thumb_hover))
            }))
            .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, cx| {
                down_state.update(cx, |state, cx| {
                    let track = f32::from(state.track.size.height);
                    let Some(t) = thumb(track, content, down_target.scroll_top()) else {
                        return;
                    };
                    let local = f32::from(event.position.y - state.track.origin.y);
                    let grab = grab_offset(&t, local);
                    state.drag = Some(grab);
                    down_target.scroll_to(scroll_for_thumb_top(&t, local - grab));
                    cx.notify();
                });
            })
    }
}

type ScrollHandler = Rc<dyn Fn(f32, &mut Window, &mut App)>;

/// A horizontal scrollbar driven by a caller-owned `scroll_x` offset (used by
/// virtualized diff views whose horizontal panning is shared across rows).
#[derive(IntoElement)]
pub struct HorizontalScrollbar {
    id: ElementId,
    scroll_x: f32,
    content_w: f32,
    on_scroll: ScrollHandler,
}

impl HorizontalScrollbar {
    pub fn new(
        id: impl Into<ElementId>,
        scroll_x: f32,
        content_w: f32,
        on_scroll: impl Fn(f32, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            scroll_x,
            content_w,
            on_scroll: Rc::new(on_scroll),
        }
    }
}

impl RenderOnce for HorizontalScrollbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette();
        let state =
            window.use_keyed_state((self.id.clone(), "hscrollbar"), cx, |_, _| State::default());
        let track_width = f32::from(state.read(cx).track.size.width);
        let current = thumb(track_width, self.content_w, self.scroll_x);
        let dragging = state.read(cx).drag.is_some();
        let thumb_color = if dragging {
            p.ink_faint
        } else {
            p.line_control
        };

        let measure = state.clone();
        let down_state = state.clone();
        let down_cb = self.on_scroll.clone();
        let move_state = state.clone();
        let move_cb = self.on_scroll;
        let up_state = state.clone();
        let content_w = self.content_w;
        let scroll_x = self.scroll_x;

        let thumb_hover = hsla(p.ink_faint);
        let scrollable = current.is_some();
        let thumb_id = ElementId::from((self.id.clone(), "hthumb"));
        let mut track = div()
            .id(self.id)
            .flex_none()
            .w_full()
            .h(px(WIDTH))
            .border_t_1()
            .border_color(hsla(p.line))
            .bg(hsla(p.bg_panel))
            .relative();
        if scrollable {
            track = track.cursor_pointer();
        }
        track
            .child(
                canvas(
                    move |bounds, _, cx| {
                        measure.update(cx, |state, _| state.track = bounds);
                    },
                    move |_, _, window, _| {
                        let (state, cb) = (move_state.clone(), move_cb.clone());
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble {
                                return;
                            }
                            let drag = state.read(cx).drag;
                            let Some(grab) = drag else { return };
                            if !event.dragging() {
                                state.update(cx, |state, cx| {
                                    state.drag = None;
                                    cx.notify();
                                });
                                return;
                            }
                            let track = state.read(cx).track;
                            let track_w = f32::from(track.size.width);
                            let Some(t) = thumb(track_w, content_w, 0.0) else {
                                return;
                            };
                            let local = f32::from(event.position.x - track.origin.x);
                            cb(scroll_for_thumb_top(&t, local - grab), window, cx);
                        });
                        let state = up_state.clone();
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                            if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                                state.update(cx, |state, cx| {
                                    if state.drag.take().is_some() {
                                        cx.notify();
                                    }
                                });
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(current.map(|t| {
                div()
                    .id(thumb_id)
                    .absolute()
                    .left(px(t.top))
                    .top(px(SPACE_1 / 2.0))
                    .w(px(t.height))
                    .h(px(WIDTH - SPACE_1))
                    .rounded(px(RADIUS_SM))
                    .bg(hsla(thumb_color))
                    .hover(move |style| style.bg(thumb_hover))
            }))
            .on_mouse_down(
                MouseButton::Left,
                move |event: &MouseDownEvent, window, cx| {
                    let track = down_state.read(cx).track;
                    let track_w = f32::from(track.size.width);
                    let Some(t) = thumb(track_w, content_w, scroll_x) else {
                        return;
                    };
                    let local = f32::from(event.position.x - track.origin.x);
                    let grab = grab_offset(&t, local);
                    down_state.update(cx, |state, cx| {
                        state.drag = Some(grab);
                        cx.notify();
                    });
                    down_cb(scroll_for_thumb_top(&t, local - grab), window, cx);
                },
            )
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn nothing_to_scroll_has_no_thumb() {
        assert_eq!(thumb(500.0, 400.0, 0.0), None);
        assert_eq!(thumb(0.0, 400.0, 0.0), None);
    }

    #[test]
    fn the_thumb_is_proportional_and_never_tiny() {
        let t = thumb(500.0, 1000.0, 0.0).unwrap();
        assert_eq!(t.height, 250.0);
        let huge = thumb(500.0, 1_000_000.0, 0.0).unwrap();
        assert_eq!(huge.height, MIN_THUMB);
    }

    #[test]
    fn the_ends_meet_the_ends() {
        let t = thumb(500.0, 1000.0, 0.0).unwrap();
        assert_eq!(t.top, 0.0);
        let bottom = thumb(500.0, 1000.0, 500.0).unwrap();
        assert_eq!(bottom.top + bottom.height, 500.0);
    }

    proptest! {
        /// The thumb always lies inside the track, whatever the scroll.
        #[test]
        fn the_thumb_stays_in_the_track(
            track in 1.0f32..2000.0,
            extra in 1.0f32..1.0e7,
            scroll in -1.0e7f32..1.0e7,
        ) {
            let t = thumb(track, track + extra, scroll).unwrap();
            prop_assert!(t.top >= 0.0);
            prop_assert!(t.top + t.height <= track + 0.01);
            prop_assert!(t.height >= MIN_THUMB.min(track));
        }

        /// Dragging the thumb to where it already is gives back the same scroll.
        #[test]
        fn thumb_and_scroll_are_inverses(
            track in 100.0f32..2000.0,
            extra in 100.0f32..1.0e6,
            fraction in 0.0f32..=1.0,
        ) {
            let content = track + extra;
            let scroll = fraction * extra;
            let t = thumb(track, content, scroll).unwrap();
            let back = scroll_for_thumb_top(&t, t.top);
            prop_assert!((back - scroll).abs() <= extra * 1e-4 + 0.01, "{back} vs {scroll}");
        }

        /// The scroll a drag asks for is always inside the scrollable range.
        #[test]
        fn a_drag_never_scrolls_out_of_range(
            track in 100.0f32..2000.0,
            extra in 100.0f32..1.0e6,
            pointer in -5000.0f32..5000.0,
        ) {
            let t = thumb(track, track + extra, 0.0).unwrap();
            let scroll = scroll_for_thumb_top(&t, pointer);
            prop_assert!((0.0..=t.max_scroll + 0.01).contains(&scroll));
        }

        /// Pressing on bare track centres the thumb; pressing on the thumb keeps the grab.
        #[test]
        fn grab_keeps_or_centres(
            track in 100.0f32..2000.0,
            extra in 100.0f32..1.0e6,
            fraction in 0.0f32..=1.0,
            local in 0.0f32..2000.0,
        ) {
            let t = thumb(track, track + extra, fraction * extra).unwrap();
            let grab = grab_offset(&t, local);
            if (t.top..t.top + t.height).contains(&local) {
                prop_assert!((grab - (local - t.top)).abs() < 1e-3);
            } else {
                prop_assert!((grab - t.height / 2.0).abs() < 1e-3);
            }
        }
    }
}
