<p align="center">
  <img src="packaging/icons/aether.png" width="128" height="128" alt="Aether icon">
</p>

<h1 align="center">Aether</h1>

<p align="center">
  A native desktop Discord client written in Rust and rendered on the GPU with <a href="https://gpui.rs">GPUI</a>.<br>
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
> Third-party clients are against Discord's Terms of Service and can get your account limited or banned. Use it at your own risk.

Aether is my fork of **[Discord Phoenix (`RoxasYTB/project-phoenix`)](https://github.com/RoxasYTB/project-phoenix)**, mostly focused on making it nicer to daily-drive on Windows: fixing private calls and screen-share audio, tweaking the UI a bit to my own taste, and adding built-in customization like wallpapers, live effects, themes, and everyday chat/voice tools without needing plugins.

It is dual-licensed under Apache-2.0 OR MIT. See [`NOTICE`](NOTICE), [`LICENSE-MIT`](LICENSE-MIT), and [`LICENSE-APACHE`](LICENSE-APACHE) for attribution and license terms.

## Backgrounds, Live Wallpapers & Themes

Everything lives under **Settings → Aether → Theme & Background**:

- **Custom backgrounds:** pick any local `.png`, `.jpg`, `.webp`, or `.gif` image from your PC and use it behind the whole client, with a quick reset if you want to go back.
- **Live GPU wallpapers:** 6 animated effects drawn on the GPU at 60 FPS (`Dusk Glow`, `Snowfall`, `Rain`, `Fireflies`, `Starfall`, and `Butterflies`). You can run them on their own or layer them over your own background image, and they pause when the window is unfocused in Game Mode so they don't eat FPS while gaming.
- **UI animations:** configurable motion style (`Springy`, `Calm`, `Off`) and speed (`Relaxed`, `Normal`, `Snappy`) for spring-based transitions across panels, menus, and navigation.
- **Adaptive colors:** Aether can pull the dominant colors from whatever background image you picked and tint the UI and accents to match it.
- **Glass panels & opacity:** turn on semi-transparent panels so your wallpaper actually shows through, with separate sliders for the background opacity (10% to 100%) and panel opacity (20% to 95%).
- **Themes & Zen Mode:** 6 theme presets (`Aether Sky`, `Aether Purple`, `Midnight Violet`, `Dusk Plum`, `Adaptive Photo`, `Classic`), custom accent color picker, and Zen Mode (`Ctrl+Shift+Z`) when you want a cleaner view.

No wallpapers or artwork are bundled in the repo or releases; just pick any image from your own drive.

## Windows Fixes & UI Tweaks

- **Screen-share audio on Windows:** fixed screen sharing having no sound, so streaming games and apps actually sends audio cleanly even if you switch playback devices.
- **DM & group calls:** fixed joining private and group calls (previously voice calls only worked properly in servers), and got video and screen sharing working in private calls too.
- **Smoother streams & video:** watching streams and cameras stays smooth on Windows without lagging when the mouse sits still, picks higher stream quality, and shares your screen at native resolution.
- **UI tweaked to my taste:** parts of the interface are slightly adjusted toward my own preferences, with cleaner panels, spacing, and visual touches for everyday use.
- **Small quality-of-life fixes:** fixed jumping to messages from search results (including `from:` filters, threads, and detached windows) and fixed Fake Deafen properly muting your mic without accidentally triggering around Settings.

## Other Built-in Tweaks (`Settings → Aether`)

The settings menu has both **English** and **Russian** translations:

- **Performance & Games:** Game Mode / TS3 mode (~30 ms voice latency target, higher audio thread priority, pauses animations when unfocused) and an Anti-Telemetry toggle.
- **Voice & Streams:** unlocked stream quality presets, 400% per-user volume boost, live call equalizer, speaking indicator, call duration timer, Fake Deafen button, and a voice join/leave log.
- **Chat & Tools:** custom emoji/sticker fallback, automatic splitting for messages over 2000 characters, RU↔EN keyboard layout fixer (`Ctrl+Shift+L`), inline message translator, double-click to edit/reply, URL tracking parameter cleanup, and one-click media downloads into `Downloads/Aether`.
- **Privacy & Profiles:** local deleted/edited message log, friend change notifications, silent typing, invisible read, showing hidden channels, local user tags, local name/avatar history, quick copy, and account creation dates.
- **Custom Sounds:** drop in your own `.wav`, `.mp3`, or `.ogg` files for incoming calls and voice join/leave sounds.

## Requirements

- **Windows 10/11 (x86_64)** (Linux and macOS inherit upstream build support).
- **Optional (recommended for voice, video, and screen sharing):** [`ffmpeg`](https://ffmpeg.org/) installed on `PATH` or placed as `ffmpeg.exe` right next to `aether.exe`.

## Building from Source

Needs a recent stable Rust toolchain (`rustup`).

```sh
git clone https://github.com/Naohie/aether.git
cd aether
cargo build --release -p phoenix-app --bin aether
```

- **Windows:** Visual Studio 2022 Build Tools (MSVC C++ toolchain + CMake) and the Windows SDK.
- **Linux:** `pkg-config libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev libxcb1-dev libfontconfig-dev libssl-dev libasound2-dev libopus-dev cmake`.
- **macOS:** Xcode Command Line Tools (`autoconf automake libtool` for static Opus).

## Privacy & Security

- Your Discord token stays in your OS credential store (Windows Credential Manager, Secret Service/KWallet, or macOS Keychain) and is only ever sent to Discord over TLS.
- You can turn on built-in analytics/telemetry blocking under **Settings → Aether**.
- See [`SECURITY.md`](SECURITY.md) for details and how to report security issues.

## License

Dual-licensed under either:

- **[Apache License, Version 2.0](LICENSE-APACHE)**
- **[MIT License](LICENSE-MIT)**

at your option. Please keep [`LICENSE-MIT`](LICENSE-MIT), [`LICENSE-APACHE`](LICENSE-APACHE), and [`NOTICE`](NOTICE) intact if you redistribute it.
