//! An indeterminate busy mark: a three-quarter ring that turns, drawn like
//! the icons (1.5px stroke) so it can stand in an icon's place.
//!
//! It turns through GPUI's animation, so it holds still when the system
//! asks for reduced motion.

use std::f32::consts::TAU;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Canvas, ElementId, Hsla, IntoElement, PathBuilder, RenderOnce,
    Styled, Window, canvas, point, px,
};
use tokens::Rgba;

use crate::components::icon::{ICON_SIZE, ICON_SIZE_SM};
use crate::convert::hsla;
use crate::theme::ThemeExt;

/// One full turn.
const TURN: Duration = Duration::from_millis(900);
/// How much of the ring is drawn.
const SWEEP: f32 = 0.75;
const SEGMENTS: usize = 24;
/// Matches the icons' 16px glyphs, which keep about a sixth of the box clear.
const RADIUS: f32 = 0.34;
const STROKE_WIDTH: f32 = 1.5;
/// A spinner does not need every frame; this halves the redraws.
const MAX_FPS: f32 = 30.0;

#[derive(IntoElement)]
pub struct Spinner {
    id: ElementId,
    size: f32,
    color: Option<Rgba>,
}

impl Spinner {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            size: ICON_SIZE,
            color: None,
        }
    }

    pub fn small(mut self) -> Self {
        self.size = ICON_SIZE_SM;
        self
    }

    pub fn color(mut self, color: Rgba) -> Self {
        self.color = Some(color);
        self
    }
}

/// The ring's points, from where it starts `turn` (0..1) of the way round.
pub fn ring_points(turn: f32) -> Vec<(f32, f32)> {
    (0..=SEGMENTS)
        .map(|i| {
            let angle = TAU * (turn + SWEEP * i as f32 / SEGMENTS as f32);
            (0.5 + RADIUS * angle.cos(), 0.5 + RADIUS * angle.sin())
        })
        .collect()
}

fn ring(turn: f32, size: f32, color: Hsla) -> Canvas<()> {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            let at = |(x, y): (f32, f32)| {
                point(bounds.origin.x + px(x * w), bounds.origin.y + px(y * h))
            };
            let points = ring_points(turn);
            let mut path = PathBuilder::stroke(px(STROKE_WIDTH));
            path.move_to(at(points[0]));
            for &next in &points[1..] {
                path.line_to(at(next));
            }
            if let Ok(built) = path.build() {
                window.paint_path(built, color);
            }
        },
    )
    .flex_none()
    .size(px(size))
}

impl RenderOnce for Spinner {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = hsla(self.color.unwrap_or_else(|| cx.palette().ink_muted));
        let size = self.size;
        ring(0.0, size, color).with_animation(
            self.id,
            Animation::new(TURN).repeat().with_max_fps(MAX_FPS),
            move |_, turn| ring(turn, size, color),
        )
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        // Wherever the ring has turned to, it stays inside its box.
        #[test]
        fn the_ring_stays_inside_its_box(turn in 0.0f32..=1.0) {
            let points = ring_points(turn);
            prop_assert_eq!(points.len(), SEGMENTS + 1);
            for (x, y) in points {
                prop_assert!((0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y));
            }
        }
    }
}
