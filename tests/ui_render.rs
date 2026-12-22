use std::sync::Arc;

use chrono::{Duration, NaiveDate};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

use lazygcal::api::CalendarBackend;
use lazygcal::api::demo::DemoBackend;
use lazygcal::app::editor::EventEditorState;
use lazygcal::app::{ActiveModal, App, DetailState, SearchState};
use lazygcal::config::{AppConfig, Keymap, Theme};
use lazygcal::model::{GeminiNotesState, ViewMode};
use lazygcal::ui;

async fn setup_demo_app() -> App {
    let today = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
    let backend: Arc<dyn CalendarBackend> = Arc::new(DemoBackend::for_date(today));
    let mut app = App::new(
        AppConfig::default(),
        Theme::default(),
        Keymap::default(),
        backend.clone(),
        vec![],
    );
    app.today = today;
    app.selected_date = today;
    app.calendars = backend.list_calendars().await.unwrap();
    let min = chrono::Utc::now() - Duration::days(30);
    let max = chrono::Utc::now() + Duration::days(30);
    for cal in &app.calendars {
        let page = backend
            .fetch_events(&cal.id, &cal.summary, cal.color_index, min, max)
            .await
            .unwrap();
        app.events.extend(page.events);
    }
    app.ensure_valid_selection();
    app
}

use unicode_width::UnicodeWidthStr;

fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
    let buf = terminal.backend().buffer();
    let mut out = String::new();
    for y in 0..buf.area.height {
        let mut x = 0u16;
        while x < buf.area.width {
            let sym = buf[(x, y)].symbol();
            out.push_str(sym);
            let w = UnicodeWidthStr::width(sym).max(1) as u16;
            x += w;
        }
        out.push('\n');
    }
    out
}

#[tokio::test]
async fn renders_month_week_day_and_multi_user_grids_at_both_sizes() {
    let mut app = setup_demo_app().await;

    for (w, h) in [(140u16, 42u16), (80u16, 24u16)] {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();

        app.view_mode = ViewMode::Month;
        terminal.draw(|f| ui::draw(f, &app)).unwrap();
        let text = buffer_text(&terminal);
        assert!(text.contains("Mon") && text.contains("Sun"), "month headers missing at {w}x{h}");
        assert!(text.contains("December 2026"), "month title missing at {w}x{h}");

        app.view_mode = ViewMode::Week;
        app.multi_user_columns = false;
        terminal.draw(|f| ui::draw(f, &app)).unwrap();
        let text = buffer_text(&terminal);
        assert!(text.contains("08:00") && text.contains("12:00"), "week grid hours missing at {w}x{h}");

        app.view_mode = ViewMode::Day;
        app.multi_user_columns = false;
        terminal.draw(|f| ui::draw(f, &app)).unwrap();
        let text = buffer_text(&terminal);
        assert!(text.contains("Unified Timeline"), "day unified label missing at {w}x{h}");

        app.multi_user_columns = true;
        terminal.draw(|f| ui::draw(f, &app)).unwrap();
        let text = buffer_text(&terminal);
        assert!(text.contains("Multi-User Columns"), "multi-user label missing at {w}x{h}");
    }
}

#[tokio::test]
async fn renders_event_detail_modal_with_all_requested_fields() {
    let mut app = setup_demo_app().await;
    let weekly = app
        .events
        .iter()
        .find(|e| e.id == "demo-team-weekly")
        .unwrap()
        .clone();

    app.selected_event_key = Some((weekly.calendar_id.clone(), weekly.id.clone()));
    app.modal = ActiveModal::Detail(DetailState {
        event_id: weekly.id.clone(),
        calendar_id: weekly.calendar_id.clone(),
        scroll: 0,
        gemini_state: GeminiNotesState::Off,
    });

    let mut terminal = Terminal::new(TestBackend::new(140, 42)).unwrap();
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let top_text = buffer_text(&terminal);

    for expected in [
        "FY26 DEV 伊藤チーム週次会",
        "Wednesday, December 23",
        "12:00 – 13:00",
        "Weekly on Wednesday, until Mar 31, 2027",
        "Join with Google Meet",
        "meet.google.com/xyz-demo-abc",
        "Join by phone",
        "+81 3-5555-0100",
        "123 456 789 0123#",
        "More phone numbers",
        "Turn on Gemini meeting notes",
        "会議室A-Huddle (12人)",
        "1 room",
        "5 guests",
        "伊藤誠",
        "Organizer",
        "Notice",
        "10 minutes before",
        "Going?",
        "Y: Yes",
        "N: No",
        "M: Maybe",
    ] {
        assert!(
            top_text.contains(expected),
            "Detail modal missing '{expected}'. Rendered:\n{top_text}"
        );
    }

    if let ActiveModal::Detail(ref mut ds) = app.modal {
        ds.scroll = 10;
    }
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let scrolled_text = buffer_text(&terminal);
    assert!(
        scrolled_text.contains("Edited by"),
        "Detail modal missing 'Edited by' when scrolled. Rendered:\n{scrolled_text}"
    );
}

#[tokio::test]
async fn renders_editor_help_search_and_sidebar_overlays() {
    let mut app = setup_demo_app().await;
    let mut terminal = Terminal::new(TestBackend::new(140, 42)).unwrap();

    // Sidebar visible
    app.show_sidebar = true;
    app.modal = ActiveModal::None;
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    assert!(buffer_text(&terminal).contains("Calendars & Users"));

    // Editor modal
    let editor = EventEditorState::new_event(&app.calendars, app.today, 10);
    app.modal = ActiveModal::Editor(Box::new(editor));
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let ed_text = buffer_text(&terminal);
    assert!(ed_text.contains("New Event") && ed_text.contains("Google Meet"));

    // Help modal (top + scrolled)
    app.modal = ActiveModal::Help { scroll: 0 };
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let help_text = buffer_text(&terminal);
    assert!(help_text.contains("key-binds.yaml") && help_text.contains("Global"));

    app.modal = ActiveModal::Help { scroll: 40 };
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let help_scrolled = buffer_text(&terminal);
    assert!(help_scrolled.contains("Toggle Gemini meeting notes"));

    // Search popup
    app.modal = ActiveModal::Search(SearchState {
        input: lazygcal::app::editor::TextInput::new("Standup"),
        selected_idx: 0,
    });
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let search_text = buffer_text(&terminal);
    assert!(search_text.contains("Search Events") && search_text.contains("Daily Engineering Standup"));
}

#[tokio::test]
async fn move_down_and_up_cycle_events_in_week_and_day_and_fallback_on_empty_day() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut app = setup_demo_app().await;
    let day_events: Vec<(String, String)> = app
        .events_on_date(app.selected_date)
        .into_iter()
        .map(|e| (e.calendar_id.clone(), e.id.clone()))
        .collect();
    assert!(day_events.len() >= 3);

    for mode in [ViewMode::Week, ViewMode::Day] {
        app.view_mode = mode;
        app.selected_event_key = Some(day_events[0].clone());

        app.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
        assert_eq!(app.selected_event_key.as_ref(), Some(&day_events[1]));

        app.handle_key_event(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        assert_eq!(app.selected_event_key.as_ref(), Some(&day_events[2]));

        app.handle_key_event(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::NONE));
        assert_eq!(app.selected_event_key.as_ref(), Some(&day_events[1]));

        app.handle_key_event(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
        assert_eq!(app.selected_event_key.as_ref(), Some(&day_events[0]));
    }

    // Empty day falls back to hour stepping in Week/Day.
    let empty_day = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
    assert!(app.events_on_date(empty_day).is_empty());
    app.selected_date = empty_day;
    app.view_mode = ViewMode::Week;
    app.selected_hour = 8;
    app.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
    assert_eq!(app.selected_hour, 9);
    app.handle_key_event(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::NONE));
    assert_eq!(app.selected_hour, 8);

    // Month view keeps ±7 day navigation on j/k.
    app.selected_date = app.today;
    app.view_mode = ViewMode::Month;
    app.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
    assert_eq!(app.selected_date, app.today + Duration::days(7));
    app.handle_key_event(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::NONE));
    assert_eq!(app.selected_date, app.today);
}

