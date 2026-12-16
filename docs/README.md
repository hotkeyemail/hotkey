# Documentation

Start with the specification and the [milestones](https://github.com/hotkeyemail/hotkey/milestones). The decision record is authoritative for
accepted direction; issues and milestones track what comes next. Superseded plans live in git history.

## Product and delivery

- [Project specification](project-spec.md) — scope, principles and architecture boundaries.
- [Milestones and issues](https://github.com/hotkeyemail/hotkey/milestones) — what comes next.
- [Decisions](adr/README.md) — numbered architecture decision records.
- [Glossary](../GLOSSARY.md) — shared vocabulary.
- [Agent skills](agents/issue-tracker.md) — issue tracker, triage labels and domain-doc layout.
- [Coding standards](../CODING_STANDARDS.md), [TypeScript](typescript.md) and [Rust](rust.md) — how code is written.
- [Contributing](../CONTRIBUTING.md) — branches, commits, pull requests and documentation ownership.
- [Development](development.md) — setup, checks and generated files.
- [Releasing](releasing.md) — versioning and publication.
- [Dependencies](dependencies.md) — concise dependency index and approval guidance.
- [Dependency records](dependency-records.md) — exact approved versions, scope and provenance.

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

## Evidence

- [Native UI evidence](ui-evidence/README.md) — retained baseline and open native checks.
