use std::fs::File;
use std::io::{Read, Write};

use listenlog_core::dto::{CanonicalListen, ExportConfig};
use listenlog_core::{ExportFormat, NoopProgressSink, SourceKind};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::{IoError, SourceHint, discover_input_files, parse_input_path, write_export_file};

#[test]
fn parses_spotify_zip_and_skips_noise_entries() {
    let dir = tempfile::tempdir().expect("tempdir");
    let zip_path = dir.path().join("my_spotify_data_1.zip");

    {
        let file = File::create(&zip_path).expect("create zip");
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default();

        zip.start_file("ReadMeFirst.pdf", opts).expect("readme");
        zip.write_all(b"%PDF-1.4").expect("write pdf");

        zip.start_file("Streaming_History_Video_0.json", opts)
            .expect("video");
        zip.write_all(b"[]").expect("write video");

        zip.start_file("Spotify Account Data/StreamingHistory_podcast_0.json", opts)
            .expect("podcast");
        zip.write_all(br#"[{"endTime":"2024-03-01 10:00","podcastName":"Pod","episodeName":"Ep1","msPlayed":60000}]"#)
            .expect("write podcast");

        zip.start_file(
            "Spotify Extended Streaming History/Streaming_History_Audio_0.json",
            opts,
        )
        .expect("audio");
        zip.write_all(
            br#"[{"ts":"2024-03-01T10:03:00Z","ms_played":180000,"master_metadata_track_name":"Time","master_metadata_album_artist_name":"Pink Floyd","master_metadata_album_album_name":"Dark Side","spotify_track_uri":"spotify:track:time","skipped":false}]"#,
        )
        .expect("write audio");
        zip.finish().expect("finish zip");
    }

    let discovered = discover_input_files(&[dir.path().to_path_buf()]).expect("discover");
    assert_eq!(discovered.len(), 1);

    let batches =
        parse_input_path(&discovered[0], SourceHint::Auto, &NoopProgressSink).expect("parse zip");
    assert_eq!(batches.len(), 1);
    assert_eq!(batches[0].source, SourceKind::SpotifyExtended);
    assert_eq!(batches[0].outcome.events.len(), 1);
    assert!(batches[0].outcome.skipped >= 2);
}

#[test]
fn unrecognized_standalone_file_errors() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bad = dir.path().join("random.txt");
    std::fs::write(&bad, "hello world").expect("write");

    let err = parse_input_path(&bad, SourceHint::Auto, &NoopProgressSink)
        .expect_err("must fail on unrecognized file");
    assert!(matches!(err, IoError::UnrecognizedFormat(_)));
}

#[test]
fn writes_aurral_single_zip_atomically_and_respects_force_flag() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out_zip = dir.path().join("aurral_export.zip");

    let listens = vec![CanonicalListen {
        id: 1,
        started_at_utc: 1_700_000_000,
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
        yt_video_id: Some("vid1".to_string()),
        recording_mbid: None,
        release_mbid: None,
        artist_mbid: None,
    }];

    let cfg = ExportConfig::for_format(ExportFormat::Aurral);
    let report = write_export_file(&listens, &cfg, &out_zip, false, &NoopProgressSink)
        .expect("write aurral zip");
    assert_eq!(report.listens_exported, 1);
    assert_eq!(report.chunks_written, 1);

    // Without --force, refuses to overwrite.
    let err = write_export_file(&listens, &cfg, &out_zip, false, &NoopProgressSink)
        .expect_err("must refuse overwrite");
    assert!(matches!(err, IoError::OutputExists(_)));

    // With --force, succeeds and produces a valid ZIP with full Spotify JSON keyset.
    write_export_file(&listens, &cfg, &out_zip, true, &NoopProgressSink)
        .expect("overwrite with force");

    let mut archive = ZipArchive::new(File::open(&out_zip).expect("open zip")).expect("zip");
    let mut entry = archive
        .by_name("Spotify Extended Streaming History/Streaming_History_Audio_0.json")
        .expect("audio entry");
    let mut text = String::new();
    entry.read_to_string(&mut text).expect("read json");
    assert!(text.contains("\"ms_played\": 180000"));
    assert!(text.contains("\"incognito_mode\": false"));
}

#[test]
fn listenbrainz_auto_wraps_zip_when_output_ends_with_zip() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out_zip = dir.path().join("lb_export.zip");

    let listens = vec![CanonicalListen {
        id: 1,
        started_at_utc: 1_700_000_000,
        ms_played: Some(200_000),
        skipped: Some(false),
        artist: "Pink Floyd".to_string(),
        album: Some("Animals".to_string()),
        track: "Dogs".to_string(),
        artist_norm: "pink floyd".to_string(),
        track_norm: "dogs".to_string(),
        primary_source: SourceKind::SpotifyExtended,
        source_count: 1,
        spotify_uri: None,
        yt_video_id: None,
        recording_mbid: None,
        release_mbid: None,
        artist_mbid: None,
    }];

    let cfg = ExportConfig::for_format(ExportFormat::Listenbrainz);
    let report = write_export_file(&listens, &cfg, &out_zip, false, &NoopProgressSink)
        .expect("write lb zip");
    assert_eq!(report.listens_exported, 1);

    let mut archive = ZipArchive::new(File::open(&out_zip).expect("open")).expect("zip");
    let mut entry = archive.by_name("listens.jsonl").expect("listens.jsonl");
    let mut text = String::new();
    entry.read_to_string(&mut text).expect("read");
    assert!(text.contains("\"listened_at\":1700000000"));
}