#[tokio::test]
async fn week_and_day_views_use_fixed_3_rows_per_hour_and_fill_bottom_row() {
    for (w, h) in [(140u16, 42u16), (140u16, 65u16)] {
        let mut app = setup_demo_app().await;
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();

        for mode in [ViewMode::Week, ViewMode::Day] {
            app.view_mode = mode;
            app.scroll_hour = 8;
            terminal.draw(|f| ui::draw(f, &app)).unwrap();

            let buf = terminal.backend().buffer();
            // Find rows containing "08:00" and "09:00" in the time gutter and confirm fixed 3-row spacing.
            let mut row_08 = None;
            let mut row_09 = None;
            for y in 1..h - 1 {
                let mut gutter = String::new();
                for x in 27..33 {
                    gutter.push_str(buf[(x, y)].symbol());
                }
                if gutter.contains("08:00") {
                    row_08 = Some(y);
                } else if gutter.contains("09:00") {
                    row_09 = Some(y);
                }
            }
            let (r8, r9) = (
                row_08.expect("missing 08:00 label"),
                row_09.expect("missing 09:00 label"),
            );
            assert_eq!(
                r9 - r8,
                3,
                "expected fixed 3 rows/hour between 08:00 and 09:00 in {mode:?} at {w}x{h}"
            );

            // Confirm bottom row inside the grid border is populated (never left blank).
            let bottom_grid_y = h - 3;
            let mut has_grid_content = false;
            for x in 32..w.saturating_sub(2) {
                let cell = &buf[(x, bottom_grid_y)];
                if cell.symbol() != " " || cell.bg != app.theme.background {
                    has_grid_content = true;
                    break;
                }
            }
            assert!(
                has_grid_content,
                "bottom grid row y={bottom_grid_y} was completely empty in {mode:?} at {w}x{h}"
            );
        }
    }
}

#[tokio::test]
async fn solid_cards_clip_without_ellipsis_have_padding_and_no_underline() {
    use ratatui::style::Modifier;

    let mut app = setup_demo_app().await;
    let target = app
        .events
        .iter()
        .find(|e| e.id == "demo-design-review")
        .unwrap()
        .clone();
    app.selected_event_key = Some((target.calendar_id.clone(), target.id.clone()));
    app.scroll_hour = 12;

    let mut terminal = Terminal::new(TestBackend::new(140, 42)).unwrap();

    for mode in [ViewMode::Week, ViewMode::Day] {
        app.view_mode = mode;
        app.modal = ActiveModal::None;
        terminal.draw(|f| ui::draw(f, &app)).unwrap();

        let buf = terminal.backend().buffer();
        for y in 1..40 {
            for x in 26..139 {
                assert!(
                    !buf[(x, y)].modifier.contains(Modifier::UNDERLINED),
                    "unexpected UNDERLINED modifier at ({x}, {y}) in {mode:?}: {:?}",
                    buf[(x, y)]
                );
            }
        }
    }

    // Check flush half-block caps and clean clipping without ellipsis or corner glyphs inside Week grid cells.
    app.view_mode = ViewMode::Week;
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let week_text = buffer_text(&terminal);
    assert!(
        week_text.contains('▄') && week_text.contains('▀'),
        "expected flush half-block top/bottom caps (▄ ▀) in Week view"
    );
    let buf = terminal.backend().buffer();
    for y in 5..39 {
        for x in 33..138 {
            let sym = buf[(x, y)].symbol();
            assert_ne!(
                sym, "…",
                "expected hard clipping without ellipsis inside Week grid at ({x}, {y})"
            );
            for ch in ["▗", "▖", "▝", "▘", "╭", "╮", "╰", "╯"] {
                assert_ne!(
                    sym, ch,
                    "unexpected corner glyph {ch} inside Week grid card area at ({x}, {y})"
                );
            }
        }
    }

    // Verify seamless block-element top/bottom caps, '▌' focus bar, left padding space,
    // and Title + Time on adjacent rows for focused 5-row card in Day view.
    app.view_mode = ViewMode::Day;
    app.multi_user_columns = false;
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let buf = terminal.backend().buffer();

    let mut found_title_pos = None;
    for y in 2..40 {
        let mut row_str = String::new();
        let mut x = 26u16;
        while x < 100 {
            let sym = buf[(x, y)].symbol();
            row_str.push_str(sym);
            x += UnicodeWidthStr::width(sym).max(1) as u16;
        }
        if let Some(col_offset) = row_str.find("TUI Design") {
            let mut screen_x = 26u16;
            let mut bytes = 0usize;
            while bytes < col_offset {
                let sym = buf[(screen_x, y)].symbol();
                bytes += sym.len();
                screen_x += UnicodeWidthStr::width(sym).max(1) as u16;
            }
            found_title_pos = Some((screen_x, y));
            break;
        }
    }

    let (tx, ty) = found_title_pos.expect("expected 'TUI Design' card title in Day view");
    let card_bg = buf[(tx, ty)].bg;
    assert_eq!(
        buf[(tx, ty - 1)].symbol(),
        "▄",
        "expected top half-block cap above title for seamless top padding"
    );
    assert_eq!(buf[(tx, ty - 1)].fg, card_bg);
    assert_eq!(buf[(tx, ty - 1)].bg, app.theme.background);
    assert_eq!(
        buf[(tx - 2, ty - 1)].symbol(),
        "▄",
        "expected flush top-left half-block cap"
    );
    assert_eq!(buf[(tx - 2, ty - 1)].fg, card_bg);
    assert_eq!(
        buf[(tx - 1, ty)].symbol(),
        " ",
        "expected left inner padding space before card title"
    );
    assert_eq!(buf[(tx - 1, ty)].bg, card_bg);
    assert_eq!(
        buf[(tx - 2, ty)].symbol(),
        "▌",
        "expected crisp left focus bar immediately left of padding"
    );
    assert_eq!(buf[(tx - 2, ty)].bg, card_bg);
    assert_eq!(buf[(tx, ty + 1)].bg, card_bg);
    let mut found_bottom_cap = false;
    for dy in 2..=6 {
        if ty + dy < 40 && buf[(tx, ty + dy)].symbol() == "▀" {
            assert_eq!(buf[(tx, ty + dy)].fg, card_bg);
            assert_eq!(buf[(tx - 2, ty + dy)].symbol(), "▀");
            assert_eq!(buf[(tx - 2, ty + dy)].fg, card_bg);
            found_bottom_cap = true;
            break;
        }
    }
    assert!(found_bottom_cap, "expected flush bottom half-block cap (▀)");
}

#[tokio::test]
async fn week_view_second_all_day_row_does_not_collide_with_separator() {
    use lazygcal::model::{CalendarEvent, EventTime};

    let mut app = setup_demo_app().await;
    let second_all_day = CalendarEvent {
        id: "demo-allday-telecan".into(),
        calendar_id: "primary".into(),
        calendar_name: "山田太郎 (My Calendar)".into(),
        calendar_color_index: 0,
        summary: "テレカン".into(),
        description: None,
        location: None,
        start: EventTime::AllDay(app.selected_date),
        end: EventTime::AllDay(app.selected_date + Duration::days(1)),
        html_link: None,
        color_id: Some("2".into()),
        creator: None,
        organizer: None,
        updated: None,
        attendees: vec![],
        conference: None,
        reminders_use_default: false,
        reminders_overrides: vec![],
        resolved_reminders: vec![],
        recurrence: vec![],
        recurring_event_id: None,
        event_type: lazygcal::model::EventType::Default,
        working_location: None,
    };
    app.events.push(second_all_day);
    app.view_mode = ViewMode::Week;
    app.selected_event_key = Some(("primary".into(), "demo-allday-telecan".into()));

    let mut terminal = Terminal::new(TestBackend::new(140, 42)).unwrap();
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let buf = terminal.backend().buffer();

    // Locate the 2nd all-day event ("テレカン") and verify padding + separator separation.
    let mut found = None;
    for y in 2..8 {
        let mut row_str = String::new();
        let mut x = 26u16;
        while x < 139 {
            let sym = buf[(x, y)].symbol();
            row_str.push_str(sym);
            x += UnicodeWidthStr::width(sym).max(1) as u16;
        }
        if let Some(byte_off) = row_str.find("テレカン") {
            let mut sx = 26u16;
            let mut bytes = 0usize;
            while bytes < byte_off {
                let sym = buf[(sx, y)].symbol();
                bytes += sym.len();
                sx += UnicodeWidthStr::width(sym).max(1) as u16;
            }
            found = Some((sx, y));
            break;
        }
    }

    let (tx, ty) = found.expect("expected 2nd all-day event 'テレカン' in Week view");
    let ev_bg = buf[(tx, ty)].bg;
    assert_eq!(buf[(tx - 2, ty)].symbol(), "▌");
    assert_eq!(buf[(tx - 2, ty)].bg, ev_bg);
    assert_eq!(
        buf[(tx - 1, ty)].symbol(),
        " ",
        "expected left padding space (not '─') between '▌' and text"
    );
    assert_eq!(buf[(tx - 1, ty)].bg, ev_bg);
    // Trailing cell right after "テレカン" (width 8) must still carry event bg, not separator '─'.
    assert_eq!(buf[(tx + 8, ty)].symbol(), " ");
    assert_eq!(buf[(tx + 8, ty)].bg, ev_bg);
    // Separator row sits cleanly on the row below the 2nd all-day event.
    assert_eq!(buf[(tx, ty + 1)].symbol(), "─");
}

