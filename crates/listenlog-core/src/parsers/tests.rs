use super::{InputFormat, parse_reader, sniff_format};
use crate::model::SourceKind;

#[test]
fn parses_spotify_extended_music_and_skips_podcasts() {
    let json = r#"[
        {
            "ts": "2024-01-15T12:03:30Z",
            "ms_played": 210000,
            "master_metadata_track_name": "Time",
            "master_metadata_album_artist_name": "Pink Floyd",
            "master_metadata_album_album_name": "The Dark Side of the Moon",
            "spotify_track_uri": "spotify:track:3TO7bbrUKrOSPGRTB5MeCz",
            "skipped": false
        },
        {
            "ts": "2024-01-15T13:00:00Z",
            "ms_played": 600000,
            "master_metadata_track_name": null,
            "master_metadata_album_artist_name": null,
            "episode_name": "Podcast Ep 1"
        }
    ]"#;
    let out = parse_reader(InputFormat::SpotifyExtended, "test.json", json.as_bytes())
        .expect("parse spotify extended");
    assert_eq!(out.events.len(), 1);
    assert_eq!(out.skipped, 1);
    assert!(out.warnings.is_empty());
    let ev = &out.events[0];
    assert_eq!(ev.source, SourceKind::SpotifyExtended);
    assert_eq!(ev.ended_at_utc, Some(1_705_320_210));
    assert_eq!(ev.started_at_utc, 1_705_320_000);
    assert_eq!(ev.ms_played, Some(210_000));
    assert_eq!(ev.skipped, Some(false));
    assert_eq!(
        sniff_format(json.as_bytes()),
        Some(InputFormat::SpotifyExtended)
    );
}

#[test]
fn parses_spotify_standard_with_intra_minute_seq() {
    let json = r#"[
        {"endTime": "2024-01-15 12:05", "artistName": "Band", "trackName": "Short", "msPlayed": 15000},
        {"endTime": "2024-01-15 12:05", "artistName": "Band", "trackName": "Short", "msPlayed": 15000}
    ]"#;
    let out = parse_reader(InputFormat::SpotifyStandard, "std.json", json.as_bytes())
        .expect("parse spotify standard");
    assert_eq!(out.events.len(), 2);
    assert_ne!(
        out.events[0].source_event_hash,
        out.events[1].source_event_hash
    );
    assert_eq!(
        sniff_format(json.as_bytes()),
        Some(InputFormat::SpotifyStandard)
    );
}

#[test]
fn parses_yt_music_takeout_strips_prefixes_and_video_id() {
    let json = r#"[
        {
            "header": "YouTube Music",
            "title": "Watched Paranoid Android",
            "titleUrl": "https://music.youtube.com/watch?v=fHiGbolFFGw&list=RD1",
            "subtitles": [{"name": "Radiohead - Topic"}],
            "time": "2024-02-01T10:00:00.500Z"
        },
        {
            "header": "YouTube",
            "title": "Watched Random Vlog",
            "titleUrl": "https://www.youtube.com/watch?v=abc",
            "subtitles": [{"name": "Vlogger"}],
            "time": "2024-02-01T10:05:00Z"
        }
    ]"#;
    let out = parse_reader(InputFormat::YtMusic, "watch-history.json", json.as_bytes())
        .expect("parse yt music");
    assert_eq!(out.events.len(), 1);
    assert_eq!(out.skipped, 1);
    assert_eq!(out.events[0].artist_raw, "Radiohead");
    assert_eq!(out.events[0].track_raw, "Paranoid Android");
    assert_eq!(out.events[0].yt_video_id.as_deref(), Some("fHiGbolFFGw"));
    assert_eq!(out.events[0].ms_played, None);
    assert_eq!(sniff_format(json.as_bytes()), Some(InputFormat::YtMusic));
}

