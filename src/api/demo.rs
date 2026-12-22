use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use chrono::{DateTime, Duration, Local, NaiveDate, NaiveTime, TimeZone, Utc};
use uuid::Uuid;

use super::{CalendarBackend, CalendarEventsPage};
use crate::model::{
    Attendee, CalendarEvent, CalendarInfo, ConferenceInfo, ContactCandidate, ContactSource,
    EventDraft, EventTime, EventType, GeminiNotesState, Person, PhoneEntry, Reminder,
    ResponseStatus, RoomAvailability, WorkingLocationKind,
};

struct DemoStore {
    calendars: Vec<CalendarInfo>,
    events: Vec<CalendarEvent>,
    meet_notes: HashMap<String, bool>,
}

#[derive(Clone)]
pub struct DemoBackend {
    store: Arc<Mutex<DemoStore>>,
}

impl Default for DemoBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl DemoBackend {
    pub fn new() -> Self {
        Self::for_date(Local::now().date_naive())
    }

    pub fn for_date(today: NaiveDate) -> Self {
        let calendars = vec![
            CalendarInfo {
                id: "primary".into(),
                summary: "山田太郎 (My Calendar)".into(),
                primary: true,
                access_role: "owner".into(),
                background_color: Some("#4f9de6".into()),
                visible: true,
                is_extra_user: false,
                default_reminders: vec![Reminder {
                    method: "popup".into(),
                    minutes: 10,
                }],
                color_index: 0,
            },
            CalendarInfo {
                id: "ito@example.com".into(),
                summary: "伊藤誠".into(),
                primary: false,
                access_role: "reader".into(),
                background_color: Some("#33b679".into()),
                visible: true,
                is_extra_user: true,
                default_reminders: vec![Reminder {
                    method: "popup".into(),
                    minutes: 10,
                }],
                color_index: 1,
            },
            CalendarInfo {
                id: "watanabe@example.com".into(),
                summary: "渡辺大輔".into(),
                primary: false,
                access_role: "reader".into(),
                background_color: Some("#8e24aa".into()),
                visible: true,
                is_extra_user: true,
                default_reminders: vec![Reminder {
                    method: "popup".into(),
                    minutes: 10,
                }],
                color_index: 2,
            },
        ];

        let mut events = Vec::new();
        let mut meet_notes = HashMap::new();

        let make_dt = |date: NaiveDate, h: u32, m: u32| -> EventTime {
            let t = NaiveTime::from_hms_opt(h, m, 0).unwrap();
            let naive = date.and_time(t);
            let local = Local
                .from_local_datetime(&naive)
                .single()
                .or_else(|| Local.from_local_datetime(&naive).earliest())
                .unwrap();
            EventTime::DateTime(local)
        };

        // Flagship event matching the reference screenshot, placed on today so it is immediately
        // accessible in --demo regardless of current date.
        let meeting_code = "xyz-demo-abc";
        meet_notes.insert(meeting_code.to_string(), false);
        events.push(CalendarEvent {
            id: "demo-team-weekly".into(),
            calendar_id: "primary".into(),
            calendar_name: "伊藤誠".into(),
            calendar_color_index: 0,
            summary: "FY26 DEV 伊藤チーム週次会".into(),
            description: Some(
                "<p>今週の進捗確認とリスク共有を行います。</p><p>資料: https://docs.google.com/document/d/demo-weekly</p>"
                    .into(),
            ),
            location: Some("会議室A-Huddle (12人)".into()),
            start: make_dt(today, 12, 0),
            end: make_dt(today, 13, 0),
            html_link: Some("https://calendar.google.com/calendar/event?eid=demo-team-weekly".into()),
            color_id: Some("7".into()),
            creator: Some(Person {
                email: "ito@example.com".into(),
                display_name: Some("伊藤誠".into()),
                is_self: false,
            }),
            organizer: Some(Person {
                email: "ito@example.com".into(),
                display_name: Some("伊藤誠".into()),
                is_self: false,
            }),
            updated: Some(Local::now() - Duration::hours(3)),
            attendees: vec![
                Attendee {
                    email: "ito@example.com".into(),
                    display_name: Some("伊藤誠".into()),
                    organizer: true,
                    is_self: false,
                    resource: false,
                    optional: false,
                    response_status: ResponseStatus::Accepted,
                    comment: None,
                },
                Attendee {
                    email: "yamada@example.com".into(),
                    display_name: Some("山田太郎".into()),
                    organizer: false,
                    is_self: true,
                    resource: false,
                    optional: false,
                    response_status: ResponseStatus::Accepted,
                    comment: Some("Office".into()),
                },
                Attendee {
                    email: "watanabe@example.com".into(),
                    display_name: Some("渡辺大輔".into()),
                    organizer: false,
                    is_self: false,
                    resource: false,
                    optional: false,
                    response_status: ResponseStatus::Accepted,
                    comment: None,
                },
                Attendee {
                    email: "kobayashi@example.com".into(),
                    display_name: Some("小林蓮".into()),
                    organizer: false,
                    is_self: false,
                    resource: false,
                    optional: false,
                    response_status: ResponseStatus::Declined,
                    comment: None,
                },
                Attendee {
                    email: "nakamura@example.com".into(),
                    display_name: Some("中村葵".into()),
                    organizer: false,
                    is_self: false,
                    resource: false,
                    optional: false,
                    response_status: ResponseStatus::NeedsAction,
                    comment: None,
                },
                Attendee {
                    email: "room-huddle@resource.calendar.google.com".into(),
                    display_name: Some("会議室A-Huddle (12人)".into()),
                    organizer: false,
                    is_self: false,
                    resource: true,
                    optional: false,
                    response_status: ResponseStatus::Accepted,
                    comment: None,
                },
            ],
            conference: Some(ConferenceInfo {
                solution_name: "Google Meet".into(),
                conference_id: Some(meeting_code.into()),
                video_uri: Some("https://meet.google.com/xyz-demo-abc".into()),
                video_label: Some("meet.google.com/xyz-demo-abc".into()),
                phone_entries: vec![PhoneEntry {
                    label: "(JP) +81 3-5555-0100".into(),
                    uri: "tel:+81-3-5555-0100".into(),
                    pin: Some("123 456 789 0123#".into()),
                    region_code: Some("JP".into()),
                }],
                more_phones_uri: Some("https://tel.meet/xyz-demo-abc?pin=1234567890123".into()),
            }),
            reminders_use_default: false,
            reminders_overrides: vec![Reminder {
                method: "popup".into(),
                minutes: 10,
            }],
            resolved_reminders: vec![Reminder {
                method: "popup".into(),
                minutes: 10,
            }],
            recurrence: vec!["RRULE:FREQ=WEEKLY;BYDAY=WE;UNTIL=20270331T145959Z".into()],
            recurring_event_id: Some("demo-team-weekly-master".into()),
            event_type: EventType::Default,
            working_location: None,
        });

        // Morning standup
        events.push(CalendarEvent {
            id: "demo-standup".into(),
            calendar_id: "primary".into(),
            calendar_name: "山田太郎 (My Calendar)".into(),
            calendar_color_index: 0,
            summary: "Daily Engineering Standup".into(),
            description: Some("Quick sync on PR reviews and blockers.".into()),
            location: Some("Online".into()),
            start: make_dt(today, 9, 30),
            end: make_dt(today, 10, 0),
            html_link: Some("https://calendar.google.com/calendar/event?eid=demo-standup".into()),
            color_id: None,
            creator: Some(Person {
                email: "yamada@example.com".into(),
                display_name: Some("山田太郎".into()),
                is_self: true,
            }),
            organizer: Some(Person {
                email: "yamada@example.com".into(),
                display_name: Some("山田太郎".into()),
                is_self: true,
            }),
            updated: Some(Local::now() - Duration::days(1)),
            attendees: vec![
                Attendee {
                    email: "yamada@example.com".into(),
                    display_name: Some("山田太郎".into()),
                    organizer: true,
                    is_self: true,
                    resource: false,
                    optional: false,
                    response_status: ResponseStatus::Accepted,
                    comment: None,
                },
                Attendee {
                    email: "watanabe@example.com".into(),
                    display_name: Some("渡辺大輔".into()),
                    organizer: false,
                    is_self: false,
                    resource: false,
                    optional: false,
                    response_status: ResponseStatus::Accepted,
                    comment: None,
                },
            ],
            conference: Some(ConferenceInfo {
                solution_name: "Google Meet".into(),
                conference_id: Some("abc-defg-hij".into()),
                video_uri: Some("https://meet.google.com/abc-defg-hij".into()),
                video_label: Some("meet.google.com/abc-defg-hij".into()),
                phone_entries: vec![],
                more_phones_uri: None,
            }),
            reminders_use_default: true,
            reminders_overrides: vec![],
            resolved_reminders: vec![Reminder {
                method: "popup".into(),
                minutes: 10,
            }],
            recurrence: vec!["RRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR".into()],
            recurring_event_id: None,
            event_type: EventType::Default,
            working_location: None,
        });
        meet_notes.insert("abc-defg-hij".to_string(), true);

        // Overlapping event on today (demonstrates column packing)
        events.push(CalendarEvent {
            id: "demo-design-review".into(),
            calendar_id: "primary".into(),
            calendar_name: "山田太郎 (My Calendar)".into(),
            calendar_color_index: 0,
            summary: "TUI Design Review".into(),
            description: Some("Review grid layouts and theme.yaml defaults.".into()),
            location: Some("Focus Room".into()),
            start: make_dt(today, 15, 0),
            end: make_dt(today, 16, 30),
            html_link: None,
            color_id: Some("3".into()),
            creator: Some(Person {
                email: "yamada@example.com".into(),
                display_name: Some("山田太郎".into()),
                is_self: true,
            }),
            organizer: Some(Person {
                email: "yamada@example.com".into(),
                display_name: Some("山田太郎".into()),
                is_self: true,
            }),
            updated: Some(Local::now() - Duration::hours(5)),
            attendees: vec![],
            conference: None,
            reminders_use_default: true,
            reminders_overrides: vec![],
            resolved_reminders: vec![Reminder {
                method: "popup".into(),
                minutes: 10,
            }],
            recurrence: vec![],
            recurring_event_id: None,
            event_type: EventType::Default,
            working_location: None,
        });

        // All-day event today
        events.push(CalendarEvent {
            id: "demo-allday-release".into(),
            calendar_id: "primary".into(),
            calendar_name: "山田太郎 (My Calendar)".into(),
            calendar_color_index: 0,
            summary: "v0.1 Feature Freeze".into(),
            description: Some("All-day milestone event.".into()),
            location: None,
            start: EventTime::AllDay(today),
            end: EventTime::AllDay(today + Duration::days(1)),
            html_link: None,
            color_id: Some("5".into()),
            creator: Some(Person {
                email: "yamada@example.com".into(),
                display_name: Some("山田太郎".into()),
                is_self: true,
            }),
            organizer: Some(Person {
                email: "yamada@example.com".into(),
                display_name: Some("山田太郎".into()),
                is_self: true,
            }),
            updated: None,
            attendees: vec![],
            conference: None,
            reminders_use_default: false,
            reminders_overrides: vec![],
            resolved_reminders: vec![],
            recurrence: vec![],
            recurring_event_id: None,
            event_type: EventType::Default,
            working_location: None,
        });

        // Tomorrow & nearby days
        let tomorrow = today + Duration::days(1);
        events.push(CalendarEvent {
            id: "demo-1on1".into(),
            calendar_id: "primary".into(),
            calendar_name: "山田太郎 (My Calendar)".into(),
            calendar_color_index: 0,
            summary: "1:1 with 伊藤".into(),
            description: Some("Career & quarterly OKR check-in.".into()),
            location: Some("会議室B-Small".into()),
            start: make_dt(tomorrow, 14, 0),
            end: make_dt(tomorrow, 15, 0),
            html_link: None,
            color_id: Some("2".into()),
            creator: Some(Person {
                email: "ito@example.com".into(),
                display_name: Some("伊藤誠".into()),
                is_self: false,
            }),
            organizer: Some(Person {
                email: "ito@example.com".into(),
                display_name: Some("伊藤誠".into()),
                is_self: false,
            }),
            updated: None,
            attendees: vec![
                Attendee {
                    email: "yamada@example.com".into(),
                    display_name: Some("山田太郎".into()),
                    organizer: false,
                    is_self: true,
                    resource: false,
                    optional: false,
                    response_status: ResponseStatus::Tentative,
                    comment: None,
                },
                Attendee {
                    email: "room-small@resource.calendar.google.com".into(),
                    display_name: Some("会議室B-Small (4人)".into()),
                    organizer: false,
                    is_self: false,
                    resource: true,
                    optional: false,
                    response_status: ResponseStatus::Accepted,
                    comment: None,
                },
            ],
            conference: None,
            reminders_use_default: true,
            reminders_overrides: vec![],
            resolved_reminders: vec![Reminder {
                method: "popup".into(),
                minutes: 10,
            }],
            recurrence: vec![],
            recurring_event_id: None,
            event_type: EventType::Default,
            working_location: None,
        });

        let yesterday = today - Duration::days(1);
        events.push(CalendarEvent {
            id: "demo-retro".into(),
            calendar_id: "primary".into(),
            calendar_name: "山田太郎 (My Calendar)".into(),
            calendar_color_index: 0,
            summary: "Sprint Retrospective".into(),
            description: Some("KPT board review.".into()),
            location: Some("Online".into()),
            start: make_dt(yesterday, 16, 0),
            end: make_dt(yesterday, 17, 0),
            html_link: None,
            color_id: Some("4".into()),
            creator: None,
            organizer: None,
            updated: None,
            attendees: vec![],
            conference: None,
            reminders_use_default: true,
            reminders_overrides: vec![],
            resolved_reminders: vec![Reminder {
                method: "popup".into(),
                minutes: 10,
            }],
            recurrence: vec![],
            recurring_event_id: None,
            event_type: EventType::Default,
            working_location: None,
        });

        // Colleague 1 (Ito) events — overlaps today 15:00-16:00 and 12:00-13:00
        events.push(CalendarEvent {
            id: "demo-ito-exec".into(),
            calendar_id: "ito@example.com".into(),
            calendar_name: "伊藤誠".into(),
            calendar_color_index: 1,
            summary: "役員定例ミーティング".into(),
            description: Some("Q4 roadmap alignment.".into()),
            location: Some("Boardroom A".into()),
            start: make_dt(today, 15, 0),
            end: make_dt(today, 16, 0),
            html_link: None,
            color_id: None,
            creator: Some(Person {
                email: "ito@example.com".into(),
                display_name: Some("伊藤誠".into()),
                is_self: false,
            }),
            organizer: Some(Person {
                email: "ito@example.com".into(),
                display_name: Some("伊藤誠".into()),
                is_self: false,
            }),
            updated: None,
            attendees: vec![],
            conference: None,
            reminders_use_default: true,
            reminders_overrides: vec![],
            resolved_reminders: vec![Reminder {
                method: "popup".into(),
                minutes: 10,
            }],
            recurrence: vec![],
            recurring_event_id: None,
            event_type: EventType::Default,
            working_location: None,
        });
        events.push(CalendarEvent {
            id: "demo-ito-hiring".into(),
            calendar_id: "ito@example.com".into(),
            calendar_name: "伊藤誠".into(),
            calendar_color_index: 1,
            summary: "採用面談 (Rust Engineer)".into(),
            description: None,
            location: Some("会議室C".into()),
            start: make_dt(today + Duration::days(2), 11, 0),
            end: make_dt(today + Duration::days(2), 12, 0),
            html_link: None,
            color_id: None,
            creator: None,
            organizer: None,
            updated: None,
            attendees: vec![Attendee {
                email: "room-focus@resource.calendar.google.com".into(),
                display_name: Some("Focus Room (6人)".into()),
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
            resolved_reminders: vec![Reminder {
                method: "popup".into(),
                minutes: 10,
            }],
            recurrence: vec![],
            recurring_event_id: None,
            event_type: EventType::Default,
            working_location: None,
        });

        // Colleague 2 (Watanabe) events
        events.push(CalendarEvent {
            id: "demo-watanabe-arch".into(),
            calendar_id: "watanabe@example.com".into(),
            calendar_name: "渡辺大輔".into(),
            calendar_color_index: 2,
            summary: "API Architecture Deep Dive".into(),
            description: Some("Discuss OAuth2 refresh flow and caching.".into()),
            location: Some("Online".into()),
            start: make_dt(today, 15, 30),
            end: make_dt(today, 17, 0),
            html_link: None,
            color_id: None,
            creator: Some(Person {
                email: "watanabe@example.com".into(),
                display_name: Some("渡辺大輔".into()),
                is_self: false,
            }),
            organizer: Some(Person {
                email: "watanabe@example.com".into(),
                display_name: Some("渡辺大輔".into()),
                is_self: false,
            }),
            updated: None,
            attendees: vec![],
            conference: None,
            reminders_use_default: true,
            reminders_overrides: vec![],
            resolved_reminders: vec![Reminder {
                method: "popup".into(),
                minutes: 10,
            }],
            recurrence: vec![],
            recurring_event_id: None,
            event_type: EventType::Default,
            working_location: None,
        });
        events.push(CalendarEvent {
            id: "demo-watanabe-ooo".into(),
            calendar_id: "watanabe@example.com".into(),
            calendar_name: "渡辺大輔".into(),
            calendar_color_index: 2,
            summary: "OOO (午前休)".into(),
            description: None,
            location: None,
            start: make_dt(today + Duration::days(3), 9, 0),
            end: make_dt(today + Duration::days(3), 12, 30),
            html_link: None,
            color_id: None,
            creator: None,
            organizer: None,
            updated: None,
            attendees: vec![],
            conference: None,
            reminders_use_default: false,
            reminders_overrides: vec![],
            resolved_reminders: vec![],
            recurrence: vec![],
            recurring_event_id: None,
            event_type: EventType::Default,
            working_location: None,
        });

        // Working locations as adjacent 1-day events (matching Google Calendar API rules)
        events.push(CalendarEvent {
            id: "demo-wl-home-prev".into(),
            calendar_id: "primary".into(),
            calendar_name: "山田太郎 (My Calendar)".into(),
            calendar_color_index: 0,
            summary: "Home".into(),
            description: None,
            location: None,
            start: EventTime::AllDay(today - Duration::days(1)),
            end: EventTime::AllDay(today),
            html_link: None,
            color_id: None,
            creator: None,
            organizer: None,
            updated: None,
            attendees: vec![],
            conference: None,
            reminders_use_default: false,
            reminders_overrides: vec![],
            resolved_reminders: vec![],
            recurrence: vec![],
            recurring_event_id: None,
            event_type: EventType::WorkingLocation,
            working_location: Some(WorkingLocationKind::HomeOffice),
        });
        events.push(CalendarEvent {
            id: "demo-wl-home-today".into(),
            calendar_id: "primary".into(),
            calendar_name: "山田太郎 (My Calendar)".into(),
            calendar_color_index: 0,
            summary: "Home".into(),
            description: None,
            location: None,
            start: EventTime::AllDay(today),
            end: EventTime::AllDay(today + Duration::days(1)),
            html_link: None,
            color_id: None,
            creator: None,
            organizer: None,
            updated: None,
            attendees: vec![],
            conference: None,
            reminders_use_default: false,
            reminders_overrides: vec![],
            resolved_reminders: vec![],
            recurrence: vec![],
            recurring_event_id: None,
            event_type: EventType::WorkingLocation,
            working_location: Some(WorkingLocationKind::HomeOffice),
        });
        events.push(CalendarEvent {
            id: "demo-wl-office".into(),
            calendar_id: "primary".into(),
            calendar_name: "山田太郎 (My Calendar)".into(),
            calendar_color_index: 0,
            summary: "Office".into(),
            description: None,
            location: None,
            start: EventTime::AllDay(today + Duration::days(1)),
            end: EventTime::AllDay(today + Duration::days(2)),
            html_link: None,
            color_id: None,
            creator: None,
            organizer: None,
            updated: None,
            attendees: vec![],
            conference: None,
            reminders_use_default: false,
            reminders_overrides: vec![],
            resolved_reminders: vec![],
            recurrence: vec![],
            recurring_event_id: None,
            event_type: EventType::WorkingLocation,
            working_location: Some(WorkingLocationKind::OfficeLocation { label: None }),
        });

        Self {
            store: Arc::new(Mutex::new(DemoStore {
                calendars,
                events,
                meet_notes,
            })),
        }
    }
}

#[async_trait]
impl CalendarBackend for DemoBackend {
    async fn list_calendars(&self) -> Result<Vec<CalendarInfo>> {
        let store = self.store.lock().unwrap();
        Ok(store.calendars.clone())
    }

    async fn fetch_events(
        &self,
        calendar_id: &str,
        _calendar_name: &str,
        color_index: usize,
        time_min: DateTime<Utc>,
        time_max: DateTime<Utc>,
    ) -> Result<CalendarEventsPage> {
        let store = self.store.lock().unwrap();
        let min_date = time_min.with_timezone(&Local).date_naive();
        let max_date = time_max.with_timezone(&Local).date_naive();

        let matched: Vec<CalendarEvent> = store
            .events
            .iter()
            .filter(|e| e.calendar_id == calendar_id)
            .filter(|e| e.end.date() >= min_date && e.start.date() <= max_date)
            .cloned()
            .map(|mut e| {
                e.calendar_color_index = color_index;
                e
            })
            .collect();

        Ok(CalendarEventsPage {
            events: matched,
            default_reminders: vec![Reminder {
                method: "popup".into(),
                minutes: 10,
            }],
        })
    }

    async fn get_event(
        &self,
        calendar_id: &str,
        _calendar_name: &str,
        _color_index: usize,
        event_id: &str,
    ) -> Result<CalendarEvent> {
        let store = self.store.lock().unwrap();
        store
            .events
            .iter()
            .find(|e| e.calendar_id == calendar_id && e.id == event_id)
            .cloned()
            .ok_or_else(|| anyhow!("Demo event not found: {event_id}"))
    }

    async fn create_event(
        &self,
        calendar_id: &str,
        calendar_name: &str,
        color_index: usize,
        draft: &EventDraft,
    ) -> Result<CalendarEvent> {
        let mut store = self.store.lock().unwrap();
        let id = format!("demo-{}", Uuid::new_v4().simple());
        let conference = if draft.add_google_meet {
            let short = Uuid::new_v4().simple().to_string();
            let code = format!("{}-{}-{}", &short[0..3], &short[3..7], &short[7..10]);
            store.meet_notes.insert(code.clone(), false);
            Some(ConferenceInfo {
                solution_name: "Google Meet".into(),
                conference_id: Some(code.clone()),
                video_uri: Some(format!("https://meet.google.com/{code}")),
                video_label: Some(format!("meet.google.com/{code}")),
                phone_entries: vec![],
                more_phones_uri: None,
            })
        } else {
            None
        };

        let reminders_overrides = if !draft.use_default_reminder {
            draft
                .reminder_minutes
                .map(|m| {
                    vec![Reminder {
                        method: "popup".into(),
                        minutes: m,
                    }]
                })
                .unwrap_or_default()
        } else {
            vec![]
        };
        let resolved_reminders = if draft.use_default_reminder {
            vec![Reminder {
                method: "popup".into(),
                minutes: 10,
            }]
        } else {
            reminders_overrides.clone()
        };

        let (new_start, new_end) = event_time_range_utc(&draft.start, &draft.end);
        let mut attendees: Vec<Attendee> = draft
            .attendees
            .iter()
            .filter(|s| !s.trim().is_empty())
            .map(|email| Attendee {
                email: email.trim().to_string(),
                display_name: None,
                organizer: false,
                is_self: false,
                resource: false,
                optional: false,
                response_status: ResponseStatus::NeedsAction,
                comment: None,
            })
            .collect();
        for room_email in &draft.rooms {
            let trimmed = room_email.trim();
            if trimmed.is_empty()
                || attendees.iter().any(|a| a.email.eq_ignore_ascii_case(trimmed))
            {
                continue;
            }
            let display_name = find_known_room_name(&store.events, trimmed);
            let conflict =
                room_has_conflict(&store.events, None, trimmed, new_start, new_end);
            attendees.push(Attendee {
                email: trimmed.to_string(),
                display_name,
                organizer: false,
                is_self: false,
                resource: true,
                optional: false,
                response_status: if conflict {
                    ResponseStatus::Declined
                } else {
                    ResponseStatus::Accepted
                },
                comment: None,
            });
        }

        let event = CalendarEvent {
            id,
            calendar_id: calendar_id.to_string(),
            calendar_name: calendar_name.to_string(),
            calendar_color_index: color_index,
            summary: draft.summary.clone(),
            description: draft.description.clone(),
            location: draft.location.clone(),
            start: draft.start.clone(),
            end: draft.end.clone(),
            html_link: None,
            color_id: None,
            creator: Some(Person {
                email: "yamada@example.com".into(),
                display_name: Some("山田太郎".into()),
                is_self: true,
            }),
            organizer: Some(Person {
                email: "yamada@example.com".into(),
                display_name: Some("山田太郎".into()),
                is_self: true,
            }),
            updated: Some(Local::now()),
            attendees,
            conference,
            reminders_use_default: draft.use_default_reminder,
            reminders_overrides,
            resolved_reminders,
            recurrence: vec![],
            recurring_event_id: None,
            event_type: EventType::Default,
            working_location: None,
        };
        store.events.push(event.clone());
        Ok(event)
    }

    async fn update_event(
        &self,
        calendar_id: &str,
        calendar_name: &str,
        color_index: usize,
        event_id: &str,
        draft: &EventDraft,
        _existing: &CalendarEvent,
    ) -> Result<CalendarEvent> {
        let mut store = self.store.lock().unwrap();
        let pos = store
            .events
            .iter()
            .position(|e| e.calendar_id == calendar_id && e.id == event_id)
            .ok_or_else(|| anyhow!("Demo event not found: {event_id}"))?;

        let mut updated = store.events[pos].clone();
        updated.calendar_name = calendar_name.to_string();
        updated.calendar_color_index = color_index;
        updated.summary = draft.summary.clone();
        updated.start = draft.start.clone();
        updated.end = draft.end.clone();
        updated.location = draft.location.clone();
        updated.description = draft.description.clone();
        updated.updated = Some(Local::now());
        updated.reminders_use_default = draft.use_default_reminder;
        updated.reminders_overrides = if !draft.use_default_reminder {
            draft
                .reminder_minutes
                .map(|m| {
                    vec![Reminder {
                        method: "popup".into(),
                        minutes: m,
                    }]
                })
                .unwrap_or_default()
        } else {
            vec![]
        };
        updated.resolved_reminders = if draft.use_default_reminder {
            vec![Reminder {
                method: "popup".into(),
                minutes: 10,
            }]
        } else {
            updated.reminders_overrides.clone()
        };

        if draft.add_google_meet && !updated.has_meet() {
            let short = Uuid::new_v4().simple().to_string();
            let code = format!("{}-{}-{}", &short[0..3], &short[3..7], &short[7..10]);
            store.meet_notes.insert(code.clone(), false);
            updated.conference = Some(ConferenceInfo {
                solution_name: "Google Meet".into(),
                conference_id: Some(code.clone()),
                video_uri: Some(format!("https://meet.google.com/{code}")),
                video_label: Some(format!("meet.google.com/{code}")),
                phone_entries: vec![],
                more_phones_uri: None,
            });
        }

        // Preserve kept guests/rooms and existing metadata; drop removed entries.
        let mut new_attendees: Vec<Attendee> = updated
            .attendees
            .iter()
            .filter(|a| {
                if a.resource {
                    draft
                        .rooms
                        .iter()
                        .any(|r| r.trim().eq_ignore_ascii_case(&a.email))
                } else {
                    draft
                        .attendees
                        .iter()
                        .any(|email| email.trim().eq_ignore_ascii_case(&a.email))
                }
            })
            .cloned()
            .collect();
        for email in &draft.attendees {
            let trimmed = email.trim();
            if trimmed.is_empty() {
                continue;
            }
            if !new_attendees
                .iter()
                .any(|a| a.email.eq_ignore_ascii_case(trimmed))
            {
                new_attendees.push(Attendee {
                    email: trimmed.to_string(),
                    display_name: None,
                    organizer: false,
                    is_self: false,
                    resource: false,
                    optional: false,
                    response_status: ResponseStatus::NeedsAction,
                    comment: None,
                });
            }
        }
        let (upd_start, upd_end) = event_time_range_utc(&draft.start, &draft.end);
        for room_email in &draft.rooms {
            let trimmed = room_email.trim();
            if trimmed.is_empty() {
                continue;
            }
            if !new_attendees
                .iter()
                .any(|a| a.email.eq_ignore_ascii_case(trimmed))
            {
                let display_name = find_known_room_name(&store.events, trimmed);
                let conflict = room_has_conflict(
                    &store.events,
                    Some((calendar_id, event_id)),
                    trimmed,
                    upd_start,
                    upd_end,
                );
                new_attendees.push(Attendee {
                    email: trimmed.to_string(),
                    display_name,
                    organizer: false,
                    is_self: false,
                    resource: true,
                    optional: false,
                    response_status: if conflict {
                        ResponseStatus::Declined
                    } else {
                        ResponseStatus::Accepted
                    },
                    comment: None,
                });
            }
        }
        updated.attendees = new_attendees;

        store.events[pos] = updated.clone();
        Ok(updated)
    }

    async fn delete_event(&self, calendar_id: &str, event_id: &str) -> Result<()> {
        let mut store = self.store.lock().unwrap();
        let before = store.events.len();
        store
            .events
            .retain(|e| !(e.calendar_id == calendar_id && e.id == event_id));
        if store.events.len() == before {
            return Err(anyhow!("Demo event not found: {event_id}"));
        }
        Ok(())
    }

    async fn rsvp_event(
        &self,
        calendar_id: &str,
        _calendar_name: &str,
        _color_index: usize,
        event_id: &str,
        _existing: &CalendarEvent,
        status: ResponseStatus,
    ) -> Result<CalendarEvent> {
        let mut store = self.store.lock().unwrap();
        let ev = store
            .events
            .iter_mut()
            .find(|e| e.calendar_id == calendar_id && e.id == event_id)
            .ok_or_else(|| anyhow!("Demo event not found: {event_id}"))?;
        if !ev.can_rsvp() {
            let msg = if ev.is_self_organizer() {
                "RSVP is not available for events you organize."
            } else {
                "You are not listed as an attendee on this event."
            };
            return Err(anyhow!(msg));
        }
        let mut updated_self = false;
        for a in &mut ev.attendees {
            if a.is_self {
                a.response_status = status;
                updated_self = true;
            }
        }
        if !updated_self {
            return Err(anyhow!("You are not listed as an attendee on this event."));
        }
        Ok(ev.clone())
    }

    async fn get_meet_smart_notes(&self, meeting_code: &str) -> Result<GeminiNotesState> {
        let store = self.store.lock().unwrap();
        match store.meet_notes.get(meeting_code) {
            Some(true) => Ok(GeminiNotesState::On),
            Some(false) => Ok(GeminiNotesState::Off),
            None => Ok(GeminiNotesState::Off),
        }
    }

    async fn set_meet_smart_notes(
        &self,
        meeting_code: &str,
        enabled: bool,
    ) -> Result<GeminiNotesState> {
        let mut store = self.store.lock().unwrap();
        store.meet_notes.insert(meeting_code.to_string(), enabled);
        Ok(if enabled {
            GeminiNotesState::On
        } else {
            GeminiNotesState::Off
        })
    }

    async fn set_working_location(
        &self,
        calendar_id: &str,
        calendar_name: &str,
        color_index: usize,
        date: NaiveDate,
        existing_event_id: Option<&str>,
        kind: WorkingLocationKind,
    ) -> Result<CalendarEvent> {
        let mut store = self.store.lock().unwrap();
        let end_date = date.succ_opt().unwrap_or(date);
        let summary = kind.display_label("Working location");

        if let Some(eid) = existing_event_id
            && let Some(ev) = store
                .events
                .iter_mut()
                .find(|e| e.calendar_id == calendar_id && e.id == eid)
        {
            ev.summary = summary;
            ev.start = EventTime::AllDay(date);
            ev.end = EventTime::AllDay(end_date);
            ev.updated = Some(Local::now());
            ev.event_type = EventType::WorkingLocation;
            ev.working_location = Some(kind);
            return Ok(ev.clone());
        }

        let ev = CalendarEvent {
            id: format!("demo-wl-{}", Uuid::new_v4().simple()),
            calendar_id: calendar_id.to_string(),
            calendar_name: calendar_name.to_string(),
            calendar_color_index: color_index,
            summary,
            description: None,
            location: None,
            start: EventTime::AllDay(date),
            end: EventTime::AllDay(end_date),
            html_link: None,
            color_id: None,
            creator: None,
            organizer: None,
            updated: Some(Local::now()),
            attendees: vec![],
            conference: None,
            reminders_use_default: false,
            reminders_overrides: vec![],
            resolved_reminders: vec![],
            recurrence: vec![],
            recurring_event_id: None,
            event_type: EventType::WorkingLocation,
            working_location: Some(kind),
        };
        store.events.push(ev.clone());
        Ok(ev)
    }

    async fn search_people(&self, query: &str) -> Result<Vec<ContactCandidate>> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let directory = [
            ("sato@example.com", "佐藤健太", ContactSource::Directory),
            ("takahashi@example.com", "高橋美咲", ContactSource::Directory),
            ("tanaka@example.com", "田中一郎", ContactSource::Contacts),
            ("ito@example.com", "伊藤誠", ContactSource::Directory),
            ("watanabe@example.com", "渡辺大輔", ContactSource::Directory),
            ("kobayashi@example.com", "小林蓮", ContactSource::Directory),
            ("nakamura@example.com", "中村葵", ContactSource::Contacts),
        ];
        Ok(directory
            .into_iter()
            .filter(|(email, name, _)| {
                email.to_lowercase().contains(&q) || name.to_lowercase().contains(&q)
            })
            .map(|(email, name, source)| ContactCandidate {
                email: email.to_string(),
                display_name: Some(name.to_string()),
                source,
                frequency: 0,
            })
            .collect())
    }

    fn is_demo(&self) -> bool {
        true
    }

    async fn query_free_busy(
        &self,
        time_min: DateTime<Utc>,
        time_max: DateTime<Utc>,
        calendar_ids: &[String],
    ) -> Result<HashMap<String, RoomAvailability>> {
        let store = self.store.lock().unwrap();
        let mut out = HashMap::new();
        if time_max <= time_min {
            return Ok(out);
        }
        for id in calendar_ids {
            let trimmed = id.trim();
            if trimmed.is_empty() {
                continue;
            }
            let busy = room_has_conflict(&store.events, None, trimmed, time_min, time_max);
            out.insert(
                trimmed.to_lowercase(),
                if busy {
                    RoomAvailability::Busy
                } else {
                    RoomAvailability::Free
                },
            );
        }
        Ok(out)
    }
}

fn event_time_range_utc(start: &EventTime, end: &EventTime) -> (DateTime<Utc>, DateTime<Utc>) {
    let to_utc = |et: &EventTime| match et {
        EventTime::DateTime(dt) => dt.with_timezone(&Utc),
        EventTime::AllDay(d) => {
            let naive = d.and_hms_opt(0, 0, 0).unwrap();
            Local
                .from_local_datetime(&naive)
                .single()
                .or_else(|| Local.from_local_datetime(&naive).earliest())
                .unwrap()
                .with_timezone(&Utc)
        }
    };
    (to_utc(start), to_utc(end))
}

fn room_has_conflict(
    events: &[CalendarEvent],
    exclude: Option<(&str, &str)>,
    room_email: &str,
    time_min: DateTime<Utc>,
    time_max: DateTime<Utc>,
) -> bool {
    events.iter().any(|ev| {
        if let Some((cid, eid)) = exclude
            && ev.calendar_id == cid
            && ev.id == eid
        {
            return false;
        }
        let (ev_start, ev_end) = event_time_range_utc(&ev.start, &ev.end);
        ev_start < time_max
            && ev_end > time_min
            && ev.attendees.iter().any(|a| {
                a.resource
                    && a.response_status != ResponseStatus::Declined
                    && a.email.eq_ignore_ascii_case(room_email)
            })
    })
}

fn find_known_room_name(events: &[CalendarEvent], room_email: &str) -> Option<String> {
    events.iter().find_map(|ev| {
        ev.attendees.iter().find_map(|a| {
            if a.resource && a.email.eq_ignore_ascii_case(room_email) {
                a.display_name.clone()
            } else {
                None
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SendUpdates;

    #[tokio::test]
    async fn demo_backend_supports_crud_rsvp_and_gemini_toggle() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
        let backend = DemoBackend::for_date(today);

        let cals = backend.list_calendars().await.unwrap();
        assert_eq!(cals.len(), 3);

        let min = Utc::now() - Duration::days(30);
        let max = Utc::now() + Duration::days(30);
        let page = backend
            .fetch_events("primary", "Primary", 0, min, max)
            .await
            .unwrap();
        let weekly = page
            .events
            .iter()
            .find(|e| e.summary.contains("伊藤チーム週次会"))
            .unwrap()
            .clone();

        // RSVP updates self while preserving other guests and room resource.
        let rsvped = backend
            .rsvp_event(
                "primary",
                "Primary",
                0,
                &weekly.id,
                &weekly,
                ResponseStatus::Tentative,
            )
            .await
            .unwrap();
        assert_eq!(rsvped.my_response_status(), Some(ResponseStatus::Tentative));
        assert_eq!(rsvped.attendees.len(), weekly.attendees.len());

        // Self-organized event with guests rejects RSVP.
        let standup = page
            .events
            .iter()
            .find(|e| e.id == "demo-standup")
            .unwrap()
            .clone();
        assert!(
            backend
                .rsvp_event(
                    "primary",
                    "Primary",
                    0,
                    &standup.id,
                    &standup,
                    ResponseStatus::Declined,
                )
                .await
                .is_err()
        );

        // Gemini notes toggle
        assert_eq!(
            backend.get_meet_smart_notes("xyz-demo-abc").await.unwrap(),
            GeminiNotesState::Off
        );
        assert_eq!(
            backend
                .set_meet_smart_notes("xyz-demo-abc", true)
                .await
                .unwrap(),
            GeminiNotesState::On
        );

        // Create -> Edit -> Delete
        let start = EventTime::DateTime(
            Local
                .from_local_datetime(&today.and_hms_opt(18, 0, 0).unwrap())
                .unwrap(),
        );
        let end = EventTime::DateTime(
            Local
                .from_local_datetime(&today.and_hms_opt(19, 0, 0).unwrap())
                .unwrap(),
        );
        let created = backend
            .create_event(
                "primary",
                "Primary",
                0,
                &EventDraft {
                    calendar_id: "primary".into(),
                    summary: "New Rust Meetup".into(),
                    start: start.clone(),
                    end: end.clone(),
                    location: Some("Tokyo".into()),
                    description: Some("Hello".into()),
                    attendees: vec!["friend@example.com".into()],
                    rooms: vec![],
                    add_google_meet: true,
                    use_default_reminder: false,
                    reminder_minutes: Some(15),
                    send_updates: SendUpdates::None,
                },
            )
            .await
            .unwrap();
        assert!(created.has_meet());

        let updated = backend
            .update_event(
                "primary",
                "Primary",
                0,
                &created.id,
                &EventDraft {
                    calendar_id: "primary".into(),
                    summary: "Updated Rust Meetup".into(),
                    start,
                    end,
                    location: Some("Shibuya".into()),
                    description: None,
                    attendees: vec!["friend@example.com".into()],
                    rooms: vec![],
                    add_google_meet: true,
                    use_default_reminder: true,
                    reminder_minutes: None,
                    send_updates: SendUpdates::None,
                },
                &created,
            )
            .await
            .unwrap();
        assert_eq!(updated.summary, "Updated Rust Meetup");
        assert_eq!(updated.location.as_deref(), Some("Shibuya"));

        backend.delete_event("primary", &created.id).await.unwrap();
        assert!(
            backend
                .get_event("primary", "Primary", 0, &created.id)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn demo_backend_supports_setting_switching_and_clearing_working_location() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
        let backend = DemoBackend::for_date(today);

        // Existing today working location is Home.
        let wl = backend
            .get_event("primary", "Primary", 0, "demo-wl-home-today")
            .await
            .unwrap();
        assert_eq!(wl.working_location_badge(), Some(("⌂", "Home".to_string())));

        // Switch Home -> Office.
        let office = backend
            .set_working_location(
                "primary",
                "Primary",
                0,
                today,
                Some(&wl.id),
                WorkingLocationKind::OfficeLocation { label: None },
            )
            .await
            .unwrap();
        assert_eq!(office.id, wl.id);
        assert_eq!(
            office.working_location_badge(),
            Some(("⌷", "Office".to_string()))
        );

        // Switch Office -> Custom.
        let custom = backend
            .set_working_location(
                "primary",
                "Primary",
                0,
                today,
                Some(&wl.id),
                WorkingLocationKind::CustomLocation {
                    label: Some("Shibuya".into()),
                },
            )
            .await
            .unwrap();
        assert_eq!(
            custom.working_location_badge(),
            Some(("⌖", "Shibuya".to_string()))
        );

        // Clear via delete_event.
        backend.delete_event("primary", &wl.id).await.unwrap();
        assert!(
            backend
                .get_event("primary", "Primary", 0, &wl.id)
                .await
                .is_err()
        );

        // Adjacent previous day remains intact.
        assert!(
            backend
                .get_event("primary", "Primary", 0, "demo-wl-home-prev")
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn demo_backend_search_people_matches_email_and_cjk_names() {
        let backend = DemoBackend::new();
        assert!(backend.search_people("   ").await.unwrap().is_empty());

        let sato = backend.search_people("sato").await.unwrap();
        assert_eq!(sato.len(), 1);
        assert_eq!(sato[0].email, "sato@example.com");
        assert_eq!(sato[0].display_name.as_deref(), Some("佐藤健太"));
        assert_eq!(sato[0].source, ContactSource::Directory);

        let cjk = backend.search_people("田中").await.unwrap();
        assert_eq!(cjk.len(), 1);
        assert_eq!(cjk[0].email, "tanaka@example.com");
        assert_eq!(cjk[0].source, ContactSource::Contacts);
    }

    #[tokio::test]
    async fn demo_backend_query_free_busy_and_room_booking() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
        let backend = DemoBackend::for_date(today);
        let to_utc = |h: u32, m: u32| {
            let naive = today.and_hms_opt(h, m, 0).unwrap();
            Local.from_local_datetime(&naive).unwrap().with_timezone(&Utc)
        };
        let ids = vec![
            "room-huddle@resource.calendar.google.com".to_string(),
            "room-small@resource.calendar.google.com".to_string(),
        ];
        let fb = backend
            .query_free_busy(to_utc(12, 0), to_utc(13, 0), &ids)
            .await
            .unwrap();
        assert_eq!(
            fb.get("room-huddle@resource.calendar.google.com"),
            Some(&RoomAvailability::Busy)
        );
        assert_eq!(
            fb.get("room-small@resource.calendar.google.com"),
            Some(&RoomAvailability::Free)
        );

        let created = backend
            .create_event(
                "primary",
                "Primary",
                0,
                &EventDraft {
                    calendar_id: "primary".into(),
                    summary: "Room Check".into(),
                    start: EventTime::DateTime(
                        Local.from_local_datetime(&today.and_hms_opt(12, 0, 0).unwrap()).unwrap(),
                    ),
                    end: EventTime::DateTime(
                        Local.from_local_datetime(&today.and_hms_opt(13, 0, 0).unwrap()).unwrap(),
                    ),
                    location: Some("HQ".into()),
                    description: None,
                    attendees: vec![],
                    rooms: vec!["room-small@resource.calendar.google.com".into()],
                    add_google_meet: false,
                    use_default_reminder: true,
                    reminder_minutes: None,
                    send_updates: SendUpdates::None,
                },
            )
            .await
            .unwrap();
        assert_eq!(created.room_resources().len(), 1);
        assert_eq!(
            created.room_resources()[0].display_name.as_deref(),
            Some("会議室B-Small (4人)")
        );
        assert_eq!(
            created.room_resources()[0].response_status,
            ResponseStatus::Accepted
        );
    }
}
