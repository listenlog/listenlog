use listenlog_core::dto::{ExportConfig, ParseWarning};
use listenlog_core::parsers::{InputFormat, parse_reader};
use listenlog_core::{DedupeConfig, ExportFormat, NoopProgressSink, SourceKind};
use rusqlite::Connection;

use crate::{CURRENT_SCHEMA_VERSION, MAX_STORED_WARNINGS_PER_BATCH, SqliteStore, StoreError};

#[test]
fn idempotent_reimport_and_lastfm_convergence() {
    let mut store = SqliteStore::open_in_memory().expect("open store");
    let sink = NoopProgressSink;

    let csv = "artist,album,track,date\nRadiohead,OK Computer,Paranoid Android,01 Feb 2024 10:00\n";
    let parsed_csv = parse_reader(InputFormat::LastfmCsv, "lfm.csv", csv.as_bytes()).expect("csv");

    let r1 = store
        .record_import_batch(
            SourceKind::Lastfm,
            "lfm.csv",
            &parsed_csv.events,
            0,
            &[],
            &sink,
        )
        .expect("import 1");
    assert_eq!(r1.events_inserted, 1);

    let r2 = store
        .record_import_batch(
            SourceKind::Lastfm,
            "lfm.csv",
            &parsed_csv.events,
            0,
            &[],
            &sink,
        )
        .expect("import 2");
    assert_eq!(r2.events_inserted, 0);

    let json = r##"{"recenttracks":{"track":[{"artist":{"#text":"Radiohead"},"album":{"#text":"OK Computer"},"name":"Paranoid Android","date":{"uts":"1706781600"}}]}}"##;
    let parsed_json =
        parse_reader(InputFormat::LastfmJson, "lfm.json", json.as_bytes()).expect("json");
    let r3 = store
        .record_import_batch(
            SourceKind::Lastfm,
            "lfm.json",
            &parsed_json.events,
            0,
            &[],
            &sink,
        )
        .expect("import json");
    assert_eq!(r3.events_inserted, 0);
}

#[test]
fn rejects_newer_user_version_cleanly() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("future.sqlite");
    {
        let conn = Connection::open(&db_path).expect("create raw db");
        conn.pragma_update(None, "user_version", CURRENT_SCHEMA_VERSION + 1)
            .expect("bump version");
    }

    let err = SqliteStore::open(&db_path)
        .err()
        .expect("must fail on newer user_version");
    assert!(matches!(err, StoreError::UnsupportedSchemaVersion { .. }));
}

#[test]
fn caps_stored_warnings_at_1000_while_keeping_exact_warning_count() {
    let mut store = SqliteStore::open_in_memory().expect("open store");
    let warnings: Vec<ParseWarning> = (1..=1_250)
        .map(|i| ParseWarning {
            origin: "noisy.csv".to_string(),
            record_index: Some(i),
            reason: "bad date".to_string(),
        })
        .collect();

    let report = store
        .record_import_batch(
            SourceKind::Lastfm,
            "noisy.csv",
            &[],
            1_250,
            &warnings,
            &NoopProgressSink,
        )
        .expect("record warnings");
    assert_eq!(report.warning_count, 1_250);
    assert_eq!(report.warnings.len(), 50);

    let stored_rows: i64 = store
        .conn
        .query_row("SELECT COUNT(*) FROM import_warnings", [], |r| r.get(0))
        .expect("count warnings");
    assert_eq!(stored_rows as usize, MAX_STORED_WARNINGS_PER_BATCH);
}

