# Clipboard guard for copied codes: dependency proposal

Status: **approved by the user and implemented 2026-11-24** with a 60-second delay. The
recommendation below was adopted unchanged apart from the points under "As built". Registry
metadata and lockfile deltas were measured on 2026-11-24 in a throwaway change that was
reverted; the real change matches them.

## As built

- New macOS-only workspace crate `crates/clipboard` (`hotkey-clipboard`) with the workspace's
  `forbid(unsafe_code)` inherited. The calls compile as safe functions, as predicted.
- Direct dependencies: `objc2-app-kit =0.3.2` (features `std`, `NSPasteboard`) and
  `objc2-foundation =0.3.2` (features `std`, `NSString`), both already locked at these exact
  versions, plus the pinned `tokio =1.54.1` (`rt`, `time`). The lockfile gained only the new
  workspace member and its edges.
- `ClipboardGuard` takes a `Pasteboard` trait so the ordinary suite uses a fake one with paused
  time. The desktop registers one guard, exposes `copy_sensitive_text`, and releases it on
  `RunEvent::Exit`, which covers every way the app quits.
- Every pasteboard operation runs on the main thread, one at a time, and the compare-and-clear
  is a single main-thread task. That serializes a copy's write against a clear: a copy made
  while a clear is queued changes the count first, so the clear finds it changed and leaves it.
  A `Pasteboard` implementation must make `clear_if_unchanged` atomic with respect to
  `write_text`; the main-thread wrapper provides that. The guard's lock only orders copies and
  their registration, so overlapping copies cannot register in the opposite order and cancel the
  clear of the code actually on the clipboard.
- The delayed clear does not hold that lock while it waits for the main thread, so quitting
  never waits for a clear in flight. A copy that is itself mid-hop at the instant of quitting can
  delay the quit until that hop is cancelled (two seconds if it has not started) or finishes.
- The ownership token is the change count `clearContents` returns when Hotkey takes the
  pasteboard, not a re-read after the write, so another app copying in between cannot hand
  Hotkey its count. Native tests on a private pasteboard (never the real clipboard) confirm
  that writing after `clearContents` leaves the count unchanged, that another owner changes
  it, and that each write gets its own token.
- **Known limit:** AppKit has no atomic compare-and-clear, so a copy made by another app in
  the instant between the change-counter check and the clear is cleared too. Hotkey's own
  copies cannot hit this window; another app's can. The window is two calls apart, and the cost
  is one lost copy.
- **Main thread.** Apple does not document `NSPasteboard`'s thread safety, and reports (a
  WebKit bug, a 2026 write-up quoting Apple) say it is not safe off the main thread. Every
  pasteboard call therefore runs on the main thread: `MainThreadPasteboard` wraps the system
  pasteboard and hops through an injected `MainThread`, which the desktop implements with Tauri's
  `run_on_main_thread`. A call already on the main thread runs inline, so the clear at quit
  cannot wait on itself. A hop that has not started after two seconds is cancelled before it
  runs, so a stuck or late main thread never performs a write the guard already reported as
  failed. A hop that has already started is waited for without a deadline, so a completed write
  keeps its clear registration; if the native call itself hung, the guard's lock would be held
  for as long. Without a main thread a write fails and nothing is cleared.
- The check and the clear are one call, `clear_if_unchanged`, which reports "unavailable"
  separately from "the clipboard changed". The delayed clear retries an unavailable clipboard
  five times, two seconds apart, then gives up and leaves the code, since clearing blindly could
  erase someone else's copy.
- **Native evidence, on private pasteboards only** (never the real clipboard): the system
  pasteboard behind the full guard clears after the delay, leaves another app's later copy alone,
  clears at once on release, and survives 160 copies from 8 threads at once with no crash and
  nothing left behind. These run in the ordinary suite on macOS.
- **Not built:** the concealed-item marker. Declaring a second pasteboard type needs the unsafe
  `declareTypes:owner:`, which is a separate decision. Until then clipboard managers may record
  the code.
- **Verified in the running debug app** (`bun run dev`, on the real clipboard, 2026-11-25): Copy
  code on a real Spanish access-code email put the code on the clipboard; it was still there at
  30 seconds and gone at 66; a text copied by hand during the wait was still there afterwards;
  and quitting right after a copy left the clipboard empty. This exercised the main-thread hop
  inside Tauri's event loop.
- **Not yet verified:** the same run on an installed release `.app`, and which clipboard managers
  would honor a concealed marker, which is not built.

## Need

