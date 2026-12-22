use std::fmt;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde::de::{self, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};

use super::load_yaml_file;

const CHORD_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SingleKey {
    pub code: KeyCode,
    pub modifiers: KeyModifiers,
}

impl SingleKey {
    pub fn from_event(ev: KeyEvent) -> Self {
        let mut mods = ev.modifiers;
        // For uppercase printable ASCII characters (e.g. 'H', 'G', 'Y', '?'), terminals
        // inconsistently set SHIFT. Strip SHIFT when the char itself encodes case/symbol.
        if let KeyCode::Char(c) = ev.code
            && (c.is_ascii_uppercase() || !c.is_ascii_alphabetic())
            && !mods.contains(KeyModifiers::CONTROL)
            && !mods.contains(KeyModifiers::ALT)
        {
            mods.remove(KeyModifiers::SHIFT);
        }
        let code = match ev.code {
            KeyCode::Char(c) if mods.contains(KeyModifiers::CONTROL) => {
                KeyCode::Char(c.to_ascii_lowercase())
            }
            other => other,
        };
        Self {
            code,
            modifiers: mods & (KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SHIFT),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeySpec {
    Single(SingleKey),
    Chord(SingleKey, SingleKey),
}

impl KeySpec {
    pub fn display(&self) -> String {
        match self {
            KeySpec::Single(k) => format_single_key(*k),
            KeySpec::Chord(a, b) => format!("{}{}", format_single_key(*a), format_single_key(*b)),
        }
    }
}

fn format_single_key(k: SingleKey) -> String {
    let mut parts = Vec::new();
    if k.modifiers.contains(KeyModifiers::CONTROL) {
        parts.push("Ctrl");
    }
    if k.modifiers.contains(KeyModifiers::ALT) {
        parts.push("Alt");
    }
    if k.modifiers.contains(KeyModifiers::SHIFT) {
        parts.push("Shift");
    }
    let key = match k.code {
        KeyCode::Char(' ') => "Space".to_string(),
        KeyCode::Char(c) => c.to_string(),
        KeyCode::Enter => "Enter".to_string(),
        KeyCode::Esc => "Esc".to_string(),
        KeyCode::Tab => "Tab".to_string(),
        KeyCode::BackTab => "Shift+Tab".to_string(),
        KeyCode::Backspace => "Backspace".to_string(),
        KeyCode::Delete => "Delete".to_string(),
        KeyCode::Left => "Left".to_string(),
        KeyCode::Right => "Right".to_string(),
        KeyCode::Up => "Up".to_string(),
        KeyCode::Down => "Down".to_string(),
        KeyCode::Home => "Home".to_string(),
        KeyCode::End => "End".to_string(),
        KeyCode::PageUp => "PageUp".to_string(),
        KeyCode::PageDown => "PageDown".to_string(),
        KeyCode::F(n) => format!("F{n}"),
        other => format!("{other:?}"),
    };
    if parts.is_empty() {
        key
    } else {
        parts.push(&key);
        parts.join("+")
    }
}

pub fn parse_key_spec(input: &str) -> Result<KeySpec> {
    let s = input.trim();
    if s.is_empty() {
        bail!("Empty key binding");
    }
    // Try single/named keys first so 2-letter key names like "Up", "cr", "bs", or "F1"
    // are not misinterpreted as 2-character chords.
    if let Ok(single) = parse_single_key(s) {
        return Ok(KeySpec::Single(single));
    }
    // Support 2-character chord sequences such as "gg"
    if s.chars().count() == 2 && !s.contains('+') && !s.contains('-') {
        let mut chars = s.chars();
        let a = chars.next().unwrap();
        let b = chars.next().unwrap();
        return Ok(KeySpec::Chord(
            parse_char_key(a, KeyModifiers::NONE),
            parse_char_key(b, KeyModifiers::NONE),
        ));
    }
    Ok(KeySpec::Single(parse_single_key(s)?))
}

fn parse_char_key(c: char, mods: KeyModifiers) -> SingleKey {
    SingleKey {
        code: if mods.contains(KeyModifiers::CONTROL) {
            KeyCode::Char(c.to_ascii_lowercase())
        } else {
            KeyCode::Char(c)
        },
        modifiers: mods,
    }
}

fn parse_single_key(s: &str) -> Result<SingleKey> {
    if s == "+" {
        return Ok(SingleKey {
            code: KeyCode::Char('+'),
            modifiers: KeyModifiers::NONE,
        });
    }
    let parts: Vec<&str> = s.split('+').collect();
    let mut mods = KeyModifiers::NONE;
    let key_part = if parts.len() > 1 {
        for m in &parts[..parts.len() - 1] {
            match m.trim().to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "c" => mods |= KeyModifiers::CONTROL,
                "alt" | "meta" | "m" => mods |= KeyModifiers::ALT,
                "shift" | "s" => mods |= KeyModifiers::SHIFT,
                other => bail!("Unknown modifier '{other}' in key spec '{s}'"),
            }
        }
        parts[parts.len() - 1].trim()
    } else {
        s
    };

    let lower = key_part.to_ascii_lowercase();
    let code = match lower.as_str() {
        "enter" | "return" | "cr" => KeyCode::Enter,
        "esc" | "escape" => KeyCode::Esc,
        "tab" => {
            if mods.contains(KeyModifiers::SHIFT) {
                mods.remove(KeyModifiers::SHIFT);
                KeyCode::BackTab
            } else {
                KeyCode::Tab
            }
        }
        "backtab" => KeyCode::BackTab,
        "space" | "spc" => KeyCode::Char(' '),
        "backspace" | "bs" => KeyCode::Backspace,
        "delete" | "del" => KeyCode::Delete,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pageup" | "pgup" => KeyCode::PageUp,
        "pagedown" | "pgdn" => KeyCode::PageDown,
        _ if key_part.chars().count() == 1 => {
            let mut c = key_part.chars().next().unwrap();
            if mods.contains(KeyModifiers::CONTROL) {
                c = c.to_ascii_lowercase();
            } else if mods.contains(KeyModifiers::SHIFT) && c.is_ascii_alphabetic() {
                c = c.to_ascii_uppercase();
                mods.remove(KeyModifiers::SHIFT);
            }
            KeyCode::Char(c)
        }
        _ if lower.starts_with('f') && lower[1..].parse::<u8>().is_ok() => {
            KeyCode::F(lower[1..].parse::<u8>().unwrap())
        }
        _ => bail!("Unknown key '{key_part}' in key spec '{s}'"),
    };

    Ok(SingleKey {
        code,
        modifiers: mods,
    })
}

#[derive(Debug, Clone)]
pub struct OneOrMany(pub Vec<String>);

impl<'de> Deserialize<'de> for OneOrMany {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct OneOrManyVisitor;

        impl<'de> Visitor<'de> for OneOrManyVisitor {
            type Value = OneOrMany;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a key binding string or a list of key binding strings")
            }

            fn visit_str<E>(self, v: &str) -> std::result::Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(OneOrMany(vec![v.to_string()]))
            }

            fn visit_seq<A>(self, mut seq: A) -> std::result::Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut items = Vec::new();
                while let Some(item) = seq.next_element::<String>()? {
                    items.push(item);
                }
                Ok(OneOrMany(items))
            }
        }

        deserializer.deserialize_any(OneOrManyVisitor)
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct KeybindsFile {
    pub global: GlobalBindsFile,
    pub calendar: CalendarBindsFile,
    pub sidebar: SidebarBindsFile,
    pub detail: DetailBindsFile,
    pub theme_picker: ThemePickerBindsFile,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GlobalBindsFile {
    pub quit: Option<OneOrMany>,
    pub help: Option<OneOrMany>,
    pub refresh: Option<OneOrMany>,
    pub toggle_sidebar: Option<OneOrMany>,
    pub shrink_sidebar: Option<OneOrMany>,
    pub grow_sidebar: Option<OneOrMany>,
    pub toggle_focus: Option<OneOrMany>,
    pub view_month: Option<OneOrMany>,
    pub view_week: Option<OneOrMany>,
    pub view_day: Option<OneOrMany>,
    pub jump_today: Option<OneOrMany>,
    pub search: Option<OneOrMany>,
    pub new_event: Option<OneOrMany>,
    pub switch_theme: Option<OneOrMany>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CalendarBindsFile {
    pub move_left: Option<OneOrMany>,
    pub move_right: Option<OneOrMany>,
    pub move_down: Option<OneOrMany>,
    pub move_up: Option<OneOrMany>,
    pub prev_period: Option<OneOrMany>,
    pub next_period: Option<OneOrMany>,
    pub next_event: Option<OneOrMany>,
    pub prev_event: Option<OneOrMany>,
    pub scroll_down: Option<OneOrMany>,
    pub scroll_up: Option<OneOrMany>,
    pub page_down: Option<OneOrMany>,
    pub page_up: Option<OneOrMany>,
    pub jump_top: Option<OneOrMany>,
    pub jump_bottom: Option<OneOrMany>,
    pub open_detail: Option<OneOrMany>,
    pub edit_event: Option<OneOrMany>,
    pub delete_event: Option<OneOrMany>,
    pub toggle_multi_user_columns: Option<OneOrMany>,
    pub edit_working_location: Option<OneOrMany>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SidebarBindsFile {
    pub move_down: Option<OneOrMany>,
    pub move_up: Option<OneOrMany>,
    pub toggle_calendar: Option<OneOrMany>,
    pub add_user_calendar: Option<OneOrMany>,
    pub remove_user_calendar: Option<OneOrMany>,
    pub focus_calendar: Option<OneOrMany>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct DetailBindsFile {
    pub close: Option<OneOrMany>,
    pub scroll_down: Option<OneOrMany>,
    pub scroll_up: Option<OneOrMany>,
    pub edit_event: Option<OneOrMany>,
    pub delete_event: Option<OneOrMany>,
    pub join_meet: Option<OneOrMany>,
    pub copy_meet: Option<OneOrMany>,
    pub open_more_phones: Option<OneOrMany>,
    pub copy_phone: Option<OneOrMany>,
    pub toggle_gemini_notes: Option<OneOrMany>,
    pub rsvp_yes: Option<OneOrMany>,
    pub rsvp_no: Option<OneOrMany>,
    pub rsvp_maybe: Option<OneOrMany>,
    pub open_in_browser: Option<OneOrMany>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ThemePickerBindsFile {
    pub preview: Option<OneOrMany>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    // Global
    Quit,
    Help,
    Refresh,
    ToggleSidebar,
    ShrinkSidebar,
    GrowSidebar,
    ToggleFocus,
    ViewMonth,
    ViewWeek,
    ViewDay,
    JumpToday,
    Search,
    NewEvent,
    SwitchTheme,
    // Calendar
    MoveLeft,
    MoveRight,
    MoveDown,
    MoveUp,
    PrevPeriod,
    NextPeriod,
    NextEvent,
    PrevEvent,
    ScrollDown,
    ScrollUp,
    PageDown,
    PageUp,
    JumpTop,
    JumpBottom,
    OpenDetail,
    EditEvent,
    DeleteEvent,
    ToggleMultiUserColumns,
    EditWorkingLocation,
    // Sidebar
    SidebarDown,
    SidebarUp,
    ToggleCalendar,
    AddUserCalendar,
    RemoveUserCalendar,
    FocusCalendar,
    // Detail
    DetailClose,
    DetailScrollDown,
    DetailScrollUp,
    DetailEditEvent,
    DetailDeleteEvent,
    JoinMeet,
    CopyMeet,
    OpenMorePhones,
    CopyPhone,
    ToggleGeminiNotes,
    RsvpYes,
    RsvpNo,
    RsvpMaybe,
    OpenInBrowser,
    // Theme picker
    PreviewTheme,
}

#[derive(Debug, Clone, Default)]
pub struct PendingChord {
    pending: Option<(SingleKey, Instant)>,
}

impl PendingChord {
    pub fn expire_if_needed(&mut self) {
        if let Some((_, at)) = self.pending
            && at.elapsed() > CHORD_TIMEOUT
        {
            self.pending = None;
        }
    }

    pub fn clear(&mut self) {
        self.pending = None;
    }

    pub fn get(&self) -> Option<SingleKey> {
        self.pending.and_then(|(k, at)| {
            if at.elapsed() <= CHORD_TIMEOUT {
                Some(k)
            } else {
                None
            }
        })
    }

    pub fn set(&mut self, key: SingleKey) {
        self.pending = Some((key, Instant::now()));
    }
}

#[derive(Debug, Clone)]
pub struct Binding {
    pub action: Action,
    pub label: &'static str,
    pub keys: Vec<KeySpec>,
}

impl Binding {
    fn display_keys(&self) -> String {
        self.keys
            .iter()
            .map(KeySpec::display)
            .collect::<Vec<_>>()
            .join(" / ")
    }
}

#[derive(Debug, Clone)]
pub struct Keymap {
    pub global: Vec<Binding>,
    pub calendar: Vec<Binding>,
    pub sidebar: Vec<Binding>,
    pub detail: Vec<Binding>,
    pub theme_picker: Vec<Binding>,
}

impl Default for Keymap {
    fn default() -> Self {
        Self::from_file(KeybindsFile::default()).expect("default keymap must be valid")
    }
}

impl Keymap {
    pub fn from_file(file: KeybindsFile) -> Result<Self> {
        let g = file.global;
        let c = file.calendar;
        let s = file.sidebar;
        let d = file.detail;
        let tp = file.theme_picker;

        let global = vec![
            bind(Action::Quit, "Quit", g.quit, &["q", "Ctrl+c"])?,
            bind(Action::Help, "Toggle help", g.help, &["?"])?,
            bind(Action::Refresh, "Refresh calendars", g.refresh, &["r", "Ctrl+r"])?,
            bind(Action::ToggleSidebar, "Toggle sidebar", g.toggle_sidebar, &["b"])?,
            bind(
                Action::ShrinkSidebar,
                "Widen calendar / shrink sidebar",
                g.shrink_sidebar,
                &["Ctrl+[", "<"],
            )?,
            bind(
                Action::GrowSidebar,
                "Narrow calendar / widen sidebar",
                g.grow_sidebar,
                &["Ctrl+]", ">"],
            )?,
            bind(Action::ToggleFocus, "Switch focus pane", g.toggle_focus, &["Tab"])?,
            bind(Action::ViewMonth, "Month view", g.view_month, &["1", "m"])?,
            bind(Action::ViewWeek, "Week view", g.view_week, &["2", "w"])?,
            bind(Action::ViewDay, "Day view", g.view_day, &["3"])?,
            bind(Action::JumpToday, "Jump to today", g.jump_today, &["t"])?,
            bind(Action::Search, "Search events", g.search, &["/"])?,
            bind(Action::NewEvent, "New event", g.new_event, &["c", "a"])?,
            bind(Action::SwitchTheme, "Switch color theme", g.switch_theme, &["T"])?,
        ];

        let calendar = vec![
            bind(Action::MoveLeft, "Prev day / left", c.move_left, &["h", "Left"])?,
            bind(Action::MoveRight, "Next day / right", c.move_right, &["l", "Right"])?,
            bind(
                Action::MoveDown,
                "Down (week/day: next event)",
                c.move_down,
                &["j", "Down"],
            )?,
            bind(
                Action::MoveUp,
                "Up (week/day: prev event)",
                c.move_up,
                &["k", "Up"],
            )?,
            bind(Action::PrevPeriod, "Prev month/week/day", c.prev_period, &["H", "["])?,
            bind(Action::NextPeriod, "Next month/week/day", c.next_period, &["L", "]"])?,
            bind(Action::NextEvent, "Next event in day", c.next_event, &["n"])?,
            bind(Action::PrevEvent, "Prev event in day", c.prev_event, &["p"])?,
            bind(
                Action::ScrollDown,
                "Scroll down 1 hour",
                c.scroll_down,
                &["J", "Ctrl+e"],
            )?,
            bind(
                Action::ScrollUp,
                "Scroll up 1 hour",
                c.scroll_up,
                &["K", "Ctrl+y"],
            )?,
            bind(Action::PageDown, "Scroll down half page", c.page_down, &["Ctrl+d"])?,
            bind(Action::PageUp, "Scroll up half page", c.page_up, &["Ctrl+u"])?,
            bind(Action::JumpTop, "Jump to top", c.jump_top, &["gg"])?,
            bind(Action::JumpBottom, "Jump to bottom", c.jump_bottom, &["G"])?,
            bind(Action::OpenDetail, "Open event detail", c.open_detail, &["Enter"])?,
            bind(Action::EditEvent, "Edit selected event", c.edit_event, &["e"])?,
            bind(Action::DeleteEvent, "Delete selected event", c.delete_event, &["x", "D"])?,
            bind(
                Action::ToggleMultiUserColumns,
                "Toggle user columns (Day)",
                c.toggle_multi_user_columns,
                &["v"],
            )?,
            bind(
                Action::EditWorkingLocation,
                "Set working location",
                c.edit_working_location,
                &["W"],
            )?,
        ];

        let sidebar = vec![
            bind(Action::SidebarDown, "Next calendar", s.move_down, &["j", "Down"])?,
            bind(Action::SidebarUp, "Prev calendar", s.move_up, &["k", "Up"])?,
            bind(
                Action::ToggleCalendar,
                "Toggle visibility",
                s.toggle_calendar,
                &["Space", "Enter"],
            )?,
            bind(
                Action::AddUserCalendar,
                "Add user calendar",
                s.add_user_calendar,
                &["a"],
            )?,
            bind(
                Action::RemoveUserCalendar,
                "Remove user calendar",
                s.remove_user_calendar,
                &["x", "d"],
            )?,
            bind(
                Action::FocusCalendar,
                "Return to calendar",
                s.focus_calendar,
                &["l", "Right", "Tab", "Esc"],
            )?,
        ];

        let detail = vec![
            bind(Action::DetailClose, "Close detail", d.close, &["Esc", "q"])?,
            bind(Action::DetailScrollDown, "Scroll down", d.scroll_down, &["j", "Down"])?,
            bind(Action::DetailScrollUp, "Scroll up", d.scroll_up, &["k", "Up"])?,
            bind(Action::DetailEditEvent, "Edit event", d.edit_event, &["e"])?,
            bind(Action::DetailDeleteEvent, "Delete event", d.delete_event, &["x", "D"])?,
            bind(Action::JoinMeet, "Join Google Meet", d.join_meet, &["m"])?,
            bind(Action::CopyMeet, "Copy Meet link", d.copy_meet, &["y"])?,
            bind(Action::OpenMorePhones, "More phone numbers", d.open_more_phones, &["P"])?,
            bind(Action::CopyPhone, "Copy phone & PIN", d.copy_phone, &["p"])?,
            bind(
                Action::ToggleGeminiNotes,
                "Toggle Gemini meeting notes",
                d.toggle_gemini_notes,
                &["g"],
            )?,
            bind(Action::RsvpYes, "RSVP Yes", d.rsvp_yes, &["Y", "1"])?,
            bind(Action::RsvpNo, "RSVP No", d.rsvp_no, &["N", "2"])?,
            bind(Action::RsvpMaybe, "RSVP Maybe", d.rsvp_maybe, &["M", "3"])?,
            bind(Action::OpenInBrowser, "Open in browser", d.open_in_browser, &["o"])?,
        ];

        let theme_picker = vec![bind(
            Action::PreviewTheme,
            "Preview selected theme",
            tp.preview,
            &["p", "Space"],
        )?];

        Ok(Self {
            global,
            calendar,
            sidebar,
            detail,
            theme_picker,
        })
    }

    pub fn resolve_calendar(&self, ev: KeyEvent, chord: &mut PendingChord) -> Option<Action> {
        let key = SingleKey::from_event(ev);
        if let Some(action) = resolve_with_chord(&[&self.calendar, &self.global], key, chord) {
            return Some(action);
        }
        None
    }

    pub fn resolve_sidebar(&self, ev: KeyEvent, chord: &mut PendingChord) -> Option<Action> {
        let key = SingleKey::from_event(ev);
        resolve_with_chord(&[&self.sidebar, &self.global], key, chord)
    }

    pub fn resolve_detail(&self, ev: KeyEvent, chord: &mut PendingChord) -> Option<Action> {
        let key = SingleKey::from_event(ev);
        // Detail bindings take priority over global so q closes modal, m joins Meet, and 1/2/3 RSVP.
        if let Some(action) = resolve_with_chord(&[&self.detail], key, chord) {
            return Some(action);
        }
        // Only allow Ctrl+c / help from global inside detail modal.
        for b in &self.global {
            if matches!(b.action, Action::Quit | Action::Help)
                && b.keys.iter().any(|spec| match spec {
                    KeySpec::Single(k) => *k == key,
                    KeySpec::Chord(..) => false,
                })
                && !(b.action == Action::Quit && key.code == KeyCode::Char('q'))
            {
                return Some(b.action);
            }
        }
        None
    }

    pub fn resolve_theme_picker(&self, ev: KeyEvent, chord: &mut PendingChord) -> Option<Action> {
        let key = SingleKey::from_event(ev);
        resolve_with_chord(&[&self.theme_picker], key, chord)
    }

    pub fn first_key(&self, action: Action) -> String {
        for group in [
            &self.calendar,
            &self.sidebar,
            &self.detail,
            &self.theme_picker,
            &self.global,
        ] {
            if let Some(b) = group.iter().find(|b| b.action == action)
                && let Some(first) = b.keys.first()
            {
                return first.display();
            }
        }
        String::new()
    }

    pub fn keys_display(&self, action: Action) -> String {
        for group in [
            &self.calendar,
            &self.sidebar,
            &self.detail,
            &self.theme_picker,
            &self.global,
        ] {
            if let Some(b) = group.iter().find(|b| b.action == action) {
                return b
                    .keys
                    .iter()
                    .map(KeySpec::display)
                    .collect::<Vec<_>>()
                    .join("/");
            }
        }
        String::new()
    }

    pub fn help_entries(&self) -> Vec<(&'static str, Vec<(String, &'static str)>)> {
        vec![
            (
                "Global",
                self.global
                    .iter()
                    .map(|b| (b.display_keys(), b.label))
                    .collect(),
            ),
            (
                "Calendar Grid",
                self.calendar
                    .iter()
                    .map(|b| (b.display_keys(), b.label))
                    .collect(),
            ),
            (
                "Sidebar (Calendars / Users)",
                self.sidebar
                    .iter()
                    .map(|b| (b.display_keys(), b.label))
                    .collect(),
            ),
            (
                "Event Detail Modal",
                self.detail
                    .iter()
                    .map(|b| (b.display_keys(), b.label))
                    .collect(),
            ),
            (
                "Theme Picker Modal",
                self.theme_picker
                    .iter()
                    .map(|b| (b.display_keys(), b.label))
                    .collect(),
            ),
        ]
    }
}

fn bind(
    action: Action,
    label: &'static str,
    override_spec: Option<OneOrMany>,
    defaults: &[&str],
) -> Result<Binding> {
    let raw_keys: Vec<String> = match override_spec {
        Some(OneOrMany(list)) => list,
        None => defaults.iter().map(|s| (*s).to_string()).collect(),
    };
    let mut keys = Vec::with_capacity(raw_keys.len());
    for raw in raw_keys {
        keys.push(parse_key_spec(&raw)?);
    }
    Ok(Binding {
        action,
        label,
        keys,
    })
}

fn resolve_with_chord(
    groups: &[&[Binding]],
    key: SingleKey,
    chord: &mut PendingChord,
) -> Option<Action> {
    chord.expire_if_needed();
    if let Some(first) = chord.get() {
        chord.clear();
        for group in groups {
            for b in *group {
                for spec in &b.keys {
                    if let KeySpec::Chord(a, b_key) = spec
                        && *a == first
                        && *b_key == key
                    {
                        return Some(b.action);
                    }
                }
            }
        }
    }

    // Check if this key begins any chord binding.
    let starts_chord = groups.iter().any(|group| {
        group.iter().any(|b| {
            b.keys
                .iter()
                .any(|spec| matches!(spec, KeySpec::Chord(a, _) if *a == key))
        })
    });
    if starts_chord {
        chord.set(key);
        return None;
    }

    for group in groups {
        for b in *group {
            for spec in &b.keys {
                if let KeySpec::Single(k) = spec
                    && *k == key
                {
                    return Some(b.action);
                }
            }
        }
    }
    None
}

pub fn load_keymap(path: &Path) -> Result<Keymap> {
    match load_yaml_file::<KeybindsFile>(path)? {
        Some(file) => Keymap::from_file(file),
        None => Ok(Keymap::default()),
    }
}

pub fn default_keybinds_yaml() -> &'static str {
    r#"# lazygcal keybind configuration (~/.config/lazygcal/key-binds.yaml)
# Each action accepts a single key string or a list of key strings.
# Examples: "j", "H", "Ctrl+d", "Enter", "Esc", "Space", "gg"

global:
  quit: ["q", "Ctrl+c"]
  help: ["?"]
  refresh: ["r", "Ctrl+r"]
  toggle_sidebar: ["b"]
  shrink_sidebar: ["Ctrl+[", "<"]
  grow_sidebar: ["Ctrl+]", ">"]
  toggle_focus: ["Tab"]
  view_month: ["1", "m"]
  view_week: ["2", "w"]
  view_day: ["3"]
  jump_today: ["t"]
  search: ["/"]
  new_event: ["c", "a"]
  switch_theme: ["T"]

calendar:
  move_left: ["h", "Left"]
  move_right: ["l", "Right"]
  move_down: ["j", "Down"]
  move_up: ["k", "Up"]
  prev_period: ["H", "["]
  next_period: ["L", "]"]
  next_event: ["n"]
  prev_event: ["p"]
  scroll_down: ["J", "Ctrl+e"]
  scroll_up: ["K", "Ctrl+y"]
  page_down: ["Ctrl+d"]
  page_up: ["Ctrl+u"]
  jump_top: ["gg"]
  jump_bottom: ["G"]
  open_detail: ["Enter"]
  edit_event: ["e"]
  delete_event: ["x", "D"]
  toggle_multi_user_columns: ["v"]
  edit_working_location: ["W"]

sidebar:
  move_down: ["j", "Down"]
  move_up: ["k", "Up"]
  toggle_calendar: ["Space", "Enter"]
  add_user_calendar: ["a"]
  remove_user_calendar: ["x", "d"]
  focus_calendar: ["l", "Right", "Tab", "Esc"]

detail:
  close: ["Esc", "q"]
  scroll_down: ["j", "Down"]
  scroll_up: ["k", "Up"]
  edit_event: ["e"]
  delete_event: ["x", "D"]
  join_meet: ["m"]
  copy_meet: ["y"]
  open_more_phones: ["P"]
  copy_phone: ["p"]
  toggle_gemini_notes: ["g"]
  rsvp_yes: ["Y", "1"]
  rsvp_no: ["N", "2"]
  rsvp_maybe: ["M", "3"]
  open_in_browser: ["o"]

theme_picker:
  preview: ["p", "Space"]
"#
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_single_multi_modifier_and_chord_bindings() {
        let yaml = r#"
global:
  quit: "Q"
calendar:
  jump_top: ["gg"]
  page_down: ["Ctrl+d"]
  open_detail: "Enter"
"#;
        let file: KeybindsFile = yaml_serde::from_str(yaml).unwrap();
        let km = Keymap::from_file(file).unwrap();
        let mut chord = PendingChord::default();

        // Overridden quit
        assert_eq!(
            km.resolve_calendar(
                KeyEvent::new(KeyCode::Char('Q'), KeyModifiers::SHIFT),
                &mut chord
            ),
            Some(Action::Quit)
        );
        // 'q' no longer quits
        assert_eq!(
            km.resolve_calendar(
                KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE),
                &mut chord
            ),
            None
        );
        // Default still active for unspecified keys
        assert_eq!(
            km.resolve_calendar(
                KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE),
                &mut chord
            ),
            Some(Action::MoveDown)
        );
        // Chord gg
        assert_eq!(
            km.resolve_calendar(
                KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE),
                &mut chord
            ),
            None
        );
        assert_eq!(
            km.resolve_calendar(
                KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE),
                &mut chord
            ),
            Some(Action::JumpTop)
        );
        // Ctrl+d
        assert_eq!(
            km.resolve_calendar(
                KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL),
                &mut chord
            ),
            Some(Action::PageDown)
        );
    }

    #[test]
    fn detail_bindings_override_global() {
        let km = Keymap::default();
        let mut chord = PendingChord::default();
        assert_eq!(
            km.resolve_detail(
                KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE),
                &mut chord
            ),
            Some(Action::DetailClose)
        );
        assert_eq!(
            km.resolve_detail(
                KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE),
                &mut chord
            ),
            Some(Action::JoinMeet)
        );
        assert_eq!(
            km.resolve_detail(
                KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE),
                &mut chord
            ),
            Some(Action::RsvpYes)
        );
        assert_eq!(
            km.resolve_detail(
                KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE),
                &mut chord
            ),
            Some(Action::ToggleGeminiNotes)
        );
    }

    #[test]
    fn theme_picker_preview_defaults_and_override() {
        let km = Keymap::default();
        let mut chord = PendingChord::default();
        assert_eq!(
            km.resolve_theme_picker(
                KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE),
                &mut chord
            ),
            Some(Action::PreviewTheme)
        );
        assert_eq!(
            km.resolve_theme_picker(
                KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE),
                &mut chord
            ),
            Some(Action::PreviewTheme)
        );
        assert_eq!(km.keys_display(Action::PreviewTheme), "p/Space");

        let custom: KeybindsFile = yaml_serde::from_str("theme_picker:\n  preview: \"v\"\n").unwrap();
        let km_custom = Keymap::from_file(custom).unwrap();
        assert_eq!(
            km_custom.resolve_theme_picker(
                KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE),
                &mut chord
            ),
            Some(Action::PreviewTheme)
        );
        assert_eq!(
            km_custom.resolve_theme_picker(
                KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE),
                &mut chord
            ),
            None
        );
        assert_eq!(km_custom.keys_display(Action::PreviewTheme), "v");
    }

    #[test]
    fn sidebar_resize_bindings_do_not_conflict_with_plain_brackets() {
        let km = Keymap::default();
        let mut chord = PendingChord::default();

        assert_eq!(
            km.resolve_calendar(
                KeyEvent::new(KeyCode::Char('['), KeyModifiers::CONTROL),
                &mut chord
            ),
            Some(Action::ShrinkSidebar)
        );
        assert_eq!(
            km.resolve_calendar(
                KeyEvent::new(KeyCode::Char(']'), KeyModifiers::CONTROL),
                &mut chord
            ),
            Some(Action::GrowSidebar)
        );
        assert_eq!(
            km.resolve_calendar(
                KeyEvent::new(KeyCode::Char('<'), KeyModifiers::SHIFT),
                &mut chord
            ),
            Some(Action::ShrinkSidebar)
        );
        assert_eq!(
            km.resolve_calendar(
                KeyEvent::new(KeyCode::Char('>'), KeyModifiers::SHIFT),
                &mut chord
            ),
            Some(Action::GrowSidebar)
        );
        assert_eq!(
            km.resolve_calendar(
                KeyEvent::new(KeyCode::Char('['), KeyModifiers::NONE),
                &mut chord
            ),
            Some(Action::PrevPeriod)
        );
        assert_eq!(
            km.resolve_calendar(
                KeyEvent::new(KeyCode::Char(']'), KeyModifiers::NONE),
                &mut chord
            ),
            Some(Action::NextPeriod)
        );
    }

    #[test]
    fn scroll_hour_bindings_use_shift_jk_and_ctrl_ey() {
        let km = Keymap::default();
        let mut chord = PendingChord::default();

        assert_eq!(
            km.resolve_calendar(
                KeyEvent::new(KeyCode::Char('J'), KeyModifiers::SHIFT),
                &mut chord
            ),
            Some(Action::ScrollDown)
        );
        assert_eq!(
            km.resolve_calendar(
                KeyEvent::new(KeyCode::Char('e'), KeyModifiers::CONTROL),
                &mut chord
            ),
            Some(Action::ScrollDown)
        );
        assert_eq!(
            km.resolve_calendar(
                KeyEvent::new(KeyCode::Char('K'), KeyModifiers::SHIFT),
                &mut chord
            ),
            Some(Action::ScrollUp)
        );
        assert_eq!(
            km.resolve_calendar(
                KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL),
                &mut chord
            ),
            Some(Action::ScrollUp)
        );
        assert_eq!(
            km.resolve_calendar(
                KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE),
                &mut chord
            ),
            Some(Action::NextEvent)
        );
        assert_eq!(
            km.resolve_calendar(
                KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE),
                &mut chord
            ),
            Some(Action::PrevEvent)
        );
    }
}
