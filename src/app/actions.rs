use chrono::{Datelike, Duration, NaiveDate};

use crate::config::{self, Action, ExtraCalendarConfig, ThemePreset};
use crate::model::{
    CalendarEvent, CalendarInfo, EventDraft, GeminiNotesState, ResponseStatus, ViewMode,
    WorkingLocationKind,
};

use super::editor::{EventEditorState, TextInput};
use super::{
    ActiveModal, AddUserModalState, App, BgResult, DetailState, FocusPane, SearchState,
    ThemePickerState, WorkingLocationModalState,
};

impl App {
    pub fn execute_action(&mut self, action: Action) {
        match action {
            Action::Quit => self.should_quit = true,
            Action::Help => {
                self.modal = ActiveModal::Help { scroll: 0 };
            }
            Action::Refresh => {
                self.gemini_cache.clear();
                self.fetch_all_visible_events(true);
                self.set_toast("Refreshing calendars...", false);
            }
            Action::ToggleSidebar => {
                if self.is_narrow_terminal() {
                    self.sidebar_drawer_open = !self.sidebar_drawer_open;
                    self.focus = if self.sidebar_drawer_open {
                        FocusPane::Sidebar
                    } else {
                        FocusPane::Calendar
                    };
                } else {
                    self.show_sidebar = !self.show_sidebar;
                    if !self.show_sidebar {
                        self.focus = FocusPane::Calendar;
                    }
                }
            }
            Action::ShrinkSidebar => {
                self.resize_sidebar(-(config::SIDEBAR_RESIZE_STEP as i16));
            }
            Action::GrowSidebar => {
                self.resize_sidebar(config::SIDEBAR_RESIZE_STEP as i16);
            }
            Action::ToggleFocus => {
                if self.is_narrow_terminal() {
                    self.sidebar_drawer_open = !self.sidebar_drawer_open;
                    self.focus = if self.sidebar_drawer_open {
                        FocusPane::Sidebar
                    } else {
                        FocusPane::Calendar
                    };
                } else if self.show_sidebar {
                    self.focus = match self.focus {
                        FocusPane::Calendar => FocusPane::Sidebar,
                        FocusPane::Sidebar => FocusPane::Calendar,
                    };
                }
            }
            Action::ViewMonth => {
                if self.sidebar_drawer_open {
                    self.sidebar_drawer_open = false;
                    self.focus = FocusPane::Calendar;
                }
                self.view_mode = ViewMode::Month;
                self.ensure_valid_selection();
            }
            Action::ViewWeek => {
                if self.sidebar_drawer_open {
                    self.sidebar_drawer_open = false;
                    self.focus = FocusPane::Calendar;
                }
                self.view_mode = ViewMode::Week;
                self.ensure_valid_selection();
            }
            Action::ViewDay => {
                if self.sidebar_drawer_open {
                    self.sidebar_drawer_open = false;
                    self.focus = FocusPane::Calendar;
                }
                self.view_mode = ViewMode::Day;
                self.ensure_valid_selection();
            }
            Action::JumpToday => {
                if self.sidebar_drawer_open {
                    self.sidebar_drawer_open = false;
                    self.focus = FocusPane::Calendar;
                }
                self.selected_date = self.today;
                self.ensure_valid_selection();
                self.fetch_all_visible_events(false);
            }
            Action::Search => {
                self.modal = ActiveModal::Search(SearchState {
                    input: TextInput::new(""),
                    selected_idx: 0,
                });
            }
            Action::NewEvent => {
                let editor = EventEditorState::new_event(
                    &self.calendars,
                    self.selected_date,
                    self.selected_hour,
                )
                .with_rooms_enabled(self.config.enable_rooms);
                self.modal = ActiveModal::Editor(Box::new(editor));
                self.schedule_room_free_busy();
            }
            Action::SwitchTheme => {
                let selected_idx = ThemePreset::ALL
                    .iter()
                    .position(|p| *p == self.theme.preset)
                    .unwrap_or(0);
                self.modal = ActiveModal::ThemePicker(ThemePickerState {
                    selected_idx,
                    original_theme: self.theme.clone(),
                });
            }
            // Calendar navigation
            Action::MoveLeft => {
                if self.view_mode == ViewMode::Day && self.multi_user_columns && self.day_user_scroll > 0 {
                    self.day_user_scroll = self.day_user_scroll.saturating_sub(1);
                } else {
                    self.move_date_by(-1);
                }
            }
            Action::MoveRight => {
                if self.view_mode == ViewMode::Day && self.multi_user_columns {
                    let count = self.visible_calendars().len();
                    if count > 4 && self.day_user_scroll + 4 < count {
                        self.day_user_scroll += 1;
                    } else {
                        self.move_date_by(1);
                    }
                } else {
                    self.move_date_by(1);
                }
            }
            Action::MoveDown => match self.view_mode {
                ViewMode::Month => self.move_date_by(7),
                ViewMode::Week | ViewMode::Day => {
                    if !self.events_on_date(self.selected_date).is_empty() {
                        self.cycle_selected_event(1);
                    } else {
                        let vis = self.visible_time_grid_hours();
                        let max_s = self.max_time_grid_scroll_hour();
                        self.selected_hour = (self.selected_hour + 1).min(23);
                        if self.selected_hour >= self.scroll_hour.saturating_add(vis) {
                            self.scroll_hour = self
                                .selected_hour
                                .saturating_sub(vis.saturating_sub(1))
                                .min(max_s);
                        }
                    }
                }
            },
            Action::MoveUp => match self.view_mode {
                ViewMode::Month => self.move_date_by(-7),
                ViewMode::Week | ViewMode::Day => {
                    if !self.events_on_date(self.selected_date).is_empty() {
                        self.cycle_selected_event(-1);
                    } else {
                        self.selected_hour = self.selected_hour.saturating_sub(1);
                        if self.selected_hour < self.scroll_hour {
                            self.scroll_hour = self.selected_hour;
                        }
                    }
                }
            },
            Action::PrevPeriod => match self.view_mode {
                ViewMode::Month => self.shift_month(-1),
                ViewMode::Week => self.move_date_by(-7),
                ViewMode::Day => self.move_date_by(-1),
            },
            Action::NextPeriod => match self.view_mode {
                ViewMode::Month => self.shift_month(1),
                ViewMode::Week => self.move_date_by(7),
                ViewMode::Day => self.move_date_by(1),
            },
            Action::NextEvent => self.cycle_selected_event(1),
            Action::PrevEvent => self.cycle_selected_event(-1),
            Action::ScrollDown => {
                if matches!(self.view_mode, ViewMode::Week | ViewMode::Day) {
                    let max_s = self.max_time_grid_scroll_hour();
                    self.scroll_hour = self.scroll_hour.min(max_s).saturating_add(1).min(max_s);
                    self.selected_hour = self.selected_hour.max(self.scroll_hour);
                }
            }
            Action::ScrollUp => {
                if matches!(self.view_mode, ViewMode::Week | ViewMode::Day) {
                    let vis = self.visible_time_grid_hours();
                    let max_s = self.max_time_grid_scroll_hour();
                    self.scroll_hour = self.scroll_hour.min(max_s).saturating_sub(1);
                    let max_vis_hour = self
                        .scroll_hour
                        .saturating_add(vis.saturating_sub(1))
                        .min(23);
                    self.selected_hour = self.selected_hour.min(max_vis_hour);
                }
            }
            Action::PageDown => {
                let vis = self.visible_time_grid_hours();
                let step = (vis / 2).clamp(1, 6);
                let max_s = self.max_time_grid_scroll_hour();
                self.scroll_hour = self.scroll_hour.saturating_add(step).min(max_s);
                self.selected_hour = self.selected_hour.saturating_add(step).min(23);
            }
            Action::PageUp => {
                let vis = self.visible_time_grid_hours();
                let step = (vis / 2).clamp(1, 6);
                self.scroll_hour = self.scroll_hour.saturating_sub(step);
                self.selected_hour = self.selected_hour.saturating_sub(step);
            }
            Action::JumpTop => match self.view_mode {
                ViewMode::Month => {
                    if let Some(first) =
                        NaiveDate::from_ymd_opt(self.selected_date.year(), self.selected_date.month(), 1)
                    {
                        self.selected_date = first;
                        self.ensure_valid_selection();
                    }
                }
                ViewMode::Week | ViewMode::Day => {
                    self.scroll_hour = 0;
                    self.selected_hour = 0;
                }
            },
            Action::JumpBottom => match self.view_mode {
                ViewMode::Month => {
                    let next_month = if self.selected_date.month() == 12 {
                        NaiveDate::from_ymd_opt(self.selected_date.year() + 1, 1, 1)
                    } else {
                        NaiveDate::from_ymd_opt(self.selected_date.year(), self.selected_date.month() + 1, 1)
                    };
                    if let Some(nm) = next_month
                        && let Some(last) = nm.pred_opt()
                    {
                        self.selected_date = last;
                        self.ensure_valid_selection();
                    }
                }
                ViewMode::Week | ViewMode::Day => {
                    self.scroll_hour = self.max_time_grid_scroll_hour();
                    self.selected_hour = 23;
                }
            },
            Action::OpenDetail => self.open_detail_modal(),
            Action::EditEvent => self.open_editor_for_selected(),
            Action::DeleteEvent => self.open_delete_confirm_for_selected(),
            Action::ToggleMultiUserColumns => {
                if self.view_mode != ViewMode::Day {
                    self.view_mode = ViewMode::Day;
                    self.multi_user_columns = true;
                } else {
                    self.multi_user_columns = !self.multi_user_columns;
                }
                self.day_user_scroll = 0;
                self.set_toast(
                    if self.multi_user_columns {
                        "Day view: Multi-user columns"
                    } else {
                        "Day view: Unified timeline"
                    },
                    false,
                );
            }
            Action::EditWorkingLocation => self.open_working_location_modal(),
            // Sidebar
            Action::SidebarDown => {
                if !self.calendars.is_empty() {
                    self.sidebar_cursor = (self.sidebar_cursor + 1).min(self.calendars.len() - 1);
                }
            }
            Action::SidebarUp => {
                self.sidebar_cursor = self.sidebar_cursor.saturating_sub(1);
            }
            Action::ToggleCalendar => self.toggle_sidebar_calendar(),
            Action::AddUserCalendar => {
                self.modal = ActiveModal::AddUserCalendar(AddUserModalState::new());
            }
            Action::RemoveUserCalendar => self.remove_sidebar_extra_calendar(),
            Action::FocusCalendar => {
                self.focus = FocusPane::Calendar;
                if self.is_narrow_terminal() {
                    self.sidebar_drawer_open = false;
                }
            }
            // Detail modal
            Action::DetailClose => self.modal = ActiveModal::None,
            Action::DetailScrollDown => {
                if let ActiveModal::Detail(ref mut ds) = self.modal {
                    ds.scroll = ds.scroll.saturating_add(1);
                }
            }
            Action::DetailScrollUp => {
                if let ActiveModal::Detail(ref mut ds) = self.modal {
                    ds.scroll = ds.scroll.saturating_sub(1);
                }
            }
            Action::DetailEditEvent => {
                if let ActiveModal::Detail(ref ds) = self.modal
                    && let Some(ev) = self.event_by_key(&ds.calendar_id, &ds.event_id).cloned()
                {
                    let editor = EventEditorState::from_event(&self.calendars, ev)
                        .with_rooms_enabled(self.config.enable_rooms);
                    self.modal = ActiveModal::Editor(Box::new(editor));
                    self.schedule_room_free_busy();
                }
            }
            Action::DetailDeleteEvent => {
                if let ActiveModal::Detail(ref ds) = self.modal
                    && let Some(ev) = self.event_by_key(&ds.calendar_id, &ds.event_id)
                {
                    self.modal = ActiveModal::ConfirmDelete {
                        calendar_id: ev.calendar_id.clone(),
                        event_id: ev.id.clone(),
                        title: ev.summary.clone(),
                    };
                }
            }
            Action::JoinMeet => self.detail_open_meet(),
            Action::CopyMeet => self.detail_copy_meet(),
            Action::OpenMorePhones => self.detail_open_more_phones(),
            Action::CopyPhone => self.detail_copy_phone(),
            Action::ToggleGeminiNotes => self.detail_toggle_gemini_notes(),
            Action::RsvpYes => self.detail_rsvp(ResponseStatus::Accepted),
            Action::RsvpNo => self.detail_rsvp(ResponseStatus::Declined),
            Action::RsvpMaybe => self.detail_rsvp(ResponseStatus::Tentative),
            Action::OpenInBrowser => self.detail_open_in_browser(),
            Action::PreviewTheme => {}
        }
    }

