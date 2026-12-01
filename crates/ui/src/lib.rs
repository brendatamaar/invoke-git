//! The GPUI component layer (backlog task 2).
//!
//! A thin layer over GPUI: it reads every colour, size and spacing from the
//! `tokens` crate and never hard-codes them (AGENTS.md rule 7). Components
//! only render and report clicks; they hold no application state.
//!
//! Call [`init`] once at start-up. After that, `cx.palette()` gives the
//! active colours and `.text_style(&tokens::TEXT_BODY, cx)` sets a token
//! text style on any element.

pub mod blame_view;
pub mod changes;
pub mod code_text;
pub mod commit_detail;
pub mod components;
pub mod convert;
pub mod diff_rows;
pub mod diff_view;
pub mod editor_model;
pub mod focus;
pub mod fonts;
pub mod graph_view;
pub mod rebase_editor;
pub mod ref_labels;
pub mod reflog_view;
pub mod resize;
pub mod scrollbar;
pub mod sidebar;
pub mod status_tree;
pub mod summary;
pub mod tabs;
pub mod text;
pub mod text_editor;
pub mod theme;
pub mod time;
pub mod welcome;

pub use changes::{ChangeList, ListRow, Section, list_rows};
pub use commit_detail::{
    CommitDetail, CommitFile, CommitInfo, EXPANDED_META_MAX, EXPANDED_META_MIN, EXPANDED_META_W,
    PANE_BAR_H, author_initials, short_hash, split_message,
};
pub use components::{
    Banner, BannerKind, Button, ButtonKind, ButtonSize, CheckState, Checkbox, Divider, Icon,
    IconName, MenuItem, NavTab, NavTabs, Pill, PillTone, ProgressBar, SectionLabel, Segmented,
    Spinner, menu_label, menu_surface,
};
pub use diff_view::{
    Around, Content as DiffContent, DiffData, DiffEvent, DiffView, InputsMeta, LfsDiffInfo,
    StageMode,
};
pub use graph_view::{GraphEvent, GraphView, RowMeta};
pub use rebase_editor::{
    ALL_ACTIONS, ActionCounts, RebaseEditor, RebaseEditorEvent, RebaseEditorModel, RebaseRow,
    action_description, action_label, plan_error_message,
};
pub use resize::{ResizeEdge, ResizeHandle};
pub use sidebar::{
    RefLists, RefSection, SideAction, SideRow, Sidebar, ref_lists, remote_key, visible_rows,
};
pub use status_tree::{
    StatusTree, StatusViewMode, TreeAction, TreeRow, compact_tree_rows, file_rows, tree_rows,
};
pub use summary::{RepoSummary, Summary};
pub use tabs::{TabBar, TabItem};
pub use text::TextStyleExt;
pub use text_editor::{EditorEvent, TextEditor, bind_keys as bind_editor_keys};
pub use theme::{ThemeExt, UiTheme, init, set_theme};
pub use welcome::{RecentRepo, Welcome, filter_recent_indices, parent_folder_label};
