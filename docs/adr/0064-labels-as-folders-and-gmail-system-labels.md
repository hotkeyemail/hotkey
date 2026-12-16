# Labels as folders and Gmail system labels

Date: 2026-11-20

> **Partly superseded 2026-11-23** by [Account identity and the account-scoped
> sidebar](0074-account-identity-and-the-account-scoped-sidebar.md). Still true: a
> label is a folder, `/` nests, the bracket rule, parents include their descendants,
> unread counts, the engine kinds and the Gmail adapter's mapping. **Replaced:** hiding and
> showing labels and Settings → Labels (every folder the person made is shown, and the
> page is deleted), categories, Important and Chat as sidebar folders (hidden, with no
> setting), the "Add label" mode of the picker (only Move to folder remains), per-account
> sections, and "user folders never merge" (they are listed per account under All
> Accounts).

Accepted after a design interview. It resolves the sidebar for accounts with many
labels (Superhuman namespaces, Gmail categories, star variants) without hiding
anything from the person. Implemented in the same pull request as this record
(see "Implementation" at the end).

- **A label is a folder.** Every Gmail user label is a folder and `/` nests them.
  Chips for labels are not part of the product; rows show only the star colour.
- **Order and names.** Basic folders (Inbox, Starred, Sent, Drafts, Spam, Trash), then
  the categories, then the user folders. The tree shows leaf names, nested levels start
  collapsed and the expand state is remembered per account. The label picker and the
  palette show full paths (`Clients/Acme/Invoices`) with fuzzy matching, and the palette
  reaches every folder, hidden ones included.
- **A parent includes its descendants**, matching Gmail's `label:a` search. A parent
  with no label of its own is shown virtually and opens the union of its children.
- **Unread counts** appear on the Inbox and on user folders when above zero, and a
  parent counts its descendants. Categories show no count.
- **Hidden labels.** A path segment that starts with `[` and ends with `]`
  (`[Superhuman]/AI/Respond`) is hidden from the sidebar and the label picker. Whole
  segments only, so `Work [old]` stays. `IMPORTANT` and `CHAT` start hidden, and star
  labels are never folders. Hidden labels stay synchronized and reachable through the
  palette. Settings → Labels splits into Folders and Hidden with a show or hide toggle
  per label and "Show all hidden". Overrides are saved per account, keyed by the
  provider's label reference so a rename keeps them, in the Rust-owned preferences.
- **Categories.** Social, Promotions, Updates and Forums use Gmail's tab names and
  order. There is no Personal or Primary entry: the Inbox plays that role and stays the
  full `INBOX` label. A category folder is a filtered Inbox view (the category label
  **and** in the Inbox), so archiving a message removes it from its category. User
  folders remain plain label membership and keep archived mail; do not align the two.
  Defaults: Social is a green people icon, Promotions a blue tag, Updates an orange bell
  and Forums purple chat bubbles, with theme-token colours and icons from the existing
  set in `packages/ui`. Category folders are views only: they are not offered as
  "Move to" or "Add label" targets, which keeps the existing rule that only `Label_`
  labels are written.
- **Stars and colours.** Starred includes the provider's ordinary `STARRED` membership and any returned
  colored-star memberships, without duplicate conversations.
  Colored rows and palette filters are conditional on the provider exposing distinct
  color memberships; Gmail support is unverified and must pass the check below before
  being advertised. Without those memberships, show the ordinary star and offer no
  color filter. Choosing a star colour is a later feature. User labels show their Gmail
  colour on the folder icon, read-only; editing label colours stays open.
- **Move versus add.** "Move to" applies the label and archives from the Inbox; "Add
  label" keeps the message in the Inbox. Both use the label picker.
- **Boundaries.** The Gmail adapter maps `CATEGORY_*` and any returned star labels to
  neutral kinds; it does not infer star colors from the label's background color or
  assume Gmail returns color memberships. The engine carries the kind, path and color. Desktop `lib/`
  owns the icon and colour table, the bracket rule and the tree building as tested pure
  functions. Preferences persist overrides and expand state.
- **Accounts.** Categories merge across Gmail accounts in the grouped layout the way
  Spam does. User folders never merge, because the same name can mean different things
  in two accounts, so they stay in the by-account layout only.