    fn move_date_by(&mut self, days: i64) {
        self.selected_date += Duration::days(days);
        self.ensure_valid_selection();
        self.fetch_all_visible_events(false);
    }

    fn shift_month(&mut self, delta: i32) {
        let mut year = self.selected_date.year();
        let mut month = self.selected_date.month() as i32 + delta;
        while month < 1 {
            month += 12;
            year -= 1;
        }
        while month > 12 {
            month -= 12;
            year += 1;
        }
        let max_day = last_day_of_month(year, month as u32);
        let day = self.selected_date.day().min(max_day);
        if let Some(d) = NaiveDate::from_ymd_opt(year, month as u32, day) {
            self.selected_date = d;
            self.ensure_valid_selection();
            self.fetch_all_visible_events(false);
        }
    }

    fn cycle_selected_event(&mut self, dir: isize) {
        let list: Vec<(String, String, Option<u8>)> = self
            .events_on_date(self.selected_date)
            .into_iter()
            .map(|e| {
                let hour = match &e.start {
                    crate::model::EventTime::DateTime(dt) => {
                        use chrono::Timelike;
                        Some(dt.hour() as u8)
                    }
                    crate::model::EventTime::AllDay(_) => None,
                };
                (e.calendar_id.clone(), e.id.clone(), hour)
            })
            .collect();
        if list.is_empty() {
            return;
        }
        let cur_idx = self
            .selected_event_key
            .as_ref()
            .and_then(|(cid, eid)| list.iter().position(|(c, e, _)| c == cid && e == eid))
            .unwrap_or(0);
        let next_idx = if dir >= 0 {
            (cur_idx + 1) % list.len()
        } else if cur_idx == 0 {
            list.len() - 1
        } else {
            cur_idx - 1
        };
        let (cid, eid, hour) = list[next_idx].clone();
        self.selected_event_key = Some((cid, eid));
        if let Some(h) = hour {
            let vis = self.visible_time_grid_hours();
            let max_s = self.max_time_grid_scroll_hour();
            self.selected_hour = h;
            if h < self.scroll_hour || h >= self.scroll_hour.saturating_add(vis) {
                let lead = vis.saturating_sub(1).min(2);
                self.scroll_hour = h.saturating_sub(lead).min(max_s);
            }
        }
    }

