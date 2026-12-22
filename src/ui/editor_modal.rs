use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
};

use crate::app::App;
use crate::app::editor::{EditorField, EventEditorState, TextInput};
use crate::model::RoomAvailability;

use super::{centered_fixed_rect, display_width, truncate_to_width, visible_text_input};

pub fn render(frame: &mut Frame, area: Rect, app: &App, editor: &EventEditorState) {
    let theme = &app.theme;
    let is_rooms_focused = editor.enable_rooms && editor.active_field == EditorField::Rooms;
    let is_guests_focused = editor.active_field == EditorField::Guests;
    let (room_cands, room_loading) = if is_rooms_focused {
        (
            app.room_candidates(editor),
            app.is_room_free_busy_loading(editor),
        )
    } else {
        (Vec::new(), false)
    };
    let (guest_cands, guest_loading) = if is_guests_focused {
        let query = editor.guests.value.trim();
        let loading = !query.is_empty() && app.is_contact_search_loading(query);
        (app.guest_candidates(editor), loading)
    } else {
        (Vec::new(), false)
    };
    let show_room_ac = is_rooms_focused;
    let show_guest_ac = is_guests_focused && (!guest_cands.is_empty() || guest_loading);
    let show_room_input = editor.enable_rooms
        && (is_rooms_focused || editor.room_list.is_empty() || !editor.rooms.value.is_empty());
    let show_guest_input =
        is_guests_focused || editor.guest_list.is_empty() || !editor.guests.value.is_empty();

    let max_modal_h = area.height.saturating_sub(2).max(8).min(area.height);
    let base_fixed_rows = if editor.all_day { 9usize } else { 11usize };
    let input_rows = usize::from(show_room_input) + usize::from(show_guest_input);
    let show_ac = show_room_ac || show_guest_ac;
    let is_short = area.height < 24;
    let (shown_room_rows, shown_guest_rows, ac_cand_cap, rem_for_ac, ac_block_rows) = if is_short {
        let r = if editor.enable_rooms {
            editor.room_list.len().min(4)
        } else {
            0
        };
        let g = editor.guest_list.len().min(6);
        let cap = if show_ac { 4 } else { 0 };
        let ac_rows = if show_room_ac {
            if room_cands.is_empty() {
                1
            } else {
                1 + room_cands.len().min(cap)
            }
        } else if show_guest_ac {
            1 + guest_cands.len().min(cap)
        } else {
            0
        };
        (r, g, cap, 5usize, ac_rows)
    } else {
        let avail_extra =
            (max_modal_h.saturating_sub(4) as usize).saturating_sub(base_fixed_rows + input_rows);
        let active_cands_empty = if show_room_ac {
            room_cands.is_empty()
        } else if show_guest_ac {
            guest_cands.is_empty()
        } else {
            true
        };
        let min_ac = if show_ac {
            (if active_cands_empty { 1 } else { 2 }).min(avail_extra)
        } else {
            0
        };
        let list_budget = avail_extra.saturating_sub(min_ac);
        let room_want = if editor.enable_rooms {
            editor.room_list.len().min(4)
        } else {
            0
        };
        let guest_want = editor.guest_list.len().min(8);
        let (r, g) = if is_guests_focused {
            let g = guest_want.min(list_budget);
            let r = room_want.min(list_budget.saturating_sub(g));
            (r, g)
        } else {
            let r = room_want.min(list_budget);
            let g = guest_want.min(list_budget.saturating_sub(r));
            (r, g)
        };
        let rem = avail_extra.saturating_sub(r + g);
        let cap = if show_ac {
            rem.saturating_sub(1).min(4)
        } else {
            0
        };
        let ac_rows = if show_room_ac {
            if room_cands.is_empty() {
                usize::from(rem > 0)
            } else {
                1 + room_cands.len().min(cap)
            }
        } else if show_guest_ac {
            1 + guest_cands.len().min(cap)
        } else {
            0
        };
        (r, g, cap, rem, ac_rows)
    };
    let desired_h =
        ((base_fixed_rows + input_rows + shown_room_rows + shown_guest_rows + ac_block_rows + 4)
            as u16)
            .max(if is_short { 8 } else { 22 })
            .min(max_modal_h);
    let modal_area = centered_fixed_rect(72, desired_h, area);
    frame.render_widget(Clear, modal_area);

    let title = if editor.editing_event.is_some() {
        " Edit Event "
    } else {
        " New Event "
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

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(4), Constraint::Length(2)])
        .split(inner);

    let label_w = 15usize;
    let val_w = layout[0].width.saturating_sub(label_w as u16 + 4) as usize;
    let input_x = layout[0].x + (label_w as u16) + 4;
    let mut raw_cursor: Option<(u16, usize)> = None;
    let mut focus_start_row: Option<usize> = None;
    let mut focus_end_row: Option<usize> = None;
    let mut lines: Vec<Line<'static>> = Vec::new();
    let push_input = |lines: &mut Vec<Line<'static>>,
                      raw_cursor: &mut Option<(u16, usize)>,
                      focus_start: &mut Option<usize>,
                      focus_end: &mut Option<usize>,
                      label: &str,
                      input: &TextInput,
                      active: bool| {
        let row_idx = lines.len();
        let (line, col) = input_line(label, input, active, theme, label_w, val_w);
        if active {
            *focus_start = Some(row_idx);
            *focus_end = Some(row_idx);
        }
        if let Some(c) = col {
            *raw_cursor = Some((input_x + c, row_idx));
        }
        lines.push(line);
    };

    let cal_suffix = if editor.editing_event.is_none() {
        "  (←/→)"
    } else {
        ""
    };
    if editor.active_field == EditorField::Calendar {
        focus_start_row = Some(lines.len());
        focus_end_row = Some(lines.len());
    }
    lines.push(field_line(
        "Calendar",
        &format!("{}{cal_suffix}", editor.selected_calendar_name()),
        editor.active_field == EditorField::Calendar,
        theme,
        label_w,
        val_w,
    ));
    push_input(
        &mut lines,
        &mut raw_cursor,
        &mut focus_start_row,
        &mut focus_end_row,
        "Title *",
        &editor.title,
        editor.active_field == EditorField::Title,
    );
    if editor.active_field == EditorField::AllDay {
        focus_start_row = Some(lines.len());
        focus_end_row = Some(lines.len());
    }
    lines.push(bool_line(
        "All day",
        editor.all_day,
        editor.active_field == EditorField::AllDay,
        theme,
        label_w,
    ));
    push_input(
        &mut lines,
        &mut raw_cursor,
        &mut focus_start_row,
        &mut focus_end_row,
        "Start Date",
        &editor.start_date,
        editor.active_field == EditorField::StartDate,
    );
    if !editor.all_day {
        push_input(
            &mut lines,
            &mut raw_cursor,
            &mut focus_start_row,
            &mut focus_end_row,
            "Start Time",
            &editor.start_time,
            editor.active_field == EditorField::StartTime,
        );
    }
    push_input(
        &mut lines,
        &mut raw_cursor,
        &mut focus_start_row,
        &mut focus_end_row,
        "End Date",
        &editor.end_date,
        editor.active_field == EditorField::EndDate,
    );
    if !editor.all_day {
        push_input(
            &mut lines,
            &mut raw_cursor,
            &mut focus_start_row,
            &mut focus_end_row,
            "End Time",
            &editor.end_time,
            editor.active_field == EditorField::EndTime,
        );
    }
    push_input(
        &mut lines,
        &mut raw_cursor,
        &mut focus_start_row,
        &mut focus_end_row,
        "Location",
        &editor.location,
        editor.active_field == EditorField::Location,
    );
    if editor.enable_rooms {
        if !editor.room_list.is_empty() && shown_room_rows > 0 {
            let hidden = editor.room_list.len().saturating_sub(shown_room_rows);
            let mut row_idx = 0usize;
            if hidden > 0 {
                let overflow_count = hidden + 1;
                let lbl = format!("{:>label_w$}", "Rooms");
                lines.push(Line::from(vec![
                    Span::raw("  "),
                    Span::styled(lbl, Style::default().fg(theme.text_muted)),
                    Span::raw("  "),
                    Span::styled(
                        truncate_to_width(&format!("... (+{overflow_count} more)"), val_w),
                        Style::default().fg(theme.text_muted),
                    ),
                ]));
                row_idx += 1;
            }
            let start_idx = if hidden > 0 { hidden + 1 } else { 0 };
            for room in &editor.room_list[start_idx..] {
                let lbl = if row_idx == 0 {
                    format!("{:>label_w$}", "Rooms")
                } else {
                    " ".repeat(label_w)
                };
                lines.push(Line::from(vec![
                    Span::raw("  "),
                    Span::styled(lbl, Style::default().fg(theme.text_muted)),
                    Span::raw("  "),
                    Span::styled(
                        truncate_to_width(&format!("• {}", room.label()), val_w),
                        Style::default().fg(theme.text),
                    ),
                ]));
                row_idx += 1;
            }
        }
        if show_room_input {
            let input_label = if editor.room_list.is_empty() {
                "Rooms"
            } else {
                "Add Room"
            };
            if is_rooms_focused && editor.rooms.value.is_empty() && !editor.room_list.is_empty() {
                let row_idx = lines.len();
                focus_start_row = Some(row_idx);
                focus_end_row = Some(row_idx);
                raw_cursor = Some((input_x, row_idx));
                let lbl = format!("{input_label:>label_w$}");
                let hint = " (Backspace: remove last)";
                lines.push(Line::from(vec![
                    Span::styled("▸ ", Style::default().fg(theme.accent)),
                    Span::styled(lbl, Style::default().fg(theme.accent)),
                    Span::raw("  "),
                    Span::styled(" ", Style::default().bg(theme.selected_bg).fg(theme.text)),
                    Span::styled(
                        truncate_to_width(hint, val_w.saturating_sub(1)),
                        Style::default().fg(theme.text_muted),
                    ),
                ]));
            } else {
                push_input(
                    &mut lines,
                    &mut raw_cursor,
                    &mut focus_start_row,
                    &mut focus_end_row,
                    input_label,
                    &editor.rooms,
                    is_rooms_focused,
                );
            }
        }
        if show_room_ac && (is_short || rem_for_ac > 0) {
            let indent = " ".repeat(label_w + 4);
            let query = editor.rooms.value.trim();
            if room_cands.is_empty() && !room_loading {
                let hint = if !query.is_empty() {
                    format!("{indent}No matching rooms")
                } else {
                    format!("{indent}No known rooms (add 'rooms' in config.yaml or enter email)")
                };
                lines.push(Line::from(Span::styled(
                    truncate_to_width(&hint, layout[0].width as usize),
                    Style::default().fg(theme.text_muted),
                )));
            } else {
                let ac_hdr = if room_loading {
                    format!("{indent}Rooms · checking availability...  [↓/↑] Move")
                } else if editor.room_ac_active || !query.is_empty() {
                    format!("{indent}Rooms  [↓/↑] Move  [Enter/Tab] Add")
                } else {
                    format!("{indent}Rooms  [↓] Select  [Tab] Next")
                };
                lines.push(Line::from(Span::styled(
                    truncate_to_width(&ac_hdr, layout[0].width as usize),
                    Style::default().fg(if room_loading {
                        theme.accent
                    } else {
                        theme.text_muted
                    }),
                )));
                for (idx, cand) in room_cands.iter().take(ac_cand_cap).enumerate() {
                    let is_sel = !room_cands.is_empty()
                        && idx == editor.room_ac_selected.min(room_cands.len() - 1);
                    let is_active_sel = editor.room_ac_active && is_sel;
                    let bg = if is_active_sel {
                        theme.selected_bg
                    } else {
                        theme.popup_bg
                    };
                    let prefix = if is_active_sel {
                        "▸ "
                    } else if is_sel {
                        "› "
                    } else {
                        "  "
                    };
                    let (badge, badge_color) = match app.room_availability(editor, &cand.email) {
                        RoomAvailability::Free => (" [Free]", theme.status_accepted),
                        RoomAvailability::Busy => (" [Busy]", theme.status_declined),
                        RoomAvailability::Unknown if room_loading => (" [...]", theme.text_muted),
                        RoomAvailability::Unknown => (" [?]", theme.text_muted),
                    };
                    let avail = val_w.saturating_sub(2 + badge.len());
                    let label = truncate_to_width(&cand.display_label(), avail);
                    let pad_len = avail.saturating_sub(display_width(&label));
                    lines.push(Line::from(vec![
                        Span::raw(indent.clone()),
                        Span::styled(prefix, Style::default().bg(bg).fg(theme.accent)),
                        Span::styled(
                            format!("{label}{}", " ".repeat(pad_len)),
                            Style::default()
                                .bg(bg)
                                .fg(theme.text)
                                .add_modifier(if is_active_sel {
                                    Modifier::BOLD
                                } else {
                                    Modifier::empty()
                                }),
                        ),
                        Span::styled(badge, Style::default().bg(bg).fg(badge_color)),
                    ]));
                }
            }
            focus_end_row = Some(lines.len().saturating_sub(1));
        }
    }
    if !editor.guest_list.is_empty() && shown_guest_rows > 0 {
        let hidden = editor.guest_list.len().saturating_sub(shown_guest_rows);
        let mut row_idx = 0usize;
        if hidden > 0 {
            let overflow_count = hidden + 1;
            let lbl = format!("{:>label_w$}", "Guests");
            lines.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(lbl, Style::default().fg(theme.text_muted)),
                Span::raw("  "),
                Span::styled(
                    truncate_to_width(&format!("... (+{overflow_count} more)"), val_w),
                    Style::default().fg(theme.text_muted),
                ),
            ]));
            row_idx += 1;
        }
        let start_idx = if hidden > 0 { hidden + 1 } else { 0 };
        for email in &editor.guest_list[start_idx..] {
            let lbl = if row_idx == 0 {
                format!("{:>label_w$}", "Guests")
            } else {
                " ".repeat(label_w)
            };
            lines.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(lbl, Style::default().fg(theme.text_muted)),
                Span::raw("  "),
                Span::styled(
                    truncate_to_width(&format!("• {email}"), val_w),
                    Style::default().fg(theme.text),
                ),
            ]));
            row_idx += 1;
        }
    }
    if show_guest_input {
        let input_label = if editor.guest_list.is_empty() {
            "Guests"
        } else {
            "Add Guest"
        };
        if is_guests_focused && editor.guests.value.is_empty() && !editor.guest_list.is_empty() {
            let row_idx = lines.len();
            focus_start_row = Some(row_idx);
            focus_end_row = Some(row_idx);
            raw_cursor = Some((input_x, row_idx));
            let lbl = format!("{input_label:>label_w$}");
            let hint = " (Backspace: remove last)";
            lines.push(Line::from(vec![
                Span::styled("▸ ", Style::default().fg(theme.accent)),
                Span::styled(lbl, Style::default().fg(theme.accent)),
                Span::raw("  "),
                Span::styled(" ", Style::default().bg(theme.selected_bg).fg(theme.text)),
                Span::styled(
                    truncate_to_width(hint, val_w.saturating_sub(1)),
                    Style::default().fg(theme.text_muted),
                ),
            ]));
        } else {
            push_input(
                &mut lines,
                &mut raw_cursor,
                &mut focus_start_row,
                &mut focus_end_row,
                input_label,
                &editor.guests,
                is_guests_focused,
            );
        }
    }
    if show_guest_ac {
        let indent = " ".repeat(label_w + 4);
        let ac_hdr = if guest_loading && !guest_cands.is_empty() {
            format!("{indent}Suggestions · searching...  [↓/↑] Move")
        } else if guest_loading {
            format!("{indent}Suggestions · searching...")
        } else if editor.guest_ac_active {
            format!("{indent}Suggestions  [↓/↑] Move  [Enter/Tab] Add")
        } else {
            format!("{indent}Suggestions  [↓/↑] Move  [Tab] Add")
        };
        lines.push(Line::from(Span::styled(
            truncate_to_width(&ac_hdr, layout[0].width as usize),
            Style::default().fg(if guest_loading {
                theme.accent
            } else {
                theme.text_muted
            }),
        )));
        for (idx, cand) in guest_cands.iter().take(ac_cand_cap).enumerate() {
            let is_sel = !guest_cands.is_empty()
                && idx == editor.guest_ac_selected.min(guest_cands.len() - 1);
            let is_active_sel = editor.guest_ac_active && is_sel;
            let bg = if is_active_sel {
                theme.selected_bg
            } else {
                theme.popup_bg
            };
            let prefix = if is_active_sel {
                "▸ "
            } else if is_sel {
                "› "
            } else {
                "  "
            };
            let tag = format!(" [{}]", cand.source_tag());
            let avail = val_w.saturating_sub(2 + tag.len());
            let label = truncate_to_width(&cand.display_label(), avail);
            let pad_len = avail.saturating_sub(display_width(&label));
            lines.push(Line::from(vec![
                Span::raw(indent.clone()),
                Span::styled(prefix, Style::default().bg(bg).fg(theme.accent)),
                Span::styled(
                    format!("{label}{}", " ".repeat(pad_len)),
                    Style::default()
                        .bg(bg)
                        .fg(theme.text)
                        .add_modifier(if is_active_sel {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                ),
                Span::styled(tag, Style::default().bg(bg).fg(theme.text_muted)),
            ]));
        }
        focus_end_row = Some(lines.len().saturating_sub(1));
    }
    if editor.active_field == EditorField::AddMeet {
        focus_start_row = Some(lines.len());
        focus_end_row = Some(lines.len());
    }
    lines.push(bool_line(
        "Google Meet",
        editor.add_meet,
        editor.active_field == EditorField::AddMeet,
        theme,
        label_w,
    ));
    push_input(
        &mut lines,
        &mut raw_cursor,
        &mut focus_start_row,
        &mut focus_end_row,
        "Notice (min)",
        &editor.reminder,
        editor.active_field == EditorField::Reminder,
    );
    push_input(
        &mut lines,
        &mut raw_cursor,
        &mut focus_start_row,
        &mut focus_end_row,
        "Description",
        &editor.description,
        editor.active_field == EditorField::Description,
    );

    let viewport_h = layout[0].height as usize;
    let total_rows = lines.len();
    let scroll_y = if total_rows <= viewport_h || viewport_h == 0 {
        0
    } else {
        let max_scroll = total_rows - viewport_h;
        let mut s = 0usize;
        if let (Some(fs), Some(fe)) = (focus_start_row, focus_end_row) {
            if fe >= viewport_h {
                s = fe + 1 - viewport_h;
            }
            if fs < s {
                s = fs;
            }
        }
        s.min(max_scroll)
    };

    frame.render_widget(
        Paragraph::new(lines).scroll((scroll_y as u16, 0)),
        layout[0],
    );
    if total_rows > viewport_h && viewport_h > 0 {
        let mut sb_state = ScrollbarState::new(total_rows)
            .viewport_content_length(viewport_h)
            .position(scroll_y);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .style(Style::default().fg(theme.border));
        frame.render_stateful_widget(scrollbar, layout[0], &mut sb_state);
    }
    if let Some((cx, row_idx)) = raw_cursor
        && row_idx >= scroll_y
        && row_idx - scroll_y < viewport_h
    {
        frame.set_cursor_position(Position::new(cx, layout[0].y + (row_idx - scroll_y) as u16));
    }

    let mut footer_lines = Vec::new();
    if let Some(ref err) = editor.error {
        footer_lines.push(Line::from(Span::styled(
            format!(" Error: {err}"),
            Style::default()
                .fg(theme.error)
                .add_modifier(Modifier::BOLD),
        )));
    } else {
        footer_lines.push(Line::raw(""));
    }
    footer_lines.push(Line::from(Span::styled(
        truncate_to_width(
            " [Ctrl+s] Save  [Enter] Save/Toggle  [Tab/S-Tab] Field  [Esc] Cancel",
            layout[1].width as usize,
        ),
        Style::default().fg(theme.text_muted),
    )));
    frame.render_widget(Paragraph::new(footer_lines), layout[1]);
}

fn field_line(
    label: &str,
    value: &str,
    active: bool,
    theme: &crate::config::Theme,
    label_w: usize,
    val_w: usize,
) -> Line<'static> {
    let lbl = format!("{label:>label_w$}");
    let bg = if active {
        theme.selected_bg
    } else {
        theme.popup_bg
    };
    Line::from(vec![
        Span::styled(
            if active { "▸ " } else { "  " },
            Style::default().fg(theme.accent),
        ),
        Span::styled(
            lbl,
            Style::default().fg(if active {
                theme.accent
            } else {
                theme.text_muted
            }),
        ),
        Span::raw("  "),
        Span::styled(
            truncate_to_width(value, val_w),
            Style::default()
                .bg(bg)
                .fg(theme.text)
                .add_modifier(if active {
                    Modifier::BOLD
                } else {
                    Modifier::empty()
                }),
        ),
    ])
}

