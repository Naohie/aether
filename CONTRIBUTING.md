# Contributing to Aether

Thanks for checking out the repo and wanting to help.

Aether is an unofficial desktop Discord client based on Discord Phoenix, not affiliated with or endorsed by Discord Inc.

## Reporting bugs

Use the issue forms when opening a bug, crash, voice/video, or UI/theme report.

Please **never** post your Discord token, cookies, HAR files, or unredacted private messages. Blur usernames, servers, and personal info in screenshots.

If you find a security issue (especially anything that could leak a token), report it privately through [GitHub Security Advisories](https://github.com/Naohie/aether/security/advisories/new) instead of opening a public issue.

## Building and running locally

You'll need a recent stable Rust toolchain (`rustup`):

```sh
cargo build -p phoenix-app --bin aether
cargo run -p phoenix-app --bin aether
cargo test --workspace
```

- **Windows:** Visual Studio 2022 Build Tools (MSVC C++ toolchain + CMake) and the Windows SDK.
- **Linux:** `pkg-config libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev libxcb1-dev libfontconfig-dev libssl-dev libasound2-dev libopus-dev cmake`.
- **macOS:** Xcode Command Line Tools (`autoconf automake libtool` for static Opus).

The internal crates still keep their `phoenix-*` names from upstream Discord Phoenix (`crates/phoenix-app` is the desktop app, `crates/phoenix-api` handles REST/gateway, `crates/phoenix-voice` handles voice/video).

If you want to test UI changes without logging into a real account, you can run the mock backend:

```sh
PHOENIX_MOCK=1 PHOENIX_MOCK_AUTOLOGIN=1 cargo run -p phoenix-app --bin aether
```

## Pull requests

Pull requests are welcome. A few simple ground rules:

- Keep each PR focused on one fix or feature so it's easy to review.
- Run the app and test your changes yourself before opening a PR (`cargo test --workspace` should pass).
- For UI, theme, or wallpaper changes, include a screenshot or short clip (use mock mode or blur any private info).
- Don't commit tokens, personal data, private logs, or copyrighted wallpapers/media.
- No self-bot features, spam/automation tools, or anything meant to bypass Discord rate limits or moderation.
- AI-assisted code is totally fine as long as you've read, understood, and actually tested what you're submitting.

By contributing, you agree that your changes are dual-licensed under **Apache-2.0 OR MIT**, matching the rest of the project.
