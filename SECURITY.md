# Security Policy

## Reporting a vulnerability

Please **do not open a public issue** with exploit details. Report vulnerabilities privately via this repository's GitHub Security Advisories tab (`Security → Advisories → Report a vulnerability`). Include the affected version/commit, platform, and reproduction steps.

Vulnerabilities in Discord's own services should be reported to Discord's bug bounty program.

## Supported versions

Only the latest release (including pre-releases) receives fixes.

## Token handling

A Discord token gives full access to an account. Aether handles it as follows, and contributions must keep it that way:

- The token is stored only in the OS credential store (Credential Manager on Windows, Secret Service/KWallet on Linux, Keychain on macOS), never in plain-text config files.
- It is sent only to Discord's official API/gateway hosts over TLS, never to third-party servers, telemetry, or update endpoints.
- It must never appear in logs, panic messages, crash reports, or `Debug` output; redact it at the type level.
- Logging out removes it from the credential store.

If you find a code path that leaks a token, treat it as a security vulnerability and report it privately.

## Users

Never share your token, logs containing it, or HAR files. If you think your token leaked, change your Discord password immediately to invalidate existing tokens.
