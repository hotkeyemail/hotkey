# Account identity and the account-scoped sidebar

Date: 2026-11-23

Accepted after a long design interview with the user. It replaces the two sidebar layouts
and the Labels page. Implemented in one pull request, in small commits.

**Account identity**

- Each account has a **name, a color and an icon**, set after it connects and editable later.
  They live in the shared application database (`accounts` table, migration `0002`:
  `name`, `color`, `icon`, `position`, `connected_at`), not in the dotfiles. **This departs
  from "the `dotfiles` crate owns user-editable config"**: the identity belongs to the
  account's lifetime, disappears with its row and is never reused with its ID. Names are
  unique ignoring ASCII case, 1–40 characters, no control characters.
- Rust owns the closed sets: ten swatches and the provider logo plus 24 icons, stored as
  keys. The interface maps them to `--account-*` tokens and vendored Remix Icon SVGs. No
  emoji and no free color picker.
- **Defaults** are written in the same step that creates the account: the first account is
  "Personal", the second "Work", then "Account N", skipping names taken; the color is the
  provider's (Google red, Microsoft blue, IMAP green) or the next free swatch, never guessed
  from the email domain; the icon is the provider's. Existing accounts were backfilled by the
  migration the same way, without replaying the dialog.
- **The dialog is enforced** after a new connection (onboarding and Settings): prefilled, it
  can be accepted with Continue and cannot be dismissed otherwise. Reconnecting an account
  that exists does not show it. Settings reuses the editor, with Cancel. The icon is chosen in
  a grid during connection setup. For existing accounts, the Settings icon tile
  opens the command palette at icon selection for that account. The palette presents searchable
  grids of icons and colors in sequence. Choosing the color applies both.
- **Order** is the person's, stored as `position`, edited by drag and drop in Settings with a
  dependency-free sortable (grip handle, pointer drag, and Space, arrows, Space, Escape from
  the keyboard with announcements). It drives the selector, the status list and the account
  shortcuts. New accounts go last.

**Sidebar**

- Top to bottom: Compose, the account selector (**All Accounts** or one account, hidden with
  a single account) as a dropdown menu as wide as Compose and right under it (the shadcn
  `dropdown-menu`, added with the pinned CLI), seven fixed rows (Inbox, Starred, Drafts, Sent, Archive, Spam, Trash),
  and below them the **folders the person made** (excluding paths with bracketed provider/tool segments; no divider line), with a ghost `folder-add`
  button.
  Provider bookkeeping (Gmail categories, Important, Chat, colored stars, All Mail) and names
  with a bracketed segment are not listed, and there is no setting to show them yet.
- The scope is saved in the machine state (`lastViewedAccountId`; `null` is All) and restored
  on launch. A removed account falls back to All. Viewing another account's folder never
  changes the scope. Under All Accounts the Inbox is the merged Inbox, role rows merge their
  role across accounts with summed counts, and Drafts open the account viewed last (drafts
  are per account).
- **Folder rows.** Every folder is `folder-2-fill` (`folder-open-fill` while open), in the
  label's own color, else the account's. Under All Accounts every account's folders are
  listed, grouped by account in the person's order, and a tooltip names the account. Rows carry
  no badges, only the unread count. Clicking the
  icon toggles, the name navigates, arrow keys expand and collapse, children animate. A folder
  is one row: the icon, name and count are inside the same button. Showing a folder inside
  others opens the ones above it once; after that they open and close only by hand. The list
  scrolls on its own and fades into the status line. The Commands button is gone from the
  sidebar: the palette is opened with its shortcut.
- **Status line.** One gray line above the build label, shown for one account too, with a
  quiet dot. A single account reads in its own words ("Up to date", "Syncing"); several are
  counted, most urgent first: "N need attention" (red text), "N syncing" (pulses), "N offline",
  "N connected". A disconnected account never warns. Each account's own state is in Settings →
  Accounts; `lib/account-standing` supplies the same words to both. The hover list of accounts
  was removed.
