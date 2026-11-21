-- Whether the provider's own server reported a passing DMARC check for the sender's
-- domain, read from the message's `Authentication-Results` when its body is
-- downloaded. A sender logo is shown only for such a message, so a forged `From:`
-- cannot borrow a brand. Messages stored before this migration, and messages whose
-- body is not downloaded, are 0 (not authenticated) until their body is downloaded
-- again.
ALTER TABLE messages ADD COLUMN sender_authenticated INTEGER NOT NULL DEFAULT 0
    CHECK (sender_authenticated IN (0, 1));
