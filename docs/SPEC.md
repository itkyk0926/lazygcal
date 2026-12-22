# lazygcal Technical Specification

This document specifies the implemented behavior, architecture, configuration schema, CLI interface, and Google API constraints of `lazygcal` v0.1.0.

## 1. Overview & Tech Stack

`lazygcal` is a Vim-friendly terminal UI (TUI) for viewing and editing Google Calendar events.

| Layer | Technology |
| --- | --- |
| Language | Rust (edition `2024`) |
| TUI Framework | `ratatui` `0.30` |
| Terminal Backend | `crossterm` `0.29` (`event-stream`, conditional `DISAMBIGUATE_ESCAPE_CODES`) |
| Async Runtime | `tokio` `1` (`full`), `futures` `0.3`, `async-trait` `0.1` |
| HTTP / Auth | `reqwest` `0.13` (`json`, `query`, `form`), OAuth 2.0 PKCE (`sha2`, `base64`, `rand`), `url` `2` |
| Serialization | `serde` `1`, `serde_json` `1`, `yaml_serde` `0.10` |
| Date / Time | `chrono` `0.4` |
| CLI | `clap` `4` (`derive`) |
| Text / Utilities | `unicode-width` `0.2`, `dirs` `6`, `uuid` `1`, `open` `5`, `arboard` `3`, `anyhow` `1`, `thiserror` `2` |

An offline `DemoBackend` (`--demo`) mirrors all core flows without GCP credentials or network access.

## 2. Architecture & Module Map

| Path | Responsibility |
| --- | --- |
| `src/cli.rs` | `clap` CLI definitions (`--demo`, `--view`, `--credentials`, `init`, `auth`, `rooms sync`) |
| `src/main.rs` | Entrypoint, CLI subcommand dispatch, terminal setup/teardown, panic hook, keyboard enhancement push/pop, async event loop |
| `src/api/mod.rs` | `CalendarBackend` trait and `CalendarEventsPage` |
| `src/api/oauth.rs` | OAuth 2.0 PKCE desktop flow, token storage (`0600` on Unix), auto-refresh, scope assembly |
| `src/api/google.rs` | Google Calendar API v3, Meet REST API v2, People API v1, `freeBusy` (chunked by 50), `sendUpdates` query params |
| `src/api/demo.rs` | Offline deterministic demo calendars, events, working locations, Meet notes, people directory, and room FreeBusy simulation |
| `src/model/mod.rs` | Core domain structs (`CalendarInfo`, `CalendarEvent`, `EventDraft`, `Attendee`, `RoomCandidate`, `RoomAvailability`, `WorkingLocationKind`, `SendUpdates`), `sort_calendars`, `can_rsvp`, HTML sanitization |
| `src/model/rrule.rs` | Human-readable RFC 5545 recurrence rule formatting |
| `src/config/mod.rs` | XDG/`~/.config/lazygcal` resolution, `AppConfig`, `RoomConfig`, `ExtraCalendarConfig`, YAML load/save/init |
| `src/config/theme.rs` | 9 theme presets (including 4 Catppuccin flavors with Mauve accents), color parsing, partial YAML overrides, comment-preserving preset saving |
| `src/config/keybinds.rs` | `Action` enum, `Keymap`, single/modifier/chord binding parser across 5 contexts |
| `src/app/mod.rs` | `App` state, modal state machine, background task polling, debounced People search & room FreeBusy lifecycle, `can_rsvp`, `my_email` |
| `src/app/actions.rs` | Action dispatcher for global, calendar, sidebar, detail, theme picker, and working location commands |
| `src/app/editor.rs` | `EventEditorState`, `EditorField`, `SelectedRoom`, UTF-8/CJK-safe `TextInput`, validation & draft building |
| `src/app/contacts.rs` | Local contact extraction, 3-layer contact merge/ranking, `has_other_guests`, `detect_external_guests` |
| `src/app/rooms.rs` | Room discovery (`config.yaml` + calendars + event attendees), Free-first ranking, `merge_synced_rooms`, `sync_rooms_from_backend` |
| `src/app/layout_calc.rs` | Month grid alignment, fixed-row time-grid metrics, overlapping event sub-column packing, all-day/multi-day clamping |
| `src/ui/mod.rs` | Root draw orchestration, header, status bar, toast rendering, flat solid event card renderer, CJK width helpers |
| `src/ui/sidebar.rs` | Centered mini-month calendar, `My calendars` / `Other calendars` grouped list with scroll |
| `src/ui/month_view.rs` | 7-column month grid and selected-day agenda |
| `src/ui/week_view.rs` | Fixed-height scrollable hourly week grid with dedicated working-location row |
| `src/ui/day_view.rs` | Unified day timeline, side-by-side multi-user columns (`v`), and live preview pane |
| `src/ui/detail_modal.rs` | Scrollable Event Details modal with conditional pinned `Going?` RSVP footer |
| `src/ui/editor_modal.rs` | Event create/edit modal with stacked `Rooms` / `Guests`, suggestions, FreeBusy badges, and IME cursor |
| `src/ui/overlays.rs` | Help, Search, Delete confirm, Add User Calendar, Working Location, Theme Picker, Send Invites, and External Guests modals |
| `tests/ui_render.rs` | Ratatui `TestBackend` integration tests at `140x42` and `80x24` |

