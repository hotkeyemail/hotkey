# Spam and label management

Date: 2026-11-19

Wiring plan items 14 and 18.

- **Spam is a folder.** `Folder::Spam` joins Inbox, Archive and Trash. The derived folder
  order is Trash, then Spam, then Inbox, then Archive. On label providers, moving to Spam
  removes the Inbox and Trash labels and adds the Spam label; other labels and stars stay.
  Inbox, Archive and Trash all leave Spam, so there is no separate "not spam" change:
  moving to the Inbox is not-spam, and undo restores the exact previous mailboxes like
  any move. Folder providers replace the single folder. An account without a Spam mailbox
  can still archive, trash and restore; only moving to Spam is refused
  (`OrganizeUnavailable`). Gmail needed no new calls: `SPAM` goes through `messages.modify`.
- **One command, two meanings.** The shortcut command `spam` (`!` in the Superhuman and
  Gmail presets, unbound in Outlook) reports the selected message, or marks it not spam
  when it is already in Spam. The reader button and its label follow the same rule. The
  sidebar shows Spam as a navigation entry with its own icon (no longer the Trash icon).
- **Label management is online, not queued.** `Engine::create_label`, `rename_label` and
  `delete_label` ask the provider first and change local state only after it agrees, so a
  failure changes nothing and a retry is safe. Names come from the person and the provider
  may refuse them, which a queued change could not report back. The provider contract
  gains `supports_label_management` (default false) and `create_label`, `rename_label` and
  `delete_label`; the engine also requires the account's multi-membership capability, so
  folder accounts are refused with `OrganizeUnavailable`. It uses the running sync
  worker's provider, so a stopped worker (signed out) gives `ProviderUnavailable`.
- **Only real labels change.** The store finds the provider reference only for a mailbox
  without a role, so Inbox, Spam, Starred and the rest cannot be renamed or deleted. Gmail
  additionally accepts only `Label_` IDs, which keeps system labels such as
  `CATEGORY_PROMOTIONS` out of reach and bounds what reaches a URL.
- **Names:** trimmed, 1 to 225 characters, no control characters, and unique ignoring case
  among the account's labels (checked locally before asking the provider). Violations and
  provider refusals (a 400 or 409) are `LabelRejected`; network, auth or throttling
  failures are `ProviderUnavailable` (`providerUnreachable` over IPC, so it cannot collide
  with the account error of a similar name).
- **Deleting keeps mail.** The dialog states that messages are kept and only lose the
  label, and that Gmail removes the label for other devices too. Locally, the label's
  memberships and any queued changes that mention it are dropped in one transaction.
- **UI:** the label picker has a "Create and apply" field, so a new label is made and put
  on the open message in one step; it opens even for an account with no labels. Settings
  has a Labels section per account: create, rename in place and delete with confirmation.
- Not done: a label deleted in another client is not removed locally (synchronization
  only adds and updates mailboxes, matching on the provider reference), so it lingers
  until the account is re-added; a rename elsewhere does update on the next sync. Nested
  Gmail labels (`a/b`) are plain names and label colors are not managed. The new
  commands are listed in `build.rs` and the capability. No manual keyboard, VoiceOver or
  live Gmail checks were run.
