-- Audio and subtitle track chosen per channel (specification 003, data-model.md).
CREATE TABLE track_choices (
    playlist_id   INTEGER NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    key           TEXT    NOT NULL,
    audio_lang    TEXT,
    audio_title   TEXT,
    audio_ordinal INTEGER,  -- NULL: no audio chosen
    sub_mode      TEXT    CHECK (sub_mode IN ('off', 'track')),  -- NULL: nothing chosen
    sub_lang      TEXT,
    sub_title     TEXT,
    sub_ordinal   INTEGER,
    PRIMARY KEY (playlist_id, key)
);
