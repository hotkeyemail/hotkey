# Public status page

Date: 2026-12-01

The user wants a public status page for Hotkey's services, modeled on UptimeFlare, built with
TanStack Start and `@hotkey/ui` and deployed on Cloudflare Workers. See the
[design](../services/status.md).

- **Cloudflare exception.** Workers and D1 are not open source or self-hostable. The user
  accepted them as infrastructure because the page must run outside the VPS it monitors.
  Local development uses Wrangler's emulation. This is an exception to the open-source rule
  for required infrastructure.
- **Rewrite, not fork.** One TanStack Start app in `infra/status`. UptimeFlare supplies the idea
  only. The OpenStatus registry is a reference for page anatomy; no code is copied.
- **Checks.** A one-minute cron from one region, HTTP and TCP. One failure or slow check is
  degraded, and one good check returns it to up. Three consecutive failures are down and open an
  incident; two successes close it. TCP monitors may not use port 25 or Cloudflare-hosted targets.
- **Storage.** D1: 7 days of raw results, 90 days of hourly rollups, incidents kept.
- **Configuration.** Monitors, reports and maintenance live in a typed file in the repo. No
  admin UI.
- **Visibility.** The updater, Glyphs and the relay. The console is never shown, and target
  URLs stay private.
- **Notifications.** One signed webhook on state changes.
- **Deployment.** Preview deploys by workflow. Production deploy, DNS and credentials stay with
  the user.
- **Tests.** `bun test` with injected fakes instead of Vitest, so no test runner is added.
- **Dependencies.** Approved on 2026-12-01 in the [dependency record](../dependency-records.md#status-page-proposal--2026-12-01).
