pub mod actions;
pub mod contacts;
pub mod editor;
pub mod layout_calc;
pub mod rooms;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveTime, TimeZone, Utc};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use tokio::sync::mpsc;

use crate::api::CalendarBackend;
use crate::config::{Action, AppConfig, Keymap, PendingChord, Theme, ThemePreset};
use crate::model::{
    CalendarEvent, CalendarInfo, ContactCandidate, EventDraft, GeminiNotesState, ResponseStatus,
    RoomAvailability, RoomCandidate, SendUpdates, ViewMode, WorkingLocationKind,
};

use editor::{EventEditorState, TextInput};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusPane {
    Calendar,
    Sidebar,
}

#[derive(Debug, Clone)]
pub struct DetailState {
    pub event_id: String,
    pub calendar_id: String,
    pub scroll: u16,
    pub gemini_state: GeminiNotesState,
}

#[derive(Debug, Clone)]
pub struct SearchState {
    pub input: TextInput,
    pub selected_idx: usize,
}

#[derive(Debug, Clone)]
pub struct WorkingLocationModalState {
    pub date: NaiveDate,
    pub existing_id: Option<String>,
    pub selected: usize, // 0=Home, 1=Office, 2=Custom, 3=Clear
    pub custom_input: TextInput,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ThemePickerState {
    pub selected_idx: usize,
    pub original_theme: Theme,
}

#[derive(Debug, Clone)]
pub struct ConfirmSendInvitesState {
    pub editor: Box<EventEditorState>,
    pub draft: EventDraft,
    pub is_new: bool,
    pub external_guests: Vec<String>,
    pub selected: usize, // 0 = Send (All), 1 = Don't send (None), 2 = Back to editor
}

#[derive(Debug, Clone)]
pub struct ConfirmExternalGuestsState {
    pub editor: Box<EventEditorState>,
    pub draft: EventDraft,
    pub is_new: bool,
    pub external_guests: Vec<String>,
    pub selected: usize, // 0 = Continue editing (safe default), 1 = Invite all guests
}

#[derive(Debug, Clone)]
pub struct AddUserModalState {
    pub input: TextInput,
    pub selected_idx: usize,
    pub candidate_focused: bool,
}

impl AddUserModalState {
    pub fn new() -> Self {
        Self {
            input: TextInput::new(""),
            selected_idx: 0,
            candidate_focused: false,
        }
    }
}

impl Default for AddUserModalState {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Default)]
pub struct ContactSearchState {
    pub pending: Option<(String, Instant)>,
    pub cache: HashMap<String, Vec<ContactCandidate>>,
    pub in_flight_query: Option<String>,
}

type TimeWindow = (DateTime<Utc>, DateTime<Utc>);

#[derive(Debug, Clone, Default)]
pub struct RoomFreeBusyState {
    pub cache: HashMap<TimeWindow, HashMap<String, RoomAvailability>>,
    pub pending: Option<(TimeWindow, Vec<String>, Instant)>,
    pub in_flight_window: Option<TimeWindow>,
}

#[derive(Debug, Clone)]
pub enum ActiveModal {
    None,
    Detail(DetailState),
    Editor(Box<EventEditorState>),
    ConfirmDelete {
        calendar_id: String,
        event_id: String,
        title: String,
    },
    ConfirmSendInvites(ConfirmSendInvitesState),
    ConfirmExternalGuests(ConfirmExternalGuestsState),
    AddUserCalendar(AddUserModalState),
    WorkingLocation(WorkingLocationModalState),
    ThemePicker(ThemePickerState),
    Search(SearchState),
    Help {
        scroll: u16,
    },
}

#[derive(Debug, Clone)]
pub struct ToastMessage {
    pub text: String,
    pub is_error: bool,
    pub expires_at: Instant,
}

pub enum BgResult {
    CalendarsLoaded(Result<Vec<CalendarInfo>, String>),
    EventsLoaded {
        calendar_id: String,
        window: (NaiveDate, NaiveDate),
        result: Result<(Vec<CalendarEvent>, Vec<crate::model::Reminder>), String>,
    },
    MasterRecurrenceLoaded {
        event_id: String,
        recurrence: Vec<String>,
    },
    GeminiNotesLoaded {
        meeting_code: String,
        state: GeminiNotesState,
    },
    GeminiNotesUpdated {
        meeting_code: String,
        result: Result<GeminiNotesState, String>,
    },
    EventSaved {
        is_new: bool,
        had_guests: bool,
        send_updates: SendUpdates,
        result: Result<CalendarEvent, String>,
    },
    EventDeleted {
        calendar_id: String,
        event_id: String,
        result: Result<(), String>,
    },
    RsvpUpdated {
        result: Result<CalendarEvent, String>,
    },
    ExtraCalendarFetched {
        email: String,
        result: Result<(Vec<CalendarEvent>, Vec<crate::model::Reminder>), String>,
    },
    WorkingLocationUpdated {
        calendar_id: String,
        cleared_ids: Vec<String>,
        result: Result<Option<CalendarEvent>, String>,
    },
    PeopleSearchLoaded {
        query: String,
        results: Vec<ContactCandidate>,
    },
    RoomFreeBusyLoaded {
        window: TimeWindow,
        result: Result<HashMap<String, RoomAvailability>, String>,
    },
}

pub struct App {
    pub config: AppConfig,
    pub theme: Theme,
    pub keymap: Keymap,
    pub backend: Arc<dyn CalendarBackend>,
    pub bg_tx: mpsc::UnboundedSender<BgResult>,
    pub bg_rx: mpsc::UnboundedReceiver<BgResult>,

    pub calendars: Vec<CalendarInfo>,
    pub events: Vec<CalendarEvent>,
    pub fetched_window: Option<(NaiveDate, NaiveDate)>,
    pub today: NaiveDate,
    pub selected_date: NaiveDate,
    pub selected_event_key: Option<(String, String)>, // (calendar_id, event_id)
    pub selected_hour: u8,
    pub scroll_hour: u8,
    pub view_mode: ViewMode,
    pub multi_user_columns: bool,
    pub day_user_scroll: usize,
    pub show_sidebar: bool,
    pub sidebar_drawer_open: bool,
    pub terminal_width: u16,
    pub terminal_height: u16,
    pub sidebar_cursor: usize,
    pub focus: FocusPane,
    pub modal: ActiveModal,
    pub chord: PendingChord,
    pub toast: Option<ToastMessage>,
    pub in_flight: usize,
    pub spinner_tick: usize,
    pub gemini_cache: HashMap<String, GeminiNotesState>,
    pub master_rrule_cache: HashMap<String, Vec<String>>,
    pub contacts: ContactSearchState,
    pub room_free_busy: RoomFreeBusyState,
    pub should_quit: bool,
}

impl App {
    pub fn new(
        config: AppConfig,
        theme: Theme,
        keymap: Keymap,
        backend: Arc<dyn CalendarBackend>,
        initial_warnings: Vec<String>,
    ) -> Self {
        let today = Local::now().date_naive();
        let scroll_hour = config.work_day_start_hour.min(18);
        let view_mode = ViewMode::from(config.default_view);
        let (bg_tx, bg_rx) = mpsc::unbounded_channel();

        let toast = initial_warnings.first().map(|w| ToastMessage {
            text: format!("Config warning: {w}"),
            is_error: true,
            expires_at: Instant::now() + Duration::from_secs(7),
        });

        Self {
            config,
            theme,
            keymap,
            backend,
            bg_tx,
            bg_rx,
            calendars: Vec::new(),
            events: Vec::new(),
            fetched_window: None,
            today,
            selected_date: today,
            selected_event_key: None,
            selected_hour: scroll_hour,
            scroll_hour,
            view_mode,
            multi_user_columns: false,
            day_user_scroll: 0,
            show_sidebar: true,
            sidebar_drawer_open: false,
            terminal_width: 140,
            terminal_height: 42,
            sidebar_cursor: 0,
            focus: FocusPane::Calendar,
            modal: ActiveModal::None,
            chord: PendingChord::default(),
            toast,
            in_flight: 0,
            spinner_tick: 0,
            gemini_cache: HashMap::new(),
            master_rrule_cache: HashMap::new(),
            contacts: ContactSearchState::default(),
            room_free_busy: RoomFreeBusyState::default(),
            should_quit: false,
        }
    }