#[test]
fn lastfm_csv_and_json_produce_identical_hash_and_record_warnings() {
    let csv = "artist,album,track,date\nRadiohead,OK Computer,Paranoid Android,01 Feb 2024 10:00\nBad,Row,Here,not-a-date\n";
    let csv_out =
        parse_reader(InputFormat::LastfmCsv, "lfm.csv", csv.as_bytes()).expect("parse lfm csv");
    assert_eq!(csv_out.events.len(), 1);
    assert_eq!(csv_out.warnings.len(), 1);
    assert_eq!(csv_out.warnings[0].record_index, Some(3));

    let json = r##"{
        "recenttracks": {
            "track": [
                {
                    "artist": {"#text": "Radiohead", "mbid": "art-mbid"},
                    "album": {"#text": "OK Computer"},
                    "name": "Paranoid Android",
                    "date": {"uts": "1706781600"}
                },
                {
                    "artist": {"#text": "Radiohead"},
                    "name": "Karma Police",
                    "@attr": {"nowplaying": "true"}
                }
            ]
        }
    }"##;
    let json_out =
        parse_reader(InputFormat::LastfmJson, "lfm.json", json.as_bytes()).expect("parse lfm json");
    assert_eq!(json_out.events.len(), 1);
    assert_eq!(json_out.skipped, 1);
    assert_eq!(
        csv_out.events[0].source_event_hash,
        json_out.events[0].source_event_hash
    );
    assert_eq!(json_out.events[0].artist_mbid.as_deref(), Some("art-mbid"));
}

#[test]
fn parses_listenbrainz_jsonl_with_fallbacks_and_fails_on_all_corrupt_file() {
    let jsonl = concat!(
        r#"{"listened_at": 1706781600, "track_metadata": {"artist_name": "Radiohead", "track_name": "Let Down", "release_name": "OK Computer", "additional_info": {"duration": 299}, "mbid_mapping": {"recording_mbid": "rec-1", "artist_mbids": ["art-1"]}}}"#,
        "\nnot-valid-json\n"
    );
    let out = parse_reader(InputFormat::Listenbrainz, "2024.listens", jsonl.as_bytes())
        .expect("parse lb jsonl");
    assert_eq!(out.events.len(), 1);
    assert_eq!(out.warnings.len(), 1);
    assert_eq!(out.events[0].ms_played, Some(299_000));
    assert_eq!(out.events[0].recording_mbid.as_deref(), Some("rec-1"));
    assert_eq!(out.events[0].artist_mbid.as_deref(), Some("art-1"));

    let all_bad = "bad-line-1\nbad-line-2\n";
    let err = parse_reader(InputFormat::Listenbrainz, "bad.listens", all_bad.as_bytes())
        .expect_err("all-corrupt file must fail");
    assert!(err.to_string().contains("0 valid events"));
}

#[test]
fn roundtrips_listenlog_canonical_csv_and_json_with_auto_sniff() {
    use crate::dto::{CanonicalListen, ExportConfig};
    use crate::exporters::{write_csv, write_json};
    use crate::model::ExportFormat;

    let listens = vec![CanonicalListen {
        id: 1,
        started_at_utc: 1_706_781_600,
        ms_played: Some(240_000),
        skipped: Some(false),
        artist: "Radiohead".to_string(),
        album: Some("OK Computer".to_string()),
        track: "Paranoid Android".to_string(),
        artist_norm: "radiohead".to_string(),
        track_norm: "paranoid android".to_string(),
        primary_source: SourceKind::Lastfm,
        source_count: 1,
        spotify_uri: None,
        yt_video_id: None,
        recording_mbid: Some("rec-1".to_string()),
        release_mbid: None,
        artist_mbid: None,
    }];

    let mut csv_buf = Vec::new();
    write_csv(
        &listens,
        &ExportConfig::for_format(ExportFormat::Csv),
        &mut csv_buf,
    )
    .expect("write csv");
    assert_eq!(sniff_format(&csv_buf), Some(InputFormat::ListenlogCsv));
    let csv_out = parse_reader(
        InputFormat::ListenlogCsv,
        "listenlog-lastfm.csv",
        csv_buf.as_slice(),
    )
    .expect("parse canonical csv");
    assert_eq!(csv_out.events.len(), 1);
    assert_eq!(csv_out.events[0].source, SourceKind::Lastfm);
    assert_eq!(csv_out.events[0].artist_raw, "Radiohead");
    assert_eq!(csv_out.events[0].recording_mbid.as_deref(), Some("rec-1"));

    let mut json_buf = Vec::new();
    write_json(
        &listens,
        &ExportConfig::for_format(ExportFormat::Json),
        &mut json_buf,
    )
    .expect("write json");
    assert_eq!(sniff_format(&json_buf), Some(InputFormat::ListenlogJson));
    let json_out = parse_reader(
        InputFormat::ListenlogJson,
        "listenlog-export.json",
        json_buf.as_slice(),
    )
    .expect("parse canonical json");
    assert_eq!(json_out.events.len(), 1);
    assert_eq!(
        csv_out.events[0].source_event_hash,
        json_out.events[0].source_event_hash
    );
}
