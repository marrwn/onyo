# Building studyroom

Two commands, once the prerequisites below are installed:

```bash
cargo test -p studyroom-core    # logic only, no GPU needed
cargo run -p studyroom-app      # opens the window
```

## Windows (the target machine)

1. **Rust toolchain** — install from <https://rustup.rs> and accept the default
   `stable-x86_64-pc-windows-msvc` toolchain.
2. **Visual Studio Build Tools** — the MSVC linker is required by the toolchain.
   Install "Desktop development with C++" from
   <https://visualstudio.microsoft.com/visual-cpp-build-tools/>. (Rustup offers
   to do this for you on first run if it is missing.)
3. **A GPU driver with Vulkan or D3D** — GPUI renders on the GPU. Any current
   Intel/AMD/NVIDIA driver is fine.
4. Then, in the project folder:

   ```powershell
   cargo run --release -p studyroom-app
   ```

   The first build compiles the whole GPUI stack and takes a while (several
   minutes on a normal machine). Later builds are fast.
5. The binary ends up at `target\release\studyroom.exe`. Copy it anywhere you
   like; it has no runtime dependencies to install.

## Linux

GPUI needs a display and the graphics/input development packages. On
Debian/Ubuntu:

```bash
sudo apt install build-essential pkg-config \
  libx11-dev libxkbcommon-dev libwayland-dev \
  libvulkan-dev libfontconfig-dev libfreetype-dev libssl-dev
cargo run -p studyroom-app
```

Wayland and X11 are both supported; a software Vulkan driver (lavapipe) is
enough for a smoke test.

## macOS

Xcode command line tools (`xcode-select --install`), then
`cargo run -p studyroom-app`.

## Where things are stored

| What          | Windows                              | Linux                          |
| ------------- | ------------------------------------ | ------------------------------ |
| Settings      | `%APPDATA%\studyroom\config\settings.toml` | `~/.config/studyroom/settings.toml` |
| Session log   | `%APPDATA%\studyroom\data\sessions.db`     | `~/.local/share/studyroom/sessions.db` |
| Wallpaper copy| `%APPDATA%\studyroom\data\backgrounds\`    | `~/.local/share/studyroom/backgrounds\` |

Nothing is sent anywhere. There is no network code in the project.
