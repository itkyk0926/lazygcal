use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use anyhow::Result;
use chrono::{Duration, Utc};

use crate::api::CalendarBackend;
use crate::config::{AppConfig, RoomConfig};
use crate::model::{CalendarEvent, CalendarInfo, RoomAvailability, RoomCandidate, RoomSource};

const ROOM_RESOURCE_SUFFIX: &str = "@resource.calendar.google.com";
const HOLIDAY_CALENDAR_SUFFIX: &str = "#holiday@group.v.calendar.google.com";

pub fn is_room_resource_email(email: &str) -> bool {
    email
        .trim()
        .to_ascii_lowercase()
        .ends_with(ROOM_RESOURCE_SUFFIX)
}

fn clean_display_name(name: Option<&str>, email: &str) -> Option<String> {
    let trimmed = name?.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(email.trim()) {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Collects deduplicated rooms from `config.yaml`, loaded room calendars, and event attendees.
pub fn collect_known_rooms(
    config_rooms: &[RoomConfig],
    calendars: &[CalendarInfo],
    events: &[CalendarEvent],
) -> Vec<RoomCandidate> {
    let mut map: HashMap<String, RoomCandidate> = HashMap::new();

    for rc in config_rooms {
        let email = rc.email.trim();
        if email.is_empty() || !email.contains('@') {
            continue;
        }
        let key = email.to_lowercase();
        let name = clean_display_name(rc.name.as_deref(), email);
        match map.get_mut(&key) {
            Some(existing) => {
                existing.source = RoomSource::Config;
                if name.is_some() {
                    existing.display_name = name;
                }
            }
            None => {
                map.insert(
                    key,
                    RoomCandidate {
                        email: email.to_string(),
                        display_name: name,
                        source: RoomSource::Config,
                        frequency: 0,
                    },
                );
            }
        }
    }

    for cal in calendars {
        if !is_room_resource_email(&cal.id) {
            continue;
        }
        let email = cal.id.trim();
        let key = email.to_lowercase();
        let name = clean_display_name(Some(&cal.summary), email);
        match map.get_mut(&key) {
            Some(existing) => {
                if existing.display_name.is_none() && name.is_some() {
                    existing.display_name = name;
                }
            }
            None => {
                map.insert(
                    key,
                    RoomCandidate {
                        email: email.to_string(),
                        display_name: name,
                        source: RoomSource::Calendar,
                        frequency: 0,
                    },
                );
            }
        }
    }

    for ev in events {
        for att in &ev.attendees {
            if !att.resource && !is_room_resource_email(&att.email) {
                continue;
            }
            let email = att.email.trim();
            if email.is_empty() || !email.contains('@') {
                continue;
            }
            let key = email.to_lowercase();
            let name = clean_display_name(att.display_name.as_deref(), email);
            match map.get_mut(&key) {
                Some(existing) => {
                    existing.frequency += 1;
                    if existing.display_name.is_none() && name.is_some() {
                        existing.display_name = name;
                    }
                }
                None => {
                    map.insert(
                        key,
                        RoomCandidate {
                            email: email.to_string(),
                            display_name: name,
                            source: RoomSource::Calendar,
                            frequency: 1,
                        },
                    );
                }
            }
        }
    }

    map.into_values().collect()
}

fn availability_rank(avail: RoomAvailability) -> u8 {
    match avail {
        RoomAvailability::Free => 0,
        RoomAvailability::Busy => 1,
        RoomAvailability::Unknown => 2,
    }
}

/// Filters and ranks room candidates, prioritizing Free -> Busy -> Unknown when
/// availability data is provided.
pub fn filter_rooms(
    all: &[RoomCandidate],
    query: &str,
    exclude_emails: &[String],
    availability: Option<&HashMap<String, RoomAvailability>>,
    limit: usize,
) -> Vec<RoomCandidate> {
    if limit == 0 {
        return Vec::new();
    }

    struct RankedRoom {
        avail_rank: u8,
        not_prefix: bool,
        frequency: Reverse<usize>,
        source: RoomSource,
        label_lower: String,
        email_lower: String,
        candidate: RoomCandidate,
    }

    let q = query.trim().to_lowercase();
    let mut ranked: Vec<RankedRoom> = all
        .iter()
        .filter(|c| {
            !exclude_emails
                .iter()
                .any(|ex| ex.trim().eq_ignore_ascii_case(&c.email))
        })
        .filter_map(|c| {
            let email_lower = c.email.to_lowercase();
            let name_lower = c
                .display_name
                .as_deref()
                .map(str::to_lowercase)
                .unwrap_or_default();
            let avail_rank = availability_rank(
                availability
                    .and_then(|m| m.get(&email_lower))
                    .copied()
                    .unwrap_or(RoomAvailability::Unknown),
            );
            if q.is_empty() {
                return Some(RankedRoom {
                    avail_rank,
                    not_prefix: false,
                    frequency: Reverse(c.frequency),
                    source: c.source,
                    label_lower: c.display_label().to_lowercase(),
                    email_lower,
                    candidate: c.clone(),
                });
            }
            let name_match = !name_lower.is_empty() && name_lower.contains(&q);
            let email_match = email_lower.contains(&q);
            if !name_match && !email_match {
                return None;
            }
            let prefix_match = name_lower.starts_with(&q) || email_lower.starts_with(&q);
            Some(RankedRoom {
                avail_rank,
                not_prefix: !prefix_match,
                frequency: Reverse(c.frequency),
                source: c.source,
                label_lower: c.display_label().to_lowercase(),
                email_lower,
                candidate: c.clone(),
            })
        })
        .collect();

    if q.is_empty() {
        ranked.sort_by(|a, b| {
            (
                a.avail_rank,
                a.source,
                a.frequency,
                &a.label_lower,
                &a.email_lower,
            )
                .cmp(&(
                    b.avail_rank,
                    b.source,
                    b.frequency,
                    &b.label_lower,
                    &b.email_lower,
                ))
        });
    } else {
        ranked.sort_by(|a, b| {
            (
                a.avail_rank,
                a.not_prefix,
                a.frequency,
                a.source,
                &a.label_lower,
                &a.email_lower,
            )
                .cmp(&(
                    b.avail_rank,
                    b.not_prefix,
                    b.frequency,
                    b.source,
                    &b.label_lower,
                    &b.email_lower,
                ))
        });
    }

    ranked.into_iter().take(limit).map(|x| x.candidate).collect()
}

#[derive(Debug, Clone, Default)]
pub struct RoomSyncReport {
    pub merged: Vec<RoomConfig>,
    pub added: Vec<RoomConfig>,
    pub updated_names: Vec<RoomConfig>,
    pub total_discovered: usize,
}

#[derive(Debug, Clone)]
pub struct RoomSyncRun {
    pub calendars_scanned: usize,
    pub events_scanned: usize,
    pub warnings: Vec<String>,
    pub report: RoomSyncReport,
}

/// Merges rooms discovered from calendars and events into `existing` config entries,
/// preserving user order and any non-empty custom names.
pub fn merge_synced_rooms(
    existing: &[RoomConfig],
    calendars: &[CalendarInfo],
    events: &[CalendarEvent],
) -> RoomSyncReport {
    let mut merged: Vec<RoomConfig> = Vec::new();
    let mut index_by_email: HashMap<String, usize> = HashMap::new();

    for rc in existing {
        let email = rc.email.trim();
        if email.is_empty() || !email.contains('@') {
            continue;
        }
        let key = email.to_lowercase();
        if index_by_email.contains_key(&key) {
            continue;
        }
        let idx = merged.len();
        index_by_email.insert(key, idx);
        merged.push(RoomConfig {
            email: email.to_string(),
            name: rc.name.clone(),
        });
    }

    let mut discovered = collect_known_rooms(&[], calendars, events);
    discovered.sort_by(|a, b| {
        (a.display_label().to_lowercase(), a.email.to_lowercase())
            .cmp(&(b.display_label().to_lowercase(), b.email.to_lowercase()))
    });

    let total_discovered = discovered.len();
    let mut added = Vec::new();
    let mut updated_names = Vec::new();

    for cand in discovered {
        let key = cand.email.to_lowercase();
        if let Some(&idx) = index_by_email.get(&key) {
            let existing_name_empty = merged[idx]
                .name
                .as_deref()
                .is_none_or(|s| s.trim().is_empty());
            if existing_name_empty
                && let Some(name) = cand.display_name
            {
                merged[idx].name = Some(name);
                updated_names.push(merged[idx].clone());
            }
        } else {
            let entry = RoomConfig {
                email: cand.email,
                name: cand.display_name,
            };
            index_by_email.insert(key, merged.len());
            added.push(entry.clone());
            merged.push(entry);
        }
    }

    RoomSyncReport {
        merged,
        added,
        updated_names,
        total_discovered,
    }
}

/// Scans `calendarList`, configured `extra_calendars`, and event history for meeting rooms.
pub async fn sync_rooms_from_backend(
    backend: &dyn CalendarBackend,
    config: &AppConfig,
    past_days: i64,
    future_days: i64,
) -> Result<RoomSyncRun> {
    let calendars = backend.list_calendars().await?;

    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut targets: Vec<(String, String)> = Vec::new();

    for cal in &calendars {
        let id = cal.id.trim();
        let lower = id.to_ascii_lowercase();
        if id.is_empty()
            || is_room_resource_email(id)
            || lower.ends_with(HOLIDAY_CALENDAR_SUFFIX)
        {
            continue;
        }
        if seen_ids.insert(lower) {
            targets.push((id.to_string(), cal.summary.clone()));
        }
    }
    for extra in &config.extra_calendars {
        let id = extra.email.trim();
        let lower = id.to_ascii_lowercase();
        if id.is_empty()
            || is_room_resource_email(id)
            || lower.ends_with(HOLIDAY_CALENDAR_SUFFIX)
        {
            continue;
        }
        if seen_ids.insert(lower) {
            let name = extra.label.clone().unwrap_or_else(|| id.to_string());
            targets.push((id.to_string(), name));
        }
    }

    let now = Utc::now();
    let time_min = now - Duration::days(past_days.max(0));
    let time_max = now + Duration::days(future_days.max(0));

    let mut calendars_scanned = 0usize;
    let mut all_events = Vec::new();
    let mut warnings = Vec::new();

    for (id, name) in targets {
        match backend.fetch_events(&id, &name, 0, time_min, time_max).await {
            Ok(page) => {
                calendars_scanned += 1;
                all_events.extend(page.events);
            }
            Err(e) => {
                warnings.push(format!("Skipped {id}: {e}"));
            }
        }
    }

    let events_scanned = all_events.len();
    let report = merge_synced_rooms(&config.rooms, &calendars, &all_events);

    Ok(RoomSyncRun {
        calendars_scanned,
        events_scanned,
        warnings,
        report,
    })
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;
    use crate::model::{Attendee, EventTime, EventType, ResponseStatus};

    fn mk_event(id: &str, attendees: Vec<Attendee>) -> CalendarEvent {
        let day = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
        CalendarEvent {
            id: id.into(),
            calendar_id: "primary".into(),
            calendar_name: "Primary".into(),
            calendar_color_index: 0,
            summary: id.into(),
            description: None,
            location: None,
            start: EventTime::AllDay(day),
            end: EventTime::AllDay(day.succ_opt().unwrap()),
            html_link: None,
            color_id: None,
            creator: None,
            organizer: None,
            updated: None,
            attendees,
            conference: None,
            reminders_use_default: true,
            reminders_overrides: vec![],
            resolved_reminders: vec![],
            recurrence: vec![],
            recurring_event_id: None,
            event_type: EventType::Default,
            working_location: None,
        }
    }

    fn mk_room_att(email: &str, name: Option<&str>) -> Attendee {
        Attendee {
            email: email.into(),
            display_name: name.map(str::to_string),
            organizer: false,
            is_self: false,
            resource: true,
            optional: false,
            response_status: ResponseStatus::Accepted,
            comment: None,
        }
    }

    #[test]
    fn collect_and_filter_rooms_merges_config_calendars_and_events_with_cjk_search() {
        let config_rooms = vec![
            RoomConfig {
                email: "cfg-room@resource.calendar.google.com".into(),
                name: Some("Config Room A (8人)".into()),
            },
            RoomConfig {
                email: "huddle@resource.calendar.google.com".into(),
                name: Some("Huddle Config Name".into()),
            },
            RoomConfig {
                email: "invalid-no-at".into(),
                name: Some("Bad".into()),
            },
        ];

        let calendars = vec![
            CalendarInfo {
                id: "primary".into(),
                summary: "Me".into(),
                primary: true,
                access_role: "owner".into(),
                background_color: None,
                visible: true,
                is_extra_user: false,
                default_reminders: vec![],
                color_index: 0,
            },
            CalendarInfo {
                id: "cal-room@resource.calendar.google.com".into(),
                summary: "Cal Room B".into(),
                primary: false,
                access_role: "reader".into(),
                background_color: None,
                visible: false,
                is_extra_user: false,
                default_reminders: vec![],
                color_index: 1,
            },
        ];

        let events = vec![
            mk_event(
                "e1",
                vec![
                    mk_room_att("huddle@resource.calendar.google.com", Some("Event Huddle")),
                    mk_room_att("small@resource.calendar.google.com", Some("会議室B-Small (4人)")),
                    Attendee {
                        email: "alice@example.com".into(),
                        display_name: Some("Alice".into()),
                        organizer: false,
                        is_self: false,
                        resource: false,
                        optional: false,
                        response_status: ResponseStatus::Accepted,
                        comment: None,
                    },
                ],
            ),
            mk_event(
                "e2",
                vec![
                    mk_room_att("small@resource.calendar.google.com", Some("会議室B-Small (4人)")),
                    mk_room_att("focus@resource.calendar.google.com", Some("Focus Room")),
                ],
            ),
        ];

        let all = collect_known_rooms(&config_rooms, &calendars, &events);
        assert_eq!(all.len(), 5);

        // Config entry keeps RoomSource::Config and preferred config name while accumulating frequency.
        let huddle = all
            .iter()
            .find(|r| r.email == "huddle@resource.calendar.google.com")
            .unwrap();
        assert_eq!(huddle.source, RoomSource::Config);
        assert_eq!(huddle.display_name.as_deref(), Some("Huddle Config Name"));
        assert_eq!(huddle.frequency, 1);

        // Empty query puts Config rooms first, then Calendar rooms by frequency desc.
        let empty = filter_rooms(&all, "", &[], None, 10);
        assert_eq!(
            empty.iter().map(|r| r.email.as_str()).collect::<Vec<_>>(),
            vec![
                "huddle@resource.calendar.google.com",
                "cfg-room@resource.calendar.google.com",
                "small@resource.calendar.google.com",
                "focus@resource.calendar.google.com",
                "cal-room@resource.calendar.google.com",
            ]
        );

        // CJK search matches display_name and respects exclude list.
        let cjk = filter_rooms(&all, "会議室", &[], None, 5);
        assert_eq!(cjk.len(), 1);
        assert_eq!(cjk[0].email, "small@resource.calendar.google.com");

        let excluded = filter_rooms(
            &all,
            "会議室",
            &["SMALL@resource.calendar.google.com".into()],
            None,
            5,
        );
        assert!(excluded.is_empty());
    }

    #[test]
    fn filter_rooms_prioritizes_free_over_busy_and_unknown() {
        let rooms = vec![
            RoomCandidate {
                email: "busy-cfg@resource.calendar.google.com".into(),
                display_name: Some("Room Alpha".into()),
                source: RoomSource::Config,
                frequency: 10,
            },
            RoomCandidate {
                email: "unknown-cfg@resource.calendar.google.com".into(),
                display_name: Some("Room Beta".into()),
                source: RoomSource::Config,
                frequency: 5,
            },
            RoomCandidate {
                email: "free-infix@resource.calendar.google.com".into(),
                display_name: Some("East Room".into()),
                source: RoomSource::Calendar,
                frequency: 1,
            },
            RoomCandidate {
                email: "free-prefix@resource.calendar.google.com".into(),
                display_name: Some("Room Gamma".into()),
                source: RoomSource::Calendar,
                frequency: 0,
            },
        ];

        let mut avail = HashMap::new();
        avail.insert(
            "busy-cfg@resource.calendar.google.com".into(),
            RoomAvailability::Busy,
        );
        avail.insert(
            "unknown-cfg@resource.calendar.google.com".into(),
            RoomAvailability::Unknown,
        );
        avail.insert(
            "free-infix@resource.calendar.google.com".into(),
            RoomAvailability::Free,
        );
        avail.insert(
            "free-prefix@resource.calendar.google.com".into(),
            RoomAvailability::Free,
        );

        let empty = filter_rooms(&rooms, "", &[], Some(&avail), 10);
        assert_eq!(
            empty.iter().map(|r| r.email.as_str()).collect::<Vec<_>>(),
            vec![
                "free-infix@resource.calendar.google.com",
                "free-prefix@resource.calendar.google.com",
                "busy-cfg@resource.calendar.google.com",
                "unknown-cfg@resource.calendar.google.com",
            ]
        );

        let queried = filter_rooms(&rooms, "room", &[], Some(&avail), 10);
        assert_eq!(
            queried.iter().map(|r| r.email.as_str()).collect::<Vec<_>>(),
            vec![
                "free-prefix@resource.calendar.google.com",
                "free-infix@resource.calendar.google.com",
                "busy-cfg@resource.calendar.google.com",
                "unknown-cfg@resource.calendar.google.com",
            ]
        );
    }

    #[test]
    fn merge_synced_rooms_preserves_custom_names_fills_missing_and_dedups() {
        let existing = vec![
            RoomConfig {
                email: "custom@resource.calendar.google.com".into(),
                name: Some("My Custom Room Label".into()),
            },
            RoomConfig {
                email: "unnamed@resource.calendar.google.com".into(),
                name: None,
            },
            RoomConfig {
                email: "blank@resource.calendar.google.com".into(),
                name: Some("   ".into()),
            },
        ];

        let events = vec![mk_event(
            "ev-sync",
            vec![
                mk_room_att("CUSTOM@resource.calendar.google.com", Some("Original Name")),
                mk_room_att("unnamed@resource.calendar.google.com", Some("Filled Name")),
                mk_room_att("blank@resource.calendar.google.com", Some("Blank Filled")),
                mk_room_att("new@resource.calendar.google.com", Some("New Room")),
            ],
        )];

        let report = merge_synced_rooms(&existing, &[], &events);
        assert_eq!(report.total_discovered, 4);
        assert_eq!(report.added.len(), 1);
        assert_eq!(report.added[0].email, "new@resource.calendar.google.com");
        assert_eq!(report.added[0].name.as_deref(), Some("New Room"));
        assert_eq!(report.updated_names.len(), 2);
        assert_eq!(report.merged.len(), 4);
        // Preserves existing order and custom non-empty name.
        assert_eq!(report.merged[0].email, "custom@resource.calendar.google.com");
        assert_eq!(
            report.merged[0].name.as_deref(),
            Some("My Custom Room Label")
        );
        assert_eq!(report.merged[1].name.as_deref(), Some("Filled Name"));
        assert_eq!(report.merged[2].name.as_deref(), Some("Blank Filled"));
        assert_eq!(report.merged[3].email, "new@resource.calendar.google.com");
    }

    #[tokio::test]
    async fn sync_rooms_from_backend_discovers_demo_rooms_and_merges_idempotently() {
        use crate::api::demo::DemoBackend;

        let backend = DemoBackend::new();
        let mut cfg = AppConfig::default();

        let first = sync_rooms_from_backend(&backend, &cfg, 365, 90)
            .await
            .unwrap();
        assert_eq!(first.calendars_scanned, 3);
        assert_eq!(first.report.total_discovered, 3);
        assert_eq!(first.report.added.len(), 3);
        assert!(first.report.updated_names.is_empty());
        assert!(first.warnings.is_empty());

        cfg.rooms = first.report.merged;
        let second = sync_rooms_from_backend(&backend, &cfg, 365, 90)
            .await
            .unwrap();
        assert_eq!(second.report.total_discovered, 3);
        assert!(second.report.added.is_empty());
        assert!(second.report.updated_names.is_empty());
        assert_eq!(second.report.merged.len(), 3);
    }
}
