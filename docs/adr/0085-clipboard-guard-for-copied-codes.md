# Clipboard guard for copied codes

Date: 2026-11-24

The user approved the [clipboard proposal](../dependency-records.md#clipboard-guard-for-copied-codes): AppKit's pasteboard
through the already approved `objc2-app-kit`, no new third-party crate, and a 60-second
delay. A copied verification code is written by Rust, which records the pasteboard's change
counter and clears the clipboard after the delay only if the counter is unchanged, so a later
copy is never erased and the person's clipboard is never read. Quitting clears it at once
under the same condition. Cross-platform clipboard access, the concealed-item marker and the
native verification stay open. This supersedes the interim webview clipboard write.
