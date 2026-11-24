# Superhuman Mail feature inventory and Hotkey fit

Research date: 2026-11-24. Inventory follows the named entries in Superhuman's official [Mail Help Center](https://help.superhuman.com/hc/en-us/categories/46129576206733-Mail), including its Core Features, Inbox, Team, AI, Calendar, and Integrations sections. “Add?” assesses fit with Hotkey's local-first, keyboard-driven product direction, not whether the feature exists in Superhuman. Feature availability may vary by plan/platform.

## Inbox and core workflows

| Feature | How it works | Hotkey recommendation |
|---|---|---|
| Mark Done | Archive a conversation as a completed task; keyboard action clears it from the active inbox. | **Add** as a discoverable alias/action over existing archive, with undo. |
| Contact Pane | Side panel with contact details and conversation history/context. | **Consider later.** Useful, but requires a local contact model and careful privacy boundaries. |
| Reply to Email on Mobile | Reply, reply-all, or forward from a message using mobile gestures/actions. | **Not applicable yet.** Hotkey is desktop-first; preserve equivalent keyboard actions. |
| Remind Me | Remove a message from inbox until a chosen time; return it later, optionally only if no reply arrived. | **Add (already planned).** Begin with durable local reminders; only offer reply-aware mode when provider reconciliation supports it. |
| Quick Quote | Select text from a message and insert it as a quote in a reply. | **Add.** High-value, small compose workflow improvement; preserve attribution and plain-text fallback. |
| Instant Intro | Draft an introduction connecting people using the current conversation context. | **Defer.** Niche workflow and AI/context risk; could later be a user-invoked draft command. |
| Split Inbox Library | Prebuilt inbox views such as VIP, Team, News, Calendar, and Reminders. | **Add a small local view library later** (VIP, newsletters, reminders); don't copy team-specific defaults. |
| Attachments | View, download, open, and manage message attachments. | **Already implemented.** Continue acceptance work around safety, offline retention, and UX. |
| Snippets | Reusable message templates, with variables/placeholders; warn when required placeholders remain. | **Add.** Personal local snippets with typed variables and a send-time unresolved-placeholder warning. |
| Auto Bcc | Automatically BCC chosen address(es) on matching outgoing mail, commonly for CRM or record keeping. | **Consider later.** Useful configurable rule; require visible per-message indication and prevent accidental disclosure. |
| Autocomplete | Suggest recipients or text completions while composing based on available context/history. | **Add recipient autocomplete** from local contacts/history; defer generative text completion until opt-in on-device inference. |
| Autocorrect | Detect and suggest corrections to spelling/grammar while composing. | **Consider** as local spellcheck; user accepts each change, no silent rewriting. |
| Custom Split Inbox | Create saved inbox views from criteria such as sender, recipient, subject, labels, or categories. | **Add saved local searches/views** using Hotkey's existing search filters; read-only at first. |
| Dealing with Unwanted Emails | Delete, unsubscribe, block, or report spam; some unsubscribe actions can also archive/trash matching existing mail. | **Add unsubscribe and block** through provider capabilities, with a clear preview for bulk effects. Spam and trash already exist. |
| Default Split Inbox | Important/Other categorization and configurable views for VIP, team, newsletters, calendar, etc. | **Defer automatic Important/Other classification.** Offer deterministic user-defined views first; no opaque automatic moves. |
| Labels | Apply/remove labels to organize conversations. | **Already implemented** for provider labels; improve keyboard discoverability as needed. |
| Mass Archive | Archive many selected conversations in one action. | **Add** using existing durable organizing outbox, confirmation/selection count, and undo. |
| Moving Conversations Between Important and Other | Correct categorization and optionally teach sender/domain placement rules. | **Not a direct fit** until Hotkey has that classification model; could become “create view/rule from sender” later. |
| Muting Conversations | Stop a conversation from returning to inbox on new replies while keeping it searchable. | **Consider later.** Requires provider-specific semantics and clear muted state. |
| Out of Office | Configure an automatic vacation response and its date window. | **Consider later.** Valuable but provider support differs; requires explicit setup/status visibility. |
| Read Statuses and Recent Opens Feed | Track opens of sent mail (typically via tracking pixel); show when/how recipients opened it. | **Do not add by default.** Tracking conflicts with privacy; if ever considered, explicit per-message opt-in and clear disclosure. |
| Smart Send | Suggest send time based on recipient activity and timezone, then schedule delivery. | **Defer.** Scheduled send is already out of scope; recipient surveillance adds privacy and service dependencies. |

