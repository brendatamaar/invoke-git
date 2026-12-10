//! The refs list of the repository sidebar: branches with their ahead and
//! behind counts, remote branches grouped per remote, tags, stashes,
//! worktrees and submodules, in collapsible sections.
//!
//! Everything that decides *what* is shown is pure: [`ref_lists`] turns the
//! snapshot into lists, [`visible_rows`] applies the filter, the collapsed
//! sections and the "Show N more" limit, and [`row_menu`] lists the context
//! menu of a row. The [`Sidebar`] component only draws the rows and reports
//! what the user asked for as a [`SideAction`].

use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, ElementId, Entity, HighlightStyle, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, ParentElement, Pixels, Point, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, StyledText, UniformListScrollHandle, Window, anchored,
    deferred, div, px, uniform_list,
};
use invoke_core::{AdvancedSnapshot, Head, RefsSnapshot, StashEntry, SubmoduleState, Tracking};
use tokens::{
    RADIUS_MD, RADIUS_SM, ROW_DIFF, ROW_LIST, Rgba, SIDEBAR, SPACE_1, SPACE_2, SPACE_4, SPACE_6,
    TEXT_BODY, TEXT_BODY_MEDIUM, TEXT_LABEL, TEXT_SMALL,
};

use crate::components::{
    Divider, Icon, IconName, MenuItem, Pill, PillTone, menu_surface, menu_window_margin,
    text_tooltip,
};
use crate::convert::hsla;
use crate::focus;
use crate::scrollbar::Scrollbar;
use crate::text::TextStyleExt;
use crate::theme::ThemeExt;

/// How many rows BRANCHES and each remote show before "Show N more".
pub const SHOW_MORE_LIMIT: usize = 10;

/// A section of the refs list, in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RefSection {
    Branches,
    Remotes,
    Tags,
    Stashes,
    Worktrees,
    Submodules,
}

impl RefSection {
    pub const ALL: [RefSection; 6] = [
        RefSection::Branches,
        RefSection::Remotes,
        RefSection::Tags,
        RefSection::Stashes,
        RefSection::Worktrees,
        RefSection::Submodules,
    ];

    /// The uppercase header text, which is also the collapse key.
    pub fn title(self) -> &'static str {
        match self {
            RefSection::Branches => "BRANCHES",
            RefSection::Remotes => "REMOTES",
            RefSection::Tags => "TAGS",
            RefSection::Stashes => "STASHES",
            RefSection::Worktrees => "WORKTREES",
            RefSection::Submodules => "SUBMODULES",
        }
    }

    /// What the header's `+` creates, for the sections that have one.
    pub fn create_label(self) -> Option<&'static str> {
        match self {
            RefSection::Branches => Some("New branch"),
            RefSection::Tags => Some("New tag"),
            RefSection::Stashes => Some("Stash changes"),
            RefSection::Worktrees => Some("Add worktree"),
            RefSection::Remotes => Some("Manage remotes"),
            RefSection::Submodules => None,
        }
    }
}

/// The collapse and "show all" key of a remote's sub-group.
pub fn remote_key(remote: &str) -> String {
    format!("remote:{remote}")
}

/// A local branch as the snapshot has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalBranch {
    pub name: String,
    pub current: bool,
    pub tracking: Option<Tracking>,
}

/// The branches of one remote, without the `remote/` prefix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteBranches {
    pub remote: String,
    pub branches: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorktreeItem {
    pub path: String,
    pub name: String,
    /// The branch (or short commit) checked out there.
    pub branch: String,
    pub main: bool,
    pub current: bool,
    pub locked: bool,
    pub prunable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubmoduleItem {
    pub path: String,
    pub name: String,
    pub state: SubmoduleState,
}

/// Every list of the sidebar, unfiltered, in display order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RefLists {
    pub branches: Vec<LocalBranch>,
    pub remotes: Vec<RemoteBranches>,
    pub tags: Vec<String>,
    /// Stash messages, newest (`{0}`) first.
    pub stashes: Vec<String>,
    pub worktrees: Vec<WorktreeItem>,
    pub submodules: Vec<SubmoduleItem>,
}

fn worktree_branch(head: Option<&Head>) -> String {
    match head {
        Some(Head::Branch { name, .. } | Head::Unborn(name)) => name.0.clone(),
        Some(Head::Detached(oid)) => oid.as_hex()[..7.min(oid.as_hex().len())].to_owned(),
        None => String::new(),
    }
}

/// Reads the lists out of a snapshot: the current branch first then the
/// other branches by name, remotes by name with their branches by name
/// (`HEAD` left out), tags, stashes, worktrees and submodules as listed.
pub fn ref_lists(
    refs: &RefsSnapshot,
    head: &Head,
    stashes: &[StashEntry],
    advanced: &AdvancedSnapshot,
) -> RefLists {
    let current = match head {
        Head::Branch { name, .. } | Head::Unborn(name) => Some(name.0.as_str()),
        Head::Detached(_) => None,
    };
    let mut branches: Vec<LocalBranch> = Vec::new();
    let mut remotes: Vec<RemoteBranches> = Vec::new();
    for name in refs.refs.keys() {
        let full = name.0.as_str();
        if let Some(branch) = full.strip_prefix("refs/heads/") {
            let tracking = refs
                .upstreams
                .get(&invoke_core::BranchName(branch.to_owned()))
                .map(|upstream| upstream.tracking);
            branches.push(LocalBranch {
                name: branch.to_owned(),
                current: Some(branch) == current,
                tracking,
            });
        } else if let Some(rest) = full.strip_prefix("refs/remotes/")
            && let Some((remote, branch)) = rest.split_once('/')
            && branch != "HEAD"
        {
            match remotes.iter_mut().find(|group| group.remote == remote) {
                Some(group) => group.branches.push(branch.to_owned()),
                None => remotes.push(RemoteBranches {
                    remote: remote.to_owned(),
                    branches: vec![branch.to_owned()],
                }),
            }
        }
    }
    // An unborn branch has no ref yet but is still the current one.
    if let Some(name) = current
        && !branches.iter().any(|branch| branch.name == name)
    {
        branches.push(LocalBranch {
            name: name.to_owned(),
            current: true,
            tracking: None,
        });
    }
    branches.sort_by(|a, b| (!a.current, &a.name).cmp(&(!b.current, &b.name)));
    remotes.sort_by(|a, b| a.remote.cmp(&b.remote));
    for group in &mut remotes {
        group.branches.sort();
    }
    RefLists {
        branches,
        remotes,
        tags: refs.tags().into_iter().map(|tag| tag.name.0).collect(),
        stashes: stashes.iter().map(|entry| entry.message.clone()).collect(),
        worktrees: advanced
            .worktrees
            .iter()
            .map(|wt| WorktreeItem {
                path: wt.path.clone(),
                name: wt.name.clone(),
                branch: worktree_branch(wt.head.as_ref()),
                main: wt.is_main,
                current: wt.is_current,
                locked: wt.locked.is_some(),
                prunable: wt.prunable,
            })
            .collect(),
        submodules: advanced
            .submodules
            .iter()
            .map(|sub| SubmoduleItem {
                path: sub.path.0.clone(),
                name: sub.name.clone(),
                state: sub.state,
            })
            .collect(),
    }
}

/// `↑2`, `↓3`, `↑1 ↓3` or `gone`; nothing when the branch is level with its
/// upstream (`↑0 ↓0` is noise).
pub fn tracking_text(tracking: Tracking) -> Option<String> {
    match tracking {
        Tracking::Gone => Some("gone".to_owned()),
        Tracking::Apart {
            ahead: 0,
            behind: 0,
        } => None,
        Tracking::Apart { ahead, behind: 0 } => Some(format!("↑{ahead}")),
        Tracking::Apart { ahead: 0, behind } => Some(format!("↓{behind}")),
        Tracking::Apart { ahead, behind } => Some(format!("↑{ahead} ↓{behind}")),
    }
}

/// The pill of a submodule that needs attention; none for a clean one.
pub fn submodule_attention(state: SubmoduleState) -> Option<&'static str> {
    match state {
        SubmoduleState::Clean => None,
        SubmoduleState::Uninitialized => Some("uninit"),
        SubmoduleState::OutOfSync => Some("out of sync"),
        SubmoduleState::Dirty => Some("dirty"),
        SubmoduleState::MergeConflict => Some("conflict"),
    }
}

