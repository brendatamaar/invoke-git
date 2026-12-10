//! Minimal 16px outline vector icon set (1.5px stroke, per `docs/design/README.md`).
//!
//! Icons are defined as normalized `[0.0, 1.0]` stroke polylines and drawn with
//! GPUI's `PathBuilder::stroke`, so there are zero external asset dependencies
//! and every icon inherits any theme colour cleanly.

use gpui::{App, IntoElement, PathBuilder, RenderOnce, Styled, Window, canvas, point, px};
use tokens::{Rgba, SPACE_4};

use crate::convert::hsla;
use crate::theme::ThemeExt;

/// Default outline icon size (16px).
pub const ICON_SIZE: f32 = SPACE_4;
/// Compact outline icon size (14px) for dense 20px buttons.
pub const ICON_SIZE_SM: f32 = 14.0;
const STROKE_WIDTH: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IconName {
    Branch,
    Tag,
    Stash,
    Commit,
    Fetch,
    Pull,
    Push,
    Search,
    Undo,
    Plus,
    More,
    Sun,
    Moon,
    History,
    Changes,
    PullRequest,
    Close,
    ChevronDown,
    ChevronUp,
    ChevronLeft,
    ChevronRight,
    Worktree,
    Command,
    Trash,
    Refresh,
    FileText,
    PanelTop,
    PanelLeft,
    Star,
    StarFilled,
    Copy,
    Expand,
    Collapse,
    Target,
    CherryPick,
    Rebase,
    Lines,
    Head,
    Cloud,
    /// A branch that exists in this clone (beside `Cloud` for the remote).
    Laptop,
    Cube,
    Lock,
    Switch,
    Pencil,
    Gear,
    ArrowLeft,
    ArrowRight,
    Keyboard,
}

impl IconName {
    #[cfg(test)]
    pub const ALL: [IconName; 48] = [
        IconName::Branch,
        IconName::Tag,
        IconName::Stash,
        IconName::Commit,
        IconName::Fetch,
        IconName::Pull,
        IconName::Push,
        IconName::Search,
        IconName::Undo,
        IconName::Plus,
        IconName::More,
        IconName::Sun,
        IconName::Moon,
        IconName::History,
        IconName::Changes,
        IconName::PullRequest,
        IconName::Close,
        IconName::ChevronDown,
        IconName::ChevronUp,
        IconName::ChevronLeft,
        IconName::ChevronRight,
        IconName::Worktree,
        IconName::Command,
        IconName::Trash,
        IconName::Refresh,
        IconName::FileText,
        IconName::PanelTop,
        IconName::PanelLeft,
        IconName::Star,
        IconName::StarFilled,
        IconName::Copy,
        IconName::Expand,
        IconName::Collapse,
        IconName::Target,
        IconName::CherryPick,
        IconName::Rebase,
        IconName::Lines,
        IconName::Head,
        IconName::Cloud,
        IconName::Laptop,
        IconName::Cube,
        IconName::Lock,
        IconName::Switch,
        IconName::Pencil,
        IconName::Gear,
        IconName::ArrowLeft,
        IconName::ArrowRight,
        IconName::Keyboard,
    ];
}

