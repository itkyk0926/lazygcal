pub mod rrule;

use chrono::{DateTime, Local, NaiveDate, Timelike};
use serde::{Deserialize, Serialize};

use crate::config::DefaultView;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewMode {
    Month,
    #[default]
    Week,
    Day,
}

impl From<DefaultView> for ViewMode {
    fn from(v: DefaultView) -> Self {
        match v {
            DefaultView::Month => ViewMode::Month,
            DefaultView::Week => ViewMode::Week,
            DefaultView::Day => ViewMode::Day,
        }
    }
}

impl ViewMode {
    pub fn label(self) -> &'static str {
        match self {
            ViewMode::Month => "Month",
            ViewMode::Week => "Week",
            ViewMode::Day => "Day",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reminder {
    pub method: String,
    pub minutes: u32,
}

impl Reminder {
    pub fn label(&self) -> String {
        let time_text = if self.minutes == 0 {
            "At time of event".to_string()
        } else if self.minutes.is_multiple_of(1440) {
            let d = self.minutes / 1440;
            if d == 1 {
                "1 day before".to_string()
            } else {
                format!("{d} days before")
            }
        } else if self.minutes.is_multiple_of(60) {
            let h = self.minutes / 60;
            if h == 1 {
                "1 hour before".to_string()
            } else {
                format!("{h} hours before")
            }
        } else if self.minutes == 1 {
            "1 minute before".to_string()
        } else {
            format!("{} minutes before", self.minutes)
        };
        if self.method.eq_ignore_ascii_case("email") {
            format!("{time_text} (email)")
        } else {
            time_text
        }
    }
}

#[derive(Debug, Clone)]
pub struct CalendarInfo {
    pub id: String,
    pub summary: String,
    pub primary: bool,
    pub access_role: String,
    pub background_color: Option<String>,
    pub visible: bool,
    pub is_extra_user: bool,
    pub default_reminders: Vec<Reminder>,
    pub color_index: usize,
}

impl CalendarInfo {
    pub fn is_my_calendar(&self) -> bool {
        self.primary || (!self.is_extra_user && self.access_role == "owner")
    }
}

/// Orders calendars with primary first, then other owned ("My calendars"),
/// then subscribed/shared calendars, then extra added users ("Other calendars"),
/// and re-indexes `color_index` so primary always receives palette index 0.
pub fn sort_calendars(calendars: &mut [CalendarInfo]) {
    calendars.sort_by_key(|c| (!c.primary, !c.is_my_calendar(), c.is_extra_user));
    for (idx, cal) in calendars.iter_mut().enumerate() {
        cal.color_index = idx;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventTime {
    AllDay(NaiveDate),
    DateTime(DateTime<Local>),
}

impl EventTime {
    pub fn date(&self) -> NaiveDate {
        match self {
            EventTime::AllDay(d) => *d,
            EventTime::DateTime(dt) => dt.date_naive(),
        }
    }

    pub fn is_all_day(&self) -> bool {
        matches!(self, EventTime::AllDay(_))
    }

    pub fn sort_key(&self) -> (NaiveDate, u32) {
        match self {
            EventTime::AllDay(d) => (*d, 0),
            EventTime::DateTime(dt) => (dt.date_naive(), dt.num_seconds_from_midnight() + 1),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ResponseStatus {
    Accepted,
    Declined,
    Tentative,
    #[default]
    NeedsAction,
}

impl ResponseStatus {
    pub fn from_api(s: Option<&str>) -> Self {
        match s {
            Some("accepted") => ResponseStatus::Accepted,
            Some("declined") => ResponseStatus::Declined,
            Some("tentative") => ResponseStatus::Tentative,
            _ => ResponseStatus::NeedsAction,
        }
    }

    pub fn to_api(self) -> &'static str {
        match self {
            ResponseStatus::Accepted => "accepted",
            ResponseStatus::Declined => "declined",
            ResponseStatus::Tentative => "tentative",
            ResponseStatus::NeedsAction => "needsAction",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ResponseStatus::Accepted => "Yes",
            ResponseStatus::Declined => "No",
            ResponseStatus::Tentative => "Maybe",
            ResponseStatus::NeedsAction => "Awaiting",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            ResponseStatus::Accepted => "✓",
            ResponseStatus::Declined => "✗",
            ResponseStatus::Tentative => "?",
            ResponseStatus::NeedsAction => "○",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Person {
    pub email: String,
    pub display_name: Option<String>,
    pub is_self: bool,
}

impl Person {
    pub fn label(&self) -> &str {
        if let Some(ref name) = self.display_name
            && !name.trim().is_empty()
        {
            return name.as_str();
        }
        if !self.email.is_empty() {
            return self.email.as_str();
        }
        "Unknown"
    }
}

#[derive(Debug, Clone)]
pub struct Attendee {
    pub email: String,
    pub display_name: Option<String>,
    pub organizer: bool,
    pub is_self: bool,
    pub resource: bool,
    pub optional: bool,
    pub response_status: ResponseStatus,
    pub comment: Option<String>,
}

impl Attendee {
    pub fn label(&self) -> &str {
        if let Some(ref name) = self.display_name
            && !name.trim().is_empty()
        {
            return name.as_str();
        }
        if !self.email.is_empty() {
            return self.email.as_str();
        }
        "Guest"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ContactSource {
    Calendar,
    Directory,
    Contacts,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactCandidate {
    pub email: String,
    pub display_name: Option<String>,
    pub source: ContactSource,
    pub frequency: usize,
}

impl ContactCandidate {
    pub fn display_label(&self) -> String {
        if let Some(ref name) = self.display_name {
            let trimmed = name.trim();
            if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case(&self.email) {
                return format!("{trimmed} <{}>", self.email);
            }
        }
        self.email.clone()
    }

    pub fn source_tag(&self) -> &'static str {
        match self.source {
            ContactSource::Calendar => "Cal",
            ContactSource::Directory => "Dir",
            ContactSource::Contacts => "Contacts",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RoomSource {
    Config,
    Calendar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomAvailability {
    Free,
    Busy,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomCandidate {
    pub email: String,
    pub display_name: Option<String>,
    pub source: RoomSource,
    pub frequency: usize,
}

impl RoomCandidate {
    pub fn display_label(&self) -> String {
        if let Some(ref name) = self.display_name {
            let trimmed = name.trim();
            if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case(&self.email) {
                return trimmed.to_string();
            }
        }
        self.email.clone()
    }

    pub fn source_tag(&self) -> &'static str {
        match self.source {
            RoomSource::Config => "Cfg",
            RoomSource::Calendar => "Cal",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PhoneEntry {
    pub label: String,
    pub uri: String,
    pub pin: Option<String>,
    pub region_code: Option<String>,
}

impl PhoneEntry {
    pub fn copy_text(&self) -> String {
        match &self.pin {
            Some(pin) if !pin.is_empty() => format!("{} PIN: {}", self.label, pin),
            _ => self.label.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ConferenceInfo {
    pub solution_name: String,
    pub conference_id: Option<String>,
    pub video_uri: Option<String>,
    pub video_label: Option<String>,
    pub phone_entries: Vec<PhoneEntry>,
    pub more_phones_uri: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum GeminiNotesState {
    #[default]
    NotApplicable,
    Unknown,
    Loading,
    On,
    Off,
    Unavailable(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EventType {
    #[default]
    Default,
    WorkingLocation,
    OutOfOffice,
    FocusTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkingLocationKind {
    HomeOffice,
    OfficeLocation { label: Option<String> },
    CustomLocation { label: Option<String> },
}

impl WorkingLocationKind {
    pub fn icon(&self) -> &'static str {
        match self {
            WorkingLocationKind::HomeOffice => "⌂",
            WorkingLocationKind::OfficeLocation { .. } => "⌷",
            WorkingLocationKind::CustomLocation { .. } => "⌖",
        }
    }

    pub fn display_label(&self, fallback_summary: &str) -> String {
        match self {
            WorkingLocationKind::HomeOffice => "Home".to_string(),
            WorkingLocationKind::OfficeLocation { label } => label
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Office")
                .to_string(),
            WorkingLocationKind::CustomLocation { label } => label
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(fallback_summary)
                .to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CalendarEvent {
    pub id: String,
    pub calendar_id: String,
    pub calendar_name: String,
    pub calendar_color_index: usize,
    pub summary: String,
    pub description: Option<String>,
    pub location: Option<String>,
    pub start: EventTime,
    pub end: EventTime,
    pub html_link: Option<String>,
    pub color_id: Option<String>,
    pub creator: Option<Person>,
    pub organizer: Option<Person>,
    pub updated: Option<DateTime<Local>>,
    pub attendees: Vec<Attendee>,
    pub conference: Option<ConferenceInfo>,
    pub reminders_use_default: bool,
    pub reminders_overrides: Vec<Reminder>,
    pub resolved_reminders: Vec<Reminder>,
    pub recurrence: Vec<String>,
    pub recurring_event_id: Option<String>,
    pub event_type: EventType,
    pub working_location: Option<WorkingLocationKind>,
}

impl CalendarEvent {
    pub fn is_all_day(&self) -> bool {
        self.start.is_all_day()
    }

    pub fn is_working_location(&self) -> bool {
        self.event_type == EventType::WorkingLocation
    }

    pub fn working_location_badge(&self) -> Option<(&'static str, String)> {
        if !self.is_working_location() {
            return None;
        }
        if let Some(ref kind) = self.working_location {
            return Some((kind.icon(), kind.display_label(&self.summary)));
        }
        let lower = self.summary.trim().to_ascii_lowercase();
        if lower == "home" || lower.contains("在宅") {
            Some(("⌂", "Home".to_string()))
        } else if lower == "office" || lower.contains("出社") {
            Some(("⌷", "Office".to_string()))
        } else {
            Some(("⌖", self.summary.clone()))
        }
    }

    pub fn guests(&self) -> Vec<&Attendee> {
        self.attendees.iter().filter(|a| !a.resource).collect()
    }

    pub fn room_resources(&self) -> Vec<&Attendee> {
        self.attendees.iter().filter(|a| a.resource).collect()
    }

    pub fn my_response_status(&self) -> Option<ResponseStatus> {
        self.attendees
            .iter()
            .find(|a| a.is_self)
            .map(|a| a.response_status)
    }

    pub fn is_self_organizer(&self) -> bool {
        if self.organizer.as_ref().is_some_and(|o| o.is_self) {
            return true;
        }
        if let Some(me) = self.attendees.iter().find(|a| a.is_self) {
            if me.organizer {
                return true;
            }
            if let Some(ref org) = self.organizer
                && !org.email.is_empty()
                && org.email.eq_ignore_ascii_case(&me.email)
            {
                return true;
            }
        }
        false
    }

    pub fn can_rsvp(&self) -> bool {
        if self.event_type != EventType::Default {
            return false;
        }
        if self.is_self_organizer() {
            return false;
        }
        self.attendees.iter().any(|a| a.is_self)
    }

    pub fn effective_location(&self) -> Option<String> {
        if let Some(ref loc) = self.location
            && !loc.trim().is_empty()
        {
            return Some(loc.trim().to_string());
        }
        let rooms: Vec<&str> = self
            .room_resources()
            .into_iter()
            .map(Attendee::label)
            .collect();
        if rooms.is_empty() {
            None
        } else {
            Some(rooms.join(", "))
        }
    }

    pub fn has_meet(&self) -> bool {
        self.conference
            .as_ref()
            .is_some_and(|c| c.video_uri.is_some())
    }

    pub fn meet_uri(&self) -> Option<&str> {
        self.conference.as_ref().and_then(|c| c.video_uri.as_deref())
    }

    pub fn meeting_code(&self) -> Option<String> {
        let conf = self.conference.as_ref()?;
        if let Some(ref id) = conf.conference_id
            && !id.trim().is_empty()
        {
            return Some(id.trim().to_string());
        }
        if let Some(ref uri) = conf.video_uri
            && let Some(code) = uri.rsplit('/').next()
        {
            let clean = code.split('?').next().unwrap_or(code).trim();
            if !clean.is_empty() && clean.contains('-') {
                return Some(clean.to_string());
            }
        }
        None
    }

    pub fn recurrence_text(&self) -> Option<String> {
        self.recurrence
            .iter()
            .find(|r| r.to_ascii_uppercase().starts_with("RRULE:"))
            .and_then(|r| rrule::format_rrule(r))
    }

    pub fn sanitized_description(&self) -> Option<String> {
        let raw = self.description.as_deref()?;
        let cleaned = sanitize_html(raw);
        if cleaned.is_empty() {
            None
        } else {
            Some(cleaned)
        }
    }

    pub fn formatted_date_range(&self) -> String {
        match (&self.start, &self.end) {
            (EventTime::AllDay(s), EventTime::AllDay(e)) => {
                let last = e.pred_opt().unwrap_or(*s);
                if last <= *s {
                    s.format("%A, %B %-d, %Y").to_string()
                } else {
                    format!(
                        "{} – {}",
                        s.format("%a, %b %-d"),
                        last.format("%a, %b %-d, %Y")
                    )
                }
            }
            (EventTime::DateTime(s), EventTime::DateTime(e)) => {
                if s.date_naive() == e.date_naive() {
                    s.format("%A, %B %-d").to_string()
                } else {
                    format!("{} – {}", s.format("%a, %b %-d"), e.format("%a, %b %-d"))
                }
            }
            (s, _) => s.date().format("%A, %B %-d").to_string(),
        }
    }

    pub fn formatted_time_range(&self, use_24h: bool) -> String {
        match (&self.start, &self.end) {
            (EventTime::AllDay(_), _) => "All day".to_string(),
            (EventTime::DateTime(s), EventTime::DateTime(e)) => {
                if use_24h {
                    format!("{} – {}", s.format("%H:%M"), e.format("%H:%M"))
                } else {
                    format!(
                        "{} – {}",
                        format_12h(s),
                        format_12h(e)
                    )
                }
            }
            _ => "—".to_string(),
        }
    }

    pub fn short_start_time(&self, use_24h: bool) -> String {
        match &self.start {
            EventTime::AllDay(_) => "All day".to_string(),
            EventTime::DateTime(s) => {
                if use_24h {
                    s.format("%H:%M").to_string()
                } else {
                    format_12h(s)
                }
            }
        }
    }
}

fn format_12h(dt: &DateTime<Local>) -> String {
    let hour24 = dt.hour();
    let minute = dt.minute();
    let suffix = if hour24 < 12 { "am" } else { "pm" };
    let hour12 = match hour24 % 12 {
        0 => 12,
        h => h,
    };
    if minute == 0 {
        format!("{hour12}{suffix}")
    } else {
        format!("{hour12}:{minute:02}{suffix}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SendUpdates {
    All,
    ExternalOnly,
    #[default]
    None,
}

impl SendUpdates {
    pub fn to_api(self) -> &'static str {
        match self {
            SendUpdates::All => "all",
            SendUpdates::ExternalOnly => "externalOnly",
            SendUpdates::None => "none",
        }
    }
}

#[derive(Debug, Clone)]
pub struct EventDraft {
    pub calendar_id: String,
    pub summary: String,
    pub start: EventTime,
    pub end: EventTime,
    pub location: Option<String>,
    pub description: Option<String>,
    pub attendees: Vec<String>,
    pub rooms: Vec<String>,
    pub add_google_meet: bool,
    pub use_default_reminder: bool,
    pub reminder_minutes: Option<u32>,
    pub send_updates: SendUpdates,
}

/// Strips basic HTML tags produced by Google Calendar descriptions and decodes common entities.
pub fn sanitize_html(input: &str) -> String {
    // Replace line-breaking tags before stripping remaining tags.
    let mut normalized = String::with_capacity(input.len());
    let lower = input.to_ascii_lowercase();
    let mut i = 0;
    while i < input.len() {
        if lower[i..].starts_with("<br")
            && let Some(rel_end) = lower[i..].find('>')
        {
            normalized.push('\n');
            i += rel_end + 1;
            continue;
        }
        if lower[i..].starts_with("</p>") {
            normalized.push('\n');
            i += 4;
            continue;
        }
        if lower[i..].starts_with("</li>") {
            normalized.push('\n');
            i += 5;
            continue;
        }
        if lower[i..].starts_with("<li")
            && let Some(rel_end) = lower[i..].find('>')
        {
            normalized.push_str("• ");
            i += rel_end + 1;
            continue;
        }
        let ch = input[i..].chars().next().unwrap();
        normalized.push(ch);
        i += ch.len_utf8();
    }

    // Strip remaining <...> tags.
    let mut no_tags = String::with_capacity(normalized.len());
    let mut in_tag = false;
    for ch in normalized.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => no_tags.push(ch),
            _ => {}
        }
    }

    // Decode common HTML entities.
    let decoded = no_tags
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'");

    // Trim trailing spaces and collapse >= 3 consecutive newlines.
    let mut out_lines: Vec<&str> = Vec::new();
    let mut empty_run = 0;
    for line in decoded.lines() {
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            empty_run += 1;
            if empty_run <= 1 && !out_lines.is_empty() {
                out_lines.push("");
            }
        } else {
            empty_run = 0;
            out_lines.push(trimmed);
        }
    }
    while out_lines.last() == Some(&"") {
        out_lines.pop();
    }
    out_lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_google_calendar_html_description() {
        let html = "<p>Agenda:<br/>1. Review &amp; plan</p><ul><li>Item &lt;A&gt;</li><li>Item &quot;B&quot;&nbsp;ok</li></ul><a href=\"https://example.com\">Docs</a>";
        let cleaned = sanitize_html(html);
        assert_eq!(
            cleaned,
            "Agenda:\n1. Review & plan\n• Item <A>\n• Item \"B\" ok\nDocs"
        );
    }

    #[test]
    fn effective_location_falls_back_to_room_resource() {
        let event = CalendarEvent {
            id: "1".into(),
            calendar_id: "primary".into(),
            calendar_name: "Primary".into(),
            calendar_color_index: 0,
            summary: "Standup".into(),
            description: None,
            location: None,
            start: EventTime::AllDay(NaiveDate::from_ymd_opt(2026, 12, 23).unwrap()),
            end: EventTime::AllDay(NaiveDate::from_ymd_opt(2026, 12, 24).unwrap()),
            html_link: None,
            color_id: None,
            creator: None,
            organizer: None,
            updated: None,
            attendees: vec![Attendee {
                email: "room@resource.calendar.google.com".into(),
                display_name: Some("会議室A-Huddle (12人)".into()),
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
        assert_eq!(
            event.effective_location().as_deref(),
            Some("会議室A-Huddle (12人)")
        );
        assert!(event.guests().is_empty());
        assert_eq!(event.room_resources().len(), 1);
    }

    #[test]
    fn sort_calendars_places_primary_first_and_groups_my_vs_other() {
        let mk = |id: &str, primary: bool, role: &str, extra: bool| CalendarInfo {
            id: id.into(),
            summary: id.into(),
            primary,
            access_role: role.into(),
            background_color: None,
            visible: true,
            is_extra_user: extra,
            default_reminders: vec![],
            color_index: 99,
        };
        let mut cals = vec![
            mk("Holidays in Japan", false, "reader", false),
            mk("extra@example.com", false, "reader", true),
            mk("personal.demo@gmail.com", false, "reader", false),
            mk("tasks-owned", false, "owner", false),
            mk("alex.yamada@example.com", true, "owner", false),
        ];

        sort_calendars(&mut cals);
        let ids: Vec<&str> = cals.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "alex.yamada@example.com",
                "tasks-owned",
                "Holidays in Japan",
                "personal.demo@gmail.com",
                "extra@example.com",
            ]
        );
        assert!(cals[0].is_my_calendar());
        assert!(cals[1].is_my_calendar());
        assert!(!cals[2].is_my_calendar());
        assert!(!cals[3].is_my_calendar());
        assert!(!cals[4].is_my_calendar());
        let indices: Vec<usize> = cals.iter().map(|c| c.color_index).collect();
        assert_eq!(indices, vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn can_rsvp_only_for_non_organizer_invited_default_events() {
        let base_event = |organizer: Option<Person>,
                          attendees: Vec<Attendee>,
                          event_type: EventType| CalendarEvent {
            id: "ev".into(),
            calendar_id: "primary".into(),
            calendar_name: "Primary".into(),
            calendar_color_index: 0,
            summary: "Event".into(),
            description: None,
            location: None,
            start: EventTime::AllDay(NaiveDate::from_ymd_opt(2026, 12, 23).unwrap()),
            end: EventTime::AllDay(NaiveDate::from_ymd_opt(2026, 12, 24).unwrap()),
            html_link: None,
            color_id: None,
            creator: None,
            organizer,
            updated: None,
            attendees,
            conference: None,
            reminders_use_default: true,
            reminders_overrides: vec![],
            resolved_reminders: vec![],
            recurrence: vec![],
            recurring_event_id: None,
            event_type,
            working_location: None,
        };
        let mk_att = |email: &str, organizer: bool, is_self: bool| Attendee {
            email: email.into(),
            display_name: None,
            organizer,
            is_self,
            resource: false,
            optional: false,
            response_status: ResponseStatus::NeedsAction,
            comment: None,
        };

        // Invited non-organizer attendee on Default event -> can RSVP.
        let invited = base_event(
            Some(Person {
                email: "boss@example.com".into(),
                display_name: None,
                is_self: false,
            }),
            vec![mk_att("me@example.com", false, true)],
            EventType::Default,
        );
        assert!(!invited.is_self_organizer());
        assert!(invited.can_rsvp());

        // Self-organized with guests -> cannot RSVP.
        let self_org_with_guests = base_event(
            Some(Person {
                email: "me@example.com".into(),
                display_name: None,
                is_self: true,
            }),
            vec![
                mk_att("me@example.com", true, true),
                mk_att("guest@example.com", false, false),
            ],
            EventType::Default,
        );
        assert!(self_org_with_guests.is_self_organizer());
        assert!(!self_org_with_guests.can_rsvp());

        // Self-organized solo -> cannot RSVP.
        let self_org_solo = base_event(
            Some(Person {
                email: "me@example.com".into(),
                display_name: None,
                is_self: true,
            }),
            vec![],
            EventType::Default,
        );
        assert!(self_org_solo.is_self_organizer());
        assert!(!self_org_solo.can_rsvp());

        // No self attendee -> cannot RSVP.
        let not_invited = base_event(
            Some(Person {
                email: "other@example.com".into(),
                display_name: None,
                is_self: false,
            }),
            vec![],
            EventType::Default,
        );
        assert!(!not_invited.is_self_organizer());
        assert!(!not_invited.can_rsvp());

        // Attendee has organizer=true and is_self=true when organizer field is None.
        let att_org = base_event(None, vec![mk_att("me@example.com", true, true)], EventType::Default);
        assert!(att_org.is_self_organizer());
        assert!(!att_org.can_rsvp());

        // Organizer email matches self attendee email (case-insensitive) even without flags.
        let email_match = base_event(
            Some(Person {
                email: "ME@Example.com".into(),
                display_name: None,
                is_self: false,
            }),
            vec![mk_att("me@example.com", false, true)],
            EventType::Default,
        );
        assert!(email_match.is_self_organizer());
        assert!(!email_match.can_rsvp());

        // Non-default event types -> cannot RSVP.
        for ty in [
            EventType::WorkingLocation,
            EventType::OutOfOffice,
            EventType::FocusTime,
        ] {
            let non_default = base_event(
                Some(Person {
                    email: "boss@example.com".into(),
                    display_name: None,
                    is_self: false,
                }),
                vec![mk_att("me@example.com", false, true)],
                ty,
            );
            assert!(!non_default.can_rsvp());
        }
    }
}