/// Where `needle` first occurs in `text`, ignoring case, as a byte range of
/// `text` (so it can be highlighted). Leading and trailing spaces of the
/// needle are ignored; an empty needle matches nothing.
pub fn match_range(text: &str, needle: &str) -> Option<Range<usize>> {
    let needle: Vec<char> = needle.trim().chars().flat_map(char::to_lowercase).collect();
    if needle.is_empty() {
        return None;
    }
    'start: for (start, _) in text.char_indices() {
        let mut matched = 0;
        for (offset, ch) in text[start..].char_indices() {
            for lower in ch.to_lowercase() {
                if matched == needle.len() || needle[matched] != lower {
                    continue 'start;
                }
                matched += 1;
            }
            if matched == needle.len() {
                return Some(start..start + offset + ch.len_utf8());
            }
        }
        // The text ran out before the needle did; later starts are shorter.
        return None;
    }
    None
}

fn hit(text: &str, needle: &str) -> bool {
    match_range(text, needle).is_some()
}

/// One row of the sidebar's list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SideRow {
    /// A section header: `count` is `14`, or `6 OF 14` while filtering.
    Header {
        section: RefSection,
        count: String,
        open: bool,
    },
    /// A remote's collapsible sub-group under REMOTES.
    RemoteGroup {
        remote: String,
        count: String,
        open: bool,
    },
    Local {
        name: String,
        current: bool,
        /// See [`tracking_text`].
        tracking: Option<String>,
        gone: bool,
    },
    /// A remote branch, `branch` without the `remote/` prefix.
    Remote {
        remote: String,
        branch: String,
    },
    Tag(String),
    /// A stash entry: its position (`{0}` is the newest) and message.
    Stash {
        index: usize,
        label: String,
    },
    Worktree(WorktreeItem),
    Submodule(SubmoduleItem),
    /// "Show N more" under a list cut at [`SHOW_MORE_LIMIT`].
    ShowMore {
        list: String,
        hidden: usize,
    },
    /// "Show less" under a list the user expanded.
    ShowLess {
        list: String,
    },
}

/// What a row is called in its tooltip, filter and highlight.
pub fn row_text(row: &SideRow) -> Option<&str> {
    match row {
        SideRow::Local { name, .. } | SideRow::Tag(name) => Some(name),
        SideRow::Remote { branch, .. } => Some(branch),
        SideRow::Stash { label, .. } => Some(label),
        SideRow::Worktree(wt) => Some(&wt.name),
        SideRow::Submodule(sub) => Some(&sub.path),
        SideRow::RemoteGroup { remote, .. } => Some(remote),
        SideRow::Header { .. } | SideRow::ShowMore { .. } | SideRow::ShowLess { .. } => None,
    }
}

/// A stable key for a row (selection, open menu, focus), unique in a list.
pub fn row_key(row: &SideRow) -> String {
    match row {
        SideRow::Header { section, .. } => format!("h:{}", section.title()),
        SideRow::RemoteGroup { remote, .. } => format!("g:{remote}"),
        SideRow::Local { name, .. } => format!("b:{name}"),
        SideRow::Remote { remote, branch } => format!("r:{remote}/{branch}"),
        SideRow::Tag(name) => format!("t:{name}"),
        SideRow::Stash { index, .. } => format!("s:{index}"),
        SideRow::Worktree(wt) => format!("w:{}", wt.path),
        SideRow::Submodule(sub) => format!("m:{}", sub.path),
        SideRow::ShowMore { list, .. } | SideRow::ShowLess { list } => format!("more:{list}"),
    }
}

/// Cuts `items` at [`SHOW_MORE_LIMIT`] with a "Show N more" row unless the
/// list is expanded (then a "Show less" row follows) or a filter is active.
fn limited(
    items: Vec<SideRow>,
    list: &str,
    filtering: bool,
    expanded: &HashSet<String>,
) -> Vec<SideRow> {
    if filtering || items.len() <= SHOW_MORE_LIMIT {
        return items;
    }
    let mut items = items;
    if expanded.contains(list) {
        items.push(SideRow::ShowLess {
            list: list.to_owned(),
        });
    } else {
        let hidden = items.len() - SHOW_MORE_LIMIT;
        items.truncate(SHOW_MORE_LIMIT);
        items.push(SideRow::ShowMore {
            list: list.to_owned(),
            hidden,
        });
    }
    items
}

fn count_text(shown: usize, total: usize, filtering: bool) -> String {
    if filtering {
        format!("{shown} OF {total}")
    } else {
        total.to_string()
    }
}

/// The rows to draw. A section without entries (or, while filtering,
/// without matches) is left out. While `query` is not blank every section
/// and remote with a match is open and no list is cut short; otherwise a
/// section or remote whose key is in `collapsed` shows only its header, and
/// BRANCHES and each remote are cut at [`SHOW_MORE_LIMIT`] unless their key
/// is in `expanded`.
pub fn visible_rows(
    lists: &RefLists,
    query: &str,
    collapsed: &HashSet<String>,
    expanded: &HashSet<String>,
) -> Vec<SideRow> {
    let needle = query.trim();
    let filtering = !needle.is_empty();
    let keep = |text: &str| !filtering || hit(text, needle);
    let open = |key: &str| filtering || !collapsed.contains(key);
    let mut out = Vec::new();
    let section = |out: &mut Vec<SideRow>, section: RefSection, items: Vec<SideRow>, total| {
        if items.is_empty() {
            return;
        }
        let is_open = open(section.title());
        out.push(SideRow::Header {
            section,
            count: count_text(items.len(), total, filtering),
            open: is_open,
        });
        if is_open {
            out.extend(items);
        }
    };

    let branches: Vec<SideRow> = lists
        .branches
        .iter()
        .filter(|branch| keep(&branch.name))
        .map(|branch| SideRow::Local {
            name: branch.name.clone(),
            current: branch.current,
            tracking: branch.tracking.and_then(tracking_text),
            gone: branch.tracking == Some(Tracking::Gone),
        })
        .collect();
    if !branches.is_empty() {
        let shown = branches.len();
        let title = RefSection::Branches.title();
        let rows = limited(branches, title, filtering, expanded);
        let is_open = open(title);
        out.push(SideRow::Header {
            section: RefSection::Branches,
            count: count_text(shown, lists.branches.len(), filtering),
            open: is_open,
        });
        if is_open {
            out.extend(rows);
        }
    }

    let mut remote_rows = Vec::new();
    let mut remote_shown = 0;
    for group in &lists.remotes {
        let full = |branch: &str| format!("{}/{branch}", group.remote);
        let items: Vec<SideRow> = group
            .branches
            .iter()
            .filter(|branch| keep(branch) || keep(&full(branch)))
            .map(|branch| SideRow::Remote {
                remote: group.remote.clone(),
                branch: branch.clone(),
            })
            .collect();
        if items.is_empty() {
            continue;
        }
        remote_shown += items.len();
        let key = remote_key(&group.remote);
        let is_open = open(&key);
        remote_rows.push(SideRow::RemoteGroup {
            remote: group.remote.clone(),
            count: count_text(items.len(), group.branches.len(), filtering),
            open: is_open,
        });
        if is_open {
            remote_rows.extend(limited(items, &key, filtering, expanded));
        }
    }
    if remote_shown > 0 {
        let total = lists.remotes.iter().map(|g| g.branches.len()).sum();
        let is_open = open(RefSection::Remotes.title());
        out.push(SideRow::Header {
            section: RefSection::Remotes,
            count: count_text(remote_shown, total, filtering),
            open: is_open,
        });
        if is_open {
            out.extend(remote_rows);
        }
    }

    let tags = lists
        .tags
        .iter()
        .filter(|tag| keep(tag))
        .map(|tag| SideRow::Tag(tag.clone()))
        .collect();
    section(&mut out, RefSection::Tags, tags, lists.tags.len());
    let stashes = lists
        .stashes
        .iter()
        .enumerate()
        .filter(|(_, label)| keep(label))
        .map(|(index, label)| SideRow::Stash {
            index,
            label: label.clone(),
        })
        .collect();
    section(&mut out, RefSection::Stashes, stashes, lists.stashes.len());
    let worktrees = lists
        .worktrees
        .iter()
        .filter(|wt| keep(&wt.name) || keep(&wt.branch))
        .map(|wt| SideRow::Worktree(wt.clone()))
        .collect();
    section(
        &mut out,
        RefSection::Worktrees,
        worktrees,
        lists.worktrees.len(),
    );
    let submodules = lists
        .submodules
        .iter()
        .filter(|sub| keep(&sub.path) || keep(&sub.name))
        .map(|sub| SideRow::Submodule(sub.clone()))
        .collect();
    section(
        &mut out,
        RefSection::Submodules,
        submodules,
        lists.submodules.len(),
    );
    out
}

