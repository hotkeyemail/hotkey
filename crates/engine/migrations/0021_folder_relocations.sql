-- The provider's receipt for deleting a folder: each server copy it moved out of the
-- folder (`previous_*`) and one replacement copy per row. It is written as soon as the
-- provider answers, before the local folder is removed, because the provider reports
-- the moves only once: a retry after a failed local removal reads them from here.
-- Rows of a folder that is gone locally stay only while an organizing push may be in
-- flight, so a push that reports the moved-away copy can store its replacement instead.
-- `mailbox_id` has no foreign key because it outlives the mailbox row.
CREATE TABLE folder_relocations (
    mailbox_id INTEGER NOT NULL,
    previous_scope TEXT NOT NULL,
    previous_reference TEXT NOT NULL,
    scope TEXT NOT NULL,
    reference TEXT NOT NULL,
    PRIMARY KEY (previous_scope, previous_reference, scope, reference)
) STRICT;

CREATE INDEX folder_relocations_by_mailbox ON folder_relocations (mailbox_id);
