# Rich-text composer in the mail workspace

Date: 2026-11-26

Status: accepted

## Context

The composer needs to keep formatting visible while people write new messages, replies, and forwards. A single rich-text editing surface replaces Markdown source with a separate preview so people can edit the formatted body directly.

## Decision

- Use a workspace pane. New and reopened drafts, including messages restored by Undo Send, open beside the Drafts list. A new message started from another screen returns there after closing, sending, or discarding unless the person selects a different draft. Replies and forwards temporarily take the message list’s place and keep the original visible in the reader. Defer organizing that conversation until composition closes.
- Preserve native editing and rebindable compose commands. Keyboard users can reach block and selection formatting, and Markdown typing patterns convert in place with immediate Undo to restore literal text. Tab moves focus, or moves between cells inside a table. Leaving the composer preserves the draft.
- Support headings, lists, quotes, links, common emphasis, inline code and code blocks, tables, dividers, alignment, and foreground and background colors from a fixed palette. Rich paste and editable reply and forward quotes preserve supported formatting, readable text, and safe links. Apply the supported schema and URL policy to incoming content before editing it.
- Hotkey owns a versioned body format independent of the editor. Its first version stores an allowlisted semantic HTML fragment alongside plain text in drafts and queued mail. The engine sanitizes local edits and provider imports. Apply rich-paste rules and the existing draft conflict policy to provider edits. Open known Markdown bodies formatted and ambiguous legacy bodies as literal text with an explicit conversion action. Preserve the original until a converted draft is durably saved. Rust builds the outgoing MIME with safe HTML and a readable plain-text alternative that retains link URLs.
- Store embedded PNG, JPEG, GIF, and WebP images in the draft as data URLs, up to 1 MiB per image and 3 MiB per draft. Send them as related MIME parts and restore them on provider draft import. Add remote images only through explicit HTTPS links. The composer shows the address and skips fetching the image. Recipients can load it from its host. Strip remote images from pasted content and imported drafts to avoid carrying trackers forward.
- Complete To, Cc, and Bcc from the sending account’s newest 5,000 stored messages. Rank people the account has written to first. Exclude Spam, Trash, drafts, and automated senders the account has never written to. Completion uses existing mail and requires no contacts permission.

## Consequences

The editor must round-trip supported structure through Hotkey saves, and Gmail drafts must remain readable and editable in Gmail. Tiptap is the selected candidate, contingent on package approval and native prototype evidence. [Editor dependency record](../dependency-records.md#tiptap-composer-proposal).

Open: Native release acceptance covers keyboard and focus behavior, IME, undo, paste, screen-reader access, draft round trips, and large forwards.