/// What the user asked for in the sidebar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SideAction {
    /// Make the local branch the checked-out one.
    Switch(String),
    Rename(String),
    Delete(String),
    /// Create a local branch from the remote branch (`origin/main`) and
    /// switch to it.
    CheckOutRemote(String),
    /// Open the new-branch form starting at the commit of this full ref
    /// (`refs/heads/main`, `refs/remotes/origin/main`, `refs/tags/v1`).
    NewBranchFrom(String),
    /// Put this text (a ref name or a path) on the clipboard.
    CopyName(String),
    ManageTag(String),
    /// B7: merge the full ref (`refs/heads/x`, `refs/remotes/o/x`) into the
    /// checked-out branch, or rebase the checked-out branch onto it.
    MergeInto(String),
    RebaseOnto(String),
    /// B7: delete this remote branch (`origin/x`) on its remote.
    DeleteRemoteBranch(String),
    /// B7: read-only preview of the stash entry at this position.
    StashPreview(usize),
    /// Apply, pop or drop the stash entry at this position.
    StashApply(usize),
    StashPop(usize),
    StashDrop(usize),
    /// Open a linked/main worktree in its own tab, or remove a linked one.
    WorktreeOpen(String),
    WorktreeRemove(String),
    /// Update (`--init --recursive`) or sync (`--recursive`) a submodule.
    SubmoduleUpdate(Option<String>),
    SubmoduleSync(Option<String>),
    /// Collapse or expand a section (its title) or a remote ([`remote_key`]).
    ToggleSection(String),
    /// Show all rows of a list cut at [`SHOW_MORE_LIMIT`], or cut it again.
    ToggleShowAll(String),
    /// The `+` on a section header.
    SectionAction(RefSection),
}

/// One entry of a row's context menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuEntry {
    Item(MenuCommand),
    Divider,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuCommand {
    pub label: &'static str,
    pub icon: IconName,
    /// A key that really does this on the focused row.
    pub hint: Option<&'static str>,
    pub danger: bool,
    pub disabled: bool,
    pub action: SideAction,
}

fn item(label: &'static str, icon: IconName, action: SideAction) -> MenuCommand {
    MenuCommand {
        label,
        icon,
        hint: None,
        danger: false,
        disabled: false,
        action,
    }
}

impl MenuCommand {
    fn hint(mut self, hint: &'static str) -> Self {
        self.hint = Some(hint);
        self
    }

    fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// The context menu of a row (the `···` button and right click): the
/// primary action first (Enter), destructive items last after a divider.
pub fn row_menu(row: &SideRow) -> Vec<MenuEntry> {
    use MenuEntry::{Divider, Item};
    match row {
        SideRow::Local { name, current, .. } => vec![
            Item(
                item(
                    "Switch to branch",
                    IconName::Switch,
                    SideAction::Switch(name.clone()),
                )
                .hint("Enter")
                .disabled(*current),
            ),
            Item(item(
                "New branch from here",
                IconName::Branch,
                SideAction::NewBranchFrom(format!("refs/heads/{name}")),
            )),
            Item(
                item(
                    "Merge into current branch…",
                    IconName::Branch,
                    SideAction::MergeInto(format!("refs/heads/{name}")),
                )
                .disabled(*current),
            ),
            Item(
                item(
                    "Rebase current onto this branch…",
                    IconName::Rebase,
                    SideAction::RebaseOnto(format!("refs/heads/{name}")),
                )
                .disabled(*current),
            ),
            Item(
                item(
                    "Rename…",
                    IconName::Pencil,
                    SideAction::Rename(name.clone()),
                )
                .hint("F2"),
            ),
            Item(
                item(
                    "Copy name",
                    IconName::Copy,
                    SideAction::CopyName(name.clone()),
                )
                .hint("Ctrl C"),
            ),
            Divider,
            Item(
                item(
                    "Delete branch…",
                    IconName::Trash,
                    SideAction::Delete(name.clone()),
                )
                .hint("Del")
                .danger()
                .disabled(*current),
            ),
        ],
        SideRow::Remote { remote, branch } => {
            let full = format!("{remote}/{branch}");
            vec![
                Item(
                    item(
                        "Check out",
                        IconName::Switch,
                        SideAction::CheckOutRemote(full.clone()),
                    )
                    .hint("Enter"),
                ),
                Item(item(
                    "New branch from here",
                    IconName::Branch,
                    SideAction::NewBranchFrom(format!("refs/remotes/{full}")),
                )),
                Item(item(
                    "Merge into current branch…",
                    IconName::Branch,
                    SideAction::MergeInto(format!("refs/remotes/{full}")),
                )),
                Item(item(
                    "Rebase current onto this branch…",
                    IconName::Rebase,
                    SideAction::RebaseOnto(format!("refs/remotes/{full}")),
                )),
                Item(
                    item(
                        "Copy name",
                        IconName::Copy,
                        SideAction::CopyName(full.clone()),
                    )
                    .hint("Ctrl C"),
                ),
                Divider,
                Item(
                    item(
                        "Delete remote branch…",
                        IconName::Trash,
                        SideAction::DeleteRemoteBranch(full),
                    )
                    .danger(),
                ),
            ]
        }
        SideRow::Tag(name) => vec![
            Item(
                item(
                    "Manage tag…",
                    IconName::Tag,
                    SideAction::ManageTag(name.clone()),
                )
                .hint("Enter"),
            ),
            Item(item(
                "New branch from here",
                IconName::Branch,
                SideAction::NewBranchFrom(format!("refs/tags/{name}")),
            )),
            Item(
                item(
                    "Copy name",
                    IconName::Copy,
                    SideAction::CopyName(name.clone()),
                )
                .hint("Ctrl C"),
            ),
        ],
        SideRow::Stash { index, .. } => vec![
            Item(
                item(
                    "Preview changes",
                    IconName::Changes,
                    SideAction::StashPreview(*index),
                )
                .hint("Enter"),
            ),
            Item(item(
                "Apply stash",
                IconName::Stash,
                SideAction::StashApply(*index),
            )),
            Item(item(
                "Pop stash",
                IconName::Pull,
                SideAction::StashPop(*index),
            )),
            Divider,
            Item(
                item(
                    "Drop stash…",
                    IconName::Trash,
                    SideAction::StashDrop(*index),
                )
                .hint("Del")
                .danger(),
            ),
        ],
        SideRow::Worktree(wt) => {
            let can_open = !wt.current && !wt.prunable;
            let can_remove = !wt.main && !wt.current;
            vec![
                Item(
                    item(
                        "Open in new tab",
                        IconName::Worktree,
                        SideAction::WorktreeOpen(wt.path.clone()),
                    )
                    .hint("Enter")
                    .disabled(!can_open),
                ),
                Item(
                    item(
                        "Copy path",
                        IconName::Copy,
                        SideAction::CopyName(wt.path.clone()),
                    )
                    .hint("Ctrl C"),
                ),
                Divider,
                Item(
                    item(
                        "Remove worktree…",
                        IconName::Trash,
                        SideAction::WorktreeRemove(wt.path.clone()),
                    )
                    .hint("Del")
                    .danger()
                    .disabled(!can_remove),
                ),
            ]
        }
        SideRow::Submodule(sub) => vec![
            Item(
                item(
                    "Update submodule",
                    IconName::Refresh,
                    SideAction::SubmoduleUpdate(Some(sub.path.clone())),
                )
                .hint("Enter"),
            ),
            Item(item(
                "Sync submodule URL",
                IconName::Fetch,
                SideAction::SubmoduleSync(Some(sub.path.clone())),
            )),
            Item(
                item(
                    "Copy path",
                    IconName::Copy,
                    SideAction::CopyName(sub.path.clone()),
                )
                .hint("Ctrl C"),
            ),
        ],
        SideRow::Header { .. }
        | SideRow::RemoteGroup { .. }
        | SideRow::ShowMore { .. }
        | SideRow::ShowLess { .. } => Vec::new(),
    }
}

/// What a key does on a focused row, by the hint its menu shows: the hints
/// are never promises the keyboard does not keep. `key` is a GPUI key name
/// (`enter`, `f2`, `delete`, `c`) and `ctrl` whether Control is held.
pub fn row_shortcut(row: &SideRow, key: &str, ctrl: bool) -> Option<SideAction> {
    let hint = match (key, ctrl) {
        ("enter", false) => "Enter",
        ("f2", false) => "F2",
        ("delete", false) => "Del",
        ("c", true) => "Ctrl C",
        _ => return None,
    };
    row_menu(row).into_iter().find_map(|entry| match entry {
        MenuEntry::Item(cmd) if cmd.hint == Some(hint) && !cmd.disabled => Some(cmd.action),
        _ => None,
    })
}

/// The action of a double click or Enter on a row.
pub fn primary_action(row: &SideRow) -> Option<SideAction> {
    match row {
        SideRow::Header { section, .. } => {
            Some(SideAction::ToggleSection(section.title().to_owned()))
        }
        SideRow::RemoteGroup { remote, .. } => Some(SideAction::ToggleSection(remote_key(remote))),
        SideRow::ShowMore { list, .. } | SideRow::ShowLess { list } => {
            Some(SideAction::ToggleShowAll(list.clone()))
        }
        _ => row_shortcut(row, "enter", false),
    }
}

/// The text of a row's tooltip: the full name, plus tracking or the branch
/// checked out in a worktree.
pub fn row_tooltip(row: &SideRow) -> Option<String> {
    match row {
        SideRow::Local {
            name,
            tracking: Some(tracking),
            ..
        } => Some(format!("{name} · {tracking}")),
        SideRow::Remote { remote, branch } => Some(format!("{remote}/{branch}")),
        SideRow::Stash { index, label } => Some(format!("{label} · stash@{{{index}}}")),
        SideRow::Worktree(wt) if !wt.branch.is_empty() => {
            Some(format!("{} · {}", wt.path, wt.branch))
        }
        SideRow::Worktree(wt) => Some(wt.path.clone()),
        SideRow::Submodule(sub) if sub.name != sub.path => {
            Some(format!("{} ({})", sub.path, sub.name))
        }
        _ => row_text(row).map(str::to_owned),
    }
}

type OnAction = Rc<dyn Fn(SideAction, &mut Window, &mut App)>;

/// The open context menu: whose row, and where the pointer was (none when
/// opened from the keyboard: it then drops below the row).
#[derive(Clone, Debug, PartialEq)]
struct OpenMenu {
    key: String,
    at: Option<Point<Pixels>>,
}

/// The width of a row context menu.
const MENU_W: f32 = SIDEBAR - SPACE_4;
/// The left padding of a row's content, and the extra indent of a branch
/// row under a remote.
const ROW_PAD: f32 = SPACE_2;
const NESTED_INDENT: f32 = SPACE_6;
/// The tooltip delay for full names (the mockup's 500 ms).
const TOOLTIP_DELAY: Duration = Duration::from_millis(500);

#[derive(IntoElement)]
pub struct Sidebar {
    rows: Rc<[SideRow]>,
    query: SharedString,
    on_action: OnAction,
}

impl Sidebar {
    pub fn new(
        rows: Vec<SideRow>,
        on_action: impl Fn(SideAction, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            rows: rows.into(),
            query: SharedString::default(),
            on_action: Rc::new(on_action),
        }
    }

