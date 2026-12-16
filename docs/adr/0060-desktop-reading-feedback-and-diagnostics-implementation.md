# Desktop reading, feedback and diagnostics implementation

Date: 2026-11-19

First implementation batch from the next desktop backlog:

- **HTML:** the existing ammonia 4.2.5 boundary now preserves embedded/inline CSS,
  classes and absolute HTTPS image and stylesheet references. Script/event/form/
  frame/SVG/MathML content stays removed; anchors remain inert, and relative and
  non-HTTPS HTML resource attributes are removed. CSS is confined by the opaque
  frame and its CSP, not certified as safe CSS for the application's DOM. Do not
  reuse this output outside that renderer. Inline CID images are embedded as `data:` URLs for PNG, JPEG, GIF and WebP parts (1 MiB each, 4 MiB per message); SVG and unmatched references are dropped, and the frame always allows `data:` images.
- **Remote content:** independent Rust-owned `remoteImages` / `remoteStyles`
  preferences default to true, including when reading an older preference file.
  Disabling images blocks image requests including CSS backgrounds; disabling
  remote styles blocks external stylesheets/imports while keeping embedded CSS.
  The frame remounts when either policy changes. Parent CSP permits HTTPS images,
  styles and fonts because `srcdoc` inherits it; the frame applies the tighter policy.
  Fonts embedded as `data:` are always allowed; HTTPS fonts (2026-11-20) load with
  remote styles, since the stylesheets that declare them come from the same place.
  Scripts, connections, nested frames, forms and media remain denied in the
  frame. The sandbox grants only `allow-scripts`, so one constant script can zoom mail
  wider than the frame out to fit and report the content height; it is allowed by
  SHA-256 in both the frame CSP and the app CSP,
  and every other script, including a hostile one in the message, is denied. The frame
  stays opaque-origin; no same-origin, popup, form or navigation grants. The parent
  accepts a bounded numeric height only from that frame's window, so a long message
  scrolls with the reader as one page.
  Privacy copy describes tracking exposure and settings show sanitized save errors.
  HTML bodies have no plain-text switch; plain text remains the fallback when a message has no HTML.
- **Mail links (2026-11-20):** the sanitizer keeps `href` on anchors for `https`, `http`
  and `mailto` addresses only. The frame never navigates (and the app CSP's
  `frame-src 'none'` would block it): the hashed script reports a clicked link's address
  to the parent, which accepts a bounded string only from that frame. A `mailto:` link
  opens the composer from the viewed account with its recipients, subject and body; any
  other address goes to the `open_link` command, which re-checks that it is an `http(s)`
  address with a host, at most 8 KiB, with no whitespace or control characters, and hands
  it to the system browser through the already-approved `open` crate. A test requires
  every generated command to be in the app manifest and the main window's capability,
  since a command missing there is denied only at runtime. Hovering a link shows its
  address. The frame turns off DNS prefetching so link hosts are not resolved just
  because a message was opened.
- **Keyboard in mail (2026-11-20):** a focused mail frame would swallow key presses, so
  the hashed script reports each key press (key, code, modifiers and repeat only) and the
  parent replays it on the frame element, where shortcuts and the command palette treat it
  like any key press in the reader. The frame keeps its own handling, so copying works.
- **HTML presentation:** mail renders on a white canvas in the column under the message
  header, with no added gutter, so its text lines up with the header at every window
  width and template backgrounds stay inside the column. In dark mode (2026-11-20, replacing
  the inset light sheet) the canvas is the reader's background and the frame script
  recolors mail written for light mode, as Gmail and Outlook do: backgrounds and borders
  with luminance above 0.25 are darkened, text below 0.18 is lightened, keeping hue and
  saturation, so colors that already suit a dark page, including a message's own
  dark-mode styles and colored buttons, stay. Anything over a background image is left
  alone so its text stays readable, and images are not altered; a transparent dark logo
  can still be hard to see. After theme recoloring, the frame also restores readable text
  when near-white or near-black text matches a solid background, including through
  transparent wrappers. Switching theme recomputes the preview colors. The document
  always takes its content height, including for templates that set `height:100%`, and
  anchors keep a link color and underline so messages read as they do elsewhere.
  Only images outside tables are fitted to the frame, and a lone `height` attribute is
  honored; templates size icons and logos that way.
- **Notices:** organizing reminders expire after eight seconds, including across
  mailbox remounts. Replacement cancels the older timer and a generation guard
  prevents stale timers clearing a repeated identical action. Archive and send
  reminders always offer Dismiss. Send reminders poll the local outgoing snapshot
  every second while mounted, retain their undo countdown and expire at the undo
  deadline plus eight seconds (bounded to 68 seconds). Confirmed sent feedback
  still lasts four seconds. Dismissal never changes the durable queue; Mail changes
  and the shell's attention indicator continue to surface failures/uncertainty.
- **Developer:** the persisted performance toggle now enables one shell-wide UI
  and IPC monitor, with bounded graphs and a per-command table. Frame timing is
  animation-frame FPS and p95 interval, not GPU utilization. IPC measures actual
  generated command round trips, including scheduling and Rust work, with active,
  completed and failed counts and p50/p95 for the latest 120 completions. No args,
  results or error details are retained. Stopping clears collection and ignores
  late completions from the old session. The exporter and its drift check generate
  the measured invoke boundary together. The separate empty-request benchmark UI
  was removed; devtools and the sync inspector remain. Debug-only gating stays.
- **About:** use the same existing application logo as onboarding, the product
  tagline, current Gmail/offline workflow and explicit alpha limits. The version
  remains Rust-owned. Header avatars still use monograms pending source/trust selection.
- **Notifications and login:** the user approved the
  [native plugins](../dependency-records.md#desktop-notifications-and-launch-at-login). The engine records alert
  candidates only for mail imported by incremental change pages, never initial sync,
  history or body upgrades, and claims them durably before delivery so a restart
  cannot replay them. Desktop Rust rechecks that mail is unread in the Inbox,
  excludes Sent, drafts, Spam and Trash, and coalesces bursts into one generic alert
  with no sender, subject or body. Alerts are opt-in (`mailNotifications`, default
  off). Launch at login reads the OS registration directly, reports a stale app path
  for repair and re-reads it after an unconfirmed change; the UI shows a toggle only
  as the OS acknowledges it.

Verification and native evidence are recorded in [development](../development.md#desktop-reading-feedback-and-diagnostics-checks--2026-11-19).
This batch does not close the complete feature backlog or production acceptance.
