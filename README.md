<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/logo.png" />
    <source media="(prefers-color-scheme: light)" srcset="assets/logo/logo_dark.png" />
    <img src="assets/logo/logo.png" alt="Onyo logo" width="128" />
  </picture>
</p>

<h1 align="center">Onyo</h1>

<p align="center">
  A local-first desktop study timer with focus analytics, synced music lyrics, custom themes, and optional real-time study rooms.
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: AGPL-3.0" src="https://img.shields.io/badge/license-AGPL--3.0-blue.svg" /></a>
  <img alt="Version" src="https://img.shields.io/badge/version-0.3.0-lightgrey.svg" />
  <img alt="Built with Rust & GPUI" src="https://img.shields.io/badge/built%20with-Rust%20%2B%20GPUI-orange.svg" />
</p>

---

<p align="center">
  <img src="assets/screenshot.jpg" alt="Onyo screenshot" width="800" />
</p>

## Features

- **Focus Timer** — Start, pause, and skip across focus and break phases, with configurable durations, auto-start for the next phase, audio chimes (`rodio`), and daily goals.
- **Session History & Analytics** — Local SQLite database (`rusqlite`) tracks completed sessions with statistics views and progress metrics.
- **Themes, Fonts & Wallpapers** — Built-in theme presets, editable custom colors, bundled open-source fonts with a font selector, custom wallpapers with dim and blur, and an `F11` fullscreen toggle.
- **Music & Lyrics** — Now-playing media control integration (Windows SMTC) with synced lyrics support.
- **Study Rooms & Friends** — Optional real-time rooms powered by Cloudflare Workers, Durable Objects, WebSockets, and D1, plus friend lists.
- **Discord Rich Presence** — Show your current study session status on Discord.
- **Updates & Changelog** — Built-in About and Changelog tabs with update checking.

## Project Layout

```text
crates/
  core/      UI-free timer state machine, settings, theme, and stats logic (std + serde + toml)
  app/       GPUI + gpui-kit desktop application (binary: Onyo)
  network/   Update checking and changelog fetching
server/      Cloudflare Worker + Durable Objects + D1 backend for online rooms and friends
assets/      Application icons, logos, and bundled assets
```

`crates/core` has no GPUI or network dependencies so core timer logic stays cleanly separated and unit tested.

## Getting Started

### Prerequisites

- [Rust](https://www.rust-lang.org/tools/install) (2021 edition)
- Platform prerequisites for GPUI: see the [gpui-kit getting started guide](https://gpui-kit.com/docs/getting-started)

### Run & Test

```bash
# Run core timer logic tests
cargo test -p studyroom-core

# Run the desktop app
cargo run -p studyroom-app
```

> **Note:** On Windows, `crates/app` embeds the application icon via `embed-resource` and `app.rc`. A release installer script is also included at `installer.iss`.

## Configuration

On first run, Onyo creates a TOML settings file in your OS configuration directory (for example, `~/.config/studyroom/settings.toml` on Linux).

All options—timer lengths, theme preset, custom colors, font, wallpaper, sidebar state, and more—can be edited directly in the **Settings** view and are saved immediately. If the file ever becomes invalid, Onyo backs it up to `settings.toml.bad-<timestamp>` and starts cleanly with defaults.

## License

Licensed under the [GNU Affero General Public License v3.0](LICENSE).
