use chrono::{Datelike, Duration, NaiveDate, Timelike};

use crate::config::WeekStart;
use crate::model::{CalendarEvent, EventTime};

/// Returns 5 or 6 rows of 7 dates covering the entire month grid aligned to `week_start`.
pub fn month_grid_dates(year: i32, month: u32, week_start: WeekStart) -> Vec<Vec<NaiveDate>> {
    let first = NaiveDate::from_ymd_opt(year, month, 1).expect("valid year/month");
    let offset = match week_start {
        WeekStart::Monday => first.weekday().num_days_from_monday() as i64,
        WeekStart::Sunday => first.weekday().num_days_from_sunday() as i64,
    };
    let grid_start = first - Duration::days(offset);

    let last_day = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1).unwrap() - Duration::days(1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1).unwrap() - Duration::days(1)
    };
    let total_days = (last_day - grid_start).num_days() + 1;
    let rows = ((total_days as f64) / 7.0).ceil() as usize;
    let rows = rows.clamp(5, 6);

    (0..rows)
        .map(|r| {
            (0..7)
                .map(|c| grid_start + Duration::days((r * 7 + c) as i64))
                .collect()
        })
        .collect()
}

/// Returns the 7 dates belonging to the week containing `selected`, aligned to `week_start`.
pub fn week_dates(selected: NaiveDate, week_start: WeekStart) -> [NaiveDate; 7] {
    let offset = match week_start {
        WeekStart::Monday => selected.weekday().num_days_from_monday() as i64,
        WeekStart::Sunday => selected.weekday().num_days_from_sunday() as i64,
    };
    let start = selected - Duration::days(offset);
    std::array::from_fn(|i| start + Duration::days(i as i64))
}

pub fn weekday_headers(week_start: WeekStart) -> [&'static str; 7] {
    match week_start {
        WeekStart::Monday => ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
        WeekStart::Sunday => ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
    }
}

/// Determines whether an event occurs on `date`.
/// Properly handles Google Calendar's exclusive end date for all-day events
/// (e.g., `start.date = 2026-12-23`, `end.date = 2026-12-24` occurs only on Dec 23).
pub fn event_occurs_on_date(event: &CalendarEvent, date: NaiveDate) -> bool {
    match (&event.start, &event.end) {
        (EventTime::AllDay(s), EventTime::AllDay(e)) => {
            if *e <= *s {
                date == *s
            } else {
                date >= *s && date < *e
            }
        }
        (EventTime::DateTime(s), EventTime::DateTime(e)) => {
            let sd = s.date_naive();
            let ed = e.date_naive();
            if date < sd || date > ed {
                return false;
            }
            // If an event ends at exact 00:00 of the next day, do not spill into that day.
            if date == ed && ed > sd && e.hour() == 0 && e.minute() == 0 && e.second() == 0 {
                return false;
            }
            true
        }
        (s, e) => {
            let sd = s.date();
            let ed = e.date();
            date >= sd && date <= ed
        }
    }
}

