pub mod demo;
pub mod google;
pub mod oauth;

use anyhow::Result;
use async_trait::async_trait;
use chrono::{DateTime, Utc};

use crate::model::{
    CalendarEvent, CalendarInfo, ContactCandidate, EventDraft, GeminiNotesState, Reminder,
    ResponseStatus, WorkingLocationKind,
};

#[derive(Debug, Clone)]
pub struct CalendarEventsPage {
    pub events: Vec<CalendarEvent>,
    pub default_reminders: Vec<Reminder>,
}

#[async_trait]
pub trait CalendarBackend: Send + Sync {
    async fn list_calendars(&self) -> Result<Vec<CalendarInfo>>;
    async fn fetch_events(
        &self,
        calendar_id: &str,
        calendar_name: &str,
        color_index: usize,
        time_min: DateTime<Utc>,
        time_max: DateTime<Utc>,
    ) -> Result<CalendarEventsPage>;
    async fn get_event(
        &self,
        calendar_id: &str,
        calendar_name: &str,
        color_index: usize,
        event_id: &str,
    ) -> Result<CalendarEvent>;
    async fn create_event(
        &self,
        calendar_id: &str,
        calendar_name: &str,
        color_index: usize,
        draft: &EventDraft,
    ) -> Result<CalendarEvent>;
    async fn update_event(
        &self,
        calendar_id: &str,
        calendar_name: &str,
        color_index: usize,
        event_id: &str,
        draft: &EventDraft,
        existing: &CalendarEvent,
    ) -> Result<CalendarEvent>;
    async fn delete_event(&self, calendar_id: &str, event_id: &str) -> Result<()>;
    async fn rsvp_event(
        &self,
        calendar_id: &str,
        calendar_name: &str,
        color_index: usize,
        event_id: &str,
        existing: &CalendarEvent,
        status: ResponseStatus,
    ) -> Result<CalendarEvent>;
    async fn get_meet_smart_notes(&self, meeting_code: &str) -> Result<GeminiNotesState>;
    async fn set_meet_smart_notes(
        &self,
        meeting_code: &str,
        enabled: bool,
    ) -> Result<GeminiNotesState>;
    async fn set_working_location(
        &self,
        calendar_id: &str,
        calendar_name: &str,
        color_index: usize,
        date: chrono::NaiveDate,
        existing_event_id: Option<&str>,
        kind: WorkingLocationKind,
    ) -> Result<CalendarEvent>;
    async fn search_people(&self, query: &str) -> Result<Vec<ContactCandidate>>;
    async fn query_free_busy(
        &self,
        time_min: DateTime<Utc>,
        time_max: DateTime<Utc>,
        calendar_ids: &[String],
    ) -> Result<std::collections::HashMap<String, crate::model::RoomAvailability>>;
    fn is_demo(&self) -> bool;
}
