use chrono::NaiveDate;

/// Formats an iCalendar RRULE string into human-readable English text.
/// Example: `RRULE:FREQ=WEEKLY;BYDAY=WE;UNTIL=20270331T145959Z`
///   -> `Weekly on Wednesday, until Mar 31, 2027`
pub fn format_rrule(raw: &str) -> Option<String> {
    let body = raw
        .trim()
        .strip_prefix("RRULE:")
        .or_else(|| raw.trim().strip_prefix("rrule:"))
        .unwrap_or(raw.trim());

    let mut freq: Option<&str> = None;
    let mut interval: u32 = 1;
    let mut byday: Vec<&str> = Vec::new();
    let mut count: Option<u32> = None;
    let mut until: Option<&str> = None;

    for part in body.split(';') {
        let Some((k, v)) = part.split_once('=') else {
            continue;
        };
        match k.trim().to_ascii_uppercase().as_str() {
            "FREQ" => freq = Some(v.trim()),
            "INTERVAL" => {
                if let Ok(n) = v.trim().parse::<u32>()
                    && n > 0
                {
                    interval = n;
                }
            }
            "BYDAY" => {
                byday = v
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            "COUNT" => {
                count = v.trim().parse::<u32>().ok();
            }
            "UNTIL" => {
                until = Some(v.trim());
            }
            _ => {}
        }
    }

    let freq_upper = freq?.to_ascii_uppercase();
    let mut out = match (freq_upper.as_str(), interval) {
        ("DAILY", 1) => "Daily".to_string(),
        ("DAILY", n) => format!("Every {n} days"),
        ("WEEKLY", 1) => "Weekly".to_string(),
        ("WEEKLY", n) => format!("Every {n} weeks"),
        ("MONTHLY", 1) => "Monthly".to_string(),
        ("MONTHLY", n) => format!("Every {n} months"),
        ("YEARLY", 1) => "Yearly".to_string(),
        ("YEARLY", n) => format!("Every {n} years"),
        (other, 1) => other.to_string(),
        (other, n) => format!("Every {n} ({other})"),
    };

    if !byday.is_empty() {
        let days: Vec<String> = byday.iter().map(|d| format_byday(d)).collect();
        out.push_str(" on ");
        out.push_str(&days.join(", "));
    }

    if let Some(u) = until
        && let Some(date) = parse_until_date(u)
    {
        out.push_str(&format!(", until {}", date.format("%b %-d, %Y")));
    } else if let Some(n) = count {
        if n == 1 {
            out.push_str(", 1 time");
        } else {
            out.push_str(&format!(", {n} times"));
        }
    }

    Some(out)
}

fn format_byday(token: &str) -> String {
    let upper = token.to_ascii_uppercase();
    let split_idx = upper
        .find(|c: char| c.is_ascii_alphabetic())
        .unwrap_or(upper.len());
    let (prefix, code) = upper.split_at(split_idx);
    let day = match code {
        "MO" => "Monday",
        "TU" => "Tuesday",
        "WE" => "Wednesday",
        "TH" => "Thursday",
        "FR" => "Friday",
        "SA" => "Saturday",
        "SU" => "Sunday",
        other => return other.to_string(),
    };
    if prefix.is_empty() {
        return day.to_string();
    }
    let ord = match prefix {
        "1" | "+1" => "the 1st",
        "2" | "+2" => "the 2nd",
        "3" | "+3" => "the 3rd",
        "4" | "+4" => "the 4th",
        "5" | "+5" => "the 5th",
        "-1" => "the last",
        other => other,
    };
    format!("{ord} {day}")
}

fn parse_until_date(raw: &str) -> Option<NaiveDate> {
    if raw.len() < 8 {
        return None;
    }
    NaiveDate::parse_from_str(&raw[..8], "%Y%m%d").ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_weekly_until_rule() {
        assert_eq!(
            format_rrule("RRULE:FREQ=WEEKLY;BYDAY=WE;UNTIL=20270331T145959Z").as_deref(),
            Some("Weekly on Wednesday, until Mar 31, 2027")
        );
    }

    #[test]
    fn formats_interval_count_and_ordinal_byday() {
        assert_eq!(
            format_rrule("RRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,FR;COUNT=6").as_deref(),
            Some("Every 2 weeks on Monday, Friday, 6 times")
        );
        assert_eq!(
            format_rrule("RRULE:FREQ=MONTHLY;BYDAY=1MO").as_deref(),
            Some("Monthly on the 1st Monday")
        );
        assert_eq!(format_rrule("RRULE:FREQ=DAILY").as_deref(), Some("Daily"));
        assert_eq!(
            format_rrule("RRULE:FREQ=YEARLY;UNTIL=20300101").as_deref(),
            Some("Yearly, until Jan 1, 2030")
        );
    }
}
