# Multi-select for conversations

Date: 2026-11-25

Status: accepted

## Context

A person organizing mail needs to apply one action to several conversations from the list. A selection can span more conversations than one request can handle, and each conversation may produce several durable changes.

## Decision

- Selection belongs to the conversation list. A person can toggle individual rows, extend a range from an anchor, or select all loaded rows. Acting on the selection, opening a conversation, or changing views ends persistent selection mode.
- Actions without a destination or a reader operate on the selection. Archive and Trash apply without confirmation, as they do for a single row. Read and star actions reverse the state when every selected conversation already has it. Otherwise they set it across the selection.
- A request accepts up to 500 conversation entries and applies the change once per conversation. It rejects empty or oversized requests and undo as a batch change. The engine processes conversations in order, recording each before starting the next. It reports typed per-conversation failures and continues with the remaining conversations. The list splits larger selections into requests and preserves the outcomes it already received.
- A request-level typed rejection means the request applied no changes. A lost transport response leaves that request's outcome unknown, and any subsequent requests are left unapplied.
- The list offers one level of undo for the latest batch while the Inbox stays open. It submits every returned reversal and retains refused ones for retry. The outbox continues to record individual message operations.

## Consequences

A lost response can leave recorded changes without their reversals in the list. Those changes remain individually recoverable in the outbox. Each account keeps only its newest 50 synced or obsolete operations, so older reversals can expire even while the list still offers Undo.

Open: Persist batch receipts as conversations commit and retain them for the full undo window. Destination-based actions need a picker that can act on the whole selection.
