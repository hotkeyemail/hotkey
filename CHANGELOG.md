# Changelog

## Unreleased

Pending PR notes live in `.changes/` until the approved version bump. Declare breaking changes explicitly with
`bun run release:bump -- --breaking`; Conventional Commit subjects alone are not
authoritative.

## 0.29.5

- Unread badges and list totals now agree when a reminder sets a conversation aside, including while older mail is still downloading.

## 0.29.4

- Fixed the sidebar and the message list showing different accounts when Next account, or connecting an account, could not save the switch.

## 0.29.3

- Fixed the Inbox briefly showing the previous account after you switched to another one.
- Fixed leaving Settings losing the list, search or unread filter it was opened from.

## 0.29.2

- Fixed undoing one sent message also closing the notification and Undo of another message you had just sent.

## 0.29.1

- Large accounts stay fast while syncing: conversation lists, unread counts, and search remain responsive up to 100,000 messages.

## 0.29.0

- The Inbox keeps your place more reliably: new mail and reminders no longer move you off the open conversation, a conversation you choose while an Undo runs stays open, and a notification for another account opens the right conversation.

## 0.28.0

- Pressing Undo again while an earlier Undo is still running now tells you to wait for it to finish.

## 0.27.1

- If you leave a message while it is being sent or discarded and come back, Hotkey still shows its progress and any failure, and a second press cannot repeat the action.
- Opening another message while a draft is still loading no longer warns that your text could not be saved, and the slower draft no longer opens or reports a loading error over what you did since.
- The Drafts list no longer sends or discards a draft that is still being sent, discarded or moved after you open another message, and discarding several drafts leaves a message you started meanwhile alone.
- When discarding the open draft fails, the error no longer appears in the Drafts list after you close the message.

## 0.27.0

- Command palette suggestions now appear only when one conversation is chosen, stay with that conversation if new mail arrives while the palette is open, and say why when they fail.

## 0.26.1

- Updated the library Hotkey uses to read JSON data, for its latest security fixes.

## 0.26.0

- Fixed search results looking read when their conversation still had unread messages. Results now show how many messages each conversation has, and marking read works from search as it does in the Inbox.

## 0.25.12

- Archive, trash, read, star, spam and move now wait for a running undo everywhere and say so, not only in the row menu.

## 0.25.8

- Fixed the Remind Me count stopping at 200, and unread conversations past the first 200 not showing in its unread filter.

## 0.25.4

- Fixed Drafts and the viewed account in settings opening the first account instead of the one shown in the sidebar.

## 0.25.3

- Fixed links to a removed account opening mail that could not load.

## 0.25.2

- Fixed Gmail downloads that could save the wrong attachment. Hotkey also repairs damaged attachment downloads when it can retrieve a clean copy.
- Fixed setting or removing a reminder pulling you back after you had already moved to another conversation.

## 0.25.1

- The command palette now gives the on-device model up to 5 seconds to read a message instead of 2.
- On macOS, closing the Hotkey window keeps the app running. Click the Dock icon to bring the window back.

## 0.25.0

- Added the Hotkey website under apps/www with a home page, an authentication-completed page and privacy policy and terms of service pages.

## 0.24.0

- The Glyphs server now answers `GET /healthz` on its public port, so an external monitor can check it without inflating the metrics.
- Fixed sender logos: the Netflix logo no longer appears cropped, and messages sent through Apple's private relay show initials instead of one shared logo.

## 0.23.1

- Fixed a crash when a conversation was analyzed by the on-device model.
- Hotkey builds for Linux and Windows without the Apple Intelligence backend.

## 0.22.0

- Solid circular and rounded-square sender logos now fill the whole square.
- More senders can show a logo, including those whose website only offers a vector icon.

## 0.21.0

- Added a container deployment for the internal console, with HTTPS metrics ingest through the deployment proxy and CI checks for the console and its containers.

## 0.20.1

- Added Glyphs history to the internal console, read from VictoriaMetrics over 1 hour to 30 days, with an authenticated ingest edge and card and table components in the UI package.

## 0.20.0

- Added the internal Hotkey console with two-factor sign-in and live Glyphs metrics.

## 0.19.1

- The Outbox now fills the window, and its messages are laid out like the rest of your mail lists.

## 0.19.0

- Suggestions from a model that runs on your computer, such as opening a sign-in link, in the command palette (Settings → Intelligence).

