use chrono::{Local, Timelike, Weekday};
use chrono::Datelike;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::widgets::{
    Block, BorderType, Borders, Scrollbar, ScrollbarOrientation, ScrollbarState,
};

use crate::app::layout_calc::{self, PositionedEvent};
use crate::app::{App, FocusPane};
use crate::config::theme::blend_color;

use super::{clip_to_width, render_event_card, truncate_to_width};

const TIME_GUTTER_WIDTH: u16 = 6;

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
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

    if inner.width < 22 || inner.height < 6 {
        return;
    }

    let days = layout_calc::week_dates(app.selected_date, app.config.week_start);
    let day_work_locs: Vec<Option<(String, &'static str, String)>> = days
        .iter()
        .map(|d| {
            app.working_locations_on_date(*d)
                .into_iter()
                .find_map(|e| e.working_location_badge().map(|(icon, label)| (e.calendar_id.clone(), icon, label)))
        })
        .collect();
    let has_work_loc = day_work_locs.iter().any(Option::is_some);
    let max_all_day = days
        .iter()
        .map(|d| {
            app.events_on_date(*d)
                .into_iter()
                .filter(|e| e.is_all_day())
                .count()
        })
        .max()
        .unwrap_or(0);
    let all_day_cap = if inner.height < 14 { 2 } else { 4 };
    let all_day_rows: u16 = if has_work_loc || max_all_day > 0 {
        u16::from(has_work_loc) + (max_all_day.min(all_day_cap) as u16) + 1
    } else {
        0
    };

    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(all_day_rows),
            Constraint::Min(4),
        ])
        .split(inner);

    let header_area = sections[0];
    let allday_area = sections[1];
    let grid_area = sections[2];

    let total_day_rows_u16 = 24u16 * app.config.rows_per_hour.clamp(2, 6);
    let has_scrollbar = total_day_rows_u16 > grid_area.height;
    let day_width_total = inner
        .width
        .saturating_sub(TIME_GUTTER_WIDTH + u16::from(has_scrollbar));
    let col_constraints: Vec<Constraint> = (0..7)
        .map(|i| {
            let base = day_width_total / 7;
            let rem = day_width_total % 7;
            Constraint::Length(base + u16::from((i as u16) < rem))
        })
        .collect();

    let header_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(col_constraints.clone())
        .split(Rect::new(
            header_area.x + TIME_GUTTER_WIDTH,
            header_area.y,
            day_width_total,
            1,
        ));

    let buf = frame.buffer_mut();
    fill_rect_bg(buf, header_area, Style::default().bg(theme.surface));
    buf.set_string(
        header_area.x,
        header_area.y,
        " Time ",
        Style::default().bg(theme.surface).fg(theme.text_muted),
    );

    for (i, &date) in days.iter().enumerate() {
        let r = header_cols[i];
        let is_today = date == app.today;
        let is_selected = date == app.selected_date;
        let is_weekend = matches!(date.weekday(), Weekday::Sat | Weekday::Sun);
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
        } else {
            Style::default()
                .bg(theme.surface)
                .fg(if is_weekend {
                    theme.weekend_fg
                } else {
                    theme.text
                })
                .add_modifier(Modifier::BOLD)
        };
        let label = format!(" {} {:>2}", date.format("%a"), date.day());
        buf.set_string(
            r.x,
            r.y,
            truncate_to_width(&label, r.width as usize),
            style,
        );
    }

    // Dedicated Working Location row + All-day event band (bottom row is dedicated separator line)
    if (has_work_loc || max_all_day > 0) && allday_area.height > 1 {
        let wl_rows = u16::from(has_work_loc);
        let event_rows = allday_area.height.saturating_sub(wl_rows + 1) as usize;
        fill_rect_bg(buf, allday_area, Style::default().bg(theme.surface));
        let allday_cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints(col_constraints.clone())
            .split(Rect::new(
                allday_area.x + TIME_GUTTER_WIDTH,
                allday_area.y,
                day_width_total,
                allday_area.height,
            ));

        // Draw vertical column dividers across the band first
        for (i, col) in allday_cols.iter().enumerate() {
            if i > 0 {
                for y in col.y..col.y + col.height {
                    buf[(col.x, y)]
                        .set_char('│')
                        .set_style(Style::default().fg(theme.grid_line).bg(theme.surface));
                }
            }
        }

        // Dedicated Working Location strip (Google Calendar style: pill + continuous horizontal bar)
        if has_work_loc {
            let wl_y = allday_area.y;
            buf.set_string(
                allday_area.x,
                wl_y,
                " Loc  ",
                Style::default().bg(theme.surface).fg(theme.text_muted),
            );
            let bar_color = blend_color(theme.accent, theme.surface, 0.55);
            let pill_bg = blend_color(theme.accent, theme.surface, 0.25);
            let bar_style = Style::default().fg(bar_color).bg(theme.surface);
            let pill_icon_style = Style::default()
                .fg(theme.accent)
                .bg(pill_bg)
                .add_modifier(Modifier::BOLD);
            let pill_text_style = Style::default()
                .fg(theme.text)
                .bg(pill_bg)
                .add_modifier(Modifier::BOLD);

            for (i, col) in allday_cols.iter().enumerate() {
                let Some((ref cid, icon, ref label)) = day_work_locs[i] else {
                    continue;
                };
                let is_cont = i > 0
                    && day_work_locs[i - 1]
                        .as_ref()
                        .is_some_and(|(pcid, _, plabel)| pcid == cid && plabel == label);
                let next_cont = i + 1 < days.len()
                    && day_work_locs[i + 1]
                        .as_ref()
                        .is_some_and(|(ncid, _, nlabel)| ncid == cid && nlabel == label);

                let end_x = if next_cont {
                    col.x + col.width
                } else {
                    col.x + col.width.saturating_sub(u16::from(col.width >= 6))
                };

                if is_cont {
                    for x in col.x..end_x {
                        buf[(x, wl_y)].set_char('─').set_style(bar_style);
                    }
                } else {
                    let cx = col.x + u16::from(i > 0);
                    let cw = end_x.saturating_sub(cx);
                    if cw == 0 {
                        continue;
                    }
                    let full = format!(" {icon} {label} ");
                    let clipped = clip_to_width(&full, cw as usize);
                    let used = super::display_width(&clipped) as u16;
                    for x in cx..cx + used {
                        buf[(x, wl_y)].set_char(' ').set_style(pill_text_style);
                    }
                    if cw >= 3 {
                        buf.set_string(cx + 1, wl_y, icon, pill_icon_style);
                        let icon_w = super::display_width(icon) as u16;
                        let lbl_x = cx + 1 + icon_w + 1;
                        let lbl_max = (cx + used).saturating_sub(lbl_x + 1) as usize;
                        if lbl_max > 0 {
                            buf.set_string(
                                lbl_x,
                                wl_y,
                                clip_to_width(label, lbl_max),
                                pill_text_style,
                            );
                        }
                    } else {
                        buf.set_string(cx, wl_y, &clipped, pill_text_style);
                    }
                    for x in (cx + used)..end_x {
                        buf[(x, wl_y)].set_char('─').set_style(bar_style);
                    }
                }
            }
        }

        if max_all_day > 0 {
            buf.set_string(
                allday_area.x,
                allday_area.y + wl_rows,
                " All  ",
                Style::default().bg(theme.surface).fg(theme.text_muted),
            );
            let selected_key = app.selected_event().map(|e| (e.calendar_id.clone(), e.id.clone()));
            for (i, &date) in days.iter().enumerate() {
                let col = allday_cols[i];
                let cx = col.x + u16::from(i > 0);
                let cw = col.width.saturating_sub(u16::from(i > 0));
                let all_days: Vec<_> = app
                    .events_on_date(date)
                    .into_iter()
                    .filter(|e| e.is_all_day())
                    .collect();
                for (ei, ev) in all_days.iter().take(event_rows).enumerate() {
                    let color = theme.color_for_event(ev.color_id.as_deref(), ev.calendar_color_index);
                    let is_sel = selected_key
                        .as_ref()
                        .is_some_and(|(cid, eid)| cid == &ev.calendar_id && eid == &ev.id);
                    let style = Style::default()
                        .bg(color)
                        .fg(theme.text_inverse)
                        .add_modifier(Modifier::BOLD);
                    let inset = u16::from(cw >= 10);
                    let px = cx + inset;
                    let pw = cw.saturating_sub(inset * 2).max(cw.min(2));
                    let y = col.y + wl_rows + ei as u16;
                    for x in px..px + pw {
                        buf[(x, y)].set_char(' ').set_style(style);
                    }
                    let accent_w = u16::from(is_sel && pw >= 4);
                    if accent_w > 0 {
                        buf[(px, y)].set_char('▌').set_style(
                            Style::default()
                                .bg(color)
                                .fg(theme.today_fg)
                                .add_modifier(Modifier::BOLD),
                        );
                    }
                    let inner_pad = u16::from(pw >= 6);
                    let tx = px + accent_w + inner_pad;
                    let tw = pw.saturating_sub(accent_w + inner_pad * 2) as usize;
                    if tw > 0 {
                        buf.set_string(tx, y, clip_to_width(&ev.summary, tw), style);
                    }
                }
            }
        }
        // Bottom separator on its own dedicated row below working locations and all event pills
        let sep_y = allday_area.y + allday_area.height - 1;
        let sep_style = Style::default().fg(theme.grid_line).bg(theme.surface);
        for x in allday_area.x..allday_area.x + allday_area.width {
            let ch = if buf[(x, sep_y)].symbol() == "│" {
                '┼'
            } else {
                '─'
            };
            buf[(x, sep_y)].set_char(ch).set_style(sep_style);
        }
    }

    // Hourly time grid (fixed rows_per_hour, e.g. 3 rows ~= 45px per hour)
    let metrics = layout_calc::compute_time_grid_metrics(
        grid_area.height,
        app.scroll_hour,
        app.config.rows_per_hour,
    );
    let rows_per_hour = metrics.rows_per_hour;
    let visible_start_min = metrics.visible_start_min;
    let minutes_per_row = metrics.minutes_per_row;
    let visible_end_min = metrics.visible_end_min;

    let day_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(col_constraints)
        .split(Rect::new(
            grid_area.x + TIME_GUTTER_WIDTH,
            grid_area.y,
            day_width_total,
            grid_area.height,
        ));

    // Draw hour labels and background grid lines across the entire grid height
    let gutter_bg = Style::default().bg(theme.background);
    let total_day_rows = 24u32 * (rows_per_hour as u32);
    for row in 0..grid_area.height {
        let y = grid_area.y + row;
        for gx in grid_area.x..grid_area.x + TIME_GUTTER_WIDTH {
            buf[(gx, y)].set_char(' ').set_style(gutter_bg);
        }
        let row_in_day =
            (metrics.effective_scroll_hour as u32) * (rows_per_hour as u32) + (row as u32);
        let in_day = row_in_day < total_day_rows;
        let is_hour_boundary = in_day && row_in_day.is_multiple_of(rows_per_hour as u32);
        if is_hour_boundary {
            let hour = row_in_day / (rows_per_hour as u32);
            let label = format!("{hour:02}:00");
            let label_style = if hour == app.selected_hour as u32 {
                Style::default()
                    .fg(theme.accent)
                    .bg(theme.background)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
                    .fg(theme.grid_hour_label)
                    .bg(theme.background)
            };
            buf.set_string(grid_area.x, y, label, label_style);
        }
        for (i, col) in day_cols.iter().enumerate() {
            let is_selected_day = days[i] == app.selected_date;
            let bg = if is_selected_day {
                theme.selected_bg
            } else {
                theme.background
            };
            let line_style = Style::default().fg(theme.grid_line).bg(bg);
            for x in col.x..col.x + col.width {
                let ch = if i > 0 && x == col.x {
                    if is_hour_boundary { '┼' } else { '│' }
                } else if is_hour_boundary {
                    '─'
                } else {
                    ' '
                };
                buf[(x, y)].set_char(ch).set_style(line_style);
            }
        }
    }

    // Current time indicator on today's column
    let now = Local::now();
    let now_min = now.hour() * 60 + now.minute();
    if let Some(today_idx) = days.iter().position(|d| *d == app.today)
        && now_min >= visible_start_min
        && now_min < visible_end_min
    {
        let row = ((now_min - visible_start_min) as f32 / minutes_per_row) as u16;
        if row < grid_area.height {
            let y = grid_area.y + row;
            let col = day_cols[today_idx];
            let style = Style::default()
                .fg(theme.current_time_line)
                .bg(if days[today_idx] == app.selected_date {
                    theme.selected_bg
                } else {
                    theme.background
                });
            for x in col.x..col.x + col.width {
                let ch = if x == col.x { '●' } else { '━' };
                buf[(x, y)].set_char(ch).set_style(style);
            }
        }
    }

    // Render positioned event blocks with overlap column packing
    let selected_key = app.selected_event().map(|e| (e.calendar_id.clone(), e.id.clone()));
    for (i, &date) in days.iter().enumerate() {
        let col = day_cols[i];
        let content_x = col.x + u16::from(i > 0);
        let content_w = col.width.saturating_sub(u16::from(i > 0));
        if content_w < 2 {
            continue;
        }
        let timed_events: Vec<_> = app
            .events_on_date(date)
            .into_iter()
            .filter(|e| !e.is_all_day())
            .collect();
        let positioned: Vec<PositionedEvent> = timed_events
            .iter()
            .enumerate()
            .map(|(idx, ev)| {
                let (s, e) = layout_calc::event_minute_span_on_date(ev, date);
                PositionedEvent {
                    index: idx,
                    start_min: s,
                    end_min: e,
                }
            })
            .collect();
        let packed = layout_calc::pack_overlapping_events(&positioned);

        let outer_inset_x: u16 = u16::from(content_w >= 12);
        let usable_x = content_x + outer_inset_x;
        let usable_w = content_w
            .saturating_sub(outer_inset_x * 2)
            .max(content_w.min(2));

        for p in packed {
            let ev = timed_events[p.index];
            if (p.end_min as u32) <= visible_start_min || (p.start_min as u32) >= visible_end_min {
                continue;
            }
            let clamped_start = (p.start_min as u32).max(visible_start_min);
            let clamped_end = (p.end_min as u32).min(visible_end_min);
            let y_start =
                grid_area.y + ((clamped_start - visible_start_min) as f32 / minutes_per_row) as u16;
            let y_end = grid_area.y
                + (((clamped_end - visible_start_min) as f32 / minutes_per_row).ceil() as u16)
                    .max((y_start - grid_area.y) + 1);
            let y_end = y_end.min(grid_area.y + grid_area.height);

            let cols = p.col_count.max(1) as u16;
            let base_w = usable_w / cols;
            let rem = usable_w % cols;
            let ci = p.col_index as u16;
            let bx = usable_x + ci * base_w + ci.min(rem);
            let bw = base_w + u16::from(ci < rem);
            let card_w = if p.col_index + 1 < p.col_count && bw >= 5 {
                bw - 1
            } else {
                bw
            };
            if card_w == 0 || y_start >= y_end {
                continue;
            }

            let is_sel = selected_key
                .as_ref()
                .is_some_and(|(cid, eid)| cid == &ev.calendar_id && eid == &ev.id)
                && date == app.selected_date;
            let cell_bg = if date == app.selected_date {
                theme.selected_bg
            } else {
                theme.background
            };
            render_event_card(
                buf,
                Rect::new(bx, y_start, card_w, y_end - y_start),
                ev,
                app,
                cell_bg,
                is_sel,
                false,
            );
        }
    }

    if has_scrollbar {
        let mut sb_state = ScrollbarState::new(total_day_rows as usize)
            .viewport_content_length(grid_area.height as usize)
            .position((metrics.effective_scroll_hour as usize) * (rows_per_hour as usize));
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .style(Style::default().fg(theme.border));
        frame.render_stateful_widget(scrollbar, grid_area, &mut sb_state);
    }
}

fn fill_rect_bg(buf: &mut Buffer, rect: Rect, style: Style) {
    for y in rect.y..rect.y + rect.height {
        for x in rect.x..rect.x + rect.width {
            buf[(x, y)].set_char(' ').set_style(style);
        }
    }
}
