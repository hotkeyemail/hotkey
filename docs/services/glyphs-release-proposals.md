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

Need: optional OTLP over HTTPS export of only the
[metrics contract](glyphs-metrics.md), off without an endpoint, with its own credential,
and no effect on serving.

| | Own OTLP/JSON exporter | Official Rust SDK |
| --- | --- | --- |
| New dependencies | none: `ureq`, `serde_json` and native TLS are already approved for Glyphs, though this is a new use of `ureq` | `opentelemetry`, `opentelemetry_sdk` and `opentelemetry-otlp` 0.33.1 (Apache-2.0, MSRV 1.75), plus their trees |
| Allowlist | the exporter can only encode the closed types | needs views and tests to keep resource attributes and SDK defaults out |
| Maintenance | Hotkey owns encoding, retry, timeout and shutdown, and follows the specification | upstream owns them; pre-1.0 versions can break on upgrade. Upstream marks metrics API, SDK and OTLP exporter stable |

**Recommended: own exporter.** The data is a small fixed set of cumulative counters,
gauges and one histogram, and OTLP/HTTP with JSON is part of the stable specification.
It must use `/v1/metrics`, retry only `429`, `502`, `503` and `504` with bounded backoff,
drop data rather than queue without bound, and stop within the shutdown grace. Reconsider
the SDK if traces or logs are ever wanted.

Verification needs a real receiver. **Proposed for tests only: OpenTelemetry Collector
0.166.0** (Apache-2.0, `open-telemetry/opentelemetry-collector-releases`), as a container
pinned by digest, run locally and in CI, with a debug or file exporter. It listens on the
test network only and ships nothing to production. It adds an image download to CI.
Fake-receiver tests cover privacy, an unavailable receiver and shutdown without it.

Before implementing, decide the OTLP instrument names and units, and the export interval.

## Storage, alerting and uptime

Need: store production metrics somewhere chosen for that purpose, alert on downtime,
error rate, latency, resource pressure and restarts, and check uptime from outside the
VPS. No choice is recommended yet, because it depends on whether the user will run a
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
