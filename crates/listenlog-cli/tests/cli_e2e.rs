use std::fs::File;
use std::io::Write;
use std::process::Command;

use serde_json::Value;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_listenlog")
}

#[test]
fn end_to_end_import_dedupe_export_stats_and_exit_codes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db = dir.path().join("test.sqlite");
    let sp_json = dir.path().join("Streaming_History_Audio_0.json");
    let yt_json = dir.path().join("watch-history.json");

    {
        let mut f = File::create(&sp_json).expect("create sp");
        f.write_all(
            br#"[
                {"ts":"2024-04-01T10:03:30Z","ms_played":210000,"master_metadata_track_name":"Time","master_metadata_album_artist_name":"Pink Floyd","master_metadata_album_album_name":"Dark Side","spotify_track_uri":"spotify:track:time","skipped":false},
                {"ts":"2024-04-01T11:00:10Z","ms_played":10000,"master_metadata_track_name":"Skip","master_metadata_album_artist_name":"Artist","master_metadata_album_album_name":null,"spotify_track_uri":null,"skipped":true}
            ]"#,
        )
        .expect("write sp");
    }
    {
        let mut f = File::create(&yt_json).expect("create yt");
        f.write_all(
            br#"[
                {"header":"YouTube Music","title":"Watched Time","titleUrl":"https://music.youtube.com/watch?v=v1","subtitles":[{"name":"Pink Floyd - Topic"}],"time":"2024-04-01T10:00:05Z"},
                {"header":"YouTube Music","title":"Watched Paranoid Android","titleUrl":"https://music.youtube.com/watch?v=v2","subtitles":[{"name":"Radiohead - Topic"}],"time":"2024-04-01T12:00:00Z"}
            ]"#,
        )
        .expect("write yt");
    }

    // 1. --dry-run must NOT create the SQLite DB file
    let dry = Command::new(bin())
        .args([
            "--db",
            db.to_str().expect("db"),
            "--json",
            "import",
            "--dry-run",
        ])
        .arg(&sp_json)
        .output()
        .expect("run dry import");
    assert!(dry.status.success());
    assert!(!db.exists(), "--dry-run must not create SQLite DB");

    // 2. Real import of both files -> auto-dedupe -> valid JSON on stdout
    let imp = Command::new(bin())
        .args(["--db", db.to_str().expect("db"), "--json", "import"])
        .arg(&sp_json)
        .arg(&yt_json)
        .output()
        .expect("run import");
    assert!(
        imp.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&imp.stderr)
    );
    let imp_val: Value = serde_json::from_slice(&imp.stdout).expect("valid import json");
    assert_eq!(imp_val["dedupe"]["raw_events_scanned"], 4);
    assert_eq!(imp_val["dedupe"]["canonical_listens"], 3);
    assert_eq!(imp_val["dedupe"]["duplicates_merged"], 1);

    // 3. --save-defaults + --dry-run must exit with code 2
    let bad_dedupe = Command::new(bin())
        .args([
            "--db",
            db.to_str().expect("db"),
            "dedupe",
            "--save-defaults",
            "--dry-run",
        ])
        .output()
        .expect("run bad dedupe");
    assert_eq!(bad_dedupe.status.code(), Some(2));

    // 4. --save-defaults without --dry-run succeeds
    let save_dedupe = Command::new(bin())
        .args([
            "--db",
            db.to_str().expect("db"),
            "--json",
            "dedupe",
            "--window-secs",
            "200",
            "--save-defaults",
        ])
        .output()
        .expect("run save dedupe");
    assert!(save_dedupe.status.success());
    let d_val: Value = serde_json::from_slice(&save_dedupe.stdout).expect("dedupe json");
    assert_eq!(d_val["defaults_saved"], true);

    // 5. Export Aurral single ZIP (keeps 210s Spotify + durationless YT Music, drops 10s skip)
    let out_zip = dir.path().join("aurral.zip");
    let exp = Command::new(bin())
        .args([
            "--db",
            db.to_str().expect("db"),
            "--json",
            "export",
            "--format",
            "aurral",
            "-o",
            out_zip.to_str().expect("zip"),
        ])
        .output()
        .expect("run export");
    assert!(exp.status.success());
    let e_val: Value = serde_json::from_slice(&exp.stdout).expect("export json");
    assert_eq!(e_val["listens_exported"], 2);

    // Re-running without --force exits 1; with --force exits 0
    let exp_dup = Command::new(bin())
        .args([
            "--db",
            db.to_str().expect("db"),
            "export",
            "--format",
            "aurral",
            "-o",
            out_zip.to_str().expect("zip"),
        ])
        .output()
        .expect("run export dup");
    assert_eq!(exp_dup.status.code(), Some(1));

    let exp_force = Command::new(bin())
        .args([
            "--db",
            db.to_str().expect("db"),
            "export",
            "--format",
            "aurral",
            "--force",
            "-o",
            out_zip.to_str().expect("zip"),
        ])
        .output()
        .expect("run export force");
    assert!(exp_force.status.success());

    // 6. Stats --json returns valid LibraryStats
    let st = Command::new(bin())
        .args(["--db", db.to_str().expect("db"), "--json", "stats"])
        .output()
        .expect("run stats");
    assert!(st.status.success());
    let s_val: Value = serde_json::from_slice(&st.stdout).expect("stats json");
    assert_eq!(s_val["raw_events"], 4);
    assert_eq!(s_val["canonical_listens"], 3);

    // 7. Query requires explicit subcommand (bare `query` exits 2)
    let bare_q = Command::new(bin())
        .args(["--db", db.to_str().expect("db"), "query"])
        .output()
        .expect("run bare query");
    assert_eq!(bare_q.status.code(), Some(2));

    let q = Command::new(bin())
        .args([
            "--db",
            db.to_str().expect("db"),
            "--json",
            "query",
            "plays",
            "--artist",
            "radio",
            "--limit",
            "10",
        ])
        .output()
        .expect("run query plays");
    assert!(q.status.success());
    let q_val: Value = serde_json::from_slice(&q.stdout).expect("query json");
    assert_eq!(q_val.as_array().expect("array").len(), 1);
    assert_eq!(q_val[0]["artist"], "Radiohead");
    let listen_id = q_val[0]["id"].as_i64().expect("listen id");

    let q_tracks = Command::new(bin())
        .args([
            "--db",
            db.to_str().expect("db"),
            "--json",
            "query",
            "tracks",
        ])
        .output()
        .expect("run query tracks");
    assert!(q_tracks.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&q_tracks.stdout)
            .expect("tracks json")
            .as_array()
            .expect("array")
            .len(),
        3
    );

    let q_artists = Command::new(bin())
        .args([
            "--db",
            db.to_str().expect("db"),
            "--json",
            "query",
            "artists",
        ])
        .output()
        .expect("run query artists");
    assert!(q_artists.status.success());

    let q_sources = Command::new(bin())
        .args([
            "--db",
            db.to_str().expect("db"),
            "--json",
            "query",
            "sources",
            &listen_id.to_string(),
        ])
        .output()
        .expect("run query sources");
    assert!(q_sources.status.success());
    let prov: Value = serde_json::from_slice(&q_sources.stdout).expect("sources json");
    assert_eq!(prov["sources"].as_array().expect("sources").len(), 1);

    // 8. Doctor passes cleanly with exit code 0
    let doc = Command::new(bin())
        .args(["--db", db.to_str().expect("db"), "--json", "doctor"])
        .output()
        .expect("run doctor");
    assert!(doc.status.success());
    let doc_val: Value = serde_json::from_slice(&doc.stdout).expect("doctor json");
    assert_eq!(doc_val["ok"], true);
    assert_eq!(doc_val["orphaned_raw_events"], 0);
    assert_eq!(doc_val["stale_running_batches"], 0);

    // 9. Sync validation: Koito without --base-url exits with code 2
    let bad_sync = Command::new(bin())
        .args([
            "--db",
            db.to_str().expect("db"),
            "sync",
            "koito",
            "--user",
            "u",
        ])
        .output()
        .expect("run bad sync");
    assert_eq!(bad_sync.status.code(), Some(2));
}

