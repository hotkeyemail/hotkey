# Hotkey console

Date: 2026-11-30

The user agreed the console design through grilling, preferring the simplest design that
works. The [console design](../services/console.md) records the result. This closes the open
metrics-store question in the [Glyphs metrics export](0102-glyphs-metrics-export.md)
decision and builds on [Server-side apps live under infra](0097-server-side-apps-live-under-infra.md).

- **Scope.** An internal app in `infra/console` for one team: service metrics and updater
  promotion. It has no public route and is not in the mail path.
- **Stack.** TanStack Start on Bun, `@hotkey/ui` for every component including tables,
  cards and charts, Better Auth with two-factor authentication and invite-only signup,
  Drizzle and embedded SQLite for auth only. No organizations plugin; Postgres and Turso
  are not used.
- **Metrics.** One VictoriaMetrics instance, 13 months of retention, reached only through
  a server-side adapter with named queries. Services push OTLP as Glyphs already does, and
  the relay and updater adopt the same exporter. This replaces an earlier idea of
  Prometheus scraping, which would have reworked the approved Glyphs exporter and needed
  every ops listener reachable. Bearer-token checking at the ingest edge is decided in M1.
- **Updater.** GitHub stays the registry. The console only promotes channels and versions
  by committing validated manifest edits through a repository-scoped token; git history is
  the audit log. The updater stays free of a database and signing key.
- **Adoption.** Read from updater counters by version, operating system and architecture.
  No client telemetry is added now.
- **Deferred behind evidence.** Hot changes, app telemetry and analytics, other databases
  and alerting. A telemetry service of our own is rejected; a maintained self-hosted
  product is the path if analytics with identifiers is ever needed.
- **Dependencies.** Approved by the user on 2026-11-30 at the pins in the
  [record](../dependency-records.md#console-proposal--2026-11-30): TanStack Start,
  Better Auth, Drizzle ORM, Drizzle Kit and VictoriaMetrics. The charting library and the relay and updater exporters get their
  own approvals with their milestones.
- **Runtime.** The M0 spike verified a Better Auth session round trip through TanStack Start
  on Bun with Drizzle and `bun:sqlite`.
