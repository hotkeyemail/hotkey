# Markdown composer editor

Date: 2026-11-18

Agreed in a design review with the user. Replaces the composer preview's
`<textarea>` with a markdown source editor. The user subsequently clarified that
the formatted result must be visible while writing, so the composer also presents
an immediate rendered preview below the source editor.

- **Editing model:** source editing with an immediate rendered preview. The user
  types Markdown in CodeMirror and sees its formatted result in a separate,
  read-only preview as they type; Markdown text remains the only source of truth.
  Built on CodeMirror 6 ([approval](../dependency-records.md#codemirror-6-markdown-composer-editor)).
  No toolbar and no document-model editor.
- **Dialect:** CommonMark plus autolinks and strikethrough. Tables, task lists,
  images and raw HTML are excluded; typed HTML is to be escaped, never passed through.
- **Body contract unchanged:** `DraftPreview.body` stays a `String`, now documented
  as markdown source. No IPC type or schema change; the 1 MiB limit stands and the
  engine knows nothing about markdown. The React buffer stays unacknowledged and
  reaches Rust only when the dialog closes. There is no plain-text-only toggle;
  `\*` escapes literal markdown characters. Revisit the toggle with sending (M2).
- **Sending (recorded, not built):** outgoing mail becomes `multipart/alternative`.
  `text/plain` is the markdown source and `text/html` is rendered and sanitized by
  Rust at send time, in the desktop crate because the engine has no dependencies.
  The renderer and its crate need their own dependency approval at M2. The desktop
  preview creates React elements directly from the existing Markdown parser; it
  never creates or injects HTML and is not the future sending renderer.
- **Out of scope for this change:** reply and forward quoting, durable drafts,
  attachments, signatures and sending (M1/M2 as scheduled).
- **Commands:** nine compose-context catalog commands — bold, italic, link, inline
  code, bulleted list, numbered list, block quote, indent and outdent list item —
  are rebindable like any other and appear in the shortcut editor and help. They
  are never in the command palette, and the palette still cannot be opened from the
  composer: `Mod+K` stays inert there so it remains the palette's key. Defaults:
  `Mod+B`, `Mod+I`, `Mod+E`, `Mod+Shift+K`, `Mod+]` and `Mod+[`.
- **Deviation from the review, accepted by the user:** lists and quotes ship with
  no default binding. The proposed `Mod+Shift+7/8/9` cannot work because the
  shortcut system encodes Shift+digit as the produced character, which differs
  between keyboard layouts; physical-position bindings remain deferred.
- **Deliberate native-key exception:** `Mod+B` and `Mod+I` are otherwise reserved
  for native editing. They are allowed only for bold and italic, because the editor
  has no native rich-text formatting and the resolver prevents the default action.
- **Editing behavior:** Enter continues quotes and lists, and Enter on an empty list
  item ends the list (the library default needs two presses for a second item, so it
  is configured with `nonTightLists: false`). Tab is not captured, so focus
  navigation works and there is no keyboard trap.
- **Not verified:** IME composition, VoiceOver, undo and clipboard, focus restore
  and the 50 ms feedback target on a large paste, all in the macOS webview. These
  stay open under the M0 composing and accessibility gates.