## Inbox basics and navigation

| Feature | How it works | Hotkey recommendation |
|---|---|---|
| Theme | Choose visual appearance/color theme. | **Already present** as theme preferences. |
| Email Notifications | Configure notifications for incoming messages. | **Already present** as opt-in alerts; finish native permission/click acceptance. |
| Signatures | Save and insert per-account signatures. | **Add if missing in compose.** Essential account-aware workflow; keep local/provider behavior explicit. |
| Folders | Navigate provider folders and labels. | **Already present** in mailbox/label navigation. |
| Keyboard Shortcuts | Navigate and act on mail using keyboard bindings and command/search surfaces. | **Core differentiator; finish** full workflow coverage, discoverability, focus/accessibility, and layout support. |
| Print | Print a message or conversation. | **Consider** as a standard OS print action; low priority. |
| Unified Inbox | Workaround to view multiple accounts together. | **Already present** for two or more Gmail accounts. |
| Undo | Reverse supported actions within a bounded window. | **Already present** for organization and send flows; keep action-specific limits explicit. |
| Search | Search mail with query syntax and filters. | **Already present** locally; continue coverage/latency and incomplete-index indication. |
| Shortcuts for International Keyboards | Adapt shortcut guidance/bindings for non-US layouts. | **Add** as part of keyboard acceptance; avoid hardcoding US key assumptions. |
| Customizing Swipes and Triage Bar | Customize mobile gestures and quick-action controls. | **Not applicable to current desktop scope.** |
| Formatting Text | Rich-text formatting in the composer. | **Consider** after compose reliability; maintain plain-text and safe HTML behavior. |

## Team features

| Feature | How it works | Hotkey recommendation |
|---|---|---|
| Bring Your Own Key (BYOK) | Organization supplies an AI provider key for AI features. | **Not now.** Hotkey prioritizes optional local models; cloud AI policy is unresolved. |
| Admin Console | Central management of team accounts, policies, and access. | **Do not add** for solo/local-first direction. |
| Team Read Statuses and Team Reply Indicators | Show whether teammates opened/replied to shared or tracked mail. | **Do not add** absent team product scope; tracking concerns also apply. |
| Team Features Overview | Shared team workflows and administration. | **Do not add** without a product-direction change. |
| Team Scheduling | Coordinate availability/scheduling across teammates. | **Defer** with calendar integration. |
| Shared Conversations and Team Comments | Share a conversation with teammates and discuss it without forwarding email. | **Defer.** Requires hosted or self-hosted collaboration service and access control. |
| Shared Drafts | Let multiple teammates collaborate on a draft. | **Defer** with shared inbox/team scope. |

## Superhuman AI and Email Assistant

| Feature | How it works | Hotkey recommendation |
|---|---|---|
| Superhuman Mail MCP Server | Lets AI clients search mail, draft/send, manage reminders/snippets, and work with calendar/team data through tools. | **Later.** First stabilize typed engine commands and capability/consent boundaries; sending must require explicit approval. |
| Write with AI | Prompted draft generation and editing (shorten, rewrite, tone, translate, etc.). | **Add only as optional on-device assistance** after approved model bridge; always user-invoked and review-before-send. |
| Personalization | Store user/work/recipient preferences to shape AI drafts and scheduling. | **Consider** as local, editable preferences only if on-device writing ships. |
| Knowledge Base | Give AI approved reference material about the user/company for answers and drafts. | **Defer.** Adds indexing, sensitive data and model-context controls. |
| Auto Label Library | Preconfigured AI label definitions/categories. | **Consider later** as opt-in suggestions, never automatic moves; deterministic rules first. |
| Auto Reminders & Auto Drafts | Detect unanswered sent mail, resurface follow-ups, and prepare reply/follow-up drafts. | **Reminders planned.** Drafts are later and must remain unsent drafts with user review. |
| Auto Archive | Classify selected categories and archive low-priority incoming messages; digest reports what was moved. | **Do not automate initially.** Could later offer reviewable suggestions with undo and an audit log. |
| Auto Labels | Categorize new mail (e.g. Respond, Waiting, FYI, Notifications, Promotions, News). | **Later as opt-in local suggestions**, not required for core workflow and not provider mutations. |
| Best Practices for Writing AI Prompts | Guidance for getting useful results from AI prompts. | **Not a product feature for Hotkey.** |
| Ask AI | Ask questions about message content/inbox and receive contextual answers. | **Later, local-only first**, with cited message sources and explicit selection/scope. |
| Instant Reply | Generate a one-click reply based on the current message. | **Could be a later on-device draft action**, review before send; lower priority than reliable compose. |
| Auto Summarize | Show a short conversation summary and expand to key points. | **Add as an optional on-device summary** with source messages and a no-model fallback. |
| Email Assistant for Gmail/Outlook | Background agent labels, archives, drafts, and reminds within existing provider inbox. | **Do not replicate as an autonomous cloud agent.** Extract user-controlled, local suggestions only. |

