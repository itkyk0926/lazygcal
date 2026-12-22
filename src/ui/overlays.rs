use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
};

use crate::app::{
    AddUserModalState, App, ConfirmExternalGuestsState, ConfirmSendInvitesState, SearchState,
    ThemePickerState, WorkingLocationModalState,
};
use crate::config::{Theme, ThemePreset};
use crate::model::SendUpdates;

use super::{
    centered_fixed_rect, centered_rect, display_width, truncate_to_width, visible_text_input,
};

fn focus_scroll_offset(focus_row: usize, total_rows: usize, viewport_h: usize) -> u16 {
    if total_rows <= viewport_h || viewport_h == 0 {
        return 0;
    }
    let max_scroll = total_rows - viewport_h;
    if focus_row >= viewport_h {
        (focus_row + 1 - viewport_h).min(max_scroll) as u16
    } else {
        0
    }
}

fn render_vertical_scrollbar(
    frame: &mut Frame,
    area: Rect,
    total_rows: usize,
    scroll_y: u16,
    color: ratatui::style::Color,
) {
    let viewport_h = area.height as usize;
    if total_rows > viewport_h && viewport_h > 0 && area.width > 0 {
        let mut sb_state = ScrollbarState::new(total_rows)
            .viewport_content_length(viewport_h)
            .position(scroll_y as usize);
        let scrollbar =
            Scrollbar::new(ScrollbarOrientation::VerticalRight).style(Style::default().fg(color));
        frame.render_stateful_widget(scrollbar, area, &mut sb_state);
    }
}

pub fn render_help(frame: &mut Frame, area: Rect, app: &App, scroll: u16) {
    let theme = &app.theme;
    let modal_area = centered_rect(72, 80, area);
    frame.render_widget(Clear, modal_area);

    let block = Block::default()
        .title(Span::styled(
            " Keybindings (from ~/.config/lazygcal/key-binds.yaml) ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.border_focused))
        .style(Style::default().bg(theme.popup_bg).fg(theme.text));

    let inner = block.inner(modal_area);
    frame.render_widget(block, modal_area);

    let mut lines: Vec<Line<'static>> = Vec::new();
    for (section, entries) in app.keymap.help_entries() {
        lines.push(Line::from(Span::styled(
            format!(" {section}"),
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        )));
        for (keys, desc) in entries {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("   {keys:<20}"),
                    Style::default()
                        .fg(theme.warning)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(desc.to_string(), Style::default().fg(theme.text)),
            ]));
        }
        lines.push(Line::raw(""));
    }

    let total = lines.len();
    let max_scroll = total.saturating_sub(inner.height as usize) as u16;
    let clamped = scroll.min(max_scroll);

    frame.render_widget(Paragraph::new(lines).scroll((clamped, 0)), inner);
    if total > inner.height as usize {
        let mut sb_state = ScrollbarState::new(total).position(clamped as usize);
        frame.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .style(Style::default().fg(theme.border)),
            inner,
            &mut sb_state,
        );
    }
}

