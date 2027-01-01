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
  <img src="https://img.shields.io/badge/platform-Windows%20(releases)%20%7C%20Linux%2FmacOS%20(source)-lightgrey" alt="Platforms">
  <img src="https://img.shields.io/badge/status-beta-orange" alt="Status: beta">
</p>

## Benchmarks: Official Discord vs Aether (`v0.1.4`)

Measured locally on **Windows 11 Pro** (Ryzen 5 7500F, GTX 1660 SUPER, 31.6 GB RAM) on the same real Discord account, **3 repeats per client (medians)** — full raw runs, instrumented runs, and `v0.1.3` → `v0.1.4` progression in [`benchmarks.md`](benchmarks.md). Aether ran with a custom wallpaper, live GPU `fireflies`, and glass panels **enabled**.

| Metric | Official Discord (`app-1.0.9275`) | Aether (`v0.1.4`) | Scenario |
| --- | --- | --- | --- |
| **Processes** | `6` *(+2 `DiscordSystemHelper` separate)* | **`1`** *(73–75 threads)* | Summed process count |
| **Idle RAM — Private Working Set** | `573.0 MiB` *(554.6–651.8)* | **`154.3 MiB`** *(138.3–156.5)* | 30 s after normal launch (Task Manager *Memory*) |
| **Idle RAM — Total Working Set (RSS)** | `1072.1 MiB` *(1055.4–1151.0)* | **`221.2 MiB`** *(205.0–223.2)* | 30 s after normal launch (`WorkingSet64`) |
| **Idle RAM — Private Bytes (Commit)** | `811.7 MiB` *(714.0–819.4)* | **`328.7 MiB`** *(304.5–331.8)* | 30 s after normal launch (`PrivateMemorySize64`) |
| **Startup to usable UI** | `4.28 s` *(3.22–8.87 s; 1st run `8.87 s`)* | **`0.51 s`** first frame / **`0.75 s`** usable UI | Fresh start (`PHX_TIMINGS=1`; boot screen gone `0.97 s`) |
| **Install / binary size** | `521.4 MiB` (`app-1.0.9275` dir) | **`72.2 MiB`** (`.exe`) / **`29.8 MiB`** (`.zip`) | Full bundle vs standalone binary |

*Compared to `v0.1.3` (`301.7 MiB` PrivateWS / `756.1 MiB` Commit / `5.05 s`), `v0.1.4` cuts PrivateWS by **48.9%**, Commit by **56.5%**, and startup time by **6.7×**. Voice channel and screen-share RAM are not yet measured automatically (see [`benchmarks.md`](benchmarks.md)).*

> [!WARNING]
> **Aether is not affiliated with, endorsed by, or sponsored by Discord Inc.**
> "Discord" and the Discord logo are trademarks of Discord Inc. This is an independent, unofficial project.
> Third-party clients violate Discord's Terms of Service and can get your account limited or banned. Use it at your own risk.