    pub fn set_toast(&mut self, text: impl Into<String>, is_error: bool) {
        self.toast = Some(ToastMessage {
            text: text.into(),
            is_error,
            expires_at: Instant::now() + Duration::from_secs(if is_error { 6 } else { 3 }),
        });
    }

    pub fn clear_expired_toast(&mut self) {
        if let Some(ref t) = self.toast
            && Instant::now() > t.expires_at
        {
            self.toast = None;
        }
    }

    pub fn visible_calendar_ids(&self) -> Vec<&str> {
        self.calendars
            .iter()
            .filter(|c| c.visible)
            .map(|c| c.id.as_str())
            .collect()
    }

    pub fn visible_calendars(&self) -> Vec<&CalendarInfo> {
        self.calendars.iter().filter(|c| c.visible).collect()
    }

    pub fn is_narrow_terminal(&self) -> bool {
        self.terminal_width < crate::config::SIDEBAR_INLINE_MIN_WIDTH
    }

    pub fn drawer_sidebar_width(&self, total_width: u16) -> u16 {
        let cap = total_width
            .saturating_sub(4)
            .min(crate::config::MAX_SIDEBAR_WIDTH);
        let min_w = crate::config::MIN_SIDEBAR_WIDTH
            .min(cap)
            .max(total_width.min(18));
        self.config.sidebar_width.clamp(min_w, cap.max(min_w))
    }

    pub fn on_resize(&mut self, width: u16, height: u16) {
        self.terminal_width = width;
        self.terminal_height = height;
        if width >= crate::config::SIDEBAR_INLINE_MIN_WIDTH {
            self.sidebar_drawer_open = false;
        } else if !self.sidebar_drawer_open && self.focus == FocusPane::Sidebar {
            self.focus = FocusPane::Calendar;
        }
    }

    pub fn effective_sidebar_width(&self, total_width: u16) -> u16 {
        let max_w = total_width
            .saturating_sub(40)
            .clamp(crate::config::MIN_SIDEBAR_WIDTH, crate::config::MAX_SIDEBAR_WIDTH);
        self.config
            .sidebar_width
            .clamp(crate::config::MIN_SIDEBAR_WIDTH, max_w)
    }

    pub fn events_on_date(&self, date: NaiveDate) -> Vec<&CalendarEvent> {
        let visible_ids: Vec<&str> = self.visible_calendar_ids();
        let mut list: Vec<&CalendarEvent> = self
            .events
            .iter()
            .filter(|e| visible_ids.contains(&e.calendar_id.as_str()))
            .filter(|e| !e.is_working_location())
            .filter(|e| layout_calc::event_occurs_on_date(e, date))
            .collect();
        list.sort_by_key(|e| (e.start.sort_key(), e.summary.as_str()));
        list
    }

    pub fn working_locations_on_date(&self, date: NaiveDate) -> Vec<&CalendarEvent> {
        let visible_ids: Vec<&str> = self.visible_calendar_ids();
        let mut list: Vec<&CalendarEvent> = self
            .events
            .iter()
            .filter(|e| visible_ids.contains(&e.calendar_id.as_str()))
            .filter(|e| e.is_working_location())
            .filter(|e| layout_calc::event_occurs_on_date(e, date))
            .collect();
        list.sort_by_key(|e| {
            let is_primary = self
                .calendars
                .iter()
                .find(|c| c.id == e.calendar_id)
                .is_some_and(|c| c.primary);
            (!is_primary, e.calendar_color_index, e.start.sort_key())
        });
        list
    }

    pub fn selected_event(&self) -> Option<&CalendarEvent> {
        let day_events = self.events_on_date(self.selected_date);
        if let Some((ref cid, ref eid)) = self.selected_event_key
            && let Some(ev) = day_events
                .iter()
                .find(|e| e.calendar_id == *cid && e.id == *eid)
        {
            return Some(*ev);
        }
        day_events.first().copied()
    }

    pub fn event_by_key(&self, calendar_id: &str, event_id: &str) -> Option<&CalendarEvent> {
        self.events
            .iter()
            .find(|e| e.calendar_id == calendar_id && e.id == event_id)
    }

    pub fn ensure_valid_selection(&mut self) {
        let day_events = self.events_on_date(self.selected_date);
        if let Some((ref cid, ref eid)) = self.selected_event_key
            && day_events
                .iter()
                .any(|e| e.calendar_id == *cid && e.id == *eid)
        {
            return;
        }
        self.selected_event_key = day_events
            .first()
            .map(|e| (e.calendar_id.clone(), e.id.clone()));
    }

    pub fn search_matches(&self, query: &str) -> Vec<&CalendarEvent> {
        let q = query.trim().to_ascii_lowercase();
        let visible_ids: Vec<&str> = self.visible_calendar_ids();
        let mut matches: Vec<&CalendarEvent> = self
            .events
            .iter()
            .filter(|e| visible_ids.contains(&e.calendar_id.as_str()))
            .filter(|e| !e.is_working_location())
            .filter(|e| {
                if q.is_empty() {
                    return true;
                }
                e.summary.to_ascii_lowercase().contains(&q)
                    || e.location
                        .as_deref()
                        .is_some_and(|l| l.to_ascii_lowercase().contains(&q))
                    || e.calendar_name.to_ascii_lowercase().contains(&q)
                    || e.attendees.iter().any(|a| {
                        a.email.to_ascii_lowercase().contains(&q)
                            || a.display_name
                                .as_deref()
                                .is_some_and(|n| n.to_ascii_lowercase().contains(&q))
                    })
            })
            .collect();
        matches.sort_by_key(|e| (e.start.sort_key(), e.summary.as_str()));
        matches
    }

    pub fn schedule_people_search(&mut self, query: &str) {
        if !self.config.enable_people_api && !self.config.enable_directory_api {
            self.contacts.pending = None;
            return;
        }
        let q = query.trim().to_lowercase();
        if q.is_empty() || self.contacts.cache.contains_key(&q) {
            self.contacts.pending = None;
            return;
        }
        self.contacts.pending = Some((q, Instant::now() + Duration::from_millis(200)));
    }

    pub fn tick_contact_search(&mut self) {
        let Some((q, due)) = self.contacts.pending.as_ref() else {
            return;
        };
        if Instant::now() < *due {
            return;
        }
        let query = q.clone();
        self.contacts.pending = None;
        if self.contacts.cache.contains_key(&query)
            || self.contacts.in_flight_query.as_deref() == Some(query.as_str())
        {
            return;
        }
        self.contacts.in_flight_query = Some(query.clone());
        let backend = self.backend.clone();
        let tx = self.bg_tx.clone();
        tokio::spawn(async move {
            let results = backend.search_people(&query).await.unwrap_or_default();
            let _ = tx.send(BgResult::PeopleSearchLoaded { query, results });
        });
    }

    pub fn is_contact_search_loading(&self, query: &str) -> bool {
        if !self.config.enable_people_api && !self.config.enable_directory_api {
            return false;
        }
        let q = query.trim().to_lowercase();
        if q.is_empty() || self.contacts.cache.contains_key(&q) {
            return false;
        }
        self.contacts.in_flight_query.as_deref() == Some(q.as_str())
            || self
                .contacts
                .pending
                .as_ref()
                .is_some_and(|(pending, _)| pending == &q)
    }

