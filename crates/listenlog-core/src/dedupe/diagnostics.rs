use std::collections::BTreeMap;

use crate::dto::{DeltaBucket, ReasonCount};
use crate::model::MatchReason;

use super::MaterializedListen;

pub(crate) fn compute_dedupe_diagnostics(
    listens: &[MaterializedListen],
) -> (Vec<ReasonCount>, Vec<DeltaBucket>) {
    let mut reason_map: BTreeMap<&'static str, (MatchReason, u64)> = BTreeMap::new();
    let mut buckets = vec![
        DeltaBucket {
            label: "0–5s".to_string(),
            min_secs: 0,
            max_secs: 5,
            count: 0,
        },
        DeltaBucket {
            label: "6–30s".to_string(),
            min_secs: 6,
            max_secs: 30,
            count: 0,
        },
        DeltaBucket {
            label: "31–60s".to_string(),
            min_secs: 31,
            max_secs: 60,
            count: 0,
        },
        DeltaBucket {
            label: "61–120s".to_string(),
            min_secs: 61,
            max_secs: 120,
            count: 0,
        },
        DeltaBucket {
            label: "121–180s".to_string(),
            min_secs: 121,
            max_secs: 180,
            count: 0,
        },
        DeltaBucket {
            label: "181–300s".to_string(),
            min_secs: 181,
            max_secs: 300,
            count: 0,
        },
        DeltaBucket {
            label: "300s+".to_string(),
            min_secs: 301,
            max_secs: i64::MAX,
            count: 0,
        },
    ];

    for item in listens {
        for src in &item.sources {
            if src.match_reason == MatchReason::Primary {
                continue;
            }
            reason_map
                .entry(src.match_reason.as_str())
                .and_modify(|e| e.1 += 1)
                .or_insert((src.match_reason, 1));
            let abs_delta = src.delta_secs.abs();
            for b in &mut buckets {
                if abs_delta >= b.min_secs && abs_delta <= b.max_secs {
                    b.count += 1;
                    break;
                }
            }
        }
    }

    let reason_counts = reason_map
        .into_values()
        .map(|(reason, count)| ReasonCount { reason, count })
        .collect();
    (reason_counts, buckets)
}
