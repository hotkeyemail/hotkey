# IMAP/SMTP adapter plan

Status: **plan agreed 2026-11-24; implementation is underway.** The decision and its rationale
are in the [decision record](../decisions.md#imapsmtp-ships-in-the-first-release--2026-11-24);
dependencies are covered by [their approval record](../archive/dependency-records.md#imapsmtp-adapter--2026-11-24). The behavioral authority
stays [the provider contract](provider-contract.md), to be revised from this
adapter, not before.

## Shape

```text
crates/imap     hotkey-imap   implements MailProvider; no engine changes unless the contract needs one
crates/smtp     hotkey-smtp   submits finished RFC 5322 bytes; reports ambiguous outcomes
desktop Rust                  account setup, autoconfig, OS credential store, settings mapping
```

The engine keeps no IMAP identifiers. A location is `(folder, UIDVALIDITY, UID)`, opaque
outside the adapter. Credentials stay with desktop Rust and the OS credential store.

## Rules

- **Transport.** TLS is required: implicit TLS or `STARTTLS`, certificates validated,
  no plaintext and no ignore-errors option. A stripped `STARTTLS` fails closed and
  `LOGIN` is refused while `LOGINDISABLED`. Failures become the typed
  "account needs attention" state. Self-signed trust is a later, explicit decision.
- **Authentication.** Password or app password (`LOGIN`/`PLAIN`) first. OAuth/`XOAUTH2`
  waits for the Outlook decision.
- **Scopes.** INBOX, every special-use folder (RFC 6154) and every other subscribed folder
  is its own scope, INBOX first. `\Noselect` and `\NonExistent` are skipped.
- **Import.** Envelope, flags, `BODYSTRUCTURE` and the indexed headers, newest UID
  first. Raw MIME is fetched on demand; background prefetch uses the budget lanes.
- **Incremental sync.** `CONDSTORE` where advertised, flag rescans otherwise. `QRESYNC`
  and `NOTIFY` are not used in the first release because the approved client lacks them;
  they may be added later.
- **Removals.** Neither path reports messages expunged elsewhere, so every rescan on
  both paths first records the local UIDs of the folder's `UIDVALIDITY`, then lists the
  complete server UID set (`UID SEARCH ALL`). Only a recorded UID missing from that set
  loses the folder location, so a UID imported after the record is never removed by that
  listing. A failed or partial listing removes nothing.
- **`UIDVALIDITY` change.** The folder's cursor expires. It is re-imported and old
  messages are matched by `Message-ID` plus a header fingerprint. Local state and queued
  operations carry over only when the match is unambiguous. Otherwise the old downloaded
  copy stays available locally until the user removes it, and the operation becomes a
  recovery state that is not applied to an uncertain match.
- **Connections.** Up to three per account: foreground (organize, send, drafts),
  background sync, and notifications. Servers that allow fewer lower the cap. Connection
  refusals back off and do not count as failures. Foreground work never waits behind
  background fetches. The read-only slice opens one connection per request; the pool is
  added with notifications and the request budget in a later slice.
- **Moves and deletes.** `MOVE` when advertised, else `UID COPY`, `STORE \Deleted` and
  `UID EXPUNGE`. With neither `MOVE` nor `UIDPLUS`, moving and deleting report
  unsupported, and the copy path refuses before copying anything. A bare `EXPUNGE` is
  never issued. The moved copy's new location comes from the server's `COPYUID`
  mapping, never from a `Message-ID` search: a header match cannot prove which message
  moved, and a source is only expunged after the server confirms the copy. A retried
  move whose earlier reply was lost therefore copies again rather than risking the
  wrong message being removed. A folder is never drained without `UIDPLUS`, because a
  move the client cannot record must fail before mail leaves the folder.
- **Folders.** A rename is refused when the target name already exists or the folder
  has children, because `RENAME` would rename the children to references this adapter
  does not rewrite. Creation adopts and subscribes a mailbox that already exists, so a
  retry after a failed subscribe works across restarts. Deletion renames the folder to an
  `<name> (deleting)` name first, drains and deletes that, so mail that arrives during the
  drain never reaches the mailbox being removed; the server may recreate the live name or
  reject the delivery, but it cannot be deleted with the folder. A folder with children is
  refused, because the raw rename would carry them to references this adapter does not
  track.
- **Counts.** The engine computes unread counts from synced state. `STATUS` is only a
  change signal and consistency check.
- **Flags and keywords.** Standard flags map to engine state. Folders only: IMAP keywords
  are preserved but not shown as labels.
- **SMTP.** Its own host, port and TLS mode, with credentials defaulting to the IMAP ones.
  After a send, `APPEND` to Sent unless the provider table says the server saves it.
  Both paths dedupe by the generated `Message-ID`. An ambiguous outcome is evidence of
  delivery only when the search of Sent finds that `Message-ID`. When it does not, or when
  the server never reached `APPEND` or does not save Sent mail, the message stays
  uncertain, is rechecked, and the user can resolve it manually. It is never retried
  automatically.
- **Account setup.** Manual host, port, TLS mode and credentials first. Autoconfig, in
  order: a built-in provider table (offline), the domain's own
  `autoconfig.<domain>` and `/.well-known/autoconfig`, RFC 6186 `SRV` records, and
  the Mozilla ISPDB only after an explicit consent prompt, because it tells a third
  party the domain. Results are confirmed by the user, never saved automatically.

## Order

1. Approvals and the Stalwart harness.
2. Read-only sync, with the built-in provider table.
3. Organize writes and folder management.
4. SMTP, `APPEND` to Sent and ambiguous-send recovery.
5. Drafts by append and delete.
6. Notifications: `IDLE` plus `STATUS`, then `NOTIFY` if worthwhile.
7. Cross-folder deduplication by `Message-ID` and fingerprint.
8. The IMAP cost model for the budget, tuned from measurements.
9. Contract revision.

Autoconfig by domain and `SRV` runs beside these as desktop work. Each slice passes the
shared behavior suite plus its own IMAP cases before the next starts. The first release
needs slices 1 to 6. Deduplication, the tuned cost model and the contract revision stay
in M4.

## Not decided

- Outlook, including `XOAUTH2` and Outlook.com against Microsoft 365.
- Trust for self-signed certificates.
