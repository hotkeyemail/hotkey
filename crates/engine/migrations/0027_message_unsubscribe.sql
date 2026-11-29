-- How a message offers to end a subscription, read from its List-Unsubscribe headers when
-- its body is stored. unsubscribe_kind is empty (none), one_click, mailto or link;
-- unsubscribe_target is the https address or the mail address, and unsubscribe_subject the
-- subject a mailto asked for. Messages stored before this migration have none until their
-- body is downloaded again.
ALTER TABLE messages ADD COLUMN unsubscribe_kind TEXT NOT NULL DEFAULT '';
ALTER TABLE messages ADD COLUMN unsubscribe_target TEXT NOT NULL DEFAULT '';
ALTER TABLE messages ADD COLUMN unsubscribe_subject TEXT;