#[test]
fn sync_koito_against_mock_http_commits_checkpoint_and_dedupes() {
    use std::io::Read;
    use std::net::TcpListener;
    use std::thread;

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock");
    let addr = listener.local_addr().expect("addr");
    let server = thread::spawn(move || {
        let pages = [
            r#"{"payload":{"listens":[{"listened_at":1700000500,"track_metadata":{"artist_name":"Pink Floyd","track_name":"Dogs","release_name":"Animals","additional_info":{"duration_ms":210000}}}]}}"#,
            r#"{"payload":{"listens":[]}}"#,
        ];
        for body in pages {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });

    let dir = tempfile::tempdir().expect("tempdir");
    let db = dir.path().join("sync.sqlite");
    let out = Command::new(bin())
        .args([
            "--db",
            db.to_str().expect("db"),
            "--json",
            "sync",
            "koito",
            "--user",
            "colin",
            "--base-url",
            &format!("http://{addr}"),
        ])
        .output()
        .expect("run sync");
    server.join().expect("server");

    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let val: Value = serde_json::from_slice(&out.stdout).expect("sync json");
    assert_eq!(val["events_inserted"], 1);
    assert_eq!(val["backfill_complete"], true);
    assert_eq!(val["dedupe"]["canonical_listens"], 1);
}
