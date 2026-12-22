pub mod day_view;
pub mod detail_modal;
pub mod editor_modal;
pub mod month_view;
pub mod overlays;
pub mod sidebar;
pub mod week_view;

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::app::{ActiveModal, App, FocusPane};
use crate::config::Action;
use crate::config::theme::blend_color;
use crate::model::{CalendarEvent, ResponseStatus, ViewMode};

const SPINNER: [&str; 8] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧"];

pub fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let theme = &app.theme;

    // Fill background
    let bg_block = Block::default().style(Style::default().bg(theme.background).fg(theme.text));
    frame.render_widget(bg_block, area);

    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(4),
            Constraint::Length(1),
        ])
        .split(area);

    render_header(frame, root[0], app);

    let body_area = root[1];
    let is_narrow = body_area.width < crate::config::SIDEBAR_INLINE_MIN_WIDTH;
    let show_inline_sidebar = app.show_sidebar && !is_narrow;
    let show_drawer_sidebar = is_narrow && app.sidebar_drawer_open;
    if show_inline_sidebar {
        let sidebar_w = app.effective_sidebar_width(body_area.width);
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(sidebar_w), Constraint::Min(40)])
            .split(body_area);
        sidebar::render(frame, cols[0], app);
        render_main_view(frame, cols[1], app);
    } else {
        render_main_view(frame, body_area, app);
        if show_drawer_sidebar {
            let drawer_w = app.drawer_sidebar_width(body_area.width);
            let drawer_area = Rect::new(body_area.x, body_area.y, drawer_w, body_area.height);
            frame.render_widget(Clear, drawer_area);
            sidebar::render(frame, drawer_area, app);
        }
    }

    render_status_bar(frame, root[2], app);

    // Modals rendered last on top
    match &app.modal {
        ActiveModal::None => {}
        ActiveModal::Detail(ds) => {
            if let Some(ev) = app.event_by_key(&ds.calendar_id, &ds.event_id) {
                detail_modal::render_modal(frame, area, app, ev, ds);
            }
        }
        ActiveModal::Editor(editor) => editor_modal::render(frame, area, app, editor),
        ActiveModal::ConfirmDelete { title, .. } => {
            overlays::render_confirm_delete(frame, area, app, title);
        }
        ActiveModal::ConfirmSendInvites(state) => {
            overlays::render_confirm_send_invites(frame, area, app, state);
        }
        ActiveModal::ConfirmExternalGuests(state) => {
            overlays::render_confirm_external_guests(frame, area, app, state);
        }
        ActiveModal::AddUserCalendar(state) => {
            overlays::render_add_user_calendar(frame, area, app, state);
        }
        ActiveModal::WorkingLocation(state) => {
            overlays::render_working_location_modal(frame, area, app, state);
        }
        ActiveModal::ThemePicker(state) => {
            overlays::render_theme_picker(frame, area, app, state);
        }
        ActiveModal::Search(search) => overlays::render_search(frame, area, app, search),
        ActiveModal::Help { scroll } => overlays::render_help(frame, area, app, *scroll),
    }
}

fn render_main_view(frame: &mut Frame, area: Rect, app: &App) {
    match app.view_mode {
        ViewMode::Month => month_view::render(frame, area, app),
        ViewMode::Week => week_view::render(frame, area, app),
        ViewMode::Day => day_view::render(frame, area, app),
    }
}

