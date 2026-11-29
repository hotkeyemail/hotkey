-- The event of a calendar invitation a message carries, read when its body is stored.
-- invite_part is the message part that holds the invitation (it finds the attachment) and
-- is NULL for a message with none. invite_time_kind is utc, wall or all_day (see
-- mime::InviteTime); invite_starts_at and invite_ends_at are milliseconds since the Unix
-- epoch, counted as UTC when the time has no absolute zone. Messages stored before this
-- migration have none until their body is downloaded again.
ALTER TABLE messages ADD COLUMN invite_part INTEGER;
ALTER TABLE messages ADD COLUMN invite_summary TEXT NOT NULL DEFAULT '';
ALTER TABLE messages ADD COLUMN invite_location TEXT NOT NULL DEFAULT '';
ALTER TABLE messages ADD COLUMN invite_time_kind TEXT NOT NULL DEFAULT '';
ALTER TABLE messages ADD COLUMN invite_starts_at INTEGER;
ALTER TABLE messages ADD COLUMN invite_ends_at INTEGER;
