use std::collections::HashMap;

use crate::model::{CalendarEvent, CalendarInfo, ContactCandidate, ContactSource};

const IGNORED_CALENDAR_SUFFIXES: [&str; 3] = [
    "@group.calendar.google.com",
    "@group.v.calendar.google.com",
    "@resource.calendar.google.com",
];

fn is_ignored_calendar_email(email: &str) -> bool {
    let lower = email.trim().to_ascii_lowercase();
    if lower.is_empty() || !lower.contains('@') {
        return true;
    }
    IGNORED_CALENDAR_SUFFIXES
        .iter()
        .any(|suffix| lower.ends_with(suffix))
}

fn clean_display_name(name: Option<&str>, email: &str) -> Option<String> {
    let trimmed = name?.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(email.trim()) {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn record_local(
    map: &mut HashMap<String, ContactCandidate>,
    email: &str,
    display_name: Option<&str>,
) {
    let trimmed = email.trim();
    if is_ignored_calendar_email(trimmed) {
        return;
    }
    let key = trimmed.to_lowercase();
    let clean_name = clean_display_name(display_name, trimmed);
    match map.get_mut(&key) {
        Some(entry) => {
            entry.frequency += 1;
            if entry.display_name.is_none() && clean_name.is_some() {
                entry.display_name = clean_name;
            }
        }
        None => {
            map.insert(
                key,
                ContactCandidate {
                    email: trimmed.to_string(),
                    display_name: clean_name,
                    source: ContactSource::Calendar,
                    frequency: 1,
                },
            );
        }
    }
}

/// Collects deduplicated local contacts from loaded calendars and events, ranked by frequency.
pub fn collect_local_contacts(
    calendars: &[CalendarInfo],
    events: &[CalendarEvent],
) -> Vec<ContactCandidate> {
    let mut map: HashMap<String, ContactCandidate> = HashMap::new();

    for cal in calendars {
        if !is_ignored_calendar_email(&cal.id) {
            record_local(&mut map, &cal.id, Some(&cal.summary));
        }
    }

    for ev in events {
        for att in &ev.attendees {
            if !att.resource {
                record_local(&mut map, &att.email, att.display_name.as_deref());
            }
        }
        if let Some(ref org) = ev.organizer {
            record_local(&mut map, &org.email, org.display_name.as_deref());
        }
        if let Some(ref creator) = ev.creator {
            record_local(&mut map, &creator.email, creator.display_name.as_deref());
        }
    }

    map.into_values().collect()
}

/// Merges local and remote contact candidates, excludes specified emails, filters by query,
/// and ranks prefix matches > higher frequency > source priority > alphabetical email.
pub fn merge_and_filter_contacts(
    local: &[ContactCandidate],
    remote: &[ContactCandidate],
    query: &str,
    exclude_emails: &[String],
    limit: usize,
) -> Vec<ContactCandidate> {
    if limit == 0 {
        return Vec::new();
    }

    let mut map: HashMap<String, ContactCandidate> = HashMap::new();

    for item in local.iter().chain(remote.iter()) {
        let email = item.email.trim();
        if email.is_empty() {
            continue;
        }
        let key = email.to_lowercase();
        let clean_name = clean_display_name(item.display_name.as_deref(), email);
        match map.get_mut(&key) {
            Some(existing) => {
                if existing.display_name.is_none() && clean_name.is_some() {
                    existing.display_name = clean_name;
                }
                if item.source < existing.source {
                    existing.source = item.source;
                }
                if item.frequency > existing.frequency {
                    existing.frequency = item.frequency;
                }
            }
            None => {
                map.insert(
                    key,
                    ContactCandidate {
                        email: email.to_string(),
                        display_name: clean_name,
                        source: item.source,
                        frequency: item.frequency,
                    },
                );
            }
        }
    }

    let excluded: Vec<String> = exclude_emails
        .iter()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let q = query.trim().to_lowercase();

    let mut filtered: Vec<ContactCandidate> = map
        .into_values()
        .filter(|c| !excluded.contains(&c.email.to_lowercase()))
        .filter(|c| {
            if q.is_empty() {
                return true;
            }
            c.email.to_lowercase().contains(&q)
                || c.display_name
                    .as_deref()
                    .is_some_and(|n| n.to_lowercase().contains(&q))
        })
        .collect();

    filtered.sort_by_key(|c| {
        let email_lower = c.email.to_lowercase();
        let is_prefix = if q.is_empty() {
            false
        } else {
            email_lower.starts_with(&q)
                || c.display_name
                    .as_deref()
                    .is_some_and(|n| n.to_lowercase().starts_with(&q))
        };
        (
            !is_prefix,
            std::cmp::Reverse(c.frequency),
            c.source,
            email_lower,
        )
    });

    filtered.truncate(limit);
    filtered
}

/// Returns the lowercased domain portion of an email address (after the last `@`).
pub fn email_domain(email: &str) -> Option<String> {
    let trimmed = email.trim();
    let (_, domain) = trimmed.rsplit_once('@')?;
    let clean = domain.trim().to_ascii_lowercase();
    if clean.is_empty() {
        None
    } else {
        Some(clean)
    }
}

/// Returns true if any non-empty guest email belongs to someone other than `owner_email`.
pub fn has_other_guests(owner_email: Option<&str>, guest_emails: &[String]) -> bool {
    guest_emails.iter().any(|email| {
        let trimmed = email.trim();
        !trimmed.is_empty()
            && owner_email.is_none_or(|owner| !trimmed.eq_ignore_ascii_case(owner.trim()))
    })
}

/// Returns deduplicated guest emails outside the owner's organization domain.
/// Consumer Gmail domains (`gmail.com` / `googlemail.com`) do not trigger org warnings.
pub fn detect_external_guests(owner_email: Option<&str>, guest_emails: &[String]) -> Vec<String> {
    let Some(owner_domain) = owner_email.and_then(email_domain) else {
        return Vec::new();
    };
    if matches!(owner_domain.as_str(), "gmail.com" | "googlemail.com") {
        return Vec::new();
    }

    let mut seen: Vec<String> = Vec::new();
    let mut external: Vec<String> = Vec::new();
    for email in guest_emails {
        let trimmed = email.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.ends_with("@resource.calendar.google.com") {
            continue;
        }
        if owner_email.is_some_and(|owner| lower == owner.trim().to_ascii_lowercase()) {
            continue;
        }
        if let Some(domain) = email_domain(trimmed)
            && domain != owner_domain
            && !seen.contains(&lower)
        {
            seen.push(lower);
            external.push(trimmed.to_string());
        }
    }
    external
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Attendee, EventTime, EventType, Person, ResponseStatus};
    use chrono::NaiveDate;

    fn sample_event(id: &str, attendees: Vec<Attendee>, org: Option<Person>) -> CalendarEvent {
        CalendarEvent {
            id: id.into(),
            calendar_id: "primary".into(),
            calendar_name: "Primary".into(),
            calendar_color_index: 0,
            summary: "Meeting".into(),
            description: None,
            location: None,
            start: EventTime::AllDay(NaiveDate::from_ymd_opt(2026, 12, 23).unwrap()),
            end: EventTime::AllDay(NaiveDate::from_ymd_opt(2026, 12, 24).unwrap()),
            html_link: None,
            color_id: None,
            creator: None,
            organizer: org,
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

    #[test]
    fn collect_local_contacts_skips_resources_and_groups_and_counts_frequency() {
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
                id: "team@group.calendar.google.com".into(),
                summary: "Team".into(),
                primary: false,
                access_role: "reader".into(),
                background_color: None,
                visible: true,
                is_extra_user: false,
                default_reminders: vec![],
                color_index: 1,
            },
            CalendarInfo {
                id: "ito@example.com".into(),
                summary: "伊藤誠".into(),
                primary: false,
                access_role: "reader".into(),
                background_color: None,
                visible: true,
                is_extra_user: true,
                default_reminders: vec![],
                color_index: 2,
            },
        ];

        let events = vec![sample_event(
            "e1",
            vec![
                Attendee {
                    email: "ito@example.com".into(),
                    display_name: None,
                    organizer: true,
                    is_self: false,
                    resource: false,
                    optional: false,
                    response_status: ResponseStatus::Accepted,
                    comment: None,
                },
                Attendee {
                    email: "room@resource.calendar.google.com".into(),
                    display_name: Some("Room 1".into()),
                    organizer: false,
                    is_self: false,
                    resource: true,
                    optional: false,
                    response_status: ResponseStatus::Accepted,
                    comment: None,
                },
            ],
            Some(Person {
                email: "ITO@example.com".into(),
                display_name: Some("伊藤誠".into()),
                is_self: false,
            }),
        )];

        let local = collect_local_contacts(&calendars, &events);
        assert_eq!(local.len(), 1);
        assert_eq!(local[0].email, "ito@example.com");
        assert_eq!(local[0].display_name.as_deref(), Some("伊藤誠"));
        assert_eq!(local[0].frequency, 3);
    }

    #[test]
    fn merge_and_filter_ranks_prefix_frequency_source_and_supports_cjk() {
        let local = vec![
            ContactCandidate {
                email: "my-sato@example.com".into(),
                display_name: Some("佐藤サブ".into()),
                source: ContactSource::Calendar,
                frequency: 5,
            },
            ContactCandidate {
                email: "ito@example.com".into(),
                display_name: Some("伊藤誠".into()),
                source: ContactSource::Calendar,
                frequency: 2,
            },
        ];
        let remote = vec![
            ContactCandidate {
                email: "sato@example.com".into(),
                display_name: Some("佐藤健太".into()),
                source: ContactSource::Directory,
                frequency: 0,
            },
            ContactCandidate {
                email: "sato-alt@example.com".into(),
                display_name: Some("佐藤別".into()),
                source: ContactSource::Contacts,
                frequency: 0,
            },
            ContactCandidate {
                email: "ito@example.com".into(),
                display_name: Some("伊藤誠 (Dir)".into()),
                source: ContactSource::Directory,
                frequency: 0,
            },
        ];

        // Prefix match ("sato@") ranks ahead of substring match ("my-sato@") even with lower freq,
        // and Directory ranks ahead of Contacts on frequency ties.
        let sato_hits = merge_and_filter_contacts(&local, &remote, "sato", &[], 5);
        assert_eq!(sato_hits.len(), 3);
        assert_eq!(sato_hits[0].email, "sato@example.com");
        assert_eq!(sato_hits[1].email, "sato-alt@example.com");
        assert_eq!(sato_hits[2].email, "my-sato@example.com");

        // CJK name match + dedup preserves local Calendar source and display name.
        let cjk_hits = merge_and_filter_contacts(&local, &remote, "伊藤", &[], 5);
        assert_eq!(cjk_hits.len(), 1);
        assert_eq!(cjk_hits[0].source, ContactSource::Calendar);
        assert_eq!(cjk_hits[0].display_name.as_deref(), Some("伊藤誠"));

        // Exclude list removes already-entered email case-insensitively.
        let excluded = vec!["SATO@example.com".to_string()];
        let after_excl = merge_and_filter_contacts(&local, &remote, "sato", &excluded, 5);
        assert!(!after_excl.iter().any(|c| c.email == "sato@example.com"));
    }

    #[test]
    fn detect_external_guests_flags_outside_org_and_skips_gmail() {
        let guests = vec![
            "yamada@example.com".to_string(),
            "ito@example.com".to_string(),
            "client@other.co.jp".to_string(),
            "CLIENT@other.co.jp".to_string(),
            "room@resource.calendar.google.com".to_string(),
            "partner@gmail.com".to_string(),
        ];

        assert!(has_other_guests(Some("yamada@example.com"), &guests));
        assert!(!has_other_guests(
            Some("yamada@example.com"),
            &["YAMADA@example.com".to_string()]
        ));

        let ext = detect_external_guests(Some("yamada@example.com"), &guests);
        assert_eq!(ext, vec!["client@other.co.jp", "partner@gmail.com"]);

        // Consumer Gmail owner accounts do not trigger external-organization warnings.
        assert!(detect_external_guests(Some("me@gmail.com"), &guests).is_empty());
        assert!(detect_external_guests(Some("me@googlemail.com"), &guests).is_empty());
        assert!(detect_external_guests(None, &guests).is_empty());
    }
}
