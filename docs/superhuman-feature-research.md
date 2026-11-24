# Superhuman feature research and Hotkey recommendations

Research date: 2026-11-24. Scope: Superhuman Mail capabilities relevant to Hotkey, based on Superhuman's official product, help-center, shortcuts, and release pages. Superhuman's plans and feature availability change; plan-specific items below reflect the official pages available on the research date.

## What Superhuman offers

| Area | Capabilities observed |
| --- | --- |
| Fast keyboard workflow | Global command palette, extensive shortcuts, keyboard-first message navigation, search, and actions. |
| Inbox triage | Important/Other plus configurable Split Inboxes (VIP, Team, News, Calendar, Reminders); custom criteria, reorder/hide-empty behavior, counts, and batch processing. |
| Follow-up | Remind Me returns a message later, with “if no reply” or “regardless” behavior; sent-mail follow-ups and automated reminders are available. |
| Reusable writing | Snippets/templates with variables and unresolved-placeholder warnings; team-shared snippets on supported plans. |
| Writing assistance | AI drafting and editing, tone/voice matching, autocomplete, autocorrect, conversation summaries, Ask AI, auto-labeling, auto-archive, and auto-drafts. Some capabilities require higher-tier plans or sending content to a third-party AI provider. |
| Send workflow | Scheduled sending and Smart Send recommendations based on recipient activity/time zone; unsubscribe, block, mass archive, and mark-done actions. |
| Sent-message insight | Read statuses and a recent-opens feed; tracking is opt-in and relies on tracking pixels. |
| Calendar | Calendar day/week views, availability sharing, event creation and scheduling workflows integrated with email. |
| Collaboration and automation | Shared conversations/comments, shared snippets, MCP integration for search/drafts/send/calendar/team operations, and prebuilt AI skills. |
| Cross-platform | Native desktop and mobile apps plus web; account/provider coverage includes Gmail and Outlook. |

## Hotkey comparison

Hotkey already has a strong base: a keyboard-driven desktop shell with shortcut presets and a command palette; multi-account Gmail inboxes and conversation views; local search; durable drafts; queued organization actions with undo; send undo/recovery; labels; attachment handling; and opt-in incoming-mail notifications. The roadmap has a clear, approved path for local reminders, message signals, palette ranking, detected dates, and optional on-device suggestions.

The most material gaps relative to Superhuman are:

1. **Workflow completion and interaction acceptance.** The core actions exist, but complete keyboard coverage, accessibility, composition/IME behavior, and large-inbox responsiveness are still release gates. Finishing these is higher value than copying many secondary features.
2. **Follow-up reminders.** The planned durable local Remind Me feature closes a meaningful gap. Support the “if no reply” and “regardless” distinction only where provider reconciliation can reliably detect replies; otherwise start with a clear local reminder that never claims reply-aware behavior.
3. **Inbox views and triage.** Hotkey has mailbox/label navigation but not rule-defined Split Inboxes. Consider saved, read-only views first (VIP/sender, newsletters, calendar messages, reminders), with optional inclusion in the main inbox. Do not automatically move/archive mail until rule previews, undo, durable queues, and conflict handling are in place.
4. **Reusable snippets.** Add personal templates with typed variables and send-time validation for unfilled placeholders. Team sharing is outside Hotkey’s local-first, solo-maintained scope for now.
5. **On-device message assistance.** Prioritize the already-approved read-only suggestions, short conversation summary, and safe extracted signals. Keep AI optional, local, and visibly distinguish suggestions from facts; no automatic sending or mailbox changes.
6. **Calendar integration.** Calendar, event creation, and free/busy scheduling are explicitly deferred in the product spec. Revisit only after the second provider and a provider-neutral calendar boundary are established; do not make it a near-term parity target.
7. **Tracking-based sales tools and collaboration.** Read receipts/recent opens, shared conversations/comments, CRM integrations, and Smart Send rely on tracking, team infrastructure, third-party services, or specialized workflows. These conflict with Hotkey’s privacy/local-ownership focus or have low priority for the stated audience; do not add them without a specific user need and a separate privacy/product decision.
8. **MCP / external automation.** Potentially useful later as a permissioned interface over the existing typed engine commands. Defer until commands have stable capability checks, confirmation for sends, and explicit content/network access policy. Avoid an unrestricted agent surface.

