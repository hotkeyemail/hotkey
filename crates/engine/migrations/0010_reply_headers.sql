-- What a reply to a message needs from its headers, read when its body is
-- downloaded. Messages stored before this migration have none until their body is
-- downloaded again; a reply to one starts with empty recipients.
--
-- reply_to and reply_recipients are address lists as a person types them
-- (`Name <a@b.c>, ...`); thread_references holds Message-IDs without angle
-- brackets, separated by spaces, oldest first.
ALTER TABLE messages ADD COLUMN reply_to TEXT NOT NULL DEFAULT '';
ALTER TABLE messages ADD COLUMN reply_recipients TEXT NOT NULL DEFAULT '';
ALTER TABLE messages ADD COLUMN thread_references TEXT NOT NULL DEFAULT '';
