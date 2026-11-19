# Desktop UI wiring plan

Audit of 2026-11-19, after build steps 6 and 7 (Gmail actions, sending, drafts).
It lists what in `apps/desktop` is still mockup, hardcoded, or not backed by the
engine, which engine capabilities have no interface, and the order to fix both.
Items marked *unverified* were read statically and not run. Nothing here was
checked manually (keyboard, VoiceOver, IME, a live Gmail account).

Already wired and therefore not listed: sign-in and accounts, the Inbox and any
mailbox with keyset paging, organizing with undo, real stars, label picker, send
with undo and outgoing states, replies and forwards from the engine, durable
drafts with autosave and the Drafts view.

## Mock, hardcoded or placeholder UI

| Item | Where | Replace with |
|---|---|---|
| "Reading view" label | `components/inbox/reader.tsx` (toolbar) | Delete |
| Fake inline-reply box with a literal "Y" avatar | `reader.tsx` | A real reply affordance, or remove |
| Empty reader copy ("A little room to think", "Your mail stays yours") | `reader.tsx` | A real empty state (account and sync state) |
| Version literal `v0.0.0` in three places | `app-shell.tsx`, `settings/about.tsx`, `tauri.conf.json` | Read once from Tauri |
| Marketing taglines and "Local preferences" pills | `settings/index.tsx`, `settings/sections.ts` | Plain descriptions |
| Notifications ("Not connected") and Launch at login ("Coming soon") | `settings/general.tsx` | Remove, or build (needs plugin approvals) |
| Theme, density, motion, sender-icon and dev toggles are React state that resets on launch | `ui-preferences.tsx`, `settings/*` | A Rust-owned preference store, like `shortcut_config.rs` |
| Duplicate Compact and Animations toggles; static "Typeface" tag | `settings/general.tsx`, `settings/appearance.tsx` | Keep one; drop the tag |
| Privacy page says "This demo uses synthetic messages"; "Safe defaults" rows are literals; "future work" credentials text is stale | `settings/privacy.tsx` | Derive from real state; rewrite |
| About and onboarding copy saying sync, drafts and sending are still ahead | `settings/about.tsx`, `onboarding/account.tsx` | Rewrite from actual state |
| "Check for updates" no-op | `lib/shortcuts/core.ts`, `shortcuts/provider.tsx` | Remove until an updater exists |
| Sender stored as "Name · address" and split in the frontend; sender-icon lookup guesses `<first word>.com` and sends it to Google | `mime/parse.rs`, `inbox/presentation.ts`, `lib/sender-icon.ts` | Structured sender (name, address) on the engine message and IPC |
| Spam uses the Trash icon and is not a navigation entry | `sidebar-mailboxes.tsx`, `lib/mailboxes` | A Spam entry (moving to Spam needs `Folder::Spam` in the engine) |
| Developer surfaces visible in release builds | `settings/labs.tsx`, `sync-inspector.tsx`, `developer-tools.tsx` | Gate to debug builds |

## Real but incomplete

1. **"Search" and the Unread tab filter only the loaded page** (`inbox/mailbox.tsx`,
   `inbox/index.tsx`). `Engine::search` (FTS5, coverage-aware) has no IPC or UI.
2. **List rows carry whole bodies** (`commands.rs`); there is no snippet field and
   no single-message command (`Engine::message` is not exposed).
3. **Sync visibility (done, 2026-11-19):** sidebar status, check-now, pause/resume,
   first-download panel and a `syncNow` command and shortcut. Still open: the search
   incomplete-coverage warning (needs the search UI) and the roadmap's "active channel",
   which has no engine concept yet. Last-sync time is not persisted across launches.
4. **Account removal (done, 2026-11-19):** Remove and Disconnect confirm, disclosing
   `Engine::unsent_work` counts, with an acknowledgement and revocation result.
5. **Stuck work indicator (done, 2026-11-19):** a persistent sidebar indicator counts
   refused organizing changes and refused or uncertain sends and opens Mail changes.
6. **Reader:** plain text only; no recipients, attachments or conversation view;
   an incomplete body shows "Waiting to download…" with no retry or on-demand
   fetch; opening a message does not mark it read (*intent unverified*).
7. **Per-account only:** no unified inbox, unread counts or default account.
8. **Keyboard catalog gaps:** no commands for search, go-to-mailbox, labels,
   switching accounts, sync, spam, or navigating the drafts list.
