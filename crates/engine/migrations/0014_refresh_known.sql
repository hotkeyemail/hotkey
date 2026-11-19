-- A scope restarted after the provider forgot its change cursor must refresh the
-- messages it already holds while history downloads again, because changes made
-- meanwhile were never reported. A first synchronization has nothing to refresh,
-- so the flag stays off and history skips what it already stored.
ALTER TABLE sync_scopes ADD COLUMN refresh_known INTEGER NOT NULL DEFAULT 0
    CHECK (refresh_known IN (0, 1));