    pub fn open_detail_modal(&mut self) {
        let Some(ev) = self.selected_event().cloned() else {
            self.set_toast("No event selected on this day.", false);
            return;
        };
        self.selected_event_key = Some((ev.calendar_id.clone(), ev.id.clone()));

        let meeting_code = ev.meeting_code();
        let initial_gemini = match meeting_code.as_deref() {
            Some(code) => self
                .gemini_cache
                .get(code)
                .cloned()
                .unwrap_or(GeminiNotesState::Loading),
            None => GeminiNotesState::NotApplicable,
        };

        self.modal = ActiveModal::Detail(DetailState {
            event_id: ev.id.clone(),
            calendar_id: ev.calendar_id.clone(),
            scroll: 0,
            gemini_state: initial_gemini.clone(),
        });

        // Lazily fetch Meet API smart notes status.
        if let Some(code) = meeting_code
            && matches!(initial_gemini, GeminiNotesState::Loading)
        {
            self.in_flight += 1;
            let backend = self.backend.clone();
            let tx = self.bg_tx.clone();
            tokio::spawn(async move {
                let state = backend
                    .get_meet_smart_notes(&code)
                    .await
                    .unwrap_or_else(|e| GeminiNotesState::Unavailable(e.to_string()));
                let _ = tx.send(BgResult::GeminiNotesLoaded {
                    meeting_code: code,
                    state,
                });
            });
        }

        // Lazily fetch recurring master RRULE if instance lacks `recurrence`.
        if ev.recurrence.is_empty()
            && let Some(ref master_id) = ev.recurring_event_id
        {
            if let Some(cached) = self.master_rrule_cache.get(master_id).cloned() {
                if let Some(target) = self.events.iter_mut().find(|e| e.id == ev.id) {
                    target.recurrence = cached;
                }
            } else {
                let backend = self.backend.clone();
                let tx = self.bg_tx.clone();
                let cid = ev.calendar_id.clone();
                let cname = ev.calendar_name.clone();
                let cidx = ev.calendar_color_index;
                let eid = ev.id.clone();
                let mid = master_id.clone();
                tokio::spawn(async move {
                    if let Ok(master) = backend.get_event(&cid, &cname, cidx, &mid).await
                        && !master.recurrence.is_empty()
                    {
                        let _ = tx.send(BgResult::MasterRecurrenceLoaded {
                            event_id: eid,
                            recurrence: master.recurrence,
                        });
                    }
                });
            }
        }
    }

