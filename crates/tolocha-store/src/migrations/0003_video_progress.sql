-- Specification 004: where films and episodes were left (data-model.md "Persistencia").
CREATE TABLE video_progress (
    playlist_id INTEGER NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    position_ms INTEGER NOT NULL,
    duration_ms INTEGER,
    state TEXT NOT NULL CHECK (state IN ('partial', 'watched')),
    -- Grows with every save in the playlist: the lowest are the ones forgotten.
    seq INTEGER NOT NULL,
    PRIMARY KEY (playlist_id, key)
);

CREATE INDEX video_progress_seq ON video_progress (playlist_id, seq);