- **List heading.** The mailbox icon slides in on hover; with the sidebar closed it stays, and
  under one of several accounts the heading reads `(account) Personal / (icon) Inbox` with the
  account opening the same selector.
- **Shortcuts.** `showAccount1` … `showAccount9` (Option or Alt plus the digit) and
  `showAllAccounts` (Option or Alt plus 0) join the Rust-owned schema, read from the physical
  digit key because the layout types a symbol. This relaxes the earlier rule that all Option
  combinations are left to text input; only these bindings, which never resolve in a text
  field, are allowed. Go-to commands follow the scope. The palette names each account.

**Folders, one concept on every provider**

- The interface and engine say **folder**; "label" stays inside the Gmail adapter. The provider
  trait is `create_folder`, `rename_folder`, `delete_folder`, `supports_folder_management`;
  the IPC commands are `create_folder`, `rename_folder`, `delete_folder`. A folder provider
  (one folder per message) manages folders like a label provider.
- **Move to folder** (`moveToFolder`, `V`) replaces the label picker's Add and Move modes: it
  is `Change::MoveToMailbox`, which leaves the Inbox, Spam and Trash and keeps other labels on
  a label provider, and replaces the folder on a folder provider. `L` is retired.
- **Deleting never deletes mail.** A label is taken off its messages; on a folder provider the
  adapter moves the messages to the Archive, local membership follows once the provider
  agrees, and the delete is refused (`FolderRejected`) when there is no Archive. Subfolders
  are deleted deepest first; renaming a folder renames the folders inside it.
- **Missing roles on a folder provider** (an IMAP server with no Archive) are resolved by the
  adapter in this order: the declared special-use flag, a well-known name, and otherwise the
  mailbox is created on first need after a one-time confirmation per account; a refusal fails
  visibly and puts the account in "needs attention". No IMAP adapter exists yet, so this is
  contract and not code; the fake provider covers a server without an Archive.
- Creating, renaming and deleting stay synchronous provider calls (no offline queue); the
  controls are disabled with a reason for an account that is offline, disconnected or needs to
  reconnect. Folder actions are in the sidebar: a ghost button creates, and a **native** menu
  (Tauri's menu API, so the system draws it) offers New subfolder, Rename and Delete on
  right-click, the menu key or a hover button. Creating, a subfolder and renaming share one
  name dialog (with an account field under All Accounts), not an inline field.

**Settings → Accounts**

- Add account (`user-add`); per row the grip, a small square with the icon in its color (a
  button that opens the palette's icon step for that account, followed by its color step), the
  name (edited in place with the shadcn.io `Editable`), the address, a short status line,
  Connect, Reconnect or Disconnect, a
  danger-variant Remove (`user-unfollow`) and a chevron that points left and turns down when
  open. The chevron opens only the provider, first connection time and the counts of mail
  received, sent and caught as spam by the provider's filter, from the new local `account_stats`
  query. What Hotkey has sent to the provider (undo, retry, discard) moved to its own
  **Settings → Mail changes** section; the sidebar's attention link and the send notice open it. The counts are of mail on the device, so they read "so far" until the
  history has arrived. Removal is blocked while a send is uncertain.

**Dependencies and attribution.** Twenty-nine Remix Icon v4.6.0 SVGs (an approved source) were
vendored with their hashes in `packages/ui/THIRD_PARTY.md`, and the shadcn `dropdown-menu` and
`popover` were added with the pinned CLI. At the user's explicit request two components from
shadcn.io (MIT; a free account token is needed to download them) were vendored, which added
the exact dependencies `@ark-ui/react` 5.40.1 (Editable) and `tailwind-variants` 4.0.2
(Status), see [dependency approvals](../dependencies.md). Menus and popovers fade in with
one small keyframe in `packages/ui`.

**Not done.** Emoji, free colors, editing a label's color, showing provider labels again,
account reordering by the palette, a merged Drafts list, an IMAP adapter, native keyboard,
VoiceOver and live Gmail checks of the new surfaces, and the native menu's behavior in a
release build.
