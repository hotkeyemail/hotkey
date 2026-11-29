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
| IMAP/SMTP provider | async-imap, lettre, tokio-native-tls | Approved 2026-11-24; see detailed record |
| Local IMAP test server | Stalwart 1.2.0 | Approved opt-in tool; not linked into the application |
| CI dependency scan | cargo-audit 0.23.0 | Approved 2026-11-29; CI only; see [decision](decisions.md#rust-dependency-scanning--2026-11-29) |
| Glyphs metrics export | opentelemetry, opentelemetry_sdk, opentelemetry-otlp and opentelemetry-http 0.33.1 | Approved 2026-11-29; see [decision](decisions.md#glyphs-metrics-export--2026-11-29) |
| Collector test receiver | OpenTelemetry Collector 0.166.0 image | Approved 2026-11-29 for tests only; not linked or deployed |
| On-device extraction | model runtime and tokenizer candidates | Proposal only |

Review the owning design before changing a dependency. Record new approvals here and in
the decision record, including exact versions, source, license, maintenance, security,
setup and runtime costs, transitive risks, alternatives and verification.

For exact historical versions, features, licenses and provenance, see the [detailed approval records](archive/dependency-records.md). Later decisions supersede those records.
