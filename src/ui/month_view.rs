use chrono::{Datelike, Weekday};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph};

use crate::app::layout_calc;
use crate::app::{App, FocusPane};

use super::{clip_to_width, truncate_to_width};

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let show_agenda = area.height >= 22;
    if show_agenda {
        let agenda_height = if area.height >= 32 { 7 } else { 5 };
        let split = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(12), Constraint::Length(agenda_height)])
            .split(area);
        render_grid(frame, split[0], app);
        render_selected_day_agenda(frame, split[1], app);
    } else {
        render_grid(frame, area, app);
    }
}

fn render_grid(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme;
    let border_color = if app.focus == FocusPane::Calendar {
        theme.border_focused
    } else {
        theme.border
    };
    let outer = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(theme.background));
    let inner = outer.inner(area);
    frame.render_widget(outer, area);

    if inner.width < 14 || inner.height < 8 {
        return;
    }

    let grid = layout_calc::month_grid_dates(
        app.selected_date.year(),
        app.selected_date.month(),
        app.config.week_start,
    );
    let rows = grid.len();
    let header_area = Rect::new(inner.x, inner.y, inner.width, 1);
    let cells_area = Rect::new(
        inner.x,
        inner.y + 1,
        inner.width,
        inner.height.saturating_sub(1),
    );

    let col_constraints: Vec<Constraint> = (0..7)
        .map(|i| {
            let base = inner.width / 7;
            let rem = inner.width % 7;
            Constraint::Length(base + u16::from((i as u16) < rem))
        })
        .collect();
    let col_rects = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(col_constraints.clone())
        .split(header_area);

    let headers = layout_calc::weekday_headers(app.config.week_start);
    let buf = frame.buffer_mut();
    for (i, label) in headers.iter().enumerate() {
        let r = col_rects[i];
        let is_weekend = matches!(*label, "Sat" | "Sun");
        let style = Style::default()
            .fg(if is_weekend {
                theme.weekend_fg
            } else {
                theme.text_muted
            })
            .bg(theme.surface)
            .add_modifier(Modifier::BOLD);
        fill_rect_bg(buf, r, Style::default().bg(theme.surface));
        let txt = format!(" {label}");
        buf.set_string(r.x, r.y, truncate_to_width(&txt, r.width as usize), style);
    }

    let row_constraints: Vec<Constraint> = (0..rows)
        .map(|i| {
            let base = cells_area.height / (rows as u16);
            let rem = cells_area.height % (rows as u16);
            Constraint::Length(base + u16::from((i as u16) < rem))
        })
        .collect();
    let row_rects = Layout::default()
        .direction(Direction::Vertical)
        .constraints(row_constraints)
        .split(cells_area);

    let cur_month = app.selected_date.month();
    let selected_key = app.selected_event().map(|e| (e.calendar_id.clone(), e.id.clone()));

    for (r_idx, week) in grid.iter().enumerate() {
        let row_cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints(col_constraints.clone())
            .split(row_rects[r_idx]);
        for (c_idx, &date) in week.iter().enumerate() {
            let cell = row_cols[c_idx];
            if cell.width == 0 || cell.height == 0 {
                continue;
            }
            let is_today = date == app.today;
            let is_selected_day = date == app.selected_date;
            let in_month = date.month() == cur_month;
            let is_weekend = matches!(date.weekday(), Weekday::Sat | Weekday::Sun);

            let cell_bg = if is_selected_day {
                theme.selected_bg
            } else {
                theme.background
            };
            fill_rect_bg(buf, cell, Style::default().bg(cell_bg));

            // Draw crisp top/left grid separators inside the outer frame.
            let line_style = Style::default().fg(theme.grid_line).bg(cell_bg);
            for x in cell.x..cell.x + cell.width {
                if r_idx > 0 {
                    buf[(x, cell.y)].set_char('─').set_style(line_style);
                }
            }
            if c_idx > 0 {
                for y in cell.y..cell.y + cell.height {
                    let ch = if r_idx > 0 && y == cell.y {
                        '┼'
                    } else {
                        '│'
                    };
                    buf[(cell.x, y)].set_char(ch).set_style(line_style);
                }
            }

            let content_x = cell.x + u16::from(c_idx > 0);
            let content_y = cell.y + u16::from(r_idx > 0);
            let content_w = cell.width.saturating_sub(u16::from(c_idx > 0));
            let content_h = cell.height.saturating_sub(u16::from(r_idx > 0));
            if content_w == 0 || content_h == 0 {
                continue;
            }

            // Day number
            let day_label = if date.day() == 1 {
                format!(" {} ", date.format("%b %-d"))
            } else {
                format!(" {:>2} ", date.day())
            };
            let day_style = if is_today {
                Style::default()
                    .bg(theme.today_bg)
                    .fg(theme.today_fg)
                    .add_modifier(Modifier::BOLD)
            } else if is_selected_day {
                Style::default()
                    .bg(theme.selected_bg)
                    .fg(theme.selected_fg)
                    .add_modifier(Modifier::BOLD)
            } else if !in_month {
                Style::default().bg(cell_bg).fg(theme.other_month_fg)
            } else if is_weekend {
                Style::default().bg(cell_bg).fg(theme.weekend_fg)
            } else {
                Style::default().bg(cell_bg).fg(theme.text)
            };
            buf.set_string(
                content_x,
                content_y,
                truncate_to_width(&day_label, content_w as usize),
                day_style,
            );
            let day_label_w = super::display_width(&day_label) as u16;
            if let Some((icon, label)) = app
                .working_locations_on_date(date)
                .first()
                .and_then(|e| e.working_location_badge())
                && content_w > day_label_w + 2
            {
                let rem_w = (content_w - day_label_w) as usize;
                let badge = clip_to_width(&format!("{icon} {label}"), rem_w);
                buf.set_string(
                    content_x + day_label_w,
                    content_y,
                    badge,
                    Style::default().bg(cell_bg).fg(theme.text_muted),
                );
            }

            // Event pills stacked beneath day number
            let day_events = app.events_on_date(date);
            let max_event_lines = content_h.saturating_sub(1) as usize;
            if max_event_lines == 0 || day_events.is_empty() {
                continue;
            }
            let overflow = day_events.len() > max_event_lines;
            let show_count = if overflow {
                max_event_lines.saturating_sub(1)
            } else {
                day_events.len()
            };

            let pill_inset = u16::from(content_w >= 8);
            let pill_x = content_x + pill_inset;
            let pill_w = content_w.saturating_sub(pill_inset * 2);

            for (ev_i, ev) in day_events.iter().take(show_count).enumerate() {
                let y = content_y + 1 + ev_i as u16;
                let is_sel = is_selected_day
                    && selected_key
                        .as_ref()
                        .is_some_and(|(cid, eid)| cid == &ev.calendar_id && eid == &ev.id);
                let ev_color = theme.color_for_event(ev.color_id.as_deref(), ev.calendar_color_index);
                let prefix = if ev.is_all_day() {
                    String::new()
                } else {
                    format!("{} ", ev.short_start_time(app.config.use_24h))
                };
                if is_sel {
                    let sel_style = Style::default()
                        .bg(ev_color)
                        .fg(theme.text_inverse)
                        .add_modifier(Modifier::BOLD);
                    for x in pill_x..pill_x + pill_w {
                        buf[(x, y)].set_char(' ').set_style(sel_style);
                    }
                    let inner_pad = u16::from(pill_w >= 6);
                    let tx = pill_x + inner_pad;
                    let tw = pill_w.saturating_sub(inner_pad * 2) as usize;
                    let label = format!("● {prefix}{}", ev.summary);
                    buf.set_string(tx, y, clip_to_width(&label, tw), sel_style);
                } else {
                    let dot_style = Style::default().bg(cell_bg).fg(ev_color);
                    let txt_style = Style::default()
                        .bg(cell_bg)
                        .fg(if in_month {
                            theme.text
                        } else {
                            theme.text_muted
                        });
                    buf.set_string(pill_x, y, "●", dot_style);
                    if pill_w > 2 {
                        let rest = clip_to_width(
                            &format!("{prefix}{}", ev.summary),
                            (pill_w - 2) as usize,
                        );
                        buf.set_string(pill_x + 2, y, rest, txt_style);
                    }
                }
            }

            if overflow {
                let hidden = day_events.len() - show_count;
                let y = content_y + 1 + show_count as u16;
                let more = truncate_to_width(&format!("+{hidden} more"), pill_w as usize);
                buf.set_string(
                    pill_x,
                    y,
                    more,
                    Style::default().bg(cell_bg).fg(theme.text_muted),
                );
            }
        }
    }
}

