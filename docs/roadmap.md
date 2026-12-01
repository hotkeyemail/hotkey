# Milestones and backlog

Milestones are ordered by dependency, without delivery dates. Unchecked work is
planned, not implemented. Product scope is defined in [the specification](project-spec.md);
the engine architecture is defined in the [email engine design](engine/README.md).
Roadmap restructured on 2026-11-18 to follow that design. The remaining engine work
and a plan to make synchronization fast within Gmail's quota are in the accepted
[engine completion plan](archive/engine-completion-plan.md). Phase 1 implementation and
verification are tracked in [the evidence record](archive/engine-phase1-evidence.md).

## Where things stand

Phase 1 of the engine completion plan is **closed as stable** on 2026-11-19.
The user accepted the missing pre-change live comparison; no before/after speedup
is claimed. [Evidence and scope](archive/engine-phase1-evidence.md) keep Phase 2 scheduling
and speed targets separate from this completion.

- **Desktop shell (Tauri):** mail shell, routes, shared UI package, shortcut
  system with three presets, command palette, settings and theme preferences,
  first-run onboarding with real Gmail sign-in, window chrome, a Markdown composer
  that sends through the engine with undo (with a sending-account choice and a
  flush of unsaved text on close or quit), mailbox and label navigation, stars,
  Spam, label management in Settings, conversation lists with a thread reader and
  per-mailbox unread counts, an All inboxes view for two or more accounts,
  outgoing states in Mail changes and a sync inspector.
- **Accounts:** durable lifecycle, recovery and status in Rust; macOS Keychain
  credential store (debug builds use an owner-only file store); Google OAuth with
  full Gmail access. The live Google flow passed on a development client.