## 3. CLI Specification

### Global Options

- `--demo` — Run against `DemoBackend` (no credentials or network required).
- `--view <month|week|day>` — Override `default_view` from `config.yaml`.
- `--credentials <PATH>` — Override path to GCP OAuth 2.0 client JSON.

### Subcommands

| Command | Flags | Behavior |
| --- | --- | --- |
| `lazygcal init` | `--force` | Writes starter `config.yaml`, `theme.yaml`, and `key-binds.yaml` under `~/.config/lazygcal/`. Skips existing files unless `--force` is passed. |
| `lazygcal auth login` | — | Runs PKCE browser OAuth 2.0 flow requesting scopes enabled in `config.yaml`, writes `token.json` (`0600` on Unix). |
| `lazygcal auth logout` | — | Deletes the stored `token.json`. |
| `lazygcal auth status` | — | Prints config dir, credentials path/presence, token expiry, refresh token presence, and granted scopes. |
| `lazygcal rooms sync` | `--past-days <N>` (default `365`), `--future-days <N>` (default `90`), `--dry-run` | Scans `calendarList`, `extra_calendars`, and event history for meeting rooms (`resource: true` or `*@resource.calendar.google.com`). Skips scanning room calendars themselves and `#holiday@group.v.calendar.google.com`. Per-calendar fetch errors emit stderr warnings and continue. Merges into `config.yaml`'s `rooms` preserving existing order and non-empty custom names; fills missing/blank names. Never modifies `config.yaml` when `--dry-run` or `--demo` is set, or when no rooms are added/updated. |

## 4. Authentication, OAuth Scopes & Account Compatibility

`lazygcal` uses a **Desktop app** OAuth 2.0 client JSON with PKCE (`S256`) and stores the resulting token locally with `0600` permissions on Unix.

| Config Flag | Default | OAuth Scopes Requested | API |
| --- | --- | --- | --- |
| *(always)* | on | `https://www.googleapis.com/auth/calendar` | Google Calendar API v3 (`calendarList`, `events`, `freeBusy`) |
| `enable_meet_api` | `true` | `meetings.space.readonly`, `meetings.space.settings` | Google Meet REST API v2 (Gemini smart notes) |
| `enable_people_api` | `true` | `contacts.readonly`, `contacts.other.readonly` | Google People API v1 (`searchContacts`, `otherContacts:search`) |
| `enable_directory_api` | `true` | `directory.readonly` | Google People API v1 (`searchDirectoryPeople`) |

`enable_rooms` uses the existing `calendar` scope (no extra scope or re-authentication required).

### Workspace vs. Personal Gmail (`@gmail.com`)

