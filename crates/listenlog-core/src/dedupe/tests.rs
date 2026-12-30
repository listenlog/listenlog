use super::{DedupeOverride, OverrideAction, deduplicate};
use crate::model::{DedupeConfig, MatchReason, RawEvent, SourceKind};
use crate::normalize::normalize_key;

fn make_event(
    id: i64,
    source: SourceKind,
    started_at_utc: i64,
    ended_at_utc: Option<i64>,
    ms_played: Option<i64>,
) -> RawEvent {
    RawEvent {
        id: Some(id),
        source,
        source_event_hash: format!("hash-{id}"),
        started_at_utc,
        ended_at_utc,
        ms_played,
        skipped: Some(false),
        artist_raw: "Pink Floyd".to_string(),
        album_raw: Some("Animals".to_string()),
        track_raw: "Dogs".to_string(),
        artist_norm: normalize_key("Pink Floyd"),
        track_norm: normalize_key("Dogs"),
        spotify_uri: (source == SourceKind::SpotifyExtended)
            .then(|| "spotify:track:dogs".to_string()),
        yt_video_id: (source == SourceKind::YtMusic).then(|| "yt123".to_string()),
        recording_mbid: (source == SourceKind::Listenbrainz).then(|| "mbid-rec-1".to_string()),
        release_mbid: None,
        artist_mbid: None,
    }
}

#[test]
fn paused_long_spotify_track_merges_with_start_and_delayed_point_scrobbles() {
    let events = vec![
        make_event(
            1,
            SourceKind::SpotifyExtended,
            1_000,
            Some(1_600),
            Some(600_000),
        ),
        make_event(2, SourceKind::Lastfm, 1_015, None, None),
        make_event(3, SourceKind::Listenbrainz, 1_580, None, Some(600_000)),
    ];
    let out = deduplicate(&events, &[], DedupeConfig::default(), 10);
    assert_eq!(out.listens.len(), 1);
    assert_eq!(out.duplicates_merged, 2);
    assert_eq!(
        out.listens[0].listen.primary_source,
        SourceKind::SpotifyExtended
    );
    assert_eq!(
        out.listens[0].listen.recording_mbid.as_deref(),
        Some("mbid-rec-1")
    );
    assert!(
        out.listens[0]
            .sources
            .iter()
            .any(|s| s.raw_event_id == 2 && s.match_reason == MatchReason::IntervalWindow)
    );
}

#[test]
fn back_to_back_plays_from_two_sources_do_not_chain() {
    let events = vec![
        make_event(1, SourceKind::Lastfm, 1_000, None, None),
        make_event(2, SourceKind::Listenbrainz, 1_010, None, None),
        make_event(3, SourceKind::Lastfm, 1_200, None, None),
        make_event(4, SourceKind::Listenbrainz, 1_210, None, None),
    ];
    let out = deduplicate(&events, &[], DedupeConfig::default(), 10);
    assert_eq!(out.listens.len(), 2);
    assert_eq!(out.duplicates_merged, 2);
}

#[test]
fn same_source_repeat_outside_guard_is_not_merged() {
    let events = vec![
        make_event(1, SourceKind::Lastfm, 1_000, None, None),
        make_event(2, SourceKind::Lastfm, 1_120, None, None),
    ];
    let out = deduplicate(&events, &[], DedupeConfig::default(), 10);
    assert_eq!(out.listens.len(), 2);
}

#[test]
fn same_source_double_scrobble_within_guard_is_merged() {
    let events = vec![
        make_event(1, SourceKind::Lastfm, 1_000, None, None),
        make_event(2, SourceKind::Lastfm, 1_003, None, None),
    ];
    let out = deduplicate(&events, &[], DedupeConfig::default(), 10);
    assert_eq!(out.listens.len(), 1);
}

