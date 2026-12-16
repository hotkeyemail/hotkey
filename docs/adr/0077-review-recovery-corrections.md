# Review recovery corrections

Date: 2026-11-23

Mail changes stays removed. The account-removal dialog instead lists persisted
unresolved sends and lets the user record confirmed delivery or keep an uncertain
message as a draft. It blocks deletion while delivery is still in flight or
uncertain; cancellation preserves the sending row for the worker's next lookup.
Folder-deletion receipts carry replacement server locations, persisted atomically
with membership removal. Late outbox acknowledgments cannot re-add deleted mailbox
IDs and preserve Archive for messages moving into the deleted folder.

The user requested stopping the review loop after the current findings are handled
to concentrate on quick UI changes. Do not request another review round as part of
this follow-up; keep the PR draft and hand it back after verification and push.
