-- What the on-device model read from a message: one intent and the words that justify it.
-- The row records the task version and the model fingerprint it came from, so a changed
-- prompt or model makes it stale and it is recomputed lazily. Turning the feature off
-- deletes every row.
CREATE TABLE message_intents (
    message_id INTEGER PRIMARY KEY REFERENCES messages(message_id) ON DELETE CASCADE,
    task_version INTEGER NOT NULL,
    fingerprint TEXT NOT NULL,
    intent TEXT NOT NULL,
    phrase TEXT
);
