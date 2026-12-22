use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use chrono::{DateTime, Local, NaiveDate, Utc};
use reqwest::{Client, Method, StatusCode};
use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

use super::oauth::OAuthClient;
use super::{CalendarBackend, CalendarEventsPage};
use crate::model::{
    Attendee, CalendarEvent, CalendarInfo, ConferenceInfo, ContactCandidate, ContactSource,
    EventDraft, EventTime, EventType, GeminiNotesState, Person, PhoneEntry, Reminder,
    ResponseStatus, RoomAvailability, SendUpdates, WorkingLocationKind,
};

const CALENDAR_API_BASE: &str = "https://www.googleapis.com/calendar/v3";
const MEET_API_BASE: &str = "https://meet.googleapis.com/v2";
const PEOPLE_API_BASE: &str = "https://people.googleapis.com/v1";

pub struct GoogleCalendarBackend {
    http: Client,
    oauth: Arc<OAuthClient>,
    enable_people_api: bool,
    enable_directory_api: bool,
}

impl GoogleCalendarBackend {
    pub fn new(
        oauth: Arc<OAuthClient>,
        enable_people_api: bool,
        enable_directory_api: bool,
    ) -> Self {
        Self {
            http: Client::new(),
            oauth,
            enable_people_api,
            enable_directory_api,
        }
    }

    fn calendar_url(&self, segments: &[&str]) -> Result<Url> {
        let mut url = Url::parse(CALENDAR_API_BASE)?;
        {
            let mut path = url
                .path_segments_mut()
                .map_err(|()| anyhow::anyhow!("Invalid Calendar API base URL"))?;
            for seg in segments {
                path.push(seg);
            }
        }
        Ok(url)
    }

    fn meet_url(&self, segments: &[&str]) -> Result<Url> {
        let mut url = Url::parse(MEET_API_BASE)?;
        {
            let mut path = url
                .path_segments_mut()
                .map_err(|()| anyhow::anyhow!("Invalid Meet API base URL"))?;
            for seg in segments {
                path.push(seg);
            }
        }
        Ok(url)
    }

    fn people_endpoint(&self, endpoint: &str) -> Result<Url> {
        Ok(Url::parse(&format!("{PEOPLE_API_BASE}/{endpoint}"))?)
    }

    async fn fetch_directory_people(&self, token: &str, query: &str) -> Vec<ContactCandidate> {
        let Ok(url) = self.people_endpoint("people:searchDirectoryPeople") else {
            return Vec::new();
        };
        let resp = self
            .http
            .get(url)
            .bearer_auth(token)
            .query(&[
                ("query", query),
                ("readMask", "names,emailAddresses"),
                ("sources", "DIRECTORY_SOURCE_TYPE_DOMAIN_PROFILE"),
                ("sources", "DIRECTORY_SOURCE_TYPE_DOMAIN_CONTACT"),
                ("pageSize", "10"),
            ])
            .send()
            .await;
        let Ok(resp) = resp else {
            return Vec::new();
        };
        if !resp.status().is_success() {
            return Vec::new();
        }
        let Ok(body) = resp.text().await else {
            return Vec::new();
        };
        parse_directory_people_response(&body).unwrap_or_default()
    }

    async fn fetch_contacts_endpoint(
        &self,
        token: &str,
        endpoint: &str,
        query: &str,
    ) -> Vec<ContactCandidate> {
        let Ok(url) = self.people_endpoint(endpoint) else {
            return Vec::new();
        };
        let resp = self
            .http
            .get(url)
            .bearer_auth(token)
            .query(&[
                ("query", query),
                ("readMask", "names,emailAddresses"),
                ("pageSize", "10"),
            ])
            .send()
            .await;
        let Ok(resp) = resp else {
            return Vec::new();
        };
        if !resp.status().is_success() {
            return Vec::new();
        }
        let Ok(body) = resp.text().await else {
            return Vec::new();
        };
        parse_search_contacts_response(&body).unwrap_or_default()
    }

