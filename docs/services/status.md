# Status page design

Status: the [scaffold](../../infra/status/README.md), D1 schema, checker, page and `/api/status` exist. The workflow and runbook exist; nothing is deployed. The
[decision record](../adr/0021-server-apps-console-and-status.md) and the
[dependency record](../dependency-records.md#status-page-proposal--2026-12-01) hold the approvals.

## Purpose and scope

A public status page for Hotkey's own services at `status.hotkey.email`, in `infra/status`. It
runs on Cloudflare Workers so that it stays up when the VPS it watches is down. It closes the
"uptime check from outside the VPS" item in the [milestones](https://github.com/hotkeyemail/hotkey/milestones).

It shows the updater, Glyphs and the relay, each probed at its public `/healthz`.
The [console](console.md) is internal and never appears. The page shows display names and groups
only; target URLs and hostnames stay in server configuration.

UptimeFlare is the model: a cron checks monitors from the edge and a page shows the result. It is
reimplemented in TypeScript here. No UptimeFlare code is copied. The
[OpenStatus registry](https://www.openstatus.dev/registry) is a reference for page anatomy and data
shape only; none of its code is copied, because its license is unstated and its monorepo is AGPL-3.0.

## Components

| Piece | Choice |
| --- | --- |
| App | One TanStack Start app, `infra/status`, on Cloudflare Workers through `@cloudflare/vite-plugin`. |
| UI | `@hotkey/ui` primitives. Status-specific components stay in `infra/status/src/components` until a second consumer needs them. |
| Store | D1. |
| Cache | The Workers Cache API, about 30 seconds, for the rendered page and `/api/status`. |
| Config | A typed `monitors.ts` in the repo, validated at build time. No admin UI. |

```text
cron (1 min) -> probe each monitor -> D1 results -> state machine -> incidents, webhook
cron (daily) -> prune raw results and old rollups
request      -> loader reads D1 rollups and incidents -> page and /api/status
```

The app shares no runtime, database or Docker image with the console. It does not use Bun-only
APIs, `bun:sqlite` or the console's `server.mjs`.

## Monitors

Each monitor in `monitors.ts` has an id, display name, group, kind (HTTP or TCP) and target. HTTP
monitors may set the timeout (default 10 seconds), the expected status, a body substring and a
latency above which the result counts as degraded. Every result records the `location` of the
probe. v1 probes from one Cloudflare region; more regions need no schema change.

TCP monitors connect to a hostname and port with the Workers socket API. Workers cannot open
connections on port 25 or to Cloudflare's own address ranges, so a TCP monitor on either would
fail every probe and open an incident for a healthy service. `monitors.ts` rejects port 25 when it
loads. Hostnames behind Cloudflare cannot be detected at load; monitor those over HTTP instead.

State transitions per monitor:

| From | Event | To |
| --- | --- | --- |
| up | one failed or slow check | degraded |
| degraded | one successful check within the latency threshold | up |
| degraded | three consecutive failures | down, and an incident opens |
| down | two consecutive successes | up, or degraded if the latest check was slow, and the incident closes |

A slow check is a success that exceeded the monitor's latency threshold. It never counts toward
the three failures. The webhook fires on every state change, including to and from degraded;
only the change to down opens an incident and only the change out of down closes it.

Manual reports (investigating, identified, monitoring, resolved) and maintenance windows are
declared in the repo config, so publishing one needs a deploy. This is accepted for v1.

## Storage and retention

D1 holds raw results for 7 days, hourly rollups (up, degraded and down counts and p50 and p95
latency) for 90 days, and incidents without expiry. A daily cron prunes. One status store records each
check in order: result, rollup, incident, then monitor state. A failed incident write leaves the state
unchanged, so the next check retries the transition. A run that could not record every monitor keeps
and notifies what it recorded, but is not marked complete. Webhook delivery failures
are logged in D1.

## Read path

The loader reads rollups and builds 90 daily buckets per monitor: an up, degraded and down split,
a card value and the day's events, plus the latency windows. Window percentiles are the hourly
percentiles averaged and weighted by the number of checks, so they are approximate. `/api/status` returns the same shape with ISO-string dates;
the page parses them. There is no client polling and no timer. A stale-data notice shows when the
last successful cron run is more than 5 minutes old, so a dead checker is visible. The notice is
evaluated when the page loads, so a page left open keeps showing its last status until the visitor
reloads or navigates. v1 accepts that limit rather than adding a client timer.

Routes are `/` and `/incidents/$id`, where the id is the numeric id of an automatic incident.
Manual reports in `declarations.config.ts` are shown on `/` while unresolved, and appear on an
incident's page when they name its `incidentId`. The page has a status banner, monitors in collapsible groups
each with a 90-day bar and an uptime figure, a response-time list (p50 and p95 for the last 24 hours, 7, 30 and 90 days), active and past
incidents, and upcoming maintenance. It follows the light, dark and auto themes. Dates use
`Intl.DateTimeFormat` and are shown in UTC. A tooltip on the last-check time also shows the viewer's
local time and a relative time; it renders only when open, so the server output never differs from
the client. Hovering a day shows minutes in error, degraded and normal plus any downtime ranges.
The footer links to the website and GitHub and has a light and dark toggle that stores a cookie
through a server function, so the theme is applied on the server and no effect is needed.

Left out of v1: the monthly calendar, subscribe feeds, badges, locale switching and multiple
timezones.

## Notifications

One generic webhook fires on state transitions only, with `{monitor, from, to, at, incidentId}`. It
carries an HMAC-SHA256 signature header and is tried up to three times within the same
cron invocation, back to back with a five-second limit each. There is no backoff delay, because
timers are not allowed; an outage that outlasts the attempts is visible in `webhook_deliveries`. The URL and secret are Wrangler secrets. The payload holds no target URL.

## Deployment

The `status.yml` workflow checks every change and validates the bundle with `wrangler deploy --dry-run`.
A manual run uploads a preview version, or from `main` migrates D1 and deploys to production
through a protected GitHub environment. The [README](../../infra/status/README.md) has the steps. Production deployment, DNS and the Cloudflare credentials are the
user's: nothing is committed, and tokens are supplied through the secret flow. Local development
uses Wrangler's local emulation of Workers and D1.

## Tests

Tests are `bun test`, as in the rest of the repository. The checker, state machine and rollups
run against an injected probe, clock, notifier and in-memory SQLite database, so tests
never reach a live endpoint. Live checks are opt-in. The D1 adapter is checked in local Wrangler
development.

## Delivery

1. Decision, this design and the dependency approval. Done.
2. `infra/status` scaffold on Workers, with D1 migrations. Done.
3. Checker, state machine and rollups, with tests. Done.
4. Page and `/api/status`. Done.
5. Webhook, workflow and runbook. Done.

## Open

- Whether Glyphs' public `/healthz` is the probe target once it deploys.
- The Cloudflare account, D1 database and the `status.hotkey.email` DNS record do not exist yet.
