# studyroom (working name)

Local-first study timer. v0.1 is fully offline: no network, no account, no
telemetry. Online rooms (Cloudflare Workers + Durable Objects) come after
v0.1 ships.

## Layout

```
crates/core   UI-free logic. No GPUI, no network. Unit tested.
  timer.rs      the timer state machine (start/pause/skip, focus/break, auto-start)
  settings.rs   the TOML settings file: load, repair, atomic save
  theme.rs      presets, custom themes, contrast maths
  sessions.rs   the SQLite session log
  stats.rs      pure aggregation for the analytics screen (no clock, no IO)
  sound.rs      the end-of-phase chime, generated as a WAV
crates/app    GPUI + gpui-kit window. Thin: renders core state, forwards input.
  fonts.rs          the four bundled fonts
  analytics_view.rs the Analytics page
  ...
```

Rule: `core` never imports GPUI or touches the network. Room mode will reuse it.

## Run

```bash
cargo test -p studyroom-core     # timer, settings, theme, sessions, stats, sound
cargo run  -p studyroom-app      # the window
```

Platform prerequisites for GPUI are in [BUILDING.md](BUILDING.md). Short
version: a Rust toolchain, and on Windows the MSVC build tools; on Linux the
usual X11/Wayland, Vulkan, fontconfig and xkbcommon development packages.

## Milestones

1. [x] Window matching the Figma layout (placeholders for wallpaper/music)
2. [x] Real timer engine (start/pause/skip, focus/break phases)
3. Settings and appearance
   - [x] A. Settings model + TOML load/save (crates/core/src/settings.rs)
   - [x] B. Theme presets applied to the UI
   - [x] C. Bundled open-source fonts
   - [x] D. Wallpaper with dim and blur
4. [x] Local SQLite sessions + analytics screen
5. [ ] v0.1 release (needs a build on each platform, then a tag)
6. [ ] Online: Worker + Room DO, optional Discord sign-in, friends

## Settings file

Created on first run in the OS config directory (Windows
`%APPDATA%\studyroom\config\settings.toml`, Linux
`~/.config/studyroom/settings.toml`). The Settings page edits every key (timer
lengths, auto-start, chime, theme, font, wallpaper, sidebar state) and saves
immediately. The file can still be edited by hand. A broken file is moved to
`settings.toml.bad-<time>` and defaults are used; the app always starts.

## Session log

Finished phases are written to a local SQLite file in the OS data directory
(Windows `%APPDATA%\studyroom\data\sessions.db`, Linux
`~/.local/share/studyroom/sessions.db`). One row per phase: when it started and
ended, how long it was planned for, how long it actually ran, and whether it
finished. Skipped phases with no elapsed time are not logged. Nothing leaves
the machine; delete the file to start over, or use "Reset history" on the
Analytics page.

## Fonts

Four families ship inside the binary, all under the SIL Open Font License, with
their licence texts in `crates/app/assets/fonts/`:

| Choice  | Family          | Used for                    |
| ------- | --------------- | --------------------------- |
| Pixel   | Press Start 2P  | retro/pixel look            |
| Mono    | IBM Plex Mono   | terminal look, clear digits |
| Rounded | Varela Round    | soft, friendly              |
| Serif   | Crimson Text    | paper-like                  |

They are registered with the text system at startup, so they render even on a
machine with no fonts installed.

## Sound

The end-of-phase chime is generated in `crates/core/src/sound.rs` as a small
WAV, written to the temp directory and played by the OS: `PlaySound` on
Windows, `afplay` on macOS, `paplay`/`aplay` on Linux. No audio library, no
bundled audio file. Turn it off in Settings → Timer → Chime.

## Known gaps

- A phase that ends while the app is closed is not reconstructed; the timer is
  in-memory only, so closing the app resets the current phase.
- The music card on the Home page is a placeholder.
- `crates/app` has only been compiled on Linux in a headless sandbox; the
  window itself has not been visually checked on Windows.
