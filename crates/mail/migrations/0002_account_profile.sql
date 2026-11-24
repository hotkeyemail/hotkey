-- How the person sees an account: its name, color and icon, the order they put accounts
-- in, and when it was first connected. Presentation belongs to the account's lifetime, so
-- it lives with the account record and disappears with it.
--
-- The columns are nullable only because SQLite cannot add a NOT NULL column without a
-- default. Every row is filled below and every insert supplies them; the application
-- treats a missing value as corrupt storage.
ALTER TABLE accounts ADD COLUMN name TEXT;
ALTER TABLE accounts ADD COLUMN color TEXT;
ALTER TABLE accounts ADD COLUMN icon TEXT;
-- The person's order, ascending. Gaps are allowed; only the order matters.
ALTER TABLE accounts ADD COLUMN position INTEGER;
-- Unix milliseconds of the first acknowledged connection. `NULL` for accounts connected
-- before this column existed.
ALTER TABLE accounts ADD COLUMN connected_at INTEGER;

-- Accounts that already exist get the same defaults a new account would: Personal, Work,
-- then Account N, in the order they were connected, with the provider's color.
UPDATE accounts
SET position = (SELECT COUNT(*) FROM accounts AS earlier WHERE earlier.id <= accounts.id),
    icon = 'provider',
    color = CASE identity_issuer
        WHEN 'https://accounts.google.com' THEN 'red'
        WHEN 'https://login.microsoftonline.com' THEN 'blue'
        ELSE 'green'
    END;
UPDATE accounts
SET name = CASE position
    WHEN 1 THEN 'Personal'
    WHEN 2 THEN 'Work'
    ELSE 'Account ' || position
END;

-- Names are how people tell accounts apart, so two accounts may not share one.
CREATE UNIQUE INDEX accounts_name_unique ON accounts (name COLLATE NOCASE);
