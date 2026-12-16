# Glyphs metrics export

Date: 2026-11-29

The user chose the official OpenTelemetry Rust SDK over an exporter of our own, and then
approved the [instrument names and units](../services/glyphs-metrics.md#otlp-instruments), a
60-second interval and the [settings](../services/glyphs.md#metrics-export). This closes the
exporter question in the release requirements above.

- **Dependencies.** `opentelemetry`, `opentelemetry_sdk` and `opentelemetry-otlp` 0.33.1
  (Apache-2.0, crates.io, `open-telemetry/opentelemetry-rust`), Glyphs only, without
  default features: `metrics`, plus `http-proto` for the exporter. `opentelemetry-http`
  0.33.1 from the same project is also a direct dependency, for the trait that lets the
  exporter use Glyphs' `ureq` client with native TLS instead of adding `reqwest`. They add
  14 packages to the lockfile, including those four, all under permissive licenses, within
  the pinned Rust version. `zerocopy` is the only one of them with a build script.
  `http-proto` also compiles the SDK's trace support, which Glyphs does not use.
- **Risks.** The crates are pre-1.0, so upgrades can break. A scan on this date found no
  advisory for the added packages. Their source was not reviewed beyond the settings,
  environment, retry and shutdown paths Glyphs relies on.
- **Behavior.** Environment settings cannot add headers or redirect the export, because
  the transport builds each request itself. SDK diagnostics are not compiled in. Retries
  are off.
- **Collector.** OpenTelemetry Collector 0.166.0 (Apache-2.0,
  `open-telemetry/opentelemetry-collector-releases`) is approved for tests only, as the
  `otel/opentelemetry-collector` image pinned by digest, with its OTLP receiver and debug
  exporter. Its core configuration module versions include the fixes for the core
  advisories published at that date. The image was not scanned for vulnerable
  dependencies. It runs in CI and locally where Docker exists, and ships nowhere.
- **Alternative.** An OTLP/JSON exporter of our own would add no packages and leave
  encoding and the specification to Hotkey.
- **Open.** A shared metrics store for Hotkey services was recommended, kept off the
  Glyphs server, with a service name and credential per service and apart from product
  analytics. Neither it nor alerting is chosen or approved.
