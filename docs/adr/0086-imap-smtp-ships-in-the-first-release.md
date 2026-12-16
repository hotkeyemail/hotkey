# IMAP/SMTP ships in the first release

Date: 2026-11-24

The user decided the first release includes generic IMAP/SMTP beside Gmail. This supersedes
the roadmap's M2/M3/M4 ordering and the spec's "follows the first Gmail milestone". Outlook
still follows. The plan is in [the IMAP/SMTP adapter plan](../engine/imap-provider.md).

- **Release scope.** The first release needs the adapter's slices 1 to 6: read-only sync,
  organizing, SMTP sending, drafts and notifications. Cross-folder deduplication, the tuned
  cost model and the contract revision stay in M4. The Gmail work in M2 and M3 is unchanged and
  IMAP work stays additive, so it does not block it.
- **Crates.** `hotkey-imap` and `hotkey-smtp`. The engine gains no IMAP identifiers.
- **Transport and authentication.** TLS is required with validation on and no plaintext.
  Passwords or app passwords first; OAuth waits for the Outlook decision.
- **Sync.** One scope per folder with the location `(folder, UIDVALIDITY, UID)`.
  A validity change re-imports the folder and matches by `Message-ID` and header
  fingerprint. Three connections per account at most.
- **Writes.** `MOVE`, or copy plus `UID EXPUNGE`, and unsupported without either. A bare
  `EXPUNGE` is never used.
- **Counts.** The engine computes counts from synced state, so every provider follows one
  rule. This resolves the open IMAP question in the
  engine completion plan.
- **Folders only.** IMAP keywords are not shown as labels in the first release.
- **Sending.** `APPEND` to Sent unless the server saves it, deduplicated by `Message-ID`,
  with the existing uncertain-send recovery.
- **Autoconfig.** Wanted early: a built-in table, the domain's own files, then `SRV`
  records, with the Mozilla ISPDB only after consent.
- **Tests.** An opt-in local Stalwart server, which is AGPL-3.0 and run as a separate
  test process only, plus transcripts for what it cannot cover. Ordinary tests stay on
  fake providers.
- **Client.** `async-imap` with `CONDSTORE` and flag rescans is enough for the first
  release, so `QRESYNC` and `NOTIFY` wait. The dependencies were approved the same day, see
  [the approvals](../dependency-records.md#imapsmtp-adapter--2026-11-24).
