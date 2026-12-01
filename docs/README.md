# Documentation

Start with the specification and roadmap. The decision record is authoritative for
accepted direction; the roadmap tracks current status. Historical plans live in the archive.

## Product and delivery

- [Project specification](project-spec.md) — scope, principles and architecture boundaries.
- [Roadmap](roadmap.md) — milestones and current work status.
- [Decisions](decisions.md) — accepted choices and open questions.
- [Development](development.md) — setup, checks and generated files.
- [Releasing](releasing.md) — versioning and publication.
- [Dependencies](dependencies.md) — concise dependency index and approval guidance.

## Engine and providers

- [On-device AI](ai/README.md) — backend-neutral model contract and its Apple and loopback providers.
- [Engine](engine/README.md) — shared mail model, commands, synchronization and runtime.
- [Storage](engine/storage.md) — SQLite direction, measurement gate and results.
- [Provider contract](engine/provider-contract.md) — behavioral requirements and test evidence.
- [Gmail provider](engine/gmail-provider.md) — Gmail API mapping, synchronization and quota.
- [IMAP provider](engine/imap-provider.md) — IMAP/SMTP plan, protocol rules and delivery order.
- [Account foundation](account-foundation.md) — account lifecycle, authentication and status.
- [Shortcut system](shortcut-system.md) — shortcut resolution and settings contract.

## Services

- [Relay](services/relay.md) — optional Gmail change-notification relay.
- [Glyphs](services/glyphs.md) — sender icon service, privacy and caching.
- [Updater](services/updater.md) — release catalog and update contract.
- [Console](services/console.md) — internal metrics and release console.
- [Status page](services/status.md) — public uptime page on Cloudflare Workers.

## Evidence and history

- [Native UI evidence](ui-evidence/README.md) — retained baseline and open native checks.
- [Archive](archive/) — superseded plans, phase evidence and research kept for provenance.
