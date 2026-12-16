# IMAP/SMTP in the first release

Date: 2026-11-24

Status: accepted

## Context

The earlier release sequence put generic IMAP/SMTP after the first Gmail milestone. The first release now needs both Gmail and generic mail providers, with Outlook following later.

## Decision

- Include IMAP sync, organizing, drafts and notifications, plus SMTP sending, in the first release. Add this work alongside the planned Gmail work. Keep IMAP and SMTP in separate adapter crates, with protocol identifiers confined to the adapters.
- Require TLS with certificate validation for both protocols. Use passwords or app passwords for initial authentication.
- Sync each folder separately. Identify a message location by folder, `UIDVALIDITY`, and `UID`. A validity change triggers a folder reimport and matches existing messages by `Message-ID` and header fingerprint. Limit each account to three connections. Use `async-imap` with `CONDSTORE` and flag rescans for the first release. [IMAP/SMTP dependency approvals](../dependency-records.md#imapsmtp-adapter--2026-11-24).
- Require `MOVE` or copy followed by `UID EXPUNGE` for moving messages. Report the operation as unsupported when neither is available. Restrict expunges to the specific messages being moved. Present IMAP as folders only. Compute counts in the engine from synced state, using the same rule across providers.
- After SMTP accepts a message, append a Sent copy unless the server saves it. Deduplicate the copy by `Message-ID` and use the existing uncertain-send recovery.
- Use fake providers for ordinary tests. Cover protocol behavior with an opt-in local Stalwart server and transcripts for cases the server cannot exercise. Run Stalwart as a separate test process under its AGPL-3.0 license.

## Consequences

Cross-folder deduplication, cost model tuning, and provider contract revision remain later work, as do `QRESYNC` and `NOTIFY`. [IMAP/SMTP adapter plan](../engine/imap-provider.md).

Open: OAuth waits for the Outlook decision. Early autoconfiguration is wanted, using a built-in table, then domain-hosted configuration, then `SRV` records. Query Mozilla ISPDB only with consent.
