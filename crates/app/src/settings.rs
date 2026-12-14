//! User preferences (B2): a pure model and a deterministic `key=value` text
//! codec; only [`load`] and [`save`] touch the disk, like `persist.rs`.
//!
//! ```text
//! invoke-git settings v1
//! theme=dark
//! ui_zoom=1
//! ```
//!
//! Missing, unknown, or corrupt fields fall back to their defaults one by
//! one: a damaged file must never stop the app from starting.

use std::path::PathBuf;

use invoke_core::{DEFAULT_PROTECTED_BRANCHES, ReviewBeforePush};

use crate::persist;

const HEADER: &str = "invoke-git settings v1";

pub const ZOOM_MIN: f32 = 0.85;
pub const ZOOM_MAX: f32 = 1.50;
pub const DIFF_FONT_MIN: f32 = 10.0;
pub const DIFF_FONT_MAX: f32 = 20.0;
/// Context-line count meaning "show the whole file".
pub const FULL_CONTEXT: u32 = 1000;

/// Zoom change per `Ctrl+=` / `Ctrl+-` press.
pub const ZOOM_STEP: f32 = 0.05;

/// One zoom step up (`delta > 0`) or down (`delta < 0`) from `current`,
/// rounded to the step grid and kept inside `ZOOM_MIN..=ZOOM_MAX`. A value
/// that is not finite starts again from 1.0.
pub fn step_zoom(current: f32, delta: i32) -> f32 {
    let base = if current.is_finite() { current } else { 1.0 };
    let steps = (base / ZOOM_STEP).round() + delta.signum() as f32;
    ((steps * ZOOM_STEP * 100.0).round() / 100.0).clamp(ZOOM_MIN, ZOOM_MAX)
}

/// The program and arguments that open a terminal in `dir`. `setting` is
/// `AppSettings::external_terminal`: empty means Windows Terminal.
pub fn terminal_launch(setting: &str, dir: &str) -> (String, Vec<String>) {
    let program = if setting.trim().is_empty() {
        "wt"
    } else {
        setting.trim()
    };
    let stem = std::path::Path::new(program)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("");
    let args = if stem.eq_ignore_ascii_case("wt") {
        vec!["-d".to_owned(), dir.to_owned()]
    } else {
        Vec::new()
    };
    (program.to_owned(), args)
}
/// The auto-fetch intervals the panel offers; `0` is off.
pub const AUTO_FETCH_CHOICES: [u32; 4] = [0, 5, 10, 15];
/// The context-line counts the panel offers.
pub const CONTEXT_CHOICES: [u32; 4] = [3, 5, 10, FULL_CONTEXT];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemePref {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DiffLayoutPref {
    #[default]
    Split,
    Unified,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PullModePref {
    #[default]
    Merge,
    Rebase,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AppSettings {
    pub theme: ThemePref,
    pub ui_zoom: f32,
    pub diff_font_size: f32,
    pub default_diff_layout: DiffLayoutPref,
    pub diff_word_wrap: bool,
    pub diff_ignore_whitespace: bool,
    pub diff_context_lines: u32,
    pub default_pull_mode: PullModePref,
    pub auto_stash_pull: bool,
    pub review_before_push: ReviewBeforePush,
    /// Comma-separated branch names or `prefix/*` patterns that always require review.
    pub protected_branches: String,
    pub custom_git_path: Option<String>,
    pub auto_fetch_minutes: u32,
    /// Empty means automatic.
    pub external_editor: String,
    /// Empty means the platform default.
    pub external_terminal: String,
    pub check_updates_on_startup: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemePref::System,
            ui_zoom: 1.0,
            diff_font_size: 13.0,
            default_diff_layout: DiffLayoutPref::Split,
            diff_word_wrap: false,
            diff_ignore_whitespace: false,
            diff_context_lines: 3,
            default_pull_mode: PullModePref::Merge,
            auto_stash_pull: false,
            review_before_push: ReviewBeforePush::Smart,
            protected_branches: DEFAULT_PROTECTED_BRANCHES.to_owned(),
            custom_git_path: None,
            auto_fetch_minutes: 0,
            external_editor: String::new(),
            external_terminal: String::new(),
            check_updates_on_startup: true,
        }
    }
}

fn clamp_f32(value: f32, min: f32, max: f32, default: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        default
    }
}

/// One line of free text: no line breaks, no surrounding blanks.
fn one_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ").trim().to_owned()
}