9. **Undo state for organizing (done, 2026-11-19):** held in the query cache, so it
   survives inbox remounts; Rust's durable receipt stays the source of truth.
10. **Preferences the UI cannot reach:** the undo window (UI always passes the
    default), poll interval, uncertain re-check interval, draft push delay.
11. **Loading and errors (partly done, 2026-11-19):** an account whose store failed
    to open shows an inline "mailbox unavailable" state. Other failed page reads still
    use the route error screen.
12. **Composer:** no sending-account choice (it uses the viewed account); an edit
    made in the last 600 ms before quitting can be lost (no flush on quit).
13. **Accessibility (static reading):** unread dot has no text; `role="option"` on
    buttons with block content; active settings section marked by class only;
    reasons for disabled reader buttons live only in `title`; whether the dialog
    fires `onClose` twice is *unverified*.
14. **Account-status watcher cleanup (fixed, 2026-11-19):** the leak was real; the
    command now returns a listener ID and the layout stops it with
    `unwatch_account_status`.

## Engine capabilities without UI or IPC

Search and rebuild, single-message read, structured sender, recipients on messages,
sync detail and control, `unsent_work`, label create/rename/delete (also missing in
the provider contract), attachments, sanitized HTML and remote-content controls,
unread counts, thread queries, cross-account queries, permanent delete, Spam move.

## Dead code and stale docs

- CSS with no references in `style.css`: `.tiny-status`, `.workspace-note`,
  `.message-category`, `.category-dot`, `.large-monogram`, `.dialog-symbol`,
  `.provider-choice`, `.provider-monogram`, `.privacy-note`, `.skeleton-list`,
  `.skeleton-row`, `.loading-caption`, `.reply-preview kbd`, a duplicated
  `.your-avatar`.
- Unused `packages/ui` exports: `Text`/`textVariants`, `SidebarGroupContent`,
  several `Select*` parts, `buttonVariants`, `spinnerVariants`, `@hotkey/ui/lib`,
  and the Bell and Laptop icons once the placeholders go.
- `credentials_rejected` (`accounts/lifecycle.rs`) is `expect(dead_code)` outside
  tests; test-only exports `clearIconCache`, `resetOnboarding`.
- `examples/storage_probe` and its SQL in `sqlx-prepare.sh`: keep or archive (the
  gate has passed).
- Stale statements: `apps/desktop/README.md` (provider cards are mockups),
  `docs/roadmap.md` (simulated sign-in; "active channel"),
  `docs/code-organization-plan.md` state table.

## Ordered work

**P0 — blocks daily dogfooding of Gmail**

1. Search: IPC for `Engine::search` with coverage, a real search route and UI,
   replacing the page filters and the page-local Unread tab. (L)
2. Persist UI preferences in Rust. (M)
3. Sync visibility and control: per-account sync now, pause/resume, coverage and
   progress snapshot, first-sync banner, search-coverage warning, a command and
   palette entry. (M)
4. Persistent indicator for failed organizing operations and failed or uncertain
   sends. (S–M)
5. Account removal with the `unsent_work` disclosure, and confirmation for
   Disconnect. (M)
6. Structured sender, a snippet field and a single-message read; stop sending
   whole bodies in list rows. (M)
7. Remove the stale and fake copy listed above. (S)
8. Run the live Gmail tests and a full read, compose, send, organize pass by hand,
   and record limitations before inviting testers. (M, no code)

**P1 — needed for the M2 exit**

9. Conversation view. (L)
10. Attachments: engine storage and fetch, IPC, reader and composer. (L)
11. HTML rendering with sanitization and remote-content controls (dependency
    approval needed). (L)
12. Unified and per-account views, unread counts, default account. (L)
13. Keyboard commands (go to mailbox, switch account, labels, sync, spam, drafts
    list) and the static accessibility fixes. (M)
14. Spam: navigation entry and a move to Spam. (M)
15. Recipients and on-demand body fetch in the reader. (M)
16. Expose the undo window and sync intervals as preferences; flush the composer
    on quit; a sending-account choice. (S–M)
17. Delete the dead code and fix the stale docs above. (S)
18. Label management in the engine, provider and UI. (M)

**P2 — later**

19. Notifications, launch at login and an updater (plugin approvals).
20. Gate developer surfaces to debug builds.
21. Sender-icon relay (M3).
22. IMAP and Outlook onboarding (M4).
23. Decide whether to keep `storage_probe`.
