# Server apps, operations console and public status

Date: 2026-12-01

Status: accepted

## Context

Hotkey's server applications need a consistent place in the workspace, shared service monitoring and a way to promote updater releases. Public status needs to remain available when the VPS it monitors goes down.

## Decision

- Put server applications under `infra/` in the root workspace. This includes Glyphs, the relay, the updater, the console and public status. Keep the desktop client under `apps/` and retain one lockfile per package manager and one root verification command.
- Use `cargo-audit` in CI to scan the workspace `Cargo.lock` against RustSec on lockfile changes and daily. The job runs with read-only access and no secrets. The SQLite advisory exception stays in place until an approved dependency upgrade fixes it.
- Use the official OpenTelemetry Rust SDK for Glyphs metrics and extend the same OTLP push approach to the relay and updater. A shared VictoriaMetrics instance retains metrics for 13 months. The console reads through a server-side adapter with named queries. Push avoids exposing each service's operational listener for scraping.
- Build the private, single-team console with TanStack Start on Bun and `@hotkey/ui`. Use invite-only Better Auth with two-factor authentication and embedded SQLite through Drizzle for authentication. GitHub remains the release registry. The console promotes releases by committing validated manifest changes with a repository-scoped token, and Git history provides the audit trail. Read adoption from updater counters without adding desktop telemetry.
- Build public status as a separate TanStack Start app with `@hotkey/ui` on Cloudflare Workers and D1. Periodic HTTP and TCP checks track Glyphs, the relay and the updater. Keep monitor targets private and maintain monitor, incident report and maintenance configuration in the repository. D1 keeps short-lived check results, longer rollups and incident history. A signed webhook reports state changes.

## Consequences

Cloudflare Workers and D1 are an accepted exception to the open-source infrastructure rule so status can operate independently of the monitored VPS. The console stays private and outside the mail path. The dependency scan covers Rust advisories, leaving JavaScript packages, OS packages and images outside its scope.

Open: Service alerting remains deferred.

See the [console design](../services/console.md), [public status design](../services/status.md) and [dependency records](../dependency-records.md).
