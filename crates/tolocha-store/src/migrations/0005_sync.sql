-- Specification 005, blocks B and D: every change is stamped (data-model.md "Migración 0005").
ALTER TABLE playlists ADD COLUMN uid BLOB;
ALTER TABLE playlists ADD COLUMN origin_device BLOB;
-- The content a received file list should have, as its origin announced it.
ALTER TABLE playlists ADD COLUMN origin_hash BLOB;
ALTER TABLE playlists ADD COLUMN horizon_ms INTEGER;
ALTER TABLE playlists ADD COLUMN horizon_n INTEGER;
ALTER TABLE playlists ADD COLUMN horizon_device BLOB;
-- SQLite seeds randomblob from the operating system.
UPDATE playlists SET uid = randomblob(16);
CREATE UNIQUE INDEX playlists_uid ON playlists (uid);

CREATE TABLE sync_items (
    list_uid BLOB    NOT NULL,  -- zeros for `member`, which belongs to no list
    kind     TEXT    NOT NULL,
    key      TEXT    NOT NULL,
    ms       INTEGER NOT NULL,
    n        INTEGER NOT NULL,
    device   BLOB    NOT NULL,
    deleted  INTEGER NOT NULL,
    seq      INTEGER NOT NULL,
    value    TEXT,              -- only for what has no table: members and unknown kinds
    PRIMARY KEY (list_uid, kind, key)
);
CREATE INDEX sync_items_seq ON sync_items (seq);
CREATE INDEX sync_items_stamp ON sync_items (ms, n);

CREATE TABLE sync_peers (
    device       BLOB PRIMARY KEY,
    sent_seq     INTEGER NOT NULL,
    last_contact INTEGER,
    last_address TEXT
);

-- What was already there is older than any change, but history keeps its own moment.
INSERT INTO sync_items
    SELECT uid, 'list', '', 0, 0, zeroblob(16), 0, 0, NULL FROM playlists;
INSERT INTO sync_items
    SELECT p.uid, 'favorite', f.key, 0, 0, zeroblob(16), 0, 0, NULL
    FROM favorites f JOIN playlists p ON p.id = f.playlist_id;
INSERT INTO sync_items
    SELECT DISTINCT p.uid, 'favorite_order', '', 0, 0, zeroblob(16), 0, 0, NULL
    FROM favorites f JOIN playlists p ON p.id = f.playlist_id;
INSERT INTO sync_items
    SELECT p.uid, 'hidden_group', h.group_norm, 0, 0, zeroblob(16), 0, 0, NULL
    FROM hidden_groups h JOIN playlists p ON p.id = h.playlist_id;
INSERT INTO sync_items
    SELECT p.uid, 'history', h.key, h.played_at, 0, zeroblob(16), 0, 0, NULL
    FROM history h JOIN playlists p ON p.id = h.playlist_id;
INSERT INTO sync_items
    SELECT p.uid, 'progress', v.key, 0, 0, zeroblob(16), 0, 0, NULL
    FROM video_progress v JOIN playlists p ON p.id = v.playlist_id;
INSERT INTO sync_items
    SELECT p.uid, 'track', t.key, 0, 0, zeroblob(16), 0, 0, NULL
    FROM track_choices t JOIN playlists p ON p.id = t.playlist_id;
UPDATE sync_items SET seq = rowid;