- **Star-color verification gate.** Google's documented
  [system labels](https://developers.google.com/workspace/gmail/api/guides/labels)
  include `STARRED` but establish no source of per-message star color. Before claiming
  Gmail colored rows or filters work, compare `users.labels.list` and
  `users.messages.get` (`format=metadata`, including `labelIds`) for development-account
  messages with different star colors, then repeat both calls after changing a color.
  Check both distinct color membership and whether `STARRED` accompanies it. Record
  only aggregate observations, never mail or identifiers. If neither response differs
  by color, Gmail colored rows and color filters are unavailable: retain ordinary
  Starred, revise the feature scope accordingly and do not invent color labels.
  This live comparison has **not run**; the mappings below are conditional handling
  covered by synthetic fixtures, not evidence Gmail supplies these labels.
- **Delivery.** One pull request, in commits: this record, the engine and Gmail
  adapter, the desktop IPC and preferences, the folder tree and the other screens.

## Implementation

- **Engine.** `mailboxes` gains `kind` (NULL for a plain label; `category:<name>`,
  `star:<color>`, `important`, `chat`) and `color` (migration 0019, filled by the next
  mailbox synchronization). The label path is the label's name: providers write it with
  `/`, so the engine carries no separate path. A label lists itself and the labels whose
  names start with `name/` (matched ignoring case, so `a` does not list `ab`); a
  category lists the mailboxes' members that are also in the Inbox. Both go through one
  query that takes a set of member mailboxes (`json_each`) and an optional second
  mailbox the message must also be in. `Engine::folder_conversation_page` lists a path
  with no label of its own, and `ConversationScope::UnifiedCategory` merges a category
  across accounts. Kinds are provider bookkeeping, so they count with the role mailboxes:
  adding or moving to one is refused (`OrganizeUnavailable`).
- **Gmail adapter.** `CATEGORY_*` map to categories, `IMPORTANT` and `CHAT` to their
  kinds and the superstar labels to a star color. The glyph variants (`RED_BANG`,
  `BLUE_INFO`, `GREEN_CHECK`, …) take their color's star, because the interface has one
  star shape, if Gmail returns those memberships (not yet verified).
  [labels.list](https://developers.google.com/workspace/gmail/api/reference/rest/v1/users.labels/list)
  omits colors, so each user label is read with `users.labels.get`, sequentially through
  the existing account budget (one additional read and quota unit per user label per
  mailbox refresh). Failure aborts the snapshot rather than replacing colors with
  missing values. A label's `backgroundColor` is its folder color, independent of star
  color; Rust keeps it only when it is `#rrggbb`.
- **Desktop.** `lib/folders` holds the bracket rule, the visibility defaults, tree
  building, search, star colors and the category tab names as tested pure functions;
  the icon and color table is `components/sidebar/folder-icons.tsx` with `--folder-*`
  and `--star-*` tokens in `style.css`. Preferences gain `labelVisibility` (keyed by
  account and mailbox ID, which the engine keeps per provider label, so a rename keeps
  the choice) and `expandedFolders` (by path), each set by its own command so a stale
  Settings save cannot undo them. A folder with no label of its own is addressed by the
  `folder` search parameter; a merged category by `category`.
- **Differences from the interview.** A parent's unread count sums the per-label counts
  of the folders below it, so a conversation labelled in two sibling folders counts
  in both, as it already did in each label's own count. The palette finds a folder by
  typing its path (or "Starred: Red"); it has no `star:red` operator syntax. "Move to" is
  a mode of the label picker, not a new shortcut: the shortcut schema is Rust-owned and a
  command needs a binding decision of its own. A row shows a star when the message
  carries a colored star even if the provider did not also mark it starred.
- **Icons.** Social, Promotions, Updates and Forums use original users, tag, bell and
  messages icons (`packages/ui`), authored for Hotkey so no vendored source was added.
- **Performance.** The 100,000-message storage gate (`measure_mixed_load`, release)
  measured the conversation page at p50 75.7 ms against 69.3 ms in the earlier
  measurement; the unread-count query, which this change did not touch, moved from 64.5
  to 74.3 ms in the same run, so the difference is machine noise at the median. Builds
  were running beside it, so its tail (p95 859 ms) says nothing and the run must be
  repeated on an idle machine before a production performance claim.
- **Not done.** Editing label colors; the live star-color API comparison above; and
  manual keyboard, VoiceOver and live Gmail checks of the folder tree, Hidden list,
  picker and palette. A returned color-only membership is included in Starred even
  without `STARRED`; this is covered by synthetic fixtures, not live Gmail evidence.


## Folder review corrections — 2026-11-21

Migration 0020 marks existing role-less, NULL-kind mailboxes as unclassified. They
remain readable but cannot be add/move targets until the next successful mailbox sync
classifies them. This temporarily includes ordinary labels: the engine must not guess
provider meaning from identifiers, and the adapter clears the marker for real labels.
Virtual folders no longer also highlight Inbox.

Preferences use a separate byte bound derived from their collection caps, including
JSON escaping, so every validated folder collection can be saved; shortcut files retain
their 64 KiB limit. Unstarring clears ordinary and colored-star memberships in one
undoable operation and queues both removals for the provider. A color-only membership
counts as starred in message state. Reader and row visuals agree. Starred unread
counts use the same union, counting each conversation once even across messages in
different star mailboxes. While history is incomplete, an ordinary provider Starred
count cannot replace this union count; it uses local coverage like the Starred list.
The colored-star unread union has no new 100,000-message performance measurement. Label visibility
changes move focus to the account heading before the optimistic update removes a row.
Unknown stored mailbox kinds use the decoded label fallback for descendant selection.
Successful folder search scores remain nonnegative even near the maximum path length.