Aether is my fork of **[Discord Phoenix (`RoxasYTB/project-phoenix`)](https://github.com/RoxasYTB/project-phoenix)**, mostly focused on making it nicer to daily-drive on Windows: fixing private calls and screen-share audio, tweaking the UI a bit to my own taste, and adding built-in customization like wallpapers, live effects, themes, and everyday chat/voice tools without needing plugins.

It is dual-licensed under Apache-2.0 OR MIT. See [`NOTICE`](NOTICE), [`LICENSE-MIT`](LICENSE-MIT), and [`LICENSE-APACHE`](LICENSE-APACHE) for attribution and license terms.

## Screenshots

*Captured in offline mock mode (`PHOENIX_MOCK=1`, `1440×900`) — no personal accounts or messages shown.*

| Main view (wallpaper + `Starfall` + glass panels) | Settings → Aether (themes & live wallpapers) |
| --- | --- |
| ![Main view with wallpaper and glass panels](docs/screenshots/aether/main-wallpaper-dark.png) | ![Aether theme and live wallpaper settings](docs/screenshots/aether/settings-themes.png) |

| Voice channel (`Lounge`) | Light theme |
| --- | --- |
| ![Voice channel view](docs/screenshots/aether/voice-channel.png) | ![Light theme view](docs/screenshots/aether/theme-light.png) |

## Download (`v0.1.5`)

Prebuilt binaries for `v0.1.5` are built automatically by GitHub Actions for Windows, Linux, and macOS (check the release page for attached assets):

- **Release page:** [Aether `v0.1.5`](https://github.com/Naohie/aether/releases/tag/v0.1.5)
- **Windows (x86_64):** [`aether-0.1.5-windows-x86_64.exe`](https://github.com/Naohie/aether/releases/download/v0.1.5/aether-0.1.5-windows-x86_64.exe) / [`aether-0.1.5-windows-x86_64.zip`](https://github.com/Naohie/aether/releases/download/v0.1.5/aether-0.1.5-windows-x86_64.zip)
- **Linux (x86_64) & macOS (Universal):** `.AppImage` / `.deb` / `.tar.gz` and `.dmg` / `.app.zip` on the release page
- **Checksums:** [`SHA256SUMS.txt`](https://github.com/Naohie/aether/releases/download/v0.1.5/SHA256SUMS.txt) (`sha256sum -c SHA256SUMS.txt`)

## What Aether Adds Over Upstream

Compared with upstream `RoxasYTB/project-phoenix`, Aether focuses on Windows daily-driving and built-in customization without external plugin loaders:

- **Live GPU wallpapers & custom backgrounds:** any local `.png`, `.jpg`, `.webp`, or `.gif` image plus 6 procedural GPU-rendered effects (`Dusk Glow`, `Snowfall`, `Rain`, `Fireflies`, `Starfall`, `Butterflies`) that pause when unfocused in Game Mode.
- **Themes, glass panels & Zen Mode:** 6 theme presets (`Aether Sky`, `Aether Purple`, `Midnight Violet`, `Dusk Plum`, `Adaptive Photo`, `Classic`), dominant color extraction from your wallpaper, custom accent picker, live in-app **Palette Editor** (with `#HEX` paste & export), translucent glass panels with independent background/panel opacity sliders, spring UI animations, and Zen Mode (`Ctrl+Shift+Z`).
- **Single-file custom themes (`.aether-theme.toml`):** BetterDiscord-style data-only theme files (no scripts or executable code) stored in `<config>/themes`, drag-and-drop import, skipped-file error display, and 3 examples in `docs/examples/`.
- **DM & group calls + screen share:** fixed joining and ringing private and group calls and enabled Go Live screen sharing inside private calls (no longer restricted to servers).
- **Windows screen-share audio & stream polish:** fixed screen-share audio capture on Windows (including playback device switches), smoother stream playback when idle, smooth screen-share encoding, and fractional-DPI jitter fix (`1.25×` / `1.5×`).
- **RU / EN interface & RU↔EN layout fixer:** full English and Russian translations under **Settings → Aether**, plus a built-in keyboard layout converter (`Ctrl+Shift+L`).

## Other Built-in Tweaks (`Settings → Aether`)

- **Performance & Games:** Game Mode / TS3 mode (~30 ms voice latency target, higher audio thread priority, pauses animations when unfocused) and an Anti-Telemetry toggle.
- **Voice & Streams:** 400% per-user volume boost, live call equalizer, speaking indicator, call duration timer, Fake Deafen button (off by default, auto-mutes mic when enabled), and a voice join/leave log.
- **Chat & Tools:** custom emoji/sticker fallback (off by default), automatic splitting for messages over 2000 characters (off by default, paced with typing indicator and delay), inline message translator, double-click to edit/reply, URL tracking parameter cleanup, and one-click media downloads into `Downloads/Aether`.
- **Privacy & Profiles:** local deleted/edited message log, friend change notifications, silent typing, invisible read, showing hidden channels (off by default, local preview only with no API requests), local user tags, local name/avatar history, quick copy, and account creation dates.
- **Custom Sounds:** drop in your own `.wav`, `.mp3`, or `.ogg` files for incoming calls and voice join/leave sounds.

No wallpapers or artwork are bundled in the repo or releases; pick any image from your own drive.

## Requirements

- **Prebuilt releases (`v0.1.5`):** **Windows 10/11 (x86_64)**, Linux (x86_64), and macOS (Universal, unsigned).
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
