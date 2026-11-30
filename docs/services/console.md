# Console design

Status: design agreed 2026-11-30. Nothing is built or approved yet; the dependencies it
needs are [proposals](../archive/dependency-records.md#console-proposal--2026-11-30). The
decision record holds the rationale in
[the console decision](../decisions.md#hotkey-console--2026-11-30).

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

- **Up and down.** Push has no `up` series. A service counts as down when it has sent no
  data for a window the console defines.
- **Ingest edge.** Glyphs sends HTTPS with a bearer token and VictoriaMetrics does not
  check bearer tokens itself. The token is checked by `vmauth` or the TLS proxy. This
  starts as one shared token; per-service credentials need `vmauth`. Chosen in M1.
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

## Milestones

| | Scope |
| --- | --- |
| Docs | This design, the decision and the dependency proposals. |
| M0 | The console shell: auth, layout with the `@hotkey/ui` sidebar and a local Compose file with VictoriaMetrics. No metric views. |
| M1 | Glyphs and relay metrics views and an overview of service state. Needs the OTLP ingest edge and the first `@hotkey/ui` table, card and chart components. |
| M2 | Updater metrics and promotion through GitHub. |

M0 starts with a spike: confirm that TanStack Start runs under Bun with `bun:sqlite` and
Better Auth. If it does not, the runtime choice returns to the user.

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
