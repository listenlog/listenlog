use std::collections::{HashMap, HashSet};

use crate::dto::{CanonicalListen, DedupeMatchSample};
use crate::model::{DedupeConfig, MatchReason, RawEvent};

use super::fuzzy::jaro_winkler;
use super::{ListenSourceLink, MaterializedListen, OverrideAction};

pub(super) struct ClusterMember<'a> {
    pub index: usize,
    pub event: &'a RawEvent,
    pub match_reason: MatchReason,
    pub confidence: Option<f64>,
}

pub(super) struct Cluster<'a> {
    pub members: Vec<ClusterMember<'a>>,
    pub min_started_at: i64,
    pub max_started_at: i64,
    pub max_effective_end: i64,
    pub anchor_started_at: i64,
}

impl<'a> Cluster<'a> {
    pub(super) fn new(index: usize, event: &'a RawEvent) -> Self {
        let eff_end = event.ended_at_utc.unwrap_or(event.started_at_utc);
        Self {
            members: vec![ClusterMember {
                index,
                event,
                match_reason: MatchReason::Primary,
                confidence: None,
            }],
            min_started_at: event.started_at_utc,
            max_started_at: event.started_at_utc,
            max_effective_end: eff_end,
            anchor_started_at: event.started_at_utc,
        }
    }

    pub(super) fn push(
        &mut self,
        index: usize,
        event: &'a RawEvent,
        match_reason: MatchReason,
        confidence: Option<f64>,
    ) {
        self.min_started_at = self.min_started_at.min(event.started_at_utc);
        self.max_started_at = self.max_started_at.max(event.started_at_utc);
        let eff_end = event.ended_at_utc.unwrap_or(event.started_at_utc);
        self.max_effective_end = self.max_effective_end.max(eff_end);
        self.members.push(ClusterMember {
            index,
            event,
            match_reason,
            confidence,
        });
    }

    pub(super) fn anchor_distance(&self, event: &RawEvent) -> i64 {
        (event.started_at_utc - self.anchor_started_at).abs()
    }

    pub(super) fn evaluate_candidate(
        &self,
        cand_index: usize,
        candidate: &RawEvent,
        config: DedupeConfig,
        overrides: &HashMap<(i64, i64), OverrideAction>,
        coalesce_pairs: &HashSet<(usize, usize)>,
    ) -> Option<(MatchReason, Option<f64>)> {
        let mut forced_merge = false;
        if let Some(cand_id) = candidate.id {
            for m in &self.members {
                if let Some(member_id) = m.event.id {
                    let key = if cand_id <= member_id {
                        (cand_id, member_id)
                    } else {
                        (member_id, cand_id)
                    };
                    match overrides.get(&key) {
                        Some(OverrideAction::ForceSplit) => return None,
                        Some(OverrideAction::ForceMerge) => forced_merge = true,
                        None => {}
                    }
                }
            }
        }
        if forced_merge {
            return Some((MatchReason::Manual, None));
        }

        // Track title equality or opt-in Jaro-Winkler fuzzy similarity.
        let anchor_track = self.members[0].event.track_norm.as_str();
        let fuzzy_confidence = if candidate.track_norm == anchor_track {
            None
        } else if config.fuzzy_enabled {
            let sim = jaro_winkler(&candidate.track_norm, anchor_track);
            if sim >= config.fuzzy_threshold {
                Some(sim)
            } else {
                return None;
            }
        } else {
            return None;
        };

        // Check opt-in paused-segment coalescing for consecutive same-source splits.
        if fuzzy_confidence.is_none() && !coalesce_pairs.is_empty() {
            let is_coalesced_segment = self.members.iter().any(|m| {
                if m.event.source != candidate.source {
                    return false;
                }
                let key = if m.index <= cand_index {
                    (m.index, cand_index)
                } else {
                    (cand_index, m.index)
                };
                coalesce_pairs.contains(&key)
            });
            if is_coalesced_segment {
                return Some((MatchReason::IntervalWindow, None));
            }
        }

        // Same-source repeat guard: prevent merging genuine back-to-back plays from same source.
        for m in &self.members {
            if m.event.source == candidate.source
                && (candidate.started_at_utc - m.event.started_at_utc).abs()
                    > config.same_source_secs
            {
                return None;
            }
        }

        let has_cluster_interval = self.members.iter().any(|m| m.event.ended_at_utc.is_some());

        let base_reason = match (candidate.ended_at_utc, has_cluster_interval) {
            (None, true) => {
                let in_envelope = self.members.iter().any(|m| {
                    if let Some(end) = m.event.ended_at_utc {
                        point_in_interval(
                            candidate.started_at_utc,
                            m.event.started_at_utc,
                            end,
                            config.grace_secs,
                        )
                    } else {
                        false
                    }
                });
                in_envelope.then_some(MatchReason::IntervalWindow)
            }
            (Some(cand_end), false) => {
                let all_points_fit = self.members.iter().all(|m| {
                    point_in_interval(
                        m.event.started_at_utc,
                        candidate.started_at_utc,
                        cand_end,
                        config.grace_secs,
                    )
                });
                all_points_fit.then_some(MatchReason::IntervalWindow)
            }
            (None, false) | (Some(_), true) => {
                let new_min = self.min_started_at.min(candidate.started_at_utc);
                let new_max = self.max_started_at.max(candidate.started_at_utc);
                ((new_max - new_min) <= config.window_secs).then_some(MatchReason::ExactWindow)
            }
        }?;

        if let Some(conf) = fuzzy_confidence {
            Some((MatchReason::FuzzyWindow, Some(conf)))
        } else {
            Some((base_reason, None))
        }
    }
}