| Feature | Google Workspace | Personal Gmail |
| --- | --- | --- |
| Calendar CRUD, RSVP, Working Location | Supported | Supported (Working Location if account enables it) |
| `enable_people_api` (Contacts / Other Contacts) | Supported | Supported |
| `enable_directory_api` (Org directory search) | Supported | Not applicable (set `false`) |
| `enable_rooms` (Meeting rooms & `freeBusy`) | Supported | Not applicable (set `false`) |
| External guest warning (`ConfirmExternalGuests`) | Enabled | Skipped for `gmail.com` / `googlemail.com` owners |
| Gemini meeting notes (`enable_meet_api`) | Organizer/host dependent | Organizer/host dependent (`[N/A]` if denied) |

Recommended `config.yaml` overrides for personal `@gmail.com` accounts:

```yaml
enable_directory_api: false
enable_rooms: false
```

## 5. Views, Grid Layout & Visual Design

### 5.1 Sidebar

- Mini-month calendar (22-column grid centered within `inner.width`). On short terminals (`area.height < 18`), the sidebar switches to a single unified scrollable box containing the mini-month, divider, and calendar list with a scrollbar.
- Calendars sorted via `sort_calendars()` (primary first, then owned non-extra calendars, then subscribed/shared calendars, then `@`-tagged extra users; `color_index` is reassigned so primary uses index `0`).
- Grouped into two labeled sections with vertical scroll tracking:
  - **My calendars**: `primary` or non-extra calendars with `access_role == "owner"`.
  - **Other calendars**: subscribed/shared calendars (e.g. `Holidays in Japan`, `Birthdays`, read-only shares) and extra added users (`a`). No `+` icon on the heading.
- **Resizable width**: Controlled via `sidebar_width` (`24..=60`, default `26`, step `2`). Clamped to `min(60, terminal_width - 40)` so the main calendar always retains at least 40 columns. On wide terminals (`>= 80` cols), pressing `Ctrl+]` (`>`) while the sidebar is hidden re-shows it. Persisted to `config.yaml` when not running in `--demo` mode.
- **Narrow-terminal drawer mode (`< 80` cols)**: The calendar occupies full width by default. Pressing `b` or `Tab` opens the sidebar as a left-docked overlay drawer (focused on `Sidebar`), and `b`, `Tab`, `l`, `Right`, `Esc`, or view-switch keys (`1`/`2`/`3`/`m`/`w`/`t`) close it without altering the saved inline `show_sidebar` preference. Pressing `Ctrl+]` (`>`) opens the drawer (focusing `Sidebar`) and widens it on subsequent presses; pressing `Ctrl+[` (`<`) shrinks it and closes the drawer (returning focus to `Calendar`) when shrunk past `MIN_SIDEBAR_WIDTH` (`24`). Resizing back to `>= 80` cols automatically closes the drawer and restores inline layout.

### 5.2 Month / Week / Day Grids

- **Month (`1`/`m`)**: 7-column grid respecting `week_start` (`monday` or `sunday`) plus selected-day agenda.
- **Week (`2`/`w`) & Day (`3`)**:
  - Fixed `rows_per_hour` (default `3`, clamped `2..=6`, ~45px/hour at 15px/row).
  - Minimum height fills the full terminal height.
  - Overlapping timed events pack into sub-columns.
  - `j`/`k` (`↓`/`↑`) cycles events within the selected day when events exist, and falls back to scrolling the hour cursor on empty days.
  - `J`/`K` (`Ctrl+e`/`Ctrl+y`) scrolls the time grid 1 hour at a time; auto-scroll follows the actual visible hour count (`terminal_height`) rather than a fixed window.
  - Vertical scrollbars render on the right edge of Week/Day time grids (and Day preview pane) when content exceeds the viewport height; Week view caps all-day rows at 2 when inner height `< 14`.
  - Day view toggles side-by-side **multi-user columns** with `v`.
- **Working Location Row (`Loc`)**: Rendered separately above all-day event rows in Week and Day views (`⌂ Home`, `⌷ Office`, `⌖ <custom>`).

