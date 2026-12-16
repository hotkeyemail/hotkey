# Sidebar layouts and account sync icons

Date: 2026-11-20

> **Superseded 2026-11-23** by [Account identity and the account-scoped
> sidebar](0074-account-identity-and-the-account-scoped-sidebar.md). The two
> layouts, folded account sections, `sidebarLayout`, `collapsedAccounts`, the per-account
> sync icon and the quiet account list are gone. What remains true: the look (muted
> Settings icon, translucent sidebar tint) and the Tooltip and Collapsible primitives.

The sidebar had two layouts, chosen in Settings → Appearance and stored by Rust in
`preferences.json` (`sidebarLayout`, default `accounts`). **This supersedes the
earlier "unified is the default for multiple accounts".**

- **By account (default).** One foldable section per account: a header with the
  account's sync icon and address, and inside it that account's Inbox, role folders,
  Drafts and labels or folders, with per-account unread counts. Sections start
  unfolded. The folded accounts are saved in `collapsedAccounts` through their own
  command (`set_account_collapsed`), like the last viewed account, so a stale
  settings save cannot undo them; at most 64 are remembered and only a known account
  can be folded. A muted "Add account" row follows the sections. There is no "All
  inboxes" entry; leaving the grouped layout while a merged view is open returns to the
  viewed account's Inbox.
- **Grouped.** Inbox, Starred, Sent, Archive, Spam and Trash each merge their role
  across accounts (`ConversationScope::UnifiedRole`, with unread counts where the
  per-account sidebar shows them). Only roles some account has are listed. Drafts is
  one entry that opens the viewed account's drafts, labelled with its address, because
  drafts are per-account records; a merged drafts list can follow. Labels and folders
  are shown only in the by-account layout (Gmail label management comes later), and
  search stays per account, so a merged view disables it with the existing note. With
  more than one account, rows and the reader name their account. A quiet list of the
  accounts and their sync state sits at the bottom, informational only.
- **Sync icon.** The standalone "Accounts" section and the footer sync block are gone.
  An account's icon is its Google mark at rest, a spinner while it syncs (including the
  first download), a cloud with a line through it when offline or signed out, and an
  error mark when it needs attention. A tooltip gives the fuller sentence (activity,
  first-download progress, time of the last pass); assistive technology reads a short
  summary that does not change as the last pass ages. "Check for new mail" was already a
  command; "Pause or resume downloading" is now one too (`toggleDownloads`, unbound),
  and the first-download panel's text lives in the tooltip.
- **Look.** Settings is a small, muted icon at the bottom, full contrast on hover or
  focus. The sidebar tint drops to about 38% (light) and 30% (dark) of the panel colour
  and the web blur is gone, so the native window material shows through; reduced
  transparency still paints it solid.
- **Primitives.** Tooltip and Collapsible come from the pinned shadcn 4.23.0 CLI as
  Base Lyra registry snapshots (see
  [dependency approvals](../dependency-records.md#shadcn-tooltip-and-collapsible--2026-11-20)).