fn render_header(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme;
    let title = format!(" lazygcal  │  {} ", app.format_date_range_title());

    let mode_tab = |mode: ViewMode, key: &str| -> Span<'static> {
        let label = format!(" [{key}] {} ", mode.label());
        if app.view_mode == mode {
            Span::styled(
                label,
                Style::default()
                    .bg(theme.today_bg)
                    .fg(theme.today_fg)
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            Span::styled(label, Style::default().fg(theme.text_muted))
        }
    };

    let mut left_spans = vec![
        Span::styled(
            " 🗓 ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            title,
            Style::default()
                .fg(theme.text)
                .add_modifier(Modifier::BOLD),
        ),
    ];
    if app.backend.is_demo() {
        left_spans.push(Span::styled(
            " DEMO ",
            Style::default()
                .bg(theme.warning)
                .fg(theme.text_inverse)
                .add_modifier(Modifier::BOLD),
        ));
    }
    if app.in_flight > 0 {
        let sp = SPINNER[app.spinner_tick % SPINNER.len()];
        left_spans.push(Span::styled(
            format!("  {sp} syncing"),
            Style::default().fg(theme.accent),
        ));
    }

    let tabs = vec![
        mode_tab(ViewMode::Month, "1"),
        Span::raw(" "),
        mode_tab(ViewMode::Week, "2"),
        Span::raw(" "),
        mode_tab(ViewMode::Day, "3"),
        Span::raw(" "),
    ];

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(20), Constraint::Length(34)])
        .split(area);

    frame.render_widget(
        Paragraph::new(Line::from(left_spans)).style(Style::default().bg(theme.surface)),
        cols[0],
    );
    frame.render_widget(
        Paragraph::new(Line::from(tabs))
            .alignment(Alignment::Right)
            .style(Style::default().bg(theme.surface)),
        cols[1],
    );
}

fn render_status_bar(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme;
    let hints = match (&app.modal, app.focus) {
        (ActiveModal::Detail(_), _) => format!(
            "{}:Scroll  {}:Meet  {}:Gemini  Y/N/M:RSVP  {}:Edit  {}:Del  {}:Close",
            "j/k",
            app.keymap.first_key(Action::JoinMeet),
            app.keymap.first_key(Action::ToggleGeminiNotes),
            app.keymap.first_key(Action::DetailEditEvent),
            app.keymap.first_key(Action::DetailDeleteEvent),
            app.keymap.first_key(Action::DetailClose),
        ),
        (ActiveModal::Editor(_), _) => "Tab:Next  Shift+Tab:Prev  Space:Toggle  Ctrl+s:Save  Esc:Cancel".into(),
        (ActiveModal::Search(_), _) => "Type:Filter  ↑/↓:Select  Enter:Open  Esc:Close".into(),
        (ActiveModal::Help { .. }, _) => "j/k:Scroll  Esc/q/?:Close".into(),
        (ActiveModal::ConfirmDelete { .. }, _) => "y/Enter:Delete  n/Esc:Cancel".into(),
        (ActiveModal::ConfirmSendInvites(_), _) => {
            "s/1:Send  n/2:Don't send  ↑/↓:Move  Enter:Confirm  Esc:Back".into()
        }
        (ActiveModal::ConfirmExternalGuests(_), _) => {
            "↑/↓:Move  Enter:Select  y/2:Invite all  Esc/1:Continue editing".into()
        }
        (ActiveModal::AddUserCalendar(_), _) => "Tab:Fill  ↑/↓:Select  Enter:Add  Esc:Cancel".into(),
        (ActiveModal::WorkingLocation(_), _) => "1-4/Enter:Apply  ↑/↓:Move  Esc:Cancel".into(),
        (ActiveModal::ThemePicker(_), _) => format!(
            "j/k/↑/↓:Move  1-9:Jump  {}:Preview  Enter:Apply  Esc:Cancel",
            app.keymap.keys_display(Action::PreviewTheme)
        ),
        (ActiveModal::None, FocusPane::Sidebar) => {
            if app.is_narrow_terminal() {
                "j/k:Move  Space:Toggle  a:Add User  x:Remove  Esc/b:Close  ?:Help".to_string()
            } else {
                "j/k:Move  Space:Toggle  a:Add User  x:Remove  Tab:Calendar  ?:Help  q:Quit"
                    .to_string()
            }
        }
        (ActiveModal::None, FocusPane::Calendar) => {
            let extra = if app.view_mode == ViewMode::Day {
                "  v:Users"
            } else {
                ""
            };
            format!(
                "h/j/k/l:Move  J/K:Scroll  H/L:Period  n/p:Event  Enter:Detail  c:New  e:Edit  x:Del  W:Loc  T:Theme  /:Search  b:Sidebar{extra}  ?:Help"
            )
        }
    };

    if let Some(ref toast) = app.toast {
        let fg = if toast.is_error {
            theme.error
        } else {
            theme.success
        };
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
            .split(area);
        let msg = truncate_to_width(&format!(" {}", toast.text), cols[0].width as usize);
        frame.render_widget(
            Paragraph::new(Span::styled(
                msg,
                Style::default().fg(fg).add_modifier(Modifier::BOLD),
            ))
            .style(Style::default().bg(theme.surface)),
            cols[0],
        );
        let right = truncate_to_width(&format!("{hints} "), cols[1].width as usize);
        frame.render_widget(
            Paragraph::new(Span::styled(right, Style::default().fg(theme.text_muted)))
                .alignment(Alignment::Right)
                .style(Style::default().bg(theme.surface)),
            cols[1],
        );
    } else {
        let line = truncate_to_width(&format!(" {hints}"), area.width as usize);
        frame.render_widget(
            Paragraph::new(Span::styled(line, Style::default().fg(theme.text_muted)))
                .style(Style::default().bg(theme.surface)),
            area,
        );
    }
}

