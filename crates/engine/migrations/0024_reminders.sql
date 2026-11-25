-- Local reminders: a conversation hidden from the Inbox until its due time. Never
-- synchronized. A message that arrives after a reminder was set ends it.
CREATE TABLE reminders (
    thread_id INTEGER PRIMARY KEY REFERENCES threads(thread_id) ON DELETE CASCADE,
    due_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL
) WITHOUT ROWID;
CREATE INDEX reminders_by_due ON reminders(due_at, thread_id);

CREATE TRIGGER reminders_end_on_new_message AFTER INSERT ON messages
WHEN EXISTS (SELECT 1 FROM reminders
             WHERE reminders.thread_id = NEW.thread_id
               AND reminders.created_at <= NEW.received_at)
BEGIN
    DELETE FROM reminders WHERE thread_id = NEW.thread_id;
END;
