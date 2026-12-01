# Dependencies

This index summarizes approved and proposed direct dependencies. The current manifests and lockfiles show the installed graph. Approval covers only the stated version, features and component; upgrades or scope changes need explicit approval. The decision record and owning design document hold rationale and implementation status.

| Category | Dependencies | Status |
| --- | --- | --- |
| Desktop foundation | Tauri 2, React 19, Base UI, TanStack Router, Tailwind, Specta | Approved and adopted |
| Accounts | keyring, ureq, open, zeroize | Approved and adopted |
| Engine and content | SQLx, sha2, flate2, ammonia, mail-parser | Approved and adopted where listed |
| Desktop integration | objc2, objc2-app-kit, Tauri notification and autostart plugins | Approved |
| UI and editing | TanStack Query, CodeMirror 6, shadcn components, clipboard integration, Tiptap 3.35.0 | Approved |
| Services | axum, reqwest, image, moka, semver | Approved for the relevant service |
| Relay WebSocket prototype | axum 0.8.9, tokio 1.54.1 | Approved 2026-12-01 for the loopback relay; see [decision](decisions.md#relay-websocket-prototype--2026-12-01) |
| Relay Google identity | jsonwebtoken 12.0.0, serde 1.0.229, serde_json 1.0.154, ureq 3.5.2 | Approved 2026-12-01 for Google ID token verification; see [decision](decisions.md#relay-google-identity--2026-12-01) |
| Relay Pub/Sub ingress | google-cloud-pubsub 1.8.0, google-cloud-auth 1.19.0, http 1.5.0 | Approved 2026-12-01 for StreamingPull with a custom credential; see [decision](decisions.md#relay-pubsub-ingress--2026-12-01) |
| Relay desktop WebSocket client | tokio-tungstenite 0.29.0 (`connect`, `native-tls`), futures-util 0.3.34 (`sink`), tokio `net` and `time` | Approved 2026-12-01 for `crates/relay-client`; see [decision](decisions.md#relay-desktop-websocket-client--2026-12-01) |
| IMAP/SMTP provider | async-imap, lettre, tokio-native-tls | Approved 2026-11-24; see detailed record |
| Local IMAP test server | Stalwart 1.2.0 | Approved opt-in tool; not linked into the application |
| CI dependency scan | cargo-audit 0.23.0 | Approved 2026-11-29; CI only; see [decision](decisions.md#rust-dependency-scanning--2026-11-29) |
| Glyphs metrics export | opentelemetry, opentelemetry_sdk, opentelemetry-otlp and opentelemetry-http 0.33.1 | Approved 2026-11-29; see [decision](decisions.md#glyphs-metrics-export--2026-11-29) |
| Collector test receiver | OpenTelemetry Collector 0.166.0 image | Approved 2026-11-29 for tests only; not linked or deployed |
| On-device AI | `hotkey-ai` crates; engine adds serde 1.0.229 and serde_json 1.0.154; `ureq` 3.5.2 (no TLS) for the loopback backend; Swift bridge built by `build.rs`, no third-party crate | Approved 2026-11-29; see [on-device AI](ai/README.md) |
| Console | TanStack Start 1.170.0, Better Auth 1.7.29, Drizzle ORM 0.45.4, Drizzle Kit 0.31.11, VictoriaMetrics v1.157.0, vmauth v1.157.0 | Approved 2026-11-30, vmauth 2026-12-01; see [record](archive/dependency-records.md#console-proposal--2026-11-30) |
| Console container image | `oven/bun:1.2.20-slim`, pinned by digest | Approved 2026-12-01 for building and running the console; see [record](archive/dependency-records.md#console-container-image--2026-12-01) |
| Console charts | Recharts 3.11.3 and react-is 19.3.1 | Approved 2026-11-30 for the shadcn Base Lyra chart in `@hotkey/ui`; see [record](archive/dependency-records.md#console-charts--2026-11-30) |
| Model runtimes and tokenizers | embedded runtime or managed downloads | Proposal only; not planned |

Review the owning design before changing a dependency. Record new approvals here and in
the decision record, including exact versions, source, license, maintenance, security,
setup and runtime costs, transitive risks, alternatives and verification.

For exact historical versions, features, licenses and provenance, see the [detailed approval records](archive/dependency-records.md). Later decisions supersede those records.