- **Engine:** per-account SQLite storage opened and removed by the account
  lifecycle; mailboxes with roles, labels or folders, threads and server
  locations; Gmail read synchronization (recent headers, bodies, resumable
  history backfill, incremental changes, cursor-expiry recovery); a durable
  organizing outbox with undo; keyset paging; FTS5 search; MIME parsing;
  pre-migration backups; supervised workers and a bounded shutdown; conversation
  lists (one row per thread, per mailbox or every account's Inbox merged) with
  thread reads and per-message thread actions; Spam as a folder; label
  create, rename and delete through the provider.
- **Headless:** the desktop and the Cargo CLI open the same mail runtime. Rust
  clients can embed the runtime and use typed engine commands and subscriptions.
  See [headless development](development.md#run-hotkey-headless).
- **Storage gate:** passed at 100,000 messages with recorded limits; see
  [engine/storage.md](engine/storage.md#storage-gate-results--2026-11-18).
- **Gmail actions, sending and drafts:** organizing changes (archive, move, labels,
  read state, stars, trash) are pushed to Gmail; mail is sent with an undo window and
  recovered if the outcome is unknown; drafts are durable locally and synchronized
  with Gmail. Not yet exercised against a live Gmail account.
- **Reading and queries:** attachments, structured search filters, conversation
  search, derived sanitized HTML and header-based threading are implemented.
  Unified roles/search are engine APIs, and the desktop searches every account from its
  merged views. Native HTML isolation, configurable remote loading, live recovery and
  daily-use acceptance remain open.
- **Later:** permanent delete, the Gmail relay (`infra/relay` has a loopback WebSocket prototype)
  and Outlook. IMAP/SMTP is planned for the first release.

## Next desktop work — requested 2026-11-19

This is the next feature backlog. Implementation evidence is recorded below;
uncompleted acceptance gates remain explicit.
Items below complement M0/M2/M3; their order here follows the request rather than
establishing a delivery sequence.

- [ ] **HTML in the message preview:** finish the reader's HTML experience on top
  of the existing derived HTML and sandboxed frame. Preserve supported email
  formatting, provide a plain-text fallback and handle inline CID images (implemented). Verify
  native rendering and isolation with representative and hostile fixtures.
- [ ] **Sender logo / BIMI in the header:** replace the monogram when an appropriate
  logo is available, with a monogram fallback. The source is the Glyphs server (BIMI,
  then the site's own icon), decided on 2026-11-20 with an opt-out Privacy control; see
  [the design](services/glyphs.md) and the M3 Glyphs items. The removed Google favicon
  service is not approved again. The desktop client, toggle and avatar are built (see
  [the decision](decisions.md#sender-logos-in-the-desktop-client--2026-11-21)); dark-mode,
  accessibility and toggle verification remain open, so this stays unchecked.
- [x] **Archive and send toasts:** fix notices that never disappear. Define a
  bounded lifetime, dismiss behavior and replacement/cleanup on repeated actions
  and navigation. Preserve the engine's undo deadline; dismissing a toast must
  neither cancel work nor hide durable failures or uncertain sends from Mail changes.
  Cover timeout, manual dismissal and undo behavior with regression tests.
- [x] **Push notifications:** add native incoming-mail notifications, permission
  handling and settings, with navigation to the relevant conversation. Define
  notification scope, preview privacy and duplicate suppression across sync and
  restart. Desktop notifications and the Gmail push relay are separate work;
  confirm whether notifications while Hotkey is quit are required before designing
  background execution. Implemented as opt-in alerts while the app runs: one message
  shows its sender and subject and opens its conversation on click, a burst is counted
  and opens its account's Inbox (the merged Inbox for several accounts), and settings
  offer a test alert because desktop cannot read the system permission. Alerts while quit
  are deferred and native delivery, permission and click checks remain open ([decision](decisions.md#notification-content-clicks-and-permission--2026-11-22)).
- [x] **Open on start:** add launch at OS login with a persisted setting and native
  state reconciliation. Interpretation: start Hotkey when signing into macOS;
  the ordinary window opens at login. Native checks with an installed `.app` remain open.
- [x] **Unify Labs / Developer settings:** audit existing tools, remove unused or
  redundant controls and give retained tools one coherent home. Add a graphical
  UI/graphics performance monitor and an IPC performance monitor. Define useful
  frame-time/FPS and command-latency/error/in-flight measurements with bounded
  history and low overhead; exclude message content, addresses and credentials.
  Debug-only availability remains the current policy unless explicitly changed.
- [x] **Privacy & Security remote content:** load remote images and styles by
  default, with separate persisted enable/disable controls that actually govern
  requests. Explain the network/privacy effect, including tracking requests.
  Exercise blocked mode, redirects, CSS resource loads, offline fallback and
  preference changes in the native renderer. Scripts stay disabled and email
  content stays isolated from app commands. See the
  [policy decision](decisions.md#next-desktop-features-and-remote-content-defaults--2026-11-19).
- [ ] **Continuous message list:** replace the previous/next footer with one timeline,
  decided on 2026-11-22 ([decision](decisions.md#continuous-message-list--2026-11-22)).
  Delivered in steps, each leaving the app working:
  - [x] The list reads pages through one infinite query (50 conversations per request),
    `page` leaves the URL, and older conversations load near the end of the list.
  - [ ] Look-ahead loading, the Loading and failure rows, and the end and syncing states.
  - [ ] The "N new" indicator, first-page-only refresh and G then G to the newest row.
  - [ ] Removal patching, undo reinsertion and the exit and enter animations.
  - [ ] VoiceOver position, total and announcements.
  - [ ] Opt-in measurement against the 100,000-message database.
- [x] **About settings:** use Hotkey's existing logo and rewrite all About copy
  around the current product direction and actual capabilities. Keep the version
  sourced from Rust and describe remaining acceptance limits accurately.

First implementation batch (2026-11-19): HTML formatting and HTTPS image/style
loading, independent persisted remote-content controls, a plain-text switch,
expiring/dismissible archive/send notices, shell-wide UI/IPC timing graphs and
About branding/copy are implemented. Root checks and a synthetic native WebKit
resource/isolation check passed; see the
[implementation record](decisions.md#desktop-reading-feedback-and-diagnostics-implementation--2026-11-19).
Unchecked items retain work: full native reader interaction,
logo/BIMI sourcing and visual/accessibility/performance acceptance. Opt-in
notifications and launch at login use the approved
[native plugins](archive/dependency-records.md#desktop-notifications-and-launch-at-login); their native evidence is open.

New dependencies or services for any item still require the repository's explicit
dependency approval process. Native notification, startup, HTML isolation and
performance evidence must accompany their respective acceptance claims.

## Context-aware palette, reminders and suggestions — decided 2026-11-24

The full [decision](decisions.md#context-aware-palette-reminders-and-on-device-suggestions--2026-11-24)
sets the rules; this is the delivery order. Each step leaves the app working.

- [x] **A. Palette ranking:** gate, weight, state and match score; the item union for
  providers; state-aware titles; "Mark done"; six-row empty state. Shortcut docs updated.
- [x] **B. Message signals:** engine extractor run when a body completes, versioned and
  recomputed lazily, bounded backfill, one IPC read per conversation.
- [ ] **C. Reminders:** engine command with undo, durable local store, the Remind Me
  entry, the Reminded section, the palette picker with typed parsing, launch catch-up and
  generic alerts. Supersedes the snoozing deferral.
  - [x] Engine: local store, set, move, clear and restore, hiding from the Inbox, ending on a
    newer message or when the conversation leaves the Inbox, due listing and counts.
  - [x] IPC and the Remind me picker (presets and typed times), with undo.
  - [x] Remind Me view (merged across accounts, soonest first), its sidebar entry with the
    due count, and `G H`.
  - [x] Reminded section: due conversations pinned above the Inbox list, leaving it when
    clicked or opened with Enter, archived or removed.
  - [x] Catch-up and alerts: the notification worker claims each due reminder once, refreshes
    the window as it comes due, and shows one generic "N reminders are due" alert under the
    existing notifications setting. Reminders missed while the app was closed are claimed at
    launch. Native notification evidence is open.
- [ ] **D. Detected dates and quick wins:** plain-code date detection first, then the
  on-device model; attachments, search from sender and Join meeting.
  - [x] Join meeting: meeting-link extractor for the four allowlisted hosts and a palette suggestion.
  - [x] Plain-code date detection (English and Spanish, cue-gated) offered as "Remind me on <day>".
  - [x] Attachments: Open and Download rows for the selected conversation's files.
- [ ] **E. Unsubscribe, Add to calendar and Copy code.**
  - [x] Calendar invitations: the engine records a message's first event and its attachment.
  - [x] Add to calendar: the palette opens the invitation file in the default calendar application.
  - [x] Unsubscribe headers: the engine records each message's method (one-click, mailto or link).
  - [x] Unsubscribe request: the desktop runs the one-click `POST` behind a public-address-only resolver.
  - [x] Unsubscribe row in the palette: one-click, mailto through the send path with undo, or the page.
- [ ] **F. RSVP** (sends mail; after Add to calendar).
  - [x] Reply facts: the engine records the organizer, UID, sequence and invited addresses, and `can_reply`.
  - [x] Engine `rsvp`: queues the calendar reply through the outbox.
  - [x] Palette: Accept, Tentatively accept and Decline rows with the send toast and undo.
- [ ] **On-device AI:** [design](ai/README.md), [decision](decisions.md#backend-neutral-on-device-ai--2026-11-29).
  - [x] `ai` contract, `ai-openai-compat` loopback backend and `ai-apple` Swift bridge.
  - [x] Engine: cleaned newest message, intent task, deterministic link extractor, per-message cache and cancelable analysis.
  - [x] Desktop: settings group, Intelligence section, IPC and backend selection.
  - [x] Desktop: palette boost (payload rows, capped judgment boosts, order fixed while open).
  - [x] Desktop: working indicator in the palette (reader indicator still open).
  - [ ] API key in the credential store.
  - [x] Mail conformance check for custom models, required before a local model is used.
  - [ ] Writing helper (deferred).
- [ ] **Review later:** the integrations that read message content or contact senders
  (meeting-host allowlist, unsubscribe, calendar parsing, code detection, date detection)
  are reviewed once they have run on real mail, to make them stronger and more reliable.
- [ ] Open: palette usage ranking, an OS-scheduled alert for reminders while the app is
  closed.
- [ ] Copy code clears the clipboard after 60 seconds if nothing else was copied, and when the
  app quits ([approved](archive/dependency-records.md#clipboard-guard-for-copied-codes)). Built, with every pasteboard call on the
  main thread, and tested with a fake pasteboard and on private system pasteboards. Checked in
  the running debug app on the real clipboard (copy, clear after 60 seconds, a later copy kept,
  clear at quit); the same run on an installed release `.app`, and the concealed-item marker
  (needs an unsafe call and its own decision), remain open.

## M0 — Production interface acceptance

Tauri is selected for production under the approved
[scaffold scope](archive/dependency-records.md#production-scaffold-proposal).

- [x] Establish the production Rust workspace, desktop app and shared UI package.
- [x] Configure pinned tooling and local task orchestration.
- [ ] Exercise large-inbox navigation and search during background activity.
- [ ] Validate isolated HTML viewing, remote-content controls and native interaction.
- [ ] Exercise composing: IME, undo, clipboard, focus and attachments.
- [ ] Verify VoiceOver and complete keyboard operation.
- [ ] Measure startup, interaction latency, memory and idle CPU on recorded hardware.
- [ ] Verify clean-machine setup, dependency licenses and minimum window size.

Exit: demonstrated production interaction, isolation and accessibility with
measured limitations. A successful build alone does not establish acceptance.
Several items depend on real content from M1 and M2.

## M1 — Engine foundation and Gmail reading

Build the provider-agnostic engine directly against Gmail, with fake providers
for automated tests. Follows build steps 1–5 of the
[engine design](engine/README.md#build-order).

### Accounts drive the engine

- [x] Durable account lifecycle, recovery and status observation in Rust.
- [x] macOS Keychain credential store and Google OAuth adapter (identity scopes).
- [x] Live Google sign-in on a development client.
- [x] Lifecycle events open and remove engine accounts under `accounts/<id>/`,
  with an interrupted-removal sweep at startup; `Engine::unsent_work` counts what
  a removal would destroy.
- [x] Start, stop and suspend per-account sync workers from lifecycle events
  (W3; verified with fakes, see
  [decisions](decisions.md#w3-conflict-rules-notification-channels-and-suspension--2026-11-19)).
  Wiring system sleep or network loss to suspension waits for those events.
- [x] Show the removal disclosure in an account-removal UI (2026-11-19; Settings →
  Accounts reads `Engine::unsent_work` before removal, see
  [decisions](decisions.md#sync-visibility-stuck-work-and-account-removal-in-the-desktop--2026-11-19)).
- [x] Access-token interface backed by the stored refresh token, with the Gmail
  read adapter as its first consumer.
- [x] Per-account sync activity reported by the engine and shown in the sidebar.
- [x] Request `https://mail.google.com/` with `openid email` at sign-in and decline
  sign-ins that do not grant it; existing identity-only accounts reconnect once.
- [x] Replace the simulated onboarding sign-in with the real lifecycle (Gmail;
  IMAP and Outlook are listed as not available yet).
- [x] Remove the synthetic demo accounts and `fixture-mail/` databases.

### Domain and storage

- [x] First organizing command slice: archive, trash, read state and undo with
  typed outcomes, shared by shortcuts, menu and toolbar over one IPC command.
- [x] Move Tokio and SQLx into the engine (recorded scope change) and move
  per-account mail storage from desktop `persistence/mail.rs` into the engine.
  The database opener with the shared durability settings is the engine's; the
  desktop's `app.sqlite` uses it too.
- [x] Domain model: internal IDs, set-of-mailboxes membership with fixed roles
  (labels or folders by the `multi_membership` capability), logical messages with
  server locations, provider thread identity, arrival time, and pending changes
  as replayable add/remove/set deltas. Undo restores the exact previous mailboxes.
- [x] Conversation-level lists and actions: `conversation_page` (newest message in
  the listed mailbox, total and unread counts), `thread` reads, `execute_thread`
  as ordinary per-message undoable operations, and per-mailbox unread counts.
- [x] Engine threading from `References`/`In-Reply-To` for providers without thread
  identities, including missing ancestors and later bridging messages. Provider
  grouping remains authoritative. Placeholders persist across restart.
- [ ] Message-ID/fingerprint matching of copies across IMAP folders (second adapter).
- [ ] Grouped operation in the outbox, so a thread change has one atomic undo
  instead of one undo request per message.
- [x] Per-account schema: messages, mailboxes, membership, threads, locations,
  sync scopes and cursors, outbox, the FTS5 index, outgoing messages and reply
  headers, drafts, and structured senders with snippets (migrations 0001–0012).
- [x] Rest of the schema: compressed raw MIME with `raw_partial` and attachment
  metadata (migration 0015, flate2; measured in
  [engine/storage.md](engine/storage.md#raw-mime-and-attachment-files--2026-11-19)).
- [x] Content-addressed attachment file store: temp → fsync → rename → commit,
  orphan sweep, pinning and LRU eviction (migration 0016, sha2). The killed-process
  and full-disk gate tests cover attachments; the 100,000-message gate was not re-run
  with them.
- [x] Forward-only migrations with a pre-migration backup (newest two kept),
  failure that leaves the database at its previous version, and a rebuildable
  search index.
- [x] Report index-rebuild progress and a failed migration as engine events
  (`StorageEvent`, `Engine::storage_problem`), forwarded to the desktop as
  `storage-changed` and in the account list. **Interface:** the rebuild has no button
  yet and a failed migration has no screen of its own; both reach the webview.

### Commands and interface integration

- [x] Typed archive, trash, move to Inbox and read-state commands with durable
  receipts and engine-side capability checks.
- [x] Organizing outbox with queued, synced, failed and obsolete states,
  coalescing, retry and discard, and undo by cancellation or compensation.
- [x] Desktop Mail changes shows operation state and uses typed account change
  events to invalidate the affected inbox and outbox snapshots.
- [x] Spam commands: move to Spam, and moving to the Inbox as not-spam, as a
  folder change on both label and folder providers.
- [x] Extend commands and receipts to the core Gmail actions (move to an own
  mailbox, sending refused when the provider cannot send; permanent delete stays
  deferred). Uncertain delivery handling is part of sending in M2.
- [x] Keyset pagination replacing offset pages: newest first by arrival, cursors
  of (arrival, account, message), stable while mail arrives, through IPC and the
  inbox route.
- [x] Per-account mailbox queries and a unified Inbox across accounts, shown as
  "All inboxes" from the second account on.
- [x] Persisting the last viewed account (a preference field, 2026-11-19).
- [x] Engine unified queries beyond the Inbox: `UnifiedRole` conversation pages and
  `search_unified` with per-account coverage and stable cross-account paging.
- [x] Desktop navigation for other unified roles and a sidebar layout preference
  (2026-11-20). **Replaced 2026-11-23** by an account selector (All Accounts or one
  account) and named, colored, ordered accounts; see
  [the decision](decisions.md#account-identity-and-the-account-scoped-sidebar--2026-11-23).
  Unified search is exposed to the desktop from 2026-11-24 (see
  [the decision](decisions.md#search-across-accounts--2026-11-24)).
- [x] Delete a label locally when it is deleted in another client.
- [x] Labels as folders, accepted and implemented 2026-11-20 (see
  [decisions](decisions.md#labels-as-folders-and-gmail-system-labels--2026-11-20)):
  - [x] Engine and Gmail adapter: neutral category and star kinds, label colors, nested
    and filtered category lists, folders by path and a merged category.
  - [x] Desktop: nested folder tree and the `[...]` hiding rule. Category icons and the
    show or hide overrides in Settings → Labels were removed 2026-11-23: every folder the
    person made is shown, and provider bookkeeping is not.
  - [x] Palette and Move to folder picker with full-path search.
  - [ ] Verify the colored-star label behavior and run keyboard, VoiceOver and live Gmail
    checks of the folder tree, Hidden list, picker and palette.
  - [ ] Editing label colors (not started).
- [x] Account identity and the account-scoped sidebar (2026-11-23): name, color, icon and
  order per account, the account selector, user folders (except bracketed provider/tool
  paths) managed from the sidebar through a
  provider-neutral folder API, the status line, Option or Alt plus a digit to switch account.
  Native keyboard, VoiceOver and live Gmail checks of these surfaces remain open.
- [x] Measure conversation lists against the 100,000-message storage-gate database;
  fixed the thread lookup plan and recorded conversation, unread and search timings
  in [storage design](engine/storage.md#phase-1-conversation-query-measurement--2026-11-19).

### Gmail reading and synchronization core

- [x] `crates/gmail` mailbox and role mapping, labels, `threadId`, message
  metadata and raw MIME, and paged `history.list` with cursor-expiry handling.
- [x] On-demand attachment fetch and keep-offline support (engine, IPC and a minimal
  reader list), tracked under M2 above.
- [x] Polling with desktop focus and network-restoration triggers.
- [x] Wake a write-capable worker for queued changes and pull after pushing.
- [x] Provider adapter contract ([behavior and evidence](engine/provider-contract.md)): capabilities, sync scopes, `changes_since`,
  paging, fetch, apply, send, draft operations, lookup by `Message-ID` and
  notification channels.
- [x] Gmail-like and IMAP-like fake providers with fault injection and shared
  sync behavior tests.
- [x] Per-account worker with foreground, incremental and history lanes on their own
  schedules and backoff, history in interruptible steps, and the person's own work
  never waiting for it. See [Phase 2 evidence](archive/engine-phase2-evidence.md).
- [x] Sync measurement: counters for requests, quota units, rate-limit responses and
  backoff in the inspector, plus a recorded fresh-sign-in live baseline. An isolated
  read probe throttled near 6,000 estimated units; retain that budget. Aggregate
  counters precede Phase 2 lane attribution. The missing pre-change timing is an
  explicit deviation in [Phase 1 evidence](archive/engine-phase1-evidence.md).
- [x] First-run phases: the newest 1,000 Inbox messages listed with snippets, the newest
  500 fully downloaded, then the rest of the history fetched once as raw in the
  provider's order (Inbox, Sent, the rest, Spam and Trash last).
- [x] Phase 2 inspector items: per-lane requests, units and budget wait are in the
  debug-only sync inspector, shared backoff is counted once, and changed poll,
  re-check and draft-delay settings reach running workers without a restart.
- [x] Engine gaps: a label deleted elsewhere is removed locally on the next sync (its
  messages keep their other mailboxes), the last viewed account is stored in the
  preference file, and search pages with "Show more".
- [ ] Phase 2 live acceptance: time a first synchronization of a real account against
  the 5 and 10 minute targets and record the request counters. The timing is proven on
  the budget and the request mix, not yet on Gmail.
- [x] Fetch a message once: one metadata call instead of two, and one raw call for
  new mail.
- [x] Per-account quota budget (80%, 90% for the first batch) with Foreground,
  Incremental and Backfill lanes, slowing on any 429, concurrent fetching within a
  page, and a free in-flight place kept for the person's own requests.
- [x] Foreground fetch of a body requested by opening a message, ahead of backfill.
- [x] Provider-reported conversation counts for the Inbox and sidebar mailboxes while
  a mailbox downloads, adjusted by pending operations, with local counts once
  complete and as the offline fallback.
- [x] Cheaper recovery after a cursor expiry: list references and diff locally
  instead of fetching state for every stored message.
- [x] Initial Inbox conversation sync, recent headers and bodies, resumable
  backfill with local coverage reporting, incremental sync and per-scope
  cursor-expiry resync.
- [x] Pure conflict rules (`conflict/`): deltas for flags and membership, vanished-source
  resolution, remote deletion to `obsolete`, per-target ordering, with table-driven
  tests; storage and the push loop call them instead of deciding inline.
- [x] Read worker retries with capped jitter, stops on permanent errors, and
  requires reconnect after refresh credentials are rejected.
- [x] Notification channel contract and health monitor with fallback to polling and a
  safety poll, exercised with fakes (a channel that fails silently is detected with a
  paused clock). No real channel exists yet: the relay (W9) is the first.
- [x] Workers suspend and resume from lifecycle events without losing the outbox
  (`Engine::set_sync_suspended`). The desktop does not call it yet: there is no
  system-sleep or network event wired; start, stop and reconnect already go through
  `start_sync` and `stop_sync`.
- [x] Bounded shutdown (workers aborted at a deadline, logs checkpointed) and
  safe resumption after restart; worker panics are reported as failures.

### Reading, composing and search

- [x] Synthetic test fixtures for the fake providers, including malformed MIME,
  large threads and large attachments.
- [x] MIME parsing and text extraction in the engine.
- [x] HTML sanitization derived from raw MIME at read time, with the approved ammonia
  4.2.5, bounded rendering work and plain-text fallback; opaque-origin sandboxed
  desktop frame and deny-network CSP. Native isolation acceptance remains open.
- [x] Navigation and reading from engine storage: conversation lists, the whole
  thread in the reader, and mailbox, Spam and label navigation.
- [x] Conversation-level search: newest matching message once per thread, with the
  cursor applied after grouping to avoid duplicate conversations across pages.
- [x] Local FTS5 word search with newest-first results and sync coverage,
  including addresses and code-like identifiers.
- [x] Desktop search: a search box in the mail list, results from the engine with a
  coverage warning, and an engine-backed Unread filter.
- [x] Search result paging by position (2026-11-19).
- [x] Search filters (sender, recipient, UTC date, mailbox, attachment), typed in the search box.
- [x] Composing and crash-recoverable local drafts, including a flush of unsaved
  composer text on close or quit.
- [x] Draft attachments: copied into the account's storage before the draft is
  acknowledged, protected from eviction, synced to Gmail drafts and sent. The composer
  uses an HTML file input (10 MiB over IPC) because no native picker plugin is approved.

### Storage gate

- [x] Automated tests on the real schema: a killed writer process loses no
  acknowledged change, an interrupted sync resumes without loss or duplicates,
  accounts stay independent under concurrent load and failure, a full disk is
  refused whole, and an opt-in 100,000-message mixed-load measurement.
  Results and limits: [engine/storage.md](engine/storage.md#storage-gate-results--2026-11-18).

Exit: a connected Gmail account syncs recent mail and backfills history, reading
and search work offline afterwards, local drafts and pending operations survive
forced restart, and shared behavior tests pass for both fakes.

## M2 — Make Gmail usable daily

Follows build steps 6–7 of the engine design. The storage gate (M1) must pass
before dogfooding.

- [ ] Research restricted-scope verification and the security assessment for
  `https://mail.google.com/` on the official OAuth client.
- [ ] Release gate: confirm Google's billing terms for the daily quota threshold
  (80,000,000 units per project) and request a quota increase if needed. Which
  per-user quota the development project enforces (6,000 or an earlier 15,000) is
  unconfirmed until the live baseline.
- [x] Actions: archive, move (to Inbox, Archive, Trash, Spam or one of the account's own
  mailboxes), label, read state, star, trash, each a typed command with a receipt and an
  engine-side capability check (audit in
  [engine-remaining-plan](archive/engine-remaining-plan.md#w6-audit-of-the-core-actions)).
  Permanent delete is deferred: it is not reversible, so it needs its own confirmed
  command path (see decisions).
- [x] Sending through `messages.send`, undo-send window and uncertain-send
  recovery through `rfc822msgid:` lookup.
- [x] Attachment fetching, keep-offline and raw MIME completion: foreground-lane
  fetch, Gmail `format=full` plus `attachments.get`, raw copy served offline. Unmeasured
  against a live account; large attachments may be refused by Gmail's JSON endpoints
  (see [decisions](decisions.md#storage-completion-and-attachments-w4-w7-engine-side--2026-11-19)).
- [x] Draft synchronization with keep-both conflicts and import of remote drafts,
  now with attachments.
- [x] Interface states for queued, synced, failed, uncertain and obsolete
  operations. Synchronization progress was already shown; the engine has no "active channel"
  concept yet, so none is shown.
- [x] Opt-in live-provider tests separate from ordinary tests (written, not yet run
  against a live account).
- [ ] Prototype and ship the [rich-text email composer](decisions.md#rich-text-email-composer--2026-11-25),
  including native keyboard acceptance and Gmail draft round trips.
- [ ] Dogfood the complete read, compose, send and organize workflow.

Exit: the maintainer can use Gmail daily with the full agreed core scope, using
polling. Record remaining limitations before inviting testers.

## M3 — Reliability, the relay and the first release

### Reliability

- [x] Synthetic crash/network recovery tests for sync, drafts, sends and operations:
  killed-process durability, lost responses, persistent checkpoints and disk-full
  atomicity. See [the test map](engine/provider-contract.md#automated-evidence).
- [x] Verify uncertain-send recovery without blind duplicate sends, including repeated
  restarts while Sent visibility is delayed (fake provider).
- [x] Synthetic authorization rejection followed by expired-history reconciliation
  preserves queued intent for both label and folder providers; remote conflict tests.
- [ ] Live revoked-token recovery and long-offline daily-use evidence.
- [x] Verify migrations, failed migrations and index reconstruction without losing
  stored mail. Re-check with drafts once they exist.
- [ ] Measure performance against 100,000 locally indexed messages during sync
  in the real application. Engine-level numbers exist (storage gate); native UI
  feedback, memory and idle CPU in the app do not.

### Content safety

- [ ] Configurable external content, with remote images and styles enabled by
  default per the latest product decision: separate Privacy controls, clear state,
  redirect/network tests and tracking/privacy coverage. See the next desktop backlog.
- [ ] Validate rendering isolation (sanitized HTML plus sandboxed frame),
  remote-resource blocking and credential handling.

### Gmail relay (build step 8)

- [x] Loopback WebSocket prototype with synthetic ingress, bounded queues and
  heartbeat expiry. See the [relay README](../infra/relay/README.md).
- [x] Google ID token verification and key rotation in the relay. The opt-in
  desktop refresh check still needs a live Google test account.
- [ ] `infra/relay` in Rust: Pub/Sub pull, Google ID token client authentication,
  WebSocket hints with heartbeats, at-most-once delivery, no persistence and no
  logging of addresses or history IDs (dependencies need approval).
  Pub/Sub pull is implemented. A live run of `fdf9ec92` on 2026-12-01, with a test
  project, a loopback relay in fixture mode and synthetic messages, delivered each
  hint only to the matching session, including a message published while the relay
  was stopped and pulled once without acknowledgement. Open: a real `users.watch`
  notification, a Google-authenticated session, a network interruption and
  recovery after token expiry.
- [ ] Desktop relay channel: daily `users.watch` renewal, health monitor and
  fallback to polling.
- [ ] Build configurations: official builds enable `relay.hotkey.email` by default
  (same Cloud project as the official OAuth client) with a setting to disable;
  self-hosted builds disable the relay and poll.
- [ ] Document the relay's privacy cost and local development setup.
- [ ] Deploy `relay.hotkey.email` as a free optional service.
- [x] Select a source for the requested header logos / BIMI: decided on 2026-11-20 as the
  separate open-source Glyphs server (BIMI, then the site's own icon, no logging of
  domains or IPs, cacheable). See
  [the decision](decisions.md#glyphs-the-sender-icon-server--2026-11-20).

### Update server

Design: [services/updater.md](services/updater.md). It depends on the
packaging and signing decision under Release preparation.

- [x] Design the update protocol, offer rules and release metadata.
- [x] `infra/updater` catalog model: semver, channels, platforms, required intermediates
  and offer rules.
- [x] Bounded manifest decoding and Tauri wire response.
- [x] HTTP serving, sequential HTTPS polling, stale-catalog handling and request limits.
- [ ] Production proxy privacy/resource-limit acceptance and live updater verification.
- [ ] Desktop updater integration and the "Check for updates" command: implementation
  and fake-source coverage in progress; native signing/Keychain/update acceptance
  remain open. The channel/promotion decision is resolved in decisions.md.
- [ ] Release pipeline: updater artifacts, signing and manifest publishing.

### Glyphs sender icon server

Design: [services/glyphs.md](services/glyphs.md). Dependencies are proposed in
[the Glyphs dependency record](archive/dependency-records.md#glyphs-sender-icon-server--2026-11-20) and need explicit approval first.

- [x] `infra/glyphs` in Rust: domain validation, mailbox-provider list, DMARC and BIMI
  lookup, SVG Tiny PS validation and rasterization, site-icon discovery, 128×128 PNG
  normalization, bounded in-memory cache, outbound SSRF limits, the `Hotkey Email/`
  User-Agent wall and rate limiting, tested with fake DNS, fetcher and clock. Implemented
  on 2026-11-21; a manual run against real sites worked for BIMI and site icons.
- [x] Ops listener: health, anonymous aggregate metrics and the dashboard, loopback by
  default and token-protected otherwise.
- [x] Document the privacy cost, configuration and local run instructions
  ([app README](../infra/glyphs/README.md)).
- [x] Desktop client: a Rust fetcher and in-memory cache, an opt-out Privacy toggle with an
  onboarding disclosure, and the avatar UI, implemented on 2026-11-21 with synthetic fixtures.
- [ ] Verify sender logos natively in dark mode, with VoiceOver, and the Settings and
  onboarding toggles (the header was seen in the running app on 2026-11-21).
- [ ] Look up internationalized sender domains (needs IDNA conversion).
- [ ] Deploy Glyphs (host, TLS proxy, optional CDN and public domain).
- [x] SVG site icons, added on 2026-12-01 with their own
  [rules](services/glyphs.md#site-svg-icons) and synthetic tests.
- [ ] Later: VMC/CMC certificate verification, a persisted cache.
- [ ] Parked: Gravatar for personal addresses. It keys on a hash of the **full address**,
  so a third party would learn a per-person identifier and not only a company domain.
  It needs its own privacy decision and setting, and probably a different path from
  Glyphs.

#### Glyphs stable release

Every item is required before Glyphs is called stable. Check an item only after linking its
evidence: the commit or deployment tested, the setup, the result and any limitation. After a
fix, repeat the checks it affects. A new tool or dependency needs approval first.

Status on 2026-11-29: **Glyphs is not stable.** The user postponed live deployment and
testing, proxy privacy, recovery rehearsal and the desktop checks. Items marked
_Postponed_ are still required. Metrics storage and alerts wait for the choice of a
monitoring system. No deployment was run as part of that day's work, and the state of the
live server is unknown.

Proxy privacy, before the first public traffic:

- [ ] Traefik access, error and debug logs record no sender domain or client address for
  Glyphs, and the deployment guide says how to keep it so. _Postponed._ The
  [guide](../infra/glyphs/README.md#keep-sender-domains-out-of-proxy-logs) has the steps,
  which have not been run on the live server.

Automated checks:

- [x] CI runs formatting, Clippy and the Glyphs tests. Evidence:
  [glyphs.yml](../.github/workflows/glyphs.yml); the
  [run for `3df21e34`](https://github.com/hotkeyemail/hotkey/actions/runs/46264478337) passed on `ubuntu-24.04` with the pinned Rust 1.100.0.
  It runs only when Glyphs, the workflow, the metrics contract, the workspace manifests
  or the toolchain change, and is not a required check.
- [x] CI builds the image and smoke-tests the Compose container. Evidence: the same
  [run](https://github.com/hotkeyemail/hotkey/actions/runs/46264478337); every assertion in [smoke.sh](../infra/glyphs/smoke.sh) passed on its
  pull request merge commit `c7b1a03a`. It makes no lookup that leaves the runner, so it
  does not test BIMI or site icons, TLS or Traefik. Same triggers as above.
- [ ] Dependencies are scanned for known vulnerabilities. The
  [scan workflow](../.github/workflows/audit.yml) covers the Rust lockfile, with one
  [ignored advisory](decisions.md#rust-dependency-scanning--2026-11-29). The image's Debian
  packages are not scanned, and whether they count is undecided.

Production, on the live deployment (_postponed_):

- [ ] HTTPS and its certificate, health, a BIMI lookup, a site-icon lookup and automatic
  restart work.
- [ ] A forged `X-Forwarded-For` cannot bypass the rate limit, and separate clients have
  separate limits.
- [ ] Ports 8080 and 8081 are unreachable from the internet, and the container restrictions
  are active.
- [ ] Lookups for sender domains reachable over IPv6, including IPv6 only, are tested and
  any limitation is recorded.

Hostile input:

- [x] Review protection against requests to internal networks, including redirects and DNS
  rebinding. Evidence: the [review and its limitations](services/glyphs.md#hostile-input-review)
  and the tests in [fetch.rs](../infra/glyphs/src/fetch.rs) at `fb32e727`;
  `cargo test -p hotkey-glyphs --locked` passed on Linux x86_64 with Rust 1.100.0. Not
  checked on the live deployment.
- [x] Test oversized and malformed images, SVG and HTML, and very slow sites. Fix serious
  findings. Evidence: the same [review](services/glyphs.md#hostile-input-review), commit,
  command and setup. Synthetic inputs only, with no fuzzing or live sites.

Load and endurance, with the traffic level and test setup agreed first (_postponed_):

- [ ] Load test cached traffic, many new domains, many clients and slow sites, including a
  full rate-limiter table and a cold cache after a restart.
- [ ] Run for 72 hours with no crash, memory-limit kill, unexplained restart or stuck work,
  and with memory levelling off.
- [ ] Meet the agreed targets. Proposed: 95% of cached answers within 50 ms at the server;
  95% of new lookups within 5 s against controlled test sites; unexpected server errors
  below 0.1%, counting upstream failures and intentional overload separately; peak memory
  below 75% of the 1 GB limit.

Observability:

- [x] Document the metrics contract: an allowlist of names, units, attributes and values.
  Evidence: the [contract](services/glyphs-metrics.md) and
  [metrics_contract.rs](../infra/glyphs/tests/metrics_contract.rs) at `5336d212`, passing in
  `cargo test -p hotkey-glyphs --locked` on Linux x86_64. The test compares names and
  attribute values; units are documented only. It covers the JSON metrics; the OTLP item
  below covers the exported ones.
- [x] Optional OTLP export, off without an endpoint, with tests for privacy, an unavailable
  receiver and shutdown, verified against a compatible receiver. Evidence:
  [export.rs](../infra/glyphs/tests/export.rs) and, in the
  [CI run for `a1c385d3`](https://github.com/hotkeyemail/hotkey/actions/runs/46308234724),
  the Glyphs tests and the [Collector test](../infra/glyphs/collector.sh) passed on
  `ubuntu-24.04` with Rust 1.100.0. The Collector, 0.166.0, got exactly the documented
  instruments and resource attributes, and its test compares neither units nor values;
  export.rs compares units against fake receivers. Both use plain HTTP on one machine.
  **HTTPS delivery is not tested**, a private certificate authority does not work, and
  export is not enabled on any deployment. That run predates a change to how the exporter
  reads the receiver's reply, which the same jobs check on
  [pull request 88](https://github.com/hotkeyemail/hotkey/pull/88).
- [ ] Production metrics are stored somewhere chosen for that purpose. Not chosen. A store
  shared by Hotkey services, off the Glyphs server, was recommended.
- [ ] Alerts cover downtime, error rate, latency, resource pressure and restarts, including
  an uptime check from outside the VPS. Not started; it follows the storage choice. The
  [metrics have gaps](services/glyphs-metrics.md#what-these-metrics-cannot-show) that
  limit some of these alerts.

Release and recovery:

- [x] Document `/v1/{domain}` status codes, headers and image format as a compatibility
  promise. Evidence: the [promise](services/glyphs.md#v1-compatibility-promise) and the
  `v1_` tests in [server.rs](../infra/glyphs/tests/server.rs) at `5336d212`, same command and
  setup, over loopback sockets with fake providers. The `200` and `404` lifetimes after
  partial expiry are covered by the lookup tests. Not checked through Traefik.
- [x] The running version or commit can be identified. Evidence: in the
  [CI run for `3df21e34`](https://github.com/hotkeyemail/hotkey/actions/runs/46264478337), `/metrics` and `glyphs --version` in the Compose
  container named the built commit. Not yet confirmed on the live deployment, where it
  depends on Dokploy keeping `.git` in its build checkout; otherwise it reads `unknown`
  unless `GLYPHS_COMMIT` is set.
- [ ] Write and rehearse rollback, token rotation, outage and abuse procedures. The
  [procedures](services/glyphs-operations.md) are written. _Rehearsal postponed_ beyond what
  that document records.
- [ ] Update the design and this roadmap with the results. Current for the work done
  through 2026-11-29; it stays open until the postponed checks have results.

Desktop experience:

- [ ] Sender logos and the Settings and onboarding toggles are verified natively in dark
  mode and with VoiceOver. _Postponed._

Known limitation: internationalized sender domains are not looked up. The console, live
settings, release flags, a persisted or shared cache, VMC/CMC verification,
Gravatar and relay integration are not required for this release.

### Release preparation

- [ ] Complete keyboard and accessibility checks.
- [ ] Resolve license compatibility and add the application license before public
  source distribution.
- [ ] Document clean-machine setup, local fixture development, known limitations
  and contribution workflow.
- [ ] Determine minimum macOS version, supported hardware, packaging, signing,
  update and rollback approach before public binary distribution.

Exit: first release with documented recovery behavior and measured performance. It
includes generic IMAP/SMTP (slices 1 to 6 of the [IMAP/SMTP plan](engine/imap-provider.md));
Outlook follows. See the [decision](decisions.md#imapsmtp-ships-in-the-first-release--2026-11-24). Gate public distribution on the provider authentication requirements
found in M2.

## M4 — Prove provider independence

Build step 9 of the engine design. The IMAP/SMTP adapter moved into the first release;
see the [plan](engine/imap-provider.md). Deduplication, the tuned cost model and the contract
revision remain here.

- [ ] IMAP/SMTP adapter: authentication, per-folder sync scopes, `UIDVALIDITY`
  handling, CONDSTORE/QRESYNC when available and flag rescans otherwise.
- [ ] Logical-message deduplication across folders and per-location operation
  expansion (`MOVE` or copy, flag and expunge).
- [ ] Notification channels: `NOTIFY`, then `IDLE` plus `STATUS` polling, then
  polling; bounded connections per account.
- [ ] SMTP sending with `APPEND` to Sent unless the server saves sent mail, and
  Sent-folder lookup after ambiguous outcomes.
- [ ] IMAP draft synchronization by append and delete.
- [ ] Revise the adapter contract with what the second adapter teaches; verify
  shared behavior stays free of Gmail identifiers and labels.
- [ ] Decide Outlook.com versus Microsoft 365 scope before implementing Outlook.
- [ ] Add Outlook and repeat offline, reconciliation, sending and authentication tests.
- [ ] Reassess JMAP priority against user demand and maintenance capacity.

Exit: multiple provider implementations pass shared behavior checks plus their
provider-specific cases.

## M5 — Add extensions and subtle local AI

- [ ] Specify a small versioned extension API and enforceable permissions.
- [ ] Support commands and selected-message actions before broader mailbox access.
- [ ] Choose local inference tooling and model artifacts consistent with open-source policy.
- [ ] Add optional writing assistance and organization suggestions with explicit acceptance.
- [ ] Measure resource impact and verify all core workflows with AI disabled.

Exit: optional capabilities do not compromise core responsiveness, privacy or reliability.

## Deferred

- Provider-side search for history not yet downloaded.
- Calendars, shared inboxes, send-later, public extensions and a plugin
  marketplace (per the specification). Reminders are no longer deferred; see above.
- Next desktop platform: chosen from contributor and user demand. A shared Rust
  engine does not by itself prove portable HTML rendering, credential storage,
  accessibility or packaging.

## Interface notes

- Shortcuts follow the [modular shortcut design](shortcut-system.md). Manual
  VoiceOver, real IME and international-layout checks remain before claiming
  keyboard or accessibility release readiness.
- The [onboarding flow](decisions.md#first-run-onboarding-mockup--2026-11-17) is a
  first-run flow with real Gmail sign-in (IMAP and Outlook are listed as not
  available); it has no accessibility or performance measurements yet.
- UI evidence is recorded in [ui-evidence](ui-evidence/README.md).
