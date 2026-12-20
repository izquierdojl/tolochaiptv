-- Initial schema (data-model.md "Esquema de persistencia").
-- Full URLs are stored in source_url only when they carry no credentials (FR-046).
CREATE TABLE playlists (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    name            TEXT    NOT NULL,
    name_key        TEXT    NOT NULL UNIQUE,  -- lower-cased name (Unicode-aware uniqueness)
    source_kind     TEXT    NOT NULL CHECK (source_kind IN ('url', 'file', 'imported')),
    source_url      TEXT,
    source_redacted TEXT,
    has_secret      INTEGER NOT NULL DEFAULT 0,
    file_path       TEXT,
    original_name   TEXT,
    user_agent      TEXT,
    referrer        TEXT,
    refresh_policy  TEXT    NOT NULL,
    last_success_at INTEGER,
    last_outcome    TEXT,
    last_used_at    INTEGER NOT NULL,
    content_hash    BLOB
);

CREATE TABLE favorites (
    playlist_id     INTEGER NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    key             TEXT    NOT NULL,
    position        INTEGER NOT NULL,
    last_known_name TEXT    NOT NULL,
    PRIMARY KEY (playlist_id, key)
);

CREATE TABLE history (
    playlist_id     INTEGER NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    key             TEXT    NOT NULL,
    played_at       INTEGER NOT NULL,
    last_known_name TEXT    NOT NULL,
    PRIMARY KEY (playlist_id, key)
);

CREATE TABLE hidden_groups (
    playlist_id INTEGER NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    group_norm  TEXT    NOT NULL,
    PRIMARY KEY (playlist_id, group_norm)
);

CREATE TABLE logo_cache (
    url_hash     BLOB    PRIMARY KEY,
    file         TEXT    NOT NULL,
    size_bytes   INTEGER NOT NULL,
    last_used_at INTEGER NOT NULL,
    status       TEXT    NOT NULL CHECK (status IN ('ok', 'failed')),
    failed_at    INTEGER
);

CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