#[tokio::test]
async fn renders_dedicated_working_location_row_in_week_and_day_views() {
    let mut app = setup_demo_app().await;
    let mut terminal = Terminal::new(TestBackend::new(140, 42)).unwrap();

    // Week view: "Loc" row sits above "All" row with Home spanning Tue–Wed and Office on Thu.
    app.view_mode = ViewMode::Week;
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let text = buffer_text(&terminal);
    let loc_line = text
        .lines()
        .find(|l| l.contains(" Loc "))
        .expect("expected dedicated 'Loc' row in Week view");
    let all_line = text
        .lines()
        .find(|l| l.contains(" All "))
        .expect("expected 'All' row below 'Loc' row in Week view");
    assert!(
        loc_line.contains("⌂ Home") && loc_line.contains("⌷ Office"),
        "expected Home and Office badges on Loc row, got: {loc_line}"
    );
    assert!(
        !all_line.contains("Home") && !all_line.contains("Office"),
        "working locations must not appear on All-day event row, got: {all_line}"
    );

    // Day view: "Loc" row renders above "All" row.
    app.view_mode = ViewMode::Day;
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let day_text = buffer_text(&terminal);
    let day_loc = day_text
        .lines()
        .find(|l| l.contains(" Loc "))
        .expect("expected dedicated 'Loc' row in Day view");
    assert!(
        day_loc.contains("⌂ Home"),
        "expected '⌂ Home' badge on Day Loc row, got: {day_loc}"
    );
}

#[tokio::test]
async fn working_location_modal_switches_and_clears_via_w_command() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut app = setup_demo_app().await;
    let mut terminal = Terminal::new(TestBackend::new(140, 42)).unwrap();

    // Press W -> opens modal listing Home, Office, Custom, Clear.
    app.view_mode = ViewMode::Day;
    app.handle_key_event(KeyEvent::new(KeyCode::Char('W'), KeyModifiers::SHIFT));
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let modal_text = buffer_text(&terminal);
    for expected in ["Working Location", "Home", "Office", "Custom", "Clear working location"] {
        assert!(modal_text.contains(expected), "modal missing '{expected}'");
    }

    // Press '2' -> switches today's working location from Home to Office.
    app.handle_key_event(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE));
    tokio::task::yield_now().await;
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    app.poll_bg_results();
    assert!(matches!(app.modal, ActiveModal::None));
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let after_office = buffer_text(&terminal);
    let day_loc = after_office
        .lines()
        .find(|l| l.contains(" Loc "))
        .expect("expected Loc row after switching to Office");
    assert!(
        day_loc.contains("⌷ Office"),
        "expected '⌷ Office' after pressing 2, got: {day_loc}"
    );

    // Press W -> '4' -> clears today's working location.
    app.handle_key_event(KeyEvent::new(KeyCode::Char('W'), KeyModifiers::SHIFT));
    app.handle_key_event(KeyEvent::new(KeyCode::Char('4'), KeyModifiers::NONE));
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    app.poll_bg_results();
    assert!(app.working_locations_on_date(app.selected_date).is_empty());
}

