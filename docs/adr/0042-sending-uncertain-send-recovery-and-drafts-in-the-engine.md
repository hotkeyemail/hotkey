# Sending, uncertain-send recovery and drafts in the engine

Date: 2026-11-19

Build steps 6 and 7 are implemented in the engine and `crates/gmail`.

- **Stars and labels** are membership. A star is membership of the mailbox with
  `Role::Starred` (Gmail `STARRED`), so it flows through the existing delta outbox as
  a label change; labels are role-less mailboxes and refused on folder-model
  providers. Migration 0008 widens the role check (a `-- no-transaction` migration,
  because rebuilding a table referenced by foreign keys needs `foreign_keys = OFF`
  outside a transaction).
- **Paging** chooses its strategy by mailbox size: arrival-order walk for large
  mailboxes, membership sort up to 2,000 messages, with identical results.
- **Gmail write path** (`crates/gmail`): `apply` maps deltas to `modify`, `trash` and
  `untrash` (404 → obsolete, other 4xx → rejected, temporary or auth failures retry),
  with the last delta on a label winning. `send` never retries internally: any 2xx is
  accepted, 4xx refused, a missing or rejected token is "certainly not sent", and
  everything else (including a lost connection) is an unknown outcome. `find_sent`
  looks the message up with `rfc822msgid:`.
- **Sending** (migration 0009): the engine composes the final message (plain text,
  RFC 2047, `Bcc` kept for the provider to strip), stores it before any attempt and
  holds it for the undo window (10 s default, capped at 60 s). The state machine is
  `scheduled → sending → sent | failed | uncertain`; every transition is one guarded
  SQL statement and `sending` is committed before the provider is called. An unknown
  outcome is looked up by `Message-ID` before anything else is sent: found → sent,
  not found → uncertain. Uncertain messages are re-checked (interval is a setting,
  60 s) for 24 hours but **never resent automatically**; only the person chooses
  *Send again* or *Mark as sent*. A provider that is not ready (`NotSent`) reschedules
  the message and backs the worker off. The worker wakes at the end of the undo
  window instead of waiting for the next poll.
- **Replies** use reply headers stored when the body is downloaded (migration 0010):
  `Reply-To`/`From`, `To`/`Cc`, and `References`. Reply-all leaves out the account's
  own address; replying to one's own message answers its recipients; a forward starts
  a new conversation quoting the original.
- **Drafts** (migration 0011): the stored draft is what the person edits and is saved
  durably before the interface says so. A draft's `version` and `pushed_version`
  say whether the provider holds it as written. Edits are pushed after an idle delay
  (5 s, a setting) by the worker without running a whole pass. Reconciliation never
  overwrites either side: a draft edited elsewhere replaces an untouched local one;
  edited on both sides, both are kept (the provider's becomes a draft of its own);
  created elsewhere, it is imported; deleted elsewhere, it is removed locally unless
  it holds edits the provider never saw (then it is pushed again as a new draft).
  A draft the provider stored just before a crash is recognized by its stable
  `Message-ID` and linked rather than duplicated. Sending a draft moves it into the
  outgoing queue atomically; undoing or discarding a message puts it back among the
  drafts, with its provider copy, in the same transaction, so the text is never lost.
  The provider's copy is deleted after the message is sent; deletions are recorded
  durably and block re-importing in the meantime. Draft sync is best effort: a
  provider that fails drafts never fails mail or sending, and only rejected
  credentials end a pass. Local drafts of a provider without draft support stay on
  the device.
- **Gmail drafts** use `drafts.create/update/get/delete/list`; the revision is the
  draft's current message id, which Gmail replaces on every update.
- **Resolved:** the composer's editing buffer is a React buffer backed by a stored
  draft (autosave), which supersedes the earlier "React buffer only" interim in the
  desktop decision above.
- **Deferred:** permanent delete (it is not a reversible delta, so it needs its own
  confirmed, non-undoable command path); attachments (messages and drafts are plain
  text; attachment storage is the next feature); HTML alternative parts; localized
  reply prefixes (`AW:`, `SV:`); messages above Gmail's JSON body limit (they are
  refused, not sent in parts); the opt-in live Gmail tests exist but have not been run.
