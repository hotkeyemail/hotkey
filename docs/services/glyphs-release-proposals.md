# Glyphs stable release proposals

Written 2026-11-29. Except where a section says otherwise, nothing here is approved or
installed, and each needs the user's approval under
[the dependency rule](../../AGENTS.md#safety-and-dependencies). Versions and
licenses come from crates.io and the projects' release and documentation pages on that
date. Transitive dependencies, advisories and maintenance health have not been audited,
and each approval should require that first.

## Dependency vulnerability scanning

Approved and added: see the [decision](../decisions.md#rust-dependency-scanning--2026-11-29).
Whether the image's operating-system packages count toward the release checklist is
undecided and needs a separate image scanner proposal.

## Metrics export

Approved and added with the official SDK, with the Collector for tests only: see the
[decision](../decisions.md#glyphs-metrics-export--2026-11-29).

## Storage, alerting and uptime

Need: store production metrics somewhere chosen for that purpose, alert on downtime,
error rate, latency, resource pressure and restarts, and check uptime from outside the
VPS. A store shared by Hotkey services is
[recommended](../decisions.md#glyphs-metrics-export--2026-11-29). No product is
recommended yet, because it depends on whether the user will run a
second host or accept a hosted service, which would also need an exception to the
open-source and locally runnable rule.

| Option | Parts | Notes |
| --- | --- | --- |
| Self-hosted on a second machine | Prometheus 3.16.0 with its OTLP receiver (`--web.enable-otlp-receiver`, off by default, plain HTTP) behind a TLS and authentication proxy, and Alertmanager 0.35.1; both Apache-2.0 | Full alert rules. Needs retention, storage, access control, upgrades and a proxy, plus its own monitoring. |
| External uptime check | Gatus 5.38.0 (Apache-2.0) or Uptime Kuma 2.5.12 (MIT) on a machine outside the VPS | Covers downtime and certificate expiry only. |
| Hosted OTLP and uptime service | provider not chosen | Less to run. Adds a third party, cost, terms and a rule exception. |

Resource pressure and restarts are outside the Glyphs contract. They need a host or
container metrics agent, which is another proposal once the storage choice is made.
Verification: stop the service and confirm an external alert arrives, trigger each other
alert on a test instance, and confirm stored data holds only contract fields.