    fn open_editor_for_selected(&mut self) {
        let Some(ev) = self.selected_event().cloned() else {
            self.set_toast("No event selected to edit.", false);
            return;
        };
        let editor = EventEditorState::from_event(&self.calendars, ev)
            .with_rooms_enabled(self.config.enable_rooms);
        self.modal = ActiveModal::Editor(Box::new(editor));
        self.schedule_room_free_busy();
    }

    fn open_delete_confirm_for_selected(&mut self) {
        let Some(ev) = self.selected_event().cloned() else {
            self.set_toast("No event selected to delete.", false);
            return;
        };
        self.modal = ActiveModal::ConfirmDelete {
            calendar_id: ev.calendar_id,
            event_id: ev.id,
            title: ev.summary,
        };
    }

    pub fn spawn_save_event(&mut self, draft: EventDraft, existing: Option<CalendarEvent>) {
        let is_new = existing.is_none();
        let owner = self.my_email();
        let had_guests = super::contacts::has_other_guests(owner.as_deref(), &draft.attendees)
            || existing.as_ref().is_some_and(|ex| {
                ex.guests().iter().any(|a| {
                    !a.is_self && owner.as_deref().is_none_or(|o| !a.email.eq_ignore_ascii_case(o))
                })
            });
        let send_updates = draft.send_updates;
        let (cname, cidx) = self
            .calendars
            .iter()
            .find(|c| c.id == draft.calendar_id)
            .map(|c| (c.summary.clone(), c.color_index))
            .unwrap_or_else(|| ("Primary".to_string(), 0));

        self.in_flight += 1;
        let backend = self.backend.clone();
        let tx = self.bg_tx.clone();
        tokio::spawn(async move {
            let res = match existing {
                Some(ex) => backend
                    .update_event(&ex.calendar_id, &cname, cidx, &ex.id, &draft, &ex)
                    .await
                    .map_err(|e| e.to_string()),
                None => backend
                    .create_event(&draft.calendar_id, &cname, cidx, &draft)
                    .await
                    .map_err(|e| e.to_string()),
            };
            let _ = tx.send(BgResult::EventSaved {
                is_new,
                had_guests,
                send_updates,
                result: res,
            });
        });
    }

