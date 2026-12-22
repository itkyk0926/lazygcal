use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
    Wrap,
};

use crate::app::{App, DetailState};
use crate::model::{CalendarEvent, GeminiNotesState, ResponseStatus};

use super::{centered_rect, truncate_to_width};

pub fn render_modal(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    ev: &CalendarEvent,
    ds: &DetailState,
) {
    let theme = &app.theme;
    let width_pct = if area.width >= 100 { 66 } else { 88 };
    let height_pct = if area.height >= 34 { 82 } else { 92 };
    let modal_area = centered_rect(width_pct, height_pct, area);
    frame.render_widget(Clear, modal_area);

    let block = Block::default()
        .title(Span::styled(
            " Event Details ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ))
        .title_top(
            Line::from(Span::styled(
                " [e] Edit  [x] Del  [o] Web  [Esc] Close ",
                Style::default().fg(theme.text_muted),
            ))
            .alignment(Alignment::Right),
        )
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.border_focused))
        .style(Style::default().bg(theme.popup_bg).fg(theme.text));

    let inner = block.inner(modal_area);
    frame.render_widget(block, modal_area);

    let show_rsvp = app.can_rsvp(ev);
    let min_height = if show_rsvp { 5 } else { 3 };
    if inner.height < min_height || inner.width < 16 {
        return;
    }

    let (body_area, sep_area, footer_area) = if show_rsvp {
        let split = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Min(3),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .split(inner);
        (split[0], Some(split[1]), Some(split[2]))
    } else {
        (inner, None, None)
    };

    let lines = build_detail_lines(ev, &ds.gemini_state, app, true);
    let total_lines = lines.len();
    let max_scroll = total_lines.saturating_sub(body_area.height as usize) as u16;
    let scroll = ds.scroll.min(max_scroll);

    let body = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((scroll, 0))
        .style(Style::default().bg(theme.popup_bg).fg(theme.text));
    frame.render_widget(body, body_area);

    if total_lines > body_area.height as usize {
        let mut sb_state = ScrollbarState::new(total_lines).position(scroll as usize);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .style(Style::default().fg(theme.border));
        frame.render_stateful_widget(scrollbar, body_area, &mut sb_state);
    }

    if let (Some(sep_area), Some(footer_area)) = (sep_area, footer_area) {
        // Divider above pinned Going? footer
        let sep = "─".repeat(sep_area.width as usize);
        frame.render_widget(
            Paragraph::new(Span::styled(sep, Style::default().fg(theme.border))),
            sep_area,
        );

        // 11. Pinned Going? RSVP footer
        let my_status = ev.my_response_status();
        let pill = |label: &str, status: ResponseStatus, active_color: ratatui::style::Color| {
            if my_status == Some(status) {
                Span::styled(
                    format!(" [ {label} ] "),
                    Style::default()
                        .bg(active_color)
                        .fg(theme.text_inverse)
                        .add_modifier(Modifier::BOLD),
                )
            } else {
                Span::styled(
                    format!(" [ {label} ] "),
                    Style::default()
                        .bg(theme.surface)
                        .fg(theme.text_muted),
                )
            }
        };

        let footer_spans = vec![
            Span::styled(
                " Going?   ",
                Style::default()
                    .fg(theme.text)
                    .add_modifier(Modifier::BOLD),
            ),
            pill("Y: Yes", ResponseStatus::Accepted, theme.status_accepted),
            Span::raw("  "),
            pill("N: No", ResponseStatus::Declined, theme.status_declined),
            Span::raw("  "),
            pill("M: Maybe", ResponseStatus::Tentative, theme.status_tentative),
        ];
        frame.render_widget(
            Paragraph::new(Line::from(footer_spans)).style(Style::default().bg(theme.popup_bg)),
            footer_area,
        );
    }
}

