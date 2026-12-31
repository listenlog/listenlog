use std::collections::{BTreeMap, HashMap, HashSet};

use listenlog_core::dto::{DiscoveryMonth, LibraryInsights, SessionStats};
use rusqlite::params;

use crate::SqliteStore;
use crate::error::StoreError;
use crate::insights_calc::{
    build_calendar_and_streaks, build_circadian, build_concentration, civil_from_days,
};

const SESSION_GAP_SECS: i64 = 30 * 60;
const FALLBACK_TRACK_MS: i64 = 180_000;

impl SqliteStore {
    /// Computes behavioral listening analytics in a single chronological pass over `listens`.
    pub fn query_insights(
        &self,
        from_utc: Option<i64>,
        to_utc: Option<i64>,
        tz_offset_mins: i32,
    ) -> Result<LibraryInsights, StoreError> {
        let tz_secs = i64::from(tz_offset_mins.clamp(-840, 840)) * 60;
        let from_bound = from_utc.unwrap_or(i64::MIN);
        let to_bound = to_utc.unwrap_or(i64::MAX);

        let mut seen_artists: HashSet<String> = HashSet::new();
        let mut seen_tracks: HashSet<(String, String)> = HashSet::new();
        if let Some(from_ts) = from_utc {
            let mut pre = self.conn.prepare(
                "SELECT DISTINCT artist_norm, track_norm FROM listens WHERE started_at_utc < ?1",
            )?;
            let mut rows = pre.query(params![from_ts])?;
            while let Some(r) = rows.next()? {
                let a: String = r.get(0)?;
                let t: String = r.get(1)?;
                seen_artists.insert(a.clone());
                seen_tracks.insert((a, t));
            }
        }

        let mut circadian = [[0u64; 24]; 7];
        let mut by_day: BTreeMap<i64, (u64, u64)> = BTreeMap::new();
        let mut discovery: BTreeMap<String, (u64, u64, u64, u64)> = BTreeMap::new();
        let mut artist_counts: HashMap<String, (String, u64)> = HashMap::new();
        let mut track_counts: HashMap<(String, String), u64> = HashMap::new();
        let mut artist_monthly: HashMap<String, BTreeMap<String, u64>> = HashMap::new();

        let mut total_listens = 0u64;
        let mut skipped_count = 0u64;
        let mut known_skip_total = 0u64;

        let mut session_count = 0u64;
        let mut cur_sess_listens = 0u64;
        let mut cur_sess_ms = 0u64;
        let mut total_sess_ms = 0u64;
        let mut longest_session_listens = 0u64;
        let mut longest_sess_ms = 0u64;
        let mut prev_end_ts: Option<i64> = None;

        let mut stmt = self.conn.prepare(
            "SELECT started_at_utc, ms_played, skipped, artist, artist_norm, track_norm
             FROM listens
             WHERE started_at_utc BETWEEN ?1 AND ?2
             ORDER BY started_at_utc ASC, id ASC",
        )?;
        let mut rows = stmt.query(params![from_bound, to_bound])?;
        while let Some(r) = rows.next()? {
            let ts: i64 = r.get(0)?;
            let ms_opt: Option<i64> = r.get(1)?;
            let skip_opt: Option<i64> = r.get(2)?;
            let artist_disp: String = r.get(3)?;
            let artist_norm: String = r.get(4)?;
            let track_norm: String = r.get(5)?;

            total_listens += 1;
            let ms = ms_opt.unwrap_or(0).max(0) as u64;
            let est_ms = ms_opt.unwrap_or(FALLBACK_TRACK_MS).max(0) as u64;

            if let Some(sk) = skip_opt {
                known_skip_total += 1;
                if sk != 0 {
                    skipped_count += 1;
                }
            }

            let local_ts = ts.saturating_add(tz_secs);
            let day_idx = local_ts.div_euclid(86_400);
            let dow = (day_idx + 3).rem_euclid(7) as usize;
            let hour = (local_ts.rem_euclid(86_400) / 3600) as usize;
            circadian[dow][hour] += 1;

            let day_entry = by_day.entry(day_idx).or_insert((0, 0));
            day_entry.0 += 1;
            day_entry.1 += ms;

            let (y, m, _) = civil_from_days(day_idx);
            let ym = format!("{y:04}-{m:02}");

            let is_new_artist = seen_artists.insert(artist_norm.clone());
            let is_new_track = seen_tracks.insert((artist_norm.clone(), track_norm.clone()));
            let d = discovery.entry(ym.clone()).or_insert((0, 0, 0, 0));
            if is_new_artist {
                d.0 += 1;
            } else {
                d.1 += 1;
            }
            if is_new_track {
                d.2 += 1;
            } else {
                d.3 += 1;
            }

            artist_counts
                .entry(artist_norm.clone())
                .and_modify(|e| e.1 += 1)
                .or_insert((artist_disp, 1));
            *track_counts
                .entry((artist_norm.clone(), track_norm))
                .or_insert(0) += 1;
            *artist_monthly
                .entry(artist_norm)
                .or_default()
                .entry(ym)
                .or_insert(0) += 1;

            let starts_new = match prev_end_ts {
                None => true,
                Some(end_ts) => ts.saturating_sub(end_ts) > SESSION_GAP_SECS,
            };
            if starts_new {
                if cur_sess_listens > 0 {
                    total_sess_ms += cur_sess_ms;
                    longest_session_listens = longest_session_listens.max(cur_sess_listens);
                    longest_sess_ms = longest_sess_ms.max(cur_sess_ms);
                }
                session_count += 1;
                cur_sess_listens = 1;
                cur_sess_ms = est_ms;
            } else {
                cur_sess_listens += 1;
                cur_sess_ms += est_ms;
            }
            prev_end_ts = Some(ts.saturating_add((est_ms / 1000) as i64));
        }

        if cur_sess_listens > 0 {
            total_sess_ms += cur_sess_ms;
            longest_session_listens = longest_session_listens.max(cur_sess_listens);
            longest_sess_ms = longest_sess_ms.max(cur_sess_ms);
        }

        let (daily_calendar, streaks) = build_calendar_and_streaks(&by_day);
        let discovery_monthly: Vec<DiscoveryMonth> = discovery
            .into_iter()
            .map(|(month, (na, ra, nt, rt))| DiscoveryMonth {
                month,
                new_artists: na,
                repeat_artists: ra,
                new_tracks: nt,
                repeat_tracks: rt,
            })
            .collect();

        let sessions = SessionStats {
            session_count,
            avg_listens_per_session: if session_count > 0 {
                total_listens as f64 / session_count as f64
            } else {
                0.0
            },
            avg_session_mins: if session_count > 0 {
                (total_sess_ms as f64 / 60_000.0) / session_count as f64
            } else {
                0.0
            },
            longest_session_listens,
            longest_session_mins: longest_sess_ms as f64 / 60_000.0,
            skip_rate: if known_skip_total > 0 {
                Some(skipped_count as f64 / known_skip_total as f64)
            } else {
                None
            },
            skipped_count,
            known_skip_total,
        };

        let concentration = build_concentration(
            total_listens,
            &artist_counts,
            &track_counts,
            &artist_monthly,
            &discovery_monthly,
        );

        Ok(LibraryInsights {
            circadian: build_circadian(&circadian),
            daily_calendar,
            streaks,
            discovery_monthly,
            sessions,
            concentration,
        })
    }
}