    /// The filter text, to highlight what matched.
    pub fn query(mut self, query: impl Into<SharedString>) -> Self {
        self.query = query.into();
        self
    }
}

/// What the shared row painter needs to know about one row.
struct RowLook {
    icon: IconName,
    icon_color: Option<Rgba>,
    text: String,
    strong: bool,
    indent: f32,
    /// Faint text at the right end, swapped for `···` on hover.
    meta: Option<(String, Rgba)>,
    /// Pills and icons that stay visible on hover.
    badges: Vec<gpui::AnyElement>,
}

struct Ctx {
    on_action: OnAction,
    menu: Entity<Option<OpenMenu>>,
    selected: Entity<Option<String>>,
    query: SharedString,
}

fn context_menu(
    key: &str,
    entries: Vec<MenuEntry>,
    at: Option<Point<Pixels>>,
    ctx: &Ctx,
    cx: &App,
) -> impl IntoElement {
    let close = ctx.menu.clone();
    let key_close = ctx.menu.clone();
    let mut surface = menu_surface(
        ElementId::Name(format!("side-menu:{key}").into()),
        MENU_W,
        cx,
    )
    .on_mouse_down_out(move |_, _, cx| {
        // Swallow the press so the `···` that opened this does not reopen it.
        cx.stop_propagation();
        close.update(cx, |menu, cx| {
            *menu = None;
            cx.notify();
        });
    })
    .on_key_down(move |event: &KeyDownEvent, _, cx| {
        if event.keystroke.key == "escape" {
            cx.stop_propagation();
            key_close.update(cx, |menu, cx| {
                *menu = None;
                cx.notify();
            });
        }
    });
    for (at_index, entry) in entries.into_iter().enumerate() {
        surface = match entry {
            MenuEntry::Divider => {
                surface.child(div().py(px(SPACE_1 / 2.0)).child(Divider::horizontal()))
            }
            MenuEntry::Item(cmd) => {
                let on_action = ctx.on_action.clone();
                let menu = ctx.menu.clone();
                let action = cmd.action.clone();
                let mut row = MenuItem::new(
                    ElementId::Name(format!("side-menu:{key}:{at_index}").into()),
                    cmd.icon,
                    cmd.label,
                )
                .disabled(cmd.disabled)
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    menu.update(cx, |menu, cx| {
                        *menu = None;
                        cx.notify();
                    });
                    on_action(action.clone(), window, cx);
                });
                if let Some(hint) = cmd.hint {
                    row = row.shortcut(hint);
                }
                if cmd.danger {
                    row = row.danger();
                }
                surface.child(row)
            }
        };
    }
    let place = match at {
        Some(point) => anchored()
            .position(point)
            .snap_to_window_with_margin(menu_window_margin()),
        None => anchored().snap_to_window_with_margin(menu_window_margin()),
    };
    div()
        .absolute()
        .left(px(0.))
        .top(px(ROW_LIST))
        .child(deferred(place.child(surface)).with_priority(1))
}

/// The name, with the filter's match on an `accent-soft` background.
fn highlighted(text: &str, query: &str, cx: &App) -> StyledText {
    let p = cx.palette();
    let styled = StyledText::new(text.to_owned());
    match match_range(text, query) {
        Some(range) => styled.with_highlights([(
            range,
            HighlightStyle {
                background_color: Some(hsla(p.accent_soft)),
                color: Some(hsla(p.ink)),
                ..Default::default()
            },
        )]),
        None => styled,
    }
}

