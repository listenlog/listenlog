//! Pure TUI state machine and SQLite store bridge (unit-testable without a TTY).

use listenlog_core::OverrideAction;
use listenlog_core::dto::{CanonicalListen, DedupeOverrideEntry, LibraryStats, ListenProvenance};
use listenlog_core::progress::NoopProgressSink;
use listenlog_store_sqlite::{ListenQueryFilter, SqliteStore};

use crate::commands::CliError;

const LOG_LIMIT: usize = 500;
const MERGED_LIMIT: usize = 250;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Log,
    Dedupe,
    Sources,
}

impl ActiveTab {
    pub const fn title(self) -> &'static str {
        match self {
            Self::Log => "LOG",
            Self::Dedupe => "DEDUPE",
            Self::Sources => "SOURCES",
        }
    }
}

pub struct AppState {
    pub active_tab: ActiveTab,
    pub listens: Vec<CanonicalListen>,
    pub selected_log: usize,
    pub selected_provenance: Option<ListenProvenance>,
    pub show_provenance: bool,
    pub filter_text: String,
    pub editing_filter: bool,
    pub merged: Vec<ListenProvenance>,
    pub selected_dedupe: usize,
    pub overrides: Vec<DedupeOverrideEntry>,
    pub stats: LibraryStats,
    pub status_line: String,
}

impl AppState {
    pub fn load(store: &SqliteStore) -> Result<Self, CliError> {
        let stats = store.query_stats(None, None, 10)?;
        let listens = store.query_listens(&ListenQueryFilter {
            limit: LOG_LIMIT,
            ..ListenQueryFilter::default()
        })?;
        let merged = store.query_merged_listens(MERGED_LIMIT)?;
        let overrides = store.list_dedupe_overrides()?;
        let selected_provenance = listens
            .first()
            .and_then(|l| store.query_listen_provenance(l.id).ok().flatten());

        Ok(Self {
            active_tab: ActiveTab::Log,
            listens,
            selected_log: 0,
            selected_provenance,
            show_provenance: true,
            filter_text: String::new(),
            editing_filter: false,
            merged,
            selected_dedupe: 0,
            overrides,
            stats,
            status_line: "READY // [1-3] Tabs  [/] Filter  [Enter] Provenance  [q] Quit"
                .to_string(),
        })
    }

    pub fn reload(&mut self, store: &SqliteStore) -> Result<(), CliError> {
        self.stats = store.query_stats(None, None, 10)?;
        self.merged = store.query_merged_listens(MERGED_LIMIT)?;
        self.overrides = store.list_dedupe_overrides()?;
        self.selected_dedupe = if self.merged.is_empty() {
            0
        } else {
            self.selected_dedupe.min(self.merged.len() - 1)
        };
        self.apply_filter(store)
    }

    pub fn apply_filter(&mut self, store: &SqliteStore) -> Result<(), CliError> {
        let q = self.filter_text.trim();
        let all = store.query_listens(&ListenQueryFilter {
            limit: LOG_LIMIT,
            ..ListenQueryFilter::default()
        })?;
        if q.is_empty() {
            self.listens = all;
            self.status_line = format!("Loaded {} recent plays", self.listens.len());
        } else {
            let needle = q.to_lowercase();
            self.listens = all
                .into_iter()
                .filter(|l| {
                    l.artist.to_lowercase().contains(&needle)
                        || l.track.to_lowercase().contains(&needle)
                        || l.album
                            .as_deref()
                            .is_some_and(|a| a.to_lowercase().contains(&needle))
                })
                .collect();
            self.status_line = format!("Filter `{q}` matched {} plays", self.listens.len());
        }
        if self.listens.is_empty() {
            self.selected_log = 0;
            self.selected_provenance = None;
        } else {
            self.selected_log = self.selected_log.min(self.listens.len() - 1);
            self.refresh_log_provenance(store);
        }
        Ok(())
    }

    pub fn set_tab(&mut self, tab: ActiveTab) {
        self.active_tab = tab;
    }

    pub fn next_tab(&mut self) {
        self.active_tab = match self.active_tab {
            ActiveTab::Log => ActiveTab::Dedupe,
            ActiveTab::Dedupe => ActiveTab::Sources,
            ActiveTab::Sources => ActiveTab::Log,
        };
    }

