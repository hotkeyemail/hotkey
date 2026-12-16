# Folders, labels and conversations

Date: 2026-11-23

Status: accepted

## Context

Gmail allows a message to carry several labels, while other providers place a message in one folder. Hotkey needs a common navigation and organizing model that respects both providers' membership rules. It also needs to make it clear which account owns a conversation or folder when several accounts are connected.

## Decision

- The interface and engine use folders. The Gmail adapter maps user labels to folders and system memberships to neutral kinds. A slash in a label name creates nesting. A parent includes mail in its descendants and can exist as a view of its children alone. User folders keep archived mail that still carries the label.
- Gmail categories are read-only views of mail with both the category and Inbox memberships. Archiving takes a message out of its category. Categories, Important, Chat, colored-star memberships, and All Mail are omitted from the sidebar. A whole bracketed path segment hides a label and its subtree from the sidebar and folder picker. Bracketed labels still sync and are reachable from the palette.
- The sidebar shows the selected account or All Accounts. All Accounts merges Inbox and the other standard folder roles, shows each account's user folders in its own group, and opens Drafts for the last viewed account. The scope is saved on the machine and falls back to All Accounts if its account is removed. Actions and replies use the conversation's account.
- A mailbox lists one row per conversation, represented by its newest message in that mailbox. The reader shows the whole conversation. Unread counts count conversations with unread mail, and parent folder counts include descendants, summed per label. Thread moves and mark-read apply to every message. Mark-unread and starring apply to the newest message. Undo uses individual message operations with best-effort rollback if applying a thread action fails partway through.
- Spam is a standard folder. Moving mail to Inbox also marks it as not spam. Move to folder clears Inbox, Spam, and Trash memberships while preserving other labels on label providers. On single-folder providers it replaces the previous folder.
- Creating, renaming, and deleting folders require an online provider call. Local state follows provider approval, so naming and capability errors can be reported immediately. Renaming a parent renames its descendants. Deleting a folder preserves its mail by removing the label or moving the mail to Archive. On single-folder providers, deletion requires an Archive destination.

## Consequences

A conversation in two descendant folders can contribute twice to their parent's unread count. One Undo action can submit several reversals, each with its own outcome.

Open: Whether Gmail exposes distinct colored-star memberships. Hotkey can use them only when the provider supplies them.