/// A selectable ref row: icon, name, meta or `···` on hover, a context menu
/// on `···` and right click, keyboard shortcuts while focused.
fn ref_row(
    row: &SideRow,
    look: RowLook,
    ctx: &Ctx,
    window: &mut Window,
    cx: &mut App,
) -> gpui::AnyElement {
    let p = cx.palette();
    let ring = focus::ring_color(cx);
    let key = row_key(row);
    let id = ElementId::Name(format!("side:{key}").into());
    let handle = focus::handle(&id, window, cx);
    let selected = ctx.selected.read(cx).as_deref() == Some(key.as_str());
    let open_at = ctx
        .menu
        .read(cx)
        .as_ref()
        .filter(|menu| menu.key == key)
        .map(|menu| menu.at);
    let hover = hsla(p.bg_hover);
    let ink = hsla(p.ink);

    let mut el = div()
        .id(id)
        .track_focus(&handle)
        .tab_stop(true)
        .group("side-row")
        .relative()
        .w_full()
        .flex()
        .items_center()
        .gap(px(SPACE_2))
        .h(px(ROW_LIST))
        .pl(px(ROW_PAD + look.indent))
        .pr(px(SPACE_1))
        .rounded(px(RADIUS_MD))
        .text_style(&TEXT_BODY, cx)
        .text_color(hsla(p.ink_muted))
        .cursor_pointer()
        .hover(move |style| style.bg(hover).text_color(ink))
        .focus_visible(move |style| focus::inset_ring(style, ring));
    if selected {
        el = el.bg(hsla(p.bg_raised)).text_color(ink);
    } else if open_at.is_some() {
        el = el.bg(hover).text_color(ink);
    }

    // Single click selects; double click and Enter run the primary action.
    let primary = primary_action(row);
    let (on_click_action, click_selected, click_key) =
        (ctx.on_action.clone(), ctx.selected.clone(), key.clone());
    el = el.on_click(move |event, window, cx| {
        if !event.standard_click() {
            return;
        }
        click_selected.update(cx, |slot, cx| {
            *slot = Some(click_key.clone());
            cx.notify();
        });
        if (event.is_keyboard() || event.click_count() >= 2)
            && let Some(action) = primary.clone()
        {
            on_click_action(action, window, cx);
        }
    });
    let (right_menu, right_selected, right_key) =
        (ctx.menu.clone(), ctx.selected.clone(), key.clone());
    el = el.on_mouse_down(MouseButton::Right, move |event: &MouseDownEvent, _, cx| {
        cx.stop_propagation();
        right_selected.update(cx, |slot, _| *slot = Some(right_key.clone()));
        right_menu.update(cx, |menu, cx| {
            *menu = Some(OpenMenu {
                key: right_key.clone(),
                at: Some(event.position),
            });
            cx.notify();
        });
    });
    // F2 / Del / Ctrl+C (and Shift+F10 for the menu), only while this row
    // itself has focus: never from a menu item or a text field.
    let (key_row, key_action, key_menu, key_key, key_handle) = (
        row.clone(),
        ctx.on_action.clone(),
        ctx.menu.clone(),
        key.clone(),
        handle.clone(),
    );
    el = el.on_key_down(move |event: &KeyDownEvent, window, cx| {
        if !key_handle.is_focused(window) {
            return;
        }
        let stroke = &event.keystroke;
        let mods = stroke.modifiers;
        if stroke.key == "f10" && mods.shift && !mods.control && !mods.alt {
            cx.stop_propagation();
            key_menu.update(cx, |menu, cx| {
                *menu = Some(OpenMenu {
                    key: key_key.clone(),
                    at: None,
                });
                cx.notify();
            });
            return;
        }
        if stroke.key == "enter" || mods.alt || mods.shift || mods.platform {
            return; // Enter arrives as a keyboard click.
        }
        if let Some(action) = row_shortcut(&key_row, &stroke.key, mods.control) {
            cx.stop_propagation();
            key_action(action, window, cx);
        }
    });

    el = el.child(
        Icon::new(look.icon)
            .small()
            .color(look.icon_color.unwrap_or(p.ink_faint)),
    );
    let tooltip = row_tooltip(row).map(SharedString::from);
    let mut name = div()
        .id(ElementId::Name(format!("side-name:{key}").into()))
        .flex_1()
        .min_w(px(0.))
        .truncate()
        .child(highlighted(&look.text, &ctx.query, cx));
    if look.strong {
        name = name.text_style(&TEXT_BODY_MEDIUM, cx).text_color(ink);
    }
    if let Some(text) = tooltip {
        name = name
            .tooltip(move |_, cx| text_tooltip(text.clone(), cx))
            .tooltip_show_delay(TOOLTIP_DELAY);
    }
    el = el.child(name).children(look.badges);

    // Hover swaps the meta text for `···` with opacity only. Toggling
    // `display` from a hover style panics in GPUI ("must call prepaint
    // before paint"): hover can change between prepaint and paint, and a
    // child skipped while hidden would then be painted.
    let has_menu = !row_menu(row).is_empty();
    let mut meta = look
        .meta
        .filter(|_| open_at.is_none())
        .map(|(text, color)| {
            let meta = div()
                .flex_none()
                .text_style(&TEXT_SMALL, cx)
                .text_color(hsla(color))
                .child(text);
            if has_menu {
                meta.group_hover("side-row", |style| style.opacity(0.))
            } else {
                meta
            }
        });
    if !has_menu {
        el = el.children(meta.take());
    }
    if has_menu {
        let raised = hsla(p.bg_raised);
        let (more_menu, more_key) = (ctx.menu.clone(), key.clone());
        let mut more = div()
            .id(ElementId::Name(format!("side-more:{key}").into()))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(ROW_DIFF))
            .rounded(px(RADIUS_SM))
            .cursor_pointer()
            .hover(move |style| style.bg(raised))
            .on_click(move |event, _, cx| {
                cx.stop_propagation();
                more_menu.update(cx, |menu, cx| {
                    *menu = Some(OpenMenu {
                        key: more_key.clone(),
                        at: Some(event.position()),
                    });
                    cx.notify();
                });
            })
            .child(Icon::new(IconName::More).small().color(p.ink_muted));
        if open_at.is_some() {
            more = more.bg(raised);
        } else {
            more = more
                .opacity(0.)
                .group_hover("side-row", |style| style.opacity(1.));
        }
        // One trailing slot: the meta text in flow, `···` laid over its
        // right end, so neither changes the row's layout on hover.
        el = el.child(
            div()
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_end()
                .h_full()
                .min_w(px(ROW_DIFF))
                .children(meta.take())
                .child(
                    div()
                        .absolute()
                        .top(px(0.))
                        .bottom(px(0.))
                        .right(px(0.))
                        .flex()
                        .items_center()
                        .child(more),
                ),
        );
    }
    if let Some(at) = open_at {
        el = el.child(context_menu(&key, row_menu(row), at, ctx, cx));
    }
    el.into_any_element()
}

/// A section header or a remote's sub-group: chevron, name, faint count,
/// and a `+` on hover where the section can create something.
fn group_row(row: &SideRow, ctx: &Ctx, window: &mut Window, cx: &mut App) -> gpui::AnyElement {
    let p = cx.palette();
    let ring = focus::ring_color(cx);
    let key = row_key(row);
    let id = ElementId::Name(format!("side:{key}").into());
    let handle = focus::handle(&id, window, cx);
    let hover = hsla(p.bg_hover);
    let muted = hsla(p.ink_muted);
    let (open, count) = match row {
        SideRow::Header { open, count, .. } | SideRow::RemoteGroup { open, count, .. } => {
            (*open, count.clone())
        }
        _ => (false, String::new()),
    };
    let toggle = primary_action(row);
    let on_action = ctx.on_action.clone();
    let mut el = div()
        .id(id)
        .track_focus(&handle)
        .tab_stop(true)
        .group("side-header")
        .w_full()
        .flex()
        .items_center()
        .gap(px(SPACE_1))
        .h(px(ROW_LIST))
        .rounded(px(RADIUS_MD))
        .cursor_pointer()
        .focus_visible(move |style| focus::inset_ring(style, ring))
        .on_click(move |event, window, cx| {
            if event.standard_click()
                && let Some(action) = toggle.clone()
            {
                on_action(action, window, cx);
            }
        })
        .child(
            Icon::new(if open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            })
            .small()
            .color(p.ink_faint),
        );
    match row {
        SideRow::Header { section, .. } => {
            el = el
                .pl(px(SPACE_1 + RADIUS_SM / 2.0))
                .pr(px(SPACE_1))
                .text_style(&TEXT_LABEL, cx)
                .text_color(hsla(p.ink_faint))
                .hover(move |style| style.text_color(muted))
                .child(div().flex_none().child(section.title()))
                .child(
                    div()
                        .flex_none()
                        .pl(px(SPACE_1))
                        .font_weight(gpui::FontWeight(400.0))
                        .child(count),
                )
                .child(div().flex_1());
            if let Some(label) = section.create_label() {
                let (on_action, section) = (ctx.on_action.clone(), *section);
                let raised = hsla(p.bg_raised);
                el = el.child(
                    div()
                        .id(ElementId::Name(
                            format!("side-add:{}", section.title()).into(),
                        ))
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(ROW_DIFF))
                        .rounded(px(RADIUS_SM))
                        .opacity(0.)
                        .group_hover("side-header", |style| style.opacity(1.))
                        .hover(move |style| style.bg(raised))
                        .tooltip(move |_, cx| text_tooltip(label.into(), cx))
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            on_action(SideAction::SectionAction(section), window, cx);
                        })
                        .child(Icon::new(IconName::Plus).small().color(p.ink_muted)),
                );
            }
        }
        SideRow::RemoteGroup { remote, .. } => {
            let ink = hsla(p.ink);
            el = el
                .pl(px(ROW_PAD))
                .pr(px(SPACE_2))
                .gap(px(SPACE_2))
                .text_style(&TEXT_BODY, cx)
                .text_color(muted)
                .hover(move |style| style.bg(hover).text_color(ink))
                .child(Icon::new(IconName::Cloud).small().color(p.ink_faint))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .child(highlighted(remote, &ctx.query, cx)),
                )
                .child(
                    div()
                        .flex_none()
                        .text_style(&TEXT_SMALL, cx)
                        .text_color(hsla(p.ink_faint))
                        .child(count),
                );
        }
        _ => {}
    }
    el.into_any_element()
}

