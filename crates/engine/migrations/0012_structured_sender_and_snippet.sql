-- Structured sender, a bounded list-row preview, the recipients a reader shows, and
-- a marker for bodies the person asked for.
--
-- `sender` keeps its meaning as the one line the search index covers: the display
-- name and the address as `Name · address`, or whichever exists. The new columns
-- hold the same sender as separate parts so no reader has to split that line.
ALTER TABLE messages ADD COLUMN sender_name TEXT NOT NULL DEFAULT '';
ALTER TABLE messages ADD COLUMN sender_address TEXT NOT NULL DEFAULT '';

-- A short plain-text preview of the body, at most 200 characters, so list rows never
-- carry whole bodies. Empty until the body is downloaded.
ALTER TABLE messages ADD COLUMN snippet TEXT NOT NULL DEFAULT '';

-- To and Cc as address lists as a person types them (`Name <a@b.c>, ...`), like
-- reply_recipients. Messages stored before this migration have none until their
-- body is downloaded again.
ALTER TABLE messages ADD COLUMN to_recipients TEXT NOT NULL DEFAULT '';
ALTER TABLE messages ADD COLUMN cc_recipients TEXT NOT NULL DEFAULT '';

-- Set when the person opens a message whose body is missing, so the download queue
-- serves it before the rest of the backlog.
ALTER TABLE messages ADD COLUMN body_requested INTEGER NOT NULL DEFAULT 0
    CHECK (body_requested IN (0, 1));
CREATE INDEX messages_requested_body ON messages (message_id)
    WHERE body_requested = 1 AND body_complete = 0;

-- Split the stored sender line. Only `sender_name`, `sender_address` and `snippet`
-- change, so the search triggers (which watch sender, subject and body) stay quiet.
UPDATE messages SET
    sender_name = CASE
        WHEN instr(sender, ' · ') > 0 THEN substr(sender, 1, instr(sender, ' · ') - 1)
        WHEN instr(sender, '@') > 0 THEN ''
        ELSE sender
    END,
    sender_address = CASE
        WHEN instr(sender, ' · ') > 0 THEN substr(sender, instr(sender, ' · ') + 3)
        WHEN instr(sender, '@') > 0 THEN sender
        ELSE ''
    END,
    -- Line breaks and tabs become spaces. Runs of spaces are not collapsed here
    -- (the interface collapses them); newly stored messages are collapsed in Rust.
    snippet = substr(
        trim(replace(replace(replace(body, char(13), ' '), char(10), ' '), char(9), ' ')),
        1, 200);
