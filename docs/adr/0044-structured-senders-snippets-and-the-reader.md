# Structured senders, snippets and the reader

Date: 2026-11-19

Wires message data from the engine to the reader without the frontend guessing.

- **Sender is structured.** The engine stores the sender's name and address as separate
  columns (`sender_name`, `sender_address`) and exposes them as `mime::Address` on
  `Message` and `MessageSummary`. The old `sender` column stays as the one `Name ·
  address` line the full-text index covers, so search needs no rebuild. The migration
  splits stored lines: text before ` · ` is the name, after it the address; a line with
  `@` and no separator is an address; anything else is a name. A message with no
  address shows its name only.
- **List rows never carry a body.** `Page` and `SearchResults` hold `MessageSummary`
  with a `snippet`: at most 200 characters of the body with quoted lines (`> ...`) left
  out and whitespace collapsed, computed when the body is stored. The migration
  backfills existing rows with the first 200 characters, turning line breaks into spaces
  (runs of spaces are left; the interface collapses them). Header-only messages have an
  empty snippet until their body arrives.
- **One message for the reader.** `Engine::message` returns the body and the `To` and
  `Cc` recipients; the desktop exposes it as `message`. Recipients are stored from the
  body's headers (`to_recipients`, `cc_recipients`), so messages stored earlier have
  none until their body is downloaded again; there is no way to re-download a complete
  body yet.
- **On-demand body.** `Engine::request_body` marks the message (`body_requested`), puts
  it ahead of the newest-first backlog in the download queue and wakes the account's
  worker, which also ends a back-off. It does not download inline: the engine does not
  hold the provider. Opening a message with a missing body requests it once
  automatically, and the reader offers **Retry download**. The body arrives through the
  existing mail-changed event.
- **Reading marks a message read, quietly.** A message that stays selected for one
  second is marked read through the ordinary `organize_message` read-state change
  (recorded locally, synchronized later), at most once per message while the list is
  mounted so marking it unread by hand sticks. It shows no undo notice because reading is
  not an action the person took; the change is still an ordinary operation and can fail
  and appear under Mail changes. The delay keeps a held J/K from marking everything it
  passes. It is off while the Unread tab is shown, because a message leaving that list
  would hand the selection to the next one and read the page away. No new command was
  added. Trade-off: the first message of a list is selected by default and is therefore
  marked read a second after the list appears; revisit when the reader has focus
  semantics distinct from selection.
- **Sender icons removed.** The lookup guessed a domain (`<first word>.com`) from the
  display name and asked Google about it. The real address domain would be better, but
  any lookup still tells a third party which domains the person receives mail from, so
  the avatar is a monogram only: the first letters of the first two words of the name,
  else the first letter of the address, else `?`. The webview CSP no longer allows
  `https://t1.gstatic.com`. Revisit with a relay or BIMI (roadmap M3) as its own
  decision with its own setting.
- **Reader copy and accessibility.** The "Reading view" label, the fake inline reply
  box and the marketing empty state are gone; the footer's Reply, Reply all and
  Forward are the reply affordance. The empty reader says why nothing is open (nothing
  chosen, still downloading, or an empty mailbox). The message list is a listbox of
  `div` options with Enter and Space handling, unread and starred states are spoken as
  text, and the reasons for disabled reader actions are shown as a visible note and
  referenced with `aria-describedby`, not only in `title`. None of this was checked with
  VoiceOver.