fn point_in_interval(point: i64, start: i64, end: i64, grace_secs: i64) -> bool {
    let lo = start.saturating_sub(grace_secs);
    let hi = end.saturating_add(grace_secs);
    point >= lo && point <= hi
}

pub(super) fn materialize_cluster(
    mut cluster: Cluster<'_>,
    same_source_secs: i64,
) -> (MaterializedListen, Vec<DedupeMatchSample>) {
    cluster.members.sort_by_key(|m| {
        (
            m.event.source.priority(),
            m.event.started_at_utc,
            m.event.id.unwrap_or(0),
        )
    });

    let primary = cluster.members[0].event;
    let album = cluster.members.iter().find_map(|m| {
        m.event
            .album_raw
            .as_ref()
            .filter(|s| !s.is_empty())
            .cloned()
    });

    // Sum `ms_played` across coalesced same-source paused segments (distinct timestamps beyond
    // `same_source_secs`) from the primary source; otherwise take highest-priority non-null duration.
    let primary_segments: Vec<&RawEvent> = cluster
        .members
        .iter()
        .map(|m| m.event)
        .filter(|e| e.source == primary.source && e.ms_played.is_some())
        .collect();
    let ms_played = if primary_segments.len() > 1
        && primary_segments
            .windows(2)
            .any(|w| (w[1].started_at_utc - w[0].started_at_utc).abs() > same_source_secs)
    {
        Some(
            primary_segments
                .iter()
                .filter_map(|e| e.ms_played)
                .fold(0i64, i64::saturating_add),
        )
    } else {
        cluster.members.iter().find_map(|m| m.event.ms_played)
    };

    let skipped = cluster.members.iter().find_map(|m| m.event.skipped);
    let spotify_uri = cluster
        .members
        .iter()
        .find_map(|m| m.event.spotify_uri.clone());
    let yt_video_id = cluster
        .members
        .iter()
        .find_map(|m| m.event.yt_video_id.clone());
    let recording_mbid = cluster
        .members
        .iter()
        .find_map(|m| m.event.recording_mbid.clone());
    let release_mbid = cluster
        .members
        .iter()
        .find_map(|m| m.event.release_mbid.clone());
    let artist_mbid = cluster
        .members
        .iter()
        .find_map(|m| m.event.artist_mbid.clone());

    let listen = CanonicalListen {
        id: 0,
        started_at_utc: primary.started_at_utc,
        ms_played,
        skipped,
        artist: primary.artist_raw.clone(),
        album,
        track: primary.track_raw.clone(),
        artist_norm: primary.artist_norm.clone(),
        track_norm: primary.track_norm.clone(),
        primary_source: primary.source,
        source_count: cluster.members.len() as i64,
        spotify_uri,
        yt_video_id,
        recording_mbid,
        release_mbid,
        artist_mbid,
    };

    let mut sources = Vec::with_capacity(cluster.members.len());
    let mut samples = Vec::new();

    for (idx, member) in cluster.members.iter().enumerate() {
        let match_reason = if idx == 0 {
            MatchReason::Primary
        } else if member.match_reason == MatchReason::Primary {
            if primary.ended_at_utc.is_some() != member.event.ended_at_utc.is_some() {
                MatchReason::IntervalWindow
            } else {
                MatchReason::ExactWindow
            }
        } else {
            member.match_reason
        };
        let delta_secs = member.event.started_at_utc - primary.started_at_utc;

        if idx > 0 {
            samples.push(DedupeMatchSample {
                primary_raw_id: primary.id.unwrap_or(0),
                merged_raw_id: member.event.id.unwrap_or(0),
                artist: listen.artist.clone(),
                track: listen.track.clone(),
                primary_source: primary.source,
                merged_source: member.event.source,
                match_reason,
                delta_secs,
                primary_started_at_utc: primary.started_at_utc,
                merged_started_at_utc: member.event.started_at_utc,
                confidence: member.confidence,
            });
        }

        sources.push(ListenSourceLink {
            raw_event_id: member.event.id.unwrap_or(0),
            match_reason,
            delta_secs,
        });
    }

    (MaterializedListen { listen, sources }, samples)
}