    async fn authed_request(
        &self,
        method: Method,
        url: Url,
    ) -> Result<reqwest::RequestBuilder> {
        let token = self.oauth.valid_access_token().await?;
        Ok(self.http.request(method, url).bearer_auth(token))
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiCalendarListResponse {
    #[serde(default)]
    items: Vec<ApiCalendarListEntry>,
    #[serde(default)]
    next_page_token: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiCalendarListEntry {
    id: String,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    summary_override: Option<String>,
    #[serde(default)]
    primary: bool,
    #[serde(default)]
    access_role: Option<String>,
    #[serde(default)]
    background_color: Option<String>,
    #[serde(default = "default_true")]
    selected: bool,
    #[serde(default)]
    default_reminders: Vec<ApiReminder>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiEventsListResponse {
    #[serde(default)]
    items: Vec<ApiEvent>,
    #[serde(default)]
    next_page_token: Option<String>,
    #[serde(default)]
    default_reminders: Vec<ApiReminder>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiEvent {
    id: String,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    location: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    html_link: Option<String>,
    #[serde(default)]
    color_id: Option<String>,
    #[serde(default)]
    start: Option<ApiEventDateTime>,
    #[serde(default)]
    end: Option<ApiEventDateTime>,
    #[serde(default)]
    creator: Option<ApiPerson>,
    #[serde(default)]
    organizer: Option<ApiPerson>,
    #[serde(default)]
    updated: Option<String>,
    #[serde(default)]
    attendees: Vec<ApiAttendee>,
    #[serde(default)]
    conference_data: Option<ApiConferenceData>,
    #[serde(default)]
    hangout_link: Option<String>,
    #[serde(default)]
    reminders: Option<ApiEventReminders>,
    #[serde(default)]
    recurrence: Vec<String>,
    #[serde(default)]
    recurring_event_id: Option<String>,
    #[serde(default)]
    event_type: Option<String>,
    #[serde(default)]
    working_location_properties: Option<ApiWorkingLocationProperties>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiWorkingLocationProperties {
    #[serde(rename = "type", default)]
    location_type: Option<String>,
    #[serde(default)]
    office_location: Option<ApiOfficeLocation>,
    #[serde(default)]
    custom_location: Option<ApiCustomLocation>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiOfficeLocation {
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    building_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiCustomLocation {
    #[serde(default)]
    label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiEventDateTime {
    #[serde(skip_serializing_if = "Option::is_none")]
    date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    date_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    time_zone: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiPerson {
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(rename = "self", default)]
    is_self: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiAttendee {
    pub email: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default)]
    pub organizer: bool,
    #[serde(rename = "self", default)]
    pub is_self: bool,
    #[serde(default)]
    pub resource: bool,
    #[serde(default)]
    pub optional: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiConferenceData {
    #[serde(default)]
    conference_id: Option<String>,
    #[serde(default)]
    conference_solution: Option<ApiConferenceSolution>,
    #[serde(default)]
    entry_points: Vec<ApiEntryPoint>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiConferenceSolution {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiEntryPoint {
    #[serde(default)]
    entry_point_type: Option<String>,
    #[serde(default)]
    uri: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    pin: Option<String>,
    #[serde(default)]
    region_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiReminder {
    #[serde(default = "default_popup")]
    method: String,
    #[serde(default)]
    minutes: u32,
}

fn default_popup() -> String {
    "popup".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiEventReminders {
    #[serde(default = "default_true")]
    use_default: bool,
    #[serde(default)]
    overrides: Vec<ApiReminder>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiMeetSpace {
    #[serde(default)]
    config: Option<ApiMeetSpaceConfig>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiMeetSpaceConfig {
    #[serde(default)]
    artifact_config: Option<ApiMeetArtifactConfig>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiMeetArtifactConfig {
    #[serde(default)]
    smart_notes_config: Option<ApiSmartNotesConfig>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiSmartNotesConfig {
    #[serde(default)]
    auto_smart_notes_generation: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ApiPeopleDirectoryResponse {
    #[serde(default)]
    people: Vec<ApiPeoplePerson>,
}

#[derive(Debug, Deserialize)]
struct ApiPeopleSearchResponse {
    #[serde(default)]
    results: Vec<ApiPeopleSearchResult>,
}

#[derive(Debug, Deserialize)]
struct ApiPeopleSearchResult {
    #[serde(default)]
    person: Option<ApiPeoplePerson>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiPeoplePerson {
    #[serde(default)]
    names: Vec<ApiPeopleName>,
    #[serde(default)]
    email_addresses: Vec<ApiPeopleEmailAddress>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiPeopleName {
    #[serde(default)]
    display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ApiPeopleEmailAddress {
    #[serde(default)]
    value: Option<String>,
}

fn extract_person_candidates(person: ApiPeoplePerson, source: ContactSource) -> Vec<ContactCandidate> {
    let display_name = person
        .names
        .into_iter()
        .filter_map(|n| n.display_name)
        .map(|s| s.trim().to_string())
        .find(|s| !s.is_empty());

    person
        .email_addresses
        .into_iter()
        .filter_map(|e| e.value)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|email| ContactCandidate {
            email,
            display_name: display_name.clone(),
            source,
            frequency: 0,
        })
        .collect()
}

/// Parses a Google People API `searchDirectoryPeople` JSON response into candidates.
pub fn parse_directory_people_response(body: &str) -> Result<Vec<ContactCandidate>> {
    let parsed: ApiPeopleDirectoryResponse =
        serde_json::from_str(body).context("Failed to parse directory people response")?;
    let mut out = Vec::new();
    for person in parsed.people {
        out.extend(extract_person_candidates(person, ContactSource::Directory));
    }
    Ok(out)
}

/// Parses a Google People API `searchContacts` or `otherContacts:search` JSON response.
pub fn parse_search_contacts_response(body: &str) -> Result<Vec<ContactCandidate>> {
    let parsed: ApiPeopleSearchResponse =
        serde_json::from_str(body).context("Failed to parse contacts search response")?;
    let mut out = Vec::new();
    for result in parsed.results {
        if let Some(person) = result.person {
            out.extend(extract_person_candidates(person, ContactSource::Contacts));
        }
    }
    Ok(out)
}

fn parse_event_time(api: Option<&ApiEventDateTime>) -> Option<EventTime> {
    let dt = api?;
    if let Some(ref date_str) = dt.date
        && let Ok(date) = NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
    {
        return Some(EventTime::AllDay(date));
    }
    if let Some(ref rfc3339) = dt.date_time
        && let Ok(parsed) = DateTime::parse_from_rfc3339(rfc3339)
    {
        return Some(EventTime::DateTime(parsed.with_timezone(&Local)));
    }
    None
}

fn event_time_to_api(et: &EventTime) -> ApiEventDateTime {
    match et {
        EventTime::AllDay(d) => ApiEventDateTime {
            date: Some(d.format("%Y-%m-%d").to_string()),
            date_time: None,
            time_zone: None,
        },
        EventTime::DateTime(dt) => ApiEventDateTime {
            date: None,
            date_time: Some(dt.to_rfc3339()),
            time_zone: None,
        },
    }
}

fn convert_api_event(
    api: ApiEvent,
    calendar_id: &str,
    calendar_name: &str,
    color_index: usize,
    calendar_defaults: &[Reminder],
) -> Option<CalendarEvent> {
    if api.status.as_deref() == Some("cancelled") {
        return None;
    }
    let start = parse_event_time(api.start.as_ref())?;
    let end = parse_event_time(api.end.as_ref()).unwrap_or_else(|| start.clone());

    let conference = convert_conference(api.conference_data, api.hangout_link);

    let (reminders_use_default, reminders_overrides) = match api.reminders {
        Some(r) => (
            r.use_default,
            r.overrides
                .into_iter()
                .map(|o| Reminder {
                    method: o.method,
                    minutes: o.minutes,
                })
                .collect::<Vec<_>>(),
        ),
        None => (true, Vec::new()),
    };

    let resolved_reminders = if reminders_use_default {
        calendar_defaults.to_vec()
    } else {
        reminders_overrides.clone()
    };

    let updated = api
        .updated
        .as_deref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Local));

    let creator = api.creator.map(|p| Person {
        email: p.email.unwrap_or_default(),
        display_name: p.display_name,
        is_self: p.is_self,
    });
    let organizer = api.organizer.map(|p| Person {
        email: p.email.unwrap_or_default(),
        display_name: p.display_name,
        is_self: p.is_self,
    });

    let attendees = api
        .attendees
        .into_iter()
        .map(|a| Attendee {
            email: a.email,
            display_name: a.display_name,
            organizer: a.organizer,
            is_self: a.is_self,
            resource: a.resource,
            optional: a.optional,
            response_status: ResponseStatus::from_api(a.response_status.as_deref()),
            comment: a.comment,
        })
        .collect();

    let event_type = match api.event_type.as_deref() {
        Some("workingLocation") => EventType::WorkingLocation,
        Some("outOfOffice") => EventType::OutOfOffice,
        Some("focusTime") => EventType::FocusTime,
        _ => EventType::Default,
    };

    let working_location = if event_type == EventType::WorkingLocation {
        Some(convert_working_location(
            api.working_location_properties,
            api.summary.as_deref(),
        ))
    } else {
        None
    };

    let summary = api
        .summary
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            working_location
                .as_ref()
                .map(|w| w.display_label("Working location"))
        })
        .unwrap_or_else(|| "(No title)".to_string());

    Some(CalendarEvent {
        id: api.id,
        calendar_id: calendar_id.to_string(),
        calendar_name: calendar_name.to_string(),
        calendar_color_index: color_index,
        summary,
        description: api.description,
        location: api.location,
        start,
        end,
        html_link: api.html_link,
        color_id: api.color_id,
        creator,
        organizer,
        updated,
        attendees,
        conference,
        reminders_use_default,
        reminders_overrides,
        resolved_reminders,
        recurrence: api.recurrence,
        recurring_event_id: api.recurring_event_id,
        event_type,
        working_location,
    })
}

fn convert_working_location(
    props: Option<ApiWorkingLocationProperties>,
    summary: Option<&str>,
) -> WorkingLocationKind {
    if let Some(p) = props {
        match p.location_type.as_deref() {
            Some("homeOffice") => return WorkingLocationKind::HomeOffice,
            Some("officeLocation") => {
                let label = p.office_location.and_then(|o| {
                    o.label
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| o.building_id.filter(|s| !s.trim().is_empty()))
                });
                return WorkingLocationKind::OfficeLocation { label };
            }
            Some("customLocation") => {
                let label = p
                    .custom_location
                    .and_then(|c| c.label.filter(|s| !s.trim().is_empty()));
                return WorkingLocationKind::CustomLocation { label };
            }
            _ => {}
        }
    }
    let lower = summary.unwrap_or("").trim().to_ascii_lowercase();
    if lower == "home" || lower.contains("在宅") {
        WorkingLocationKind::HomeOffice
    } else if lower == "office" || lower.contains("出社") {
        WorkingLocationKind::OfficeLocation { label: None }
    } else {
        WorkingLocationKind::CustomLocation {
            label: summary.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        }
    }
}

fn convert_conference(
    data: Option<ApiConferenceData>,
    hangout_link: Option<String>,
) -> Option<ConferenceInfo> {
    if let Some(conf) = data {
        let mut video_uri = None;
        let mut video_label = None;
        let mut phone_entries = Vec::new();
        let mut more_phones_uri = None;

        for ep in conf.entry_points {
            match ep.entry_point_type.as_deref() {
                Some("video") => {
                    video_uri = ep.uri;
                    video_label = ep.label;
                }
                Some("phone") => {
                    let label = ep
                        .label
                        .or_else(|| ep.uri.as_deref().map(|u| u.trim_start_matches("tel:").to_string()))
                        .unwrap_or_default();
                    let uri = ep.uri.unwrap_or_default();
                    phone_entries.push(PhoneEntry {
                        label,
                        uri,
                        pin: ep.pin,
                        region_code: ep.region_code,
                    });
                }
                Some("more") => {
                    more_phones_uri = ep.uri;
                }
                _ => {}
            }
        }

        if video_uri.is_none() {
            video_uri = hangout_link.clone();
        }

        if video_uri.is_some() || !phone_entries.is_empty() || more_phones_uri.is_some() {
            return Some(ConferenceInfo {
                solution_name: conf
                    .conference_solution
                    .and_then(|s| s.name)
                    .unwrap_or_else(|| "Google Meet".to_string()),
                conference_id: conf.conference_id,
                video_uri,
                video_label,
                phone_entries,
                more_phones_uri,
            });
        }
    }

    hangout_link.map(|uri| {
        let label = uri.strip_prefix("https://").map(str::to_string);
        ConferenceInfo {
            solution_name: "Google Meet".to_string(),
            conference_id: uri
                .rsplit('/')
                .next()
                .map(|c| c.split('?').next().unwrap_or(c).to_string()),
            video_uri: Some(uri),
            video_label: label,
            phone_entries: Vec::new(),
            more_phones_uri: None,
        }
    })
}

/// Builds a Google Calendar API v3 compliant `workingLocation` payload.
/// Enforces exact 1-day all-day bounds, `visibility: "public"`, `transparency: "transparent"`,
/// and explicit `null` clearing of previous sub-objects on `PATCH`.
pub fn build_working_location_payload(
    date: NaiveDate,
    kind: &WorkingLocationKind,
    is_patch: bool,
) -> serde_json::Value {
    let end_date = date.succ_opt().unwrap_or(date);
    let mut props = serde_json::Map::new();
    match kind {
        WorkingLocationKind::HomeOffice => {
            props.insert("type".into(), serde_json::json!("homeOffice"));
            props.insert("homeOffice".into(), serde_json::json!({}));
            if is_patch {
                props.insert("officeLocation".into(), serde_json::Value::Null);
                props.insert("customLocation".into(), serde_json::Value::Null);
            }
        }
        WorkingLocationKind::OfficeLocation { label } => {
            props.insert("type".into(), serde_json::json!("officeLocation"));
            let mut office = serde_json::Map::new();
            if let Some(l) = label.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                office.insert("label".into(), serde_json::json!(l));
            }
            props.insert("officeLocation".into(), serde_json::Value::Object(office));
            if is_patch {
                props.insert("homeOffice".into(), serde_json::Value::Null);
                props.insert("customLocation".into(), serde_json::Value::Null);
            }
        }
        WorkingLocationKind::CustomLocation { label } => {
            props.insert("type".into(), serde_json::json!("customLocation"));
            let mut custom = serde_json::Map::new();
            if let Some(l) = label.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                custom.insert("label".into(), serde_json::json!(l));
            }
            props.insert("customLocation".into(), serde_json::Value::Object(custom));
            if is_patch {
                props.insert("homeOffice".into(), serde_json::Value::Null);
                props.insert("officeLocation".into(), serde_json::Value::Null);
            }
        }
    }

    serde_json::json!({
        "eventType": "workingLocation",
        "summary": kind.display_label("Working location"),
        "visibility": "public",
        "transparency": "transparent",
        "start": { "date": date.format("%Y-%m-%d").to_string() },
        "end": { "date": end_date.format("%Y-%m-%d").to_string() },
        "workingLocationProperties": serde_json::Value::Object(props),
    })
}

/// Builds the full attendees payload for an RSVP PATCH request, preserving every existing
/// attendee (including conference room resources) and updating only the `is_self` entry.
pub fn build_rsvp_attendees_payload(
    existing: &[Attendee],
    status: ResponseStatus,
) -> Vec<ApiAttendee> {
    existing
        .iter()
        .map(|a| ApiAttendee {
            email: a.email.clone(),
            display_name: a.display_name.clone(),
            organizer: a.organizer,
            is_self: a.is_self,
            resource: a.resource,
            optional: a.optional,
            response_status: Some(
                if a.is_self { status } else { a.response_status }
                    .to_api()
                    .to_string(),
            ),
            comment: a.comment.clone(),
        })
        .collect()
}

fn build_draft_body(draft: &EventDraft, existing: Option<&CalendarEvent>) -> serde_json::Value {
    let mut body = serde_json::Map::new();
    body.insert("summary".into(), serde_json::json!(draft.summary));
    body.insert("start".into(), serde_json::to_value(event_time_to_api(&draft.start)).unwrap());
    body.insert("end".into(), serde_json::to_value(event_time_to_api(&draft.end)).unwrap());

    if let Some(ref loc) = draft.location {
        body.insert("location".into(), serde_json::json!(loc));
    } else if existing.is_some() {
        body.insert("location".into(), serde_json::json!(""));
    }

    if let Some(ref desc) = draft.description {
        body.insert("description".into(), serde_json::json!(desc));
    } else if existing.is_some() {
        body.insert("description".into(), serde_json::json!(""));
    }

    if !draft.attendees.is_empty()
        || !draft.rooms.is_empty()
        || existing.is_some_and(|e| !e.attendees.is_empty())
    {
        // Preserve existing guest/room metadata when editing, dropping removed entries.
        let mut merged: Vec<ApiAttendee> = Vec::new();
        if let Some(ex) = existing {
            for a in &ex.attendees {
                let keep_room = a.resource
                    && draft
                        .rooms
                        .iter()
                        .any(|r| r.trim().eq_ignore_ascii_case(&a.email));
                let keep_guest = !a.resource
                    && draft
                        .attendees
                        .iter()
                        .any(|e| e.trim().eq_ignore_ascii_case(&a.email));
                if keep_room || keep_guest {
                    merged.push(ApiAttendee {
                        email: a.email.clone(),
                        display_name: a.display_name.clone(),
                        organizer: a.organizer,
                        is_self: a.is_self,
                        resource: a.resource,
                        optional: a.optional,
                        response_status: Some(a.response_status.to_api().to_string()),
                        comment: a.comment.clone(),
                    });
                }
            }
        }
        for email in &draft.attendees {
            let trimmed = email.trim();
            if trimmed.is_empty() {
                continue;
            }
            if !merged.iter().any(|m| m.email.eq_ignore_ascii_case(trimmed)) {
                merged.push(ApiAttendee {
                    email: trimmed.to_string(),
                    display_name: None,
                    organizer: false,
                    is_self: false,
                    resource: false,
                    optional: false,
                    response_status: Some("needsAction".to_string()),
                    comment: None,
                });
            }
        }
        for room_email in &draft.rooms {
            let trimmed = room_email.trim();
            if trimmed.is_empty() {
                continue;
            }
            if !merged.iter().any(|m| m.email.eq_ignore_ascii_case(trimmed)) {
                merged.push(ApiAttendee {
                    email: trimmed.to_string(),
                    display_name: None,
                    organizer: false,
                    is_self: false,
                    resource: true,
                    optional: false,
                    response_status: Some("needsAction".to_string()),
                    comment: None,
                });
            }
        }
        body.insert("attendees".into(), serde_json::to_value(merged).unwrap());
    }

    if draft.add_google_meet && existing.is_none_or(|e| !e.has_meet()) {
        body.insert(
            "conferenceData".into(),
            serde_json::json!({
                "createRequest": {
                    "requestId": Uuid::new_v4().to_string(),
                    "conferenceSolutionKey": { "type": "hangoutsMeet" }
                }
            }),
        );
    }

    if draft.use_default_reminder {
        body.insert("reminders".into(), serde_json::json!({ "useDefault": true }));
    } else if let Some(minutes) = draft.reminder_minutes {
        body.insert(
            "reminders".into(),
            serde_json::json!({
                "useDefault": false,
                "overrides": [{ "method": "popup", "minutes": minutes }]
            }),
        );
    } else {
        body.insert(
            "reminders".into(),
            serde_json::json!({ "useDefault": false, "overrides": [] }),
        );
    }

    serde_json::Value::Object(body)
}

/// Returns query parameters for `events.insert` / `events.patch` including `sendUpdates`.
pub fn event_write_query_params(send_updates: SendUpdates) -> [(&'static str, &'static str); 2] {
    [
        ("conferenceDataVersion", "1"),
        ("sendUpdates", send_updates.to_api()),
    ]
}

#[async_trait]
impl CalendarBackend for GoogleCalendarBackend {
    async fn list_calendars(&self) -> Result<Vec<CalendarInfo>> {
        let mut calendars = Vec::new();
        let mut page_token: Option<String> = None;

        loop {
            let url = self.calendar_url(&["users", "me", "calendarList"])?;
            let mut req = self.authed_request(Method::GET, url).await?;
            req = req.query(&[("maxResults", "250")]);
            if let Some(ref tok) = page_token {
                req = req.query(&[("pageToken", tok.as_str())]);
            }
            let resp = req.send().await.context("Failed to list calendars")?;
            if !resp.status().is_success() {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                bail!("Calendar list API error ({status}): {body}");
            }
            let parsed: ApiCalendarListResponse = resp
                .json()
                .await
                .context("Failed to parse calendarList response")?;

            for entry in parsed.items {
                let idx = calendars.len();
                let summary = entry
                    .summary_override
                    .or(entry.summary)
                    .unwrap_or_else(|| entry.id.clone());
                calendars.push(CalendarInfo {
                    id: entry.id,
                    summary,
                    primary: entry.primary,
                    access_role: entry.access_role.unwrap_or_else(|| "reader".to_string()),
                    background_color: entry.background_color,
                    visible: entry.selected,
                    is_extra_user: false,
                    default_reminders: entry
                        .default_reminders
                        .into_iter()
                        .map(|r| Reminder {
                            method: r.method,
                            minutes: r.minutes,
                        })
                        .collect(),
                    color_index: idx,
                });
            }

            page_token = parsed.next_page_token;
            if page_token.is_none() {
                break;
            }
        }
        crate::model::sort_calendars(&mut calendars);
        Ok(calendars)
    }

    async fn fetch_events(
        &self,
        calendar_id: &str,
        calendar_name: &str,
        color_index: usize,
        time_min: DateTime<Utc>,
        time_max: DateTime<Utc>,
    ) -> Result<CalendarEventsPage> {
        let mut events = Vec::new();
        let mut default_reminders = Vec::new();
        let mut page_token: Option<String> = None;

        loop {
            let url = self.calendar_url(&["calendars", calendar_id, "events"])?;
            let mut req = self.authed_request(Method::GET, url).await?;
            let min_str = time_min.to_rfc3339();
            let max_str = time_max.to_rfc3339();
            req = req.query(&[
                ("singleEvents", "true"),
                ("orderBy", "startTime"),
                ("maxResults", "250"),
                ("timeMin", min_str.as_str()),
                ("timeMax", max_str.as_str()),
            ]);
            if let Some(ref tok) = page_token {
                req = req.query(&[("pageToken", tok.as_str())]);
            }
            let resp = req
                .send()
                .await
                .with_context(|| format!("Failed to fetch events for {calendar_id}"))?;
            if !resp.status().is_success() {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                bail!("Events list error for {calendar_id} ({status}): {body}");
            }
            let parsed: ApiEventsListResponse = resp
                .json()
                .await
                .with_context(|| format!("Failed to parse events for {calendar_id}"))?;

            if default_reminders.is_empty() && !parsed.default_reminders.is_empty() {
                default_reminders = parsed
                    .default_reminders
                    .into_iter()
                    .map(|r| Reminder {
                        method: r.method,
                        minutes: r.minutes,
                    })
                    .collect();
            }

            for item in parsed.items {
                if let Some(ev) = convert_api_event(
                    item,
                    calendar_id,
                    calendar_name,
                    color_index,
                    &default_reminders,
                ) {
                    events.push(ev);
                }
            }

            page_token = parsed.next_page_token;
            if page_token.is_none() {
                break;
            }
        }

        Ok(CalendarEventsPage {
            events,
            default_reminders,
        })
    }

    async fn get_event(
        &self,
        calendar_id: &str,
        calendar_name: &str,
        color_index: usize,
        event_id: &str,
    ) -> Result<CalendarEvent> {
        let url = self.calendar_url(&["calendars", calendar_id, "events", event_id])?;
        let resp = self
            .authed_request(Method::GET, url)
            .await?
            .send()
            .await
            .context("Failed to fetch event")?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            bail!("Event fetch error ({status}): {body}");
        }
        let parsed: ApiEvent = resp.json().await.context("Failed to parse event")?;
        convert_api_event(parsed, calendar_id, calendar_name, color_index, &[])
            .ok_or_else(|| anyhow::anyhow!("Event is cancelled or missing start time"))
    }

    async fn create_event(
        &self,
        calendar_id: &str,
        calendar_name: &str,
        color_index: usize,
        draft: &EventDraft,
    ) -> Result<CalendarEvent> {
        let url = self.calendar_url(&["calendars", calendar_id, "events"])?;
        let payload = build_draft_body(draft, None);
        let resp = self
            .authed_request(Method::POST, url)
            .await?
            .query(&event_write_query_params(draft.send_updates))
            .json(&payload)
            .send()
            .await
            .context("Failed to create event")?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            bail!("Create event error ({status}): {body}");
        }
        let parsed: ApiEvent = resp.json().await.context("Failed to parse created event")?;
        convert_api_event(parsed, calendar_id, calendar_name, color_index, &[])
            .ok_or_else(|| anyhow::anyhow!("Created event response missing start time"))
    }

    async fn update_event(
        &self,
        calendar_id: &str,
        calendar_name: &str,
        color_index: usize,
        event_id: &str,
        draft: &EventDraft,
        existing: &CalendarEvent,
    ) -> Result<CalendarEvent> {
        let url = self.calendar_url(&["calendars", calendar_id, "events", event_id])?;
        let payload = build_draft_body(draft, Some(existing));
        let resp = self
            .authed_request(Method::PATCH, url)
            .await?
            .query(&event_write_query_params(draft.send_updates))
            .json(&payload)
            .send()
            .await
            .context("Failed to update event")?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            bail!("Update event error ({status}): {body}");
        }
        let parsed: ApiEvent = resp.json().await.context("Failed to parse updated event")?;
        convert_api_event(parsed, calendar_id, calendar_name, color_index, &[])
            .ok_or_else(|| anyhow::anyhow!("Updated event response missing start time"))
    }

    async fn delete_event(&self, calendar_id: &str, event_id: &str) -> Result<()> {
        let url = self.calendar_url(&["calendars", calendar_id, "events", event_id])?;
        let resp = self
            .authed_request(Method::DELETE, url)
            .await?
            .send()
            .await
            .context("Failed to delete event")?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            bail!("Delete event error ({status}): {body}");
        }
        Ok(())
    }

    async fn rsvp_event(
        &self,
        calendar_id: &str,
        calendar_name: &str,
        color_index: usize,
        event_id: &str,
        existing: &CalendarEvent,
        status: ResponseStatus,
    ) -> Result<CalendarEvent> {
        if !existing.can_rsvp() {
            if existing.is_self_organizer() {
                bail!("RSVP is not available for events you organize.");
            }
            bail!("You are not listed as an attendee on this event.");
        }
        let attendees = build_rsvp_attendees_payload(&existing.attendees, status);
        let url = self.calendar_url(&["calendars", calendar_id, "events", event_id])?;
        let payload = serde_json::json!({ "attendees": attendees });
        let resp = self
            .authed_request(Method::PATCH, url)
            .await?
            .json(&payload)
            .send()
            .await
            .context("Failed to send RSVP update")?;
        if !resp.status().is_success() {
            let status_code = resp.status();
            let body = resp.text().await.unwrap_or_default();
            bail!("RSVP error ({status_code}): {body}");
        }
        let parsed: ApiEvent = resp.json().await.context("Failed to parse RSVP response")?;
        convert_api_event(parsed, calendar_id, calendar_name, color_index, &[])
            .ok_or_else(|| anyhow::anyhow!("RSVP response missing start time"))
    }

    async fn get_meet_smart_notes(&self, meeting_code: &str) -> Result<GeminiNotesState> {
        let url = self.meet_url(&["spaces", meeting_code])?;
        let resp = self
            .authed_request(Method::GET, url)
            .await?
            .send()
            .await
            .context("Failed to query Google Meet space")?;
        match resp.status() {
            s if s.is_success() => {
                let space: ApiMeetSpace = resp
                    .json()
                    .await
                    .context("Failed to parse Meet space response")?;
                let setting = space
                    .config
                    .and_then(|c| c.artifact_config)
                    .and_then(|a| a.smart_notes_config)
                    .and_then(|s| s.auto_smart_notes_generation);
                Ok(match setting.as_deref() {
                    Some("ON") => GeminiNotesState::On,
                    Some("OFF") => GeminiNotesState::Off,
                    _ => GeminiNotesState::Off,
                })
            }
            StatusCode::FORBIDDEN => Ok(GeminiNotesState::Unavailable(
                "No Meet API permission (organizer/host or meetings.space scope required)".into(),
            )),
            StatusCode::NOT_FOUND => Ok(GeminiNotesState::Unavailable(
                "Meet space not accessible via Meet API".into(),
            )),
            other => {
                let body = resp.text().await.unwrap_or_default();
                Ok(GeminiNotesState::Unavailable(format!(
                    "Meet API {other}: {body}"
                )))
            }
        }
    }

    async fn set_meet_smart_notes(
        &self,
        meeting_code: &str,
        enabled: bool,
    ) -> Result<GeminiNotesState> {
        let url = self.meet_url(&["spaces", meeting_code])?;
        let value = if enabled { "ON" } else { "OFF" };
        let payload = serde_json::json!({
            "config": {
                "artifactConfig": {
                    "smartNotesConfig": {
                        "autoSmartNotesGeneration": value
                    }
                }
            }
        });
        let resp = self
            .authed_request(Method::PATCH, url)
            .await?
            .query(&[(
                "updateMask",
                "config.artifactConfig.smartNotesConfig.autoSmartNotesGeneration",
            )])
            .json(&payload)
            .send()
            .await
            .context("Failed to update Gemini meeting notes setting")?;
        match resp.status() {
            s if s.is_success() => Ok(if enabled {
                GeminiNotesState::On
            } else {
                GeminiNotesState::Off
            }),
            StatusCode::FORBIDDEN => Ok(GeminiNotesState::Unavailable(
                "Permission denied (host/organizer & Meet API scope required)".into(),
            )),
            StatusCode::NOT_FOUND => Ok(GeminiNotesState::Unavailable(
                "Meet space not found".into(),
            )),
            other => {
                let body = resp.text().await.unwrap_or_default();
                bail!("Meet API error ({other}): {body}");
            }
        }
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
        let is_patch = existing_event_id.is_some();
        let payload = build_working_location_payload(date, &kind, is_patch);
        let (method, url) = match existing_event_id {
            Some(eid) => (
                Method::PATCH,
                self.calendar_url(&["calendars", calendar_id, "events", eid])?,
            ),
            None => (
                Method::POST,
                self.calendar_url(&["calendars", calendar_id, "events"])?,
            ),
        };
        let resp = self
            .authed_request(method, url)
            .await?
            .json(&payload)
            .send()
            .await
            .context("Failed to update working location")?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            bail!("Working location API error ({status}): {body}");
        }
        let parsed: ApiEvent = resp
            .json()
            .await
            .context("Failed to parse working location response")?;
        convert_api_event(parsed, calendar_id, calendar_name, color_index, &[])
            .ok_or_else(|| anyhow::anyhow!("Working location response missing start date"))
    }

    async fn search_people(&self, query: &str) -> Result<Vec<ContactCandidate>> {
        if !self.enable_people_api && !self.enable_directory_api {
            return Ok(Vec::new());
        }
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let Ok(token) = self.oauth.valid_access_token().await else {
            return Ok(Vec::new());
        };
        let (directory, contacts, other) = tokio::join!(
            async {
                if self.enable_directory_api {
                    self.fetch_directory_people(&token, q).await
                } else {
                    Vec::new()
                }
            },
            async {
                if self.enable_people_api {
                    self.fetch_contacts_endpoint(&token, "people:searchContacts", q)
                        .await
                } else {
                    Vec::new()
                }
            },
            async {
                if self.enable_people_api {
                    self.fetch_contacts_endpoint(&token, "otherContacts:search", q)
                        .await
                } else {
                    Vec::new()
                }
            },
        );

        let mut dedup: std::collections::HashMap<String, ContactCandidate> =
            std::collections::HashMap::new();
        for cand in directory.into_iter().chain(contacts).chain(other) {
            let key = cand.email.trim().to_lowercase();
            if key.is_empty() {
                continue;
            }
            match dedup.get_mut(&key) {
                Some(existing) => {
                    if existing.display_name.is_none() && cand.display_name.is_some() {
                        existing.display_name = cand.display_name;
                    }
                    if cand.source < existing.source {
                        existing.source = cand.source;
                    }
                }
                None => {
                    dedup.insert(key, cand);
                }
            }
        }
        Ok(dedup.into_values().collect())
    }

    fn is_demo(&self) -> bool {
        false
    }

    async fn query_free_busy(
        &self,
        time_min: DateTime<Utc>,
        time_max: DateTime<Utc>,
        calendar_ids: &[String],
    ) -> Result<HashMap<String, RoomAvailability>> {
        if calendar_ids.is_empty() || time_max <= time_min {
            return Ok(HashMap::new());
        }
        let mut seen = HashSet::new();
        let mut unique_ids = Vec::new();
        for id in calendar_ids {
            let trimmed = id.trim();
            if trimmed.is_empty() {
                continue;
            }
            if seen.insert(trimmed.to_lowercase()) {
                unique_ids.push(trimmed.to_string());
            }
        }
        if unique_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let time_min_str = time_min.to_rfc3339();
        let time_max_str = time_max.to_rfc3339();
        let mut combined = HashMap::new();
        for chunk in unique_ids.chunks(50) {
            let items: Vec<serde_json::Value> = chunk
                .iter()
                .map(|id| serde_json::json!({ "id": id }))
                .collect();
            let url = self.calendar_url(&["freeBusy"])?;
            let payload = serde_json::json!({
                "timeMin": time_min_str,
                "timeMax": time_max_str,
                "calendarExpansionMax": 50,
                "items": items,
            });
            let resp = self
                .authed_request(Method::POST, url)
                .await?
                .json(&payload)
                .send()
                .await
                .context("Failed to query Google Calendar freeBusy")?;
            if !resp.status().is_success() {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                bail!("freeBusy API error ({status}): {body}");
            }
            let json: serde_json::Value = resp
                .json()
                .await
                .context("Failed to parse freeBusy response")?;
            combined.extend(parse_free_busy_response(&json));
        }
        Ok(combined)
    }
}

#[derive(Debug, Deserialize)]
struct ApiFreeBusyResponse {
    #[serde(default)]
    calendars: HashMap<String, ApiFreeBusyCalendar>,
}

#[derive(Debug, Deserialize)]
struct ApiFreeBusyCalendar {
    #[serde(default)]
    busy: Vec<ApiFreeBusyInterval>,
    #[serde(default)]
    errors: Vec<ApiFreeBusyError>,
}

#[derive(Debug, Deserialize)]
struct ApiFreeBusyInterval {
    #[allow(dead_code)]
    #[serde(default)]
    start: Option<String>,
    #[allow(dead_code)]
    #[serde(default)]
    end: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ApiFreeBusyError {
    #[allow(dead_code)]
    #[serde(default)]
    domain: Option<String>,
    #[allow(dead_code)]
    #[serde(default)]
    reason: Option<String>,
}

pub fn parse_free_busy_response(resp: &serde_json::Value) -> HashMap<String, RoomAvailability> {
    let Ok(parsed) = serde_json::from_value::<ApiFreeBusyResponse>(resp.clone()) else {
        return HashMap::new();
    };
    parsed
        .calendars
        .into_iter()
        .map(|(id, cal)| {
            let status = if !cal.errors.is_empty() {
                RoomAvailability::Unknown
            } else if !cal.busy.is_empty() {
                RoomAvailability::Busy
            } else {
                RoomAvailability::Free
            };
            (id.to_lowercase(), status)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rsvp_payload_preserves_all_attendees_and_room_resources() {
        let existing = vec![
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
                email: "me@example.com".into(),
                display_name: Some("山田太郎".into()),
                organizer: false,
                is_self: true,
                resource: false,
                optional: false,
                response_status: ResponseStatus::NeedsAction,
                comment: Some("Office".into()),
            },
            Attendee {
                email: "room-huddle1@resource.calendar.google.com".into(),
                display_name: Some("会議室A-Huddle (12人)".into()),
                organizer: false,
                is_self: false,
                resource: true,
                optional: false,
                response_status: ResponseStatus::Accepted,
                comment: None,
            },
        ];

        let payload = build_rsvp_attendees_payload(&existing, ResponseStatus::Tentative);
        assert_eq!(payload.len(), 3);
        assert_eq!(payload[0].email, "ito@example.com");
        assert_eq!(payload[0].response_status.as_deref(), Some("accepted"));
        assert_eq!(payload[1].email, "me@example.com");
        assert_eq!(payload[1].response_status.as_deref(), Some("tentative"));
        assert_eq!(payload[1].comment.as_deref(), Some("Office"));
        assert!(payload[2].resource);
        assert_eq!(payload[2].response_status.as_deref(), Some("accepted"));
    }

    #[test]
    fn parse_free_busy_response_classifies_free_busy_and_errors() {
        let json = serde_json::json!({
            "calendars": {
                "FreeRoom@resource.calendar.google.com": { "busy": [] },
                "BusyRoom@resource.calendar.google.com": {
                    "busy": [{ "start": "2026-12-23T03:00:00Z", "end": "2026-12-23T04:00:00Z" }]
                },
                "ErrRoom@resource.calendar.google.com": {
                    "busy": [{ "start": "2026-12-23T03:00:00Z", "end": "2026-12-23T04:00:00Z" }],
                    "errors": [{ "domain": "global", "reason": "notFound" }]
                }
            }
        });
        let parsed = parse_free_busy_response(&json);
        assert_eq!(
            parsed.get("freeroom@resource.calendar.google.com"),
            Some(&RoomAvailability::Free)
        );
        assert_eq!(
            parsed.get("busyroom@resource.calendar.google.com"),
            Some(&RoomAvailability::Busy)
        );
        assert_eq!(
            parsed.get("errroom@resource.calendar.google.com"),
            Some(&RoomAvailability::Unknown)
        );
    }

    #[test]
    fn build_draft_body_handles_rooms_separately_from_guests() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
        let existing = CalendarEvent {
            id: "ev-1".into(),
            calendar_id: "primary".into(),
            calendar_name: "Primary".into(),
            calendar_color_index: 0,
            summary: "Old".into(),
            description: None,
            location: None,
            start: EventTime::AllDay(day),
            end: EventTime::AllDay(day.succ_opt().unwrap()),
            html_link: None,
            color_id: None,
            creator: None,
            organizer: None,
            updated: None,
            attendees: vec![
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
                Attendee {
                    email: "old-room@resource.calendar.google.com".into(),
                    display_name: Some("Old Room".into()),
                    organizer: false,
                    is_self: false,
                    resource: true,
                    optional: false,
                    response_status: ResponseStatus::Accepted,
                    comment: None,
                },
                Attendee {
                    email: "kept-room@resource.calendar.google.com".into(),
                    display_name: Some("Kept Room".into()),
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
            resolved_reminders: vec![],
            recurrence: vec![],
            recurring_event_id: None,
            event_type: EventType::Default,
            working_location: None,
        };

        let draft = EventDraft {
            calendar_id: "primary".into(),
            summary: "New".into(),
            start: EventTime::AllDay(day),
            end: EventTime::AllDay(day.succ_opt().unwrap()),
            location: Some("HQ".into()),
            description: None,
            attendees: vec!["bob@example.com".into()],
            rooms: vec![
                "KEPT-ROOM@resource.calendar.google.com".into(),
                "new-room@resource.calendar.google.com".into(),
            ],
            add_google_meet: false,
            use_default_reminder: true,
            reminder_minutes: None,
            send_updates: SendUpdates::None,
        };

        let body = build_draft_body(&draft, Some(&existing));
        let attendees = body["attendees"].as_array().unwrap();
        let emails: Vec<&str> = attendees
            .iter()
            .map(|a| a["email"].as_str().unwrap())
            .collect();
        assert_eq!(
            emails,
            vec![
                "kept-room@resource.calendar.google.com",
                "bob@example.com",
                "new-room@resource.calendar.google.com",
            ]
        );
        assert_eq!(attendees[0]["resource"], true);
        assert_eq!(attendees[0]["displayName"], "Kept Room");
        assert_eq!(attendees[0]["responseStatus"], "accepted");
        assert_eq!(attendees[1]["resource"], false);
        assert_eq!(attendees[2]["resource"], true);
        assert_eq!(attendees[2]["responseStatus"], "needsAction");
    }

    #[test]
    fn parses_working_location_event_types() {
        let home_json = serde_json::json!({
            "id": "wl-home",
            "summary": "Home",
            "start": { "date": "2026-12-22" },
            "end": { "date": "2026-12-23" },
            "eventType": "workingLocation",
            "workingLocationProperties": {
                "type": "homeOffice",
                "homeOffice": {}
            }
        });
        let api_home: ApiEvent = serde_json::from_value(home_json).unwrap();
        let ev_home = convert_api_event(api_home, "primary", "Primary", 0, &[]).unwrap();
        assert!(ev_home.is_working_location());
        assert_eq!(
            ev_home.working_location_badge(),
            Some(("⌂", "Home".to_string()))
        );

        let office_json = serde_json::json!({
            "id": "wl-office",
            "start": { "date": "2026-12-23" },
            "end": { "date": "2026-12-24" },
            "eventType": "workingLocation",
            "workingLocationProperties": {
                "type": "officeLocation",
                "officeLocation": { "buildingId": "bldg-1", "label": "Tokyo HQ" }
            }
        });
        let api_office: ApiEvent = serde_json::from_value(office_json).unwrap();
        let ev_office = convert_api_event(api_office, "primary", "Primary", 0, &[]).unwrap();
        assert_eq!(
            ev_office.working_location_badge(),
            Some(("⌷", "Tokyo HQ".to_string()))
        );

        let office_plain_json = serde_json::json!({
            "id": "wl-office-plain",
            "start": { "date": "2026-12-24" },
            "end": { "date": "2026-12-25" },
            "eventType": "workingLocation",
            "workingLocationProperties": {
                "type": "officeLocation",
                "officeLocation": {}
            }
        });
        let api_plain: ApiEvent = serde_json::from_value(office_plain_json).unwrap();
        let ev_plain = convert_api_event(api_plain, "primary", "Primary", 0, &[]).unwrap();
        assert_eq!(
            ev_plain.working_location_badge(),
            Some(("⌷", "Office".to_string()))
        );

        let custom_json = serde_json::json!({
            "id": "wl-custom",
            "start": { "date": "2026-12-25" },
            "end": { "date": "2026-12-26" },
            "eventType": "workingLocation",
            "workingLocationProperties": {
                "type": "customLocation",
                "customLocation": { "label": "Shibuya Lab" }
            }
        });
        let api_custom: ApiEvent = serde_json::from_value(custom_json).unwrap();
        let ev_custom = convert_api_event(api_custom, "primary", "Primary", 0, &[]).unwrap();
        assert_eq!(
            ev_custom.working_location_badge(),
            Some(("⌖", "Shibuya Lab".to_string()))
        );

        let regular_json = serde_json::json!({
            "id": "ev-regular",
            "summary": "Sync",
            "start": { "date": "2026-12-22" },
            "end": { "date": "2026-12-23" }
        });
        let api_reg: ApiEvent = serde_json::from_value(regular_json).unwrap();
        let ev_reg = convert_api_event(api_reg, "primary", "Primary", 0, &[]).unwrap();
        assert!(!ev_reg.is_working_location());
        assert_eq!(ev_reg.event_type, EventType::Default);
        assert_eq!(ev_reg.working_location_badge(), None);
    }

    #[test]
    fn builds_compliant_working_location_payloads() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();

        let home_post =
            build_working_location_payload(date, &WorkingLocationKind::HomeOffice, false);
        assert_eq!(home_post["eventType"], "workingLocation");
        assert_eq!(home_post["visibility"], "public");
        assert_eq!(home_post["transparency"], "transparent");
        assert_eq!(home_post["start"]["date"], "2026-12-23");
        assert_eq!(home_post["end"]["date"], "2026-12-24");
        assert_eq!(home_post["workingLocationProperties"]["type"], "homeOffice");
        assert!(home_post["workingLocationProperties"]["homeOffice"].is_object());
        assert!(home_post["workingLocationProperties"].get("officeLocation").is_none());

        let office_patch = build_working_location_payload(
            date,
            &WorkingLocationKind::OfficeLocation {
                label: Some("Tokyo HQ".into()),
            },
            true,
        );
        assert_eq!(
            office_patch["workingLocationProperties"]["type"],
            "officeLocation"
        );
        assert_eq!(
            office_patch["workingLocationProperties"]["officeLocation"]["label"],
            "Tokyo HQ"
        );
        assert!(office_patch["workingLocationProperties"]["homeOffice"].is_null());
        assert!(office_patch["workingLocationProperties"]["customLocation"].is_null());

        let custom_patch = build_working_location_payload(
            date,
            &WorkingLocationKind::CustomLocation {
                label: Some("Shibuya".into()),
            },
            true,
        );
        assert_eq!(
            custom_patch["workingLocationProperties"]["type"],
            "customLocation"
        );
        assert_eq!(
            custom_patch["workingLocationProperties"]["customLocation"]["label"],
            "Shibuya"
        );
        assert!(custom_patch["workingLocationProperties"]["homeOffice"].is_null());
        assert!(custom_patch["workingLocationProperties"]["officeLocation"].is_null());
    }

    #[test]
    fn parses_people_api_directory_and_contacts_responses() {
        let dir_json = r#"{
            "people": [
                {
                    "names": [{ "displayName": "佐藤健太" }],
                    "emailAddresses": [{ "value": "sato@example.com" }]
                },
                {
                    "names": [],
                    "emailAddresses": [{ "value": "  alias@example.com  " }, { "value": "" }]
                }
            ]
        }"#;
        let dir = parse_directory_people_response(dir_json).unwrap();
        assert_eq!(dir.len(), 2);
        assert_eq!(dir[0].email, "sato@example.com");
        assert_eq!(dir[0].display_name.as_deref(), Some("佐藤健太"));
        assert_eq!(dir[0].source, ContactSource::Directory);
        assert_eq!(dir[1].email, "alias@example.com");
        assert_eq!(dir[1].display_name, None);

        let contacts_json = r#"{
            "results": [
                {
                    "person": {
                        "names": [{ "displayName": "田中一郎" }],
                        "emailAddresses": [{ "value": "tanaka@example.com" }]
                    }
                },
                {}
            ]
        }"#;
        let contacts = parse_search_contacts_response(contacts_json).unwrap();
        assert_eq!(contacts.len(), 1);
        assert_eq!(contacts[0].email, "tanaka@example.com");
        assert_eq!(contacts[0].display_name.as_deref(), Some("田中一郎"));
        assert_eq!(contacts[0].source, ContactSource::Contacts);
    }

    #[test]
    fn event_write_query_params_include_send_updates() {
        assert_eq!(
            event_write_query_params(SendUpdates::All),
            [("conferenceDataVersion", "1"), ("sendUpdates", "all")]
        );
        assert_eq!(
            event_write_query_params(SendUpdates::ExternalOnly),
            [
                ("conferenceDataVersion", "1"),
                ("sendUpdates", "externalOnly")
            ]
        );
        assert_eq!(
            event_write_query_params(SendUpdates::None),
            [("conferenceDataVersion", "1"), ("sendUpdates", "none")]
        );
    }
}
