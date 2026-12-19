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
3. [ ] Settings: themes, colors, pixel font, wallpaper with dim/blur
4. [ ] Local SQLite sessions + analytics screens
5. v0.1 release
6. Online: Worker + Room DO, optional Discord sign-in, friends

## Known gaps

- `crates/app` has not been compiled by its author's tooling; expect to fix a
  few GPUI signature differences on first build.
- Auto-start of the next phase, sound on phase end, and settings for durations
  are not implemented yet.
