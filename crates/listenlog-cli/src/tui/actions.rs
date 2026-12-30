//! Interactive merge/split override actions for the TUI.

use listenlog_core::OverrideAction;
use listenlog_core::progress::NoopProgressSink;
use listenlog_store_sqlite::SqliteStore;

use crate::commands::{CliError, fmt_count};
use crate::tui::app::{ActiveTab, AppState};

impl AppState {
    pub fn force_split_selected(&mut self, store: &mut SqliteStore) -> Result<(), CliError> {
        let Some(item) = self.merged.get(self.selected_merged) else {
            self.status_line = "No merged play selected to split".to_string();
            return Ok(());
        };
        let Some(first) = item.sources.first() else {
            return Ok(());
        };
        let mut count = 0usize;
        for other in item.sources.iter().skip(1) {
            store.upsert_dedupe_override(first.id, other.id, OverrideAction::ForceSplit)?;
            count += 1;
        }
        if count == 0 {
            return Ok(());
        }
        let cfg = store.read_dedupe_config()?;
        let report = store.run_dedupe(cfg, false, false, 0, &NoopProgressSink)?;
        self.reload(store)?;
        self.status_line = format!(
            "Saved {count} split rule(s) & rebuilt ({} plays)",
            fmt_count(report.canonical_listens)
        );
        Ok(())
    }

    pub fn force_merge_selected(&mut self, store: &mut SqliteStore) -> Result<(), CliError> {
        let pair = match self.active_tab {
            ActiveTab::Merged => self
                .merged
                .get(self.selected_merged)
                .and_then(|item| Some((item.sources.first()?.id, item.sources.get(1)?.id))),
            ActiveTab::Plays => {
                let a = self.listens.get(self.selected_play).map(|l| l.id);
                let b = self.listens.get(self.selected_play + 1).map(|l| l.id);
                match (a, b) {
                    (Some(a_id), Some(b_id)) => {
                        let pa = store
                            .query_listen_provenance(a_id)?
                            .and_then(|p| p.sources.first().map(|s| s.id));
                        let pb = store
                            .query_listen_provenance(b_id)?
                            .and_then(|p| p.sources.first().map(|s| s.id));
                        pa.zip(pb)
                    }
                    _ => None,
                }
            }
            ActiveTab::Overview => None,
        };
        let Some((a, b)) = pair else {
            self.status_line = "Need two records (select a merged pair or non-last play)".into();
            return Ok(());
        };
        store.upsert_dedupe_override(a, b, OverrideAction::ForceMerge)?;
        let cfg = store.read_dedupe_config()?;
        let report = store.run_dedupe(cfg, false, false, 0, &NoopProgressSink)?;
        self.reload(store)?;
        self.status_line = format!(
            "Pinned merge rule ({a}, {b}) & rebuilt ({} plays)",
            fmt_count(report.canonical_listens)
        );
        Ok(())
    }
}
