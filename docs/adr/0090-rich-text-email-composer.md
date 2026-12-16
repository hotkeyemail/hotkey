# Rich-text email composer

Date: 2026-11-25

Supersedes the source-and-preview editing model in the
[Markdown composer decision](0035-markdown-composer-editor.md).
The existing compose dialog gains one surface for editing formatted bodies in new
messages, replies and forwards. Support paragraphs, headings, ordered and bulleted
lists, quotes, bold, italic, strikethrough, inline code and links. Use cut and paste
to move content. Tables, inline media, task lists and block drag handles are deferred.

- **Keyboard.** Keep native text editing and rebindable compose commands. Markdown
  typing patterns convert in place and immediate Undo restores the literal input.
  Enter creates a paragraph or list item, exits an empty list item, or applies the
  active slash-menu option. Shift+Enter inserts a line break within a block. Tab
  remains available for focus navigation. A slash at the start of a block opens a
  filterable block menu. Arrows and Ctrl+J/Ctrl+K move down and up within that menu.
  Plain letters filter it. Escape dismisses the menu and preserves typed text.
  Applying an option returns focus to the body. The selection formatting menu is
  keyboard-accessible and preserves the editing selection as appropriate. Editor
  Vim modes are deferred to a future opt-in.
- **Content.** A link click positions the caret. Its controls can edit, remove or
  open it. Rich paste keeps supported formats and safe links, and plain-text paste
  is available. Reply and forward originals appear below the response as editable,
  visibly bounded content. Keep readable text, table reading order, safe links and
  available image descriptions. Convert incoming content through the supported
  schema and URL policy before it reaches the editor.
- **Drafts.** Hotkey owns a small versioned document format and adapts it to the
  editor. Version one uses an allowlisted semantic HTML fragment alongside its
  plain-text alternative in drafts and queued messages. This format is independent
  of Tiptap and is sanitized by the engine for local edits and provider imports.
  Known Markdown drafts open formatted. Ambiguous legacy bodies open
  as literal text with a Convert Markdown action. Opening a draft leaves its
  saved body intact. Keep the original through conversion until the revised draft
  is durably acknowledged. A Hotkey save and reopen preserves supported structure.
  Gmail drafts are readable and editable there. Reimport supported content from
  externally edited drafts using the rich-paste rules and existing conflict policy.
- **Delivery.** Rust owns MIME construction. Send safe HTML and a readable
  plain-text alternative automatically. Keep lists legible and include link URLs
  in plain text. Retain the existing durable save, attachment and send recovery flows.
- **Editor.** Tiptap is the selected production candidate, contingent on explicit
  [package approval](../dependency-records.md#tiptap-composer-proposal) and native
  prototype evidence. Test keyboard-only compose and reply, both slash-menu
  navigation paths, rebinding, menu and dialog focus restoration, IME, undo, paste
  and screen-reader access in the native desktop webview. Verify draft round trips
  and exercise large forwards before release. See the [editor comparison](../composer-editor-research.md).