impl AppSettings {
    /// Forces every field into its legal range. [`decode`] always returns a
    /// normalized value, and so does the panel before it saves.
    pub fn normalized(mut self) -> Self {
        let default = Self::default();
        self.ui_zoom = clamp_f32(self.ui_zoom, ZOOM_MIN, ZOOM_MAX, default.ui_zoom);
        self.diff_font_size = clamp_f32(
            self.diff_font_size,
            DIFF_FONT_MIN,
            DIFF_FONT_MAX,
            default.diff_font_size,
        );
        self.diff_context_lines = self.diff_context_lines.min(FULL_CONTEXT);
        if !AUTO_FETCH_CHOICES.contains(&self.auto_fetch_minutes) {
            self.auto_fetch_minutes = default.auto_fetch_minutes;
        }
        self.external_editor = one_line(&self.external_editor);
        self.external_terminal = one_line(&self.external_terminal);
        self.protected_branches = one_line(&self.protected_branches);
        self.custom_git_path = self
            .custom_git_path
            .map(|path| one_line(&path))
            .filter(|path| !path.is_empty());
        self
    }

    pub fn custom_git(&self) -> Option<PathBuf> {
        self.custom_git_path.as_deref().map(PathBuf::from)
    }
}

/// The theme to show: `System` follows the operating system.
pub fn resolve_theme(pref: ThemePref, os_dark: bool) -> tokens::Theme {
    match pref {
        ThemePref::Light => tokens::Theme::Light,
        ThemePref::Dark => tokens::Theme::Dark,
        ThemePref::System if os_dark => tokens::Theme::Dark,
        ThemePref::System => tokens::Theme::Light,
    }
}

/// Whether a background fetch is due: never when off, else once `minutes`
/// have passed since the last one.
pub fn auto_fetch_due(minutes: u32, elapsed_secs: u64) -> bool {
    minutes > 0 && elapsed_secs >= u64::from(minutes) * 60
}

