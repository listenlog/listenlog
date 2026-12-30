//! Unit tests for the TUI `AppState` state machine (no TTY required).

use listenlog_core::parsers::{InputFormat, parse_reader};
use listenlog_core::{DedupeConfig, NoopProgressSink, SourceKind};
use listenlog_store_sqlite::SqliteStore;

use crate::tui::app::{ActiveTab, AppState};

#[test]
fn app_state_searches_full_db_and_force_splits_merged_listen() {
    let mut store = SqliteStore::open_in_memory().unwrap();

    let spotify_json = r#"[
        {"ts":"2024-02-01T10:03:00Z","ms_played":180000,"master_metadata_track_name":"One More Time","master_metadata_album_artist_name":"Daft Punk","master_metadata_album_album_name":"Discovery","spotify_track_uri":"spotify:track:1"},
        {"ts":"2024-02-01T11:03:00Z","ms_played":180000,"master_metadata_track_name":"Digital Love","master_metadata_album_artist_name":"Daft Punk","master_metadata_album_album_name":"Discovery","spotify_track_uri":"spotify:track:2"}
    ]"#;
    let lfm_csv = "artist,album,track,date\nDaft Punk,Discovery,One More Time,01 Feb 2024 10:00\n";

    let sp = parse_reader(
        InputFormat::SpotifyExtended,
        "sp.json",
        spotify_json.as_bytes(),
    )
    .unwrap();
    let lfm = parse_reader(InputFormat::LastfmCsv, "lfm.csv", lfm_csv.as_bytes()).unwrap();

    store
        .record_import_batch(
            SourceKind::SpotifyExtended,
            "sp.json",
            &sp.events,
            0,
            &[],
            &NoopProgressSink,
        )
        .unwrap();
    store
        .record_import_batch(
            SourceKind::Lastfm,
            "lfm.csv",
            &lfm.events,
            0,
            &[],
            &NoopProgressSink,
        )
        .unwrap();
    store
        .run_dedupe(DedupeConfig::default(), false, false, 10, &NoopProgressSink)
        .unwrap();

    let mut app = AppState::load(&store).unwrap();
    assert_eq!(app.listens.len(), 2);
    assert_eq!(app.total_matching_plays, 2);
    assert_eq!(app.merged.len(), 1);
    assert!(app.selected_details.is_some());

    app.filter_text = "Digital".into();
    app.apply_search(&store).unwrap();
    assert_eq!(app.listens.len(), 1);
    assert_eq!(app.total_matching_plays, 1);
    assert_eq!(app.listens[0].track, "Digital Love");

    app.filter_text.clear();
    app.apply_search(&store).unwrap();
    app.toggle_dedupe_manager();
    assert_eq!(app.active_tab, ActiveTab::Dedupe);
    app.force_split_selected(&mut store).unwrap();
    assert_eq!(app.merged.len(), 0);
    assert_eq!(app.listens.len(), 3);
    assert_eq!(app.overrides.len(), 1);
}