### 5.3 Event Cards

- Flat solid geometry using `▄` / `▀` half-block caps (no rounded corners, no focus underline).
- Consistent top/left padding; text clips cleanly to available width without ellipsis.
- Unaccepted (`NeedsAction`) and `Declined` invites render with a muted tint against cell background.

## 6. Modals & Interactive Workflows

### 6.1 Event Details (`Enter`)

Displays sections in order:
1. Color swatch & Title
2. Date, Time, and formatted Recurrence (`RRULE`)
3. Join with Google Meet (`[m]` Join, `[y]` Copy)
4. Join by phone & PIN (`[p]` Copy) + More phone numbers (`[P]` Open)
5. Turn on Gemini meeting notes (`[g]` Toggle; `[ON]` / `[OFF]` / `[N/A]`)
6. Location (`ev.location`, when non-empty)
7. Rooms (`ev.room_resources()`, separate heading `⌷  N room(s)` with per-room status icon/color)
8. Guests (count breakdown + per-guest status icon, `Organizer` / `You` / `Optional` badges, comment)
9. Notice (resolved reminders)
10. Edited by (Calendar, Organizer, Creator if different, Updated timestamp)
11. Description (sanitized HTML)
12. Pinned **Going?** RSVP footer (`[Y: Yes]`, `[N: No]`, `[M: Maybe]`)

**Conditional RSVP (`Going?`) visibility & guard**:
- `CalendarEvent::is_self_organizer()` is `true` if `organizer.is_self`, or any self attendee has `organizer: true`, or `organizer.email` matches a self attendee email (case-insensitive).
- `CalendarEvent::can_rsvp()` requires `event_type == EventType::Default`, `!is_self_organizer()`, and an attendee with `is_self == true`.
- `App::can_rsvp(ev)` additionally excludes `is_extra_user` calendars and non-primary calendars whose `access_role` is neither `"owner"` nor `"writer"`.
- `creator.is_self` alone does **not** disable RSVP (so an event created on a shared calendar where the user is invited as a non-organizer remains RSVP-able).
- When `app.can_rsvp(ev)` is `false`, the divider and `Going?` bar are omitted (giving full height to the body) and `Y`/`N`/`M` actions plus backend `rsvp_event` return errors.
- `CalendarEvent::my_response_status()` remains unchanged for event card tinting.

### 6.2 Event Editor (`c`/`a`, `e`)

Field order:
`Calendar` → `Title *` → `All day` → `Start Date` → `[Start Time]` → `End Date` → `[End Time]` → `Location` → `[Rooms]` (if `enable_rooms`) → `Guests` → `Google Meet` → `Notice (min)` → `Description`.

- `Start Time` and `End Time` are skipped when `All day` is checked.
- `Rooms` is skipped when `enable_rooms` is `false` (existing rooms on an edited event are still preserved in `EventDraft::rooms`).
- **Event Editor** (`editor_modal.rs`) and **all fixed-height overlays** (`overlays.rs`) clamp height to the terminal and scroll vertically with a right-side scrollbar to keep the active field/selection (and shifted IME hardware cursor) visible on short terminals.
- **CJK / IME hardware cursor**: All text-input modals (`Event Editor`, `Search`, `Add User Calendar`, `Working Location` custom input) compute display width via `visible_text_input()` and position the real terminal cursor via `frame.set_cursor_position(...)` so IME preedit candidates appear at the active field.

### 6.3 Guests Autocomplete

- Confirmed human guests stack vertically (`guest_list: Vec<String>`), paired with a dedicated single-entry `Add Guest` input.
- 3-layer hybrid merge: locally loaded calendars/events (`[Cal]`), Workspace directory (`[Dir]`, `enable_directory_api`), and personal/other contacts (`[Contacts]`, `enable_people_api`), with a 200ms debounce for remote queries.
- Suggestion navigation uses `↓`/`↑` (and `Ctrl+n`/`Ctrl+p`); bare `n`/`p` always type text.
- `Tab`/`Enter` adds the highlighted candidate; `,` commits email tokens; `Backspace` on an empty input pops the last confirmed guest.

