-- Header-only messages are visible while their bodies are fetched in background.
-- Existing messages were imported in full.
ALTER TABLE messages ADD COLUMN body_complete INTEGER NOT NULL DEFAULT 1
    CHECK (body_complete IN (0, 1));

-- The recent window has its own fixed cutoff and page cursor, independent of
-- the full-history cursor. Keeping the cutoff avoids changing the query on resume.
ALTER TABLE sync_scopes ADD COLUMN recent_since INTEGER;
ALTER TABLE sync_scopes ADD COLUMN recent_page TEXT;
ALTER TABLE sync_scopes ADD COLUMN recent_complete INTEGER NOT NULL DEFAULT 0
    CHECK (recent_complete IN (0, 1));
