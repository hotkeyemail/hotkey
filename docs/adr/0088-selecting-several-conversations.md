# Selecting several conversations

Date: 2026-11-25

The user asked to select several conversations from the list and apply one action to all of
them. This extends the single-conversation undo of
[organizing commands](0031-organizing-commands-in-the-desktop.md).

- **Batch command.** `organize_threads` applies one change to up to 500 threads. It rejects an
  empty batch, an oversized one and an undo as the change. Duplicates are applied once.
  Threads run one after another, each recorded by the engine before the next starts. A thread
  that fails is reported in `failed` with its typed error and does not stop or revert the rest.
  The list splits a larger selection into requests of at most 500 and joins their outcomes; if a
  later request fails, the earlier outcomes are kept. A transport failure, of the first request too,
  leaves that request's outcome unknown because its response was lost, and the requests after it
  are reported as not changed. A typed rejection is known not to have applied: a first one fails
  the action as usual, a later one reports its threads as not changed.
- **One undo group.** The outcome returns every recorded undo request. The list keeps them as
  the latest change, so one undo reverses the whole batch, within the receipt retention gap below. It stays single-level and open
  inbox only. No engine outbox group was needed: the engine already records one undoable
  operation per message, which is the grouping `organize_thread` returns.
- **Selection model.** UI state in React: an anchor, a cursor and a set of conversation keys.
  Shift+J/K and `x` enter a persistent select mode where J/K extend the range from the anchor;
  Esc, an action, opening a conversation, a click or a change of view leaves it. Cmd+click
  toggles one row, Shift+click selects the range from the anchor, `Mod+A` selects the loaded rows.
- **Actions and picker.** Every action without a destination or the reader works on the
  selection. Move and label need a picker and wait for the command palette to serve as one.
  Read and star flip when every selected thread already has the state and otherwise set it.
- **No confirmation.** Bulk archive and trash do not ask, matching the single-row actions.
- **Key caps.** At the user's request the summary pane shows each action's key with the
  shadcn Base Lyra `Kbd` component, added to `packages/ui` from the pinned registry snapshot
  (hash in `packages/ui/THIRD_PARTY.md`). It has no dependency beyond the existing `cn`.
- **Undo reaches every operation.** Undoing a batch tries every request and keeps the ones the
  engine refused for another attempt, so one refusal does not block unrelated conversations.
- **Known gap: a lost response.** If the response to a batch is lost after some threads were
  recorded, the list has no grouped undo for them. Each stays an individual outbox operation
  that can be resolved there. A batch receipt persisted as threads commit is future work; the
  single-thread command has the same dependency on its response.
- **Known gap: receipt retention.** Each account's outbox keeps only its newest 50 synced or
  obsolete operations, whichever messages they belong to, and the table lives in that
  account's own database. A batch that records more than 50 operations in one account, all
  synced before the undo runs, loses the oldest reversals, which the engine then refuses and
  the list reports; so can a smaller batch once 50 newer operations of that account have
  synced. The retention rule predates batches. Retaining receipts for the whole undo window is
  future work with the batch receipt above.

Native context menus keep the most recent Tauri menu resource alive until
another popup replaces it. The platform popup can return before Tauri delivers
the queued item callback to the webview. Keeping one resource alive lets that
callback reach the app and bounds resource use when a menu is dismissed.
