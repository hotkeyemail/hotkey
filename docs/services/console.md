# Console design

Status: the [M0 shell](../../infra/console/README.md) runs under Bun. The
[dependency record](../archive/dependency-records.md#console-proposal--2026-11-30)
and [decision record](../decisions.md#hotkey-console--2026-11-30) describe the approved design.

## Purpose and scope

The console is an internal web app in `infra/console` for viewing how the other Hotkey
services behave and for promoting updater releases. It is for one small team. It is not
multi-tenant, has no public route and is not part of the mail path: the relay, Glyphs and
the updater run the same with the console down.

## Components

| Piece | Choice |
| --- | --- |
| Console | One Bun process: TanStack Start, `@hotkey/ui`, Better Auth, Drizzle with `bun:sqlite`. |
| Auth store | SQLite, for accounts and sessions only. No metrics, releases or analytics. |
| Metrics store | VictoriaMetrics, the second new component. 13 months of retention. |

```text
glyphs / relay / updater --OTLP push--> VictoriaMetrics <--named queries-- console server
                                                                              |
                                          GitHub manifest <--promotion commits-+
```

The browser talks only to the console. The console server reaches VictoriaMetrics
through one adapter that offers named queries, not free-form PromQL, so the store can be
replaced without touching pages.

## Auth

Better Auth with Drizzle on `bun:sqlite`. Signup is invite-only and the first admin is
bootstrapped. Every account needs two-factor authentication, sessions are short and
promotion asks the user to confirm again. Roles are admin and viewer; the organizations
plugin is not used, because there is one team. The SQLite file is snapshotted on a
schedule. Moving to another database later means porting the table definitions and
re-inviting users, so queries stay plain and inside Drizzle.

## Metrics

Services push OTLP over HTTP to VictoriaMetrics, as Glyphs already does
([Glyphs metrics export](glyphs.md#metrics-export)). Each service keeps its allowlist
contract and contract test, and nothing outside the allowlist leaves the server. The
relay and the updater adopt the same exporter, each with its own contract.

- **Up and down.** Push has no `up` series. A service is reporting when its newest sample is
  at most three minutes old, silent when older, and never seen when it has none in 30 days.
- **Counts.** Totals over a range come from `increase()`, which extrapolates at the window
  edges, so the console rounds them. They are trend figures, not audited counts.
- **Ingest edge.** VictoriaMetrics does not check bearer tokens itself, so `vmauth` does. It
  accepts one shared token and forwards only `POST /opentelemetry/v1/metrics`; per-service
  tokens are further users in its configuration. TLS terminates in front of it.
- **Alerting** is out of scope. The console only shows dashboards.

## Updater promotion

GitHub stays the registry. The updater keeps its design: no database, no signing key,
shape validation only. The console edits the catalog manifest in the manifest repository
through a fine-grained token limited to that repository.

- Each promotion, channel move or yank is one commit, validated against the updater's own
  manifest rules before it is written.
- Git history is the audit log and `git revert` is the rollback. The console stores no
  release state.
- Scoped releases start as rules on channel, version and macOS architecture, which the
  updater already supports through its artifact map. Other operating systems need
  updater protocol, manifest and mapping changes first. Percentage rollouts need a stable
  client key, which the updater design excludes.

## Adoption

Adoption comes from updater counters by version, operating system and architecture, with
no client change and no identifier. Daily update checks approximate daily users and
overstate them when a user relaunches. This is a proxy, not telemetry.

## Network

The console has no public route. It is reachable only on a private network, with
two-factor authentication as a second layer. The ingest endpoint for OTLP is the only
public surface this design adds, and it accepts writes with a token.

The [deployment Compose file](../../infra/console/compose.deploy.yaml) applies this on one
server. The reverse proxy gives only `vmauth` a public HTTPS domain, the console is
published on loopback and VictoriaMetrics publishes no port. The console container runs
unprivileged with a read-only root, keeps its auth database in a volume and migrates it at
each start.

## Milestones

| | Scope |
| --- | --- |
| Docs | This design, the decision and the dependency proposals. |
| M0 | The console shell: auth, layout with the `@hotkey/ui` sidebar and a local Compose file with VictoriaMetrics. No metric views. |
| M1 | Glyphs history and an overview of service state, from VictoriaMetrics: request rate, outcomes, cache lookups, latency and whether the service is reporting, for 1 hour to 30 days. Needs the `vmauth` ingest edge and the `@hotkey/ui` table and card components. Relay and the updater stay unavailable until they export metrics. |
| M2 | Updater metrics and promotion through GitHub. |

The M0 spike verified TanStack Start, Better Auth, and Drizzle with `bun:sqlite` under Bun.

## Deferred

These stay out until a concrete case needs them.

- **Hot changes** (runtime settings pushed to services). Built only after a real incident
  or need that read-only metrics could not meet, written down with what changed and what
  a redeploy would have cost. No service gains an admin surface before then.
- **App telemetry and analytics** (daily and monthly users, feature usage). Built only for
  a question the updater counters cannot answer. The path then is a maintained
  self-hosted analytics product, checked against the allowlist rule, behind a second
  console adapter. A telemetry service of our own is not planned. If any identifier is
  added, it is opt-in, random, resettable and never sent to the updater or the relay.
- **Other databases** (Postgres, Turso) for auth, until a second console instance, a
  high-availability need or external reporting tools appear.
- **Alerting** on metrics.