    fn remote_contacts_for_query(&self, query: &str) -> Vec<ContactCandidate> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        self.contacts.cache.get(&q).cloned().unwrap_or_default()
    }

    pub fn add_user_candidates(&self, query: &str) -> Vec<ContactCandidate> {
        let local = contacts::collect_local_contacts(&self.calendars, &self.events);
        let remote = self.remote_contacts_for_query(query);
        let exclude: Vec<String> = self.calendars.iter().map(|c| c.id.clone()).collect();
        contacts::merge_and_filter_contacts(&local, &remote, query, &exclude, 6)
    }

    pub fn guest_candidates(&self, editor: &EventEditorState) -> Vec<ContactCandidate> {
        let query = editor.guests.value.trim();
        if query.is_empty() {
            return Vec::new();
        }
        let local = contacts::collect_local_contacts(&self.calendars, &self.events);
        let remote = self.remote_contacts_for_query(query);
        contacts::merge_and_filter_contacts(&local, &remote, query, &editor.guest_list, 5)
    }

    pub fn known_rooms(&self) -> Vec<RoomCandidate> {
        rooms::collect_known_rooms(&self.config.rooms, &self.calendars, &self.events)
    }

    pub fn room_candidates(&self, editor: &EventEditorState) -> Vec<RoomCandidate> {
        let all = self.known_rooms();
        let exclude: Vec<String> = editor.room_list.iter().map(|r| r.email.clone()).collect();
        let avail = editor
            .current_time_window()
            .and_then(|w| self.room_free_busy.cache.get(&w));
        rooms::filter_rooms(&all, editor.rooms.value.trim(), &exclude, avail, 6)
    }

    pub fn schedule_room_free_busy(&mut self) {
        if !self.config.enable_rooms {
            self.room_free_busy.pending = None;
            return;
        }
        let Some(window) = (match &self.modal {
            ActiveModal::Editor(editor) if editor.enable_rooms => editor.current_time_window(),
            _ => None,
        }) else {
            self.room_free_busy.pending = None;
            return;
        };
        let ids: Vec<String> = rooms::filter_rooms(&self.known_rooms(), "", &[], None, 250)
            .into_iter()
            .map(|r| r.email)
            .collect();
        let cached = self.room_free_busy.cache.get(&window);
        let missing_ids: Vec<String> = ids
            .into_iter()
            .filter(|id| cached.is_none_or(|map| !map.contains_key(&id.to_lowercase())))
            .collect();
        if missing_ids.is_empty() {
            self.room_free_busy.pending = None;
            return;
        }
        if let Some((pending_win, pending_ids, _)) = self.room_free_busy.pending.as_ref()
            && *pending_win == window
            && *pending_ids == missing_ids
        {
            return;
        }
        self.room_free_busy.pending = Some((
            window,
            missing_ids,
            Instant::now() + Duration::from_millis(200),
        ));
    }

    pub fn tick_room_free_busy(&mut self) {
        let Some((_, _, due)) = self.room_free_busy.pending.as_ref() else {
            return;
        };
        if Instant::now() < *due {
            return;
        }
        let Some((window, ids, _)) = self.room_free_busy.pending.take() else {
            return;
        };
        let cached = self.room_free_busy.cache.get(&window);
        let missing_ids: Vec<String> = ids
            .into_iter()
            .filter(|id| cached.is_none_or(|map| !map.contains_key(&id.to_lowercase())))
            .collect();
        if missing_ids.is_empty() || self.room_free_busy.in_flight_window == Some(window) {
            return;
        }
        self.room_free_busy.in_flight_window = Some(window);
        let backend = self.backend.clone();
        let tx = self.bg_tx.clone();
        tokio::spawn(async move {
            let result = backend
                .query_free_busy(window.0, window.1, &missing_ids)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(BgResult::RoomFreeBusyLoaded { window, result });
        });
    }

    pub fn is_room_free_busy_loading(&self, editor: &EventEditorState) -> bool {
        if !self.config.enable_rooms || !editor.enable_rooms || self.known_rooms().is_empty() {
            return false;
        }
        let Some(window) = editor.current_time_window() else {
            return false;
        };
        self.room_free_busy.in_flight_window == Some(window)
            || self
                .room_free_busy
                .pending
                .as_ref()
                .is_some_and(|(pending_win, _, _)| *pending_win == window)
    }

    pub fn room_availability(&self, editor: &EventEditorState, email: &str) -> RoomAvailability {
        let Some(window) = editor.current_time_window() else {
            return RoomAvailability::Unknown;
        };
        self.room_free_busy
            .cache
            .get(&window)
            .and_then(|map| map.get(&email.trim().to_lowercase()))
            .copied()
            .unwrap_or(RoomAvailability::Unknown)
    }

    pub fn my_email(&self) -> Option<String> {
        if let Some(cal) = self
            .calendars
            .iter()
            .find(|c| c.primary && c.id.contains('@'))
        {
            return Some(cal.id.clone());
        }
        for ev in &self.events {
            if let Some(att) = ev.attendees.iter().find(|a| a.is_self && a.email.contains('@')) {
                return Some(att.email.clone());
            }
            if let Some(ref org) = ev.organizer
                && org.is_self
                && org.email.contains('@')
            {
                return Some(org.email.clone());
            }
            if let Some(ref creator) = ev.creator
                && creator.is_self
                && creator.email.contains('@')
            {
                return Some(creator.email.clone());
            }
        }
        None
    }

    pub fn can_rsvp(&self, ev: &CalendarEvent) -> bool {
        if !ev.can_rsvp() {
            return false;
        }
        if let Some(cal) = self.calendars.iter().find(|c| c.id == ev.calendar_id) {
            if cal.is_extra_user {
                return false;
            }
            if !cal.primary && !matches!(cal.access_role.as_str(), "owner" | "writer") {
                return false;
            }
        }
        true
    }

    pub fn start_initial_load(&mut self) {
        self.in_flight += 1;
        let backend = self.backend.clone();
        let tx = self.bg_tx.clone();
        tokio::spawn(async move {
            let res = backend.list_calendars().await.map_err(|e| e.to_string());
            let _ = tx.send(BgResult::CalendarsLoaded(res));
        });
    }

    pub fn visible_time_grid_hours(&self) -> u8 {
        let inner_h = self.terminal_height.saturating_sub(4);
        let (header_rows, all_day_rows) = match self.view_mode {
            ViewMode::Week => {
                let days = layout_calc::week_dates(self.selected_date, self.config.week_start);
                let has_work_loc = days
                    .iter()
                    .any(|d| !self.working_locations_on_date(*d).is_empty());
                let max_all_day = days
                    .iter()
                    .map(|d| {
                        self.events_on_date(*d)
                            .into_iter()
                            .filter(|e| e.is_all_day())
                            .count()
                    })
                    .max()
                    .unwrap_or(0);
                let cap = if inner_h < 14 { 2 } else { 4 };
                let ad = if has_work_loc || max_all_day > 0 {
                    u16::from(has_work_loc) + (max_all_day.min(cap) as u16) + 1
                } else {
                    0
                };
                (1u16, ad)
            }
            ViewMode::Day => {
                let has_work_loc = !self.working_locations_on_date(self.selected_date).is_empty();
                let has_all_day = self
                    .events_on_date(self.selected_date)
                    .into_iter()
                    .any(|e| e.is_all_day());
                let ad = if has_work_loc || has_all_day {
                    u16::from(has_work_loc) + u16::from(has_all_day) + 1
                } else {
                    0
                };
                (u16::from(self.multi_user_columns), ad)
            }
            ViewMode::Month => (1u16, 0u16),
        };
        let grid_h = inner_h.saturating_sub(header_rows + all_day_rows);
        let rph = self.config.rows_per_hour.clamp(2, 6);
        ((grid_h / rph) as u8).clamp(1, 24)
    }

    pub fn max_time_grid_scroll_hour(&self) -> u8 {
        24u8.saturating_sub(self.visible_time_grid_hours()).min(23)
    }

    pub fn desired_window(&self) -> (NaiveDate, NaiveDate) {
        let start = self.selected_date - chrono::Duration::days(45);
        let end = self.selected_date + chrono::Duration::days(45);
        (start, end)
    }

    pub fn fetch_all_visible_events(&mut self, force: bool) {
        let (start, end) = self.desired_window();
        if !force
            && let Some((fs, fe)) = self.fetched_window
            && self.selected_date >= fs + chrono::Duration::days(10)
            && self.selected_date <= fe - chrono::Duration::days(10)
        {
            return;
        }
        self.fetched_window = Some((start, end));
        let min_utc = local_midnight_utc(start);
        let max_utc = local_midnight_utc(end + chrono::Duration::days(1));

        let targets: Vec<(String, String, usize)> = self
            .calendars
            .iter()
            .filter(|c| c.visible)
            .map(|c| (c.id.clone(), c.summary.clone(), c.color_index))
            .collect();

        for (cid, cname, cidx) in targets {
            self.in_flight += 1;
            let backend = self.backend.clone();
            let tx = self.bg_tx.clone();
            tokio::spawn(async move {
                let res = backend
                    .fetch_events(&cid, &cname, cidx, min_utc, max_utc)
                    .await
                    .map(|p| (p.events, p.default_reminders))
                    .map_err(|e| e.to_string());
                let _ = tx.send(BgResult::EventsLoaded {
                    calendar_id: cid,
                    window: (start, end),
                    result: res,
                });
            });
        }
    }

    pub fn fetch_events_for_calendar(&mut self, calendar_id: &str) {
        let Some(cal) = self.calendars.iter().find(|c| c.id == calendar_id) else {
            return;
        };
        let (start, end) = self.fetched_window.unwrap_or_else(|| self.desired_window());
        let min_utc = local_midnight_utc(start);
        let max_utc = local_midnight_utc(end + chrono::Duration::days(1));
        let cid = cal.id.clone();
        let cname = cal.summary.clone();
        let cidx = cal.color_index;
        let is_extra = cal.is_extra_user;

        self.in_flight += 1;
        let backend = self.backend.clone();
        let tx = self.bg_tx.clone();
        tokio::spawn(async move {
            let res = backend
                .fetch_events(&cid, &cname, cidx, min_utc, max_utc)
                .await
                .map(|p| (p.events, p.default_reminders))
                .map_err(|e| e.to_string());
            if is_extra {
                let _ = tx.send(BgResult::ExtraCalendarFetched {
                    email: cid,
                    result: res,
                });
            } else {
                let _ = tx.send(BgResult::EventsLoaded {
                    calendar_id: cid,
                    window: (start, end),
                    result: res,
                });
            }
        });
    }

    pub fn poll_bg_results(&mut self) {
        while let Ok(msg) = self.bg_rx.try_recv() {
            match msg {
                BgResult::CalendarsLoaded(res) => {
                    self.in_flight = self.in_flight.saturating_sub(1);
                    match res {
                        Ok(mut list) => {
                            for cal in &mut list {
                                if self.config.disabled_calendars.contains(&cal.id) {
                                    cal.visible = false;
                                }
                            }
                            // Merge persisted extra colleague calendars if not already present.
                            for extra in &self.config.extra_calendars {
                                if !list.iter().any(|c| c.id.eq_ignore_ascii_case(&extra.email)) {
                                    let idx = list.len();
                                    list.push(CalendarInfo {
                                        id: extra.email.clone(),
                                        summary: extra
                                            .label
                                            .clone()
                                            .unwrap_or_else(|| extra.email.clone()),
                                        primary: false,
                                        access_role: "reader".into(),
                                        background_color: extra.color.clone(),
                                        visible: extra.visible,
                                        is_extra_user: true,
                                        default_reminders: vec![],
                                        color_index: idx,
                                    });
                                }
                            }
                            crate::model::sort_calendars(&mut list);
                            self.calendars = list;
                            self.sidebar_cursor =
                                self.sidebar_cursor.min(self.calendars.len().saturating_sub(1));
                            self.fetch_all_visible_events(true);
                        }
                        Err(e) => self.set_toast(format!("Failed to load calendars: {e}"), true),
                    }
                }
                BgResult::EventsLoaded {
                    calendar_id,
                    result,
                    ..
                }
                | BgResult::ExtraCalendarFetched {
                    email: calendar_id,
                    result,
                } => {
                    self.in_flight = self.in_flight.saturating_sub(1);
                    match result {
                        Ok((mut new_events, default_reminders)) => {
                            if let Some(cal) =
                                self.calendars.iter_mut().find(|c| c.id == calendar_id)
                                && !default_reminders.is_empty()
                            {
                                cal.default_reminders = default_reminders.clone();
                            }
                            // Apply cached master RRULEs if known
                            for ev in &mut new_events {
                                if ev.recurrence.is_empty()
                                    && let Some(ref master_id) = ev.recurring_event_id
                                    && let Some(r) = self.master_rrule_cache.get(master_id)
                                {
                                    ev.recurrence = r.clone();
                                }
                            }
                            self.events.retain(|e| e.calendar_id != calendar_id);
                            self.events.extend(new_events);
                            self.ensure_valid_selection();
                        }
                        Err(e) => self.set_toast(
                            format!("Failed to load {calendar_id}: {e}"),
                            true,
                        ),
                    }
                }
                BgResult::MasterRecurrenceLoaded {
                    event_id,
                    recurrence,
                } => {
                    if let Some(ev) = self.events.iter_mut().find(|e| e.id == event_id) {
                        if let Some(ref master_id) = ev.recurring_event_id {
                            self.master_rrule_cache
                                .insert(master_id.clone(), recurrence.clone());
                        }
                        ev.recurrence = recurrence;
                    }
                }
                BgResult::GeminiNotesLoaded {
                    meeting_code,
                    state,
                } => {
                    self.in_flight = self.in_flight.saturating_sub(1);
                    self.gemini_cache.insert(meeting_code.clone(), state.clone());
                    let matches = match &self.modal {
                        ActiveModal::Detail(ds) => self
                            .event_by_key(&ds.calendar_id, &ds.event_id)
                            .and_then(|e| e.meeting_code())
                            .is_some_and(|c| c == meeting_code),
                        _ => false,
                    };
                    if matches && let ActiveModal::Detail(ref mut ds) = self.modal {
                        ds.gemini_state = state;
                    }
                }
                BgResult::GeminiNotesUpdated {
                    meeting_code,
                    result,
                } => {
                    self.in_flight = self.in_flight.saturating_sub(1);
                    match result {
                        Ok(state) => {
                            let (msg, is_err) = match &state {
                                GeminiNotesState::On => {
                                    ("Gemini meeting notes turned ON".to_string(), false)
                                }
                                GeminiNotesState::Off => {
                                    ("Gemini meeting notes turned OFF".to_string(), false)
                                }
                                GeminiNotesState::Unavailable(reason) => (reason.clone(), true),
                                _ => ("Gemini meeting notes updated".to_string(), false),
                            };
                            self.gemini_cache.insert(meeting_code.clone(), state.clone());
                            let matches = match &self.modal {
                                ActiveModal::Detail(ds) => self
                                    .event_by_key(&ds.calendar_id, &ds.event_id)
                                    .and_then(|e| e.meeting_code())
                                    .is_some_and(|c| c == meeting_code),
                                _ => false,
                            };
                            if matches && let ActiveModal::Detail(ref mut ds) = self.modal {
                                ds.gemini_state = state;
                            }
                            self.set_toast(msg, is_err);
                        }
                        Err(e) => {
                            if let Some(prev) = self.gemini_cache.get(&meeting_code).cloned()
                                && let ActiveModal::Detail(ref mut ds) = self.modal
                            {
                                ds.gemini_state = prev;
                            }
                            self.set_toast(format!("Gemini notes error: {e}"), true);
                        }
                    }
                }
                BgResult::EventSaved {
                    is_new,
                    had_guests,
                    send_updates,
                    result,
                } => {
                    self.in_flight = self.in_flight.saturating_sub(1);
                    match result {
                        Ok(ev) => {
                            self.room_free_busy.cache.clear();
                            let key = (ev.calendar_id.clone(), ev.id.clone());
                            self.selected_date = ev.start.date();
                            self.selected_event_key = Some(key);
                            if let Some(pos) = self
                                .events
                                .iter()
                                .position(|e| e.calendar_id == ev.calendar_id && e.id == ev.id)
                            {
                                self.events[pos] = ev;
                            } else {
                                self.events.push(ev);
                            }
                            self.modal = ActiveModal::None;
                            let msg = match (is_new, had_guests, send_updates) {
                                (true, true, SendUpdates::All) => "Event created (invites sent)",
                                (true, true, SendUpdates::None) => {
                                    "Event created (no emails sent)"
                                }
                                (false, true, SendUpdates::All) => "Event updated (updates sent)",
                                (false, true, SendUpdates::None) => {
                                    "Event updated (no emails sent)"
                                }
                                (true, _, _) => "Event created",
                                (false, _, _) => "Event updated",
                            };
                            self.set_toast(msg, false);
                        }
                        Err(e) => {
                            let prev_editor = match std::mem::replace(&mut self.modal, ActiveModal::None) {
                                ActiveModal::ConfirmSendInvites(state) => Some(state.editor),
                                ActiveModal::ConfirmExternalGuests(state) => Some(state.editor),
                                ActiveModal::Editor(ed) => Some(ed),
                                other => {
                                    self.modal = other;
                                    None
                                }
                            };
                            if let Some(mut ed) = prev_editor {
                                ed.error = Some(e.clone());
                                self.modal = ActiveModal::Editor(ed);
                            }
                            self.set_toast(format!("Failed to save event: {e}"), true);
                        }
                    }
                }
                BgResult::EventDeleted {
                    calendar_id,
                    event_id,
                    result,
                } => {
                    self.in_flight = self.in_flight.saturating_sub(1);
                    match result {
                        Ok(()) => {
                            self.room_free_busy.cache.clear();
                            self.events
                                .retain(|e| !(e.calendar_id == calendar_id && e.id == event_id));
                            self.modal = ActiveModal::None;
                            self.ensure_valid_selection();
                            self.set_toast("Event deleted", false);
                        }
                        Err(e) => self.set_toast(format!("Failed to delete event: {e}"), true),
                    }
                }
                BgResult::RsvpUpdated { result } => {
                    self.in_flight = self.in_flight.saturating_sub(1);
                    match result {
                        Ok(ev) => {
                            let label = ev
                                .my_response_status()
                                .map(ResponseStatus::label)
                                .unwrap_or("Updated");
                            if let Some(pos) = self
                                .events
                                .iter()
                                .position(|e| e.calendar_id == ev.calendar_id && e.id == ev.id)
                            {
                                self.events[pos] = ev;
                            }
                            self.set_toast(format!("RSVP updated: {label}"), false);
                        }
                        Err(e) => self.set_toast(format!("RSVP failed: {e}"), true),
                    }
                }
                BgResult::WorkingLocationUpdated {
                    calendar_id,
                    cleared_ids,
                    result,
                } => {
                    self.in_flight = self.in_flight.saturating_sub(1);
                    match result {
                        Ok(Some(ev)) => {
                            let label = ev
                                .working_location_badge()
                                .map(|(_, l)| l)
                                .unwrap_or_else(|| ev.summary.clone());
                            self.events.retain(|e| {
                                !(e.calendar_id == calendar_id
                                    && (e.id == ev.id || cleared_ids.contains(&e.id)))
                            });
                            self.events.push(ev);
                            self.modal = ActiveModal::None;
                            self.set_toast(format!("Working location set to {label}"), false);
                        }
                        Ok(None) => {
                            self.events.retain(|e| {
                                !(e.calendar_id == calendar_id && cleared_ids.contains(&e.id))
                            });
                            self.modal = ActiveModal::None;
                            self.set_toast("Working location cleared", false);
                        }
                        Err(e) => {
                            if let ActiveModal::WorkingLocation(ref mut wl) = self.modal {
                                wl.error = Some(e.clone());
                            }
                            self.set_toast(format!("Working location error: {e}"), true);
                        }
                    }
                }
                BgResult::PeopleSearchLoaded { query, results } => {
                    self.contacts.cache.insert(query.clone(), results);
                    if self.contacts.in_flight_query.as_deref() == Some(query.as_str()) {
                        self.contacts.in_flight_query = None;
                    }
                }
                BgResult::RoomFreeBusyLoaded { window, result } => {
                    if self.room_free_busy.in_flight_window == Some(window) {
                        self.room_free_busy.in_flight_window = None;
                    }
                    let highlighted_email = match &self.modal {
                        ActiveModal::Editor(ed) if ed.room_ac_active => {
                            let cands = self.room_candidates(ed);
                            cands
                                .get(ed.room_ac_selected.min(cands.len().saturating_sub(1)))
                                .map(|c| c.email.clone())
                        }
                        _ => None,
                    };
                    match result {
                        Ok(results) => {
                            self.room_free_busy
                                .cache
                                .entry(window)
                                .or_default()
                                .extend(results);
                            if let Some(target_email) = highlighted_email {
                                let new_idx = match &self.modal {
                                    ActiveModal::Editor(ed) => self
                                        .room_candidates(ed)
                                        .iter()
                                        .position(|c| c.email.eq_ignore_ascii_case(&target_email)),
                                    _ => None,
                                };
                                if let Some(idx) = new_idx
                                    && let ActiveModal::Editor(ref mut ed) = self.modal
                                {
                                    ed.room_ac_selected = idx;
                                }
                            }
                        }
                        Err(e) => {
                            self.set_toast(format!("Room availability check failed: {e}"), true);
                        }
                    }
                }
            }
        }
    }

    pub fn handle_key_event(&mut self, ev: KeyEvent) {
        self.clear_expired_toast();

        match &mut self.modal {
            ActiveModal::Help { scroll } => match ev.code {
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('?') | KeyCode::Enter => {
                    self.modal = ActiveModal::None;
                }
                KeyCode::Char('j') | KeyCode::Down => {
                    *scroll = scroll.saturating_add(1);
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    *scroll = scroll.saturating_sub(1);
                }
                _ => {}
            },
            ActiveModal::ConfirmSendInvites(_) => {
                enum InviteChoice {
                    None,
                    Back,
                    Submit(SendUpdates),
                }
                let choice = match ev.code {
                    KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => {
                        if let ActiveModal::ConfirmSendInvites(ref mut state) = self.modal {
                            state.selected = (state.selected + 1) % 3;
                        }
                        InviteChoice::None
                    }
                    KeyCode::Up | KeyCode::Char('k') | KeyCode::BackTab => {
                        if let ActiveModal::ConfirmSendInvites(ref mut state) = self.modal {
                            state.selected = if state.selected == 0 {
                                2
                            } else {
                                state.selected - 1
                            };
                        }
                        InviteChoice::None
                    }
                    KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('3') => InviteChoice::Back,
                    KeyCode::Char('s')
                    | KeyCode::Char('S')
                    | KeyCode::Char('y')
                    | KeyCode::Char('Y')
                    | KeyCode::Char('1') => InviteChoice::Submit(SendUpdates::All),
                    KeyCode::Char('n')
                    | KeyCode::Char('N')
                    | KeyCode::Char('d')
                    | KeyCode::Char('D')
                    | KeyCode::Char('2') => InviteChoice::Submit(SendUpdates::None),
                    KeyCode::Enter => {
                        let sel = match &self.modal {
                            ActiveModal::ConfirmSendInvites(state) => state.selected,
                            _ => 0,
                        };
                        match sel {
                            0 => InviteChoice::Submit(SendUpdates::All),
                            1 => InviteChoice::Submit(SendUpdates::None),
                            _ => InviteChoice::Back,
                        }
                    }
                    _ => InviteChoice::None,
                };
                match choice {
                    InviteChoice::None => {}
                    InviteChoice::Back => {
                        if let ActiveModal::ConfirmSendInvites(state) =
                            std::mem::replace(&mut self.modal, ActiveModal::None)
                        {
                            self.modal = ActiveModal::Editor(state.editor);
                        }
                    }
                    InviteChoice::Submit(mode) => {
                        let has_external = matches!(
                            &self.modal,
                            ActiveModal::ConfirmSendInvites(state)
                                if !state.external_guests.is_empty()
                        );
                        if has_external {
                            if let ActiveModal::ConfirmSendInvites(mut state) =
                                std::mem::replace(&mut self.modal, ActiveModal::None)
                            {
                                state.draft.send_updates = mode;
                                self.modal = ActiveModal::ConfirmExternalGuests(
                                    ConfirmExternalGuestsState {
                                        editor: state.editor,
                                        draft: state.draft,
                                        is_new: state.is_new,
                                        external_guests: state.external_guests,
                                        selected: 0,
                                    },
                                );
                            }
                        } else {
                            let submit_data = if let ActiveModal::ConfirmSendInvites(ref mut state) =
                                self.modal
                            {
                                state.draft.send_updates = mode;
                                Some((state.draft.clone(), state.editor.editing_event.clone()))
                            } else {
                                None
                            };
                            if let Some((draft, existing)) = submit_data {
                                self.spawn_save_event(draft, existing);
                            }
                        }
                    }
                }
            }
            ActiveModal::ConfirmExternalGuests(_) => {
                enum ExtChoice {
                    None,
                    ContinueEditing,
                    InviteAll,
                }
                let choice = match ev.code {
                    KeyCode::Down
                    | KeyCode::Up
                    | KeyCode::Left
                    | KeyCode::Right
                    | KeyCode::Char('j')
                    | KeyCode::Char('k')
                    | KeyCode::Char('h')
                    | KeyCode::Char('l')
                    | KeyCode::Tab
                    | KeyCode::BackTab => {
                        if let ActiveModal::ConfirmExternalGuests(ref mut state) = self.modal {
                            state.selected = 1 - state.selected;
                        }
                        ExtChoice::None
                    }
                    KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('1') => {
                        ExtChoice::ContinueEditing
                    }
                    KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Char('2') => {
                        ExtChoice::InviteAll
                    }
                    KeyCode::Enter => {
                        let sel = match &self.modal {
                            ActiveModal::ConfirmExternalGuests(state) => state.selected,
                            _ => 0,
                        };
                        if sel == 0 {
                            ExtChoice::ContinueEditing
                        } else {
                            ExtChoice::InviteAll
                        }
                    }
                    _ => ExtChoice::None,
                };
                match choice {
                    ExtChoice::None => {}
                    ExtChoice::ContinueEditing => {
                        if let ActiveModal::ConfirmExternalGuests(state) =
                            std::mem::replace(&mut self.modal, ActiveModal::None)
                        {
                            self.modal = ActiveModal::Editor(state.editor);
                        }
                    }
                    ExtChoice::InviteAll => {
                        let submit_data = if let ActiveModal::ConfirmExternalGuests(ref state) =
                            self.modal
                        {
                            Some((state.draft.clone(), state.editor.editing_event.clone()))
                        } else {
                            None
                        };
                        if let Some((draft, existing)) = submit_data {
                            self.spawn_save_event(draft, existing);
                        }
                    }
                }
            }
            ActiveModal::ConfirmDelete {
                calendar_id,
                event_id,
                ..
            } => match ev.code {
                KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => {
                    let cid = calendar_id.clone();
                    let eid = event_id.clone();
                    self.spawn_delete_event(cid, eid);
                }
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc | KeyCode::Char('q') => {
                    self.modal = ActiveModal::None;
                }
                _ => {}
            },
            ActiveModal::AddUserCalendar(_) => {
                if ev.code == KeyCode::Esc {
                    self.modal = ActiveModal::None;
                    self.contacts.pending = None;
                    return;
                }
                let query = match &self.modal {
                    ActiveModal::AddUserCalendar(state) => state.input.value.clone(),
                    _ => String::new(),
                };
                let candidates = self.add_user_candidates(&query);
                let ctrl = ev.modifiers.contains(KeyModifiers::CONTROL);

                if ev.code == KeyCode::Down || (ctrl && ev.code == KeyCode::Char('n')) {
                    if let ActiveModal::AddUserCalendar(ref mut state) = self.modal
                        && !candidates.is_empty()
                    {
                        if !state.candidate_focused {
                            state.candidate_focused = true;
                            state.selected_idx = 0;
                        } else {
                            state.selected_idx =
                                (state.selected_idx + 1).min(candidates.len() - 1);
                        }
                    }
                    return;
                }
                if ev.code == KeyCode::Up || (ctrl && ev.code == KeyCode::Char('p')) {
                    if let ActiveModal::AddUserCalendar(ref mut state) = self.modal
                        && state.candidate_focused
                    {
                        if state.selected_idx == 0 {
                            state.candidate_focused = false;
                        } else {
                            state.selected_idx -= 1;
                        }
                    }
                    return;
                }
                if ev.code == KeyCode::Tab {
                    if let ActiveModal::AddUserCalendar(ref mut state) = self.modal
                        && !candidates.is_empty()
                    {
                        let idx = state.selected_idx.min(candidates.len() - 1);
                        state.input = TextInput::new(candidates[idx].email.clone());
                        state.selected_idx = 0;
                        state.candidate_focused = false;
                    }
                    self.contacts.pending = None;
                    return;
                }
                if ev.code == KeyCode::Enter {
                    let email = if let ActiveModal::AddUserCalendar(ref state) = self.modal {
                        if state.candidate_focused && !candidates.is_empty() {
                            let idx = state.selected_idx.min(candidates.len() - 1);
                            candidates[idx].email.clone()
                        } else {
                            state.input.value.trim().to_string()
                        }
                    } else {
                        String::new()
                    };
                    if email.is_empty() || !email.contains('@') {
                        self.set_toast("Please enter a valid email address.", true);
                        return;
                    }
                    self.add_extra_user_calendar(email);
                    self.modal = ActiveModal::None;
                    self.contacts.pending = None;
                    return;
                }
                let updated_query = if let ActiveModal::AddUserCalendar(ref mut state) = self.modal
                    && state.input.handle_key(ev)
                {
                    state.selected_idx = 0;
                    state.candidate_focused = false;
                    Some(state.input.value.clone())
                } else {
                    None
                };
                if let Some(q) = updated_query {
                    self.schedule_people_search(&q);
                }
            }
            ActiveModal::WorkingLocation(_) => {
                enum WlAction {
                    None,
                    Close,
                    Submit(Option<WorkingLocationKind>),
                }
                let mut action = WlAction::None;
                let mut meta: Option<(NaiveDate, Option<String>)> = None;

                if let ActiveModal::WorkingLocation(ref mut wl) = self.modal {
                    match ev.code {
                        KeyCode::Esc => action = WlAction::Close,
                        KeyCode::Up | KeyCode::BackTab => {
                            wl.selected = if wl.selected == 0 { 3 } else { wl.selected - 1 };
                            wl.error = None;
                        }
                        KeyCode::Down | KeyCode::Tab => {
                            wl.selected = (wl.selected + 1) % 4;
                            wl.error = None;
                        }
                        KeyCode::Enter => {
                            meta = Some((wl.date, wl.existing_id.clone()));
                            match wl.selected {
                                0 => action = WlAction::Submit(Some(WorkingLocationKind::HomeOffice)),
                                1 => {
                                    action = WlAction::Submit(Some(
                                        WorkingLocationKind::OfficeLocation { label: None },
                                    ))
                                }
                                2 => {
                                    let label = wl.custom_input.value.trim().to_string();
                                    if label.is_empty() {
                                        wl.error = Some("Enter a custom location label.".into());
                                    } else {
                                        action = WlAction::Submit(Some(
                                            WorkingLocationKind::CustomLocation {
                                                label: Some(label),
                                            },
                                        ));
                                    }
                                }
                                _ => action = WlAction::Submit(None),
                            }
                        }
                        KeyCode::Char('k') if wl.selected != 2 => {
                            wl.selected = if wl.selected == 0 { 3 } else { wl.selected - 1 };
                            wl.error = None;
                        }
                        KeyCode::Char('j') if wl.selected != 2 => {
                            wl.selected = (wl.selected + 1) % 4;
                            wl.error = None;
                        }
                        KeyCode::Char('q') if wl.selected != 2 => {
                            action = WlAction::Close;
                        }
                        KeyCode::Char('1') if wl.selected != 2 => {
                            meta = Some((wl.date, wl.existing_id.clone()));
                            action = WlAction::Submit(Some(WorkingLocationKind::HomeOffice));
                        }
                        KeyCode::Char('2') if wl.selected != 2 => {
                            meta = Some((wl.date, wl.existing_id.clone()));
                            action = WlAction::Submit(Some(WorkingLocationKind::OfficeLocation {
                                label: None,
                            }));
                        }
                        KeyCode::Char('3') if wl.selected != 2 => {
                            wl.selected = 2;
                            wl.error = None;
                        }
                        KeyCode::Char('4') if wl.selected != 2 => {
                            meta = Some((wl.date, wl.existing_id.clone()));
                            action = WlAction::Submit(None);
                        }
                        _ if wl.selected == 2 => {
                            wl.error = None;
                            wl.custom_input.handle_key(ev);
                        }
                        _ => {}
                    }
                }

                match action {
                    WlAction::None => {}
                    WlAction::Close => self.modal = ActiveModal::None,
                    WlAction::Submit(kind) => {
                        if let Some((date, existing_id)) = meta {
                            self.spawn_set_working_location(date, existing_id, kind);
                        }
                    }
                }
            }
            ActiveModal::ThemePicker(_) => {
                if self.keymap.resolve_theme_picker(ev, &mut self.chord)
                    == Some(Action::PreviewTheme)
                {
                    let preset = if let ActiveModal::ThemePicker(ref state) = self.modal {
                        ThemePreset::ALL.get(state.selected_idx).copied()
                    } else {
                        None
                    };
                    if let Some(preset) = preset {
                        self.theme = Theme::from_preset(preset);
                    }
                    return;
                }
                match ev.code {
                    KeyCode::Esc | KeyCode::Char('q') => {
                        if let ActiveModal::ThemePicker(state) =
                            std::mem::replace(&mut self.modal, ActiveModal::None)
                        {
                            self.theme = state.original_theme;
                        }
                    }
                    KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => {
                        let count = ThemePreset::ALL.len();
                        if let ActiveModal::ThemePicker(ref mut state) = self.modal {
                            state.selected_idx = (state.selected_idx + 1) % count;
                        }
                    }
                    KeyCode::Up | KeyCode::Char('k') | KeyCode::BackTab => {
                        let count = ThemePreset::ALL.len();
                        if let ActiveModal::ThemePicker(ref mut state) = self.modal {
                            state.selected_idx = if state.selected_idx == 0 {
                                count - 1
                            } else {
                                state.selected_idx - 1
                            };
                        }
                    }
                    KeyCode::Char(c) if ('1'..='9').contains(&c) => {
                        let idx = (c as usize) - ('1' as usize);
                        if idx < ThemePreset::ALL.len()
                            && let ActiveModal::ThemePicker(ref mut state) = self.modal
                        {
                            state.selected_idx = idx;
                        }
                    }
                    KeyCode::Enter => {
                        let preset = if let ActiveModal::ThemePicker(ref state) = self.modal {
                            ThemePreset::ALL.get(state.selected_idx).copied()
                        } else {
                            None
                        };
                        self.modal = ActiveModal::None;
                        if let Some(preset) = preset {
                            self.theme = Theme::from_preset(preset);
                            if self.backend.is_demo() {
                                self.set_toast(
                                    format!("Theme: {} (demo preview)", preset.label()),
                                    false,
                                );
                            } else {
                                match crate::config::theme::save_theme_preset(preset) {
                                    Ok(()) => self.set_toast(
                                        format!("Theme switched to {}", preset.label()),
                                        false,
                                    ),
                                    Err(e) => self.set_toast(
                                        format!("Theme applied, save failed: {e}"),
                                        true,
                                    ),
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            ActiveModal::Search(_) => {
                match ev.code {
                    KeyCode::Esc => {
                        self.modal = ActiveModal::None;
                        return;
                    }
                    KeyCode::Down | KeyCode::Tab => {
                        let query = match &self.modal {
                            ActiveModal::Search(s) => s.input.value.clone(),
                            _ => String::new(),
                        };
                        let total = self.search_matches(&query).len();
                        if let ActiveModal::Search(ref mut s) = self.modal
                            && total > 0
                        {
                            s.selected_idx = (s.selected_idx + 1).min(total - 1);
                        }
                        return;
                    }
                    KeyCode::Up | KeyCode::BackTab => {
                        if let ActiveModal::Search(ref mut s) = self.modal {
                            s.selected_idx = s.selected_idx.saturating_sub(1);
                        }
                        return;
                    }
                    KeyCode::Enter => {
                        let (query, idx) = match &self.modal {
                            ActiveModal::Search(s) => (s.input.value.clone(), s.selected_idx),
                            _ => (String::new(), 0),
                        };
                        let target = self
                            .search_matches(&query)
                            .get(idx)
                            .map(|e| (e.calendar_id.clone(), e.id.clone(), e.start.date()));
                        self.modal = ActiveModal::None;
                        if let Some((cid, eid, date)) = target {
                            self.selected_date = date;
                            self.selected_event_key = Some((cid, eid));
                            self.open_detail_modal();
                        }
                        return;
                    }
                    _ => {}
                }
                if let ActiveModal::Search(ref mut s) = self.modal
                    && s.input.handle_key(ev)
                {
                    s.selected_idx = 0;
                }
            }
            ActiveModal::Editor(_) => {
                let room_meta = match &self.modal {
                    ActiveModal::Editor(editor)
                        if editor.enable_rooms
                            && editor.active_field == editor::EditorField::Rooms =>
                    {
                        Some((
                            self.room_candidates(editor),
                            editor.room_ac_selected,
                            editor.room_ac_active,
                            editor.rooms.value.trim().to_string(),
                        ))
                    }
                    _ => None,
                };
                if let Some((cands, sel, ac_active, trimmed_input)) = room_meta {
                    let ctrl = ev.modifiers.contains(KeyModifiers::CONTROL);
                    let alt = ev.modifiers.contains(KeyModifiers::ALT);
                    if (ev.code == KeyCode::Down || (ctrl && ev.code == KeyCode::Char('n')))
                        && !cands.is_empty()
                    {
                        if let ActiveModal::Editor(ref mut editor) = self.modal {
                            editor.room_ac_selected = if !editor.room_ac_active {
                                0
                            } else {
                                (editor.room_ac_selected + 1) % cands.len()
                            };
                            editor.room_ac_active = true;
                        }
                        return;
                    }
                    if (ev.code == KeyCode::Up || (ctrl && ev.code == KeyCode::Char('p')))
                        && !cands.is_empty()
                    {
                        if ac_active {
                            if let ActiveModal::Editor(ref mut editor) = self.modal {
                                if editor.room_ac_selected == 0 {
                                    editor.room_ac_active = false;
                                } else {
                                    editor.room_ac_selected -= 1;
                                }
                            }
                            return;
                        } else if ctrl && ev.code == KeyCode::Char('p') {
                            if let ActiveModal::Editor(ref mut editor) = self.modal {
                                editor.room_ac_selected = cands.len() - 1;
                                editor.room_ac_active = true;
                            }
                            return;
                        }
                    }
                    if ev.code == KeyCode::Tab
                        && !cands.is_empty()
                        && (ac_active || !trimmed_input.is_empty())
                    {
                        let cand = &cands[sel.min(cands.len() - 1)];
                        let email = cand.email.clone();
                        let display_name = cand.display_name.clone();
                        if let ActiveModal::Editor(ref mut editor) = self.modal {
                            editor.add_room(&email, display_name);
                            editor.rooms = TextInput::new("");
                            editor.room_ac_selected = 0;
                            editor.room_ac_active = false;
                            editor.error = None;
                        }
                        return;
                    }
                    if ev.code == KeyCode::Enter {
                        if !cands.is_empty()
                            && (ac_active
                                || (!trimmed_input.is_empty() && !trimmed_input.contains('@')))
                        {
                            let cand = &cands[sel.min(cands.len() - 1)];
                            let email = cand.email.clone();
                            let display_name = cand.display_name.clone();
                            if let ActiveModal::Editor(ref mut editor) = self.modal {
                                editor.add_room(&email, display_name);
                                editor.rooms = TextInput::new("");
                                editor.room_ac_selected = 0;
                                editor.room_ac_active = false;
                                editor.error = None;
                            }
                            return;
                        } else if !trimmed_input.is_empty() && trimmed_input.contains('@') {
                            if let ActiveModal::Editor(ref mut editor) = self.modal {
                                editor.commit_typed_rooms();
                            }
                            return;
                        }
                    }
                    if ev.code == KeyCode::Char(',')
                        && !ctrl
                        && !alt
                        && trimmed_input.contains('@')
                    {
                        if let ActiveModal::Editor(ref mut editor) = self.modal {
                            editor.commit_typed_rooms();
                        }
                        return;
                    }
                    if ev.code == KeyCode::Backspace && !ctrl && trimmed_input.is_empty() {
                        let is_raw_empty = matches!(
                            &self.modal,
                            ActiveModal::Editor(ed) if ed.rooms.value.is_empty()
                        );
                        if is_raw_empty {
                            if let ActiveModal::Editor(ref mut editor) = self.modal {
                                editor.pop_last_room();
                                editor.error = None;
                            }
                            return;
                        }
                    }
                }

                let guest_meta = match &self.modal {
                    ActiveModal::Editor(editor)
                        if editor.active_field == editor::EditorField::Guests =>
                    {
                        Some((
                            self.guest_candidates(editor),
                            editor.guest_ac_selected,
                            editor.guest_ac_active,
                            editor.guests.value.trim().to_string(),
                        ))
                    }
                    _ => None,
                };
                if let Some((cands, sel, ac_active, trimmed_input)) = guest_meta {
                    let ctrl = ev.modifiers.contains(KeyModifiers::CONTROL);
                    let alt = ev.modifiers.contains(KeyModifiers::ALT);
                    if (ev.code == KeyCode::Down || (ctrl && ev.code == KeyCode::Char('n')))
                        && !cands.is_empty()
                    {
                        if let ActiveModal::Editor(ref mut editor) = self.modal {
                            editor.guest_ac_selected = if !editor.guest_ac_active {
                                0
                            } else {
                                (editor.guest_ac_selected + 1) % cands.len()
                            };
                            editor.guest_ac_active = true;
                        }
                        return;
                    }
                    if (ev.code == KeyCode::Up || (ctrl && ev.code == KeyCode::Char('p')))
                        && !cands.is_empty()
                    {
                        if ac_active {
                            if let ActiveModal::Editor(ref mut editor) = self.modal {
                                if editor.guest_ac_selected == 0 {
                                    editor.guest_ac_active = false;
                                } else {
                                    editor.guest_ac_selected -= 1;
                                }
                            }
                            return;
                        } else if ctrl && ev.code == KeyCode::Char('p') {
                            if let ActiveModal::Editor(ref mut editor) = self.modal {
                                editor.guest_ac_selected = cands.len() - 1;
                                editor.guest_ac_active = true;
                            }
                            return;
                        }
                    }
                    if ev.code == KeyCode::Tab && !cands.is_empty() {
                        let email = cands[sel.min(cands.len() - 1)].email.clone();
                        if let ActiveModal::Editor(ref mut editor) = self.modal {
                            editor.add_guest(&email);
                            editor.guests = TextInput::new("");
                            editor.guest_ac_selected = 0;
                            editor.guest_ac_active = false;
                            editor.error = None;
                        }
                        self.contacts.pending = None;
                        return;
                    }
                    if ev.code == KeyCode::Enter {
                        if !cands.is_empty() && (ac_active || !trimmed_input.contains('@')) {
                            let email = cands[sel.min(cands.len() - 1)].email.clone();
                            if let ActiveModal::Editor(ref mut editor) = self.modal {
                                editor.add_guest(&email);
                                editor.guests = TextInput::new("");
                                editor.guest_ac_selected = 0;
                                editor.guest_ac_active = false;
                                editor.error = None;
                            }
                            self.contacts.pending = None;
                            return;
                        } else if !trimmed_input.is_empty() && trimmed_input.contains('@') {
                            if let ActiveModal::Editor(ref mut editor) = self.modal {
                                editor.commit_typed_guests();
                            }
                            self.contacts.pending = None;
                            return;
                        }
                    }
                    if ev.code == KeyCode::Char(',')
                        && !ctrl
                        && !alt
                        && trimmed_input.contains('@')
                    {
                        if let ActiveModal::Editor(ref mut editor) = self.modal {
                            editor.commit_typed_guests();
                        }
                        self.contacts.pending = None;
                        return;
                    }
                    if ev.code == KeyCode::Backspace && !ctrl && trimmed_input.is_empty() {
                        let is_raw_empty = matches!(
                            &self.modal,
                            ActiveModal::Editor(ed) if ed.guests.value.is_empty()
                        );
                        if is_raw_empty {
                            if let ActiveModal::Editor(ref mut editor) = self.modal {
                                editor.pop_last_guest();
                                editor.error = None;
                            }
                            return;
                        }
                    }
                }

                let (action, next_token, should_refresh_fb) =
                    if let ActiveModal::Editor(ref mut editor) = self.modal {
                        let prev_field = editor.active_field;
                        let prev_rooms = (editor.rooms.value.clone(), editor.rooms.cursor_chars);
                        let prev_guests = (editor.guests.value.clone(), editor.guests.cursor_chars);
                        let prev_timing = (
                            editor.all_day,
                            editor.start_date.value.clone(),
                            editor.start_time.value.clone(),
                            editor.end_date.value.clone(),
                            editor.end_time.value.clone(),
                        );
                        let action = editor.handle_key(ev);
                        if editor.active_field == editor::EditorField::Rooms
                            && (editor.rooms.value != prev_rooms.0
                                || editor.rooms.cursor_chars != prev_rooms.1)
                        {
                            editor.room_ac_selected = 0;
                            editor.room_ac_active = false;
                        }
                        let token = if editor.active_field == editor::EditorField::Guests
                            && (editor.guests.value != prev_guests.0
                                || editor.guests.cursor_chars != prev_guests.1)
                        {
                            editor.guest_ac_selected = 0;
                            editor.guest_ac_active = false;
                            Some(editor.guests.value.trim().to_string())
                        } else {
                            None
                        };
                        let timing_changed = prev_timing
                            != (
                                editor.all_day,
                                editor.start_date.value.clone(),
                                editor.start_time.value.clone(),
                                editor.end_date.value.clone(),
                                editor.end_time.value.clone(),
                            );
                        let entered_rooms = prev_field != editor::EditorField::Rooms
                            && editor.active_field == editor::EditorField::Rooms;
                        (action, token, timing_changed || entered_rooms)
                    } else {
                        (editor::EditorAction::None, None, false)
                    };
                if let Some(tok) = next_token {
                    self.schedule_people_search(&tok);
                }
                if should_refresh_fb {
                    self.schedule_room_free_busy();
                }
                match action {
                    editor::EditorAction::None => {}
                    editor::EditorAction::Cancel => {
                        self.contacts.pending = None;
                        self.room_free_busy.pending = None;
                        self.modal = ActiveModal::None;
                    }
                    editor::EditorAction::Submit(mut draft) => {
                        self.contacts.pending = None;
                        self.room_free_busy.pending = None;
                        let owner = self.my_email();
                        let existing_has_guests = match &self.modal {
                            ActiveModal::Editor(editor) => {
                                editor.editing_event.as_ref().is_some_and(|ex| {
                                    ex.guests().iter().any(|a| {
                                        !a.is_self
                                            && owner
                                                .as_deref()
                                                .is_none_or(|o| !a.email.eq_ignore_ascii_case(o))
                                    })
                                })
                            }
                            _ => false,
                        };
                        let has_guests =
                            contacts::has_other_guests(owner.as_deref(), &draft.attendees)
                                || existing_has_guests;
                        if has_guests {
                            if let ActiveModal::Editor(editor) =
                                std::mem::replace(&mut self.modal, ActiveModal::None)
                            {
                                let is_new = editor.editing_event.is_none();
                                let external_guests = contacts::detect_external_guests(
                                    owner.as_deref(),
                                    &draft.attendees,
                                );
                                self.modal =
                                    ActiveModal::ConfirmSendInvites(ConfirmSendInvitesState {
                                        editor,
                                        draft,
                                        is_new,
                                        external_guests,
                                        selected: 0,
                                    });
                            }
                        } else {
                            draft.send_updates = SendUpdates::None;
                            let existing = if let ActiveModal::Editor(ref editor) = self.modal {
                                editor.editing_event.clone()
                            } else {
                                None
                            };
                            self.spawn_save_event(draft, existing);
                        }
                    }
                }
            }
            ActiveModal::Detail(_) => {
                let action = self.keymap.resolve_detail(ev, &mut self.chord);
                if let Some(a) = action {
                    self.execute_action(a);
                }
            }
            ActiveModal::None => {
                let action = match self.focus {
                    FocusPane::Calendar => self.keymap.resolve_calendar(ev, &mut self.chord),
                    FocusPane::Sidebar => self.keymap.resolve_sidebar(ev, &mut self.chord),
                };
                if let Some(a) = action {
                    self.execute_action(a);
                }
            }
        }
    }

    pub fn format_date_range_title(&self) -> String {
        match self.view_mode {
            ViewMode::Month => self.selected_date.format("%B %Y").to_string(),
            ViewMode::Week => {
                let days = layout_calc::week_dates(self.selected_date, self.config.week_start);
                let first = days[0];
                let last = days[6];
                if first.month() == last.month() {
                    format!(
                        "{} {} – {}, {}",
                        first.format("%b"),
                        first.day(),
                        last.day(),
                        first.year()
                    )
                } else if first.year() == last.year() {
                    format!(
                        "{} – {}, {}",
                        first.format("%b %-d"),
                        last.format("%b %-d"),
                        first.year()
                    )
                } else {
                    format!(
                        "{} – {}",
                        first.format("%b %-d, %Y"),
                        last.format("%b %-d, %Y")
                    )
                }
            }
            ViewMode::Day => self.selected_date.format("%A, %B %-d, %Y").to_string(),
        }
    }
}

fn local_midnight_utc(date: NaiveDate) -> chrono::DateTime<chrono::Utc> {
    let naive = date.and_time(NaiveTime::from_hms_opt(0, 0, 0).unwrap());
    Local
        .from_local_datetime(&naive)
        .single()
        .or_else(|| Local.from_local_datetime(&naive).earliest())
        .unwrap()
        .with_timezone(&chrono::Utc)
}