fn bool_line(
    label: &str,
    checked: bool,
    active: bool,
    theme: &crate::config::Theme,
    label_w: usize,
) -> Line<'static> {
    let lbl = format!("{label:>label_w$}");
    let box_txt = if checked { "[x] Yes" } else { "[ ] No" };
    let bg = if active {
        theme.selected_bg
    } else {
        theme.popup_bg
    };
    Line::from(vec![
        Span::styled(
            if active { "▸ " } else { "  " },
            Style::default().fg(theme.accent),
        ),
        Span::styled(
            lbl,
            Style::default().fg(if active {
                theme.accent
            } else {
                theme.text_muted
            }),
        ),
        Span::raw("  "),
        Span::styled(
            format!(" {box_txt} (Space) "),
            Style::default()
                .bg(bg)
                .fg(if checked { theme.success } else { theme.text })
                .add_modifier(if active {
                    Modifier::BOLD
                } else {
                    Modifier::empty()
                }),
        ),
    ])
}

fn input_line(
    label: &str,
    input: &TextInput,
    active: bool,
    theme: &crate::config::Theme,
    label_w: usize,
    val_w: usize,
) -> (Line<'static>, Option<u16>) {
    let lbl = format!("{label:>label_w$}");
    let bg = if active {
        theme.selected_bg
    } else {
        theme.popup_bg
    };
    let (shown, cursor_col) = if active {
        let (vis, col) = visible_text_input(input, val_w);
        let text = if vis.is_empty() {
            " ".to_string()
        } else {
            vis
        };
        (text, Some(col))
    } else {
        (truncate_to_width(&input.value, val_w), None)
    };
    let line = Line::from(vec![
        Span::styled(
            if active { "▸ " } else { "  " },
            Style::default().fg(theme.accent),
        ),
        Span::styled(
            lbl,
            Style::default().fg(if active {
                theme.accent
            } else {
                theme.text_muted
            }),
        ),
        Span::raw("  "),
        Span::styled(shown, Style::default().bg(bg).fg(theme.text)),
    ]);
    (line, cursor_col)
}
