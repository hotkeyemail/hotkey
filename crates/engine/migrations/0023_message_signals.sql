-- Facts found in a message's text, derived when its body completes. A run row marks a
-- message as analyzed by an extractor version, so "found nothing" differs from "not
-- analyzed yet", and rows from an older version are recomputed lazily.
CREATE TABLE message_signal_runs (
    message_id INTEGER PRIMARY KEY REFERENCES messages(message_id) ON DELETE CASCADE,
    extractor_version INTEGER NOT NULL
);

CREATE TABLE message_signals (
    message_id INTEGER NOT NULL REFERENCES messages(message_id) ON DELETE CASCADE,
    ordinal INTEGER NOT NULL,
    kind TEXT NOT NULL,
    value TEXT NOT NULL,
    evidence TEXT NOT NULL,
    confidence INTEGER NOT NULL CHECK (confidence BETWEEN 0 AND 100),
    PRIMARY KEY (message_id, ordinal)
) WITHOUT ROWID;