/// Normalized `[0.0, 1.0]` stroke polylines for `name`.
pub fn icon_polylines(name: IconName) -> &'static [&'static [(f32, f32)]] {
    match name {
        IconName::Branch => &[
            &[(0.3, 0.18), (0.3, 0.82)],
            &[(0.7, 0.3), (0.7, 0.48), (0.58, 0.62), (0.3, 0.62)],
            &[
                (0.22, 0.18),
                (0.3, 0.10),
                (0.38, 0.18),
                (0.3, 0.26),
                (0.22, 0.18),
            ],
            &[
                (0.62, 0.22),
                (0.7, 0.14),
                (0.78, 0.22),
                (0.7, 0.30),
                (0.62, 0.22),
            ],
            &[
                (0.22, 0.82),
                (0.3, 0.74),
                (0.38, 0.82),
                (0.3, 0.90),
                (0.22, 0.82),
            ],
        ],
        IconName::Tag => &[
            &[
                (0.16, 0.16),
                (0.50, 0.16),
                (0.86, 0.52),
                (0.52, 0.86),
                (0.16, 0.50),
                (0.16, 0.16),
            ],
            &[(0.34, 0.34), (0.38, 0.38)],
        ],
        IconName::Stash => &[
            &[(0.16, 0.42), (0.16, 0.82), (0.84, 0.82), (0.84, 0.42)],
            &[
                (0.12, 0.22),
                (0.88, 0.22),
                (0.88, 0.42),
                (0.12, 0.42),
                (0.12, 0.22),
            ],
            &[(0.40, 0.58), (0.60, 0.58)],
        ],
        IconName::Commit => &[
            &[(0.12, 0.5), (0.34, 0.5)],
            &[(0.66, 0.5), (0.88, 0.5)],
            &[
                (0.34, 0.5),
                (0.42, 0.34),
                (0.58, 0.34),
                (0.66, 0.5),
                (0.58, 0.66),
                (0.42, 0.66),
                (0.34, 0.5),
            ],
        ],
        IconName::Fetch => &[
            &[(0.50, 0.16), (0.50, 0.68)],
            &[(0.28, 0.46), (0.50, 0.68), (0.72, 0.46)],
            &[(0.20, 0.84), (0.80, 0.84)],
        ],
        IconName::Pull => &[
            &[(0.50, 0.16), (0.50, 0.80)],
            &[(0.26, 0.56), (0.50, 0.80), (0.74, 0.56)],
        ],
        IconName::Push => &[
            &[(0.50, 0.84), (0.50, 0.20)],
            &[(0.26, 0.44), (0.50, 0.20), (0.74, 0.44)],
        ],
        IconName::Search => &[
            &[
                (0.44, 0.18),
                (0.62, 0.24),
                (0.68, 0.44),
                (0.62, 0.62),
                (0.44, 0.68),
                (0.24, 0.62),
                (0.18, 0.44),
                (0.24, 0.24),
                (0.44, 0.18),
            ],
            &[(0.62, 0.62), (0.86, 0.86)],
        ],
        IconName::Undo => &[
            &[
                (0.20, 0.38),
                (0.64, 0.38),
                (0.80, 0.52),
                (0.80, 0.68),
                (0.64, 0.82),
                (0.36, 0.82),
            ],
            &[(0.38, 0.20), (0.20, 0.38), (0.38, 0.56)],
        ],
        IconName::Plus => &[&[(0.50, 0.20), (0.50, 0.80)], &[(0.20, 0.50), (0.80, 0.50)]],
        IconName::More => &[
            &[(0.22, 0.48), (0.26, 0.52)],
            &[(0.48, 0.48), (0.52, 0.52)],
            &[(0.74, 0.48), (0.78, 0.52)],
        ],
        IconName::Sun => &[
            &[
                (0.50, 0.32),
                (0.64, 0.38),
                (0.68, 0.50),
                (0.64, 0.62),
                (0.50, 0.68),
                (0.36, 0.62),
                (0.32, 0.50),
                (0.36, 0.38),
                (0.50, 0.32),
            ],
            &[(0.50, 0.12), (0.50, 0.22)],
            &[(0.50, 0.78), (0.50, 0.88)],
            &[(0.12, 0.50), (0.22, 0.50)],
            &[(0.78, 0.50), (0.88, 0.50)],
            &[(0.22, 0.22), (0.29, 0.29)],
            &[(0.71, 0.71), (0.78, 0.78)],
            &[(0.78, 0.22), (0.71, 0.29)],
            &[(0.29, 0.71), (0.22, 0.78)],
        ],
        IconName::Moon => &[&[
            (0.64, 0.18),
            (0.46, 0.24),
            (0.40, 0.42),
            (0.46, 0.62),
            (0.64, 0.72),
            (0.82, 0.68),
            (0.72, 0.82),
            (0.50, 0.86),
            (0.28, 0.78),
            (0.18, 0.56),
            (0.22, 0.32),
            (0.40, 0.18),
            (0.64, 0.18),
        ]],
        IconName::History => &[
            &[
                (0.22, 0.38),
                (0.34, 0.20),
                (0.56, 0.16),
                (0.76, 0.28),
                (0.84, 0.50),
                (0.76, 0.72),
                (0.54, 0.84),
                (0.30, 0.78),
            ],
            &[(0.18, 0.22), (0.22, 0.38), (0.38, 0.36)],
            &[(0.52, 0.34), (0.52, 0.52), (0.66, 0.60)],
        ],
        IconName::Changes => &[
            &[
                (0.22, 0.16),
                (0.62, 0.16),
                (0.78, 0.32),
                (0.78, 0.84),
                (0.22, 0.84),
                (0.22, 0.16),
            ],
            &[(0.38, 0.46), (0.62, 0.46)],
            &[(0.50, 0.34), (0.50, 0.58)],
            &[(0.38, 0.70), (0.62, 0.70)],
        ],
        IconName::PullRequest => &[
            &[(0.28, 0.28), (0.28, 0.76)],
            &[(0.72, 0.72), (0.72, 0.40), (0.58, 0.28), (0.48, 0.28)],
            &[(0.56, 0.18), (0.48, 0.28), (0.56, 0.38)],
            &[
                (0.20, 0.22),
                (0.28, 0.14),
                (0.36, 0.22),
                (0.28, 0.30),
                (0.20, 0.22),
            ],
            &[
                (0.20, 0.78),
                (0.28, 0.70),
                (0.36, 0.78),
                (0.28, 0.86),
                (0.20, 0.78),
            ],
            &[
                (0.64, 0.78),
                (0.72, 0.70),
                (0.80, 0.78),
                (0.72, 0.86),
                (0.64, 0.78),
            ],
        ],
        IconName::Close => &[&[(0.24, 0.24), (0.76, 0.76)], &[(0.76, 0.24), (0.24, 0.76)]],
        IconName::ChevronDown => &[&[(0.24, 0.38), (0.50, 0.64), (0.76, 0.38)]],
        IconName::ChevronUp => &[&[(0.24, 0.64), (0.50, 0.38), (0.76, 0.64)]],
        IconName::ChevronLeft => &[&[(0.62, 0.24), (0.36, 0.50), (0.62, 0.76)]],
        IconName::ChevronRight => &[&[(0.38, 0.24), (0.64, 0.50), (0.38, 0.76)]],
        IconName::ArrowLeft => &[
            &[(0.82, 0.50), (0.18, 0.50)],
            &[(0.42, 0.26), (0.18, 0.50), (0.42, 0.74)],
        ],
        IconName::ArrowRight => &[
            &[(0.18, 0.50), (0.82, 0.50)],
            &[(0.58, 0.26), (0.82, 0.50), (0.58, 0.74)],
        ],
        IconName::Keyboard => &[
            &[
                (0.12, 0.30),
                (0.88, 0.30),
                (0.88, 0.70),
                (0.12, 0.70),
                (0.12, 0.30),
            ],
            &[(0.26, 0.44), (0.30, 0.44)],
            &[(0.46, 0.44), (0.54, 0.44)],
            &[(0.70, 0.44), (0.74, 0.44)],
            &[(0.30, 0.58), (0.70, 0.58)],
        ],
        IconName::Worktree => &[&[
            (0.16, 0.28),
            (0.42, 0.28),
            (0.50, 0.38),
            (0.84, 0.38),
            (0.84, 0.78),
            (0.16, 0.78),
            (0.16, 0.28),
        ]],
        IconName::Command => &[
            &[
                (0.34, 0.34),
                (0.66, 0.34),
                (0.66, 0.66),
                (0.34, 0.66),
                (0.34, 0.34),
            ],
            &[
                (0.34, 0.34),
                (0.20, 0.34),
                (0.20, 0.20),
                (0.34, 0.20),
                (0.34, 0.34),
            ],
            &[
                (0.66, 0.34),
                (0.80, 0.34),
                (0.80, 0.20),
                (0.66, 0.20),
                (0.66, 0.34),
            ],
            &[
                (0.34, 0.66),
                (0.20, 0.66),
                (0.20, 0.80),
                (0.34, 0.80),
                (0.34, 0.66),
            ],
            &[
                (0.66, 0.66),
                (0.80, 0.66),
                (0.80, 0.80),
                (0.66, 0.80),
                (0.66, 0.66),
            ],
        ],
        IconName::Trash => &[
            &[(0.20, 0.28), (0.80, 0.28)],
            &[(0.38, 0.28), (0.38, 0.16), (0.62, 0.16), (0.62, 0.28)],
            &[(0.28, 0.28), (0.32, 0.84), (0.68, 0.84), (0.72, 0.28)],
            &[(0.44, 0.44), (0.44, 0.70)],
            &[(0.56, 0.44), (0.56, 0.70)],
        ],
        IconName::Refresh => &[
            &[
                (0.78, 0.38),
                (0.68, 0.20),
                (0.46, 0.18),
                (0.26, 0.28),
                (0.20, 0.50),
                (0.26, 0.72),
                (0.48, 0.82),
                (0.70, 0.74),
            ],
            &[(0.82, 0.20), (0.78, 0.38), (0.60, 0.36)],
        ],
        IconName::FileText => &[
            &[
                (0.22, 0.16),
                (0.60, 0.16),
                (0.78, 0.34),
                (0.78, 0.84),
                (0.22, 0.84),
                (0.22, 0.16),
            ],
            &[(0.36, 0.48), (0.64, 0.48)],
            &[(0.36, 0.64), (0.64, 0.64)],
        ],
        IconName::PanelTop => &[
            &[
                (0.16, 0.20),
                (0.84, 0.20),
                (0.84, 0.80),
                (0.16, 0.80),
                (0.16, 0.20),
            ],
            &[(0.16, 0.44), (0.84, 0.44)],
        ],
        IconName::PanelLeft => &[
            &[
                (0.16, 0.20),
                (0.84, 0.20),
                (0.84, 0.80),
                (0.16, 0.80),
                (0.16, 0.20),
            ],
            &[(0.40, 0.20), (0.40, 0.80)],
        ],
        IconName::Star | IconName::StarFilled => &[&[
            (0.50, 0.14),
            (0.61, 0.37),
            (0.86, 0.41),
            (0.68, 0.58),
            (0.72, 0.84),
            (0.50, 0.71),
            (0.28, 0.84),
            (0.32, 0.58),
            (0.14, 0.41),
            (0.39, 0.37),
            (0.50, 0.14),
        ]],
        IconName::Copy => &[
            &[
                (0.36, 0.36),
                (0.84, 0.36),
                (0.84, 0.84),
                (0.36, 0.84),
                (0.36, 0.36),
            ],
            &[
                (0.24, 0.64),
                (0.16, 0.64),
                (0.16, 0.16),
                (0.64, 0.16),
                (0.64, 0.24),
            ],
        ],
        IconName::Expand => &[
            &[(0.60, 0.18), (0.82, 0.18), (0.82, 0.40)],
            &[(0.82, 0.18), (0.56, 0.44)],
            &[(0.40, 0.82), (0.18, 0.82), (0.18, 0.60)],
            &[(0.18, 0.82), (0.44, 0.56)],
        ],
        IconName::Collapse => &[
            &[(0.58, 0.20), (0.58, 0.42), (0.80, 0.42)],
            &[(0.84, 0.16), (0.58, 0.42)],
            &[(0.42, 0.80), (0.42, 0.58), (0.20, 0.58)],
            &[(0.16, 0.84), (0.42, 0.58)],
        ],
        IconName::Target => &[
            &[
                (0.50, 0.18),
                (0.72, 0.26),
                (0.82, 0.50),
                (0.72, 0.74),
                (0.50, 0.82),
                (0.28, 0.74),
                (0.18, 0.50),
                (0.28, 0.26),
                (0.50, 0.18),
            ],
            &[
                (0.50, 0.44),
                (0.56, 0.50),
                (0.50, 0.56),
                (0.44, 0.50),
                (0.50, 0.44),
            ],
        ],
        IconName::CherryPick => &[
            &[(0.50, 0.16), (0.32, 0.54)],
            &[(0.50, 0.16), (0.68, 0.54)],
            &[
                (0.22, 0.72),
                (0.32, 0.62),
                (0.42, 0.72),
                (0.32, 0.82),
                (0.22, 0.72),
            ],
            &[
                (0.58, 0.72),
                (0.68, 0.62),
                (0.78, 0.72),
                (0.68, 0.82),
                (0.58, 0.72),
            ],
        ],
        IconName::Rebase => &[
            &[(0.28, 0.28), (0.28, 0.74)],
            &[(0.72, 0.42), (0.72, 0.58), (0.58, 0.70), (0.28, 0.70)],
            &[
                (0.20, 0.22),
                (0.28, 0.14),
                (0.36, 0.22),
                (0.28, 0.30),
                (0.20, 0.22),
            ],
            &[
                (0.20, 0.80),
                (0.28, 0.72),
                (0.36, 0.80),
                (0.28, 0.88),
                (0.20, 0.80),
            ],
            &[
                (0.64, 0.34),
                (0.72, 0.26),
                (0.80, 0.34),
                (0.72, 0.42),
                (0.64, 0.34),
            ],
        ],
        IconName::Lines => &[
            &[(0.18, 0.28), (0.82, 0.28)],
            &[(0.18, 0.50), (0.82, 0.50)],
            &[(0.18, 0.72), (0.62, 0.72)],
        ],
        // A ring with a small solid-looking core: the checked-out branch.
        IconName::Head => &[
            &[
                (0.83, 0.50),
                (0.786, 0.665),
                (0.665, 0.786),
                (0.50, 0.83),
                (0.335, 0.786),
                (0.214, 0.665),
                (0.17, 0.50),
                (0.214, 0.335),
                (0.335, 0.214),
                (0.50, 0.17),
                (0.665, 0.214),
                (0.786, 0.335),
                (0.83, 0.50),
            ],
            &[
                (0.60, 0.50),
                (0.571, 0.571),
                (0.50, 0.60),
                (0.429, 0.571),
                (0.40, 0.50),
                (0.429, 0.429),
                (0.50, 0.40),
                (0.571, 0.429),
                (0.60, 0.50),
            ],
            &[(0.47, 0.50), (0.53, 0.50)],
        ],
        IconName::Cloud => &[&[
            (0.28, 0.78),
            (0.18, 0.72),
            (0.15, 0.60),
            (0.19, 0.47),
            (0.26, 0.41),
            (0.30, 0.30),
            (0.40, 0.22),
            (0.52, 0.19),
            (0.64, 0.23),
            (0.72, 0.33),
            (0.74, 0.47),
            (0.84, 0.51),
            (0.88, 0.62),
            (0.84, 0.73),
            (0.75, 0.78),
            (0.28, 0.78),
        ]],
        IconName::Laptop => &[
            // Screen, then the base it sits on.
            &[
                (0.24, 0.24),
                (0.76, 0.24),
                (0.76, 0.62),
                (0.24, 0.62),
                (0.24, 0.24),
            ],
            &[(0.24, 0.62), (0.12, 0.78), (0.88, 0.78), (0.76, 0.62)],
        ],
        IconName::Cube => &[
            &[
                (0.50, 0.11),
                (0.84, 0.30),
                (0.84, 0.70),
                (0.50, 0.89),
                (0.16, 0.70),
                (0.16, 0.30),
                (0.50, 0.11),
            ],
            &[(0.16, 0.30), (0.50, 0.48), (0.84, 0.30)],
            &[(0.50, 0.48), (0.50, 0.89)],
        ],
        IconName::Lock => &[
            &[
                (0.25, 0.47),
                (0.75, 0.47),
                (0.75, 0.84),
                (0.25, 0.84),
                (0.25, 0.47),
            ],
            &[
                (0.36, 0.47),
                (0.36, 0.31),
                (0.42, 0.20),
                (0.50, 0.17),
                (0.58, 0.20),
                (0.64, 0.31),
                (0.64, 0.47),
            ],
        ],
        IconName::Switch => &[
            &[(0.19, 0.34), (0.81, 0.34)],
            &[(0.62, 0.16), (0.81, 0.34), (0.62, 0.53)],
            &[(0.81, 0.66), (0.19, 0.66)],
            &[(0.38, 0.47), (0.19, 0.66), (0.38, 0.84)],
        ],
        IconName::Pencil => &[&[
            (0.66, 0.16),
            (0.84, 0.34),
            (0.34, 0.84),
            (0.16, 0.84),
            (0.16, 0.66),
            (0.66, 0.16),
        ]],
        IconName::Gear => &[
            &[
                (0.5, 0.14),
                (0.62, 0.2),
                (0.76, 0.24),
                (0.8, 0.38),
                (0.86, 0.5),
                (0.8, 0.62),
                (0.76, 0.76),
                (0.62, 0.8),
                (0.5, 0.86),
                (0.38, 0.8),
                (0.24, 0.76),
                (0.2, 0.62),
                (0.14, 0.5),
                (0.2, 0.38),
                (0.24, 0.24),
                (0.38, 0.2),
                (0.5, 0.14),
            ],
            &[
                (0.5, 0.38),
                (0.62, 0.5),
                (0.5, 0.62),
                (0.38, 0.5),
                (0.5, 0.38),
            ],
        ],
    }
}

