-- What a calendar reply needs from an invitation that asks for one (METHOD:REQUEST with a
-- UID and a mailto organizer, and no RECURRENCE-ID); all empty for any other message.
-- invite_attendees holds the invited addresses, lowercase, one per line.
ALTER TABLE messages ADD COLUMN invite_uid TEXT NOT NULL DEFAULT '';
ALTER TABLE messages ADD COLUMN invite_sequence INTEGER NOT NULL DEFAULT 0;
ALTER TABLE messages ADD COLUMN invite_organizer TEXT NOT NULL DEFAULT '';
ALTER TABLE messages ADD COLUMN invite_attendees TEXT NOT NULL DEFAULT '';