/// "Show N more" / "Show less", in faint text aligned with the names above.
fn more_row(
    row: &SideRow,
    indent: f32,
    ctx: &Ctx,
    window: &mut Window,
    cx: &mut App,
) -> gpui::AnyElement {
    let p = cx.palette();
    let ring = focus::ring_color(cx);
    let key = row_key(row);
    let id = ElementId::Name(format!("side:{key}").into());
    let handle = focus::handle(&id, window, cx);
    let label = match row {
        SideRow::ShowMore { hidden, .. } => format!("Show {hidden} more"),
        _ => "Show less".to_owned(),
    };
    let action = primary_action(row);
    let on_action = ctx.on_action.clone();
    let (hover, muted) = (hsla(p.bg_hover), hsla(p.ink_muted));
    div()
        .id(id)
        .track_focus(&handle)
        .tab_stop(true)
        .flex()
        .w_full()
        .items_center()
        .h(px(ROW_LIST))
        .pl(px(ROW_PAD
            + indent
            + crate::components::ICON_SIZE_SM
            + SPACE_2))
        .pr(px(ROW_PAD))
        .rounded(px(RADIUS_MD))
        .text_style(&TEXT_SMALL, cx)
        .text_color(hsla(p.ink_faint))
        .cursor_pointer()
        .hover(move |style| style.bg(hover).text_color(muted))
        .focus_visible(move |style| focus::inset_ring(style, ring))
        .on_click(move |event, window, cx| {
            if event.standard_click()
                && let Some(action) = action.clone()
            {
                on_action(action, window, cx);
            }
        })
        .child(label)
        .into_any_element()
}

fn render_row(row: &SideRow, ctx: &Ctx, window: &mut Window, cx: &mut App) -> gpui::AnyElement {
    let p = cx.palette();
    match row {
        SideRow::Header { .. } | SideRow::RemoteGroup { .. } => group_row(row, ctx, window, cx),
        SideRow::ShowMore { list, .. } | SideRow::ShowLess { list } => {
            let indent = if list.starts_with("remote:") {
                NESTED_INDENT
            } else {
                0.
            };
            more_row(row, indent, ctx, window, cx)
        }
        SideRow::Local {
            name,
            current,
            tracking,
            gone,
        } => ref_row(
            row,
            RowLook {
                icon: if *current {
                    IconName::Head
                } else {
                    IconName::Branch
                },
                icon_color: current.then_some(p.accent),
                text: name.clone(),
                strong: *current,
                indent: 0.,
                meta: tracking
                    .clone()
                    .map(|text| (text, if *gone { p.warning } else { p.ink_faint })),
                badges: Vec::new(),
            },
            ctx,
            window,
            cx,
        ),
        SideRow::Remote { branch, .. } => ref_row(
            row,
            RowLook {
                icon: IconName::Branch,
                icon_color: None,
                text: branch.clone(),
                strong: false,
                indent: NESTED_INDENT,
                meta: None,
                badges: Vec::new(),
            },
            ctx,
            window,
            cx,
        ),
        SideRow::Tag(name) => ref_row(
            row,
            RowLook {
                icon: IconName::Tag,
                icon_color: None,
                text: name.clone(),
                strong: false,
                indent: 0.,
                meta: None,
                badges: Vec::new(),
            },
            ctx,
            window,
            cx,
        ),
        SideRow::Stash { index, label } => ref_row(
            row,
            RowLook {
                icon: IconName::Stash,
                icon_color: None,
                text: label.clone(),
                strong: false,
                indent: 0.,
                meta: Some((format!("{{{index}}}"), p.ink_faint)),
                badges: Vec::new(),
            },
            ctx,
            window,
            cx,
        ),
        SideRow::Worktree(wt) => {
            let mut badges = Vec::new();
            if wt.locked {
                badges.push(
                    Icon::new(IconName::Lock)
                        .small()
                        .color(p.ink_faint)
                        .into_any_element(),
                );
            }
            if wt.current {
                badges.push(
                    Pill::new("current")
                        .tone(PillTone::Accent)
                        .compact()
                        .into_any_element(),
                );
            }
            ref_row(
                row,
                RowLook {
                    icon: IconName::Worktree,
                    icon_color: None,
                    text: wt.name.clone(),
                    strong: false,
                    indent: 0.,
                    meta: wt.prunable.then(|| ("missing".to_owned(), p.warning)),
                    badges,
                },
                ctx,
                window,
                cx,
            )
        }
        SideRow::Submodule(sub) => ref_row(
            row,
            RowLook {
                icon: IconName::Cube,
                icon_color: None,
                text: sub.path.clone(),
                strong: false,
                indent: 0.,
                meta: None,
                badges: submodule_attention(sub.state)
                    .map(|text| {
                        Pill::new(text)
                            .tone(PillTone::Warning)
                            .compact()
                            .into_any_element()
                    })
                    .into_iter()
                    .collect(),
            },
            ctx,
            window,
            cx,
        ),
    }
}

impl RenderOnce for Sidebar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scroll = window
            .use_keyed_state("sidebar-scroll", cx, |_, _| UniformListScrollHandle::new())
            .read(cx)
            .clone();
        let menu = window.use_keyed_state("sidebar-open-menu", cx, |_, _| None::<OpenMenu>);
        let selected = window.use_keyed_state("sidebar-selected-row", cx, |_, _| None::<String>);
        let count = self.rows.len();
        let rows = self.rows.clone();
        let ctx = Rc::new(Ctx {
            on_action: self.on_action,
            menu,
            selected,
            query: self.query,
        });
        let list = uniform_list("sidebar", count, move |range, window, cx| {
            range
                .map(|index| render_row(&rows[index], &ctx, window, cx))
                .collect()
        })
        .track_scroll(&scroll)
        .flex_1()
        .h_full();
        div()
            .flex()
            .flex_1()
            .min_h(px(0.))
            .px(px(SPACE_2))
            .child(list)
            .child(Scrollbar::new("sidebar-scrollbar", scroll, count, ROW_LIST))
    }
}

#[cfg(test)]
mod tests {
    use invoke_core::{
        BranchName, Oid, RefName, RepoPath, SubmoduleEntry, Upstream, WorktreeEntry,
    };

    use super::*;

    fn oid(c: char) -> Oid {
        Oid::from_hex(&c.to_string().repeat(40)).unwrap()
    }

    fn refs(names: &[&str]) -> RefsSnapshot {
        let mut snapshot = RefsSnapshot::default();
        for name in names {
            snapshot.refs.insert(RefName((*name).to_owned()), oid('a'));
        }
        snapshot
    }

    fn head(name: &str) -> Head {
        Head::Branch {
            name: BranchName(name.into()),
            oid: oid('a'),
        }
    }

    fn none() -> HashSet<String> {
        HashSet::new()
    }

    fn set(keys: &[&str]) -> HashSet<String> {
        keys.iter().map(|k| (*k).to_owned()).collect()
    }

