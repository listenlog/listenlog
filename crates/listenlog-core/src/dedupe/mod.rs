mod cluster;

use std::collections::{BTreeMap, HashMap};

use crate::dto::{CanonicalListen, DedupeMatchSample};
use crate::model::{DedupeConfig, MatchReason, RawEvent};
use cluster::{Cluster, materialize_cluster};

/// Durable manual override action stored in `dedupe_overrides`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OverrideAction {
    ForceMerge,
    ForceSplit,
}

/// Pairwise override rule between two `raw_events` IDs (`raw_event_id_a < raw_event_id_b`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DedupeOverride {
    pub raw_event_id_a: i64,
    pub raw_event_id_b: i64,
    pub action: OverrideAction,
}

/// Provenance edge linking a `raw_event` into a materialized canonical listen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListenSourceLink {
    pub raw_event_id: i64,
    pub match_reason: MatchReason,
    pub delta_secs: i64,
}

/// Single materialized canonical listen plus all contributing raw provenance rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterializedListen {
    pub listen: CanonicalListen,
    pub sources: Vec<ListenSourceLink>,
}

/// Complete deterministic output of the pure deduplication engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DedupeOutput {
    pub listens: Vec<MaterializedListen>,
    pub samples: Vec<DedupeMatchSample>,
    pub raw_events_scanned: u64,
    pub duplicates_merged: u64,
}

/// Runs the single deterministic deduplication algorithm over `events`.
///
/// Follows SPEC-ARCHITECTURE §5 and ADR-0004:
/// - Partitions by `(artist_norm, track_norm)` in deterministic order
/// - Sweeps in `(started_at_utc ASC, source.priority() ASC, id ASC)` order
/// - Enforces same-source repeat guard (`same_source_secs`)
/// - Interval-anchored matching (`[start - grace, end + grace]`) for interval-vs-point
/// - Complete-linkage window (`window_secs`) for point-vs-point and interval-vs-interval
/// - Applies `dedupe_overrides` (`ForceMerge` / `ForceSplit`) deterministically
#[must_use]
pub fn deduplicate(
    events: &[RawEvent],
    overrides: &[DedupeOverride],
    config: DedupeConfig,
    max_samples: usize,
) -> DedupeOutput {
    let override_map = build_override_map(overrides);

    let mut partitions: BTreeMap<(&str, &str), Vec<&RawEvent>> = BTreeMap::new();
    for event in events {
        partitions
            .entry((event.artist_norm.as_str(), event.track_norm.as_str()))
            .or_default()
            .push(event);
    }

    let mut materialized = Vec::new();
    let mut samples = Vec::new();

    for mut group in partitions.into_values() {
        group.sort_by_key(|e| (e.started_at_utc, e.source.priority(), e.id.unwrap_or(0)));

        let mut clusters: Vec<Cluster<'_>> = Vec::new();
        for event in group {
            let best = clusters
                .iter()
                .enumerate()
                .filter_map(|(idx, cluster)| {
                    cluster
                        .evaluate_candidate(event, config, &override_map)
                        .map(|reason| (idx, reason, cluster.anchor_distance(event)))
                })
                .min_by_key(|&(idx, _, dist)| (dist, idx));

            if let Some((idx, reason, _)) = best {
                clusters[idx].push(event, reason);
            } else {
                clusters.push(Cluster::new(event));
            }
        }

        for cluster in clusters {
            let (mat, cluster_samples) = materialize_cluster(cluster);
            for sample in cluster_samples {
                if samples.len() < max_samples {
                    samples.push(sample);
                }
            }
            materialized.push(mat);
        }
    }

    materialized.sort_by(|a, b| {
        (
            a.listen.started_at_utc,
            a.listen.primary_source.priority(),
            &a.listen.artist_norm,
            &a.listen.track_norm,
        )
            .cmp(&(
                b.listen.started_at_utc,
                b.listen.primary_source.priority(),
                &b.listen.artist_norm,
                &b.listen.track_norm,
            ))
    });

    let raw_events_scanned = events.len() as u64;
    let canonical_count = materialized.len() as u64;
    let duplicates_merged = raw_events_scanned.saturating_sub(canonical_count);

    DedupeOutput {
        listens: materialized,
        samples,
        raw_events_scanned,
        duplicates_merged,
    }
}

fn build_override_map(overrides: &[DedupeOverride]) -> HashMap<(i64, i64), OverrideAction> {
    let mut map = HashMap::with_capacity(overrides.len());
    for ov in overrides {
        let key = if ov.raw_event_id_a <= ov.raw_event_id_b {
            (ov.raw_event_id_a, ov.raw_event_id_b)
        } else {
            (ov.raw_event_id_b, ov.raw_event_id_a)
        };
        map.insert(key, ov.action);
    }
    map
}

#[cfg(test)]
mod tests {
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
        // Two plays of a 150s song: t=0 and t=200, each logged by Last.fm and ListenBrainz.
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
}