fn render_selected_day_agenda(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme;
    let day_events = app.events_on_date(app.selected_date);
    let wl_suffix = app
        .working_locations_on_date(app.selected_date)
        .first()
        .and_then(|e| e.working_location_badge())
        .map(|(icon, label)| format!(" · {icon} {label}"))
        .unwrap_or_default();
    let title = format!(
        " {}{wl_suffix} ({} event{}) ",
        app.selected_date.format("%a, %b %-d"),
        day_events.len(),
        if day_events.len() == 1 { "" } else { "s" }
    );
    let block = Block::default()
        .title(Span::styled(
            title,
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.border))
        .style(Style::default().bg(theme.surface));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if day_events.is_empty() {
        frame.render_widget(
            Paragraph::new(Span::styled(
                " No events scheduled. Press 'c' to create one.",
                Style::default().fg(theme.text_muted),
            )),
            inner,
        );
        return;
    }

    let selected_key = app.selected_event().map(|e| (e.calendar_id.clone(), e.id.clone()));
    let lines: Vec<Line<'static>> = day_events
        .iter()
        .take(inner.height as usize)
        .map(|ev| {
            let is_sel = selected_key
                .as_ref()
                .is_some_and(|(cid, eid)| cid == &ev.calendar_id && eid == &ev.id);
            let bg = if is_sel {
                theme.selected_bg
            } else {
                theme.surface
            };
            let fg = if is_sel {
                theme.selected_fg
            } else {
                theme.text
            };
            let color = theme.color_for_event(ev.color_id.as_deref(), ev.calendar_color_index);
            let time = format!("{:<15}", ev.formatted_time_range(app.config.use_24h));
            let meet_badge = if ev.has_meet() { " [Meet]" } else { "" };
            let loc = ev
                .effective_location()
                .map(|l| format!("  @ {l}"))
                .unwrap_or_default();
            let avail = (inner.width as usize).saturating_sub(20);
            let summary = truncate_to_width(&format!("{}{meet_badge}{loc}", ev.summary), avail);
            Line::from(vec![
                Span::styled(if is_sel { "▸ " } else { "  " }, Style::default().bg(bg).fg(theme.accent)),
                Span::styled("● ", Style::default().bg(bg).fg(color)),
                Span::styled(time, Style::default().bg(bg).fg(theme.text_muted)),
                Span::styled(
                    summary,
                    Style::default()
                        .bg(bg)
                        .fg(fg)
                        .add_modifier(if is_sel {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                ),
            ])
        })
        .collect();

    frame.render_widget(Paragraph::new(lines), inner);
}

fn fill_rect_bg(buf: &mut Buffer, rect: Rect, style: Style) {
    for y in rect.y..rect.y + rect.height {
        for x in rect.x..rect.x + rect.width {
            buf[(x, y)].set_char(' ').set_style(style);
        }
    }
}