    pub fn spawn_delete_event(&mut self, calendar_id: String, event_id: String) {
        self.in_flight += 1;
        let backend = self.backend.clone();
        let tx = self.bg_tx.clone();
        tokio::spawn(async move {
            let res = backend
                .delete_event(&calendar_id, &event_id)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(BgResult::EventDeleted {
                calendar_id,
                event_id,
                result: res,
            });
        });
    }

    fn resize_sidebar(&mut self, delta: i16) {
        let max_w = if self.is_narrow_terminal() {
            if !self.sidebar_drawer_open {
                if delta > 0 {
                    self.sidebar_drawer_open = true;
                    self.focus = FocusPane::Sidebar;
                }
                return;
            }
            self.terminal_width
                .saturating_sub(4)
                .clamp(config::MIN_SIDEBAR_WIDTH, config::MAX_SIDEBAR_WIDTH)
        } else {
            if !self.show_sidebar {
                if delta > 0 {
                    self.show_sidebar = true;
                }
                return;
            }
            self.terminal_width
                .saturating_sub(40)
                .clamp(config::MIN_SIDEBAR_WIDTH, config::MAX_SIDEBAR_WIDTH)
        };
        let current = self
            .config
            .sidebar_width
            .clamp(config::MIN_SIDEBAR_WIDTH, max_w);
        if self.is_narrow_terminal() && delta < 0 && current <= config::MIN_SIDEBAR_WIDTH {
            self.sidebar_drawer_open = false;
            self.focus = FocusPane::Calendar;
            return;
        }
        let next = (current as i32 + delta as i32)
            .clamp(config::MIN_SIDEBAR_WIDTH as i32, max_w as i32) as u16;
        if next != self.config.sidebar_width {
            self.config.sidebar_width = next;
            if !self.backend.is_demo() {
                let _ = config::save_app_config(&self.config);
            }
        }
    }

