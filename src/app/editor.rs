use chrono::{DateTime, Local, NaiveDate, NaiveTime, TimeZone, Utc};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::model::{CalendarEvent, CalendarInfo, EventDraft, EventTime, SendUpdates};

/// UTF-8 character-index safe single-line text input supporting Japanese/CJK editing.
#[derive(Debug, Clone, Default)]
pub struct TextInput {
    pub value: String,
    pub cursor_chars: usize,
}

impl TextInput {
    pub fn new(value: impl Into<String>) -> Self {
        let s = value.into();
        let cursor_chars = s.chars().count();
        Self {
            value: s,
            cursor_chars,
        }
    }

    pub fn byte_index(&self, char_idx: usize) -> usize {
        self.value
            .char_indices()
            .nth(char_idx)
            .map(|(idx, _)| idx)
            .unwrap_or(self.value.len())
    }

    pub fn insert_char(&mut self, c: char) {
        let idx = self.byte_index(self.cursor_chars);
        self.value.insert(idx, c);
        self.cursor_chars += 1;
    }

    pub fn backspace(&mut self) {
        if self.cursor_chars == 0 {
            return;
        }
        let end = self.byte_index(self.cursor_chars);
        let start = self.byte_index(self.cursor_chars - 1);
        self.value.replace_range(start..end, "");
        self.cursor_chars -= 1;
    }

    pub fn delete(&mut self) {
        let len = self.value.chars().count();
        if self.cursor_chars >= len {
            return;
        }
        let start = self.byte_index(self.cursor_chars);
        let end = self.byte_index(self.cursor_chars + 1);
        self.value.replace_range(start..end, "");
    }

    pub fn move_left(&mut self) {
        self.cursor_chars = self.cursor_chars.saturating_sub(1);
    }

    pub fn move_right(&mut self) {
        let len = self.value.chars().count();
        if self.cursor_chars < len {
            self.cursor_chars += 1;
        }
    }

    pub fn home(&mut self) {
        self.cursor_chars = 0;
    }

    pub fn end(&mut self) {
        self.cursor_chars = self.value.chars().count();
    }

    pub fn delete_word(&mut self) {
        if self.cursor_chars == 0 {
            return;
        }
        let chars: Vec<char> = self.value.chars().collect();
        let mut target = self.cursor_chars;
        while target > 0 && chars[target - 1].is_whitespace() {
            target -= 1;
        }
        while target > 0 && !chars[target - 1].is_whitespace() {
            target -= 1;
        }
        let start = self.byte_index(target);
        let end = self.byte_index(self.cursor_chars);
        self.value.replace_range(start..end, "");
        self.cursor_chars = target;
    }