    pub fn prev_tab(&mut self) {
        self.active_tab = match self.active_tab {
            ActiveTab::Log => ActiveTab::Sources,
            ActiveTab::Dedupe => ActiveTab::Log,
            ActiveTab::Sources => ActiveTab::Dedupe,
        };
    }

    pub fn move_selection(&mut self, delta: isize, store: &SqliteStore) {
        match self.active_tab {
            ActiveTab::Log if !self.listens.is_empty() => {
                self.selected_log = clamp_shift(self.selected_log, delta, self.listens.len() - 1);
                self.refresh_log_provenance(store);
            }
            ActiveTab::Dedupe if !self.merged.is_empty() => {
                self.selected_dedupe =
                    clamp_shift(self.selected_dedupe, delta, self.merged.len() - 1);
            }
            _ => {}
        }
    }

    pub fn jump_top(&mut self, store: &SqliteStore) {
        self.move_selection(isize::MIN / 2, store);
    }

    pub fn jump_bottom(&mut self, store: &SqliteStore) {
        self.move_selection(isize::MAX / 2, store);
    }

    pub fn refresh_log_provenance(&mut self, store: &SqliteStore) {
        self.selected_provenance = self
            .listens
            .get(self.selected_log)
            .and_then(|l| store.query_listen_provenance(l.id).ok().flatten());
    }

    pub fn force_split_selected(&mut self, store: &mut SqliteStore) -> Result<(), CliError> {
        let Some(item) = self.merged.get(self.selected_dedupe) else {
            self.status_line = "No merged listen selected to split".to_string();
            return Ok(());
        };
        let Some(first) = item.sources.first() else {
            return Ok(());
        };
        let mut split_count = 0usize;
        for other in item.sources.iter().skip(1) {
            store.upsert_dedupe_override(first.id, other.id, OverrideAction::ForceSplit)?;
            split_count += 1;
        }
        if split_count == 0 {
            return Ok(());
        }
        let cfg = store.read_dedupe_config()?;
        let report = store.run_dedupe(cfg, false, false, 0, &NoopProgressSink)?;
        self.reload(store)?;
        self.status_line = format!(
            "Saved {split_count} force_split override(s) & rebuilt ({} canonical listens)",
            report.canonical_listens
        );
        Ok(())
    }

    pub fn force_merge_selected(&mut self, store: &mut SqliteStore) -> Result<(), CliError> {
        let pair = match self.active_tab {
            ActiveTab::Dedupe => self.merged.get(self.selected_dedupe).and_then(|item| {
                let a = item.sources.first()?.id;
                let b = item.sources.get(1)?.id;
                Some((a, b))
            }),
            ActiveTab::Log => {
                let a_id = self.listens.get(self.selected_log).map(|l| l.id);
                let b_id = self.listens.get(self.selected_log + 1).map(|l| l.id);
                match (a_id, b_id) {
                    (Some(a), Some(b)) => {
                        let pa = store
                            .query_listen_provenance(a)?
                            .and_then(|p| p.sources.first().map(|s| s.id));
                        let pb = store
                            .query_listen_provenance(b)?
                            .and_then(|p| p.sources.first().map(|s| s.id));
                        pa.zip(pb)
                    }
                    _ => None,
                }
            }
            ActiveTab::Sources => None,
        };

        let Some((a, b)) = pair else {
            self.status_line = "Need two raw events (select a merged pair or non-last play)".into();
            return Ok(());
        };
        store.upsert_dedupe_override(a, b, OverrideAction::ForceMerge)?;
        let cfg = store.read_dedupe_config()?;
        let report = store.run_dedupe(cfg, false, false, 0, &NoopProgressSink)?;
        self.reload(store)?;
        self.status_line = format!(
            "Pinned force_merge ({a}, {b}) & rebuilt ({} canonical listens)",
            report.canonical_listens
        );
        Ok(())
    }
}

fn clamp_shift(current: usize, delta: isize, max: usize) -> usize {
    let shifted = (current as isize).saturating_add(delta);
    shifted.clamp(0, max as isize) as usize
}
