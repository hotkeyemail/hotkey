-- Legacy role-less mailboxes have not been classified by their adapter yet.
-- Keep their label-like display and folder reads, but refuse add/move targets
-- until mailbox synchronization replaces this marker with a verified kind
-- (including NULL for ordinary labels). Do not interpret provider IDs here.
UPDATE mailboxes SET kind = 'unclassified' WHERE role IS NULL AND kind IS NULL;
