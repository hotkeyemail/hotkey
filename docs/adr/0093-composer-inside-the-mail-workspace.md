# Composer inside the mail workspace

Date: 2026-11-26

Replaces the compose dialog of the
[rich-text composer](0090-rich-text-email-composer.md). The composer is a pane of
the workspace, not a modal.

- **Writing.** A new message opens Drafts, with the composer in the preview pane beside
  the draft list. Reopened drafts and messages taken back from sending open the same way.
  When Drafts was opened for a message from another screen, closing, sending or
  discarding in the composer returns there. Choosing a draft from the list ends that.
  Drafts reuses Inbox navigation and selection gestures. A row's trash button
  discards that row, and the trash shortcut and command palette can discard a
  selection. The palette suggests opening first. Send applies to one draft
  and uses the normal outbox and undo window.
- **Answering.** Reply, reply-all and forward put the composer in the message list's
  place, keep the original in the reader and respect the current sidebar visibility.
  The list keeps its position.
  Organizing the answered conversation waits until the composer closes, so the message
  beside the reply cannot change.
- **Leaving.** Esc dismisses an open menu first, then saves and closes the composer.
  Navigating elsewhere keeps the message, which Drafts then shows. While the composer
  is on screen, the editor uses the compose shortcut context and the focused
  draft list uses the list context. Outside the composer, mail shortcuts work
  as usual. Compose saves the open message and starts a blank one.