/// Returns the terminal display width of `s` according to Unicode East Asian Width rules.
pub fn display_width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

/// Safely truncates `s` to fit within `max_width` terminal columns without splitting UTF-8 or
/// overflowing wide CJK glyphs. Appends `…` when truncated and `max_width >= 2`.
pub fn truncate_to_width(s: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }
    let cleaned = s.replace(['\n', '\r'], " ");
    if UnicodeWidthStr::width(cleaned.as_str()) <= max_width {
        return cleaned;
    }
    if max_width == 1 {
        return "…".to_string();
    }
    let limit = max_width - 1;
    let mut out = String::new();
    let mut width = 0;
    for ch in cleaned.chars() {
        let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
        if width + cw > limit {
            break;
        }
        out.push(ch);
        width += cw;
    }
    out.push('…');
    out
}

/// Safely clips `s` to fit within `max_width` terminal columns without appending an ellipsis,
/// matching Google Calendar's clean edge clipping behavior.
pub fn clip_to_width(s: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }
    let cleaned = s.replace(['\n', '\r'], " ");
    let mut out = String::new();
    let mut width = 0;
    for ch in cleaned.chars() {
        let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
        if width + cw > max_width {
            break;
        }
        out.push(ch);
        width += cw;
    }
    out
}

/// Returns a horizontally scrolled slice of `input` fitting within `max_width` terminal columns
/// along with the hardware cursor column offset (`0..max_width`) for accurate CJK/IME placement.
pub fn visible_text_input(
    input: &crate::app::editor::TextInput,
    max_width: usize,
) -> (String, u16) {
    if max_width == 0 {
        return (String::new(), 0);
    }
    let byte_idx = input.byte_index(input.cursor_chars);
    let left_raw = input.value[..byte_idx].replace(['\n', '\r'], " ");
    let right_raw = input.value[byte_idx..].replace(['\n', '\r'], " ");

    // Reserve 1 column for the terminal cursor at the end of the input.
    let left_budget = max_width.saturating_sub(1);
    let mut left_rev: Vec<char> = Vec::new();
    let mut left_width = 0usize;
    for ch in left_raw.chars().rev() {
        let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
        if left_width + cw > left_budget {
            break;
        }
        left_rev.push(ch);
        left_width += cw;
    }
    left_rev.reverse();

    let mut out: String = left_rev.into_iter().collect();
    let mut total_width = left_width;
    for ch in right_raw.chars() {
        let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
        if total_width + cw > max_width {
            break;
        }
        out.push(ch);
        total_width += cw;
    }

    (out, left_width as u16)
}

