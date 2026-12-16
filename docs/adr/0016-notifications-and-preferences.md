# Notifications and preferences

Date: 2026-11-25

Status: accepted

## Context

Settings need a single source of truth across launches, and a damaged preference file should leave the app usable. Native alerts must distinguish newly arriving mail from mailbox history and account for what the operating system can expose or report.

## Decision

- Rust owns the preference file, its defaults, validation, and atomic persistence. Settings use Rust's accepted values, and an invalid or unreadable file falls back to defaults. Launch at login uses the OS registration as its source of truth. Hotkey reports a stale registration for repair and re-reads the OS state after an unconfirmed change.
- Native mail alerts are opt-in and run while Hotkey is open. The engine records candidates only for incremental imports and claims them durably before delivery to prevent replay after restart. Desktop Rust rechecks that each message is unread and in the Inbox and excludes Sent, drafts, Spam, and Trash.
- A single-message alert shows the sender and subject after sanitizing and bounding the text. A burst shows a generic message count. Alerts omit message body text. Delivery is limited to one alert per minute. macOS and Windows track up to 64 alerts per launch at a time because each pending click callback can hold a thread.
- Clicking a single-message alert opens its conversation in its account's Inbox. A burst opens that account's Inbox or the merged Inbox when several accounts are involved. Test alerts and unreadable targets open the merged Inbox. Clicks preserve the saved sidebar account scope.
- Settings offer a test alert and access to system notification settings as ways to check macOS authorization, which the desktop plugin does not report. See the [dependency approvals](../dependency-records.md#desktop-notifications-and-launch-at-login).
- Developer settings, developer tools, the sync inspector, and the UI and IPC monitor are available only in debug builds. Floating feedback for mail, shortcuts, and configuration uses one toast stack. Ongoing configuration notices can stay in that stack while their condition persists. Setup keeps file notices inline. Feedback about a particular form or list stays with that form or list.

## Consequences

Sender and subject metadata can remain on the lock screen or in notification history. Settings explain that exposure. The per-launch callback cap can pause delivery on macOS and Windows until a click or restart frees capacity.

Open: Whether to add native macOS permission reporting and whether to support alerts when Hotkey is closed.