fn bool_word(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

pub fn encode(settings: &AppSettings) -> String {
    let s = settings.clone().normalized();
    let theme = match s.theme {
        ThemePref::System => "system",
        ThemePref::Light => "light",
        ThemePref::Dark => "dark",
    };
    let layout = match s.default_diff_layout {
        DiffLayoutPref::Split => "split",
        DiffLayoutPref::Unified => "unified",
    };
    let pull = match s.default_pull_mode {
        PullModePref::Merge => "merge",
        PullModePref::Rebase => "rebase",
    };
    let review = match s.review_before_push {
        ReviewBeforePush::Always => "always",
        ReviewBeforePush::Smart => "smart",
        ReviewBeforePush::OnlyWhenRequired => "only_when_required",
    };
    let mut text = format!("{HEADER}\n");
    let mut line = |key: &str, value: String| {
        text.push_str(key);
        text.push('=');
        text.push_str(&value);
        text.push('\n');
    };
    line("theme", theme.into());
    line("ui_zoom", s.ui_zoom.to_string());
    line("diff_font_size", s.diff_font_size.to_string());
    line("default_diff_layout", layout.into());
    line("diff_word_wrap", bool_word(s.diff_word_wrap).into());
    line(
        "diff_ignore_whitespace",
        bool_word(s.diff_ignore_whitespace).into(),
    );
    line("diff_context_lines", s.diff_context_lines.to_string());
    line("default_pull_mode", pull.into());
    line("auto_stash_pull", bool_word(s.auto_stash_pull).into());
    line("review_before_push", review.into());
    line("protected_branches", s.protected_branches);
    line("custom_git_path", s.custom_git_path.unwrap_or_default());
    line("auto_fetch_minutes", s.auto_fetch_minutes.to_string());
    line("external_editor", s.external_editor);
    line("external_terminal", s.external_terminal);
    line(
        "check_updates_on_startup",
        bool_word(s.check_updates_on_startup).into(),
    );
    text
}

fn parse_bool(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// Reads what [`encode`] wrote. Anything unreadable gives the default for
/// that field; a file with the wrong header gives all defaults.
pub fn decode(text: &str) -> AppSettings {
    let mut settings = AppSettings::default();
    let mut lines = text.lines();
    if lines.next().map(str::trim_end) != Some(HEADER) {
        return settings;
    }
    for line in lines {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim_end_matches('\r');
        match key {
            "theme" => match value {
                "system" => settings.theme = ThemePref::System,
                "light" => settings.theme = ThemePref::Light,
                "dark" => settings.theme = ThemePref::Dark,
                _ => {}
            },
            "ui_zoom" => {
                if let Ok(v) = value.parse() {
                    settings.ui_zoom = v;
                }
            }
            "diff_font_size" => {
                if let Ok(v) = value.parse() {
                    settings.diff_font_size = v;
                }
            }
            "default_diff_layout" => match value {
                "split" => settings.default_diff_layout = DiffLayoutPref::Split,
                "unified" => settings.default_diff_layout = DiffLayoutPref::Unified,
                _ => {}
            },
            "diff_word_wrap" => {
                if let Some(v) = parse_bool(value) {
                    settings.diff_word_wrap = v;
                }
            }
            "diff_ignore_whitespace" => {
                if let Some(v) = parse_bool(value) {
                    settings.diff_ignore_whitespace = v;
                }
            }
            "diff_context_lines" => {
                if let Ok(v) = value.parse() {
                    settings.diff_context_lines = v;
                }
            }
            "default_pull_mode" => match value {
                "merge" => settings.default_pull_mode = PullModePref::Merge,
                "rebase" => settings.default_pull_mode = PullModePref::Rebase,
                _ => {}
            },
            "auto_stash_pull" => {
                if let Some(v) = parse_bool(value) {
                    settings.auto_stash_pull = v;
                }
            }
            "review_before_push" => match value {
                "always" => settings.review_before_push = ReviewBeforePush::Always,
                "smart" => settings.review_before_push = ReviewBeforePush::Smart,
                "only_when_required" => {
                    settings.review_before_push = ReviewBeforePush::OnlyWhenRequired
                }
                _ => {}
            },
            "protected_branches" => settings.protected_branches = value.to_owned(),
            "custom_git_path" => settings.custom_git_path = Some(value.to_owned()),
            "auto_fetch_minutes" => {
                if let Ok(v) = value.parse() {
                    settings.auto_fetch_minutes = v;
                }
            }
            "external_editor" => settings.external_editor = value.to_owned(),
            "external_terminal" => settings.external_terminal = value.to_owned(),
            "check_updates_on_startup" => {
                if let Some(v) = parse_bool(value) {
                    settings.check_updates_on_startup = v;
                }
            }
            _ => {}
        }
    }
    settings.normalized()
}

/// `<data_dir>/settings.txt`.
pub fn file() -> Option<PathBuf> {
    persist::data_dir().map(|dir| dir.join("settings.txt"))
}

pub fn load() -> AppSettings {
    file()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .map(|text| decode(&text))
        .unwrap_or_default()
}

/// Best effort: a failure to remember the settings is not worth an error.
pub fn save(settings: &AppSettings) {
    let Some(file) = file() else { return };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file, encode(settings));
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn zoom_steps_stay_in_range_and_reset_grid() {
        assert_eq!(step_zoom(1.0, 1), 1.05);
        assert_eq!(step_zoom(1.0, -1), 0.95);
        assert_eq!(step_zoom(ZOOM_MAX, 1), ZOOM_MAX);
        assert_eq!(step_zoom(ZOOM_MIN, -1), ZOOM_MIN);
        assert_eq!(step_zoom(f32::NAN, 1), 1.05);
    }

    #[test]
    fn terminal_defaults_to_windows_terminal_in_the_folder() {
        assert_eq!(
            terminal_launch("", r"C:\r"),
            ("wt".to_owned(), vec!["-d".to_owned(), r"C:\r".to_owned()])
        );
        assert_eq!(
            terminal_launch("alacritty", "x"),
            ("alacritty".into(), vec![])
        );
    }

    proptest! {
        #[test]
        fn zoom_step_never_leaves_the_range(start in -5.0f32..5.0, delta in -3i32..3) {
            let next = step_zoom(start, delta);
            prop_assert!((ZOOM_MIN..=ZOOM_MAX).contains(&next));
        }
    }

    #[test]
    fn defaults_round_trip() {
        let d = AppSettings::default();
        assert_eq!(decode(&encode(&d)), d);
    }

    #[test]
    fn changed_values_round_trip() {
        let s = AppSettings {
            theme: ThemePref::Dark,
            ui_zoom: 1.25,
            diff_font_size: 15.5,
            default_diff_layout: DiffLayoutPref::Unified,
            diff_word_wrap: true,
            diff_ignore_whitespace: true,
            diff_context_lines: FULL_CONTEXT,
            default_pull_mode: PullModePref::Rebase,
            auto_stash_pull: true,
            review_before_push: ReviewBeforePush::OnlyWhenRequired,
            protected_branches: "main, master, release/*".into(),
            custom_git_path: Some(r"C:\Tools\git\git.exe".into()),
            auto_fetch_minutes: 10,
            external_editor: "code --wait".into(),
            external_terminal: "wt".into(),
            check_updates_on_startup: false,
        };
        assert_eq!(decode(&encode(&s)), s);
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let text = format!(
            "{HEADER}\nui_zoom=9\ndiff_font_size=-3\ndiff_context_lines=99999\nauto_fetch_minutes=7\n"
        );
        let s = decode(&text);
        assert_eq!(s.ui_zoom, ZOOM_MAX);
        assert_eq!(s.diff_font_size, DIFF_FONT_MIN);
        assert_eq!(s.diff_context_lines, FULL_CONTEXT);
        assert_eq!(s.auto_fetch_minutes, 0);
    }

    #[test]
    fn corrupt_fields_fall_back_one_by_one() {
        let text = format!(
            "{HEADER}\ntheme=purple\nui_zoom=NaN\ndiff_word_wrap=maybe\nauto_stash_pull=true\nnonsense\nunknown=1\n"
        );
        let s = decode(&text);
        assert_eq!(s.theme, ThemePref::System);
        assert_eq!(s.ui_zoom, 1.0);
        assert!(!s.diff_word_wrap);
        assert!(s.auto_stash_pull);
    }

    #[test]
    fn wrong_header_or_empty_gives_defaults() {
        assert_eq!(decode(""), AppSettings::default());
        assert_eq!(decode("theme=dark\nui_zoom=1.2\n"), AppSettings::default());
    }

    #[test]
    fn empty_git_path_is_none() {
        assert_eq!(
            decode(&format!("{HEADER}\ncustom_git_path=\n")).custom_git_path,
            None
        );
    }

    #[test]
    fn upgrading_from_older_settings_file_defaults_review_before_push() {
        let legacy = format!("{HEADER}\ntheme=dark\ndefault_pull_mode=rebase\n");
        let s = decode(&legacy);
        assert_eq!(s.theme, ThemePref::Dark);
        assert_eq!(s.default_pull_mode, PullModePref::Rebase);
        assert_eq!(s.review_before_push, ReviewBeforePush::Smart);
        assert_eq!(s.protected_branches, DEFAULT_PROTECTED_BRANCHES);
    }

    #[test]
    fn system_theme_follows_the_os() {
        assert_eq!(resolve_theme(ThemePref::System, true), tokens::Theme::Dark);
        assert_eq!(
            resolve_theme(ThemePref::System, false),
            tokens::Theme::Light
        );
        assert_eq!(resolve_theme(ThemePref::Light, true), tokens::Theme::Light);
    }

    #[test]
    fn auto_fetch_waits_for_the_interval() {
        assert!(!auto_fetch_due(0, 10_000));
        assert!(!auto_fetch_due(5, 299));
        assert!(auto_fetch_due(5, 300));
    }

    fn arb_settings() -> impl Strategy<Value = AppSettings> {
        (
            (0u8..3, -1.0f32..3.0, 0.0f32..30.0, any::<bool>()),
            (any::<bool>(), any::<bool>(), 0u32..2000, any::<bool>()),
            (
                any::<bool>(),
                0u8..3,
                "[^\r\n]{0,20}",
                proptest::option::of("[^\r\n]{0,20}"),
            ),
            (0u32..20, "[^\r\n]{0,12}", "[^\r\n]{0,12}", any::<bool>()),
        )
            .prop_map(
                |(
                    (t, zoom, font, split),
                    (wrap, ws, ctx, rebase),
                    (stash, review, protected, git),
                    (fetch, ed, term, upd),
                )| {
                    AppSettings {
                        theme: [ThemePref::System, ThemePref::Light, ThemePref::Dark][t as usize],
                        ui_zoom: zoom,
                        diff_font_size: font,
                        default_diff_layout: if split {
                            DiffLayoutPref::Split
                        } else {
                            DiffLayoutPref::Unified
                        },
                        diff_word_wrap: wrap,
                        diff_ignore_whitespace: ws,
                        diff_context_lines: ctx,
                        default_pull_mode: if rebase {
                            PullModePref::Rebase
                        } else {
                            PullModePref::Merge
                        },
                        auto_stash_pull: stash,
                        review_before_push: [
                            ReviewBeforePush::Always,
                            ReviewBeforePush::Smart,
                            ReviewBeforePush::OnlyWhenRequired,
                        ][review as usize],
                        protected_branches: protected,
                        custom_git_path: git,
                        auto_fetch_minutes: fetch,
                        external_editor: ed,
                        external_terminal: term,
                        check_updates_on_startup: upd,
                    }
                },
            )
    }

    proptest! {
        #[test]
        fn round_trips_any_settings(s in arb_settings()) {
            prop_assert_eq!(decode(&encode(&s)), s.normalized());
        }

        #[test]
        fn decoded_values_are_always_in_range(text in "(.|\n){0,300}") {
            let s = decode(&format!("{HEADER}\n{text}"));
            prop_assert!((ZOOM_MIN..=ZOOM_MAX).contains(&s.ui_zoom));
            prop_assert!((DIFF_FONT_MIN..=DIFF_FONT_MAX).contains(&s.diff_font_size));
            prop_assert!(s.diff_context_lines <= FULL_CONTEXT);
            prop_assert!(AUTO_FETCH_CHOICES.contains(&s.auto_fetch_minutes));
        }

        #[test]
        fn decode_never_panics(text in ".{0,300}") {
            let _ = decode(&text);
        }
    }
}
