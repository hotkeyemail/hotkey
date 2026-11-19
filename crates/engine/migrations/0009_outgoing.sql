-- Outgoing mail: each message the person sends, from the moment they press Send
-- until the provider has it (docs/email-engine-design.md, "Sending").
--
-- The finished RFC 5322 message is stored before any delivery attempt, so a
-- crash never loses it, and the provider's sent-mail lookup can find it by its
-- Message-ID if an attempt's outcome is unknown.
CREATE TABLE outgoing_messages (
    outgoing_id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- Without angle brackets.
    rfc_message_id TEXT NOT NULL UNIQUE,
    raw BLOB NOT NULL,
    -- What the person wrote, to give the draft back after an undo or a refusal.
    to_text TEXT NOT NULL,
    cc_text TEXT NOT NULL,
    bcc_text TEXT NOT NULL,
    subject TEXT NOT NULL,
    body TEXT NOT NULL,
    -- The message replied to, if any. Kept only as a hint for the draft.
    reply_to_message INTEGER,
    -- The provider's thread to file the reply in.
    thread_ref TEXT,
    -- Milliseconds since the Unix epoch. Delivery waits until then (undo window).
    send_after INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    -- scheduled: waiting for send_after, or to be retried.
    -- sending:   an attempt started and its outcome is not known yet.
    -- sent:      the provider accepted it.
    -- failed:    the provider refused it; nothing was sent.
    -- uncertain: it may or may not have been sent, and sent mail did not show it.
    status TEXT NOT NULL
        CHECK (status IN ('scheduled', 'sending', 'sent', 'failed', 'uncertain')),
    -- When an uncertain message was last looked for in sent mail.
    checked_at INTEGER,
    -- The provider's copy in sent mail, when it reported one.
    sent_reference TEXT
) STRICT;

CREATE INDEX outgoing_by_status ON outgoing_messages (status, send_after);