#[derive(IntoElement)]
pub struct Icon {
    name: IconName,
    size: f32,
    color: Option<Rgba>,
}

impl Icon {
    pub fn new(name: IconName) -> Self {
        Self {
            name,
            size: ICON_SIZE,
            color: None,
        }
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn small(self) -> Self {
        self.size(ICON_SIZE_SM)
    }

    pub fn color(mut self, color: Rgba) -> Self {
        self.color = Some(color);
        self
    }
}

impl RenderOnce for Icon {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = hsla(self.color.unwrap_or_else(|| cx.palette().ink_muted));
        let filled = matches!(self.name, IconName::StarFilled);
        let polylines = icon_polylines(self.name);
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let w = f32::from(bounds.size.width);
                let h = f32::from(bounds.size.height);
                for pts in polylines {
                    if pts.len() < 2 {
                        continue;
                    }
                    if filled {
                        let mut path = PathBuilder::fill();
                        let vertices: Vec<_> = pts
                            .iter()
                            .map(|&(nx, ny)| {
                                point(bounds.origin.x + px(nx * w), bounds.origin.y + px(ny * h))
                            })
                            .collect();
                        path.add_polygon(&vertices, true);
                        if let Ok(built) = path.build() {
                            window.paint_path(built, color);
                        }
                        continue;
                    }
                    let mut path = PathBuilder::stroke(px(STROKE_WIDTH));
                    path.move_to(point(
                        bounds.origin.x + px(pts[0].0 * w),
                        bounds.origin.y + px(pts[0].1 * h),
                    ));
                    for &(nx, ny) in &pts[1..] {
                        path.line_to(point(
                            bounds.origin.x + px(nx * w),
                            bounds.origin.y + px(ny * h),
                        ));
                    }
                    if let Ok(built) = path.build() {
                        window.paint_path(built, color);
                    }
                }
            },
        )
        .flex_none()
        .size(px(self.size))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_valid_normalized_strokes() {
        for name in IconName::ALL {
            let strokes = icon_polylines(name);
            assert!(!strokes.is_empty(), "{name:?} has no strokes");
            for stroke in strokes {
                assert!(stroke.len() >= 2, "{name:?} has a degenerate stroke");
                for &(x, y) in *stroke {
                    assert!(
                        (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y),
                        "{name:?} point ({x}, {y}) out of [0, 1]"
                    );
                }
            }
        }
    }
}