## Calendar, integrations, and other named entries

| Feature | How it works | Hotkey recommendation |
|---|---|---|
| iOS Calendar Widget | Shows calendar information on the iOS home/lock screen. | **Not applicable** to desktop-first Hotkey. |
| Calendar Overview | Day/week calendar views alongside mail. | **Deferred** in Hotkey spec. |
| Create Event | Create calendar events and handle invitations from email. | **Deferred** pending calendar scope/provider boundary. |
| Share Availability | Find free times or share booking/availability links. | **Defer**; requires calendar integration and availability service/design. |
| Todoist Workaround | Route mail/tasks into Todoist via integration/workaround. | **Do not build a vendor-specific workaround.** Consider generic extensibility later. |
| Other Integrations | Connect external apps/services to mail workflows. | **Defer** until permission-based extension model exists. |
| Grammarly | Writing assistance integration. | **Do not add a required external service**; consider OS/local spellcheck. |
| HubSpot, Pipedrive, Salesforce | CRM integrations for sales context and logging. | **Do not add** for current audience; service-specific and team/sales oriented. |
| Quick Quote | Insert selected message text in a reply with quote formatting. | **Recommend adding.** |
| Instant Intro | Draft an introduction between two contacts. | **Defer.** |
| Contact Pane | Contact profile/history in a side panel. | **Consider later.** |

## Recommended Hotkey backlog

1. Finish keyboard/accessibility/composer acceptance already required by M0.
2. Ship the approved durable **Remind Me** workflow.
3. Add **Quick Quote**, **personal Snippets** with placeholder checks, **recipient Autocomplete**, **Signatures** (if not already covered in compose), and **Mass Archive**.
4. Add **saved local Split Inbox/custom views** from existing search filters.
5. Add optional **Auto Summarize** and carefully scoped on-device writing suggestions after model approval.
6. Keep tracking, autonomous archive/classification, cloud MCP, team collaboration, calendar, and CRM features deferred.

The recommendations do not authorize new dependencies or services. Any dependency or service proposal must follow `docs/dependency-approvals.md`.

## Sources

Primary inventory: [Mail Help Center category](https://help.superhuman.com/hc/en-us/categories/46129576206733-Mail), especially [Core Features & Workflows](https://help.superhuman.com/hc/en-us/sections/46130641632525-Core-Features-Workflows), [Inbox Basics & Navigation](https://help.superhuman.com/hc/en-us/sections/46130579900685-Inbox-Basics-Navigation), [Team Features](https://help.superhuman.com/hc/en-us/sections/46130617801485-Team-Features), and [Superhuman AI](https://help.superhuman.com/hc/en-us/sections/46130591612173-Superhuman-AI). Feature-specific details linked from those catalogs include Remind Me, Snippets, Auto Bcc, Autocomplete, Autocorrect, Custom Split Inbox, Mass Archive, Muting Conversations, Out of Office, Read Statuses, Smart Send, Write with AI, Auto Labels, Auto Archive, Ask AI, Instant Reply, Auto Summarize, and MCP.
