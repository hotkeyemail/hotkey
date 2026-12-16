# Sending, drafts, and uncertain-send recovery

Date: 2026-11-19

Status: accepted

## Context

People need to recover unfinished mail across app exits and provider sync. A lost send response can leave the provider’s outcome unknown, so repeating the request could deliver the same message twice.

## Decision

- React owns edits awaiting acknowledgment. The engine owns the durable draft. Create the draft at the first edit, or on Send if the composer is still untouched. Show that changes are saved locally only after durable acknowledgment, and show provider save status separately. Save before closing the composer or replacing the draft on screen. If a save fails, retain the edits and let the person retry or explicitly close without saving.
- Sync drafts to the provider where supported. Import provider-created drafts and apply remote edits to untouched local drafts. If both sides have edits, keep both by importing the provider version as a separate draft. Preserve local changes the provider never saw if the remote draft disappears. A save against a vanished draft creates a new one. Use the stable `Message-ID` to reconnect a provider draft saved just before a crash.
- A new message can change sending accounts. Serialize the move with saves, persist the draft under the destination account first, and discard the old copy only after acknowledgment. If the destination save fails, keep editing under the original account. If discarding the old copy fails, report that it remains. Replies stay with the account being answered.
- Queue a stored draft atomically and persist the outgoing message before any provider call. The undo window defaults to 10 seconds and is capped at 60 seconds. Undo or discard from the queue restores the draft atomically. Delete the provider draft after successful sending and persist the deletion intent until it is reconciled.
- Persist the sending state before calling the provider. On an unknown outcome, look up the outgoing `Message-ID` in Sent. A match confirms the send. Without a match, keep the message uncertain and recheck for up to 24 hours. Never resend an uncertain message automatically. Offer explicit Send again or Mark as sent and explain the duplicate-delivery risk. Backoff and rescheduling are allowed when the provider knows the message was never sent.
- An explicit quit or a main-window close outside macOS gives the composer a chance to flush pending edits. A reported save failure keeps the app open. An unresponsive page can delay exit for up to three seconds, and a repeated request exits immediately. Closing the main window on macOS hides it and keeps sync and the composer running.

## Consequences

Local saving can succeed while provider draft sync is unavailable. An uncertain message may require a decision from the person who sent it. A forced exit can lose edits awaiting acknowledgment.
