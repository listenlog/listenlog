mod cluster;
mod diagnostics;
pub mod fuzzy;

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::dto::{CanonicalListen, DedupeMatchSample, DeltaBucket, ReasonCount};
use crate::model::{DedupeConfig, MatchReason, RawEvent, SourceKind};
use cluster::{Cluster, materialize_cluster};
use diagnostics::compute_dedupe_diagnostics;
pub use fuzzy::jaro_winkler;

/// Durable manual override action stored in `dedupe_overrides`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../web/src/generated/"))]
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
#[derive(Debug, Clone, PartialEq)]
pub struct DedupeOutput {
    pub listens: Vec<MaterializedListen>,
    pub samples: Vec<DedupeMatchSample>,
    pub raw_events_scanned: u64,
    pub duplicates_merged: u64,
    pub reason_counts: Vec<ReasonCount>,
    pub delta_histogram: Vec<DeltaBucket>,
}

/// Runs the single deterministic deduplication algorithm over `events`.
///
/// Follows SPEC-ARCHITECTURE §5 and ADR-0004:
/// - Partitions by `(artist_norm, track_norm)` in deterministic order
/// - Sweeps in `(started_at_utc ASC, source.priority() ASC, id ASC)` order
/// - Enforces same-source repeat guard (`same_source_secs`)
/// - Optional paused-segment coalescing (`coalesce_paused_secs > 0`) for consecutive same-source splits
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
    let force_merge_ids: HashSet<i64> = overrides
        .iter()
        .filter(|ov| ov.action == OverrideAction::ForceMerge)
        .flat_map(|ov| [ov.raw_event_id_a, ov.raw_event_id_b])
        .collect();
    let coalesce_pairs = find_paused_coalesce_pairs(events, config.coalesce_paused_secs);
    let max_reach = config
        .window_secs
        .max(config.grace_secs)
        .max(config.coalesce_paused_secs)
        .max(config.same_source_secs)
        .max(0);

    let mut partitions: BTreeMap<(&str, &str), Vec<(usize, &RawEvent)>> = BTreeMap::new();
    for (idx, event) in events.iter().enumerate() {
        let key = if config.fuzzy_enabled {
            (event.artist_norm.as_str(), "")
        } else {
            (event.artist_norm.as_str(), event.track_norm.as_str())
        };
        partitions.entry(key).or_default().push((idx, event));
    }

    let mut materialized = Vec::new();
    let mut samples = Vec::new();

    for mut group in partitions.into_values() {
        group.sort_by_key(|&(_, e)| (e.started_at_utc, e.source.priority(), e.id.unwrap_or(0)));

        let mut clusters: Vec<Cluster<'_>> = Vec::new();
        let mut active: Vec<usize> = Vec::new();
        for (ev_idx, event) in group {
            let has_force_merge = event.id.is_some_and(|id| force_merge_ids.contains(&id));
            let min_end = event.started_at_utc.saturating_sub(max_reach);
            active.retain(|&idx| clusters[idx].max_effective_end >= min_end);

            let best = if has_force_merge {
                clusters
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, cluster)| {
                        cluster
                            .evaluate_candidate(
                                ev_idx,
                                event,
                                config,
                                &override_map,
                                &coalesce_pairs,
                            )
                            .map(|(reason, conf)| {
                                (idx, reason, conf, cluster.anchor_distance(event))
                            })
                    })
                    .min_by_key(|&(idx, _, _, dist)| (dist, idx))
            } else {
                active
                    .iter()
                    .filter_map(|&idx| {
                        let cluster = &clusters[idx];
                        cluster
                            .evaluate_candidate(
                                ev_idx,
                                event,
                                config,
                                &override_map,
                                &coalesce_pairs,
                            )
                            .map(|(reason, conf)| {
                                (idx, reason, conf, cluster.anchor_distance(event))
                            })
                    })
                    .min_by_key(|&(idx, _, _, dist)| (dist, idx))
            };

            if let Some((idx, reason, conf, _)) = best {
                clusters[idx].push(ev_idx, event, reason, conf);
            } else {
                let new_idx = clusters.len();
                clusters.push(Cluster::new(ev_idx, event));
                active.push(new_idx);
            }
        }

        for cluster in clusters {
            let (mat, cluster_samples) = materialize_cluster(cluster, config.same_source_secs);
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
    let (reason_counts, delta_histogram) = compute_dedupe_diagnostics(&materialized);

    DedupeOutput {
        listens: materialized,
        samples,
        raw_events_scanned,
        duplicates_merged,
        reason_counts,
        delta_histogram,
    }
}

/// Identifies consecutive same-source plays of the same track (with zero intervening plays of any
/// other track from that source) separated by `<= coalesce_paused_secs`.
fn find_paused_coalesce_pairs(
    events: &[RawEvent],
    coalesce_paused_secs: i64,
) -> HashSet<(usize, usize)> {
    let mut pairs = HashSet::new();
    if coalesce_paused_secs <= 0 {
        return pairs;
    }

    let mut by_source: BTreeMap<SourceKind, Vec<(usize, &RawEvent)>> = BTreeMap::new();
    for (idx, ev) in events.iter().enumerate() {
        by_source.entry(ev.source).or_default().push((idx, ev));
    }

    for mut list in by_source.into_values() {
        list.sort_by_key(|&(_, e)| (e.started_at_utc, e.id.unwrap_or(0)));
        for win in list.windows(2) {
            let (i_prev, prev) = win[0];
            let (i_next, next) = win[1];
            if prev.artist_norm != next.artist_norm || prev.track_norm != next.track_norm {
                continue;
            }
            let (Some(prev_ms), Some(_next_ms)) = (prev.ms_played, next.ms_played) else {
                continue;
            };
            let prev_end = prev
                .ended_at_utc
                .unwrap_or_else(|| prev.started_at_utc.saturating_add(prev_ms / 1000));
            let gap = next.started_at_utc - prev_end;
            if gap >= 0 && gap <= coalesce_paused_secs {
                let key = if i_prev <= i_next {
                    (i_prev, i_next)
                } else {
                    (i_next, i_prev)
                };
                pairs.insert(key);
            }
        }
    }

    pairs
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
mod tests;
