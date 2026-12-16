# Context-aware palette, reminders and on-device suggestions

Date: 2026-11-24

The user wants the command palette to be the core of the app and to reach the level of
Superhuman's: it offers the next useful action for the selected conversation, not a
fixed list. Superhuman's public design post (Oct 2021) describes default scores that
decide the empty state (most commands hidden until typed, about five shown), per-command
scale multipliers, aliases shown in the label and context-dependent availability. It does
not describe snooze or content-derived suggestions, so those follow the user's description
and are not claimed to match Superhuman.

**Palette ranking.**
- Rows are ranked by a score: a gate, then a base weight, a state boost and a match score.
  A command that does not apply is dropped. A disabled one is dropped for an empty query
  and, for a typed one, kept below every enabled row with its reason.
- The ranked items are a union of commands and suggestions from providers, so dynamic
  suggestions are first-class rows. The empty state shows six rows, the last cut off to hint
  at more; typing lifts the cap.
- Titles follow state ("Mark as unread", "Unstar", "Not spam"). Archive is titled
  "Mark done" and keeps "Archive" as an alias. Shortcut IDs and the persisted schema do
  not change.
- Usage ranking (frecency) is deferred until the weights have been used.

**Reminders are core** and supersede the earlier deferral of snoozing.
- A reminder is local to Hotkey. The provider is untouched and the conversation is hidden
  from the local Inbox view. Losing local state returns the conversation to the Inbox, so
  a lost reminder fails safe. Gmail on the web keeps showing it.
- A reminder belongs to a whole conversation and one account. It can be set only on a
  conversation that is in the Inbox (decided 2026-11-25), so a reminder never describes mail
  that is already done. The sidebar lists one "Remind Me" entry after Starred, only while a reminder
  exists, across accounts like "All inboxes". Its badge counts reminders due now.
- A due conversation appears in a pinned "Reminded" section at the top of the Inbox, not
  by re-sorting the list, so keyset pagination is unchanged. It leaves the section when
  opened (a click or Enter, not moving through the list), marked done or when its reminder
  is removed. A new reply returns it at once,
  unread, and clears the reminder. A reminder ends without firing when the conversation is
  archived, trashed or marked done anywhere.
- Reminders fire while the app runs. Reminders missed while it was closed appear at launch,
  ordered by their original due time, with one summary alert. Reminder alerts share the
  opt-in `mailNotifications` setting and its durable claim before delivery, and are
  coalesced. Their content is a reminder-specific rule, separate from the mail alerts
  of the [2026-11-22 decision](0071-notification-content-clicks-and-permission.md),
  which show the sender and subject of a single new message: a reminder alert is generic
  ("N reminders are due") and shows no sender or subject. Whether a single due reminder
  should show its subject instead is open.
- Setting one is a second palette step with presets (later today, tomorrow, this weekend,
  next week, in a month) and a live parse of what is typed. Date-only input means 9:00; a
  time alone means its next occurrence. Weekdays, months and relative words may be
  shortened to three letters, "a" and "p" stand for am and pm, and durations read as "2h"
  or "in 3 days". Numeric day/month forms such as "12/3" are refused because they are
  ambiguous.
  Setting a reminder is undoable, and a reminder can be changed or removed.
- Superhuman-preset keys: `h` for Remind me and `g h` for Remind Me; the Gmail and Outlook
  presets ship them unbound. The Superhuman keys were checked against its Mac keyboard
  reference v8: `H` Remind Me (Snooze) and `G` then `H` Go to Reminders.

**Suggestions from message content.**
- An engine signals layer runs plain extractors on every message when its body completes,
  with a stored extractor version, lazy recomputation and a bounded, cancellable backfill.
  Only the newest message of a conversation counts, with quoted text and signatures
  removed. Test fixtures are synthetic.
- Suggestions are shown with a short plain-text evidence snippet and a marker that tells
  them from commands. A suggestion only acts when chosen.
- Dates: a typed date follows the user's locale. A date found in a message that can be
  read two ways produces no suggestion.
- Join meeting is offered only for an allowlist of hosts (Zoom, Google Meet, Microsoft
  Teams, Webex). Copy verification code clears the clipboard after a short time and never
  logs the code.
- Unsubscribe runs instantly, with no confirmation. It runs only the one-click `https`
  form (RFC 8058) automatically; `mailto:` goes through the send path so the undo-send
  window applies; a plain link opens in the browser. Non-`https`, loopback and
  private-network targets are refused, the result always shows in a toast and no address is
  logged. It makes no mailbox change of its own.
  - **Network rules as built:** the desktop reads the method from the engine, never from the
    interface. A one-click request goes only to an `https` address without user information on port
    443, and sends `List-Unsubscribe=One-Click` as a form `POST` with no proxy and no redirects (a
    redirect counts as rejected). Name resolution is checked when the connection is made: if any
    resolved address is loopback, private, link-local, shared (100.64/10), multicast, reserved or
    documentation space, or an IPv4-mapped form of those, nothing is sent. The request has a 5 second
    connect and 10 second total limit. It cannot prove the message was DKIM-signed, as RFC 8058
    expects; the sender's authenticity is the user's to judge before choosing the row.

**On-device model** (resolves part of the AI deferral in the specification).
- Apple's on-device model is an optional layer on the deterministic extractors, never the
  only path for a feature, and the palette works without it. Extraction stays on the
  device: no cloud inference, no message text in logs or diagnostics, and one setting turns
  it off. It reads message text and suggests; it changes no mailbox without the user's
  click. This is allowed before the AI milestone.
- It is on by default when the OS provides it. Its results are cached per message in the
  account database and purged when the setting is off or the message is deleted.
- It runs only for the selected conversation plus a small prefetch, one request at a time,
  400 ms after the selection stops changing, with a two-second budget, and cancels when the
  selection moves. It names a phrase and its intent; deterministic code resolves the date,
  and unresolvable output produces no suggestion. A working indicator shows in the palette
  and in the reader.
- The bridge is a small Swift package behind a C interface, built by `build.rs` only when
  the SDK supports it and replaced by a stub otherwise, with unsafe code isolated in one
  crate. It adds no third-party crate. That setup still needs the repository's dependency
  proposal before any code, and the framework's Swift-only API is to be confirmed against
  Apple's documentation.

**Delivery order.** A palette scoring and state-aware titles; B the signals layer;
C reminders end to end; D date detection (plain code, then the model) with attachments,
search from sender and Join meeting; E Unsubscribe, Add to calendar and Copy code;
F RSVP. The integrations that read message content or contact senders (meeting hosts,
unsubscribe, calendar, codes) are marked on the roadmap for a later review to make them
stronger and more reliable.