    pub fn handle_key(&mut self, ev: KeyEvent) -> bool {
        if ev.modifiers.contains(KeyModifiers::CONTROL) {
            match ev.code {
                KeyCode::Char('a') => {
                    self.home();
                    return true;
                }
                KeyCode::Char('e') => {
                    self.end();
                    return true;
                }
                KeyCode::Char('w') => {
                    self.delete_word();
                    return true;
                }
                _ => return false,
            }
        }
        match ev.code {
            KeyCode::Char(c) => {
                self.insert_char(c);
                true
            }
            KeyCode::Backspace => {
                self.backspace();
                true
            }
            KeyCode::Delete => {
                self.delete();
                true
            }
            KeyCode::Left => {
                self.move_left();
                true
            }
            KeyCode::Right => {
                self.move_right();
                true
            }
            KeyCode::Home => {
                self.home();
                true
            }
            KeyCode::End => {
                self.end();
                true
            }
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorField {
    Calendar,
    Title,
    AllDay,
    StartDate,
    StartTime,
    EndDate,
    EndTime,
    Location,
    Rooms,
    Guests,
    AddMeet,
    Reminder,
    Description,
}

impl EditorField {
    pub const ALL: [EditorField; 13] = [
        EditorField::Calendar,
        EditorField::Title,
        EditorField::AllDay,
        EditorField::StartDate,
        EditorField::StartTime,
        EditorField::EndDate,
        EditorField::EndTime,
        EditorField::Location,
        EditorField::Rooms,
        EditorField::Guests,
        EditorField::AddMeet,
        EditorField::Reminder,
        EditorField::Description,
    ];

    pub fn next(self, all_day: bool, enable_rooms: bool) -> Self {
        let idx = Self::ALL.iter().position(|f| *f == self).unwrap_or(0);
        let mut next = idx;
        loop {
            next = (next + 1) % Self::ALL.len();
            let candidate = Self::ALL[next];
            if all_day && matches!(candidate, EditorField::StartTime | EditorField::EndTime) {
                continue;
            }
            if !enable_rooms && candidate == EditorField::Rooms {
                continue;
            }
            return candidate;
        }
    }

    pub fn prev(self, all_day: bool, enable_rooms: bool) -> Self {
        let idx = Self::ALL.iter().position(|f| *f == self).unwrap_or(0);
        let mut prev = idx;
        loop {
            prev = if prev == 0 {
                Self::ALL.len() - 1
            } else {
                prev - 1
            };
            let candidate = Self::ALL[prev];
            if all_day && matches!(candidate, EditorField::StartTime | EditorField::EndTime) {
                continue;
            }
            if !enable_rooms && candidate == EditorField::Rooms {
                continue;
            }
            return candidate;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedRoom {
    pub email: String,
    pub display_name: Option<String>,
}

impl SelectedRoom {
    pub fn label(&self) -> &str {
        if let Some(ref name) = self.display_name {
            let trimmed = name.trim();
            if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case(&self.email) {
                return trimmed;
            }
        }
        self.email.as_str()
    }
}

#[derive(Debug, Clone)]
pub enum EditorAction {
    None,
    Cancel,
    Submit(EventDraft),
}

#[derive(Debug, Clone)]
pub struct EventEditorState {
    pub editing_event: Option<CalendarEvent>,
    pub writable_calendars: Vec<(String, String)>, // (id, summary)
    pub calendar_idx: usize,
    pub active_field: EditorField,
    pub title: TextInput,
    pub all_day: bool,
    pub start_date: TextInput,
    pub start_time: TextInput,
    pub end_date: TextInput,
    pub end_time: TextInput,
    pub location: TextInput,
    pub enable_rooms: bool,
    pub room_list: Vec<SelectedRoom>,
    pub rooms: TextInput,
    pub room_ac_selected: usize,
    pub room_ac_active: bool,
    pub guest_list: Vec<String>,
    pub guests: TextInput,
    pub guest_ac_selected: usize,
    pub guest_ac_active: bool,
    pub add_meet: bool,
    pub reminder: TextInput, // "default", "none", or minutes
    pub description: TextInput,
    pub error: Option<String>,
}

impl EventEditorState {
    pub fn new_event(
        calendars: &[CalendarInfo],
        date: NaiveDate,
        hour: u8,
    ) -> Self {
        let writable = writable_calendar_list(calendars);
        let start_h = hour.min(22);
        let end_h = (start_h + 1).min(23);
        Self {
            editing_event: None,
            writable_calendars: writable,
            calendar_idx: 0,
            active_field: EditorField::Title,
            title: TextInput::new(""),
            all_day: false,
            start_date: TextInput::new(date.format("%Y-%m-%d").to_string()),
            start_time: TextInput::new(format!("{start_h:02}:00")),
            end_date: TextInput::new(date.format("%Y-%m-%d").to_string()),
            end_time: TextInput::new(format!("{end_h:02}:00")),
            location: TextInput::new(""),
            enable_rooms: true,
            room_list: Vec::new(),
            rooms: TextInput::new(""),
            room_ac_selected: 0,
            room_ac_active: false,
            guest_list: Vec::new(),
            guests: TextInput::new(""),
            guest_ac_selected: 0,
            guest_ac_active: false,
            add_meet: false,
            reminder: TextInput::new("default"),
            description: TextInput::new(""),
            error: None,
        }
    }

    pub fn from_event(calendars: &[CalendarInfo], ev: CalendarEvent) -> Self {
        let mut writable = writable_calendar_list(calendars);
        if !writable.iter().any(|(id, _)| id == &ev.calendar_id) {
            writable.insert(0, (ev.calendar_id.clone(), ev.calendar_name.clone()));
        }
        let calendar_idx = writable
            .iter()
            .position(|(id, _)| id == &ev.calendar_id)
            .unwrap_or(0);

        let all_day = ev.is_all_day();
        let (sd, st, ed, et) = match (&ev.start, &ev.end) {
            (EventTime::AllDay(s), EventTime::AllDay(e)) => {
                let last = e.pred_opt().unwrap_or(*s).max(*s);
                (
                    s.format("%Y-%m-%d").to_string(),
                    "09:00".to_string(),
                    last.format("%Y-%m-%d").to_string(),
                    "10:00".to_string(),
                )
            }
            (EventTime::DateTime(s), EventTime::DateTime(e)) => (
                s.format("%Y-%m-%d").to_string(),
                s.format("%H:%M").to_string(),
                e.format("%Y-%m-%d").to_string(),
                e.format("%H:%M").to_string(),
            ),
            _ => (
                ev.start.date().format("%Y-%m-%d").to_string(),
                "09:00".to_string(),
                ev.end.date().format("%Y-%m-%d").to_string(),
                "10:00".to_string(),
            ),
        };

        let room_list: Vec<SelectedRoom> = ev
            .room_resources()
            .into_iter()
            .map(|a| SelectedRoom {
                email: a.email.clone(),
                display_name: a.display_name.clone(),
            })
            .collect();

        let guest_list: Vec<String> = ev
            .guests()
            .into_iter()
            .map(|a| a.email.clone())
            .collect();

        let reminder = if ev.reminders_use_default {
            "default".to_string()
        } else if let Some(first) = ev.reminders_overrides.first() {
            first.minutes.to_string()
        } else {
            "none".to_string()
        };

        let title_str = if ev.summary == "(No title)" {
            String::new()
        } else {
            ev.summary.clone()
        };

        Self {
            title: TextInput::new(title_str),
            all_day,
            start_date: TextInput::new(sd),
            start_time: TextInput::new(st),
            end_date: TextInput::new(ed),
            end_time: TextInput::new(et),
            location: TextInput::new(ev.location.clone().unwrap_or_default()),
            enable_rooms: true,
            room_list,
            rooms: TextInput::new(""),
            room_ac_selected: 0,
            room_ac_active: false,
            guest_list,
            guests: TextInput::new(""),
            guest_ac_selected: 0,
            guest_ac_active: false,
            add_meet: ev.has_meet(),
            reminder: TextInput::new(reminder),
            description: TextInput::new(ev.sanitized_description().unwrap_or_default()),
            calendar_idx,
            writable_calendars: writable,
            active_field: EditorField::Title,
            editing_event: Some(ev),
            error: None,
        }
    }

    pub fn with_rooms_enabled(mut self, enabled: bool) -> Self {
        self.enable_rooms = enabled;
        if !enabled && self.active_field == EditorField::Rooms {
            self.active_field = EditorField::Guests;
        }
        self
    }

    pub fn add_room(&mut self, email: &str, display_name: Option<String>) -> bool {
        let trimmed = email.trim();
        if trimmed.is_empty() {
            return false;
        }
        let clean_name = display_name.and_then(|n| {
            let t = n.trim();
            if t.is_empty() || t.eq_ignore_ascii_case(trimmed) {
                None
            } else {
                Some(t.to_string())
            }
        });
        if let Some(existing) = self
            .room_list
            .iter_mut()
            .find(|r| r.email.eq_ignore_ascii_case(trimmed))
        {
            if existing.display_name.is_none() && clean_name.is_some() {
                existing.display_name = clean_name;
            }
            return true;
        }
        self.room_list.push(SelectedRoom {
            email: trimmed.to_string(),
            display_name: clean_name,
        });
        true
    }

    pub fn pop_last_room(&mut self) -> bool {
        self.room_list.pop().is_some()
    }

    pub fn commit_typed_rooms(&mut self) -> bool {
        let has_email = self
            .rooms
            .value
            .split(',')
            .map(str::trim)
            .any(|tok| !tok.is_empty() && tok.contains('@'));
        if !has_email {
            return false;
        }
        let tokens: Vec<String> = self
            .rooms
            .value
            .split(',')
            .map(str::trim)
            .filter(|tok| !tok.is_empty() && tok.contains('@'))
            .map(str::to_string)
            .collect();
        for tok in tokens {
            self.add_room(&tok, None);
        }
        self.rooms = TextInput::new("");
        self.room_ac_selected = 0;
        self.room_ac_active = false;
        self.error = None;
        true
    }

    pub fn current_time_window(&self) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
        let sd = NaiveDate::parse_from_str(self.start_date.value.trim(), "%Y-%m-%d").ok()?;
        let ed = NaiveDate::parse_from_str(self.end_date.value.trim(), "%Y-%m-%d").ok()?;
        if self.all_day {
            if ed < sd {
                return None;
            }
            let exclusive_end = ed.succ_opt()?;
            let to_utc = |d: NaiveDate| {
                let naive = d.and_hms_opt(0, 0, 0)?;
                Local
                    .from_local_datetime(&naive)
                    .single()
                    .or_else(|| Local.from_local_datetime(&naive).earliest())
                    .map(|dt| dt.with_timezone(&Utc))
            };
            let s = to_utc(sd)?;
            let e = to_utc(exclusive_end)?;
            (e > s).then_some((s, e))
        } else {
            let st = NaiveTime::parse_from_str(self.start_time.value.trim(), "%H:%M").ok()?;
            let et = NaiveTime::parse_from_str(self.end_time.value.trim(), "%H:%M").ok()?;
            let sdt = Local
                .from_local_datetime(&sd.and_time(st))
                .single()
                .or_else(|| Local.from_local_datetime(&sd.and_time(st)).earliest())?;
            let edt = Local
                .from_local_datetime(&ed.and_time(et))
                .single()
                .or_else(|| Local.from_local_datetime(&ed.and_time(et)).earliest())?;
            let s = sdt.with_timezone(&Utc);
            let e = edt.with_timezone(&Utc);
            (e > s).then_some((s, e))
        }
    }

    pub fn selected_calendar_name(&self) -> &str {
        self.writable_calendars
            .get(self.calendar_idx)
            .map(|(_, name)| name.as_str())
            .unwrap_or("Primary")
    }

    pub fn add_guest(&mut self, email: &str) -> bool {
        let trimmed = email.trim();
        if trimmed.is_empty() {
            return false;
        }
        if !self
            .guest_list
            .iter()
            .any(|g| g.eq_ignore_ascii_case(trimmed))
        {
            self.guest_list.push(trimmed.to_string());
        }
        true
    }

    pub fn pop_last_guest(&mut self) -> bool {
        self.guest_list.pop().is_some()
    }

    pub fn commit_typed_guests(&mut self) -> bool {
        let has_email = self
            .guests
            .value
            .split(',')
            .map(str::trim)
            .any(|tok| !tok.is_empty() && tok.contains('@'));
        if !has_email {
            return false;
        }
        let tokens: Vec<String> = self
            .guests
            .value
            .split(',')
            .map(str::trim)
            .filter(|tok| !tok.is_empty())
            .map(str::to_string)
            .collect();
        for tok in tokens {
            self.add_guest(&tok);
        }
        self.guests = TextInput::new("");
        self.guest_ac_selected = 0;
        self.guest_ac_active = false;
        self.error = None;
        true
    }

    pub fn handle_key(&mut self, ev: KeyEvent) -> EditorAction {
        if ev.code == KeyCode::Esc {
            return EditorAction::Cancel;
        }
        if ev.modifiers.contains(KeyModifiers::CONTROL) && ev.code == KeyCode::Char('s') {
            return match self.validate_and_build_draft() {
                Ok(draft) => EditorAction::Submit(draft),
                Err(msg) => {
                    self.error = Some(msg);
                    EditorAction::None
                }
            };
        }
        match ev.code {
            KeyCode::Tab | KeyCode::Down => {
                self.active_field = self.active_field.next(self.all_day, self.enable_rooms);
                self.room_ac_selected = 0;
                self.room_ac_active = false;
                self.guest_ac_selected = 0;
                self.guest_ac_active = false;
                return EditorAction::None;
            }
            KeyCode::BackTab | KeyCode::Up => {
                self.active_field = self.active_field.prev(self.all_day, self.enable_rooms);
                self.room_ac_selected = 0;
                self.room_ac_active = false;
                self.guest_ac_selected = 0;
                self.guest_ac_active = false;
                return EditorAction::None;
            }
            KeyCode::Enter => {
                if matches!(self.active_field, EditorField::AllDay | EditorField::AddMeet) {
                    self.toggle_bool_field();
                    return EditorAction::None;
                }
                return match self.validate_and_build_draft() {
                    Ok(draft) => EditorAction::Submit(draft),
                    Err(msg) => {
                        self.error = Some(msg);
                        EditorAction::None
                    }
                };
            }
            _ => {}
        }

        self.error = None;
        match self.active_field {
            EditorField::Calendar => {
                if self.editing_event.is_none() && !self.writable_calendars.is_empty() {
                    match ev.code {
                        KeyCode::Left | KeyCode::Char('h') => {
                            self.calendar_idx = if self.calendar_idx == 0 {
                                self.writable_calendars.len() - 1
                            } else {
                                self.calendar_idx - 1
                            };
                        }
                        KeyCode::Right | KeyCode::Char('l') | KeyCode::Char(' ') => {
                            self.calendar_idx =
                                (self.calendar_idx + 1) % self.writable_calendars.len();
                        }
                        _ => {}
                    }
                }
            }
            EditorField::AllDay | EditorField::AddMeet => {
                if ev.code == KeyCode::Char(' ') {
                    self.toggle_bool_field();
                }
            }
            EditorField::Title => {
                self.title.handle_key(ev);
            }
            EditorField::StartDate => {
                self.start_date.handle_key(ev);
            }
            EditorField::StartTime => {
                self.start_time.handle_key(ev);
            }
            EditorField::EndDate => {
                self.end_date.handle_key(ev);
            }
            EditorField::EndTime => {
                self.end_time.handle_key(ev);
            }
            EditorField::Location => {
                self.location.handle_key(ev);
            }
            EditorField::Rooms => {
                self.rooms.handle_key(ev);
            }
            EditorField::Guests => {
                self.guests.handle_key(ev);
            }
            EditorField::Reminder => {
                self.reminder.handle_key(ev);
            }
            EditorField::Description => {
                self.description.handle_key(ev);
            }
        }
        EditorAction::None
    }

    fn toggle_bool_field(&mut self) {
        match self.active_field {
            EditorField::AllDay => self.all_day = !self.all_day,
            EditorField::AddMeet => self.add_meet = !self.add_meet,
            _ => {}
        }
    }

    pub fn validate_and_build_draft(&self) -> Result<EventDraft, String> {
        let title = self.title.value.trim();
        if title.is_empty() {
            return Err("Title is required.".into());
        }
        let calendar_id = self
            .writable_calendars
            .get(self.calendar_idx)
            .map(|(id, _)| id.clone())
            .unwrap_or_else(|| "primary".to_string());

        let sd = NaiveDate::parse_from_str(self.start_date.value.trim(), "%Y-%m-%d")
            .map_err(|_| "Start Date must use YYYY-MM-DD format.".to_string())?;
        let ed = NaiveDate::parse_from_str(self.end_date.value.trim(), "%Y-%m-%d")
            .map_err(|_| "End Date must use YYYY-MM-DD format.".to_string())?;

        let (start, end) = if self.all_day {
            if ed < sd {
                return Err("End Date cannot be before Start Date.".into());
            }
            let exclusive_end = ed
                .succ_opt()
                .ok_or_else(|| "End Date is out of range.".to_string())?;
            (EventTime::AllDay(sd), EventTime::AllDay(exclusive_end))
        } else {
            let st = NaiveTime::parse_from_str(self.start_time.value.trim(), "%H:%M")
                .map_err(|_| "Start Time must use HH:MM (24h) format.".to_string())?;
            let et = NaiveTime::parse_from_str(self.end_time.value.trim(), "%H:%M")
                .map_err(|_| "End Time must use HH:MM (24h) format.".to_string())?;
            let sdt = Local
                .from_local_datetime(&sd.and_time(st))
                .single()
                .or_else(|| Local.from_local_datetime(&sd.and_time(st)).earliest())
                .ok_or_else(|| "Invalid local start datetime.".to_string())?;
            let edt = Local
                .from_local_datetime(&ed.and_time(et))
                .single()
                .or_else(|| Local.from_local_datetime(&ed.and_time(et)).earliest())
                .ok_or_else(|| "Invalid local end datetime.".to_string())?;
            if edt <= sdt {
                return Err("End date/time must be after Start date/time.".into());
            }
            (EventTime::DateTime(sdt), EventTime::DateTime(edt))
        };

        let rem_str = self.reminder.value.trim().to_ascii_lowercase();
        let (use_default_reminder, reminder_minutes) = if rem_str.is_empty() || rem_str == "default"
        {
            (true, None)
        } else if rem_str == "none" || rem_str == "off" {
            (false, None)
        } else {
            let mins = rem_str
                .parse::<u32>()
                .map_err(|_| "Reminder must be 'default', 'none', or minutes (e.g. 10).".to_string())?;
            (false, Some(mins))
        };

        let mut rooms: Vec<String> = self.room_list.iter().map(|r| r.email.clone()).collect();
        for tok in self
            .rooms
            .value
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if !tok.contains('@') {
                return Err(
                    "Select a room from suggestions or enter a room resource email.".into(),
                );
            }
            if !rooms.iter().any(|r| r.eq_ignore_ascii_case(tok)) {
                rooms.push(tok.to_string());
            }
        }

        let mut attendees: Vec<String> = self.guest_list.clone();
        for tok in self
            .guests
            .value
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if !attendees.iter().any(|e| e.eq_ignore_ascii_case(tok)) {
                attendees.push(tok.to_string());
            }
        }

        let location = {
            let l = self.location.value.trim();
            if l.is_empty() {
                None
            } else {
                Some(l.to_string())
            }
        };
        let description = {
            let d = self.description.value.trim();
            if d.is_empty() {
                None
            } else {
                Some(d.to_string())
            }
        };

        Ok(EventDraft {
            calendar_id,
            summary: title.to_string(),
            start,
            end,
            location,
            description,
            attendees,
            rooms,
            add_google_meet: self.add_meet,
            use_default_reminder,
            reminder_minutes,
            send_updates: SendUpdates::None,
        })
    }
}

fn writable_calendar_list(calendars: &[CalendarInfo]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = calendars
        .iter()
        .filter(|c| matches!(c.access_role.as_str(), "owner" | "writer"))
        .map(|c| (c.id.clone(), c.summary.clone()))
        .collect();
    if out.is_empty() {
        out.push(("primary".to_string(), "Primary".to_string()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_input_handles_japanese_cjk_safely() {
        let mut input = TextInput::new("会議");
        input.move_left();
        input.insert_char('室');
        assert_eq!(input.value, "会室議");
        input.backspace();
        assert_eq!(input.value, "会議");
        input.delete();
        assert_eq!(input.value, "会");
    }

    #[test]
    fn editor_validates_dates_and_builds_all_day_draft() {
        let mut editor = EventEditorState::new_event(
            &[],
            NaiveDate::from_ymd_opt(2026, 12, 23).unwrap(),
            10,
        );
        editor.title = TextInput::new("Holiday");
        editor.all_day = true;
        let draft = editor.validate_and_build_draft().unwrap();
        assert_eq!(
            draft.start,
            EventTime::AllDay(NaiveDate::from_ymd_opt(2026, 12, 23).unwrap())
        );
        assert_eq!(
            draft.end,
            EventTime::AllDay(NaiveDate::from_ymd_opt(2026, 12, 24).unwrap())
        );
    }

    #[test]
    fn editor_stacks_guests_dedups_and_merges_pending_input() {
        use crate::model::{Attendee, EventType, ResponseStatus};

        let today = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
        let ev = CalendarEvent {
            id: "e1".into(),
            calendar_id: "primary".into(),
            calendar_name: "Primary".into(),
            calendar_color_index: 0,
            summary: "Sync".into(),
            description: None,
            location: None,
            start: EventTime::AllDay(today),
            end: EventTime::AllDay(today.succ_opt().unwrap()),
            html_link: None,
            color_id: None,
            creator: None,
            organizer: None,
            updated: None,
            attendees: vec![Attendee {
                email: "alice@example.com".into(),
                display_name: Some("Alice".into()),
                organizer: false,
                is_self: false,
                resource: false,
                optional: false,
                response_status: ResponseStatus::Accepted,
                comment: None,
            }],
            conference: None,
            reminders_use_default: true,
            reminders_overrides: vec![],
            resolved_reminders: vec![],
            recurrence: vec![],
            recurring_event_id: None,
            event_type: EventType::Default,
            working_location: None,
        };

        let mut editor = EventEditorState::from_event(&[], ev);
        assert_eq!(editor.guest_list, vec!["alice@example.com"]);
        assert_eq!(editor.guests.value, "");

        assert!(editor.add_guest("ALICE@example.com"));
        assert_eq!(editor.guest_list.len(), 1);
        assert!(editor.add_guest("bob@example.com"));
        assert_eq!(
            editor.guest_list,
            vec!["alice@example.com", "bob@example.com"]
        );

        editor.guests = TextInput::new("carol@example.com, dave@example.com");
        assert!(editor.commit_typed_guests());
        assert_eq!(editor.guests.value, "");
        assert_eq!(editor.guest_list.len(), 4);

        assert!(editor.pop_last_guest());
        assert_eq!(
            editor.guest_list,
            vec![
                "alice@example.com",
                "bob@example.com",
                "carol@example.com"
            ]
        );

        // Uncommitted email remaining in input is merged without duplicates on save.
        editor.guests = TextInput::new("bob@example.com, eve@example.com");
        let draft = editor.validate_and_build_draft().unwrap();
        assert_eq!(
            draft.attendees,
            vec![
                "alice@example.com",
                "bob@example.com",
                "carol@example.com",
                "eve@example.com"
            ]
        );
    }

    #[test]
    fn editor_handles_rooms_enable_flag_and_validation() {
        use crate::model::{Attendee, EventType, ResponseStatus};

        let today = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
        let ev = CalendarEvent {
            id: "ev-room".into(),
            calendar_id: "primary".into(),
            calendar_name: "Primary".into(),
            calendar_color_index: 0,
            summary: "Room Sync".into(),
            description: None,
            location: Some("Tokyo HQ".into()),
            start: EventTime::AllDay(today),
            end: EventTime::AllDay(today.succ_opt().unwrap()),
            html_link: None,
            color_id: None,
            creator: None,
            organizer: None,
            updated: None,
            attendees: vec![Attendee {
                email: "r1@resource.calendar.google.com".into(),
                display_name: Some("Room 1".into()),
                organizer: false,
                is_self: false,
                resource: true,
                optional: false,
                response_status: ResponseStatus::Accepted,
                comment: None,
            }],
            conference: None,
            reminders_use_default: true,
            reminders_overrides: vec![],
            resolved_reminders: vec![],
            recurrence: vec![],
            recurring_event_id: None,
            event_type: EventType::Default,
            working_location: None,
        };

        let mut editor = EventEditorState::from_event(&[], ev);
        assert_eq!(editor.room_list.len(), 1);
        assert_eq!(editor.room_list[0].label(), "Room 1");
        assert!(editor.add_room("R1@resource.calendar.google.com", None));
        assert_eq!(editor.room_list.len(), 1);
        assert!(editor.add_room("r2@resource.calendar.google.com", Some("Room 2".into())));
        assert_eq!(editor.room_list.len(), 2);
        assert!(editor.pop_last_room());
        assert_eq!(editor.room_list.len(), 1);

        // Non-email leftover text in Rooms is rejected on save.
        editor.rooms = TextInput::new("partial-room-query");
        assert!(editor.validate_and_build_draft().is_err());

        // Disabling rooms skips Rooms in field traversal while keeping existing room_list intact.
        editor.rooms = TextInput::new("");
        editor = editor.with_rooms_enabled(false);
        assert_eq!(
            EditorField::Location.next(false, false),
            EditorField::Guests
        );
        assert_eq!(
            EditorField::Guests.prev(false, false),
            EditorField::Location
        );
        let draft = editor.validate_and_build_draft().unwrap();
        assert_eq!(draft.rooms, vec!["r1@resource.calendar.google.com"]);
    }
}
