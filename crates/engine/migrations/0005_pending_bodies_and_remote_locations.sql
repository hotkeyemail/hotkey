-- Index incomplete bodies for the background download queue.
CREATE INDEX messages_pending_body ON messages (received_at DESC, message_id DESC)
    WHERE body_complete = 0;

-- Keep the last server reference for pending local operations after deletion.
-- That reference can no longer supply bodies until the provider reports it again.
ALTER TABLE message_locations ADD COLUMN remote_missing INTEGER NOT NULL DEFAULT 0
    CHECK (remote_missing IN (0, 1));