## Recommended additions, in order

### Near term: finish the product promise

- Complete and verify keyboard operation, visible focus, shortcut discoverability, accessibility, composer IME/undo/clipboard behavior, and measured large-inbox responsiveness. These are already M0 exit criteria.
- Deliver the approved reminder workflow: persistent local schedule, undo, catch-up after launch, clear reminder state, and notifications that do not leak message content. Keep current behavior local until reliable reply detection is available.
- Finish the continuous message list and native HTML isolation/reader acceptance work already recorded in the roadmap.

### Next: small, privacy-compatible workflow wins

- **Personal snippets:** create/edit/insert templates; typed built-ins such as recipient first name; explicit placeholders; block or warn before sending with unresolved placeholders. Keep templates local and included in backup/restore.
- **Saved inbox views:** allow users to save combinations of existing sender, recipient, date, mailbox, attachment, and label filters; show each as a keyboard-navigable view with counts and hide-when-empty. Initially compute views locally and keep them read-only.
- **Conversation summary:** expose a short extractive/on-device summary after a conversation is opened, with source message references and a manual refresh path. This extends the approved on-device model direction; do not require a model for core reading.
- **Triage actions:** provide explicit “mark done” (archive where applicable), unsubscribe, and bulk archive affordances through the existing command system. Preview affected messages and preserve undo/recovery semantics.

### Later, only after evidence or a product decision

- Rule-based custom views and auto-labeling, starting with explainable deterministic rules; AI classification remains opt-in and reviewable.
- Reply-aware reminders, only after provider sync/reconciliation can distinguish a reply from unrelated thread activity.
- Scheduled send, only after durable outbox and uncertain-send recovery cover scheduled work across restart/offline states.
- MCP/automation, only after an authorization model can constrain account, operation, message scope, and send approval.
- Calendar, team collaboration, read tracking, and sales workflows should remain deferred unless Hotkey’s audience or product direction changes.

## Decision summary

Adopt **snippets**, **saved local views**, and a **conversation summary** as the strongest feature candidates after current release gates and reminders. The roadmap already covers reminders and local suggestions; add snippets and saved views to the backlog only after validating UX and data-model scope. Do not pursue feature parity with Superhuman’s tracking, team, calendar, CRM, or cloud-agent capabilities as part of the current product direction.

This assessment follows Hotkey’s agreed principles: local ownership, offline-first behavior, optional AI, durable operations, and a keyboard-first desktop experience. The recommendation does not authorize a new dependency or service; any such proposal must follow the repository dependency-approval process.

## Sources

- [Superhuman Mail plans and feature matrix](https://superhuman.com/plans/mail)
- [Superhuman Mail keyboard shortcuts](https://superhuman.com/mail/shortcuts)
- [Superhuman Mail updates](https://new.superhuman.com/)
- [Default Split Inbox](https://help.superhuman.com/hc/en-us/articles/46005619081101-Default-Split-Inbox)
- [Remind Me](https://help.superhuman.com/hc/en-us/articles/46005666142733-Remind-Me)
- [Snippets](https://help.superhuman.com/hc/en-us/articles/46005686571149-Snippets)
- [Write with AI](https://help.superhuman.com/hc/en-us/articles/46005557122957-Write-with-AI)
- [Auto Summarize](https://help.superhuman.com/hc/en-us/articles/46005642123917-Auto-Summarize)
- [Email Assistant](https://help.superhuman.com/hc/en-us/articles/46005854346893-Email-Assistant-by-Superhuman-Mail-Gmail)
- [Read Statuses and Recent Opens](https://help.superhuman.com/hc/en-us/articles/46005603745293-Read-Statuses-and-Recent-Opens-Feed)
- [Smart Send](https://help.superhuman.com/hc/en-us/articles/46005572688525-Smart-Send)
- [Calendar Overview](https://help.superhuman.com/hc/en-us/articles/46005615985293-Calendar-Overview)
- [Superhuman Mail MCP Server](https://help.superhuman.com/hc/en-us/articles/46005696690317-Superhuman-Mail-MCP-Server)
- [Dealing with unwanted emails](https://help.superhuman.com/hc/en-us/articles/46005635358349-Dealing-with-Unwanted-Emails)
