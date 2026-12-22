use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::Result;
use clap::Parser;
use crossterm::event::{
    Event, EventStream, KeyEventKind, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags,
    PushKeyboardEnhancementFlags,
};
use crossterm::execute;
use crossterm::terminal::supports_keyboard_enhancement;
use futures::StreamExt;
use ratatui::DefaultTerminal;

static KEYBOARD_ENHANCED: AtomicBool = AtomicBool::new(false);

use lazygcal::api::CalendarBackend;
use lazygcal::api::demo::DemoBackend;
use lazygcal::api::google::GoogleCalendarBackend;
use lazygcal::api::oauth::{self, OAuthClient};
use lazygcal::app::App;
use lazygcal::app::rooms;
use lazygcal::cli::{AuthCommand, Cli, Command, RoomsCommand, ViewArg};
use lazygcal::config;
use lazygcal::model::ViewMode;
use lazygcal::ui;

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let loaded = config::load_all()?;

    let creds_path = cli
        .credentials
        .clone()
        .map(Ok)
        .unwrap_or_else(|| loaded.app.credentials_path())?;
    let token_path = loaded.app.token_path()?;

    if let Some(cmd) = cli.command {
        match cmd {
            Command::Init { force } => {
                let dir = config::config_dir()?;
                let results = config::write_default_configs(&dir, force)?;
                for (path, wrote) in results {
                    if wrote {
                        println!("Wrote {}", path.display());
                    } else {
                        println!("Skipped existing {} (pass --force to overwrite)", path.display());
                    }
                }
                return Ok(());
            }
            Command::Auth { action } => match action {
                AuthCommand::Login => {
                    let token = oauth::run_login_flow(
                        &creds_path,
                        &token_path,
                        loaded.app.enable_meet_api,
                        loaded.app.enable_people_api,
                        loaded.app.enable_directory_api,
                    )
                    .await?;
                    println!("Authentication successful.");
                    println!("Token saved to {}", token_path.display());
                    println!("Expires at: {}", token.expires_at.to_rfc3339());
                    if let Some(scope) = token.scope {
                        println!("Granted scopes: {scope}");
                    }
                    return Ok(());
                }
                AuthCommand::Logout => {
                    if oauth::delete_token(&token_path)? {
                        println!("Removed token file {}", token_path.display());
                    } else {
                        println!("No token file found at {}", token_path.display());
                    }
                    return Ok(());
                }
                AuthCommand::Status => {
                    println!("Config dir:       {}", config::config_dir()?.display());
                    println!(
                        "Credentials file: {} ({})",
                        creds_path.display(),
                        if creds_path.exists() {
                            "found"
                        } else {
                            "missing"
                        }
                    );
                    match oauth::load_token(&token_path)? {
                        Some(tok) => {
                            let valid = tok.expires_at > chrono::Utc::now();
                            println!(
                                "Token file:       {} (present, {})",
                                token_path.display(),
                                if valid { "valid" } else { "expired - auto-refreshes on use" }
                            );
                            println!(
                                "Refresh token:    {}",
                                if tok.refresh_token.is_some() {
                                    "yes"
                                } else {
                                    "no"
                                }
                            );
                            println!("Expires at:       {}", tok.expires_at.to_rfc3339());
                            if let Some(scope) = tok.scope {
                                println!("Scopes:           {scope}");
                            }
                        }
                        None => {
                            println!("Token file:       {} (missing)", token_path.display());
                        }
                    }
                    return Ok(());
                }
            },
            Command::Rooms { action } => match action {
                RoomsCommand::Sync {
                    past_days,
                    future_days,
                    dry_run,
                } => {
                    let backend: Arc<dyn CalendarBackend> = if cli.demo {
                        Arc::new(DemoBackend::new())
                    } else {
                        let oauth = Arc::new(OAuthClient::from_files(&creds_path, &token_path)?);
                        Arc::new(GoogleCalendarBackend::new(
                            oauth,
                            loaded.app.enable_people_api,
                            loaded.app.enable_directory_api,
                        ))
                    };
                    let past = past_days.max(0);
                    let future = future_days.max(0);
                    println!(
                        "Scanning calendars and event history (last {past} days, next {future} days)..."
                    );
                    let run = rooms::sync_rooms_from_backend(
                        backend.as_ref(),
                        &loaded.app,
                        past,
                        future,
                    )
                    .await?;
                    for w in &run.warnings {
                        eprintln!("Warning: {w}");
                    }
                    let report = run.report;
                    println!(
                        "Scanned {} calendar(s) ({} event(s)). Found {} room(s): {} added, {} name(s) updated, {} total configured.",
                        run.calendars_scanned,
                        run.events_scanned,
                        report.total_discovered,
                        report.added.len(),
                        report.updated_names.len(),
                        report.merged.len()
                    );
                    for room in &report.added {
                        if let Some(ref name) = room.name {
                            println!("  + {name} <{}>", room.email);
                        } else {
                            println!("  + {}", room.email);
                        }
                    }
                    for room in &report.updated_names {
                        if let Some(ref name) = room.name {
                            println!("  ~ {name} <{}> (name updated)", room.email);
                        }
                    }
                    if report.total_discovered == 0 {
                        println!(
                            "Tip: Subscribe to rooms in Google Calendar Web (Other calendars -> + -> Browse resources) and re-run `lazygcal rooms sync`."
                        );
                    }
                    if dry_run {
                        println!("Dry run: config.yaml was not modified.");
                    } else if cli.demo {
                        println!("Demo mode: config.yaml was not modified.");
                    } else if report.added.is_empty() && report.updated_names.is_empty() {
                        println!("No changes needed (config.yaml is already up to date).");
                    } else {
                        let mut cfg = loaded.app.clone();
                        cfg.rooms = report.merged;
                        config::save_app_config(&cfg)?;
                        let path = config::config_dir()?.join(config::CONFIG_FILE_NAME);
                        println!("Saved to {}", path.display());
                    }
                    return Ok(());
                }
            },
        }
    }

    let backend: Arc<dyn CalendarBackend> = if cli.demo {
        Arc::new(DemoBackend::new())
    } else {
        let oauth = Arc::new(OAuthClient::from_files(&creds_path, &token_path)?);
        Arc::new(GoogleCalendarBackend::new(
            oauth,
            loaded.app.enable_people_api,
            loaded.app.enable_directory_api,
        ))
    };

    let mut app = App::new(
        loaded.app,
        loaded.theme,
        loaded.keymap,
        backend,
        loaded.warnings,
    );
    if let Some(view) = cli.view {
        app.view_mode = match view {
            ViewArg::Month => ViewMode::Month,
            ViewArg::Week => ViewMode::Week,
            ViewArg::Day => ViewMode::Day,
        };
    }

    install_panic_hook();
    let mut terminal = ratatui::init();
    if let Ok(size) = terminal.size() {
        app.on_resize(size.width, size.height);
    }
    if supports_keyboard_enhancement().unwrap_or(false)
        && execute!(
            std::io::stdout(),
            PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
        )
        .is_ok()
    {
        KEYBOARD_ENHANCED.store(true, Ordering::Relaxed);
    }
    let res = run_tui(&mut terminal, &mut app).await;
    if KEYBOARD_ENHANCED.swap(false, Ordering::Relaxed) {
        let _ = execute!(std::io::stdout(), PopKeyboardEnhancementFlags);
    }
    ratatui::restore();
    res
}

