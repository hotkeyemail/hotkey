# On-device AI, reminders and the command palette

Date: 2026-11-29

Status: accepted

## Context

The command palette should surface useful next actions for the selected conversation. Hotkey needs local reminders and content-based suggestions, with optional model assistance that works through Apple Foundation Models or a locally hosted model.

## Decision

- Rank applicable commands and suggestions together using base weight, conversation state and query match. Omit disabled commands from the empty query and show them below available results when searching, with the reason. Keep the order fixed while the palette is open. Model suggestions may outrank predictive rows, with capped boosts for judgment calls so familiar commands keep precedence in the same context.
- Reminders belong to one account and one Inbox conversation. They hide the conversation from Hotkey's local Inbox while leaving provider state intact. Due reminders appear in a pinned Inbox section without changing ordinary list order. Explicitly opening the conversation removes it from the pinned section. A new reply clears the reminder and returns the conversation unread. Archiving, trashing or marking it done cancels the reminder.
- Process overdue reminders on launch. Alerts share the opt-in mail notification setting and the durable delivery claim. Coalesce alerts and keep their text generic. A second palette step sets a reminder from a preset or typed date, and the reminder can be changed or removed.
- The engine depends on a mail-agnostic Rust AI crate that forbids unsafe code. The desktop selects the backend. The Apple backend isolates its Swift bridge in a separate crate. The cross-platform OpenAI-compatible backend accepts a custom endpoint only on loopback, checks the resolved address, follows neither redirects nor proxies, and keeps the key in the OS credential store.
- Deterministic extractors work independently of the model. The optional model reads the cleaned newest message and returns a verbatim evidence phrase and an intent: remind to reply, forward, open a link, copy a code, or none. Deterministic extractors supply any required link or code. A missing payload suppresses the suggestion. Show evidence in the palette and act only when the person explicitly chooses the suggestion.

## Consequences

Inference stays on the device and message text stays out of logs and diagnostics. Limit model work to the selected conversation and a small prefetch, with one request at a time, a short budget and cancellation when selection moves. Cache one reading per message by task version and a fingerprint of the backend and model. Turning assistance off or deleting a message removes the corresponding cached readings. Losing reminder state returns the conversation to the Inbox.

Open: Whether an alert for a single due reminder should include its subject.

See the [on-device AI design](../ai/README.md).