### 6.4 Rooms & FreeBusy Availability

- Confirmed rooms stack vertically (`room_list: Vec<SelectedRoom>`), paired with a dedicated `Rooms` / `Add Room` input.
- Sources: static entries from `config.yaml` (`rooms`), subscribed `*@resource.calendar.google.com` calendars, and `resource: true` attendees seen in loaded events.
- **FreeBusy querying**:
  - `POST /calendar/v3/freeBusy` with `calendarExpansionMax: 50`, deduplicated and chunked in batches of 50 (up to 250 rooms in deterministic order).
  - Debounced by 200ms when entering `Rooms` or changing start/end dates or times; cached per `(start_utc, end_utc)` window; invalidated on event save/delete.
  - API failures display an error toast (`Room availability check failed: ...`).
- **Ranking**: Always orders candidates `Free` → `Busy` → `Unknown` (`[Free]` / `[Busy]` / `[?]` or `[...]`), preserving prefix match, frequency, source, label, and email tie-breaking within each tier.
- When `room_ac_active` is `true`, async FreeBusy re-sorting keeps the explicitly highlighted room email selected by updating `room_ac_selected`.
- **Non-trapping `Tab`**: When the `Rooms` input is empty and no suggestion is actively selected, `Tab` advances to `Guests`.
- Validation rejects non-email leftover text in `Rooms` on save.
- `build_draft_body` manages `resource: true` room attendees independently from human `draft.attendees`, preserving kept rooms/guests and their metadata while dropping removed entries.

### 6.5 Two-Step Invitation & External Guest Confirmation

Triggered only when saving an event that includes human guests other than the owner (booking rooms alone skips both modals):

1. **Step 1 — `ConfirmSendInvites`**: Choose whether to send invitation emails (`[1] Send` → `SendUpdates::All`, `[2] Don't send` → `SendUpdates::None`, `[3]/[Esc] Back to editor`).
2. **Step 2 — `ConfirmExternalGuests`** (shown only when external-domain guests exist and the owner is not `gmail.com`/`googlemail.com`): Title `"Guests from outside your organization"`, lists external guest emails (excluding `@resource.calendar.google.com`), safe default `[1] Continue editing` vs `[2] Invite all guests`.

The event write (`events.insert` / `events.patch`) and `sendUpdates` query parameter execute only after completing the final confirmation step.

### 6.6 Working Location (`W`)

Modal supporting `Home`, `Office`, `Custom` (free text with IME cursor), and `Clear`, managing Google Calendar's adjacent 1-day `workingLocation` events on the primary calendar.

### 6.7 Theme Picker (`T`)

- Lists all 9 presets: `google_dark`, `catppuccin_latte`, `catppuccin_frappe`, `catppuccin_macchiato`, `catppuccin_mocha`, `tokyo_night`, `dracula`, `nord`, `light` (kebab-case aliases like `catppuccin-mocha` are also accepted).
- Catppuccin presets use **Mauve** accents:
  - Latte: `#8839ef`
  - Frappé: `#ca9ee6`
  - Macchiato: `#c6a0f6`
  - Mocha: `#cba6f7`
- Moving focus (`j`/`k`, `↓`/`↑`, `1-9`) does **not** alter the live theme. Press `p` or `Space` (`theme_picker.preview`) to preview, `Enter` to apply and persist to `theme.yaml` (preserving existing comments and overrides), or `Esc`/`q` to cancel and revert.

### 6.8 Other Overlays

- **Search (`/`)**: Live search across loaded events with IME cursor support.
- **Add User Calendar (`a` in Sidebar)**: Hybrid email autocomplete matching Guests.
- **Delete Confirmation (`x`/`D`)**: Confirms event deletion before calling `events.delete`.
- **Help (`?`)**: Scrollable keybinding reference generated from the active `Keymap`.

## 7. Configuration Files (`~/.config/lazygcal/`)

