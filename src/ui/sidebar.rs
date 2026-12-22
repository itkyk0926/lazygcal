use chrono::Datelike;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
};

use crate::app::layout_calc;
use crate::app::{App, FocusPane};
use crate::config::WeekStart;

use super::truncate_to_width;

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme;

    // Compact unified scrollable mode on short terminals so mini-month and calendars never clip.
    if area.height < 18 {
        let border_color = if app.focus == FocusPane::Sidebar {
            theme.border_focused
        } else {
            theme.border
        };
        let block = Block::default()
            .title(Span::styled(
                " Calendars & Users ",
                Style::default()
                    .fg(if app.focus == FocusPane::Sidebar {
                        theme.accent
                    } else {
                        theme.text
                    })
                    .add_modifier(Modifier::BOLD),
            ))
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(border_color))
            .style(Style::default().bg(theme.surface));
        let inner = block.inner(area);
        frame.render_widget(block, area);
        if inner.height == 0 || inner.width == 0 {
            return;
        }

        let hint_rows = if inner.height >= 6 { 1 } else { 0 };
        let list_height = inner.height.saturating_sub(hint_rows) as usize;

        let mut lines: Vec<Line<'static>> = Vec::new();
        lines.push(Line::from(Span::styled(
            format!(" {}", app.selected_date.format("%b %Y")),
            Style::default().fg(theme.text).add_modifier(Modifier::BOLD),
        )));
        lines.extend(build_mini_month_lines(app, inner.width.saturating_sub(1), None));
        lines.push(Line::from(Span::styled(
            "─".repeat(inner.width.saturating_sub(1) as usize),
            Style::default().fg(theme.border),
        )));
        let cal_offset = lines.len();
        let (cal_lines, cal_sel) = build_calendar_list_lines(app, inner.width.saturating_sub(1));
        lines.extend(cal_lines);

        let selected_row = if app.focus == FocusPane::Sidebar {
            cal_sel.map(|r| cal_offset + r)
        } else {
            None
        };
        let total = lines.len();
        let scroll_y = if let Some(sel) = selected_row
            && list_height > 0
            && sel >= list_height
        {
            (sel + 1 - list_height).min(total.saturating_sub(list_height)) as u16
        } else {
            0
        };

        let list_area = Rect::new(inner.x, inner.y, inner.width, list_height as u16);
        frame.render_widget(Paragraph::new(lines).scroll((scroll_y, 0)), list_area);
        if total > list_height && list_height > 0 {
            let mut sb_state = ScrollbarState::new(total)
                .viewport_content_length(list_height)
                .position(scroll_y as usize);
            let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .style(Style::default().fg(theme.border));
            frame.render_stateful_widget(scrollbar, list_area, &mut sb_state);
        }
        if hint_rows > 0 {
            let hint_area = Rect::new(inner.x, inner.y + list_height as u16, inner.width, 1);
            frame.render_widget(
                Paragraph::new(Span::styled(
                    truncate_to_width("Space:Toggle a:Add x:Del", inner.width as usize),
                    Style::default().fg(theme.text_muted),
                )),
                hint_area,
            );
        }
        return;
    }

    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(10), Constraint::Min(6)])
        .split(area);

    render_mini_month(frame, sections[0], app);

    let border_color = if app.focus == FocusPane::Sidebar {
        theme.border_focused
    } else {
        theme.border
    };
    let block = Block::default()
        .title(Span::styled(
            " Calendars & Users ",
            Style::default()
                .fg(if app.focus == FocusPane::Sidebar {
                    theme.accent
                } else {
                    theme.text
                })
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(theme.surface));

    let inner = block.inner(sections[1]);
    frame.render_widget(block, sections[1]);

    if inner.height == 0 {
        return;
    }

    let hint_rows = if inner.height >= 4 { 2 } else { 0 };
    let list_height = inner.height.saturating_sub(hint_rows) as usize;

    let (probe_lines, selected_row) = build_calendar_list_lines(app, inner.width);
    let has_scrollbar = probe_lines.len() > list_height && list_height > 0;
    let lines = if has_scrollbar {
        build_calendar_list_lines(app, inner.width.saturating_sub(1)).0
    } else {
        probe_lines
    };

    let total = lines.len();
    let scroll_y = if let Some(sel) = selected_row
        && list_height > 0
        && sel >= list_height
    {
        (sel + 1 - list_height).min(total.saturating_sub(list_height)) as u16
    } else {
        0
    };

    let list_area = Rect::new(inner.x, inner.y, inner.width, list_height as u16);
    frame.render_widget(Paragraph::new(lines).scroll((scroll_y, 0)), list_area);
    if has_scrollbar {
        let mut sb_state = ScrollbarState::new(total)
            .viewport_content_length(list_height)
            .position(scroll_y as usize);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .style(Style::default().fg(theme.border));
        frame.render_stateful_widget(scrollbar, list_area, &mut sb_state);
    }

    if hint_rows > 0 {
        let hint_area = Rect::new(
            inner.x,
            inner.y + list_height as u16,
            inner.width,
            hint_rows,
        );
        let hints = vec![
            Line::from(Span::styled(
                "Space: Toggle",
                Style::default().fg(theme.text_muted),
            )),
            Line::from(Span::styled(
                "a: Add user  x: Remove",
                Style::default().fg(theme.text_muted),
            )),
        ];
        frame.render_widget(Paragraph::new(hints), hint_area);
    }
}

