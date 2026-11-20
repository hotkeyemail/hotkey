-- Shared application database: connected-account metadata. Credentials never live here;
-- they stay in the OS credential store and are reconciled with this table at startup.
CREATE TABLE accounts (
    -- AUTOINCREMENT so a removed account's ID is never given to another account.
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    identity_issuer TEXT NOT NULL,
    identity_subject TEXT NOT NULL,
    -- Display data only; identity is (issuer, subject).
    email TEXT NOT NULL,
    state TEXT NOT NULL
        CHECK (state IN ('pending', 'authenticated', 'reconnect_required', 'disconnected')),
    -- Set before local credentials are deleted and cleared once the provider confirms
    -- revocation, so an interrupted or failed revocation stays visible.
    remote_revocation_pending INTEGER NOT NULL DEFAULT 0
        CHECK (remote_revocation_pending IN (0, 1)),
    UNIQUE (identity_issuer, identity_subject)
) STRICT;