Configuration directory resolution always uses `$XDG_CONFIG_HOME/lazygcal` when set and non-empty, otherwise `$HOME/.config/lazygcal` (including on macOS; `dirs::config_dir()` is intentionally avoided).

### 7.1 `config.yaml`

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `default_view` | `month \| week \| day` | `week` | Overridden by `--view` |
| `week_start` | `monday \| sunday` | `monday` | Month/week start day |
| `work_day_start_hour` | `u8` (`0..=23`) | `8` | Initial scroll hour |
| `work_day_end_hour` | `u8` (`1..=24`) | `20` | Reverts to `8..20` if `<= start` |
| `rows_per_hour` | `u16` (`2..=6`) | `3` | Fixed height (~45px/hr at 15px/row) |
| `sidebar_width` | `u16` (`24..=60`) | `26` | Updated by `Ctrl+[`/`Ctrl+]` (`<`/`>`) |
| `use_24h` | `bool` | `true` | Time display format |
| `enable_meet_api` | `bool` | `true` | Request Meet v2 scopes |
| `enable_people_api` | `bool` | `true` | Request Contacts read-only scopes |
| `enable_directory_api` | `bool` | `true` | Request Workspace directory scope |
| `enable_rooms` | `bool` | `true` | Show `Rooms` field in editor |
| `rooms` | `Vec<{ email, name? }>` | `[]` | Static room list (populated by `rooms sync`) |
| `credentials_path` | `Option<PathBuf>` | `None` | Defaults to `~/.config/lazygcal/credentials.json` (`~/` expanded) |
| `token_path` | `Option<PathBuf>` | `None` | Defaults to `~/.config/lazygcal/token.json` (`~/` expanded) |
| `extra_calendars` | `Vec<{ email, label?, color?, visible? }>` | `[]` | Also managed via sidebar `a` / `x` |
| `disabled_calendars` | `Vec<String>` | `[]` | Calendar IDs hidden by default |

### 7.2 `theme.yaml`

Supports `preset` (defaults to `google_dark`) plus optional overrides for every color slot (`background`, `surface`, `popup_bg`, `text`, `text_muted`, `text_inverse`, `border`, `border_focused`, `grid_line`, `grid_hour_label`, `accent`, `today_bg`, `today_fg`, `selected_bg`, `selected_fg`, `current_time_line`, `weekend_fg`, `other_month_fg`, `status_accepted`, `status_declined`, `status_tentative`, `status_awaiting`, `meet_link`, `phone_link`, `gemini_accent`, `error`, `warning`, `success`, `calendar_palette`). Values accept `#RRGGBB` / `#RGB`, named ANSI colors, or `0..=255` color indices.

### 7.3 `key-binds.yaml`

Partial or full overrides grouped into `global`, `calendar`, `sidebar`, `detail`, and `theme_picker`. Each action accepts a single key string or list of key strings (including modifiers like `Ctrl+d` and chords like `gg`).