pub fn build_detail_lines(
    ev: &CalendarEvent,
    gemini_state: &GeminiNotesState,
    app: &App,
    include_hints: bool,
) -> Vec<Line<'static>> {
    let theme = &app.theme;
    let ev_color = theme.color_for_event(ev.color_id.as_deref(), ev.calendar_color_index);
    let mut lines: Vec<Line<'static>> = Vec::new();

    // 1. Color swatch + Title
    lines.push(Line::from(vec![
        Span::styled(" ■ ", Style::default().fg(ev_color).add_modifier(Modifier::BOLD)),
        Span::styled(
            ev.summary.clone(),
            Style::default()
                .fg(theme.text)
                .add_modifier(Modifier::BOLD),
        ),
    ]));

    // 2. Date + Time + Recurrence
    let date_time = format!(
        "    {} · {}",
        ev.formatted_date_range(),
        ev.formatted_time_range(app.config.use_24h)
    );
    lines.push(Line::from(Span::styled(
        date_time,
        Style::default().fg(theme.text),
    )));
    if let Some(rec) = ev.recurrence_text() {
        lines.push(Line::from(Span::styled(
            format!("    {rec}"),
            Style::default().fg(theme.text_muted),
        )));
    }
    lines.push(Line::raw(""));

    // 3. Join with Google Meet
    if let Some(ref conf) = ev.conference {
        if let Some(ref uri) = conf.video_uri {
            let label = conf
                .video_label
                .as_deref()
                .unwrap_or_else(|| uri.strip_prefix("https://").unwrap_or(uri.as_str()));
            let mut title_spans = vec![
                Span::styled(" ▶  ", Style::default().fg(theme.warning)),
                Span::styled(
                    format!("Join with {}", conf.solution_name),
                    Style::default()
                        .fg(theme.meet_link)
                        .add_modifier(Modifier::BOLD),
                ),
            ];
            if include_hints {
                title_spans.push(Span::styled(
                    "   [m] Join  [y] Copy",
                    Style::default().fg(theme.text_muted),
                ));
            }
            lines.push(Line::from(title_spans));
            lines.push(Line::from(Span::styled(
                format!("    {label}"),
                Style::default().fg(theme.text_muted),
            )));
            lines.push(Line::raw(""));
        }

        // 4. Join by phone + More phone numbers
        if !conf.phone_entries.is_empty() {
            let mut phone_header = vec![
                Span::styled(" ☎  ", Style::default().fg(theme.text_muted)),
                Span::styled(
                    "Join by phone",
                    Style::default()
                        .fg(theme.phone_link)
                        .add_modifier(Modifier::BOLD),
                ),
            ];
            if include_hints {
                phone_header.push(Span::styled(
                    "   [p] Copy",
                    Style::default().fg(theme.text_muted),
                ));
            }
            lines.push(Line::from(phone_header));
            for entry in &conf.phone_entries {
                lines.push(Line::from(Span::styled(
                    format!("    {}", entry.copy_text()),
                    Style::default().fg(theme.text),
                )));
            }
            if conf.more_phones_uri.is_some() {
                let mut more_spans = vec![
                    Span::styled(" ↗  ", Style::default().fg(theme.text_muted)),
                    Span::styled(
                        "More phone numbers",
                        Style::default()
                            .fg(theme.phone_link)
                            .add_modifier(Modifier::UNDERLINED),
                    ),
                ];
                if include_hints {
                    more_spans.push(Span::styled(
                        "   [P] Open",
                        Style::default().fg(theme.text_muted),
                    ));
                }
                lines.push(Line::from(more_spans));
            }
            lines.push(Line::raw(""));
        }

        // 5. Turn on Gemini meeting notes
        if ev.has_meet() {
            let (badge, badge_color, heading, subtitle) = match gemini_state {
                GeminiNotesState::On => (
                    "[ON]",
                    theme.success,
                    "Gemini meeting notes",
                    "Notes and transcript are automatically shared based on your settings",
                ),
                GeminiNotesState::Off => (
                    "[OFF]",
                    theme.text_muted,
                    "Turn on Gemini meeting notes",
                    "Share notes and transcript based on your settings",
                ),
                GeminiNotesState::Loading => (
                    "[...]",
                    theme.warning,
                    "Gemini meeting notes",
                    "Checking / updating Google Meet space setting...",
                ),
                GeminiNotesState::Unavailable(reason) => (
                    "[N/A]",
                    theme.text_muted,
                    "Turn on Gemini meeting notes",
                    reason.as_str(),
                ),
                GeminiNotesState::Unknown => (
                    "[?]",
                    theme.text_muted,
                    "Turn on Gemini meeting notes",
                    "Open full detail view to check or toggle via Meet API",
                ),
                GeminiNotesState::NotApplicable => (
                    "",
                    theme.text_muted,
                    "Turn on Gemini meeting notes",
                    "",
                ),
            };
            if !matches!(gemini_state, GeminiNotesState::NotApplicable) {
                let mut gem_spans = vec![
                    Span::styled(" ✦  ", Style::default().fg(theme.gemini_accent)),
                    Span::styled(
                        heading,
                        Style::default()
                            .fg(theme.meet_link)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::raw(" "),
                    Span::styled(
                        badge,
                        Style::default()
                            .fg(badge_color)
                            .add_modifier(Modifier::BOLD),
                    ),
                ];
                if include_hints && !matches!(gemini_state, GeminiNotesState::Unavailable(_)) {
                    gem_spans.push(Span::styled(
                        "   [g] Toggle",
                        Style::default().fg(theme.text_muted),
                    ));
                }
                lines.push(Line::from(gem_spans));
                lines.push(Line::from(Span::styled(
                    format!("    {subtitle}"),
                    Style::default().fg(theme.text_muted),
                )));
                lines.push(Line::raw(""));
            }
        }
    }

    // 6. Location
    if let Some(ref loc) = ev.location
        && !loc.trim().is_empty()
    {
        lines.push(Line::from(vec![
            Span::styled(" ⌖  ", Style::default().fg(theme.text_muted)),
            Span::styled(loc.trim().to_string(), Style::default().fg(theme.text)),
        ]));
        lines.push(Line::raw(""));
    }

    // 6b. Rooms (meeting room resources)
    let rooms = ev.room_resources();
    if !rooms.is_empty() {
        lines.push(Line::from(vec![
            Span::styled(" ⌷  ", Style::default().fg(theme.text_muted)),
            Span::styled(
                format!(
                    "{} room{}",
                    rooms.len(),
                    if rooms.len() == 1 { "" } else { "s" }
                ),
                Style::default()
                    .fg(theme.text)
                    .add_modifier(Modifier::BOLD),
            ),
        ]));
        for r in rooms {
            let (icon, icon_color) = match r.response_status {
                ResponseStatus::Accepted => (r.response_status.icon(), theme.status_accepted),
                ResponseStatus::Declined => (r.response_status.icon(), theme.status_declined),
                ResponseStatus::Tentative => (r.response_status.icon(), theme.status_tentative),
                ResponseStatus::NeedsAction => (r.response_status.icon(), theme.status_awaiting),
            };
            lines.push(Line::from(vec![
                Span::raw("    "),
                Span::styled(
                    format!("{icon} "),
                    Style::default()
                        .fg(icon_color)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(r.label().to_string(), Style::default().fg(theme.text)),
            ]));
        }
        lines.push(Line::raw(""));
    }

    // 7. Guests
    let guests = ev.guests();
    if !guests.is_empty() {
        let yes = guests
            .iter()
            .filter(|a| a.response_status == ResponseStatus::Accepted)
            .count();
        let no = guests
            .iter()
            .filter(|a| a.response_status == ResponseStatus::Declined)
            .count();
        let maybe = guests
            .iter()
            .filter(|a| a.response_status == ResponseStatus::Tentative)
            .count();
        let awaiting = guests
            .iter()
            .filter(|a| a.response_status == ResponseStatus::NeedsAction)
            .count();
        let room_count = ev.room_resources().len();

        lines.push(Line::from(vec![
            Span::styled(" ☰  ", Style::default().fg(theme.text_muted)),
            Span::styled(
                format!(
                    "{} guest{}",
                    guests.len(),
                    if guests.len() == 1 { "" } else { "s" }
                ),
                Style::default()
                    .fg(theme.text)
                    .add_modifier(Modifier::BOLD),
            ),
        ]));
        let yes_part = if room_count > 0 {
            format!("{yes} yes ({room_count} room)")
        } else {
            format!("{yes} yes")
        };
        let mut parts = vec![yes_part];
        if maybe > 0 {
            parts.push(format!("{maybe} maybe"));
        }
        parts.push(format!("{no} no"));
        parts.push(format!("{awaiting} awaiting"));
        lines.push(Line::from(Span::styled(
            format!("    {}", parts.join(", ")),
            Style::default().fg(theme.text_muted),
        )));

        for g in guests {
            let (icon, icon_color) = match g.response_status {
                ResponseStatus::Accepted => (g.response_status.icon(), theme.status_accepted),
                ResponseStatus::Declined => (g.response_status.icon(), theme.status_declined),
                ResponseStatus::Tentative => (g.response_status.icon(), theme.status_tentative),
                ResponseStatus::NeedsAction => (g.response_status.icon(), theme.status_awaiting),
            };
            let mut spans = vec![
                Span::raw("    "),
                Span::styled(
                    format!("{icon} "),
                    Style::default()
                        .fg(icon_color)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(g.label().to_string(), Style::default().fg(theme.text)),
            ];
            let mut badges = Vec::new();
            if g.organizer {
                badges.push("Organizer");
            }
            if g.is_self {
                badges.push("You");
            }
            if g.optional {
                badges.push("Optional");
            }
            if !badges.is_empty() {
                spans.push(Span::styled(
                    format!("  ({})", badges.join(", ")),
                    Style::default().fg(theme.text_muted),
                ));
            }
            lines.push(Line::from(spans));
            if let Some(ref comment) = g.comment
                && !comment.trim().is_empty()
            {
                lines.push(Line::from(Span::styled(
                    format!("      {}", truncate_to_width(comment, 50)),
                    Style::default().fg(theme.text_muted),
                )));
            }
        }
        lines.push(Line::raw(""));
    }

    // 8. Notice (Reminders)
    lines.push(Line::from(vec![
        Span::styled(" ♪  ", Style::default().fg(theme.text_muted)),
        Span::styled(
            "Notice  ",
            Style::default()
                .fg(theme.text_muted)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            if ev.resolved_reminders.is_empty() {
                "No notification".to_string()
            } else {
                ev.resolved_reminders
                    .iter()
                    .map(crate::model::Reminder::label)
                    .collect::<Vec<_>>()
                    .join(", ")
            },
            Style::default().fg(theme.text),
        ),
    ]));
    lines.push(Line::raw(""));

    // 9. Edited by (Organizer / Creator / Calendar / Updated)
    let organizer_name = ev
        .organizer
        .as_ref()
        .map(crate::model::Person::label)
        .unwrap_or(ev.calendar_name.as_str());
    let creator_name = ev.creator.as_ref().map(crate::model::Person::label);
    let mut edited_parts = vec![format!("Calendar: {}", ev.calendar_name)];
    if ev.organizer.is_some() {
        edited_parts.push(format!("Organizer: {organizer_name}"));
    }
    if let Some(c) = creator_name
        && c != organizer_name
    {
        edited_parts.push(format!("Created by: {c}"));
    }
    if let Some(updated) = ev.updated {
        edited_parts.push(format!("Updated: {}", updated.format("%Y-%m-%d %H:%M")));
    }
    lines.push(Line::from(vec![
        Span::styled(" ✎  ", Style::default().fg(theme.text_muted)),
        Span::styled(
            "Edited by  ",
            Style::default()
                .fg(theme.text_muted)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(edited_parts.join(" · "), Style::default().fg(theme.text)),
    ]));

    // 10. Description (if non-empty)
    if let Some(desc) = ev.sanitized_description() {
        lines.push(Line::raw(""));
        lines.push(Line::from(Span::styled(
            " Description",
            Style::default()
                .fg(theme.text_muted)
                .add_modifier(Modifier::BOLD),
        )));
        for line in desc.lines() {
            lines.push(Line::from(Span::styled(
                format!("   {line}"),
                Style::default().fg(theme.text),
            )));
        }
    }

    lines
}