pub fn render_search(frame: &mut Frame, area: Rect, app: &App, search: &SearchState) {
    let theme = &app.theme;
    let modal_area = centered_fixed_rect(68, 18, area);
    frame.render_widget(Clear, modal_area);

    let block = Block::default()
        .title(Span::styled(
            " Search Events ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.border_focused))
        .style(Style::default().bg(theme.popup_bg).fg(theme.text));
    let inner = block.inner(modal_area);
    frame.render_widget(block, modal_area);

    let split = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(3),
        ])
        .split(inner);

    let max_w = (split[0].width as usize).saturating_sub(3);
    let (shown, cursor_col) = visible_text_input(&search.input, max_w);
    let prompt = format!(" / {shown}");
    frame.render_widget(
        Paragraph::new(Span::styled(
            prompt,
            Style::default()
                .fg(theme.text)
                .bg(theme.selected_bg)
                .add_modifier(Modifier::BOLD),
        )),
        split[0],
    );
    frame.set_cursor_position(Position::new(split[0].x + 3 + cursor_col, split[0].y));

    let matches = app.search_matches(&search.input.value);
    let sep = "─".repeat(split[1].width as usize);
    frame.render_widget(
        Paragraph::new(Span::styled(sep, Style::default().fg(theme.border))),
        split[1],
    );

    let mut lines = Vec::new();
    for (idx, ev) in matches.iter().enumerate() {
        let is_sel = idx == search.selected_idx;
        let bg = if is_sel {
            theme.selected_bg
        } else {
            theme.popup_bg
        };
        let color = theme.color_for_event(ev.color_id.as_deref(), ev.calendar_color_index);
        let date_str = ev.start.date().format("%Y-%m-%d").to_string();
        let time_str = ev.short_start_time(app.config.use_24h);
        let avail = (split[2].width as usize).saturating_sub(22);
        let title = truncate_to_width(&ev.summary, avail);
        lines.push(Line::from(vec![
            Span::styled(
                if is_sel { "▸ " } else { "  " },
                Style::default().bg(bg).fg(theme.accent),
            ),
            Span::styled("● ", Style::default().bg(bg).fg(color)),
            Span::styled(
                format!("{date_str} {time_str:<5} "),
                Style::default().bg(bg).fg(theme.text_muted),
            ),
            Span::styled(
                title,
                Style::default()
                    .bg(bg)
                    .fg(theme.text)
                    .add_modifier(if is_sel {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ),
        ]));
    }
    if matches.is_empty() {
        lines.push(Line::from(Span::styled(
            "  No matching events.",
            Style::default().fg(theme.text_muted),
        )));
    }
    let total = lines.len();
    let focus_row = if matches.is_empty() {
        0
    } else {
        search.selected_idx.min(matches.len() - 1)
    };
    let scroll_y = focus_scroll_offset(focus_row, total, split[2].height as usize);
    frame.render_widget(Paragraph::new(lines).scroll((scroll_y, 0)), split[2]);
    render_vertical_scrollbar(frame, split[2], total, scroll_y, theme.border);
}

pub fn render_confirm_delete(frame: &mut Frame, area: Rect, app: &App, title: &str) {
    let theme = &app.theme;
    let modal_h = 7u16.min(area.height.saturating_sub(2).max(3));
    let modal_area = centered_fixed_rect(54, modal_h, area);
    frame.render_widget(Clear, modal_area);

    let block = Block::default()
        .title(Span::styled(
            " Delete Event ",
            Style::default()
                .fg(theme.error)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.error))
        .style(Style::default().bg(theme.popup_bg).fg(theme.text));
    let inner = block.inner(modal_area);
    frame.render_widget(block, modal_area);

    let shown = truncate_to_width(title, inner.width.saturating_sub(4) as usize);
    let lines = vec![
        Line::raw(""),
        Line::from(Span::styled(
            format!(" Delete \"{shown}\"?"),
            Style::default().fg(theme.text).add_modifier(Modifier::BOLD),
        )),
        Line::raw(""),
        Line::from(vec![
            Span::raw(" "),
            Span::styled(
                "[y/Enter] Delete",
                Style::default()
                    .fg(theme.error)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("     "),
            Span::styled("[n/Esc] Cancel", Style::default().fg(theme.text_muted)),
        ]),
    ];
    let total = lines.len();
    frame.render_widget(Paragraph::new(lines), inner);
    render_vertical_scrollbar(frame, inner, total, 0, theme.border);
}

pub fn render_add_user_calendar(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    state: &AddUserModalState,
) {
    let theme = &app.theme;
    let modal_h = 15u16.min(area.height.saturating_sub(2).max(7));
    let modal_area = centered_fixed_rect(64, modal_h, area);
    frame.render_widget(Clear, modal_area);

    let block = Block::default()
        .title(Span::styled(
            " Add User Calendar ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.border_focused))
        .style(Style::default().bg(theme.popup_bg).fg(theme.text));
    let inner = block.inner(modal_area);
    frame.render_widget(block, modal_area);

    let split = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .split(inner);

    frame.render_widget(
        Paragraph::new(Span::styled(
            " Enter colleague email / name:",
            Style::default().fg(theme.text_muted),
        )),
        split[0],
    );

    let max_w = (split[1].width as usize).saturating_sub(1);
    let (shown, cursor_col) = visible_text_input(&state.input, max_w);
    let field = format!(" {shown}");
    frame.render_widget(
        Paragraph::new(Span::styled(
            field,
            Style::default()
                .bg(theme.selected_bg)
                .fg(theme.text)
                .add_modifier(Modifier::BOLD),
        )),
        split[1],
    );
    frame.set_cursor_position(Position::new(split[1].x + 1 + cursor_col, split[1].y));

    let sep = "─".repeat(split[2].width as usize);
    frame.render_widget(
        Paragraph::new(Span::styled(sep, Style::default().fg(theme.border))),
        split[2],
    );

    let candidates = app.add_user_candidates(&state.input.value);
    let is_loading = app.is_contact_search_loading(&state.input.value);
    let header_text = if is_loading {
        " Suggestions · searching..."
    } else {
        " Suggestions"
    };
    frame.render_widget(
        Paragraph::new(Span::styled(
            header_text,
            Style::default().fg(if is_loading {
                theme.accent
            } else {
                theme.text_muted
            }),
        )),
        split[3],
    );

    let mut lines: Vec<Line<'static>> = Vec::new();
    let total_w = split[4].width as usize;
    for (idx, cand) in candidates.iter().enumerate() {
        let is_sel = state.candidate_focused && idx == state.selected_idx.min(candidates.len() - 1);
        let bg = if is_sel {
            theme.selected_bg
        } else {
            theme.popup_bg
        };
        let tag = format!(" [{}]", cand.source_tag());
        let tag_w = tag.len();
        let label_w = total_w.saturating_sub(2 + tag_w + 1);
        let label = truncate_to_width(&cand.display_label(), label_w);
        let pad_len = label_w.saturating_sub(super::display_width(&label));
        lines.push(Line::from(vec![
            Span::styled(
                if is_sel { "▸ " } else { "  " },
                Style::default().bg(bg).fg(theme.accent),
            ),
            Span::styled(
                format!("{label}{}", " ".repeat(pad_len)),
                Style::default()
                    .bg(bg)
                    .fg(theme.text)
                    .add_modifier(if is_sel {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ),
            Span::styled(
                format!("{tag} "),
                Style::default().bg(bg).fg(theme.text_muted),
            ),
        ]));
    }
    if candidates.is_empty() {
        let empty_msg = if is_loading {
            "  Searching directory & contacts..."
        } else {
            "  No suggestions."
        };
        lines.push(Line::from(Span::styled(
            empty_msg,
            Style::default().fg(theme.text_muted),
        )));
    }
    let total = lines.len();
    let focus_row = if state.candidate_focused && !candidates.is_empty() {
        state.selected_idx.min(candidates.len() - 1)
    } else {
        0
    };
    let scroll_y = focus_scroll_offset(focus_row, total, split[4].height as usize);
    frame.render_widget(Paragraph::new(lines).scroll((scroll_y, 0)), split[4]);
    render_vertical_scrollbar(frame, split[4], total, scroll_y, theme.border);

    frame.render_widget(
        Paragraph::new(Span::styled(
            truncate_to_width(
                " [Tab] Fill  [↑/↓] Select  [Enter] Add  [Esc] Cancel",
                split[5].width as usize,
            ),
            Style::default().fg(theme.text_muted),
        )),
        split[5],
    );
}

pub fn render_working_location_modal(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    state: &WorkingLocationModalState,
) {
    let theme = &app.theme;
    let modal_h = 12u16.min(area.height.saturating_sub(2).max(5));
    let modal_area = centered_fixed_rect(54, modal_h, area);
    frame.render_widget(Clear, modal_area);

    let title = format!(" Working Location — {} ", state.date.format("%a, %b %-d"));
    let block = Block::default()
        .title(Span::styled(
            title,
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.border_focused))
        .style(Style::default().bg(theme.popup_bg).fg(theme.text));
    let inner = block.inner(modal_area);
    frame.render_widget(block, modal_area);

    let row_style = |idx: usize| -> (Style, &'static str) {
        if state.selected == idx {
            (
                Style::default()
                    .bg(theme.selected_bg)
                    .fg(theme.selected_fg)
                    .add_modifier(Modifier::BOLD),
                "▸ ",
            )
        } else {
            (
                Style::default().bg(theme.popup_bg).fg(theme.text),
                "  ",
            )
        }
    };

    let (s0, p0) = row_style(0);
    let (s1, p1) = row_style(1);
    let (s2, p2) = row_style(2);
    let (s3, p3) = row_style(3);

    let custom_prefix = format!("{p2}[3] ⌖ Custom: ");
    let prefix_w = display_width(&custom_prefix);
    let custom_max = (inner.width as usize).saturating_sub(prefix_w);
    let (custom_shown, custom_cursor) = if state.selected == 2 {
        let (vis, col) = visible_text_input(&state.custom_input, custom_max);
        (vis, Some(col))
    } else if state.custom_input.value.is_empty() {
        (truncate_to_width("(type label)", custom_max), None)
    } else {
        (truncate_to_width(&state.custom_input.value, custom_max), None)
    };

    let mut lines = vec![
        Line::raw(""),
        Line::from(Span::styled(format!("{p0}[1] ⌂ Home"), s0)),
        Line::from(Span::styled(format!("{p1}[2] ⌷ Office"), s1)),
        Line::from(Span::styled(format!("{custom_prefix}{custom_shown}"), s2)),
        Line::from(Span::styled(
            format!("{p3}[4] ✕ Clear working location"),
            if state.selected == 3 {
                s3.fg(theme.error)
            } else {
                s3
            },
        )),
        Line::raw(""),
    ];

    if let Some(ref err) = state.error {
        lines.push(Line::from(Span::styled(
            format!(" Error: {err}"),
            Style::default()
                .fg(theme.error)
                .add_modifier(Modifier::BOLD),
        )));
    } else {
        lines.push(Line::raw(""));
    }
    lines.push(Line::from(Span::styled(
        " [1-4/Enter] Apply   [↑/↓] Move   [Esc] Cancel",
        Style::default().fg(theme.text_muted),
    )));

    let total = lines.len();
    let focus_row = state.selected.min(3) + 1;
    let scroll_y = focus_scroll_offset(focus_row, total, inner.height as usize);
    frame.render_widget(Paragraph::new(lines).scroll((scroll_y, 0)), inner);
    render_vertical_scrollbar(frame, inner, total, scroll_y, theme.border);
    if let Some(col) = custom_cursor {
        let row = 3usize;
        let s = scroll_y as usize;
        if row >= s && row - s < inner.height as usize {
            let cx = inner.x.saturating_add(prefix_w as u16 + col);
            let cy = inner.y + (row - s) as u16;
            if cx < inner.x + inner.width {
                frame.set_cursor_position(Position::new(cx, cy));
            }
        }
    }
}

pub fn render_theme_picker(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    state: &ThemePickerState,
) {
    let theme = &app.theme;
    let modal_h = 15u16.min(area.height.saturating_sub(2).max(6));
    let modal_area = centered_fixed_rect(62, modal_h, area);
    frame.render_widget(Clear, modal_area);

    let block = Block::default()
        .title(Span::styled(
            " Switch Color Theme ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.border_focused))
        .style(Style::default().bg(theme.popup_bg).fg(theme.text));
    let inner = block.inner(modal_area);
    frame.render_widget(block, modal_area);

    let split = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(inner);

    let preview_keys = app.keymap.keys_display(crate::config::Action::PreviewTheme);
    frame.render_widget(
        Paragraph::new(Span::styled(
            truncate_to_width(
                &format!(" Select a preset (press {preview_keys} to preview):"),
                split[0].width as usize,
            ),
            Style::default().fg(theme.text_muted),
        )),
        split[0],
    );

    let mut lines: Vec<Line<'static>> = Vec::new();
    for (idx, preset) in ThemePreset::ALL.iter().enumerate() {
        let is_sel = idx == state.selected_idx;
        let is_orig = *preset == state.original_theme.preset;
        let is_preview = *preset == app.theme.preset && !is_orig;
        let bg = if is_sel {
            theme.selected_bg
        } else {
            theme.popup_bg
        };
        let fg = if is_sel {
            theme.selected_fg
        } else {
            theme.text
        };
        let label = preset.label();
        let label_pad = 21usize.saturating_sub(display_width(label));
        let (marker, marker_fg) = if is_preview {
            (" (preview)", theme.accent)
        } else if is_orig {
            (" (saved)  ", theme.text_muted)
        } else {
            ("          ", theme.text_muted)
        };
        let preview = Theme::from_preset(*preset);
        let swatch_colors = [
            preview.accent,
            preview.calendar_palette.get(1).copied().unwrap_or(preview.today_bg),
            preview.status_accepted,
            preview.current_time_line,
        ];
        let mut spans = vec![
            Span::styled(
                if is_sel { "▸ " } else { "  " },
                Style::default().bg(bg).fg(theme.accent),
            ),
            Span::styled(
                format!("[{}] ", idx + 1),
                Style::default()
                    .bg(bg)
                    .fg(if is_sel {
                        theme.accent
                    } else {
                        theme.text_muted
                    }),
            ),
            Span::styled(
                format!("{label}{}", " ".repeat(label_pad)),
                Style::default()
                    .bg(bg)
                    .fg(fg)
                    .add_modifier(if is_sel {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ),
            Span::styled(marker, Style::default().bg(bg).fg(marker_fg)),
            Span::styled("  ", Style::default().bg(bg)),
        ];
        for color in swatch_colors {
            spans.push(Span::styled("■ ", Style::default().bg(bg).fg(color)));
        }
        lines.push(Line::from(spans));
    }
    let total = lines.len();
    let scroll_y = focus_scroll_offset(
        state.selected_idx.min(ThemePreset::ALL.len() - 1),
        total,
        split[1].height as usize,
    );
    frame.render_widget(Paragraph::new(lines).scroll((scroll_y, 0)), split[1]);
    render_vertical_scrollbar(frame, split[1], total, scroll_y, theme.border);

    let sep = "─".repeat(split[2].width as usize);
    frame.render_widget(
        Paragraph::new(Span::styled(sep, Style::default().fg(theme.border))),
        split[2],
    );
    frame.render_widget(
        Paragraph::new(Span::styled(
            truncate_to_width(
                &format!(" [j/k] Move  [{preview_keys}] Preview  [Enter] Apply  [Esc] Cancel"),
                split[3].width as usize,
            ),
            Style::default().fg(theme.text_muted),
        )),
        split[3],
    );
}

pub fn render_confirm_send_invites(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    state: &ConfirmSendInvitesState,
) {
    let theme = &app.theme;
    let modal_h = 10u16.min(area.height.saturating_sub(2).max(5));
    let modal_area = centered_fixed_rect(62, modal_h, area);
    frame.render_widget(Clear, modal_area);

    let title = if state.is_new {
        " Send Invitation Emails? "
    } else {
        " Send Update Emails? "
    };
    let block = Block::default()
        .title(Span::styled(
            title,
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.border_focused))
        .style(Style::default().bg(theme.popup_bg).fg(theme.text));
    let inner = block.inner(modal_area);
    frame.render_widget(block, modal_area);

    let max_w = inner.width as usize;
    let guest_count = state.draft.attendees.len();
    let guest_label = if guest_count == 1 { "guest" } else { "guests" };
    let summary_text = format!(" {} ({guest_count} {guest_label})", state.draft.summary);
    let send_label = if state.is_new {
        "[1] Send invitation emails (s)"
    } else {
        "[1] Send update emails (s)"
    };
    let options = [
        send_label,
        "[2] Don't send emails (n)",
        "[3] Back to editor (Esc)",
    ];

    let mut lines: Vec<Line<'static>> = vec![
        Line::raw(""),
        Line::from(Span::styled(
            truncate_to_width(&summary_text, max_w),
            Style::default().fg(theme.text).add_modifier(Modifier::BOLD),
        )),
        Line::raw(""),
    ];
    for (idx, label) in options.iter().enumerate() {
        let is_sel = state.selected == idx;
        let bg = if is_sel {
            theme.selected_bg
        } else {
            theme.popup_bg
        };
        let fg = if is_sel {
            theme.selected_fg
        } else {
            theme.text
        };
        let prefix = if is_sel { "▸ " } else { "  " };
        lines.push(Line::from(vec![
            Span::styled(prefix, Style::default().bg(bg).fg(theme.accent)),
            Span::styled(
                truncate_to_width(label, max_w.saturating_sub(2)),
                Style::default()
                    .bg(bg)
                    .fg(fg)
                    .add_modifier(if is_sel {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ),
        ]));
    }
    lines.push(Line::raw(""));
    lines.push(Line::from(Span::styled(
        truncate_to_width(
            " [1-3/Enter] Select  [s] Send  [n] Don't send  [Esc] Back",
            max_w,
        ),
        Style::default().fg(theme.text_muted),
    )));

    let total = lines.len();
    let focus_row = 3 + state.selected.min(2);
    let scroll_y = focus_scroll_offset(focus_row, total, inner.height as usize);
    frame.render_widget(Paragraph::new(lines).scroll((scroll_y, 0)), inner);
    render_vertical_scrollbar(frame, inner, total, scroll_y, theme.border);
}

pub fn render_confirm_external_guests(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    state: &ConfirmExternalGuestsState,
) {
    let theme = &app.theme;
    let ext_shown = state.external_guests.len().min(3);
    let ext_overflow = state.external_guests.len().saturating_sub(ext_shown);
    let ext_rows = 1 + ext_shown + usize::from(ext_overflow > 0);
    let modal_h = ((11 + ext_rows) as u16).min(area.height.saturating_sub(2).max(5));
    let modal_area = centered_fixed_rect(66, modal_h, area);
    frame.render_widget(Clear, modal_area);

    let block = Block::default()
        .title(Span::styled(
            " ⚠ Guests from outside your organization ",
            Style::default()
                .fg(theme.warning)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(theme.warning))
        .style(Style::default().bg(theme.popup_bg).fg(theme.text));
    let inner = block.inner(modal_area);
    frame.render_widget(block, modal_area);

    let max_w = inner.width as usize;
    let mut lines: Vec<Line<'static>> = vec![Line::from(Span::styled(
        truncate_to_width(
            " The following guests are from outside your organization:",
            max_w,
        ),
        Style::default().fg(theme.text),
    ))];
    for email in state.external_guests.iter().take(ext_shown) {
        lines.push(Line::from(Span::styled(
            truncate_to_width(&format!("   • {email}"), max_w),
            Style::default()
                .fg(theme.warning)
                .add_modifier(Modifier::BOLD),
        )));
    }
    if ext_overflow > 0 {
        lines.push(Line::from(Span::styled(
            format!("   ... (+{ext_overflow} more)"),
            Style::default().fg(theme.text_muted),
        )));
    }

    let email_choice = match state.draft.send_updates {
        SendUpdates::All => "Send to all guests",
        SendUpdates::ExternalOnly => "External guests only",
        SendUpdates::None => "Don't send",
    };
    lines.push(Line::raw(""));
    lines.push(Line::from(Span::styled(
        truncate_to_width(" Are you sure you would like to invite them?", max_w),
        Style::default().fg(theme.text),
    )));
    lines.push(Line::from(Span::styled(
        truncate_to_width(&format!(" (Emails: {email_choice})"), max_w),
        Style::default().fg(theme.text_muted),
    )));
    lines.push(Line::raw(""));

    let options = [
        "[1] Continue editing (Esc)",
        "[2] Invite all guests (y)",
    ];
    let first_option_row = lines.len();
    for (idx, label) in options.iter().enumerate() {
        let is_sel = state.selected == idx;
        let bg = if is_sel {
            theme.selected_bg
        } else {
            theme.popup_bg
        };
        let fg = if is_sel {
            theme.selected_fg
        } else {
            theme.text
        };
        let prefix = if is_sel { "▸ " } else { "  " };
        lines.push(Line::from(vec![
            Span::styled(prefix, Style::default().bg(bg).fg(theme.accent)),
            Span::styled(
                truncate_to_width(label, max_w.saturating_sub(2)),
                Style::default()
                    .bg(bg)
                    .fg(fg)
                    .add_modifier(if is_sel {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ),
        ]));
    }

    lines.push(Line::raw(""));
    lines.push(Line::from(Span::styled(
        truncate_to_width(
            " [↑/↓] Move  [Enter] Select  [y] Invite all  [Esc] Edit",
            max_w,
        ),
        Style::default().fg(theme.text_muted),
    )));

    let total = lines.len();
    let focus_row = first_option_row + state.selected.min(1);
    let scroll_y = focus_scroll_offset(focus_row, total, inner.height as usize);
    frame.render_widget(Paragraph::new(lines).scroll((scroll_y, 0)), inner);
    render_vertical_scrollbar(frame, inner, total, scroll_y, theme.border);
}
