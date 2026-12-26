<p align="center">
  <img src="packaging/icons/aether.png" width="128" height="128" alt="Aether icon">
</p>

<h1 align="center">Aether</h1>

<p align="center">
  A fast, native desktop Discord client written in Rust and rendered on the GPU with <a href="https://gpui.rs">GPUI</a>.<br>
  No Electron, no Chromium, no JavaScript runtime.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/license-Apache--2.0%20OR%20MIT-blue" alt="License: Apache-2.0 OR MIT">
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-lightgrey" alt="Platforms">
  <img src="https://img.shields.io/badge/status-beta-orange" alt="Status: beta">
</p>

> [!WARNING]
> **Aether is not affiliated with, endorsed by, or sponsored by Discord Inc.**
> "Discord" and the Discord logo are trademarks of Discord Inc. This is an independent, unofficial project.
> Third-party clients are not permitted by Discord's Terms of Service, and using one may result in your
> account being limited or terminated. Use at your own risk.

## Credits

Aether is a modified derivative work built on top of **[Discord Phoenix (`RoxasYTB/project-phoenix`)](https://github.com/RoxasYTB/project-phoenix)**, dual-licensed under Apache-2.0 OR MIT. See [`NOTICE`](NOTICE), [`LICENSE-MIT`](LICENSE-MIT), and [`LICENSE-APACHE`](LICENSE-APACHE) for full attribution and license terms.

## What Aether Adds & Fixes

### Windows & Media Reliability
- **Smooth video playback in the main window** — fixed frame invalidation so streams and cameras no longer drop to ~1 FPS when the mouse is idle.
- **Better stream receiving** — selects the highest-quality simulcast layer instead of the lowest, sends real tile pixel counts, recovers cleanly after pauses, and requests initial keyframes even on static screens.
- **Screen sharing (Go Live) fixes** — fixed native-resolution `ddagrab` + `h264_nvenc` format conversion, added non-blocking RTP pacing, improved reconnect/server-migration recovery, shortened screen-share GOP, and captured FFmpeg diagnostics instead of failing silently.
- **Windows stream audio resilience** — uses Opus `Audio` mode for games/music, adds silence holdover, and retries WASAPI process loopback after playback device changes.
- **DM & group call video/streaming** — enabled screen sharing in DMs/group DMs and fixed PiP and layout pixel reporting in private calls.
- **Navigation & voice UX fixes** — fixed jump-to-message from search results (including `from:` filters, threads, and detached windows) and fixed Fake Deafen auto-enabling around Settings (plus muting the microphone while active).

### Built-in Customizations (`Settings → Aether`)
Organized into sidebar-navigable sections with full **English** and **Russian** localization:

- **Performance & Games** — TeamSpeak 3 / Game Mode (~30 ms voice latency target, audio thread priority, unfocused animation pause) and Anti-Telemetry.
- **Theme & Background** — theme presets (`Aether Sky`, `Aether Purple`, `Midnight Violet`, `Dusk Plum`, `Adaptive Photo`, `Classic`), custom accent colors, 60 FPS GPU live wallpaper effects, bring-your-own background image, independent background & panel opacity, glass panels, adaptive palette extraction, and Zen Mode (`Ctrl+Shift+Z`).
- **Voice & Streams** — unlock stream quality presets, 400% per-user volume boost, live call equalizer, speaking indicator, call duration timer, Fake Deafen toggle button (mutes mic while active), and voice channel join/leave log.
- **Chat & Tools** — custom emoji/sticker fallback, automatic long-message splitting (>2000 chars), RU↔EN keyboard layout converter (`Ctrl+Shift+L`), inline message translator, double-click edit/reply, tracking parameter stripper, and one-click media downloads (`Downloads/Aether`).
- **Privacy, Logs & Profiles** — local deleted/edited message logger, friend change notifier, silent typing, invisible read, hidden channel visibility, local user tags, local name/avatar history, quick copy, and account creation dates.
- **Custom Sounds** — assign your own `.wav`, `.mp3`, or `.ogg` files for incoming calls, voice join, and voice leave.

## Requirements

- **Windows 10/11 (x86_64)** (Linux and macOS inherit upstream build support).
- **Optional (recommended for voice/video/screen sharing):** [`ffmpeg`](https://ffmpeg.org/) installed on `PATH` or placed as `ffmpeg.exe` right next to `aether.exe`.
- No background assets or copyrighted artwork are bundled; select any local image you like under **Settings → Aether → Theme & Background**.

## Building from Source

Requires a recent stable Rust toolchain (`rustup`).

```sh
git clone https://github.com/Naohie/aether.git
cd aether
cargo build --release -p phoenix-app --bin aether
```

- **Windows:** requires Visual Studio 2022 Build Tools (MSVC C++ toolchain + CMake) and the Windows SDK.
- **Linux:** install `pkg-config libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev libxcb1-dev libfontconfig-dev libssl-dev libasound2-dev libopus-dev cmake`.
- **macOS:** install Xcode Command Line Tools (`autoconf automake libtool` for static Opus).

## Privacy & Security

- Your Discord token is stored in the OS credential store (Windows Credential Manager, Secret Service/KWallet, or macOS Keychain) and is only sent to Discord over TLS.
- Built-in analytics/telemetry blocking is available under **Settings → Aether**.
- See [`SECURITY.md`](SECURITY.md) for security details and vulnerability reporting guidelines.

## License

Licensed under either of:

- **[Apache License, Version 2.0](LICENSE-APACHE)**
- **[MIT License](LICENSE-MIT)**

at your option. Please preserve [`LICENSE-MIT`](LICENSE-MIT), [`LICENSE-APACHE`](LICENSE-APACHE), and [`NOTICE`](NOTICE) in any redistribution.
