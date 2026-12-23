-- Specification 005, block A: where the guide of each playlist comes from and how the last
-- attempt went (data-model.md). Playlists that were already there are asked once ('ask').
ALTER TABLE playlists ADD COLUMN guide_mode TEXT NOT NULL DEFAULT 'ask';
ALTER TABLE playlists ADD COLUMN guide_url TEXT;
ALTER TABLE playlists ADD COLUMN guide_redacted TEXT;
ALTER TABLE playlists ADD COLUMN guide_has_secret INTEGER NOT NULL DEFAULT 0;
ALTER TABLE playlists ADD COLUMN guide_declared_url TEXT;
ALTER TABLE playlists ADD COLUMN guide_declared_redacted TEXT;
ALTER TABLE playlists ADD COLUMN guide_declared_has_secret INTEGER NOT NULL DEFAULT 0;
ALTER TABLE playlists ADD COLUMN guide_success_at INTEGER;
ALTER TABLE playlists ADD COLUMN guide_outcome TEXT;
ALTER TABLE playlists ADD COLUMN guide_attempted_at INTEGER;
ALTER TABLE playlists ADD COLUMN guide_attempts INTEGER NOT NULL DEFAULT 0;