    fn toggle_sidebar_calendar(&mut self) {
        let Some(cal) = self.calendars.get_mut(self.sidebar_cursor) else {
            return;
        };
        cal.visible = !cal.visible;
        let cid = cal.id.clone();
        let now_visible = cal.visible;
        let is_extra = cal.is_extra_user;

        if now_visible {
            self.config.disabled_calendars.retain(|id| id != &cid);
            if !self.events.iter().any(|e| e.calendar_id == cid) {
                self.fetch_events_for_calendar(&cid);
            }
        } else if !self.config.disabled_calendars.contains(&cid) {
            self.config.disabled_calendars.push(cid.clone());
        }

        if is_extra
            && let Some(ex) = self
                .config
                .extra_calendars
                .iter_mut()
                .find(|e| e.email.eq_ignore_ascii_case(&cid))
        {
            ex.visible = now_visible;
        }
        if !self.backend.is_demo() {
            let _ = config::save_app_config(&self.config);
        }
        self.ensure_valid_selection();
    }

    pub fn add_extra_user_calendar(&mut self, email: String) {
        if self
            .calendars
            .iter()
            .any(|c| c.id.eq_ignore_ascii_case(&email))
        {
            self.set_toast(format!("Calendar already listed: {email}"), false);
            return;
        }
        let color_index = self.calendars.len();
        let cal = CalendarInfo {
            id: email.clone(),
            summary: email.clone(),
            primary: false,
            access_role: "reader".into(),
            background_color: None,
            visible: true,
            is_extra_user: true,
            default_reminders: vec![],
            color_index,
        };
        self.calendars.push(cal);
        self.sidebar_cursor = self.calendars.len() - 1;
        if !self
            .config
            .extra_calendars
            .iter()
            .any(|e| e.email.eq_ignore_ascii_case(&email))
        {
            self.config.extra_calendars.push(ExtraCalendarConfig {
                email: email.clone(),
                label: None,
                color: None,
                visible: true,
            });
            if !self.backend.is_demo() {
                let _ = config::save_app_config(&self.config);
            }
        }
        self.fetch_events_for_calendar(&email);
        self.set_toast(format!("Added user calendar: {email}"), false);
    }

    fn remove_sidebar_extra_calendar(&mut self) {
        let Some(cal) = self.calendars.get(self.sidebar_cursor) else {
            return;
        };
        if !cal.is_extra_user {
            self.set_toast("Only added user calendars can be removed (use Space to hide).", true);
            return;
        }
        let cid = cal.id.clone();
        self.calendars.remove(self.sidebar_cursor);
        self.events.retain(|e| e.calendar_id != cid);
        self.config
            .extra_calendars
            .retain(|e| !e.email.eq_ignore_ascii_case(&cid));
        if !self.backend.is_demo() {
            let _ = config::save_app_config(&self.config);
        }
        self.sidebar_cursor = self
            .sidebar_cursor
            .min(self.calendars.len().saturating_sub(1));
        self.ensure_valid_selection();
        self.set_toast(format!("Removed user calendar: {cid}"), false);
    }

    fn current_detail_event(&self) -> Option<&CalendarEvent> {
        let ActiveModal::Detail(ref ds) = self.modal else {
            return None;
        };
        self.event_by_key(&ds.calendar_id, &ds.event_id)
    }