#[tokio::test]
async fn add_user_calendar_modal_supports_hybrid_autocomplete_and_adds_email() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use lazygcal::app::FocusPane;

    let mut app = setup_demo_app().await;
    app.focus = FocusPane::Sidebar;
    app.handle_key_event(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
    assert!(matches!(app.modal, ActiveModal::AddUserCalendar(_)));

    // Initial state excludes already-listed calendars (ito/watanabe) and shows local attendee.
    let mut terminal_wide = Terminal::new(TestBackend::new(140, 42)).unwrap();
    let mut terminal_small = Terminal::new(TestBackend::new(80, 24)).unwrap();
    for term in [&mut terminal_wide, &mut terminal_small] {
        term.draw(|f| ui::draw(f, &app)).unwrap();
        let text = buffer_text(term);
        assert!(text.contains("Add User Calendar"));
        assert!(text.contains("Suggestions"));
        assert!(text.contains("小林蓮 <kobayashi@example.com>"));
        assert!(text.contains("[Cal]"));
    }

    // Type CJK local hit ("小林") -> instant 0ms match.
    for ch in ['小', '林'] {
        app.handle_key_event(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
    }
    terminal_wide.draw(|f| ui::draw(f, &app)).unwrap();
    let local_text = buffer_text(&terminal_wide);
    assert!(local_text.contains("小林蓮 <kobayashi@example.com>"));

    // Replace input with "sato" -> debounce -> remote People API hit.
    app.handle_key_event(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    app.handle_key_event(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    for ch in ['s', 'a', 't', 'o'] {
        app.handle_key_event(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
    }
    tokio::time::sleep(std::time::Duration::from_millis(230)).await;
    app.tick_contact_search();
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    app.poll_bg_results();

    for term in [&mut terminal_wide, &mut terminal_small] {
        term.draw(|f| ui::draw(f, &app)).unwrap();
        let text = buffer_text(term);
        assert!(
            text.contains("佐藤健太 <sato@example.com>") && text.contains("[Dir]"),
            "expected remote People API suggestion in Add User Calendar, got:\n{text}"
        );
        assert!(text.contains("[Tab] Fill") && text.contains("[Enter] Add"));
    }

    // Tab fills email, Enter adds calendar.
    app.handle_key_event(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    if let ActiveModal::AddUserCalendar(ref state) = app.modal {
        assert_eq!(state.input.value, "sato@example.com");
    } else {
        panic!("expected AddUserCalendar modal");
    }
    app.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(matches!(app.modal, ActiveModal::None));
    assert!(app.calendars.iter().any(|c| c.id == "sato@example.com"));
}

#[tokio::test]
async fn editor_guests_field_supports_hybrid_autocomplete_and_preserves_layout() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use lazygcal::app::editor::EditorField;

    let mut app = setup_demo_app().await;
    let mut editor = EventEditorState::new_event(&app.calendars, app.today, 10);
    editor.active_field = EditorField::Guests;
    app.modal = ActiveModal::Editor(Box::new(editor));

    // Type "ito" -> instant local match.
    for ch in ['i', 't', 'o'] {
        app.handle_key_event(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
    }

    let mut terminal_wide = Terminal::new(TestBackend::new(140, 42)).unwrap();
    let mut terminal_small = Terminal::new(TestBackend::new(80, 24)).unwrap();
    for (label, term) in [("140x42", &mut terminal_wide), ("80x24", &mut terminal_small)] {
        term.draw(|f| ui::draw(f, &app)).unwrap();
        let text = buffer_text(term);
        assert!(
            text.contains("伊藤誠 <ito@example.com>") && text.contains("[Cal]"),
            "missing local guest suggestion at {label}:\n{text}"
        );
        assert!(
            text.contains("[↓/↑] Move"),
            "expected [↓/↑] Move hint in guest suggestions at {label}:\n{text}"
        );
        assert!(
            text.contains("Title *") && text.contains("Description") && text.contains("[Ctrl+s] Save"),
            "editor layout clipped at {label}:\n{text}"
        );
    }

    // Tab confirms local match into stacked guest_list and clears the input box.
    app.handle_key_event(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    if let ActiveModal::Editor(ref ed) = app.modal {
        assert_eq!(ed.guest_list, vec!["ito@example.com"]);
        assert_eq!(ed.guests.value, "");
        assert_eq!(ed.active_field, EditorField::Guests);
    } else {
        panic!("expected Editor modal");
    }

    terminal_wide.draw(|f| ui::draw(f, &app)).unwrap();
    let stacked_one = buffer_text(&terminal_wide);
    assert!(stacked_one.contains("• ito@example.com"));
    assert!(stacked_one.contains("Add Guest"));

    // Empty input lets Tab advance to the next field (AddMeet).
    app.handle_key_event(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    if let ActiveModal::Editor(ref ed) = app.modal {
        assert_eq!(ed.active_field, EditorField::AddMeet);
    } else {
        panic!("expected Editor modal");
    }

    // Go back to Guests and verify bare 'n' and 'p' type into input instead of navigating suggestions.
    app.handle_key_event(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
    app.handle_key_event(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE));
    app.handle_key_event(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
    if let ActiveModal::Editor(ref ed) = app.modal {
        assert_eq!(ed.guests.value, "np");
    } else {
        panic!("expected Editor modal");
    }
    app.handle_key_event(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    app.handle_key_event(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));

    // Type "sato", wait for remote People API hit, select via Down arrow + Enter.
    for ch in ['s', 'a', 't', 'o'] {
        app.handle_key_event(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
    }
    tokio::time::sleep(std::time::Duration::from_millis(230)).await;
    app.tick_contact_search();
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    app.poll_bg_results();

    terminal_small.draw(|f| ui::draw(f, &app)).unwrap();
    let remote_text = buffer_text(&terminal_small);
    assert!(
        remote_text.contains("佐藤健太 <sato@example.com>") && remote_text.contains("[Dir]"),
        "missing remote guest suggestion at 80x24:\n{remote_text}"
    );

    app.handle_key_event(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    app.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    if let ActiveModal::Editor(ref ed) = app.modal {
        assert_eq!(
            ed.guest_list,
            vec!["ito@example.com", "sato@example.com"]
        );
        assert_eq!(ed.guests.value, "");
        assert_eq!(ed.active_field, EditorField::Guests);
    } else {
        panic!("expected Editor modal to remain open after autocomplete Enter");
    }

    // Both confirmed guests render stacked on separate lines without clipping.
    for (label, term) in [("140x42", &mut terminal_wide), ("80x24", &mut terminal_small)] {
        term.draw(|f| ui::draw(f, &app)).unwrap();
        let text = buffer_text(term);
        let kami_line = text.lines().position(|l| l.contains("• ito@example.com"));
        let sato_line = text.lines().position(|l| l.contains("• sato@example.com"));
        assert!(
            kami_line.is_some() && sato_line.is_some() && kami_line < sato_line,
            "expected stacked guest lines at {label}:\n{text}"
        );
        assert!(
            text.contains("Title *") && text.contains("Description") && text.contains("[Ctrl+s] Save"),
            "editor layout clipped with stacked guests at {label}:\n{text}"
        );
    }

    // Backspace on empty input pops the last confirmed guest.
    app.handle_key_event(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    if let ActiveModal::Editor(ref ed) = app.modal {
        assert_eq!(ed.guest_list, vec!["ito@example.com"]);
    } else {
        panic!("expected Editor modal");
    }
}

#[tokio::test]
async fn hardware_cursor_tracks_cjk_input_for_ime_across_modals() {
    use lazygcal::app::editor::{EditorField, TextInput};
    use lazygcal::app::{AddUserModalState, WorkingLocationModalState};

    fn find_text_end_pos(terminal: &Terminal<TestBackend>, needle: &str) -> (u16, u16) {
        let buf = terminal.backend().buffer();
        for y in 0..buf.area.height {
            let mut row = String::new();
            let mut x = 0u16;
            while x < buf.area.width {
                let sym = buf[(x, y)].symbol();
                row.push_str(sym);
                x += UnicodeWidthStr::width(sym).max(1) as u16;
            }
            if let Some(byte_off) = row.find(needle) {
                let prefix_w = UnicodeWidthStr::width(&row[..byte_off + needle.len()]) as u16;
                return (prefix_w, y);
            }
        }
        panic!("needle '{needle}' not found in buffer");
    }

    let mut app = setup_demo_app().await;
    let mut terminal = Terminal::new(TestBackend::new(140, 42)).unwrap();

    // 1. Event Editor Title with CJK
    let mut ed_title = EventEditorState::new_event(&app.calendars, app.today, 10);
    ed_title.active_field = EditorField::Title;
    ed_title.title = TextInput::new("【山田】");
    app.modal = ActiveModal::Editor(Box::new(ed_title));
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let cur = terminal.get_cursor_position().unwrap();
    let expected = find_text_end_pos(&terminal, "【山田】");
    assert_eq!((cur.x, cur.y), expected, "Editor Title IME cursor mismatch");

    // 2. Event Editor Guests with CJK
    let mut ed_guests = EventEditorState::new_event(&app.calendars, app.today, 10);
    ed_guests.active_field = EditorField::Guests;
    ed_guests.guests = TextInput::new("小林");
    app.modal = ActiveModal::Editor(Box::new(ed_guests));
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let cur = terminal.get_cursor_position().unwrap();
    let expected = find_text_end_pos(&terminal, "小林");
    assert_eq!((cur.x, cur.y), expected, "Editor Guests IME cursor mismatch");

    // 3. Search modal with CJK
    app.modal = ActiveModal::Search(SearchState {
        input: TextInput::new("伊藤"),
        selected_idx: 0,
    });
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let cur = terminal.get_cursor_position().unwrap();
    let expected = find_text_end_pos(&terminal, " / 伊藤");
    assert_eq!((cur.x, cur.y), expected, "Search IME cursor mismatch");

    // 4. Add User Calendar modal with CJK
    let mut add_user = AddUserModalState::new();
    add_user.input = TextInput::new("佐藤");
    app.modal = ActiveModal::AddUserCalendar(add_user);
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let cur = terminal.get_cursor_position().unwrap();
    let expected = find_text_end_pos(&terminal, "佐藤");
    assert_eq!((cur.x, cur.y), expected, "AddUserCalendar IME cursor mismatch");

    // 5. Working Location Custom input with CJK
    app.modal = ActiveModal::WorkingLocation(WorkingLocationModalState {
        date: app.today,
        existing_id: None,
        selected: 2,
        custom_input: TextInput::new("渋谷"),
        error: None,
    });
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let cur = terminal.get_cursor_position().unwrap();
    let expected = find_text_end_pos(&terminal, "渋谷");
    assert_eq!(
        (cur.x, cur.y),
        expected,
        "WorkingLocation Custom IME cursor mismatch"
    );
}

#[tokio::test]
async fn confirm_send_invites_modal_warns_external_guests_and_handles_back_send_and_skip() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use lazygcal::app::editor::TextInput;

    let mut app = setup_demo_app().await;

    // 1. Event without guests saves directly (no ConfirmSendInvites modal).
    let mut solo = EventEditorState::new_event(&app.calendars, app.today, 10);
    solo.title = TextInput::new("Solo Focus");
    app.modal = ActiveModal::Editor(Box::new(solo));
    app.handle_key_event(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    app.poll_bg_results();
    assert!(matches!(app.modal, ActiveModal::None));
    assert!(app.events.iter().any(|e| e.summary == "Solo Focus"));

    // 2. Internal-only guest opens Step 1 -> 's' saves immediately (skips Step 2).
    let mut internal_ed = EventEditorState::new_event(&app.calendars, app.today, 11);
    internal_ed.title = TextInput::new("Internal Sync");
    internal_ed.add_guest("ito@example.com");
    app.modal = ActiveModal::Editor(Box::new(internal_ed));
    app.handle_key_event(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    assert!(matches!(app.modal, ActiveModal::ConfirmSendInvites(_)));

    for (w, h) in [(140u16, 42u16), (80u16, 24u16)] {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal.draw(|f| ui::draw(f, &app)).unwrap();
        let text = buffer_text(&terminal);
        assert!(
            text.contains("Send Invitation Emails?")
                && text.contains("Send invitation emails")
                && text.contains("Don't send emails")
                && text.contains("Back to editor"),
            "missing invite choices at {w}x{h}:\n{text}"
        );
        assert!(!text.contains("outside your organization"));
    }

    app.handle_key_event(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::NONE));
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    app.poll_bg_results();
    assert!(matches!(app.modal, ActiveModal::None));
    assert!(
        app.toast
            .as_ref()
            .is_some_and(|t| t.text.contains("invites sent")),
        "expected invites-sent toast for internal guest, got: {:?}",
        app.toast
    );

    // 3. External guest: Step 1 has NO external warning; pressing 's' opens Step 2 WITHOUT saving yet.
    let mut ext_ed = EventEditorState::new_event(&app.calendars, app.today, 14);
    ext_ed.title = TextInput::new("External Sync");
    ext_ed.add_guest("ito@example.com");
    ext_ed.add_guest("client@external.co.jp");
    app.modal = ActiveModal::Editor(Box::new(ext_ed));
    app.handle_key_event(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    assert!(matches!(app.modal, ActiveModal::ConfirmSendInvites(_)));
    {
        let mut terminal = Terminal::new(TestBackend::new(140, 42)).unwrap();
        terminal.draw(|f| ui::draw(f, &app)).unwrap();
        let step1_text = buffer_text(&terminal);
        assert!(step1_text.contains("Send Invitation Emails?"));
        assert!(
            !step1_text.contains("outside your organization"),
            "Step 1 must not mix external warning"
        );
    }

    app.handle_key_event(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::NONE));
    assert!(matches!(app.modal, ActiveModal::ConfirmExternalGuests(_)));
    assert!(
        !app.events.iter().any(|e| e.summary == "External Sync"),
        "event must NOT be saved before Step 2 confirmation"
    );

    for (w, h) in [(140u16, 42u16), (80u16, 24u16)] {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal.draw(|f| ui::draw(f, &app)).unwrap();
        let text = buffer_text(&terminal);
        for expected in [
            "Guests from outside your organization",
            "client@external.co.jp",
            "Are you sure you would like to invite them?",
            "Send to all guests",
            "Continue editing",
            "Invite all guests",
        ] {
            assert!(
                text.contains(expected),
                "Step 2 missing '{expected}' at {w}x{h}:\n{text}"
            );
        }
    }

    // 4. Default Enter on Step 2 chooses 'Continue editing' (safe default) and does NOT save.
    app.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    if let ActiveModal::Editor(ref ed) = app.modal {
        assert_eq!(ed.title.value, "External Sync");
        assert_eq!(
            ed.guest_list,
            vec!["ito@example.com", "client@external.co.jp"]
        );
    } else {
        panic!("expected Editor modal after Continue editing");
    }
    assert!(!app.events.iter().any(|e| e.summary == "External Sync"));

    // 5. Step 1 'n' (Don't send) -> Step 2 shows 'Don't send' -> 'y' saves with no emails sent.
    app.handle_key_event(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    app.handle_key_event(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE));
    assert!(matches!(app.modal, ActiveModal::ConfirmExternalGuests(_)));
    {
        let mut terminal = Terminal::new(TestBackend::new(140, 42)).unwrap();
        terminal.draw(|f| ui::draw(f, &app)).unwrap();
        assert!(buffer_text(&terminal).contains("(Emails: Don't send)"));
    }
    app.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    app.poll_bg_results();
    assert!(matches!(app.modal, ActiveModal::None));
    assert!(app.events.iter().any(|e| e.summary == "External Sync"));
    assert!(
        app.toast
            .as_ref()
            .is_some_and(|t| t.text.contains("no emails sent")),
        "expected no-emails toast, got: {:?}",
        app.toast
    );

    // 6. External guest with Step 1 's' -> Step 2 Down + Enter sends invites on final confirmation.
    let mut ext_send = EventEditorState::new_event(&app.calendars, app.today, 16);
    ext_send.title = TextInput::new("External Send");
    ext_send.add_guest("client@external.co.jp");
    app.modal = ActiveModal::Editor(Box::new(ext_send));
    app.handle_key_event(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    app.handle_key_event(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::NONE));
    assert!(matches!(app.modal, ActiveModal::ConfirmExternalGuests(_)));
    app.handle_key_event(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    app.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    app.poll_bg_results();
    assert!(matches!(app.modal, ActiveModal::None));
    assert!(app.events.iter().any(|e| e.summary == "External Send"));
    assert!(
        app.toast
            .as_ref()
            .is_some_and(|t| t.text.contains("invites sent")),
        "expected invites-sent toast, got: {:?}",
        app.toast
    );
}

#[tokio::test]
async fn sidebar_groups_my_calendars_with_primary_first_and_other_calendars() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use lazygcal::model::CalendarInfo;

    let mut app = setup_demo_app().await;
    app.calendars = vec![
        CalendarInfo {
            id: "ja.japanese#holiday@group.v.calendar.google.com".into(),
            summary: "Holidays in Japan".into(),
            primary: false,
            access_role: "reader".into(),
            background_color: None,
            visible: true,
            is_extra_user: false,
            default_reminders: vec![],
            color_index: 0,
        },
        CalendarInfo {
            id: "personal.demo@gmail.com".into(),
            summary: "personal.demo@gmail.com".into(),
            primary: false,
            access_role: "reader".into(),
            background_color: None,
            visible: true,
            is_extra_user: false,
            default_reminders: vec![],
            color_index: 1,
        },
        CalendarInfo {
            id: "alex.yamada@example.com".into(),
            summary: "alex.yamada@example.com".into(),
            primary: true,
            access_role: "owner".into(),
            background_color: None,
            visible: true,
            is_extra_user: false,
            default_reminders: vec![],
            color_index: 2,
        },
    ];
    lazygcal::model::sort_calendars(&mut app.calendars);
    assert_eq!(app.calendars[0].id, "alex.yamada@example.com");
    assert_eq!(app.calendars[0].color_index, 0);

    for (w, h) in [(140u16, 42u16), (80u16, 24u16)] {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal.draw(|f| ui::draw(f, &app)).unwrap();
        let text = buffer_text(&terminal);
        let my_hdr = text.lines().position(|l| l.contains("My calendars"));
        let primary_row = text.lines().position(|l| l.contains("alex.yamada@"));
        let other_hdr = text.lines().position(|l| l.contains("Other calendars"));
        let holiday_row = text.lines().position(|l| l.contains("Holidays in Japan"));
        let gmail_row = text.lines().position(|l| l.contains("personal.demo@"));
        assert!(
            my_hdr < primary_row && primary_row < other_hdr && other_hdr < holiday_row && holiday_row < gmail_row,
            "unexpected sidebar order at {w}x{h}:\n{text}"
        );
    }

    // Focus sidebar -> move down from primary to Holidays in Japan -> Space toggles visibility.
    app.handle_key_event(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    app.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
    app.handle_key_event(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE));
    assert!(!app.calendars[1].visible);
}

#[tokio::test]
async fn sidebar_width_resizes_with_ctrl_brackets_and_angle_brackets() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn find_col(terminal: &Terminal<TestBackend>, needle: &str) -> u16 {
        let buf = terminal.backend().buffer();
        for y in 0..buf.area.height {
            let mut row = String::new();
            let mut x = 0u16;
            while x < buf.area.width {
                let sym = buf[(x, y)].symbol();
                row.push_str(sym);
                x += UnicodeWidthStr::width(sym).max(1) as u16;
            }
            if let Some(byte_off) = row.find(needle) {
                return UnicodeWidthStr::width(&row[..byte_off]) as u16;
            }
        }
        panic!("needle '{needle}' not found in buffer");
    }

    let mut app = setup_demo_app().await;
    app.view_mode = ViewMode::Week;
    app.terminal_width = 140;
    assert_eq!(app.config.sidebar_width, 26);

    let mut wide = Terminal::new(TestBackend::new(140, 42)).unwrap();
    wide.draw(|f| ui::draw(f, &app)).unwrap();
    let initial_08_col = find_col(&wide, "08:00");

    // Ctrl+] widens sidebar by 2 cols -> main calendar shifts right by 2 cols.
    app.handle_key_event(KeyEvent::new(KeyCode::Char(']'), KeyModifiers::CONTROL));
    assert_eq!(app.config.sidebar_width, 28);
    wide.draw(|f| ui::draw(f, &app)).unwrap();
    assert_eq!(find_col(&wide, "08:00"), initial_08_col + 2);

    // '>' also widens sidebar by 2 cols.
    app.handle_key_event(KeyEvent::new(KeyCode::Char('>'), KeyModifiers::SHIFT));
    assert_eq!(app.config.sidebar_width, 30);

    // Ctrl+[ shrinks sidebar by 2 cols.
    app.handle_key_event(KeyEvent::new(KeyCode::Char('['), KeyModifiers::CONTROL));
    assert_eq!(app.config.sidebar_width, 28);

    // '<' clamps at MIN_SIDEBAR_WIDTH (24) while keeping mini-month header intact.
    for _ in 0..5 {
        app.handle_key_event(KeyEvent::new(KeyCode::Char('<'), KeyModifiers::SHIFT));
    }
    assert_eq!(app.config.sidebar_width, 24);
    wide.draw(|f| ui::draw(f, &app)).unwrap();
    assert!(buffer_text(&wide).contains("Mo Tu We Th Fr Sa Su"));

    // At 80 cols wide, sidebar clamps to 40 cols (leaving 40 cols for main calendar).
    app.terminal_width = 80;
    for _ in 0..20 {
        app.handle_key_event(KeyEvent::new(KeyCode::Char('>'), KeyModifiers::SHIFT));
    }
    assert_eq!(app.config.sidebar_width, 40);
    let mut small = Terminal::new(TestBackend::new(80, 24)).unwrap();
    small.draw(|f| ui::draw(f, &app)).unwrap();
    assert!(buffer_text(&small).contains("08:00"));
}

#[tokio::test]
async fn theme_picker_explicit_preview_cancels_and_applies_catppuccin_presets() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use lazygcal::config::ThemePreset;
    use ratatui::style::Color;

    let mut app = setup_demo_app().await;
    assert_eq!(app.theme.preset, ThemePreset::GoogleDark);

    // Press T -> opens theme picker listing all Catppuccin flavors at both sizes.
    app.handle_key_event(KeyEvent::new(KeyCode::Char('T'), KeyModifiers::SHIFT));
    assert!(matches!(app.modal, ActiveModal::ThemePicker(_)));

    for (w, h) in [(140u16, 42u16), (80u16, 24u16)] {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal.draw(|f| ui::draw(f, &app)).unwrap();
        let text = buffer_text(&terminal);
        for expected in [
            "Switch Color Theme",
            "Google Dark",
            "Catppuccin Latte",
            "Catppuccin Frappé",
            "Catppuccin Macchiato",
            "Catppuccin Mocha",
            "Light",
            "[p/Space] Preview",
            "[Esc] Cancel",
        ] {
            assert!(
                text.contains(expected),
                "theme picker missing '{expected}' at {w}x{h}:\n{text}"
            );
        }
    }

    // Press j -> moves focus to Catppuccin Latte WITHOUT changing the active theme.
    app.handle_key_event(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
    assert_eq!(app.theme.preset, ThemePreset::GoogleDark);

    // Press p -> explicitly previews Catppuccin Latte with Mauve accent.
    app.handle_key_event(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE));
    assert_eq!(app.theme.preset, ThemePreset::CatppuccinLatte);
    assert_eq!(app.theme.accent, Color::Rgb(0x88, 0x39, 0xef));
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    assert!(buffer_text(&terminal).contains("(preview)"));

    // Press Esc -> reverts to original Google Dark.
    app.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(matches!(app.modal, ActiveModal::None));
    assert_eq!(app.theme.preset, ThemePreset::GoogleDark);

    // Press T, then '5' (Catppuccin Mocha) -> focus only; Space previews; Enter applies.
    app.handle_key_event(KeyEvent::new(KeyCode::Char('T'), KeyModifiers::SHIFT));
    app.handle_key_event(KeyEvent::new(KeyCode::Char('5'), KeyModifiers::NONE));
    assert_eq!(app.theme.preset, ThemePreset::GoogleDark);
    app.handle_key_event(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE));
    assert_eq!(app.theme.preset, ThemePreset::CatppuccinMocha);
    assert_eq!(app.theme.accent, Color::Rgb(0xcb, 0xa6, 0xf7));
    app.handle_key_event(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(matches!(app.modal, ActiveModal::None));
    assert_eq!(app.theme.preset, ThemePreset::CatppuccinMocha);
}

#[tokio::test]
async fn hides_going_footer_for_self_organized_solo_and_readonly_calendar_events() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use lazygcal::model::{Attendee, Person, ResponseStatus};

    let mut app = setup_demo_app().await;
    let mut terminal = Terminal::new(TestBackend::new(140, 42)).unwrap();

    // 1. Self-organized event with guests (`demo-standup`).
    let standup = app
        .events
        .iter()
        .find(|e| e.id == "demo-standup")
        .unwrap()
        .clone();
    app.modal = ActiveModal::Detail(DetailState {
        event_id: standup.id.clone(),
        calendar_id: standup.calendar_id.clone(),
        scroll: 0,
        gemini_state: GeminiNotesState::Off,
    });
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let standup_text = buffer_text(&terminal);
    assert!(standup_text.contains("Daily Engineering Standup"));
    assert!(standup_text.contains("2 guests"));
    assert!(!standup_text.contains("Going?"));
    assert!(!standup_text.contains("Y: Yes"));
    assert!(!standup_text.contains("(not invited)"));

    app.handle_key_event(KeyEvent::new(KeyCode::Char('N'), KeyModifiers::SHIFT));
    assert_eq!(app.in_flight, 0);
    assert!(app.toast.as_ref().is_some_and(|t| t.is_error));

    // 2. Self-organized solo event without attendees (`demo-design-review`).
    let solo = app
        .events
        .iter()
        .find(|e| e.id == "demo-design-review")
        .unwrap()
        .clone();
    app.modal = ActiveModal::Detail(DetailState {
        event_id: solo.id.clone(),
        calendar_id: solo.calendar_id.clone(),
        scroll: 0,
        gemini_state: GeminiNotesState::NotApplicable,
    });
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let solo_text = buffer_text(&terminal);
    assert!(solo_text.contains("TUI Design Review"));
    assert!(!solo_text.contains("Going?"));
    assert!(!solo_text.contains("(not invited)"));

    // 3. Invited event on read-only / extra-user colleague calendar (`ito@example.com`).
    let colleague_ev = app
        .events
        .iter_mut()
        .find(|e| e.id == "demo-ito-exec")
        .unwrap();
    colleague_ev.organizer = Some(Person {
        email: "exec-lead@example.com".into(),
        display_name: Some("Exec Lead".into()),
        is_self: false,
    });
    colleague_ev.attendees = vec![Attendee {
        email: "ito@example.com".into(),
        display_name: Some("伊藤誠".into()),
        organizer: false,
        is_self: true,
        resource: false,
        optional: false,
        response_status: ResponseStatus::NeedsAction,
        comment: None,
    }];
    let colleague_id = colleague_ev.id.clone();
    let colleague_cal_id = colleague_ev.calendar_id.clone();

    app.toast = None;
    app.modal = ActiveModal::Detail(DetailState {
        event_id: colleague_id,
        calendar_id: colleague_cal_id,
        scroll: 0,
        gemini_state: GeminiNotesState::NotApplicable,
    });
    terminal.draw(|f| ui::draw(f, &app)).unwrap();
    let colleague_text = buffer_text(&terminal);
    assert!(colleague_text.contains("役員定例ミーティング"));
    assert!(!colleague_text.contains("Going?"));

    app.handle_key_event(KeyEvent::new(KeyCode::Char('Y'), KeyModifiers::SHIFT));
    assert_eq!(app.in_flight, 0);
    assert!(app.toast.as_ref().is_some_and(|t| t.is_error));
}

#[tokio::test]
async fn editor_rooms_field_supports_selection_free_busy_disable_and_detail_display() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use lazygcal::app::editor::{EditorField, TextInput};

    let mut app = setup_demo_app().await;
    let mut terminal_wide = Terminal::new(TestBackend::new(140, 42)).unwrap();
    let mut terminal_small = Terminal::new(TestBackend::new(80, 24)).unwrap();

    // 1. Open New Event at 12:00 on app.today and load FreeBusy.
    let mut editor = EventEditorState::new_event(&app.calendars, app.today, 12)
        .with_rooms_enabled(app.config.enable_rooms);
    editor.active_field = EditorField::Rooms;
    app.modal = ActiveModal::Editor(Box::new(editor));
    app.schedule_room_free_busy();
    tokio::time::sleep(std::time::Duration::from_millis(230)).await;
    app.tick_room_free_busy();
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    app.poll_bg_results();

    // 2. Render at 140x42 and 80x24: Rooms & Location visible, Busy/Free badges accurate.
    for (label, term) in [("140x42", &mut terminal_wide), ("80x24", &mut terminal_small)] {
        term.draw(|f| ui::draw(f, &app)).unwrap();
        let text = buffer_text(term);
        assert!(
            text.contains("Location") && text.contains("Rooms"),
            "missing Location/Rooms at {label}:\n{text}"
        );
        let (huddle_idx, huddle_line) = text
            .lines()
            .enumerate()
            .find(|(_, l)| l.contains("会議室A-Huddle (12人)"))
            .unwrap_or_else(|| panic!("missing Huddle room at {label}:\n{text}"));
        assert!(
            huddle_line.contains("[Busy]"),
            "expected Huddle room [Busy] at {label}, got: {huddle_line}"
        );
        let (small_idx, small_line) = text
            .lines()
            .enumerate()
            .find(|(_, l)| l.contains("会議室B-Small (4人)"))
            .unwrap_or_else(|| panic!("missing Small room at {label}:\n{text}"));
        assert!(
            small_line.contains("[Free]"),
            "expected Small room [Free] at {label}, got: {small_line}"
        );
        let (focus_idx, focus_line) = text
            .lines()
            .enumerate()
            .find(|(_, l)| l.contains("Focus Room (6人)"))
            .unwrap_or_else(|| panic!("missing Focus room at {label}:\n{text}"));
        assert!(
            focus_line.contains("[Free]"),
            "expected Focus room [Free] at {label}, got: {focus_line}"
        );
        assert!(
            small_idx < huddle_idx && focus_idx < huddle_idx,
            "expected [Free] rooms above [Busy] room at {label} (small={small_idx}, focus={focus_idx}, huddle={huddle_idx}):\n{text}"
        );
        assert!(
            text.contains("Title *") && text.contains("Description") && text.contains("[Ctrl+s] Save"),
            "editor layout clipped at {label}:\n{text}"
        );
    }

    // 3. Tab with empty input & inactive AC advances to Guests without adding a room.
    app.handle_key_event(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    if let ActiveModal::Editor(ref ed) = app.modal {
        assert_eq!(ed.active_field, EditorField::Guests);
        assert!(ed.room_list.is_empty());
    } else {
        panic!("expected Editor modal");
    }
    app.handle_key_event(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
    if let ActiveModal::Editor(ref ed) = app.modal {
        assert_eq!(ed.active_field, EditorField::Rooms);
    } else {
        panic!("expected Editor modal");
    }

    // 4. Verify hardware cursor tracks CJK text in Rooms input, then match "Small" and add via Tab.
    if let ActiveModal::Editor(ref mut ed) = app.modal {
        ed.rooms = TextInput::new("会議室");
    }
    terminal_wide.draw(|f| ui::draw(f, &app)).unwrap();
    let cur = terminal_wide.get_cursor_position().unwrap();
    let buf = terminal_wide.backend().buffer();
    let mut found_end = None;
    for y in 0..buf.area.height {
        let mut row = String::new();
        let mut x = 0u16;
        while x < buf.area.width {
            let sym = buf[(x, y)].symbol();
            row.push_str(sym);
            x += UnicodeWidthStr::width(sym).max(1) as u16;
        }
        if let Some(byte_off) = row.find("会議室") {
            let w = UnicodeWidthStr::width(&row[..byte_off + "会議室".len()]) as u16;
            found_end = Some((w, y));
            break;
        }
    }
    assert_eq!(Some((cur.x, cur.y)), found_end, "Rooms CJK IME cursor mismatch");

    if let ActiveModal::Editor(ref mut ed) = app.modal {
        ed.rooms = TextInput::new("");
    }
    for ch in ['S', 'm', 'a', 'l', 'l'] {
        app.handle_key_event(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
    }
    app.handle_key_event(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    if let ActiveModal::Editor(ref ed) = app.modal {
        assert_eq!(ed.room_list.len(), 1);
        assert_eq!(ed.room_list[0].email, "room-small@resource.calendar.google.com");
        assert_eq!(ed.room_list[0].display_name.as_deref(), Some("会議室B-Small (4人)"));
        assert_eq!(ed.rooms.value, "");
        assert_eq!(ed.active_field, EditorField::Rooms);
    } else {
        panic!("expected Editor modal");
    }

    // 5. Save with Title + Location and no human guests -> skips ConfirmSendInvites modal.
    if let ActiveModal::Editor(ref mut ed) = app.modal {
        ed.title = TextInput::new("Room Booking Test");
        ed.location = TextInput::new("Tokyo HQ");
    }
    app.handle_key_event(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    app.poll_bg_results();
    assert!(matches!(app.modal, ActiveModal::None));

    // 6. Detail modal shows Location and Rooms separately.
    let created = app
        .events
        .iter()
        .find(|e| e.summary == "Room Booking Test")
        .unwrap()
        .clone();
    app.modal = ActiveModal::Detail(DetailState {
        event_id: created.id,
        calendar_id: created.calendar_id,
        scroll: 0,
        gemini_state: GeminiNotesState::NotApplicable,
    });
    terminal_wide.draw(|f| ui::draw(f, &app)).unwrap();
    let detail_text = buffer_text(&terminal_wide);
    assert!(detail_text.contains("Tokyo HQ"), "missing Location in detail:\n{detail_text}");
    assert!(detail_text.contains("1 room"), "missing room heading in detail:\n{detail_text}");
    assert!(
        detail_text.contains("会議室B-Small (4人)"),
        "missing room name in detail:\n{detail_text}"
    );

    // 7. Disabling rooms hides the Rooms field and skips directly from Location to Guests.
    let mut disabled = EventEditorState::new_event(&app.calendars, app.today, 10)
        .with_rooms_enabled(false);
    disabled.active_field = EditorField::Location;
    app.modal = ActiveModal::Editor(Box::new(disabled));
    terminal_wide.draw(|f| ui::draw(f, &app)).unwrap();
    let disabled_text = buffer_text(&terminal_wide);
    assert!(!disabled_text.contains("Rooms"), "expected Rooms hidden when disabled:\n{disabled_text}");
    app.handle_key_event(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    if let ActiveModal::Editor(ref ed) = app.modal {
        assert_eq!(ed.active_field, EditorField::Guests);
    } else {
        panic!("expected Editor modal");
    }
}

#[tokio::test]
async fn short_terminal_height_scrolls_editor_grid_sidebar_and_overlays() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use lazygcal::app::editor::{EditorField, TextInput};
    use lazygcal::app::{FocusPane, ThemePickerState, WorkingLocationModalState};

    let mut app = setup_demo_app().await;

    // 1. Event Editor at 80x16 scrolls to keep Description & Title visible with scrollbar.
    let mut term16 = Terminal::new(TestBackend::new(80, 16)).unwrap();
    let mut editor = EventEditorState::new_event(&app.calendars, app.today, 10);
    editor.active_field = EditorField::Description;
    app.modal = ActiveModal::Editor(Box::new(editor));
    term16.draw(|f| ui::draw(f, &app)).unwrap();
    let desc_text = buffer_text(&term16);
    assert!(
        desc_text.contains("Description") && desc_text.contains("[Ctrl+s] Save"),
        "expected Description and footer visible at 80x16:\n{desc_text}"
    );
    let cur = term16.get_cursor_position().unwrap();
    assert!(cur.y > 0 && cur.y < 15, "editor cursor out of bounds: {cur:?}");
    assert!(
        desc_text.contains('█') || desc_text.contains('║') || desc_text.contains('▼'),
        "expected scrollbar glyph in editor at 80x16:\n{desc_text}"
    );
    if let ActiveModal::Editor(ref mut ed) = app.modal {
        ed.active_field = EditorField::Title;
    }
    term16.draw(|f| ui::draw(f, &app)).unwrap();
    assert!(buffer_text(&term16).contains("Title *"));

    // 2. Week / Day 1-hour scroll (J/K, Ctrl+e/Ctrl+y), height-aware auto-scroll, and scrollbars.
    app.modal = ActiveModal::None;
    app.terminal_width = 80;
    app.terminal_height = 16;
    app.scroll_hour = 8;
    app.view_mode = ViewMode::Week;
    app.handle_key_event(KeyEvent::new(KeyCode::Char('J'), KeyModifiers::SHIFT));
    assert_eq!(app.scroll_hour, 9);
    app.handle_key_event(KeyEvent::new(KeyCode::Char('K'), KeyModifiers::SHIFT));
    assert_eq!(app.scroll_hour, 8);
    app.handle_key_event(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::CONTROL));
    assert_eq!(app.scroll_hour, 9);
    app.handle_key_event(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL));
    assert_eq!(app.scroll_hour, 8);

    let review = app
        .events
        .iter()
        .find(|e| e.id == "demo-design-review")
        .unwrap()
        .clone();
    // Pick event immediately preceding 15:00 demo-design-review and step with 'n' to auto-scroll.
    let today_events = app.events_on_date(app.today);
    let idx = today_events
        .iter()
        .position(|e| e.id == review.id)
        .unwrap();
    let prev = today_events[idx.saturating_sub(1)];
    app.selected_event_key = Some((prev.calendar_id.clone(), prev.id.clone()));
    app.scroll_hour = 8;
    app.handle_key_event(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE));
    assert_eq!(
        app.selected_event_key.as_ref(),
        Some(&(review.calendar_id.clone(), review.id.clone()))
    );
    assert!(
        app.scroll_hour > 8,
        "expected height-aware auto-scroll past 8 on 80x16, got {}",
        app.scroll_hour
    );

    for mode in [ViewMode::Week, ViewMode::Day] {
        app.view_mode = mode;
        term16.draw(|f| ui::draw(f, &app)).unwrap();
        let text = buffer_text(&term16);
        assert!(
            text.contains('█') || text.contains('║') || text.contains('▼'),
            "expected scrollbar glyph in {mode:?} at 80x16:\n{text}"
        );
    }

    // 3. Sidebar unified scroll at 80x15 keeps mini-month when Calendar focused, scrolls to last calendar when Sidebar focused.
    let mut term15 = Terminal::new(TestBackend::new(80, 15)).unwrap();
    app.focus = FocusPane::Calendar;
    app.show_sidebar = true;
    term15.draw(|f| ui::draw(f, &app)).unwrap();
    assert!(buffer_text(&term15).contains("Mo Tu We Th Fr Sa Su"));

    app.focus = FocusPane::Sidebar;
    app.sidebar_cursor = app.calendars.len() - 1;
    term15.draw(|f| ui::draw(f, &app)).unwrap();
    let sb_text = buffer_text(&term15);
    assert!(
        sb_text.contains("渡辺大輔"),
        "expected last calendar visible when scrolled at 80x15:\n{sb_text}"
    );
    assert!(
        sb_text.contains('█') || sb_text.contains('║') || sb_text.contains('▼'),
        "expected sidebar scrollbar at 80x15:\n{sb_text}"
    );

    // 4. Overlays at 80x12 scroll to keep active item and IME cursor visible.
    let mut term12 = Terminal::new(TestBackend::new(80, 12)).unwrap();
    app.modal = ActiveModal::ThemePicker(ThemePickerState {
        selected_idx: 8,
        original_theme: app.theme.clone(),
    });
    term12.draw(|f| ui::draw(f, &app)).unwrap();
    let tp_text = buffer_text(&term12);
    assert!(
        tp_text.contains("[9] Light"),
        "expected '[9] Light' visible in ThemePicker at 80x12:\n{tp_text}"
    );
    assert!(tp_text.contains('█') || tp_text.contains('║') || tp_text.contains('▼'));

    app.modal = ActiveModal::Search(SearchState {
        input: TextInput::new(""),
        selected_idx: app.events.len().saturating_sub(1),
    });
    let last_match_summary = app
        .search_matches("")
        .last()
        .unwrap()
        .summary
        .clone();
    term12.draw(|f| ui::draw(f, &app)).unwrap();
    let search_text = buffer_text(&term12);
    assert!(
        search_text.contains(last_match_summary.chars().take(6).collect::<String>().as_str()),
        "expected selected search match visible at 80x12:\n{search_text}"
    );

    app.modal = ActiveModal::WorkingLocation(WorkingLocationModalState {
        date: app.today,
        existing_id: None,
        selected: 2,
        custom_input: TextInput::new("Shibuya"),
        error: None,
    });
    term12.draw(|f| ui::draw(f, &app)).unwrap();
    let wl_text = buffer_text(&term12);
    assert!(wl_text.contains("Shibuya"));
    let wl_cur = term12.get_cursor_position().unwrap();
    assert!(wl_cur.y > 0 && wl_cur.y < 11, "WorkingLocation cursor out of bounds: {wl_cur:?}");
}

#[tokio::test]
async fn narrow_terminal_opens_and_closes_sidebar_as_overlay_drawer() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use lazygcal::app::FocusPane;

    let mut app = setup_demo_app().await;

    // 1. At 64x24: calendar renders full width, sidebar hidden by default, focus stays on Calendar.
    app.on_resize(64, 24);
    let mut term64 = Terminal::new(TestBackend::new(64, 24)).unwrap();
    term64.draw(|f| ui::draw(f, &app)).unwrap();
    assert!(!buffer_text(&term64).contains("My calendars"));
    assert_eq!(app.focus, FocusPane::Calendar);

    // 2. Press 'b' -> opens left overlay drawer and focuses Sidebar.
    app.handle_key_event(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE));
    assert!(app.sidebar_drawer_open);
    assert_eq!(app.focus, FocusPane::Sidebar);
    term64.draw(|f| ui::draw(f, &app)).unwrap();
    let drawer_text = buffer_text(&term64);
    assert!(drawer_text.contains("Calendars & Users"));
    assert!(drawer_text.contains("My calendars"));

    // 3. Press Esc -> closes drawer and returns focus to Calendar.
    app.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(!app.sidebar_drawer_open);
    assert_eq!(app.focus, FocusPane::Calendar);
    term64.draw(|f| ui::draw(f, &app)).unwrap();
    assert!(!buffer_text(&term64).contains("My calendars"));

    // 4. Press Tab -> opens drawer; press 'l' -> closes drawer.
    app.handle_key_event(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    assert!(app.sidebar_drawer_open);
    assert_eq!(app.focus, FocusPane::Sidebar);
    app.handle_key_event(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE));
    assert!(!app.sidebar_drawer_open);
    assert_eq!(app.focus, FocusPane::Calendar);

    // 5. At 64x24 with drawer closed (sidebar_width = 26): Ctrl+[ stays closed; Ctrl+] opens & widens; Ctrl+[ shrinks & closes past 24.
    assert_eq!(app.config.sidebar_width, 26);
    app.handle_key_event(KeyEvent::new(KeyCode::Char('['), KeyModifiers::CONTROL));
    assert!(!app.sidebar_drawer_open);
    assert_eq!(app.focus, FocusPane::Calendar);

    app.handle_key_event(KeyEvent::new(KeyCode::Char(']'), KeyModifiers::CONTROL));
    assert!(app.sidebar_drawer_open);
    assert_eq!(app.focus, FocusPane::Sidebar);
    assert_eq!(app.config.sidebar_width, 26);

    app.handle_key_event(KeyEvent::new(KeyCode::Char(']'), KeyModifiers::CONTROL));
    assert_eq!(app.config.sidebar_width, 28);

    app.handle_key_event(KeyEvent::new(KeyCode::Char('['), KeyModifiers::CONTROL));
    assert!(app.sidebar_drawer_open);
    assert_eq!(app.config.sidebar_width, 26);

    app.handle_key_event(KeyEvent::new(KeyCode::Char('['), KeyModifiers::CONTROL));
    assert!(app.sidebar_drawer_open);
    assert_eq!(app.config.sidebar_width, 24);

    app.handle_key_event(KeyEvent::new(KeyCode::Char('['), KeyModifiers::CONTROL));
    assert!(!app.sidebar_drawer_open);
    assert_eq!(app.focus, FocusPane::Calendar);
    assert_eq!(app.config.sidebar_width, 24);

    // 6. At 64x15: pressing 'b' renders compact unified scrollable drawer cleanly.
    app.on_resize(64, 15);
    let mut term_short = Terminal::new(TestBackend::new(64, 15)).unwrap();
    app.handle_key_event(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::NONE));
    assert!(app.sidebar_drawer_open);
    term_short.draw(|f| ui::draw(f, &app)).unwrap();
    assert!(buffer_text(&term_short).contains("Calendars & Users"));

    // 7. Resizing back to 120x30 closes drawer and restores inline sidebar preference.
    app.on_resize(120, 30);
    assert!(!app.sidebar_drawer_open);
    assert!(app.show_sidebar);
    let mut term_wide = Terminal::new(TestBackend::new(120, 30)).unwrap();
    term_wide.draw(|f| ui::draw(f, &app)).unwrap();
    assert!(buffer_text(&term_wide).contains("My calendars"));
}
