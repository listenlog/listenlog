use std::collections::{BTreeMap, HashMap};

use listenlog_core::dto::{
    ArtistSparkline, CircadianCell, ConcentrationStats, DailyActivity, DiscoveryMonth,
    StreakSummary,
};

pub(crate) fn build_circadian(grid: &[[u64; 24]; 7]) -> Vec<CircadianCell> {
    let mut out = Vec::with_capacity(168);
    for (dow, hours) in grid.iter().enumerate() {
        for (hour, &count) in hours.iter().enumerate() {
            out.push(CircadianCell {
                day_of_week: dow as u8,
                hour: hour as u8,
                count,
            });
        }
    }
    out
}

pub(crate) fn build_calendar_and_streaks(
    by_day: &BTreeMap<i64, (u64, u64)>,
) -> (Vec<DailyActivity>, StreakSummary) {
    let active_days = by_day.len() as u64;
    let mut total_plays = 0u64;
    let mut peak_day: Option<String> = None;
    let mut peak_day_count = 0u64;
    let mut longest_days = 0u64;
    let mut run = 0u64;
    let mut prev_day: Option<i64> = None;

    for (&day, &(count, _)) in by_day {
        total_plays += count;
        if count > peak_day_count {
            peak_day_count = count;
            peak_day = Some(format_day(day));
        }
        if prev_day == Some(day - 1) {
            run += 1;
        } else {
            run = 1;
        }
        longest_days = longest_days.max(run);
        prev_day = Some(day);
    }

    let current_days = run;
    let cutoff = by_day.keys().next_back().map(|&last| last - 364);
    let daily_calendar = by_day
        .iter()
        .filter(|&(&d, _)| cutoff.is_none_or(|c| d >= c))
        .map(|(&d, &(count, ms_played))| DailyActivity {
            date: format_day(d),
            count,
            ms_played,
        })
        .collect();

    let streaks = StreakSummary {
        current_days,
        longest_days,
        active_days,
        peak_day,
        peak_day_count,
        avg_per_active_day: if active_days > 0 {
            total_plays as f64 / active_days as f64
        } else {
            0.0
        },
    };
    (daily_calendar, streaks)
}

pub(crate) fn build_concentration(
    total_listens: u64,
    artist_counts: &HashMap<String, (String, u64)>,
    track_counts: &HashMap<(String, String), u64>,
    artist_monthly: &HashMap<String, BTreeMap<String, u64>>,
    discovery_monthly: &[DiscoveryMonth],
) -> ConcentrationStats {
    let mut artists: Vec<(&String, &String, u64)> = artist_counts
        .iter()
        .map(|(norm, (disp, c))| (norm, disp, *c))
        .collect();
    artists.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(b.1)));

    let mut tracks: Vec<u64> = track_counts.values().copied().collect();
    tracks.sort_unstable_by(|a, b| b.cmp(a));

    let share = |sum: u64| -> f64 {
        if total_listens == 0 {
            0.0
        } else {
            sum as f64 / total_listens as f64
        }
    };
    let top10_a: u64 = artists.iter().take(10).map(|x| x.2).sum();
    let top50_a: u64 = artists.iter().take(50).map(|x| x.2).sum();
    let top10_t: u64 = tracks.iter().take(10).sum();

    let months: Vec<String> = discovery_monthly
        .iter()
        .rev()
        .take(12)
        .map(|d| d.month.clone())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();

    let artist_sparklines = artists
        .into_iter()
        .take(8)
        .map(|(norm, disp, total_plays)| {
            let m_map = artist_monthly.get(norm);
            let monthly = months
                .iter()
                .map(|m| m_map.and_then(|mm| mm.get(m)).copied().unwrap_or(0))
                .collect();
            ArtistSparkline {
                artist: disp.clone(),
                total_plays,
                monthly,
            }
        })
        .collect();

    ConcentrationStats {
        top10_artist_share: share(top10_a),
        top50_artist_share: share(top50_a),
        top10_track_share: share(top10_t),
        sparkline_months: months,
        artist_sparklines,
    }
}

pub(crate) fn format_day(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Howard Hinnant's Gregorian civil-date conversion from days since 1970-01-01.
pub(crate) fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year, m as u32, d as u32)
}
