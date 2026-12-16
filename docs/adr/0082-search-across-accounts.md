# Search across accounts

Date: 2026-11-24

Accepted. This supersedes "search stays per account" in
[the unified Inbox decision](0048-conversations-unread-counts-and-the-unified-inbox.md)
and in the grouped sidebar decision, which disabled the search box in merged views.

- **Scope follows the view.** Under All Accounts, and in any merged role or category, the
  search box searches every readable account; a view that names an account searches
  only that account, as before. Results still cover the whole account, never one mailbox.
- **IPC:** `search_all_mail(query, limit 1-99, unreadOnly, after)` wraps
  `Engine::search_unified` with the same validation as `search_mail`: queries over 256
  characters, limits outside 1-99 and malformed cursors fail with `invalidSearch`, and
  query text is never logged. Each hit carries its account. The cursor is
  `<arrival>.<account>.<message>`. `coverage` lists each searched account, and `complete`
  is true only when all of them are fully downloaded.
- **Same syntax as one account.** `search_unified` now reads `from:`, `to:`,
  `has:attachment`, `after:`, `before:` and `in:` words and returns one hit per
  conversation, through the parser `search_page` uses. An `in:` name is looked up in each
  account, and an account without that mailbox has no matches.
- **Coverage warning.** The warning names the accounts that are missing mail, each with
  its reason, instead of one account-wide sentence.
- **Caching.** Results sit under the shared unified key, so any account's change event
  refreshes them.
- **Not done:** manual keyboard, VoiceOver and live Gmail checks of this search.
