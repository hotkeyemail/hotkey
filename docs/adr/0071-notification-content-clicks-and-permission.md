# Notification content, clicks and permission

Date: 2026-11-22

The user chose these for the opt-in mail alerts. They supersede the earlier rule that
alerts carry no sender or subject.

- **Content.** One new message shows its sender (display name, else address) as the title
  and its subject as the body. Several messages, or mail from several accounts, show
  "N new messages". Message text is never shown. Sender-controlled text has control
  characters stripped, whitespace collapsed and its length bounded. The cost is accepted:
  mail metadata can remain in the system's notification history and on the lock screen.
  Settings say so.
  No release has shipped with generic alerts and the preference defaults to off, so the
  wider content needs no separate consent step or migration. Revisit this if a build with
  generic alerts is released first.
- **Clicks.** One message opens its conversation; a burst opens the Inbox. The target
  rides in the alert, Rust focuses the main window and emits `notification-opened`, and
  the page replaces the whole search with the merged Inbox, selecting the conversation
  named by a `thread` search parameter. An unreadable target opens the Inbox. A
  conversation outside the loaded page selects nothing and shows a notice, so no unrelated
  conversation is shown or marked read. With nothing selected, list navigation stays
  available: `next` and `first` select the first row, `previous` and `last` the last, while
  reply, forward and the message actions stay unavailable until a row is selected.
- **Rate limit.** At most one alert a minute. Mail that arrives meanwhile stays in the
  engine's bounded queue (128) and joins the next alert. The interval is also checked at
  delivery; mail claimed in a cycle that began while alerts were off is dropped if it
  would break it. Click reporting costs one waiting thread per alert on macOS and
  Windows. `mac-notification-sys` ends that wait when the user acts on or dismisses the
  alert or it leaves Notification Center, with no timer, so the rate limit alone does not
  bound the threads of alerts nobody handles. The user chose a cap: a launch tracks at
  most 64 alerts on macOS and Windows (not Linux, where the session bus is shared) and a
  click gives its slot back. At the cap alerts pause without claiming mail, Settings says
  so, and a click or a restart resumes them; the test alert counts too. Dismissals are not
  visible to Hotkey, so the count is conservative.
- **Permission.** `tauri-plugin-notification` always reports `Granted` on desktop, so
  Hotkey cannot read or request macOS authorization. Settings offer a test alert and
  the system notification settings instead. Reading the real state needs native
  `UNUserNotificationCenter` code with FFI and is a separate decision.
- **While quit.** Not required now. Alerts stop when Hotkey quits. Revisit with the Gmail
  push relay and a background-process design; closing the window still quits the app.
- **Sound.** Every alert, including the test alert, plays a sound. macOS plays the bundled
  `new-mail.caf` sound (the name needs its extension), `sounds/new-mail.caf` placed in the app's `Resources` by `tauri.conf.json`
  (see [dependency approvals](../dependency-records.md#notification-sound--2026-11-24)).
  The user chose macOS only, so Windows keeps the system `Default` sound and Linux and
  BSD the `message-new-instant` theme sound. There is no Hotkey setting; the system's
  per-app notification settings and Do Not Disturb decide whether it plays.
- **Dependencies.** No new crate; see
  [dependency approvals](../dependency-records.md#notification-click-handling--2026-11-22).