    fn texts(rows: &[SideRow]) -> Vec<String> {
        rows.iter()
            .map(|row| match row {
                SideRow::Header {
                    section,
                    count,
                    open,
                } => {
                    format!(
                        "# {} {count}{}",
                        section.title(),
                        if *open { "" } else { " +" }
                    )
                }
                SideRow::RemoteGroup {
                    remote,
                    count,
                    open,
                } => {
                    format!("@ {remote} {count}{}", if *open { "" } else { " +" })
                }
                SideRow::Local {
                    name,
                    current,
                    tracking,
                    ..
                } => format!(
                    "{}{name}{}",
                    if *current { "* " } else { "" },
                    tracking
                        .as_deref()
                        .map(|t| format!(" {t}"))
                        .unwrap_or_default()
                ),
                SideRow::Remote { remote, branch } => format!("r {remote}/{branch}"),
                SideRow::Tag(n) => format!("t {n}"),
                SideRow::Stash { index, label } => format!("s{index} {label}"),
                SideRow::Worktree(wt) => format!("w {}", wt.name),
                SideRow::Submodule(sub) => format!("m {}", sub.path),
                SideRow::ShowMore { list, hidden } => format!("more {list} {hidden}"),
                SideRow::ShowLess { list } => format!("less {list}"),
            })
            .collect()
    }

    fn rows_of(
        names: &[&str],
        current: &str,
        query: &str,
        collapsed: &HashSet<String>,
    ) -> Vec<SideRow> {
        let lists = ref_lists(
            &refs(names),
            &head(current),
            &[],
            &AdvancedSnapshot::default(),
        );
        visible_rows(&lists, query, collapsed, &none())
    }

    #[test]
    fn sections_group_remotes_and_put_the_current_branch_first() {
        let rows = rows_of(
            &[
                "refs/heads/zeta",
                "refs/heads/main",
                "refs/heads/alpha",
                "refs/remotes/origin/main",
                "refs/remotes/origin/HEAD",
                "refs/remotes/up/dev",
                "refs/tags/v1",
            ],
            "main",
            "",
            &none(),
        );
        assert_eq!(
            texts(&rows),
            vec![
                "# BRANCHES 3",
                "* main",
                "alpha",
                "zeta",
                "# REMOTES 2",
                "@ origin 1",
                "r origin/main",
                "@ up 1",
                "r up/dev",
                "# TAGS 1",
                "t v1",
            ]
        );
    }

    #[test]
    fn a_collapsed_section_or_remote_shows_only_its_header() {
        let names = [
            "refs/heads/main",
            "refs/remotes/origin/a",
            "refs/remotes/up/b",
            "refs/tags/v1",
        ];
        let rows = rows_of(&names, "main", "", &set(&["TAGS", "remote:origin"]));
        assert_eq!(
            texts(&rows),
            vec![
                "# BRANCHES 1",
                "* main",
                "# REMOTES 2",
                "@ origin 1 +",
                "@ up 1",
                "r up/b",
                "# TAGS 1 +"
            ]
        );
        let rows = rows_of(&names, "main", "", &set(&["REMOTES"]));
        assert_eq!(texts(&rows)[2], "# REMOTES 2 +");
        assert_eq!(rows.len(), 5);
    }

    #[test]
    fn an_unborn_branch_is_listed_as_the_current_one() {
        let lists = ref_lists(
            &RefsSnapshot::default(),
            &Head::Unborn(BranchName("main".into())),
            &[],
            &AdvancedSnapshot::default(),
        );
        assert_eq!(
            texts(&visible_rows(&lists, "", &none(), &none())),
            vec!["# BRANCHES 1", "* main"]
        );
    }

    #[test]
    fn tracking_is_shown_only_when_it_says_something() {
        let apart = |ahead, behind| Tracking::Apart { ahead, behind };
        assert_eq!(tracking_text(apart(0, 0)), None);
        assert_eq!(tracking_text(apart(2, 0)).as_deref(), Some("↑2"));
        assert_eq!(tracking_text(apart(0, 3)).as_deref(), Some("↓3"));
        assert_eq!(tracking_text(apart(1, 3)).as_deref(), Some("↑1 ↓3"));
        assert_eq!(tracking_text(Tracking::Gone).as_deref(), Some("gone"));

        let mut snapshot = refs(&["refs/heads/main", "refs/heads/old"]);
        for (branch, tracking) in [("main", apart(0, 0)), ("old", Tracking::Gone)] {
            snapshot.upstreams.insert(
                BranchName(branch.into()),
                Upstream {
                    name: RefName(format!("refs/remotes/origin/{branch}")),
                    tracking,
                },
            );
        }
        let lists = ref_lists(&snapshot, &head("main"), &[], &AdvancedSnapshot::default());
        let rows = visible_rows(&lists, "", &none(), &none());
        assert!(matches!(
            &rows[1],
            SideRow::Local {
                tracking: None,
                gone: false,
                ..
            }
        ));
        assert!(
            matches!(&rows[2], SideRow::Local { tracking: Some(t), gone: true, .. } if t == "gone")
        );
    }

    #[test]
    fn a_detached_head_has_no_current_branch() {
        let lists = ref_lists(
            &refs(&["refs/heads/main"]),
            &Head::Detached(oid('a')),
            &[],
            &AdvancedSnapshot::default(),
        );
        assert!(!lists.branches[0].current);
    }

    #[test]
    fn empty_sections_are_not_shown() {
        let lists = ref_lists(
            &RefsSnapshot::default(),
            &Head::Detached(oid('a')),
            &[],
            &AdvancedSnapshot::default(),
        );
        assert!(visible_rows(&lists, "", &none(), &none()).is_empty());
    }

    #[test]
    fn worktrees_and_submodules_sections_appear_when_present() {
        let adv = AdvancedSnapshot {
            worktrees: vec![
                WorktreeEntry {
                    path: "/r".into(),
                    name: "r".into(),
                    head: Some(head("main")),
                    index: None,
                    is_main: true,
                    is_current: true,
                    locked: None,
                    prunable: false,
                },
                WorktreeEntry {
                    path: "/r-feat".into(),
                    name: "r-feat".into(),
                    head: Some(head("feat")),
                    index: None,
                    is_main: false,
                    is_current: false,
                    locked: Some("pinned".into()),
                    prunable: false,
                },
            ],
            submodules: vec![SubmoduleEntry {
                name: "libs/a".into(),
                path: RepoPath("libs/a".into()),
                url: None,
                index_oid: Some(oid('a')),
                head_oid: None,
                head: None,
                state: SubmoduleState::Uninitialized,
            }],
            lfs: Default::default(),
        };
        let lists = ref_lists(
            &RefsSnapshot::default(),
            &Head::Detached(oid('a')),
            &[],
            &adv,
        );
        assert_eq!(lists.worktrees[1].branch, "feat");
        assert!(lists.worktrees[1].locked);
        assert_eq!(
            texts(&visible_rows(&lists, "", &none(), &none())),
            vec![
                "# WORKTREES 2",
                "w r",
                "w r-feat",
                "# SUBMODULES 1",
                "m libs/a"
            ]
        );
        assert_eq!(submodule_attention(SubmoduleState::Clean), None);
        assert_eq!(
            submodule_attention(SubmoduleState::Uninitialized),
            Some("uninit")
        );
    }

