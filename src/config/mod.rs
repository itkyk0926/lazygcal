pub mod keybinds;
pub mod theme;

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

pub use keybinds::{Action, Keymap, PendingChord};
pub use theme::{Theme, ThemePreset};

pub const APP_NAME: &str = "lazygcal";
pub const CONFIG_FILE_NAME: &str = "config.yaml";
pub const THEME_FILE_NAME: &str = "theme.yaml";
pub const KEYBINDS_FILE_NAME: &str = "key-binds.yaml";
pub const CREDENTIALS_FILE_NAME: &str = "credentials.json";
pub const TOKEN_FILE_NAME: &str = "token.json";

pub const DEFAULT_SIDEBAR_WIDTH: u16 = 26;
pub const MIN_SIDEBAR_WIDTH: u16 = 24;
pub const MAX_SIDEBAR_WIDTH: u16 = 60;
pub const SIDEBAR_RESIZE_STEP: u16 = 2;
pub const SIDEBAR_INLINE_MIN_WIDTH: u16 = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DefaultView {
    Month,
    #[default]
    Week,
    Day,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WeekStart {
    #[default]
    Monday,
    Sunday,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtraCalendarConfig {
    pub email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default = "default_true")]
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomConfig {
    pub email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub default_view: DefaultView,
    pub week_start: WeekStart,
    pub work_day_start_hour: u8,
    pub work_day_end_hour: u8,
    #[serde(default = "default_rows_per_hour")]
    pub rows_per_hour: u16,
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: u16,
    pub use_24h: bool,
    pub enable_meet_api: bool,
    #[serde(default = "default_true")]
    pub enable_people_api: bool,
    #[serde(default = "default_true")]
    pub enable_directory_api: bool,
    #[serde(default = "default_true")]
    pub enable_rooms: bool,
    #[serde(default)]
    pub rooms: Vec<RoomConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credentials_path: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token_path: Option<PathBuf>,
    pub extra_calendars: Vec<ExtraCalendarConfig>,
    pub disabled_calendars: Vec<String>,
}

fn default_true() -> bool {
    true
}

fn default_rows_per_hour() -> u16 {
    3
}

fn default_sidebar_width() -> u16 {
    DEFAULT_SIDEBAR_WIDTH
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            default_view: DefaultView::Week,
            week_start: WeekStart::Monday,
            work_day_start_hour: 8,
            work_day_end_hour: 20,
            rows_per_hour: default_rows_per_hour(),
            sidebar_width: default_sidebar_width(),
            use_24h: true,
            enable_meet_api: true,
            enable_people_api: true,
            enable_directory_api: true,
            enable_rooms: true,
            rooms: Vec::new(),
            credentials_path: None,
            token_path: None,
            extra_calendars: Vec::new(),
            disabled_calendars: Vec::new(),
        }
    }
}

impl AppConfig {
    pub fn credentials_path(&self) -> Result<PathBuf> {
        if let Some(ref p) = self.credentials_path {
            return Ok(expand_tilde(p));
        }
        Ok(config_dir()?.join(CREDENTIALS_FILE_NAME))
    }

    pub fn token_path(&self) -> Result<PathBuf> {
        if let Some(ref p) = self.token_path {
            return Ok(expand_tilde(p));
        }
        Ok(config_dir()?.join(TOKEN_FILE_NAME))
    }
}

/// Resolves the config directory as `$XDG_CONFIG_HOME/lazygcal` when set and non-empty,
/// otherwise `$HOME/.config/lazygcal`. Intentionally avoids `dirs::config_dir()`, which
/// returns `~/Library/Application Support` on macOS.
pub fn config_dir() -> Result<PathBuf> {
    let xdg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let home = dirs::home_dir();
    resolve_config_dir(xdg.as_deref(), home.as_deref())
}

pub fn resolve_config_dir(xdg_config_home: Option<&Path>, home_dir: Option<&Path>) -> Result<PathBuf> {
    if let Some(xdg) = xdg_config_home
        && !xdg.as_os_str().is_empty()
    {
        return Ok(xdg.join(APP_NAME));
    }
    let home = home_dir.context("Could not determine home directory for ~/.config/lazygcal")?;
    Ok(home.join(".config").join(APP_NAME))
}

fn expand_tilde(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix("~/")
        && let Some(home) = dirs::home_dir()
    {
        return home.join(rest);
    }
    path.to_path_buf()
}

pub struct LoadedConfig {
    pub app: AppConfig,
    pub theme: Theme,
    pub keymap: Keymap,
    pub warnings: Vec<String>,
}

pub fn load_all() -> Result<LoadedConfig> {
    let dir = config_dir()?;
    load_all_from_dir(&dir)
}

