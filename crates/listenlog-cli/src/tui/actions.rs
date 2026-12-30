//! Interactive merge/split override actions for the TUI.

use listenlog_core::progress::NoopProgressSink;
use listenlog_core::{OverrideAction, SourceKind};
use listenlog_store_sqlite::SqliteStore;

use crate::commands::{CliError, fmt_count};
use crate::tui::app::{ActiveTab, AppState, MERGED_PAGE_SIZE, PLAYS_PAGE_SIZE};

impl AppState {
    pub fn cycle_source_filter(&mut self, store: &SqliteStore) -> Result<(), CliError> {
        let available: Vec<SourceKind> = self.stats.sources.iter().map(|s| s.source).collect();
        self.source_filter = match self.source_filter {
            None => available.first().copied(),
            Some(curr) => available
                .iter()
                .position(|&s| s == curr)
                .and_then(|idx| available.get(idx + 1).copied()),
        };
        self.apply_search(store)
    }

    pub fn drill_down_to_plays(&mut self, store: &SqliteStore) -> Result<(), CliError> {
        let query = match self.active_tab {
            ActiveTab::Tracks => self
                .tracks
                .get(self.selected_track)
                .map(|t| t.track.clone()),
            ActiveTab::Artists => self
                .artists
                .get(self.selected_artist)
                .map(|a| a.artist.clone()),
            _ => None,
        };
        if let Some(q) = query {
            self.filter_text = q;
            self.active_tab = ActiveTab::Plays;
            self.apply_search(store)?;
        }
        Ok(())
    }

    pub fn move_selection(&mut self, delta: isize, store: &SqliteStore) -> Result<(), CliError> {
        match self.active_tab {
            ActiveTab::Plays if !self.listens.is_empty() => {
                self.selected_play = clamp_shift(self.selected_play, delta, self.listens.len() - 1);
                if self.selected_play + 25 >= self.listens.len()
                    && (self.listens.len() as u64) < self.total_matching_plays
                {
                    let next = store
                        .query_listens(&self.current_filter(PLAYS_PAGE_SIZE, self.listens.len()))?;
                    self.listens.extend(next);
                }
                self.refresh_play_details(store);
            }
            ActiveTab::Tracks if !self.tracks.is_empty() => {
                self.selected_track =
                    clamp_shift(self.selected_track, delta, self.tracks.len() - 1);
            }
            ActiveTab::Artists if !self.artists.is_empty() => {
                self.selected_artist =
                    clamp_shift(self.selected_artist, delta, self.artists.len() - 1);
            }
            ActiveTab::Dedupe if !self.merged.is_empty() => {
                self.selected_merged =
                    clamp_shift(self.selected_merged, delta, self.merged.len() - 1);
                if self.selected_merged + 20 >= self.merged.len()
                    && (self.merged.len() as u64) < self.total_matching_merged
                {
                    let q = Some(self.filter_text.trim()).filter(|s| !s.is_empty());
                    let next = store.query_merged_listens_filtered(
                        q,
                        MERGED_PAGE_SIZE,
                        self.merged.len(),
                    )?;
                    self.merged.extend(next);
                }
            }
            _ => {}
        }
        Ok(())
    }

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
            ActiveTab::Dedupe => self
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
            ActiveTab::Tracks | ActiveTab::Artists | ActiveTab::Overview => None,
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

fn clamp_shift(current: usize, delta: isize, max: usize) -> usize {
    (current as isize)
        .saturating_add(delta)
        .clamp(0, max as isize) as usize
}
