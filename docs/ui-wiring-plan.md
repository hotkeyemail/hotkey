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
| Version literal `v0.0.0` in three places | `app-shell.tsx`, `settings/about.tsx`, `tauri.conf.json` | Read once from Tauri |
| Marketing taglines and "Local preferences" pills | `settings/index.tsx`, `settings/sections.ts` | Plain descriptions |
| Notifications ("Not connected") and Launch at login ("Coming soon") | `settings/general.tsx` | Remove, or build (needs plugin approvals) |
| Theme, density, motion and dev toggles are React state that resets on launch | `ui-preferences.tsx`, `settings/*` | A Rust-owned preference store, like `shortcut_config.rs` |
| Duplicate Compact and Animations toggles; static "Typeface" tag | `settings/general.tsx`, `settings/appearance.tsx` | Keep one; drop the tag |
| Privacy page says "This demo uses synthetic messages"; "Safe defaults" rows are literals; "future work" credentials text is stale | `settings/privacy.tsx` | Derive from real state; rewrite |
| About and onboarding copy saying sync, drafts and sending are still ahead | `settings/about.tsx`, `onboarding/account.tsx` | Rewrite from actual state |
| "Check for updates" no-op | `lib/shortcuts/core.ts`, `shortcuts/provider.tsx` | Remove until an updater exists |
| Spam uses the Trash icon and is not a navigation entry | `sidebar-mailboxes.tsx`, `lib/mailboxes` | A Spam entry (moving to Spam needs `Folder::Spam` in the engine) |
| Developer surfaces visible in release builds | `settings/labs.tsx`, `sync-inspector.tsx`, `developer-tools.tsx` | Gate to debug builds |

## Real but incomplete

1. ~~**"Search" and the Unread tab filter only the loaded page.**~~ Done: see
   "Search in the desktop" in `decisions.md`.
3. **Sync visibility (done, 2026-11-19):** sidebar status, check-now, pause/resume,
   first-download panel and a `syncNow` command and shortcut (the search coverage
   warning arrived with search). Still open: the roadmap's "active channel", which has
   no engine concept yet. Last-sync time is not persisted across launches.
4. **Account removal (done, 2026-11-19):** Remove and Disconnect confirm, disclosing
   `Engine::unsent_work` counts, with an acknowledgement and revocation result.
5. **Stuck work indicator (done, 2026-11-19):** a persistent sidebar indicator counts
   refused organizing changes and refused or uncertain sends and opens Mail changes.
6. **Reader:** plain text only; no attachments or conversation view. Recipients
   are empty for messages stored before they were kept, until their body is
   downloaded again.
7. **Per-account only:** no unified inbox, unread counts or default account.
8. **Keyboard catalog gaps (mostly done, 2026-11-19):** go-to Starred, Sent, Drafts and
   Trash, switch account, the label picker and drafts-list navigation exist (sync came
   earlier). Still open: a Spam go-to, with the Spam work.
9. **Undo state for organizing (done, 2026-11-19):** held in the query cache, so it
   survives inbox remounts; Rust's durable receipt stays the source of truth.
10. **Preferences the UI cannot reach:** the undo window (UI always passes the
    default), poll interval, uncertain re-check interval, draft push delay.
11. **Loading and errors (partly done, 2026-11-19):** an account whose store failed
    to open shows an inline "mailbox unavailable" state. Other failed page reads still
    use the route error screen.
12. **Composer (done, 2026-11-19):** a new message can choose its sending account, and
    the last edits are saved when the window closes or the app quits (a live quit was not
    exercised by hand).
13. **Accessibility (static reading, done 2026-11-19):** the message list, unread text and
    the reasons for disabled reader buttons were fixed with the reader work; the active
    settings section and sidebar entry now set `aria-current`, and the dialog no longer
    forwards the native `close` event (it could only report a close twice). None of it
    is checked with VoiceOver.
14. **Account-status watcher cleanup (fixed, 2026-11-19):** the leak was real; the
    command now returns a listener ID and the layout stops it with
    `unwatch_account_status`.

## Engine capabilities without UI or IPC

Search index rebuild (command exists, no UI),
sync detail and control, `unsent_work`, label create/rename/delete (also missing in
the provider contract), attachments, sanitized HTML and remote-content controls,
unread counts, thread queries, cross-account queries, permanent delete, Spam move.

## Dead code and stale docs

Done on 2026-11-19 (see "Composer flush and sender, keyboard navigation, cleanup" in
`decisions.md`): the unused CSS rules, the unused `packages/ui` exports and icons, the
`examples/storage_probe` example with its SQL and `.sqlx` entries (removed, not
archived), and the stale statements in `apps/desktop/README.md`, `docs/roadmap.md`, the
organization plan state table and the onboarding copy. `clearIconCache` was already
gone and `resetOnboarding` is used by tests. `credentials_rejected` keeps its
`expect(dead_code)` outside tests: nothing calls it until sync surfaces a provider
authorization failure.

## Ordered work

**P0 — blocks daily dogfooding of Gmail**

1. ~~Search: IPC for `Engine::search` with coverage, a real search route and UI,
   replacing the page filters and the page-local Unread tab.~~ Done. (L)
2. Persist UI preferences in Rust. (M)
3. Sync visibility and control: per-account sync now, pause/resume, coverage and
   progress snapshot, first-sync banner, search-coverage warning, a command and
   palette entry. (M)
4. Persistent indicator for failed organizing operations and failed or uncertain
   sends. (S–M)
5. Account removal with the `unsent_work` disclosure, and confirmation for
   Disconnect. (M)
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
16. Expose the undo window and sync intervals as preferences; flush the composer
    on quit; a sending-account choice. (S–M)
17. Delete the dead code and fix the stale docs above. (S)
18. Label management in the engine, provider and UI. (M)

**P2 — later**

19. Notifications, launch at login and an updater (plugin approvals).
20. Gate developer surfaces to debug builds.
21. Decide whether sender icons return (relay or BIMI, M3).
22. IMAP and Outlook onboarding (M4).
23. Decide whether to keep `storage_probe`.

## Progress

- 2026-11-19: items 2, 7 (settings and copy part), 16 (undo window and sync intervals)
  and 20 (debug-only developer surfaces) are done; see "Rust-owned preferences and
  honest Settings" in `decisions.md`. Still open from item 16: flush the composer on
  quit and a sending-account choice.
- 2026-11-19 (second pass): items 12, 13 (accessibility), 16 (composer flush and sending
  account), 17 and 23 are done, and item 13's keyboard part except a Spam go-to; see the
  same decision record. A sweep of `apps/desktop/src` for mock, placeholder and
  hard-coded copy found only the About text, the onboarding "connected" copy and the
  Viewed account description, now corrected. Still open here: items 6 to 12, 14, 18 to 22
  (other branches), and the manual passes in item 8.