/// Returns the clamped `(start_minute, end_minute)` within `0..=1440` for a timed event on `date`.
pub fn event_minute_span_on_date(event: &CalendarEvent, date: NaiveDate) -> (u16, u16) {
    match (&event.start, &event.end) {
        (EventTime::DateTime(s), EventTime::DateTime(e)) => {
            let sd = s.date_naive();
            let ed = e.date_naive();
            let start_min = if sd < date {
                0
            } else {
                (s.hour() * 60 + s.minute()) as u16
            };
            let end_min = if ed > date {
                1440
            } else {
                let raw = (e.hour() * 60 + e.minute()) as u16;
                if raw == 0 && ed > sd { 1440 } else { raw }
            };
            let end_min = end_min.max(start_min.saturating_add(15)).min(1440);
            (start_min.min(1425), end_min)
        }
        _ => (0, 1440),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeGridMetrics {
    pub rows_per_hour: u16,
    pub effective_scroll_hour: u8,
    pub visible_start_min: u32,
    pub visible_end_min: u32,
    pub minutes_per_row: f32,
}

/// Computes time-grid scaling and scroll bounds for a strictly fixed `rows_per_hour`.
/// Clamps `effective_scroll_hour` so the bottom rests flush at 24:00 whenever
/// `grid_height <= 24 * rows_per_hour`.
pub fn compute_time_grid_metrics(
    grid_height: u16,
    requested_scroll_hour: u8,
    fixed_rows_per_hour: u16,
) -> TimeGridMetrics {
    let rows_per_hour = fixed_rows_per_hour.max(1);
    let total_day_rows = 24u16.saturating_mul(rows_per_hour);
    let max_scroll_hour = ((total_day_rows.saturating_sub(grid_height)) / rows_per_hour).min(23) as u8;
    let effective_scroll_hour = requested_scroll_hour.min(max_scroll_hour);
    let visible_start_min = (effective_scroll_hour as u32) * 60;
    let minutes_per_row = 60.0 / (rows_per_hour as f32);
    let visible_end_min = (visible_start_min as f32 + (grid_height as f32) * minutes_per_row)
        .round()
        .min(1440.0) as u32;
    TimeGridMetrics {
        rows_per_hour,
        effective_scroll_hour,
        visible_start_min,
        visible_end_min,
        minutes_per_row,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PositionedEvent {
    pub index: usize,
    pub start_min: u16,
    pub end_min: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackedEvent {
    pub index: usize,
    pub start_min: u16,
    pub end_min: u16,
    pub col_index: usize,
    pub col_count: usize,
}

/// Sweep-line interval partitioning assigning non-overlapping sub-columns `(col_index, col_count)`
/// for each connected cluster of overlapping events.
pub fn pack_overlapping_events(events: &[PositionedEvent]) -> Vec<PackedEvent> {
    if events.is_empty() {
        return Vec::new();
    }

    let mut sorted = events.to_vec();
    sorted.sort_by_key(|e| (e.start_min, std::cmp::Reverse(e.end_min), e.index));

    let mut result = Vec::with_capacity(sorted.len());
    let mut cluster: Vec<(PositionedEvent, usize)> = Vec::new();
    let mut col_ends: Vec<u16> = Vec::new();
    let mut cluster_end: u16 = 0;

    let flush_cluster =
        |cluster: &mut Vec<(PositionedEvent, usize)>, col_ends: &mut Vec<u16>, out: &mut Vec<PackedEvent>| {
            if cluster.is_empty() {
                return;
            }
            let total_cols = col_ends.len().max(1);
            for (ev, col_idx) in cluster.drain(..) {
                out.push(PackedEvent {
                    index: ev.index,
                    start_min: ev.start_min,
                    end_min: ev.end_min,
                    col_index: col_idx,
                    col_count: total_cols,
                });
            }
            col_ends.clear();
        };

    for ev in sorted {
        let ev_end = ev.end_min.max(ev.start_min.saturating_add(15));
        if !cluster.is_empty() && ev.start_min >= cluster_end {
            flush_cluster(&mut cluster, &mut col_ends, &mut result);
        }

        let assigned_col = col_ends
            .iter()
            .position(|&end| end <= ev.start_min)
            .unwrap_or_else(|| {
                col_ends.push(0);
                col_ends.len() - 1
            });
        col_ends[assigned_col] = ev_end;
        if cluster.is_empty() {
            cluster_end = ev_end;
        } else {
            cluster_end = cluster_end.max(ev_end);
        }
        cluster.push((
            PositionedEvent {
                index: ev.index,
                start_min: ev.start_min,
                end_min: ev_end,
            },
            assigned_col,
        ));
    }
    flush_cluster(&mut cluster, &mut col_ends, &mut result);

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Local, TimeZone};

    fn make_timed_event(
        sd: NaiveDate,
        sh: u32,
        sm: u32,
        ed: NaiveDate,
        eh: u32,
        em: u32,
    ) -> CalendarEvent {
        let start = Local
            .from_local_datetime(&sd.and_hms_opt(sh, sm, 0).unwrap())
            .unwrap();
        let end = Local
            .from_local_datetime(&ed.and_hms_opt(eh, em, 0).unwrap())
            .unwrap();
        CalendarEvent {
            id: "t".into(),
            calendar_id: "primary".into(),
            calendar_name: "Primary".into(),
            calendar_color_index: 0,
            summary: "Test".into(),
            description: None,
            location: None,
            start: EventTime::DateTime(start),
            end: EventTime::DateTime(end),
            html_link: None,
            color_id: None,
            creator: None,
            organizer: None,
            updated: None,
            attendees: vec![],
            conference: None,
            reminders_use_default: true,
            reminders_overrides: vec![],
            resolved_reminders: vec![],
            recurrence: vec![],
            recurring_event_id: None,
            event_type: crate::model::EventType::Default,
            working_location: None,
        }
    }

    #[test]
    fn month_grid_aligns_monday_and_sunday() {
        // Dec 2026 starts on Tuesday (Dec 1, 2026)
        let mon_grid = month_grid_dates(2026, 12, WeekStart::Monday);
        assert_eq!(mon_grid.len(), 5);
        assert_eq!(mon_grid[0][0], NaiveDate::from_ymd_opt(2026, 11, 30).unwrap());
        assert_eq!(mon_grid[0][1], NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());

        let sun_grid = month_grid_dates(2026, 12, WeekStart::Sunday);
        assert_eq!(sun_grid.len(), 5);
        assert_eq!(sun_grid[0][0], NaiveDate::from_ymd_opt(2026, 11, 29).unwrap());
        assert_eq!(sun_grid[0][2], NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());
    }

    #[test]
    fn all_day_uses_exclusive_end_date() {
        let mut ev = make_timed_event(
            NaiveDate::from_ymd_opt(2026, 12, 23).unwrap(),
            0,
            0,
            NaiveDate::from_ymd_opt(2026, 12, 24).unwrap(),
            0,
            0,
        );
        ev.start = EventTime::AllDay(NaiveDate::from_ymd_opt(2026, 12, 23).unwrap());
        ev.end = EventTime::AllDay(NaiveDate::from_ymd_opt(2026, 12, 24).unwrap());
        assert!(!event_occurs_on_date(
            &ev,
            NaiveDate::from_ymd_opt(2026, 12, 22).unwrap()
        ));
        assert!(event_occurs_on_date(
            &ev,
            NaiveDate::from_ymd_opt(2026, 12, 23).unwrap()
        ));
        assert!(!event_occurs_on_date(
            &ev,
            NaiveDate::from_ymd_opt(2026, 12, 24).unwrap()
        ));
    }

    #[test]
    fn midnight_crossing_event_clamps_per_day() {
        let d1 = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        let d2 = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
        let ev = make_timed_event(d1, 23, 0, d2, 1, 30);
        assert!(event_occurs_on_date(&ev, d1));
        assert!(event_occurs_on_date(&ev, d2));
        assert_eq!(event_minute_span_on_date(&ev, d1), (23 * 60, 1440));
        assert_eq!(event_minute_span_on_date(&ev, d2), (0, 90));

        // Ending exactly at 00:00 does not spill into next day.
        let ev_exact = make_timed_event(d1, 22, 0, d2, 0, 0);
        assert!(event_occurs_on_date(&ev_exact, d1));
        assert!(!event_occurs_on_date(&ev_exact, d2));
    }

    #[test]
    fn packs_overlapping_events_into_sub_columns() {
        let items = vec![
            PositionedEvent {
                index: 0,
                start_min: 900,
                end_min: 990,
            }, // 15:00-16:30
            PositionedEvent {
                index: 1,
                start_min: 900,
                end_min: 960,
            }, // 15:00-16:00
            PositionedEvent {
                index: 2,
                start_min: 930,
                end_min: 1020,
            }, // 15:30-17:00
            PositionedEvent {
                index: 3,
                start_min: 960,
                end_min: 1020,
            }, // 16:00-17:00 (reuses col 1!)
            PositionedEvent {
                index: 4,
                start_min: 600,
                end_min: 660,
            }, // 10:00-11:00 (separate cluster)
        ];
        let packed = pack_overlapping_events(&items);
        let by_idx = |i: usize| packed.iter().find(|p| p.index == i).unwrap();

        assert_eq!(by_idx(4).col_count, 1);
        assert_eq!(by_idx(4).col_index, 0);

        assert_eq!(by_idx(0).col_count, 3);
        assert_eq!(by_idx(1).col_count, 3);
        assert_eq!(by_idx(2).col_count, 3);
        assert_eq!(by_idx(3).col_count, 3);
        assert_eq!(by_idx(3).col_index, by_idx(1).col_index);
    }

    #[test]
    fn time_grid_metrics_keep_fixed_rows_per_hour() {
        for height in [12u16, 24, 38, 48, 65, 80, 120] {
            for scroll in [0u8, 8, 16, 23] {
                for fixed in [2u16, 3, 4] {
                    let m = compute_time_grid_metrics(height, scroll, fixed);
                    assert_eq!(m.rows_per_hour, fixed, "height={height} scroll={scroll}");
                    assert!(m.visible_end_min <= 1440);
                    if height <= 24u16.saturating_mul(fixed) {
                        let last_row_min = m.visible_start_min
                            + ((height.saturating_sub(1) as u32) * 60) / (m.rows_per_hour as u32);
                        assert!(
                            last_row_min / 60 <= 23,
                            "height={height} scroll={scroll} fixed={fixed} last_hour={}",
                            last_row_min / 60
                        );
                    }
                }
            }
        }
    }
}
