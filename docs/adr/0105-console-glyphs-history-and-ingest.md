# Console Glyphs history and ingest

Date: 2026-12-01

The user approved the next console step, scoped to Glyphs because it is the only service
mature enough to connect. Relay and updater stay marked unavailable. This refines M1 in the
[console design](../services/console.md#milestones).

- **Ingest edge.** `vmauth` v1.157.0 (approved, see the
  [record](../dependency-records.md#console-proposal--2026-11-30)) checks the bearer
  token and passes only the OTLP metrics path to VictoriaMetrics. Start with one shared token.
- **One source for Glyphs.** The console reads Glyphs only from VictoriaMetrics, through the
  server-side adapter. Its direct read of the Glyphs ops listener is removed, so the console
  no longer needs access to that port or its token.
- **Views.** Request rate, outcomes, cache result, latency and an up or down state for
  1 hour, 24 hours, 7 days and 30 days.
- **UI.** Tables and cards join the charts in `@hotkey/ui`.
- **Local volume.** The Compose service is now `metrics` with the volume `metrics-data`;
  data in the earlier local volume is not carried over.
