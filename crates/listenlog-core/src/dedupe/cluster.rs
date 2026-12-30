use std::collections::HashMap;

use crate::dto::{CanonicalListen, DedupeMatchSample};
use crate::model::{DedupeConfig, MatchReason, RawEvent};

use super::{ListenSourceLink, MaterializedListen, OverrideAction};

pub(super) struct ClusterMember<'a> {
    pub event: &'a RawEvent,
    pub match_reason: MatchReason,
}

pub(super) struct Cluster<'a> {
    pub members: Vec<ClusterMember<'a>>,
    pub min_started_at: i64,
    pub max_started_at: i64,
    pub anchor_started_at: i64,
}

impl<'a> Cluster<'a> {
    pub(super) fn new(event: &'a RawEvent) -> Self {
        Self {
            members: vec![ClusterMember {
                event,
                match_reason: MatchReason::Primary,
            }],
            min_started_at: event.started_at_utc,
            max_started_at: event.started_at_utc,
            anchor_started_at: event.started_at_utc,
        }
    }

    pub(super) fn push(&mut self, event: &'a RawEvent, match_reason: MatchReason) {
        self.min_started_at = self.min_started_at.min(event.started_at_utc);
        self.max_started_at = self.max_started_at.max(event.started_at_utc);
        self.members.push(ClusterMember {
            event,
            match_reason,
        });
    }

    pub(super) fn anchor_distance(&self, event: &RawEvent) -> i64 {
        (event.started_at_utc - self.anchor_started_at).abs()
    }

    pub(super) fn evaluate_candidate(
        &self,
        candidate: &RawEvent,
        config: DedupeConfig,
        overrides: &HashMap<(i64, i64), OverrideAction>,
    ) -> Option<MatchReason> {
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
            return Some(MatchReason::Manual);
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

        match (candidate.ended_at_utc, has_cluster_interval) {
            // Incoming point event against a cluster containing an interval event.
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
            // Incoming interval event against a cluster of point events.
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
            // Point-vs-point or interval-vs-interval: complete-linkage window bound.
            (None, false) | (Some(_), true) => {
                let new_min = self.min_started_at.min(candidate.started_at_utc);
                let new_max = self.max_started_at.max(candidate.started_at_utc);
                ((new_max - new_min) <= config.window_secs).then_some(MatchReason::ExactWindow)
            }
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
    let ms_played = cluster.members.iter().find_map(|m| m.event.ms_played);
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
            // The initial seed of the cluster was displaced by a higher-priority source.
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
                artist: listen.artist.clone(),
                track: listen.track.clone(),
                primary_source: primary.source,
                merged_source: member.event.source,
                match_reason,
                delta_secs,
                primary_started_at_utc: primary.started_at_utc,
                merged_started_at_utc: member.event.started_at_utc,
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
