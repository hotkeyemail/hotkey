-- What a mailbox without a role is, and the provider's color for it. `kind` is NULL
-- for the person's own labels and folders; providers that keep bookkeeping labels
-- (inbox categories, colored stars, importance, chat) set it so the interface can
-- present them without knowing provider identifiers. Existing rows get both from the
-- next mailbox synchronization, which updates mailboxes by provider reference.
ALTER TABLE mailboxes ADD COLUMN kind TEXT;
ALTER TABLE mailboxes ADD COLUMN color TEXT;