    fn detail_open_meet(&mut self) {
        let Some(uri) = self.current_detail_event().and_then(CalendarEvent::meet_uri).map(str::to_string) else {
            self.set_toast("No Google Meet link on this event.", true);
            return;
        };
        open_url_with_toast(self, &uri, "Opened Google Meet link");
    }

    fn detail_copy_meet(&mut self) {
        let Some(uri) = self.current_detail_event().and_then(CalendarEvent::meet_uri).map(str::to_string) else {
            self.set_toast("No Google Meet link to copy.", true);
            return;
        };
        copy_to_clipboard_with_toast(self, &uri, "Copied Meet link to clipboard");
    }

    fn detail_open_more_phones(&mut self) {
        let Some(uri) = self
            .current_detail_event()
            .and_then(|e| e.conference.as_ref())
            .and_then(|c| c.more_phones_uri.clone())
        else {
            self.set_toast("No extra phone numbers link on this event.", true);
            return;
        };
        open_url_with_toast(self, &uri, "Opened more phone numbers");
    }

    fn detail_copy_phone(&mut self) {
        let Some(text) = self
            .current_detail_event()
            .and_then(|e| e.conference.as_ref())
            .and_then(|c| c.phone_entries.first())
            .map(crate::model::PhoneEntry::copy_text)
        else {
            self.set_toast("No phone dial-in details to copy.", true);
            return;
        };
        copy_to_clipboard_with_toast(self, &text, "Copied phone number & PIN");
    }

    fn detail_toggle_gemini_notes(&mut self) {
        let (code, current) = match &self.modal {
            ActiveModal::Detail(ds) => (
                self.event_by_key(&ds.calendar_id, &ds.event_id)
                    .and_then(CalendarEvent::meeting_code),
                ds.gemini_state.clone(),
            ),
            _ => return,
        };
        let Some(meeting_code) = code else {
            self.set_toast("Gemini meeting notes require a Google Meet link.", true);
            return;
        };
        if matches!(current, GeminiNotesState::Unavailable(_)) {
            self.set_toast("Cannot modify Gemini notes for this meeting (insufficient permission).", true);
            return;
        }
        let target_enabled = !matches!(current, GeminiNotesState::On);
        if let ActiveModal::Detail(ref mut ds) = self.modal {
            ds.gemini_state = GeminiNotesState::Loading;
        }
        self.in_flight += 1;
        let backend = self.backend.clone();
        let tx = self.bg_tx.clone();
        tokio::spawn(async move {
            let res = backend
                .set_meet_smart_notes(&meeting_code, target_enabled)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(BgResult::GeminiNotesUpdated {
                meeting_code,
                result: res,
            });
        });
    }

    fn detail_rsvp(&mut self, status: ResponseStatus) {
        let Some(ev) = self.current_detail_event().cloned() else {
            return;
        };
        if !self.can_rsvp(&ev) {
            let msg = if ev.is_self_organizer() {
                "RSVP is not available for events you organize."
            } else if ev.attendees.iter().any(|a| a.is_self) {
                "RSVP is not available on this calendar."
            } else {
                "You are not listed as an attendee on this event."
            };
            self.set_toast(msg, true);
            return;
        }
        self.in_flight += 1;
        let backend = self.backend.clone();
        let tx = self.bg_tx.clone();
        let cid = ev.calendar_id.clone();
        let cname = ev.calendar_name.clone();
        let cidx = ev.calendar_color_index;
        let eid = ev.id.clone();
        tokio::spawn(async move {
            let res = backend
                .rsvp_event(&cid, &cname, cidx, &eid, &ev, status)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(BgResult::RsvpUpdated { result: res });
        });
    }

    fn detail_open_in_browser(&mut self) {
        let Some(uri) = self
            .current_detail_event()
            .and_then(|e| e.html_link.clone())
        else {
            self.set_toast("No Google Calendar web link on this event.", true);
            return;
        };
        open_url_with_toast(self, &uri, "Opened event in browser");
    }

    fn primary_calendar_info(&self) -> (String, String, usize) {
        self.calendars
            .iter()
            .find(|c| c.primary)
            .map(|c| (c.id.clone(), c.summary.clone(), c.color_index))
            .unwrap_or_else(|| ("primary".to_string(), "Primary".to_string(), 0))
    }