fn build_calendar_list_lines(app: &App, inner_width: u16) -> (Vec<Line<'static>>, Option<usize>) {
    let theme = &app.theme;
    let my_cals: Vec<(usize, &crate::model::CalendarInfo)> = app
        .calendars
        .iter()
        .enumerate()
        .filter(|(_, cal)| cal.is_my_calendar())
        .collect();
    let other_cals: Vec<(usize, &crate::model::CalendarInfo)> = app
        .calendars
        .iter()
        .enumerate()
        .filter(|(_, cal)| !cal.is_my_calendar())
        .collect();

    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut selected_row: Option<usize> = None;

    let push_cal_row = |lines: &mut Vec<Line<'static>>,
                        selected_row: &mut Option<usize>,
                        idx: usize,
                        cal: &crate::model::CalendarInfo| {
        let is_selected = app.focus == FocusPane::Sidebar && idx == app.sidebar_cursor;
        if is_selected {
            *selected_row = Some(lines.len());
        }
        let check = if cal.visible { "[x]" } else { "[ ]" };
        let color = theme.color_for_calendar(cal.color_index);
        let tag = if cal.is_extra_user { " @" } else { "" };
        let avail = (inner_width as usize).saturating_sub(7);
        let name = truncate_to_width(&format!("{}{}", cal.summary, tag), avail);
        let bg = if is_selected {
            theme.selected_bg
        } else {
            theme.surface
        };
        let fg = if is_selected {
            theme.selected_fg
        } else if cal.visible {
            theme.text
        } else {
            theme.text_muted
        };
        lines.push(Line::from(vec![
            Span::styled(
                format!("{check} "),
                Style::default()
                    .bg(bg)
                    .fg(if cal.visible {
                        theme.accent
                    } else {
                        theme.text_muted
                    }),
            ),
            Span::styled("● ", Style::default().bg(bg).fg(color)),
            Span::styled(
                name,
                Style::default()
                    .bg(bg)
                    .fg(fg)
                    .add_modifier(if is_selected {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ),
        ]));
    };

    if !my_cals.is_empty() {
        lines.push(Line::from(Span::styled(
            " My calendars",
            Style::default()
                .fg(theme.text)
                .add_modifier(Modifier::BOLD),
        )));
        for (idx, cal) in &my_cals {
            push_cal_row(&mut lines, &mut selected_row, *idx, cal);
        }
    }

    if !my_cals.is_empty() && !other_cals.is_empty() {
        lines.push(Line::raw(""));
    }

    if !other_cals.is_empty() {
        lines.push(Line::from(Span::styled(
            " Other calendars",
            Style::default()
                .fg(theme.text)
                .add_modifier(Modifier::BOLD),
        )));
        for (idx, cal) in &other_cals {
            push_cal_row(&mut lines, &mut selected_row, *idx, cal);
        }
    }

    if app.calendars.is_empty() {
        lines.push(Line::from(Span::styled(
            "Loading calendars...",
            Style::default().fg(theme.text_muted),
        )));
    }

    (lines, selected_row)
}

fn build_mini_month_lines(app: &App, width: u16, max_weeks: Option<usize>) -> Vec<Line<'static>> {
    let theme = &app.theme;
    let left_pad = " ".repeat((width as usize).saturating_sub(22) / 2);
    let header = match app.config.week_start {
        WeekStart::Monday => format!("{left_pad}Mo Tu We Th Fr Sa Su"),
        WeekStart::Sunday => format!("{left_pad}Su Mo Tu We Th Fr Sa"),
    };
    let mut lines = vec![Line::from(Span::styled(
        header,
        Style::default()
            .fg(theme.text_muted)
            .add_modifier(Modifier::BOLD),
    ))];

    let grid = layout_calc::month_grid_dates(
        app.selected_date.year(),
        app.selected_date.month(),
        app.config.week_start,
    );
    let cur_month = app.selected_date.month();
    let iter = grid.into_iter();
    let weeks: Vec<_> = match max_weeks {
        Some(n) => iter.take(n).collect(),
        None => iter.collect(),
    };
    for week in weeks {
        let mut spans = vec![Span::raw(left_pad.clone())];
        for date in week {
            let is_today = date == app.today;
            let is_selected = date == app.selected_date;
            let in_month = date.month() == cur_month;
            let has_events = !app.events_on_date(date).is_empty();
            let style = if is_today {
                Style::default()
                    .bg(theme.today_bg)
                    .fg(theme.today_fg)
                    .add_modifier(Modifier::BOLD)
            } else if is_selected {
                Style::default()
                    .bg(theme.selected_bg)
                    .fg(theme.selected_fg)
                    .add_modifier(Modifier::BOLD)
            } else if !in_month {
                Style::default().fg(theme.other_month_fg)
            } else if has_events {
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme.text)
            };
            spans.push(Span::styled(format!("{:>2}", date.day()), style));
            spans.push(Span::raw(" "));
        }
        lines.push(Line::from(spans));
    }

    lines
}

fn render_mini_month(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme;
    let title = format!(" {} ", app.selected_date.format("%b %Y"));
    let block = Block::default()
        .title(Span::styled(
            title,
            Style::default().fg(theme.text).add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.border))
        .style(Style::default().bg(theme.surface));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let lines = build_mini_month_lines(app, inner.width, Some(inner.height.saturating_sub(1) as usize));
    frame.render_widget(Paragraph::new(lines), inner);
}
