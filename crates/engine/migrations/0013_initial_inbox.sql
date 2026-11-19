-- Independent checkpoint: Inbox headers must resume across passes and restart.
CREATE TABLE initial_inbox (
    scope TEXT PRIMARY KEY,
    listed INTEGER NOT NULL DEFAULT 0 CHECK (listed >= 0),
    page TEXT,
    complete INTEGER NOT NULL DEFAULT 0 CHECK (complete IN (0, 1))
) STRICT;