#[test]
fn manual_overrides_force_split_and_force_merge() {
    let events = vec![
        make_event(1, SourceKind::Lastfm, 1_000, None, None),
        make_event(2, SourceKind::Listenbrainz, 1_010, None, None),
        make_event(3, SourceKind::YtMusic, 2_000, None, None),
    ];
    let overrides = vec![
        DedupeOverride {
            raw_event_id_a: 1,
            raw_event_id_b: 2,
            action: OverrideAction::ForceSplit,
        },
        DedupeOverride {
            raw_event_id_a: 1,
            raw_event_id_b: 3,
            action: OverrideAction::ForceMerge,
        },
    ];
    let out = deduplicate(&events, &overrides, DedupeConfig::default(), 10);
    assert_eq!(out.listens.len(), 2);
    let merged = out
        .listens
        .iter()
        .find(|m| m.sources.len() == 2)
        .expect("events 1 and 3 merged");
    assert!(
        merged
            .sources
            .iter()
            .any(|s| s.raw_event_id == 3 && s.match_reason == MatchReason::Manual)
    );
}

#[test]
fn paused_segment_coalescing_sums_ms_when_no_intervening_tracks() {
    let seg1 = make_event(
        1,
        SourceKind::SpotifyExtended,
        1_000,
        Some(1_091),
        Some(91_538),
    );
    let seg2 = make_event(
        2,
        SourceKind::SpotifyExtended,
        1_960,
        Some(2_111),
        Some(151_591),
    );

    // Off by default -> 2 separate listens
    let off = deduplicate(
        &[seg1.clone(), seg2.clone()],
        &[],
        DedupeConfig::default(),
        10,
    );
    assert_eq!(off.listens.len(), 2);

    // Opt-in 30 min gap -> 1 listen with summed duration (91_538 + 151_591 = 243_129)
    let cfg = DedupeConfig {
        coalesce_paused_secs: 1_800,
        ..DedupeConfig::default()
    };
    let on = deduplicate(&[seg1.clone(), seg2.clone()], &[], cfg, 10);
    assert_eq!(on.listens.len(), 1);
    assert_eq!(on.listens[0].listen.ms_played, Some(243_129));
    assert_eq!(on.listens[0].sources.len(), 2);

    // With an intervening track in between -> NOT coalesced!
    let mut other = make_event(
        3,
        SourceKind::SpotifyExtended,
        1_300,
        Some(1_500),
        Some(200_000),
    );
    other.track_raw = "Yellow".to_string();
    other.track_norm = normalize_key("Yellow");
    let with_intervening = deduplicate(&[seg1, other, seg2], &[], cfg, 10);
    assert_eq!(with_intervening.listens.len(), 3);
}

#[test]
fn opt_in_fuzzy_matching_merges_near_titles_and_reports_confidence() {
    let mut e1 = make_event(
        1,
        SourceKind::SpotifyExtended,
        1_000,
        Some(1_210),
        Some(210_000),
    );
    e1.artist_raw = "Radiohead".to_string();
    e1.artist_norm = normalize_key("Radiohead");
    e1.track_raw = "Paranoid Android".to_string();
    e1.track_norm = normalize_key("Paranoid Android");

    let mut e2 = make_event(2, SourceKind::Lastfm, 1_010, None, None);
    e2.artist_raw = "Radiohead".to_string();
    e2.artist_norm = normalize_key("Radiohead");
    e2.track_raw = "Paranoid Androyd".to_string();
    e2.track_norm = normalize_key("Paranoid Androyd");

    let mut e3 = make_event(3, SourceKind::YtMusic, 1_015, None, None);
    e3.artist_raw = "Radiohead".to_string();
    e3.artist_norm = normalize_key("Radiohead");
    e3.track_raw = "Karma Police".to_string();
    e3.track_norm = normalize_key("Karma Police");

    // Off by default -> 3 listens
    let off = deduplicate(
        &[e1.clone(), e2.clone(), e3.clone()],
        &[],
        DedupeConfig::default(),
        10,
    );
    assert_eq!(off.listens.len(), 3);

    // On with threshold 0.88 -> e1 & e2 merge with FuzzyWindow + confidence, e3 stays separate
    let cfg = DedupeConfig {
        fuzzy_enabled: true,
        fuzzy_threshold: 0.88,
        ..DedupeConfig::default()
    };
    let on = deduplicate(&[e1, e2, e3], &[], cfg, 10);
    assert_eq!(on.listens.len(), 2);
    assert_eq!(on.samples.len(), 1);
    assert_eq!(on.samples[0].match_reason, MatchReason::FuzzyWindow);
    assert!(on.samples[0].confidence.expect("confidence") >= 0.88);
}
