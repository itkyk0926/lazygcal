# lazygcal

A Vim-friendly terminal UI for Google Calendar built with **Rust** and **Ratatui**.

See [docs/SPEC.md](docs/SPEC.md) for the full technical specification (architecture, CLI, OAuth scopes, Workspace vs. personal Gmail matrix, modal workflows, config schemas, and API limitations).

## Features

- **Month / Week / Day Grid Layouts** — true 7-column month grid, scrollable hourly week time-grid, unified day timeline, and side-by-side **multi-user columns** (`v` in Day view).
- **Other Users' Calendars** — toggle shared calendars or add colleague emails directly from the sidebar (`a` / `x`).
- **Rich Event Detail Modal** — Title, Date, Time, Recurrence, Join with Google Meet, Join by phone (PIN + More phone numbers), Turn on Gemini meeting notes (via Google Meet REST API v2), Location, Guests & RSVP breakdown, Notice (reminders), Edited by (organizer/creator/calendar/updated), Description, and interactive **Going?** (`Y` / `N` / `M`).
- **Create / Edit / Delete Events** — UTF-8 / CJK safe editor modal with optional Google Meet creation.
- **Customizable Theme & Keybinds** — YAML files under `~/.config/lazygcal/` (`theme.yaml`, `key-binds.yaml`, `config.yaml`).

## Installation

From [crates.io](https://crates.io/crates/lazygcal):

```bash
cargo install lazygcal
```

Or download a prebuilt binary for macOS, Linux, or Windows from [GitHub Releases](https://github.com/itkyk0926/lazygcal/releases).

## Quick Start (Demo Mode)

Run immediately with offline demo data (no GCP setup required):

```bash
cargo run -- --demo
```

## Google Cloud OAuth2 Setup

1. Create or open a project in [Google Cloud Console](https://console.cloud.google.com/).
2. Enable **Google Calendar API** (and optionally **Google Meet REST API** for Gemini meeting notes status/toggling, and **Google People API** for email/people autocomplete).
3. Configure the **OAuth consent screen** and add your account as a test user (if External / Testing).
4. Create an **OAuth client ID** of type **Desktop app** and download the JSON file.
5. Initialize configuration files and save the downloaded credentials:

```bash
lazygcal init
cp ~/Downloads/client_secret_*.json ~/.config/lazygcal/credentials.json
lazygcal auth login
lazygcal
```

Check or clear authentication state:

```bash
lazygcal auth status
lazygcal auth logout
```

> **Note on Gemini meeting notes**: Toggling `autoSmartNotesGeneration` uses the Google Meet REST API v2 (`spaces.get` / `spaces.patch`) and requires the `meetings.space.readonly` and `meetings.space.settings` scopes. If your account lacks host/organizer permission on a meeting, the modal gracefully displays `[N/A]`.

> **Note on Email Autocomplete (People API)**: Autocomplete merges three layers: locally loaded calendars and events (always on, no extra API needed), `enable_people_api` (`contacts.readonly` + `contacts.other.readonly` for both personal Gmail and Google Workspace), and `enable_directory_api` (`directory.readonly` for Google Workspace org directory search; set `false` for personal `@gmail.com` accounts). Enable **Google People API** in GCP Console and re-run `lazygcal auth login` to grant the selected read-only scopes; if omitted or denied, autocomplete seamlessly falls back to locally loaded calendars and events.

> **Note on Workspace Rooms (`enable_rooms` / `rooms`)**: Meeting rooms (`*@resource.calendar.google.com`) are a Google Workspace feature. Because listing all organization rooms requires admin-only Admin SDK scopes, `lazygcal` suggests rooms seen in loaded calendars and events (plus optional static `rooms` entries in `config.yaml`) and checks `[Free]` / `[Busy]` status via the standard Google Calendar `freeBusy` API. Run `lazygcal rooms sync` (supports `--dry-run`, `--past-days`, `--future-days`) to scan `calendarList` and event history and automatically merge discovered rooms into `config.yaml`. Set `enable_rooms: false` for personal `@gmail.com` accounts to hide the Rooms field.

> **Note on Google Calendar API limitations**: Per-attendee hybrid status labels such as "in a meeting room" vs "joining virtually" are not exposed by Google Calendar API v3; `lazygcal` displays guest counts and room resource bookings separately.

## Configuration (`~/.config/lazygcal/`)

`lazygcal` always resolves its config directory to `$XDG_CONFIG_HOME/lazygcal` if set, otherwise `~/.config/lazygcal` (including on macOS).

- `config.yaml` — default view (`month | week | day`), week start (`monday | sunday`), work-day hours, fixed `rows_per_hour` (default `3`, ~45px/hour at 15px/row), `sidebar_width` (default `26`, `24..=60`), 24h clock, `enable_meet_api`, `enable_people_api`, `enable_directory_api`, `enable_rooms`, optional static `rooms`, extra colleague calendars.
- `theme.yaml` — preset (`google_dark`, `catppuccin_latte`, `catppuccin_frappe`, `catppuccin_macchiato`, `catppuccin_mocha`, `tokyo_night`, `dracula`, `nord`, `light`; kebab-case aliases like `catppuccin-mocha` also accepted) plus per-slot `#RRGGBB`, ANSI name, or 256-color index overrides. Open the theme picker with `T` and press `p` / `Space` to preview before applying.
- `key-binds.yaml` — partial or full overrides for `global`, `calendar`, `sidebar`, `detail`, and `theme_picker` contexts (supports single keys, modifiers like `Ctrl+d`, and chords like `gg`).

See `examples/` for starter files matching the defaults.

## Default Keybindings

| Context | Keys | Action |
| --- | --- | --- |
| Global | `1`/`m`, `2`/`w`, `3` | Month / Week / Day view |
| Global | `t`, `/`, `c`/`a`, `r`, `b`, `Ctrl+[`/`Ctrl+]` (`<`/`>`), `T`, `Tab`, `?`, `q` | Today, Search, New event, Refresh, Sidebar, Resize sidebar/calendar, Switch theme, Focus pane, Help, Quit |
| Calendar | `h`/`l`, `j`/`k` (`↓`/`↑`), `H`/`L` (`[`/`]`), `n`/`p` | Prev/Next day, Week/Day: cycle events (empty day: scroll hour) / Month: ±7d, Prev/Next period, Cycle events |
| Calendar | `J`/`K` (`Ctrl+e`/`Ctrl+y`), `gg`, `G`, `Ctrl+d`/`Ctrl+u`, `v` | Scroll 1 hour, Top, Bottom, Half-page scroll, Toggle multi-user columns (Day) |
| Calendar | `Enter`, `e`, `x`/`D`, `W` | Open detail, Edit event, Delete event, Set working location |
| Sidebar | `j`/`k`, `Space`/`Enter`, `a`, `x`/`d` | Navigate, Toggle visibility, Add user calendar, Remove user calendar |
| Detail | `j`/`k`, `m`/`y`, `p`/`P`, `g`, `Y`/`N`/`M`, `o`, `e`, `x`, `Esc`/`q` | Scroll, Join/Copy Meet, Copy/More phone, Toggle Gemini notes, RSVP Yes/No/Maybe, Open web, Edit, Delete, Close |
| Theme Picker | `j`/`k` (`↓`/`↑`), `1-9`, `p`/`Space`, `Enter`, `Esc`/`q` | Move focus, Jump, Preview, Apply & save, Cancel |

## Verification

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo build
```