    fn open_working_location_modal(&mut self) {
        let (primary_id, _, _) = self.primary_calendar_info();
        let existing = self
            .working_locations_on_date(self.selected_date)
            .into_iter()
            .find(|e| e.calendar_id == primary_id);

        let (existing_id, selected, custom_label) = match existing {
            Some(ev) => {
                let (sel, label) = match &ev.working_location {
                    Some(WorkingLocationKind::HomeOffice) => (0, String::new()),
                    Some(WorkingLocationKind::OfficeLocation { .. }) => (1, String::new()),
                    Some(WorkingLocationKind::CustomLocation { label }) => {
                        (2, label.clone().unwrap_or_default())
                    }
                    None => match ev.working_location_badge() {
                        Some(("⌂", _)) => (0, String::new()),
                        Some(("⌷", _)) => (1, String::new()),
                        Some((_, l)) => (2, l),
                        None => (0, String::new()),
                    },
                };
                (Some(ev.id.clone()), sel, label)
            }
            None => (None, 0, String::new()),
        };

        self.modal = ActiveModal::WorkingLocation(WorkingLocationModalState {
            date: self.selected_date,
            existing_id,
            selected,
            custom_input: TextInput::new(custom_label),
            error: None,
        });
    }

    pub fn spawn_set_working_location(
        &mut self,
        date: NaiveDate,
        existing_id: Option<String>,
        kind: Option<WorkingLocationKind>,
    ) {
        let (cid, cname, cidx) = self.primary_calendar_info();
        let existing_ids: Vec<String> = self
            .working_locations_on_date(date)
            .into_iter()
            .filter(|e| e.calendar_id == cid)
            .map(|e| e.id.clone())
            .collect();

        if kind.is_none() && existing_ids.is_empty() {
            self.modal = ActiveModal::None;
            self.set_toast("No working location set for this day.", false);
            return;
        }

        self.in_flight += 1;
        let backend = self.backend.clone();
        let tx = self.bg_tx.clone();
        tokio::spawn(async move {
            match kind {
                Some(k) => {
                    let target_id = existing_id.or_else(|| existing_ids.first().cloned());
                    let duplicates: Vec<String> = existing_ids
                        .into_iter()
                        .filter(|id| target_id.as_deref() != Some(id.as_str()))
                        .collect();
                    let res = backend
                        .set_working_location(&cid, &cname, cidx, date, target_id.as_deref(), k)
                        .await;
                    match res {
                        Ok(ev) => {
                            for dup in &duplicates {
                                let _ = backend.delete_event(&cid, dup).await;
                            }
                            let _ = tx.send(BgResult::WorkingLocationUpdated {
                                calendar_id: cid,
                                cleared_ids: duplicates,
                                result: Ok(Some(ev)),
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(BgResult::WorkingLocationUpdated {
                                calendar_id: cid,
                                cleared_ids: vec![],
                                result: Err(e.to_string()),
                            });
                        }
                    }
                }
                None => {
                    let mut first_err = None;
                    for id in &existing_ids {
                        if let Err(e) = backend.delete_event(&cid, id).await {
                            first_err = Some(e.to_string());
                            break;
                        }
                    }
                    let result = match first_err {
                        Some(e) => Err(e),
                        None => Ok(None),
                    };
                    let _ = tx.send(BgResult::WorkingLocationUpdated {
                        calendar_id: cid,
                        cleared_ids: existing_ids,
                        result,
                    });
                }
            }
        });
    }
}

fn last_day_of_month(year: i32, month: u32) -> u32 {
    let next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    };
    next.and_then(|d| d.pred_opt()).map_or(28, |d| d.day())
}

fn open_url_with_toast(app: &mut App, url: &str, ok_msg: &str) {
    match open::that(url) {
        Ok(()) => app.set_toast(ok_msg, false),
        Err(e) => app.set_toast(format!("Failed to open browser: {e}"), true),
    }
}

fn copy_to_clipboard_with_toast(app: &mut App, text: &str, ok_msg: &str) {
    match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(text.to_string())) {
        Ok(()) => app.set_toast(ok_msg, false),
        Err(e) => app.set_toast(format!("Clipboard unavailable: {e}"), true),
    }
}