/// Renders a flat Google Calendar-style event card with half-block top/bottom padding (`▄`/`▀`),
/// 1-col left padding, bold title, clean hard-clipping without ellipsis, and a crisp left `▌`
/// focus bar (never underlined). Awaiting/declined invites use a muted tint with the same flat geometry.
pub fn render_event_card(
    buf: &mut Buffer,
    rect: Rect,
    ev: &CalendarEvent,
    app: &App,
    cell_bg: Color,
    is_sel: bool,
    show_calendar_name: bool,
) {
    let bx = rect.x;
    let y_start = rect.y;
    let card_w = rect.width;
    let card_h = rect.height;
    if card_w == 0 || card_h == 0 {
        return;
    }

    let theme = &app.theme;
    let ev_color = theme.color_for_event(ev.color_id.as_deref(), ev.calendar_color_index);
    let is_unaccepted = matches!(
        ev.my_response_status(),
        Some(ResponseStatus::NeedsAction | ResponseStatus::Declined)
    );
    let title_str = if show_calendar_name && ev.has_meet() {
        format!("{} [Meet]", ev.summary)
    } else {
        ev.summary.clone()
    };
    let time_range = ev.formatted_time_range(app.config.use_24h);
    let short_time = ev.short_start_time(app.config.use_24h);
    let loc_opt = ev.effective_location();

    let card_bg = if is_sel {
        blend_color(Color::Rgb(255, 255, 255), ev_color, 0.16)
    } else if is_unaccepted {
        blend_color(ev_color, cell_bg, 0.35)
    } else {
        ev_color
    };
    let fg_color = if !is_sel && is_unaccepted {
        theme.text
    } else {
        theme.text_inverse
    };
    let fill_style = Style::default().bg(card_bg).fg(fg_color);
    let title_style = Style::default()
        .bg(card_bg)
        .fg(fg_color)
        .add_modifier(Modifier::BOLD);
    let meta_style = Style::default().bg(card_bg).fg(fg_color);
    let accent_style = Style::default()
        .bg(card_bg)
        .fg(theme.today_fg)
        .add_modifier(Modifier::BOLD);
    let cap_style = Style::default().fg(card_bg).bg(cell_bg);
    let accent_w = u16::from(is_sel && card_w >= 4);

    if card_h >= 3 && card_w >= 3 {
        let y_bottom = y_start + card_h - 1;

        // Top and bottom flush half-block caps for seamless vertical padding.
        for x in bx..bx + card_w {
            buf[(x, y_start)].set_char('▄').set_style(cap_style);
            buf[(x, y_bottom)].set_char('▀').set_style(cap_style);
        }

        // Solid middle rows
        for y in (y_start + 1)..y_bottom {
            for x in bx..bx + card_w {
                buf[(x, y)].set_char(' ').set_style(fill_style);
            }
            if accent_w > 0 {
                buf[(bx, y)].set_char('▌').set_style(accent_style);
            }
        }

        let pad_left = accent_w + u16::from(card_w >= 6);
        let pad_right = u16::from(card_w >= 8);
        let tx = bx + pad_left;
        let tw = card_w.saturating_sub(pad_left + pad_right) as usize;
        if tw == 0 {
            return;
        }

        let inner_h = card_h - 2;
        if inner_h == 1 {
            let y = y_start + 1;
            let title_w = display_width(&title_str);
            let range_w = display_width(&time_range);
            let short_w = display_width(&short_time);
            if title_w + 2 + range_w <= tw {
                buf.set_string(tx, y, &title_str, title_style);
                buf.set_string(tx + (title_w as u16) + 2, y, &time_range, meta_style);
            } else if title_w + 2 + short_w <= tw {
                buf.set_string(tx, y, &title_str, title_style);
                buf.set_string(tx + (title_w as u16) + 2, y, &short_time, meta_style);
            } else {
                buf.set_string(tx, y, clip_to_width(&title_str, tw), title_style);
            }
        } else if inner_h == 2 {
            buf.set_string(tx, y_start + 1, clip_to_width(&title_str, tw), title_style);
            let line2 = match loc_opt {
                Some(ref loc) => format!("{time_range}, {loc}"),
                None => time_range,
            };
            buf.set_string(tx, y_start + 2, clip_to_width(&line2, tw), meta_style);
        } else {
            buf.set_string(tx, y_start + 1, clip_to_width(&title_str, tw), title_style);
            buf.set_string(tx, y_start + 2, clip_to_width(&time_range, tw), meta_style);
            if let Some(ref loc) = loc_opt {
                buf.set_string(tx, y_start + 3, clip_to_width(loc, tw), meta_style);
                if inner_h >= 4 && show_calendar_name {
                    buf.set_string(
                        tx,
                        y_start + 4,
                        clip_to_width(&ev.calendar_name, tw),
                        meta_style,
                    );
                }
            } else if show_calendar_name {
                buf.set_string(
                    tx,
                    y_start + 3,
                    clip_to_width(&ev.calendar_name, tw),
                    meta_style,
                );
            }
        }
        return;
    }

    // Compact solid card (1-2 rows or ultra-narrow)
    for y in y_start..y_start + card_h {
        for x in bx..bx + card_w {
            buf[(x, y)].set_char(' ').set_style(fill_style);
        }
        if accent_w > 0 {
            buf[(bx, y)].set_char('▌').set_style(accent_style);
        }
    }

    let pad_left = accent_w + u16::from(card_w >= 6);
    let pad_right = u16::from(card_w >= 8);
    let tx = bx + pad_left;
    let tw = card_w.saturating_sub(pad_left + pad_right) as usize;
    if tw == 0 {
        return;
    }

    if card_h == 1 {
        let title_w = display_width(&title_str);
        let short_w = display_width(&short_time);
        if title_w + 2 + short_w <= tw {
            buf.set_string(tx, y_start, &title_str, title_style);
            buf.set_string(tx + (title_w as u16) + 2, y_start, &short_time, meta_style);
        } else {
            buf.set_string(tx, y_start, clip_to_width(&title_str, tw), title_style);
        }
    } else {
        buf.set_string(tx, y_start, clip_to_width(&title_str, tw), title_style);
        buf.set_string(tx, y_start + 1, clip_to_width(&time_range, tw), meta_style);
    }
}

