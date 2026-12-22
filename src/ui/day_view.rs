use chrono::{Local, Timelike};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;
use ratatui::widgets::{
    Block, BorderType, Borders, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
};

use crate::app::layout_calc::{self, PositionedEvent};
use crate::app::{ActiveModal, App, FocusPane};
use crate::config::theme::blend_color;
use crate::model::{CalendarEvent, CalendarInfo, GeminiNotesState};

use super::detail_modal;
use super::{clip_to_width, render_event_card, truncate_to_width};

const TIME_GUTTER_WIDTH: u16 = 6;
const MAX_VISIBLE_USERS: usize = 4;

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let show_preview = area.width >= 89 && matches!(app.modal, ActiveModal::None);
    if show_preview {
        let split = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(area);
        render_timeline(frame, split[0], app);
        render_preview_pane(frame, split[1], app);
    } else {
        render_timeline(frame, area, app);
    }
}

fn render_timeline(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme;
    let border_color = if app.focus == FocusPane::Calendar {
        theme.border_focused
    } else {
        theme.border
    };
    let mode_label = if app.multi_user_columns {
        "Multi-User Columns"
    } else {
        "Unified Timeline"
    };
    let title = format!(
        " {}  [{mode_label} · v] ",
        app.selected_date.format("%a, %b %-d, %Y")
    );
    let outer = Block::default()
        .title(Span::styled(
            title,
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(theme.background));
    let inner = outer.inner(area);
    frame.render_widget(outer, area);

    if inner.width < 20 || inner.height < 6 {
        return;
    }

    let visible_cals = app.visible_calendars();
    let day_work_locs = app.working_locations_on_date(app.selected_date);
    let day_events = app.events_on_date(app.selected_date);
    let all_day_events: Vec<&CalendarEvent> =
        day_events.iter().copied().filter(|e| e.is_all_day()).collect();
    let timed_events: Vec<&CalendarEvent> = day_events
        .iter()
        .copied()
        .filter(|e| !e.is_all_day())
        .collect();

    let work_loc_rows: u16 = u16::from(!day_work_locs.is_empty());
    let all_day_event_row: u16 = u16::from(!all_day_events.is_empty());
    let header_rows: u16 = if app.multi_user_columns { 1 } else { 0 };
    let all_day_rows: u16 = if work_loc_rows > 0 || all_day_event_row > 0 {
        work_loc_rows + all_day_event_row + 1
    } else {
        0
    };

    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(header_rows),
            Constraint::Length(all_day_rows),
            Constraint::Min(4),
        ])
        .split(inner);

    let buf = frame.buffer_mut();

    let shown_users: Vec<&CalendarInfo> = if app.multi_user_columns {
        let start = app
            .day_user_scroll
            .min(visible_cals.len().saturating_sub(1));
        visible_cals
            .into_iter()
            .skip(start)
            .take(MAX_VISIBLE_USERS)
            .collect()
    } else {
        Vec::new()
    };

    let col_count = if app.multi_user_columns {
        shown_users.len().max(1)
    } else {
        1
    };
    let total_day_rows_u16 = 24u16 * app.config.rows_per_hour.clamp(2, 6);
    let has_scrollbar = total_day_rows_u16 > sections[2].height;
    let grid_w = inner
        .width
        .saturating_sub(TIME_GUTTER_WIDTH + u16::from(has_scrollbar));
    let col_constraints: Vec<Constraint> = (0..col_count)
        .map(|i| {
            let base = grid_w / col_count as u16;
            let rem = grid_w % col_count as u16;
            Constraint::Length(base + u16::from((i as u16) < rem))
        })
        .collect();

    // Multi-user column headers
    if app.multi_user_columns && sections[0].height > 0 {
        let h_area = sections[0];
        fill_rect_bg(buf, h_area, Style::default().bg(theme.surface));
        buf.set_string(
            h_area.x,
            h_area.y,
            " User ",
            Style::default().bg(theme.surface).fg(theme.text_muted),
        );
        let h_cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints(col_constraints.clone())
            .split(Rect::new(h_area.x + TIME_GUTTER_WIDTH, h_area.y, grid_w, 1));
        for (i, cal) in shown_users.iter().enumerate() {
            let col = h_cols[i];
            if i > 0 {
                buf[(col.x, col.y)]
                    .set_char('│')
                    .set_style(Style::default().fg(theme.grid_line).bg(theme.surface));
            }
            let cx = col.x + u16::from(i > 0);
            let cw = col.width.saturating_sub(u16::from(i > 0));
            let color = theme.color_for_calendar(cal.color_index);
            buf.set_string(cx, col.y, "●", Style::default().bg(theme.surface).fg(color));
            if cw > 2 {
                buf.set_string(
                    cx + 2,
                    col.y,
                    truncate_to_width(&cal.summary, (cw - 2) as usize),
                    Style::default()
                        .bg(theme.surface)
                        .fg(theme.text)
                        .add_modifier(Modifier::BOLD),
                );
            }
        }
    }

    // Dedicated Working Location row + All-day band
    if (work_loc_rows > 0 || all_day_event_row > 0) && sections[1].height > 1 {
        let ad_area = sections[1];
        fill_rect_bg(buf, ad_area, Style::default().bg(theme.surface));

        if work_loc_rows > 0 {
            let wl_y = ad_area.y;
            buf.set_string(
                ad_area.x,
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

            let draw_wl_in_span = |buf: &mut Buffer, start_x: u16, width: u16, icon: &str, label: &str| {
                if width == 0 {
                    return;
                }
                let end_x = start_x + width.saturating_sub(u16::from(width >= 6));
                let full = format!(" {icon} {label} ");
                let clipped = clip_to_width(&full, end_x.saturating_sub(start_x) as usize);
                let used = super::display_width(&clipped) as u16;
                for x in start_x..start_x + used {
                    buf[(x, wl_y)].set_char(' ').set_style(pill_text_style);
                }
                if width >= 3 {
                    buf.set_string(start_x + 1, wl_y, icon, pill_icon_style);
                    let icon_w = super::display_width(icon) as u16;
                    let lbl_x = start_x + 1 + icon_w + 1;
                    let lbl_max = (start_x + used).saturating_sub(lbl_x + 1) as usize;
                    if lbl_max > 0 {
                        buf.set_string(lbl_x, wl_y, clip_to_width(label, lbl_max), pill_text_style);
                    }
                } else {
                    buf.set_string(start_x, wl_y, &clipped, pill_text_style);
                }
                for x in (start_x + used)..end_x {
                    buf[(x, wl_y)].set_char('─').set_style(bar_style);
                }
            };

            if app.multi_user_columns && !shown_users.is_empty() {
                let wl_cols = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints(col_constraints.clone())
                    .split(Rect::new(ad_area.x + TIME_GUTTER_WIDTH, wl_y, grid_w, 1));
                for (ci, cal) in shown_users.iter().enumerate() {
                    let col = wl_cols[ci];
                    if ci > 0 {
                        buf[(col.x, wl_y)]
                            .set_char('│')
                            .set_style(Style::default().fg(theme.grid_line).bg(theme.surface));
                    }
                    if let Some((icon, label)) = day_work_locs
                        .iter()
                        .find(|e| e.calendar_id == cal.id)
                        .and_then(|e| e.working_location_badge())
                    {
                        let cx = col.x + u16::from(ci > 0);
                        let cw = col.width.saturating_sub(u16::from(ci > 0));
                        draw_wl_in_span(buf, cx, cw, icon, &label);
                    }
                }
            } else if let Some((icon, label)) = day_work_locs
                .first()
                .and_then(|e| e.working_location_badge())
            {
                draw_wl_in_span(buf, ad_area.x + TIME_GUTTER_WIDTH, grid_w, icon, &label);
            }
        }

        if all_day_event_row > 0 {
            let ad_y = ad_area.y + work_loc_rows;
            buf.set_string(
                ad_area.x,
                ad_y,
                " All  ",
                Style::default().bg(theme.surface).fg(theme.text_muted),
            );
            let mut x = ad_area.x + TIME_GUTTER_WIDTH;
            let max_x = ad_area.x + ad_area.width;
            let selected_key = app.selected_event().map(|e| (e.calendar_id.clone(), e.id.clone()));
            for ev in &all_day_events {
                if x >= max_x {
                    break;
                }
                let color = theme.color_for_event(ev.color_id.as_deref(), ev.calendar_color_index);
                let is_sel = selected_key
                    .as_ref()
                    .is_some_and(|(cid, eid)| cid == &ev.calendar_id && eid == &ev.id);
                let pill = if is_sel {
                    format!("▌ {}  ", ev.summary)
                } else {
                    format!("  {}  ", ev.summary)
                };
                let avail = (max_x - x) as usize;
                let text = clip_to_width(&pill, avail);
                let style = Style::default()
                    .bg(color)
                    .fg(theme.text_inverse)
                    .add_modifier(Modifier::BOLD);
                buf.set_string(x, ad_y, &text, style);
                if is_sel && avail >= 1 {
                    buf[(x, ad_y)].set_char('▌').set_style(
                        Style::default()
                            .bg(color)
                            .fg(theme.today_fg)
                            .add_modifier(Modifier::BOLD),
                    );
                }
                x += super::display_width(&text) as u16 + 1;
            }
        }
        let sep_y = ad_area.y + ad_area.height - 1;
        for sx in ad_area.x..ad_area.x + ad_area.width {
            buf[(sx, sep_y)]
                .set_char('─')
                .set_style(Style::default().fg(theme.grid_line).bg(theme.surface));
        }
    }

    // Hourly time grid (fixed rows_per_hour, e.g. 3 rows ~= 45px per hour)
    let grid_area = sections[2];
    let metrics = layout_calc::compute_time_grid_metrics(
        grid_area.height,
        app.scroll_hour,
        app.config.rows_per_hour,
    );
    let rows_per_hour = metrics.rows_per_hour;
    let visible_start_min = metrics.visible_start_min;
    let minutes_per_row = metrics.minutes_per_row;
    let visible_end_min = metrics.visible_end_min;

    let col_rects = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(col_constraints)
        .split(Rect::new(
            grid_area.x + TIME_GUTTER_WIDTH,
            grid_area.y,
            grid_w,
            grid_area.height,
        ));

    // Draw hour labels & grid lines across the entire grid height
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
        let line_style = Style::default().fg(theme.grid_line).bg(theme.background);
        for (i, col) in col_rects.iter().enumerate() {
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

    // Current time indicator
    if app.selected_date == app.today {
        let now = Local::now();
        let now_min = now.hour() * 60 + now.minute();
        if now_min >= visible_start_min && now_min < visible_end_min {
            let row = ((now_min - visible_start_min) as f32 / minutes_per_row) as u16;
            if row < grid_area.height {
                let y = grid_area.y + row;
                let style = Style::default()
                    .fg(theme.current_time_line)
                    .bg(theme.background);
                for x in (grid_area.x + TIME_GUTTER_WIDTH)
                    ..(grid_area.x + TIME_GUTTER_WIDTH + grid_w)
                {
                    let ch = if x == grid_area.x + TIME_GUTTER_WIDTH {
                        '●'
                    } else {
                        '━'
                    };
                    buf[(x, y)].set_char(ch).set_style(style);
                }
            }
        }
    }

    let selected_key = app.selected_event().map(|e| (e.calendar_id.clone(), e.id.clone()));

    if app.multi_user_columns && !shown_users.is_empty() {
        for (ci, cal) in shown_users.iter().enumerate() {
            let col = col_rects[ci];
            let cx = col.x + u16::from(ci > 0);
            let cw = col.width.saturating_sub(u16::from(ci > 0));
            let user_events: Vec<&CalendarEvent> = timed_events
                .iter()
                .copied()
                .filter(|e| e.calendar_id == cal.id)
                .collect();
            render_packed_column(
                buf,
                cx,
                cw,
                grid_area,
                visible_start_min,
                visible_end_min,
                minutes_per_row,
                &user_events,
                app,
                selected_key.as_ref(),
            );
        }
    } else {
        let col = col_rects[0];
        render_packed_column(
            buf,
            col.x,
            col.width,
            grid_area,
            visible_start_min,
            visible_end_min,
            minutes_per_row,
            &timed_events,
            app,
            selected_key.as_ref(),
        );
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

#[allow(clippy::too_many_arguments)]
fn render_packed_column(
    buf: &mut Buffer,
    content_x: u16,
    content_w: u16,
    grid_area: Rect,
    visible_start_min: u32,
    visible_end_min: u32,
    minutes_per_row: f32,
    events: &[&CalendarEvent],
    app: &App,
    selected_key: Option<&(String, String)>,
) {
    if content_w < 3 || events.is_empty() {
        return;
    }
    let theme = &app.theme;
    let positioned: Vec<PositionedEvent> = events
        .iter()
        .enumerate()
        .map(|(idx, ev)| {
            let (s, e) = layout_calc::event_minute_span_on_date(ev, app.selected_date);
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
        .max(content_w.min(3));

    for p in packed {
        let ev = events[p.index];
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
            .is_some_and(|(cid, eid)| cid == &ev.calendar_id && eid == &ev.id);
        render_event_card(
            buf,
            Rect::new(bx, y_start, card_w, y_end - y_start),
            ev,
            app,
            theme.background,
            is_sel,
            true,
        );
    }
}

fn render_preview_pane(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme;
    let block = Block::default()
        .title(Span::styled(
            " Event Preview [Enter: Full] ",
            Style::default()
                .fg(theme.text)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.border))
        .style(Style::default().bg(theme.popup_bg));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let Some(ev) = app.selected_event() else {
        frame.render_widget(
            Paragraph::new(Span::styled(
                " No event selected.",
                Style::default().fg(theme.text_muted),
            )),
            inner,
        );
        return;
    };

    let gemini_state = ev
        .meeting_code()
        .and_then(|c| app.gemini_cache.get(&c).cloned())
        .unwrap_or(if ev.has_meet() {
            GeminiNotesState::Unknown
        } else {
            GeminiNotesState::NotApplicable
        });

    let lines = detail_modal::build_detail_lines(ev, &gemini_state, app, false);
    let total_lines = lines.len();
    frame.render_widget(
        Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }),
        inner,
    );
    if total_lines > inner.height as usize {
        let mut sb_state = ScrollbarState::new(total_lines)
            .viewport_content_length(inner.height as usize)
            .position(0);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .style(Style::default().fg(theme.border));
        frame.render_stateful_widget(scrollbar, inner, &mut sb_state);
    }
}

fn fill_rect_bg(buf: &mut Buffer, rect: Rect, style: Style) {
    for y in rect.y..rect.y + rect.height {
        for x in rect.x..rect.x + rect.width {
            buf[(x, y)].set_char(' ').set_style(style);
        }
    }
}
