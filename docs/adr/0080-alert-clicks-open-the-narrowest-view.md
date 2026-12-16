# Alert clicks open the narrowest view

Date: 2026-11-24

The user found that clicking an alert always landed on All Inboxes. This supersedes the
**Clicks** rule in [notification content, clicks and permission](0071-notification-content-clicks-and-permission.md).
A click opens the narrowest view its mail allows: one message selects its conversation in
its account's Inbox, a burst from one account opens that account's Inbox, and mail from
several accounts opens the merged Inbox. The stored account scope is not changed by a click.
The test alert and an unreadable target still open the merged Inbox.
