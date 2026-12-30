use super::{
    build_spotify_extended_rows, parse_date_bound, write_csv, write_json, write_listenbrainz_jsonl,
    write_spotify_extended_chunk,
};
use crate::dto::{CanonicalListen, ExportConfig};
use crate::model::{ExportFormat, SourceKind};
use crate::parsers::{InputFormat, parse_reader};

fn sample_listens() -> Vec<CanonicalListen> {
    vec![
        // 12s Spotify skip -> dropped by aurral 30s floor
        CanonicalListen {
            id: 1,
            started_at_utc: 1_700_000_000,
            ms_played: Some(12_000),
            skipped: Some(true),
            artist: "Skip Artist".to_string(),
            album: None,
            track: "Skip Track".to_string(),
            artist_norm: "skip artist".to_string(),
            track_norm: "skip track".to_string(),
            primary_source: SourceKind::SpotifyExtended,
            source_count: 1,
            spotify_uri: Some("spotify:track:skip".to_string()),
            yt_video_id: None,
            recording_mbid: None,
            release_mbid: None,
            artist_mbid: None,
        },
        // 210s Spotify play -> kept
        CanonicalListen {
            id: 2,
            started_at_utc: 1_700_000_500,
            ms_played: Some(210_000),
            skipped: Some(false),
            artist: "Pink Floyd".to_string(),
            album: Some("Dark Side".to_string()),
            track: "Time".to_string(),
            artist_norm: "pink floyd".to_string(),
            track_norm: "time".to_string(),
            primary_source: SourceKind::SpotifyExtended,
            source_count: 2,
            spotify_uri: Some("spotify:track:time".to_string()),
            yt_video_id: None,
            recording_mbid: Some("rec-mbid-1".to_string()),
            release_mbid: None,
            artist_mbid: Some("art-mbid-1".to_string()),
        },
        // Durationless YT Music play -> COALESCE to 180_000 in aurral -> kept!
        CanonicalListen {
            id: 3,
            started_at_utc: 1_700_000_200,
            ms_played: None,
            skipped: None,
            artist: "Radiohead".to_string(),
            album: None,
            track: "Paranoid Android".to_string(),
            artist_norm: "radiohead".to_string(),
            track_norm: "paranoid android".to_string(),
            primary_source: SourceKind::YtMusic,
            source_count: 1,
            spotify_uri: None,
            yt_video_id: Some("fHiGbolFFGw".to_string()),
            recording_mbid: None,
            release_mbid: None,
            artist_mbid: None,
        },
    ]
}

#[test]
fn aurral_export_applies_coalesce_floor_and_full_spotify_keyset() {
    let listens = sample_listens();
    let cfg = ExportConfig::for_format(ExportFormat::Aurral);
    let rows = build_spotify_extended_rows(&listens, &cfg);

    assert_eq!(rows.len(), 2);
    // Sorted ascending by exported end ts: YT Music (200+180=380) then Pink Floyd (500+210=710)
    assert_eq!(rows[0].master_metadata_album_artist_name, "Radiohead");
    assert_eq!(rows[0].ms_played, 180_000);
    assert_eq!(rows[1].master_metadata_album_artist_name, "Pink Floyd");
    assert_eq!(rows[1].ms_played, 210_000);

    let mut buf = Vec::new();
    write_spotify_extended_chunk(&rows, &mut buf).expect("write spotify json");
    let json_text = String::from_utf8(buf).expect("utf8");
    assert!(json_text.contains("\"incognito_mode\""));
    assert!(json_text.contains("\"episode_name\""));
    assert!(json_text.contains("\"audiobook_title\""));
}

#[test]
fn listenbrainz_jsonl_roundtrips_through_parser() {
    let listens = sample_listens();
    let cfg = ExportConfig::for_format(ExportFormat::Listenbrainz);
    let mut buf = Vec::new();
    let count = write_listenbrainz_jsonl(&listens, &cfg, &mut buf).expect("write lb");
    assert_eq!(count, 3);

    let parsed = parse_reader(InputFormat::Listenbrainz, "out.jsonl", buf.as_slice())
        .expect("roundtrip parse");
    assert_eq!(parsed.events.len(), 3);
    assert_eq!(
        parsed.events[2].recording_mbid.as_deref(),
        Some("rec-mbid-1")
    );
}

#[test]
fn csv_and_json_exporters_emit_expected_schema() {
    let listens = sample_listens();
    let cfg = ExportConfig::for_format(ExportFormat::Csv);

    let mut csv_buf = Vec::new();
    assert_eq!(write_csv(&listens, &cfg, &mut csv_buf).expect("csv"), 3);
    let csv_str = String::from_utf8(csv_buf).expect("utf8");
    assert!(csv_str.starts_with("started_at_utc,started_at_iso,ms_played,artist,album,track,"));

    let mut json_buf = Vec::new();
    assert_eq!(write_json(&listens, &cfg, &mut json_buf).expect("json"), 3);
    let decoded: Vec<CanonicalListen> =
        serde_json::from_slice(&json_buf).expect("decode json array");
    assert_eq!(decoded.len(), 3);
}

#[test]
fn parse_date_bound_expands_dates_and_accepts_rfc3339() {
    let start = parse_date_bound("2024-01-15", false).expect("start");
    let end = parse_date_bound("2024-01-15", true).expect("end");
    assert_eq!(end - start, 86_399);
    let exact = parse_date_bound("2024-01-15T12:00:00Z", false).expect("rfc3339");
    assert_eq!(exact - start, 43_200);
}