pub fn pad_to_width(s: &str, target_width: usize) -> String {
    let t = truncate_to_width(s, target_width);
    let w = display_width(&t);
    if w < target_width {
        format!("{t}{}", " ".repeat(target_width - w))
    } else {
        t
    }
}

pub fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_v = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_v[1])[1]
}

pub fn centered_fixed_rect(width: u16, height: u16, r: Rect) -> Rect {
    let w = width.min(r.width.saturating_sub(2)).max(10);
    let h = height.min(r.height.saturating_sub(2)).max(5);
    let x = r.x + (r.width.saturating_sub(w)) / 2;
    let y = r.y + (r.height.saturating_sub(h)) / 2;
    Rect::new(x, y, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_to_width_handles_cjk_and_tiny_widths() {
        assert_eq!(truncate_to_width("FY26 DEV 伊藤チーム週次会", 0), "");
        assert_eq!(truncate_to_width("FY26 DEV 伊藤チーム週次会", 1), "…");
        let t = truncate_to_width("FY26 DEV 伊藤チーム週次会", 14);
        assert!(display_width(&t) <= 14);
        assert!(t.ends_with('…'));
        assert_eq!(truncate_to_width("会議", 4), "会議");
        assert_eq!(truncate_to_width("会議", 3), "会…");
    }

    #[test]
    fn clip_to_width_clips_cleanly_without_ellipsis() {
        assert_eq!(clip_to_width("FY26 DEV 伊藤チーム週次会", 0), "");
        let c = clip_to_width("FY26 DEV 伊藤チーム週次会", 14);
        assert!(display_width(&c) <= 14);
        assert!(!c.contains('…'));
        assert_eq!(clip_to_width("FY26 DEV 伊藤チーム週次会", 14), "FY26 DEV 伊藤");
        assert_eq!(clip_to_width("会議", 3), "会");
        assert_eq!(clip_to_width("Hello world", 5), "Hello");
    }

    #[test]
    fn visible_text_input_tracks_cjk_display_width_and_scrolls_window() {
        use crate::app::editor::TextInput;

        let empty = TextInput::new("");
        assert_eq!(visible_text_input(&empty, 20), ("".into(), 0));

        let end_cjk = TextInput::new("【山田】有給");
        assert_eq!(visible_text_input(&end_cjk, 20), ("【山田】有給".into(), 12));

        let mut mid_cjk = TextInput::new("【山田】有給");
        mid_cjk.cursor_chars = 4; // right after "】"
        assert_eq!(visible_text_input(&mid_cjk, 20), ("【山田】有給".into(), 8));

        let mut scrolled = TextInput::new("あいうえおかきくけ");
        scrolled.cursor_chars = 8; // before "け"
        assert_eq!(visible_text_input(&scrolled, 10), ("おかきくけ".into(), 8));
    }
}