## 0.17.1

- Updated two internal libraries that had reported security issues.

## 0.17.0

- Open or download a message's attachments from the command palette.

## 0.16.0

- Set a reminder for a date mentioned in a message from the command palette.

## 0.15.0

- Join a Zoom, Google Meet, Microsoft Teams or Webex meeting from the command palette when a message has its link.

## 0.14.0

- Search all mail from the sender of the selected message from the command palette.

## 0.13.0

- Added Accept, Tentatively accept and Decline invitation to the command palette; the reply goes to the organizer with the usual undo.

## 0.10.0

- Added an Add to calendar palette row that opens an email's calendar invitation in the default calendar app.

## 0.8.0

- Unsubscribe from newsletters and mailing lists from the command palette, with undo when it sends an email.

## 0.5.0

- Sender logos: the logo server now reports which version and commit it is running.

## 0.4.7

- Sender logos: the logo server now bounds the memory and CPU that a hostile image, logo or web page can use.

## 0.4.4

- Sender logos now come from `glyphs.hotkey.email`.

## 0.4.3

- Keyboard navigation and selection in Drafts now work like in your mail lists, including G then G to jump to the top.

## 0.4.2

- Keep inbox search results visible when loading more, clear them when switching searches, and cancel outdated keyboard scrolling.

## 0.4.1

- Fixed Gmail downloads returning the wrong attachment when two attachments in one email have the same name and size.

## 0.4.0

- Outbox appears beside Drafts while mail is queued or its delivery needs attention.

## 0.3.0

- Create, rename, delete, and move to folders from the command palette, with keyboard navigation and a retry option if moving into a new folder fails.

## 0.2.0

- Compose and reply in a rich-text workspace with formatting shortcuts, inline tables and images, and keyboard selection in Drafts.

## 0.1.29

- Sent messages now appear sooner after sending, even while your inbox is syncing.

## 0.1.27

- Improve toast action alignment, keyboard hint legibility, long-message sizing and configuration warning colors, with subtler entrance motion and no flashing scrollbar.

## 0.1.26

- Right-click conversations, individual messages, and attachments to open native menus for common mail and file actions.

## 0.1.25

- The command palette no longer jumps back to an earlier item when you arrow through it with the mouse resting over the list.

## 0.1.24

- An open message no longer has a toolbar. Its subject, with the sender logo when there is one, slides in as a header once you scroll past it, and message actions remain in shortcuts and the command menu.

## 0.1.22

- Email previews now repair white-on-white and black-on-black text so it stays readable in light and dark themes.

## 0.1.19

- Set and manage conversation reminders from the desktop app.

## 0.1.18

- The mail engine can store local conversation reminders and hide reminded conversations from the Inbox until they are due.

## 0.1.17

- Dismiss toasts with a shortcut, see shortcut hints in notifications, and get confirmation after undo.

## 0.1.16

- The IMAP adapter can read confirmed mailbox snapshots.

## 0.1.15

- Select multiple conversations and apply mail actions to the selection together.

## 0.1.14

- Open account settings from the sidebar account status. Floating notices use toasts.

## 0.1.13

- The IMAP adapter can connect over TLS, sign in, and discover folders.

## 0.1.11

- Edit account icons and colors in the command palette, with keyboard navigation through the icon grid.

## 0.1.10

- Copy a verification code from the command palette. The clipboard clears after 60 seconds if it still holds the copied code.

## 0.1.8

- Verification-code recognition covers more languages and can analyze stored mail independently of sync.

## 0.1.4

- Command palette labels reflect the current state and include the Mark Done action.

## 0.1.3

- Command palette results rank actions by relevance to your query and current context.

## 0.1.1

- Open conversations more smoothly while moving through the message list with the keyboard.

## 0.1.0 — baseline (not published)

- Establish the initial official Hotkey version and shared nightly/stable sequence.
- Existing development functionality remains subject to the acceptance gates in
  `docs/roadmap.md`; this entry does not claim production readiness.
- Accounts have a name, color and icon, and an order the person sets. The sidebar lists
  All Accounts or one account, with the basic folders and the folders the person made.
  The sidebar layout setting, folded account sections and the Labels page are removed.
- Folders are one concept on every provider, managed from the sidebar. Move to folder
  (`V`) replaces the label picker (`L`). Option or Alt plus a digit shows an account.