    #[test]
    fn long_lists_are_cut_until_expanded_but_never_while_filtering() {
        let names: Vec<String> = (0..13).map(|i| format!("refs/heads/b{i:02}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let lists = ref_lists(
            &refs(&names),
            &head("b05"),
            &[],
            &AdvancedSnapshot::default(),
        );

        let rows = visible_rows(&lists, "", &none(), &none());
        assert_eq!(rows.len(), 1 + SHOW_MORE_LIMIT + 1);
        assert!(matches!(&rows[1], SideRow::Local { current: true, .. }));
        assert_eq!(
            rows.last(),
            Some(&SideRow::ShowMore {
                list: "BRANCHES".into(),
                hidden: 3
            })
        );

        let rows = visible_rows(&lists, "", &none(), &set(&["BRANCHES"]));
        assert_eq!(rows.len(), 1 + 13 + 1);
        assert_eq!(
            rows.last(),
            Some(&SideRow::ShowLess {
                list: "BRANCHES".into()
            })
        );

        let rows = visible_rows(&lists, "b", &none(), &none());
        assert_eq!(rows.len(), 1 + 13);
        assert_eq!(texts(&rows)[0], "# BRANCHES 13 OF 13");
    }

    #[test]
    fn filtering_opens_matching_sections_and_hides_the_rest() {
        let names = [
            "refs/heads/main",
            "refs/heads/feat/login-ui",
            "refs/remotes/origin/login",
            "refs/remotes/up/main",
            "refs/tags/v1.0",
        ];
        let collapsed = set(&["BRANCHES", "REMOTES", "remote:origin"]);
        let rows = rows_of(&names, "main", "LOGIN", &collapsed);
        assert_eq!(
            texts(&rows),
            vec![
                "# BRANCHES 1 OF 2",
                "feat/login-ui",
                "# REMOTES 1 OF 2",
                "@ origin 1 OF 1",
                "r origin/login"
            ]
        );
        // The remote's name is searchable too.
        let rows = rows_of(&names, "main", "up/", &none());
        assert_eq!(
            texts(&rows),
            vec!["# REMOTES 1 OF 2", "@ up 1 OF 1", "r up/main"]
        );
    }

    #[test]
    fn matches_are_found_ignoring_case_as_byte_ranges() {
        assert_eq!(match_range("task-011-status-UI", "ui"), Some(16..18));
        assert_eq!(match_range("Main", " MA "), Some(0..2));
        assert_eq!(match_range("main", ""), None);
        assert_eq!(match_range("main", "mains"), None);
        assert_eq!(match_range("Über-ui", "über"), Some(0..5));
    }

    #[test]
    fn row_menus_put_the_primary_action_first_and_destruction_last() {
        let local = SideRow::Local {
            name: "feat".into(),
            current: false,
            tracking: None,
            gone: false,
        };
        let menu = row_menu(&local);
        let labels: Vec<_> = menu
            .iter()
            .map(|e| match e {
                MenuEntry::Item(c) => c.label,
                MenuEntry::Divider => "—",
            })
            .collect();
        assert_eq!(
            labels,
            vec![
                "Switch to branch",
                "New branch from here",
                "Merge into current branch…",
                "Rebase current onto this branch…",
                "Rename…",
                "Copy name",
                "—",
                "Delete branch…"
            ]
        );
        assert_eq!(
            primary_action(&local),
            Some(SideAction::Switch("feat".into()))
        );
        assert_eq!(
            row_shortcut(&local, "f2", false),
            Some(SideAction::Rename("feat".into()))
        );
        assert_eq!(
            row_shortcut(&local, "delete", false),
            Some(SideAction::Delete("feat".into()))
        );
        assert_eq!(
            row_shortcut(&local, "c", true),
            Some(SideAction::CopyName("feat".into()))
        );
        assert_eq!(row_shortcut(&local, "c", false), None);

        let current = SideRow::Local {
            name: "main".into(),
            current: true,
            tracking: None,
            gone: false,
        };
        assert_eq!(primary_action(&current), None);
        assert_eq!(row_shortcut(&current, "delete", false), None);

        let remote = SideRow::Remote {
            remote: "origin".into(),
            branch: "x/y".into(),
        };
        assert_eq!(
            primary_action(&remote),
            Some(SideAction::CheckOutRemote("origin/x/y".into()))
        );
        assert!(row_menu(&remote).contains(&MenuEntry::Item(item(
            "New branch from here",
            IconName::Branch,
            SideAction::NewBranchFrom("refs/remotes/origin/x/y".into())
        ))));
    }

    fn any_row() -> impl proptest::strategy::Strategy<Value = SideRow> {
        use proptest::prelude::*;
        let name = "[a-z]{1,6}";
        prop_oneof![
            (name, any::<bool>()).prop_map(|(name, current)| SideRow::Local {
                name,
                current,
                tracking: None,
                gone: false
            }),
            (name, name).prop_map(|(remote, branch)| SideRow::Remote { remote, branch }),
            name.prop_map(SideRow::Tag),
            (0usize..5, name).prop_map(|(index, label)| SideRow::Stash { index, label }),
            (name, any::<bool>(), any::<bool>(), any::<bool>()).prop_map(
                |(name, main, current, prunable)| {
                    SideRow::Worktree(WorktreeItem {
                        path: format!("/{name}"),
                        name,
                        branch: String::new(),
                        main,
                        current,
                        locked: false,
                        prunable,
                    })
                }
            ),
            name.prop_map(|path| SideRow::Submodule(SubmoduleItem {
                path: path.clone(),
                name: path,
                state: SubmoduleState::Dirty,
            })),
        ]
    }

    proptest::proptest! {
        #[test]
        fn menus_end_with_their_danger_items_and_hints_are_kept(row in any_row()) {
            let menu = row_menu(&row);
            proptest::prop_assert!(!menu.is_empty());
            proptest::prop_assert!(!matches!(menu.first(), Some(MenuEntry::Divider)));
            proptest::prop_assert!(!matches!(menu.last(), Some(MenuEntry::Divider)));
            let first_danger = menu.iter().position(|e| matches!(e, MenuEntry::Item(c) if c.danger));
            if let Some(at) = first_danger {
                proptest::prop_assert!(matches!(menu[at - 1], MenuEntry::Divider));
                for entry in &menu[at..] {
                    proptest::prop_assert!(matches!(entry, MenuEntry::Item(c) if c.danger));
                }
            }
            for (key, ctrl, hint) in [("enter", false, "Enter"), ("f2", false, "F2"), ("delete", false, "Del"), ("c", true, "Ctrl C")] {
                let enabled = menu.iter().find_map(|e| match e {
                    MenuEntry::Item(c) if c.hint == Some(hint) && !c.disabled => Some(c.action.clone()),
                    _ => None,
                });
                proptest::prop_assert_eq!(row_shortcut(&row, key, ctrl), enabled);
            }
        }

        #[test]
        fn filtering_never_shows_a_row_without_a_match_or_an_empty_section(
            branches in proptest::collection::vec("[a-z]{1,8}", 1..30),
            remote in proptest::collection::vec("[a-z]{1,8}", 0..30),
            query in "[a-z]{0,3}",
            collapse_all in proptest::bool::ANY,
        ) {
            let mut names: Vec<String> = branches.iter().map(|b| format!("refs/heads/{b}")).collect();
            names.extend(remote.iter().map(|b| format!("refs/remotes/origin/{b}")));
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let lists = ref_lists(&refs(&names), &Head::Detached(oid('a')), &[], &AdvancedSnapshot::default());
            let collapsed = if collapse_all {
                set(&["BRANCHES", "REMOTES", "remote:origin"])
            } else {
                none()
            };
            let rows = visible_rows(&lists, &query, &collapsed, &none());
            let filtering = !query.is_empty();
            for (at, row) in rows.iter().enumerate() {
                match row {
                    SideRow::Header { open, .. } | SideRow::RemoteGroup { open, .. } => {
                        // Every header is followed by at least one of its rows when open.
                        if *open {
                            let followed = matches!(
                                rows.get(at + 1),
                                Some(SideRow::Local { .. } | SideRow::Remote { .. } | SideRow::RemoteGroup { .. })
                            );
                            proptest::prop_assert!(followed, "header at {} has no rows", at);
                        }
                        if filtering {
                            proptest::prop_assert!(*open);
                        }
                    }
                    SideRow::ShowMore { .. } | SideRow::ShowLess { .. } => {
                        proptest::prop_assert!(!filtering);
                    }
                    other => {
                        if filtering {
                            let text = match other {
                                SideRow::Remote { remote, branch } => format!("{remote}/{branch}"),
                                _ => row_text(other).unwrap().to_owned(),
                            };
                            proptest::prop_assert!(hit(&text, &query));
                        }
                    }
                }
            }
            // Without a filter nothing is lost: hidden rows are all accounted for.
            if !filtering && !collapse_all {
                let shown = rows.iter().filter(|r| matches!(r, SideRow::Local { .. } | SideRow::Remote { .. })).count();
                let hidden: usize = rows.iter().map(|r| match r {
                    SideRow::ShowMore { hidden, .. } => *hidden,
                    _ => 0,
                }).sum();
                let unique_branches: HashSet<&String> = branches.iter().collect();
                let unique_remote: HashSet<&String> = remote.iter().collect();
                proptest::prop_assert_eq!(shown + hidden, unique_branches.len() + unique_remote.len());
            }
        }
    }
}