#[test]
fn dedupe_transaction_export_coalesce_and_stats_work_end_to_end() {
    let mut store = SqliteStore::open_in_memory().expect("open store");
    let sink = NoopProgressSink;

    let spotify_json = r#"[
        {"ts":"2024-02-01T10:03:30Z","ms_played":210000,"master_metadata_track_name":"Time","master_metadata_album_artist_name":"Pink Floyd","master_metadata_album_album_name":"Dark Side","spotify_track_uri":"spotify:track:time","skipped":false},
        {"ts":"2024-02-01T11:00:12Z","ms_played":12000,"master_metadata_track_name":"Skip Me","master_metadata_album_artist_name":"Skipper","master_metadata_album_album_name":null,"spotify_track_uri":"spotify:track:skip","skipped":true}
    ]"#;
    let ytm_json = r#"[
        {"header":"YouTube Music","title":"Watched Time","titleUrl":"https://music.youtube.com/watch?v=vid1","subtitles":[{"name":"Pink Floyd - Topic"}],"time":"2024-02-01T10:00:05Z"},
        {"header":"YouTube Music","title":"Watched Paranoid Android","titleUrl":"https://music.youtube.com/watch?v=vid2","subtitles":[{"name":"Radiohead - Topic"}],"time":"2024-02-01T12:00:00Z"}
    ]"#;

    let sp = parse_reader(
        InputFormat::SpotifyExtended,
        "sp.json",
        spotify_json.as_bytes(),
    )
    .expect("sp");
    let yt = parse_reader(InputFormat::YtMusic, "yt.json", ytm_json.as_bytes()).expect("yt");

    store
        .record_import_batch(
            SourceKind::SpotifyExtended,
            "sp.json",
            &sp.events,
            0,
            &[],
            &sink,
        )
        .expect("import sp");
    store
        .record_import_batch(SourceKind::YtMusic, "yt.json", &yt.events, 0, &[], &sink)
        .expect("import yt");

    let custom_cfg = DedupeConfig {
        window_secs: 200,
        grace_secs: 75,
        same_source_secs: 5,
        coalesce_paused_secs: 0,
        fuzzy_enabled: false,
        fuzzy_threshold: 0.88,
    };
    let dry = store
        .run_dedupe(custom_cfg, true, false, 10, &sink)
        .expect("dry dedupe");
    assert_eq!(dry.raw_events_scanned, 4);
    assert_eq!(dry.canonical_listens, 3);
    assert_eq!(dry.duplicates_merged, 1);

    let applied = store
        .run_dedupe(custom_cfg, false, true, 10, &sink)
        .expect("apply dedupe");
    assert!(applied.defaults_saved);
    assert_eq!(store.read_dedupe_config().expect("read cfg"), custom_cfg);

    // Aurral export drops 12s skip, keeps 210s Spotify play + durationless YT Music play!
    let aurral_listens = store
        .query_listens_for_export(&ExportConfig::for_format(ExportFormat::Aurral))
        .expect("aurral query");
    assert_eq!(aurral_listens.len(), 2);

    // Source provenance filter for YtMusic returns both merged "Time" and "Paranoid Android".
    let mut yt_cfg = ExportConfig::for_format(ExportFormat::Json);
    yt_cfg.sources = vec![SourceKind::YtMusic];
    let yt_filtered = store
        .query_listens_for_export(&yt_cfg)
        .expect("source filter");
    assert_eq!(yt_filtered.len(), 2);

    let stats = store.query_stats(None, None, 5).expect("stats");
    assert_eq!(stats.raw_events, 4);
    assert_eq!(stats.canonical_listens, 3);
    assert_eq!(stats.sources.len(), 2);

    // Durable override CRUD: split merged raw events 1 and 3 -> canonical count becomes 4
    let entry = store
        .upsert_dedupe_override(3, 1, listenlog_core::OverrideAction::ForceSplit)
        .expect("upsert override");
    assert_eq!((entry.raw_event_id_a, entry.raw_event_id_b), (1, 3));
    assert_eq!(store.list_dedupe_overrides().expect("list").len(), 1);
    let after_split = store
        .run_dedupe(custom_cfg, false, false, 0, &sink)
        .expect("rebuild");
    assert_eq!(after_split.canonical_listens, 4);

    assert!(store.remove_dedupe_override(1, 3).expect("remove"));
    assert!(store.list_dedupe_overrides().expect("list").is_empty());
}
