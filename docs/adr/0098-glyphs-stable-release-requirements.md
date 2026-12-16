# Glyphs stable release requirements

Date: 2026-11-29

The user requires every check in the
[stable release checklist](https://github.com/hotkeyemail/hotkey/issues/192) before Glyphs is stable.

- **Telemetry protocol.** Service metrics use OTLP over HTTPS with a separate credential
  per service. Export is off by default, never affects serving and carries metrics only,
  from an allowlist with no sender domain or client address. Settings and release flags
  are separate from telemetry.
- **Open.** The official Rust SDK or an OTLP/JSON exporter of our own, the production
  receiver and storage, the alerting and scanning tools, and the performance targets. Any
  new dependency or service needs approval.
- **Console.** It does not block this release. The built-in dashboard and its token stay.
