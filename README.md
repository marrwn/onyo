# studyroom (working name)

Local-first study timer. v0.1 = fully offline. Online rooms (Cloudflare
Workers + Durable Objects) come after shipping v0.1.

## Layout

```
crates/core   UI-free logic (timer state machine). std only. Unit tested.
crates/app    GPUI + gpui-kit window. Thin: renders core state, forwards input.
```

Rule: `core` never imports GPUI or the network. Room mode will reuse it.

## Run

```bash
cargo test -p studyroom-core     # timer logic tests
cargo run  -p studyroom-app      # the window
```

Platform prerequisites for GPUI: see https://gpui-kit.com/docs/getting-started

## Milestones

1. [x] Window matching the Figma layout (placeholders for wallpaper/music)
2. [x] Real timer engine (start/pause/skip, focus/break phases)
3. Settings and appearance
   - [x] A. Settings model + TOML load/save (crates/core/src/settings.rs)
   - [x] B. Theme presets applied to the UI
   - [x] C. Bundled open-source fonts
   - [x] D. Wallpaper with dim and blur
4. [ ] Local SQLite sessions + analytics screens
5. v0.1 release
6. Online: Worker + Room DO, optional Discord sign-in, friends

## Settings file

Created on first run in the OS config directory (Linux:
`~/.config/studyroom/settings.toml`). The Settings page edits every key (timer
lengths, theme, font, colors, wallpaper, sidebar state) and saves immediately.
The file can still be edited by hand. A broken file is moved to
`settings.toml.bad-<time>` and defaults are used; the app always starts.

## Known gaps

- `crates/app` has not been compiled by its author's tooling; expect to fix a
  few GPUI signature differences on first build.
- Auto-start of the next phase, sound on phase end, and settings for durations
  are not implemented yet.
sss
