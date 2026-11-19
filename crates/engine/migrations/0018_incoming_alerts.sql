-- Only new incremental imports produce candidates. Initial sync, reconciliation,
-- history and body upgrades do not. Claiming removes candidates before OS delivery.
CREATE TABLE incoming_alerts (
    message_id INTEGER PRIMARY KEY REFERENCES messages(message_id) ON DELETE CASCADE
);