| Context | Action | Defaults |
| --- | --- | --- |
| `global` | `quit` / `help` / `refresh` / `toggle_sidebar` | `["q", "Ctrl+c"]` / `["?"]` / `["r", "Ctrl+r"]` / `["b"]` |
| `global` | `shrink_sidebar` / `grow_sidebar` / `toggle_focus` | `["Ctrl+[", "<"]` / `["Ctrl+]", ">"]` / `["Tab"]` |
| `global` | `view_month` / `view_week` / `view_day` | `["1", "m"]` / `["2", "w"]` / `["3"]` |
| `global` | `jump_today` / `search` / `new_event` / `switch_theme` | `["t"]` / `["/"]` / `["c", "a"]` / `["T"]` |
| `calendar` | `move_left` / `move_right` / `move_down` / `move_up` | `["h", "Left"]` / `["l", "Right"]` / `["j", "Down"]` / `["k", "Up"]` |
| `calendar` | `prev_period` / `next_period` / `next_event` / `prev_event` | `["H", "["]` / `["L", "]"]` / `["n"]` / `["p"]` |
| `calendar` | `scroll_down` / `scroll_up` | `["J", "Ctrl+e"]` / `["K", "Ctrl+y"]` |
| `calendar` | `page_down` / `page_up` / `jump_top` / `jump_bottom` | `["Ctrl+d"]` / `["Ctrl+u"]` / `["gg"]` / `["G"]` |
| `calendar` | `open_detail` / `edit_event` / `delete_event` | `["Enter"]` / `["e"]` / `["x", "D"]` |
| `calendar` | `toggle_multi_user_columns` / `edit_working_location` | `["v"]` / `["W"]` |
| `sidebar` | `move_down` / `move_up` / `toggle_calendar` | `["j", "Down"]` / `["k", "Up"]` / `["Space", "Enter"]` |
| `sidebar` | `add_user_calendar` / `remove_user_calendar` / `focus_calendar` | `["a"]` / `["x", "d"]` / `["l", "Right", "Tab", "Esc"]` |
| `detail` | `close` / `scroll_down` / `scroll_up` | `["Esc", "q"]` / `["j", "Down"]` / `["k", "Up"]` |
| `detail` | `edit_event` / `delete_event` / `open_in_browser` | `["e"]` / `["x", "D"]` / `["o"]` |
| `detail` | `join_meet` / `copy_meet` / `open_more_phones` / `copy_phone` / `toggle_gemini_notes` | `["m"]` / `["y"]` / `["P"]` / `["p"]` / `["g"]` |
| `detail` | `rsvp_yes` / `rsvp_no` / `rsvp_maybe` | `["Y", "1"]` / `["N", "2"]` / `["M", "3"]` |
| `theme_picker` | `preview` | `["p", "Space"]` |

## 8. Known Google API Limitations & Design Notes

- **Non-admin room discovery**: Google Calendar API v3 has no endpoint to list all organization meeting rooms; `Admin SDK Directory API` (`resources.calendars.list`) requires Workspace administrator privileges. CalDAV and `https://calendar.google.com/calendar/syncselect` only expose calendars already added to the user's calendar list (which REST API v3 `calendarList.list` already reads). `lazygcal rooms sync` bridges this by scanning subscribed calendars and event history into `config.yaml`.
- **`[?]` room availability**: Shown when `freeBusy` returns per-calendar `errors` (e.g., `notFound` for deleted, external, or restricted rooms), while loading is not yet complete, or when editor start/end date/time input is invalid.
- **Per-attendee hybrid status**: Calendar API v3 does not expose labels like "in a meeting room" vs. "joining virtually"; `lazygcal` displays guests and room resources separately.
- **Organizer RSVP restriction**: Google Calendar disallows organizers from RSVPing to their own events; `lazygcal` hides `Going?` and rejects RSVP calls accordingly.
- **`Ctrl+[` vs. `Esc`**: Legacy terminals emit `0x1B` for both keys. When supported, `lazygcal` pushes `KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES` (popped on exit and in the panic hook) and provides `<` / `>` fallbacks; plain `[` / `]` stay bound to period navigation.
- **People API label in GCP Console**: `"Google Enterprise API"` is GCP's owner label for Workspace-family APIs; `contacts.readonly` and `contacts.other.readonly` work on personal Gmail, while `directory.readonly` is Workspace-only.

## 9. Testing & Verification

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo build
```

- **Unit tests** live beside their modules (`api::google`, `api::oauth`, `api::demo`, `app::contacts`, `app::editor`, `app::layout_calc`, `app::rooms`, `config`, `config::keybinds`, `config::theme`, `model`, `model::rrule`, `ui`).
- **Integration tests** in `tests/ui_render.rs` render full frames via Ratatui's `TestBackend` at both `140x42` and `80x24`, verifying layout bounds, IME cursor positioning, sidebar grouping/resizing, Catppuccin theme previewing, stacked Guests/Rooms autocomplete, FreeBusy Free-first sorting, Working Location management, two-step invite confirmation, and conditional `Going?` RSVP visibility.