The [2026-11-24 decision](decisions.md#context-aware-palette-reminders-and-on-device-suggestions--2026-11-24)
says a copied verification code is cleared from the clipboard after a short time. The webview
clipboard API can write but cannot clear later, and the repository rules forbid a UI timer. The
clear has to be Rust-owned, lifecycle-bound work that clears only while the clipboard still
holds the code, so a later copy by the person is never erased. Rust has no clipboard access
today.

## Recommendation: AppKit pasteboard through the approved `objc2-app-kit`

No new crate. Enable the `NSPasteboard` feature on the existing exact dependency and use it
from a new macOS-only workspace crate with unsafe code forbidden.

| Dependency | Exact version | Change | License |
| --- | --- | --- | --- |
| objc2-app-kit | =0.3.2 | add feature `NSPasteboard` | Zlib OR Apache-2.0 OR MIT |
| objc2 | =0.6.5 | none | MIT |
| objc2-foundation | 0.3.2 (locked, transitive) | the features `NSPasteboard` implies: NSArray, NSData, NSDictionary, NSError, NSFileWrapper, NSSet, NSString, NSURL | MIT |

- Both crates are already pinned and approved for [window chrome](dependency-approvals.md#macos-window-chrome-objc2--objc2-app-kit),
  maintained at <https://github.com/madsmtm/objc2> (objc2 0.6.5 released 2026-10-05).
  Registry metadata is maintenance evidence, not a security audit.
- **Lockfile delta: none.** `cargo metadata` resolves with the feature enabled and no package
  added, removed or upgraded.
- The calls needed (`generalPasteboard`, `changeCount`, `clearContents`, `setString:forType:`)
  are safe functions in these bindings, so the new crate can `forbid(unsafe_code)` and needs no
  SAFETY argument or Miri run. The compiler confirms this once it exists.

## Behavior

- A `copy_sensitive_text` command writes the text as plain text and records the pasteboard's
  integer `changeCount` after the write. It never reads the clipboard's contents, so a person's
  other clipboard data is not read.
- One guard task per app: it waits the clear delay, then clears only if `changeCount` is still
  the recorded value. A newer guarded copy replaces and cancels the previous task. Quitting
  clears at once if the count is unchanged, through the existing quit flush. Waiting is
  lifecycle-owned async work in Rust with cancellation and shutdown, not a UI timer.
- The default delay is proposed at 60 seconds, a product choice for you to confirm.
- The item is also marked with the community "concealed" pasteboard type so clipboard
  managers that honor it skip the code. This is best effort: which apps honor it is unverified,
  and the type may need the unsafe `declareTypes:owner:` call, which would make that part a
  separate, audited decision.
- A crash or force quit leaves the code on the clipboard until something replaces it.
- The webview's `navigator.clipboard` write in `copyCode` is replaced by this command.

## Costs and limits

- macOS only, matching the current bundle target. Windows or Linux would need a separate
  implementation and a new proposal (`arboard` is the likely candidate).
- Adds the pasteboard bindings and the Foundation features above to compile time. No runtime
  service, account, permission prompt or setup step.
- Tests use a fake pasteboard behind a small trait, with paused Tokio time, and run in the
  ordinary suite without touching the real clipboard.

## Alternatives measured

| Option | Version | Lockfile delta | Why not |
| --- | --- | --- | --- |
| `arboard`, default features off | 3.7.0, MIT OR Apache-2.0, released 2026-10-15 | +6 packages (arboard, clipboard-win, error-code, gethostname, x11rb, x11rb-protocol); only arboard compiles on macOS | Cross-platform, but no change counter, so clearing "only if unchanged" means reading the clipboard text and comparing, and the same text copied again would be cleared. No macOS concealed marker (history exclusion exists on Windows only) |
| `tauri-plugin-clipboard-manager` | 2.5.0 stable (3.0.0-alpha.3 exists), Apache-2.0 OR MIT, released 2026-10-14 | +30 packages (image, TIFF, Wayland and graph crates through arboard) | Largest delta, and it adds a webview-callable clipboard surface to an email client |
| `clipboard-rs` | 0.3.5, MIT | not measured | No change counter found; smaller adoption than the others |
| Keep the webview API | none | none | Cannot clear later without a UI timer |
| Shell out to `pbcopy` | none | none | Spawns a process with the code in its input; not acceptable |

## Verification after approval

- Locked fmt, Clippy, tests and the bindings check; a lockfile diff that shows no package change.
- A native run on an installed `.app`: the copy lands, a later copy by the person is not
  cleared, quitting clears, and the concealed marker is or is not honored by the clipboard
  managers installed on the test machine. Record which.
- Confirm the pasteboard calls are safe from the thread that runs the guard, or run them on the
  main thread.
