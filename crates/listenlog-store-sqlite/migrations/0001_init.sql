CREATE TABLE db_meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

INSERT INTO db_meta (key, value) VALUES
    ('normalization_version', '1'),
    ('dedupe_window_secs', '180'),
    ('dedupe_grace_secs', '60'),
    ('dedupe_same_source_secs', '5');

CREATE TABLE import_batches (
    id              INTEGER PRIMARY KEY,
    source          TEXT    NOT NULL,
    origin          TEXT    NOT NULL,
    started_at_utc  INTEGER NOT NULL,
    finished_at_utc INTEGER,
    events_read     INTEGER NOT NULL DEFAULT 0,
    events_inserted INTEGER NOT NULL DEFAULT 0,
    events_skipped  INTEGER NOT NULL DEFAULT 0,
    warning_count   INTEGER NOT NULL DEFAULT 0,
    status          TEXT    NOT NULL CHECK (status IN ('running', 'completed', 'failed'))
);

CREATE TABLE import_warnings (
    id              INTEGER PRIMARY KEY,
    import_batch_id INTEGER NOT NULL REFERENCES import_batches(id) ON DELETE CASCADE,
    origin          TEXT    NOT NULL,
    record_index    INTEGER,
    reason          TEXT    NOT NULL
);

CREATE INDEX idx_import_warnings_batch ON import_warnings(import_batch_id);

CREATE TABLE raw_events (
    id                  INTEGER PRIMARY KEY,
    source              TEXT    NOT NULL CHECK (source IN (
                            'spotify_extended', 'spotify_standard', 'yt_music',
                            'lastfm', 'listenbrainz', 'koito', 'scrobble_api'
                        )),
    source_event_hash   TEXT    NOT NULL,
    import_batch_id     INTEGER NOT NULL REFERENCES import_batches(id),

    started_at_utc      INTEGER NOT NULL,
    ended_at_utc        INTEGER,
    ms_played           INTEGER,
    skipped             INTEGER,

    artist_raw          TEXT    NOT NULL,
    album_raw           TEXT,
    track_raw           TEXT    NOT NULL,

    artist_norm         TEXT    NOT NULL,
    track_norm          TEXT    NOT NULL,

    spotify_uri         TEXT,
    yt_video_id         TEXT,
    recording_mbid      TEXT,
    release_mbid        TEXT,
    artist_mbid         TEXT,

    UNIQUE(source, source_event_hash)
);

CREATE INDEX idx_raw_events_started_at ON raw_events(started_at_utc);

CREATE TABLE listens (
    id                  INTEGER PRIMARY KEY,
    started_at_utc      INTEGER NOT NULL,
    ms_played           INTEGER,
    skipped             INTEGER,
    artist              TEXT    NOT NULL,
    album               TEXT,
    track               TEXT    NOT NULL,
    artist_norm         TEXT    NOT NULL,
    track_norm          TEXT    NOT NULL,
    primary_source      TEXT    NOT NULL,
    source_count        INTEGER NOT NULL DEFAULT 1,
    spotify_uri         TEXT,
    yt_video_id         TEXT,
    recording_mbid      TEXT,
    release_mbid        TEXT,
    artist_mbid         TEXT
);

CREATE INDEX idx_listens_started_at ON listens(started_at_utc DESC);

CREATE TABLE listen_sources (
    listen_id       INTEGER NOT NULL REFERENCES listens(id) ON DELETE CASCADE,
    raw_event_id    INTEGER NOT NULL REFERENCES raw_events(id) ON DELETE CASCADE,
    match_reason    TEXT    NOT NULL CHECK (match_reason IN (
                        'primary', 'interval_window', 'exact_window', 'fuzzy_window', 'manual'
                    )),
    delta_secs      INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (listen_id, raw_event_id)
);

CREATE UNIQUE INDEX idx_listen_sources_raw ON listen_sources(raw_event_id);

CREATE TABLE dedupe_overrides (
    raw_event_id_a  INTEGER NOT NULL REFERENCES raw_events(id) ON DELETE CASCADE,
    raw_event_id_b  INTEGER NOT NULL REFERENCES raw_events(id) ON DELETE CASCADE,
    action          TEXT    NOT NULL CHECK (action IN ('force_merge', 'force_split')),
    created_at_utc  INTEGER NOT NULL,
    PRIMARY KEY (raw_event_id_a, raw_event_id_b),
    CHECK (raw_event_id_a < raw_event_id_b)
);

CREATE TABLE sync_state (
    source                TEXT    NOT NULL,
    account               TEXT    NOT NULL,
    forward_cursor_ts_utc INTEGER,
    backfill_to_ts_utc    INTEGER,
    backfill_complete     INTEGER NOT NULL DEFAULT 0 CHECK (backfill_complete IN (0, 1)),
    updated_at_utc        INTEGER NOT NULL,
    PRIMARY KEY (source, account)
);