pub fn load_all_from_dir(dir: &Path) -> Result<LoadedConfig> {
    let mut warnings = Vec::new();

    let app = match load_yaml_file::<AppConfig>(&dir.join(CONFIG_FILE_NAME)) {
        Ok(Some(mut cfg)) => {
            cfg.work_day_start_hour = cfg.work_day_start_hour.min(23);
            cfg.work_day_end_hour = cfg.work_day_end_hour.clamp(1, 24);
            if cfg.work_day_end_hour <= cfg.work_day_start_hour {
                cfg.work_day_start_hour = 8;
                cfg.work_day_end_hour = 20;
            }
            cfg.rows_per_hour = cfg.rows_per_hour.clamp(2, 6);
            cfg.sidebar_width = cfg.sidebar_width.clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH);
            cfg
        }
        Ok(None) => AppConfig::default(),
        Err(err) => {
            warnings.push(format!("{CONFIG_FILE_NAME}: {err}"));
            AppConfig::default()
        }
    };

    let theme = match theme::load_theme(&dir.join(THEME_FILE_NAME)) {
        Ok(t) => t,
        Err(err) => {
            warnings.push(format!("{THEME_FILE_NAME}: {err}"));
            Theme::default()
        }
    };

    let keymap = match keybinds::load_keymap(&dir.join(KEYBINDS_FILE_NAME)) {
        Ok(k) => k,
        Err(err) => {
            warnings.push(format!("{KEYBINDS_FILE_NAME}: {err}"));
            Keymap::default()
        }
    };

    Ok(LoadedConfig {
        app,
        theme,
        keymap,
        warnings,
    })
}

pub fn save_app_config(cfg: &AppConfig) -> Result<()> {
    let dir = config_dir()?;
    save_app_config_to_dir(&dir, cfg)
}

pub fn save_app_config_to_dir(dir: &Path, cfg: &AppConfig) -> Result<()> {
    fs::create_dir_all(dir)
        .with_context(|| format!("Failed to create config directory {}", dir.display()))?;
    let path = dir.join(CONFIG_FILE_NAME);
    let content = yaml_serde::to_string(cfg).context("Failed to serialize config.yaml")?;
    fs::write(&path, content).with_context(|| format!("Failed to write {}", path.display()))?;
    Ok(())
}

pub(crate) fn load_yaml_file<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Option<T>> {
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(path)
        .with_context(|| format!("Failed to read {}", path.display()))?;
    if text.trim().is_empty() {
        return Ok(None);
    }
    let parsed: T = yaml_serde::from_str(&text)
        .with_context(|| format!("Failed to parse YAML in {}", path.display()))?;
    Ok(Some(parsed))
}

pub fn write_default_configs(dir: &Path, force: bool) -> Result<Vec<(PathBuf, bool)>> {
    fs::create_dir_all(dir)
        .with_context(|| format!("Failed to create config directory {}", dir.display()))?;

    let files = [
        (CONFIG_FILE_NAME, default_config_yaml()),
        (THEME_FILE_NAME, theme::default_theme_yaml()),
        (KEYBINDS_FILE_NAME, keybinds::default_keybinds_yaml()),
    ];

    let mut results = Vec::new();
    for (name, content) in files {
        let path = dir.join(name);
        if path.exists() && !force {
            results.push((path, false));
            continue;
        }
        fs::write(&path, content).with_context(|| format!("Failed to write {}", path.display()))?;
        results.push((path, true));
    }
    Ok(results)
}

pub fn default_config_yaml() -> &'static str {
    r##"# lazygcal configuration (~/.config/lazygcal/config.yaml)
default_view: week       # month | week | day
week_start: monday       # monday | sunday
work_day_start_hour: 8
work_day_end_hour: 20
rows_per_hour: 3         # Fixed rows per hour (~45px at 15px/row)
sidebar_width: 26        # Sidebar width in columns (24..=60; Ctrl+[ / Ctrl+] or < / >)
use_24h: true
enable_meet_api: true    # Request Google Meet API scopes for Gemini meeting notes
enable_people_api: true    # Google People API: personal & other contacts (Gmail & Workspace)
enable_directory_api: true # Google Workspace directory search (set false for personal @gmail.com)
enable_rooms: true         # Workspace meeting rooms field in event editor (set false for personal @gmail.com)

# Optional static meeting room list (merged with rooms seen in loaded calendars/events)
rooms: []
#  - email: room-id@resource.calendar.google.com
#    name: Meeting Room A (8)

# Optional overrides for OAuth2 files (defaults inside ~/.config/lazygcal/)
# credentials_path: ~/.config/lazygcal/credentials.json
# token_path: ~/.config/lazygcal/token.json

# Additional colleague or shared calendars (also editable from the sidebar with 'a'/'x')
extra_calendars: []
#  - email: colleague@example.com
#    label: Colleague
#    color: "#8ab4f8"
#    visible: true

# Calendar IDs hidden by default
disabled_calendars: []
"##
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_xdg_config_home_when_set() {
        let dir = resolve_config_dir(
            Some(Path::new("/tmp/custom-xdg")),
            Some(Path::new("/Users/tester")),
        )
        .unwrap();
        assert_eq!(dir, PathBuf::from("/tmp/custom-xdg/lazygcal"));
    }

    #[test]
    fn falls_back_to_dot_config_on_macos_even_when_xdg_empty() {
        let dir = resolve_config_dir(Some(Path::new("")), Some(Path::new("/Users/tester"))).unwrap();
        assert_eq!(dir, PathBuf::from("/Users/tester/.config/lazygcal"));

        let dir2 = resolve_config_dir(None, Some(Path::new("/Users/tester"))).unwrap();
        assert_eq!(dir2, PathBuf::from("/Users/tester/.config/lazygcal"));
    }
}