fn install_panic_hook() {
    let original = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if KEYBOARD_ENHANCED.swap(false, Ordering::Relaxed) {
            let _ = execute!(std::io::stdout(), PopKeyboardEnhancementFlags);
        }
        ratatui::restore();
        original(info);
    }));
}

async fn run_tui(terminal: &mut DefaultTerminal, app: &mut App) -> Result<()> {
    app.start_initial_load();
    let mut events = EventStream::new();
    let mut tick = tokio::time::interval(Duration::from_millis(120));

    loop {
        app.poll_bg_results();
        app.clear_expired_toast();
        app.chord.expire_if_needed();

        terminal.draw(|frame| ui::draw(frame, app))?;

        if app.should_quit {
            break;
        }

        tokio::select! {
            _ = tick.tick() => {
                if app.in_flight > 0 {
                    app.spinner_tick = app.spinner_tick.wrapping_add(1);
                }
                app.tick_contact_search();
                app.tick_room_free_busy();
            }
            maybe_ev = events.next() => {
                match maybe_ev {
                    Some(Ok(Event::Key(key))) if key.kind == KeyEventKind::Press => {
                        app.handle_key_event(key);
                    }
                    Some(Ok(Event::Resize(w, h))) => {
                        app.on_resize(w, h);
                    }
                    Some(Err(e)) => {
                        app.set_toast(format!("Terminal input error: {e}"), true);
                    }
                    None => break,
                    _ => {}
                }
            }
        }
    }
    Ok(())
}
