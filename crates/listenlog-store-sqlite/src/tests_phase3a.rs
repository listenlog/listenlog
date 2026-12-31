use listenlog_core::dto::ExportConfig;
use listenlog_core::parsers::{InputFormat, parse_reader};
use listenlog_core::{DedupeConfig, ExportFormat, NoopProgressSink, SourceKind};

use crate::{
    CURRENT_SCHEMA_VERSION, ConnectionProfile, KeysetCursor, ListenPageFilter, ListenSortOrder,
    SqliteStore,
};

#[test]
fn connection_profile_read_only_and_migration_0002_work() {
    let dir = tempfile::tempdir().expect("tempdir");
    let db_path = dir.path().join("server.sqlite");

    let mut writer =
        SqliteStore::open_with_profile(&db_path, ConnectionProfile::ServerWriter).expect("writer");
    assert_eq!(
        writer.schema_version().expect("ver"),
        CURRENT_SCHEMA_VERSION
    );
    let writer_cache: i32 = writer
        .conn
        .pragma_query_value(None, "cache_size", |r| r.get(0))
        .expect("cache");
    assert_eq!(writer_cache, -4000);

    let reader = SqliteStore::open_read_only(&db_path).expect("reader");
    let reader_cache: i32 = reader
        .conn
        .pragma_query_value(None, "cache_size", |r| r.get(0))
        .expect("cache");
    assert_eq!(reader_cache, -2000);
    let query_only: i32 = reader
        .conn
        .pragma_query_value(None, "query_only", |r| r.get(0))
        .expect("query_only");
    assert_eq!(query_only, 1);

    // Verify 0002 dropped idx_listens_started_at and created idx_listens_started_id.
    let old_idx: i64 = reader
        .conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='idx_listens_started_at'",
            [],
            |r| r.get(0),
        )
        .expect("old idx");
    assert_eq!(old_idx, 0);
    let new_idx: i64 = reader
        .conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='idx_listens_started_id'",
            [],
            |r| r.get(0),
        )
        .expect("new idx");
    assert_eq!(new_idx, 1);

    // Verify stale batch recovery + chunked import + keyset pagination + monthly coverage.
    writer
        .conn
        .execute(
            "INSERT INTO import_batches (source, origin, started_at_utc, status) VALUES ('lastfm', 'crashed', 100, 'running')",
            [],
        )
        .expect("insert stale");
    assert_eq!(writer.mark_stale_running_batches_failed().expect("mark"), 1);

    let csv = concat!(
        "artist,album,track,date\n",
        "Radiohead,OK Computer,Airbag,01 Jan 2024 10:00\n",
        "Radiohead,OK Computer,Paranoid Android,15 Jan 2024 11:00\n",
        "Boards of Canada,Geogaddi,Music Is Math,02 Feb 2024 12:00\n",
    );
    let parsed = parse_reader(InputFormat::LastfmCsv, "hist.csv", csv.as_bytes()).expect("parse");
    let report = writer
        .record_import_batch_chunked(
            SourceKind::Lastfm,
            "hist.csv",
            &parsed.events,
            0,
            &[],
            500,
            &NoopProgressSink,
        )
        .expect("chunked import");
    assert_eq!(report.events_inserted, 3);
    assert_eq!(writer.count_orphaned_raw_events().expect("orphans"), 3);

    writer
        .run_dedupe(DedupeConfig::default(), false, false, 0, &NoopProgressSink)
        .expect("dedupe");
    assert_eq!(writer.count_orphaned_raw_events().expect("orphans"), 0);
    assert_eq!(reader.query_health_counts().expect("counts"), (3, 3));

    // Keyset pagination DESC (limit 2 -> page 1 has 2 + cursor, page 2 has 1 + no cursor).
    let p1 = reader
        .query_listens_page(&ListenPageFilter {
            limit: 2,
            sort: ListenSortOrder::StartedAtDesc,
            ..Default::default()
        })
        .expect("p1");
    assert_eq!(p1.items.len(), 2);
    assert!(p1.has_more);
    let cur = KeysetCursor::decode(p1.next_cursor.as_deref().expect("cursor")).expect("decode");
    let p2 = reader
        .query_listens_page(&ListenPageFilter {
            limit: 2,
            sort: ListenSortOrder::StartedAtDesc,
            cursor: Some(cur),
            ..Default::default()
        })
        .expect("p2");
    assert_eq!(p2.items.len(), 1);
    assert!(!p2.has_more);

    // Export keyset chunking (limit 2 -> 2 then 1).
    let exp_cfg = ExportConfig::for_format(ExportFormat::Json);
    let e1 = reader
        .query_listens_for_export_page(&exp_cfg, None, 2)
        .expect("e1");
    assert_eq!(e1.len(), 2);
    let last = e1.last().expect("last");
    let e2 = reader
        .query_listens_for_export_page(&exp_cfg, Some((last.started_at_utc, last.id)), 2)
        .expect("e2");
    assert_eq!(e2.len(), 1);

    // Monthly coverage histogram (2024-01: 2, 2024-02: 1).
    let stats = reader.query_stats(None, None, 5).expect("stats");
    assert_eq!(stats.monthly_coverage.len(), 2);
    assert_eq!(stats.monthly_coverage[0].month, "2024-01");
    assert_eq!(stats.monthly_coverage[0].count, 2);
    assert_eq!(stats.monthly_coverage[1].month, "2024-02");
    assert_eq!(stats.monthly_coverage[1].count, 1);
}
