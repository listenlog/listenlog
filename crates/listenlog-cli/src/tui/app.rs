//! Pure TUI state machine and SQLite store bridge (unit-testable without a TTY).

use listenlog_core::SourceKind;
use listenlog_core::dto::{CanonicalListen, DedupeOverrideEntry, LibraryStats, ListenProvenance};
use listenlog_store_sqlite::{ListenQueryFilter, SqliteStore};

use crate::commands::{CliError, fmt_count};

const PLAYS_PAGE_SIZE: usize = 500;
const MERGED_PAGE_SIZE: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Plays,
    Merged,
    Overview,
}

impl ActiveTab {
    pub const fn title(self) -> &'static str {
        match self {
            Self::Plays => "Plays",
            Self::Merged => "Merged",
            Self::Overview => "Overview",
        }
    }
}

pub struct AppState {
    pub active_tab: ActiveTab,
    pub listens: Vec<CanonicalListen>,
    pub total_matching_plays: u64,
    pub selected_play: usize,
    pub selected_details: Option<ListenProvenance>,
    pub show_details: bool,
    pub filter_text: String,
    pub editing_filter: bool,
    pub source_filter: Option<SourceKind>,
    pub merged: Vec<ListenProvenance>,
    pub total_matching_merged: u64,
    pub selected_merged: usize,
    pub overrides: Vec<DedupeOverrideEntry>,
    pub stats: LibraryStats,
    pub status_line: String,
}

impl AppState {
    pub fn load(store: &SqliteStore) -> Result<Self, CliError> {
        let stats = store.query_stats(None, None, 15)?;
        let overrides = store.list_dedupe_overrides()?;
        let mut app = Self {
            active_tab: ActiveTab::Plays,
            listens: Vec::new(),
            total_matching_plays: 0,
            selected_play: 0,
            selected_details: None,
            show_details: true,
            filter_text: String::new(),
            editing_filter: false,
            source_filter: None,
            merged: Vec::new(),
            total_matching_merged: 0,
            selected_merged: 0,
            overrides,
            stats,
            status_line: String::new(),
        };
        app.apply_search(store)?;
        Ok(app)
    }

    pub fn reload(&mut self, store: &SqliteStore) -> Result<(), CliError> {
        self.stats = store.query_stats(None, None, 15)?;
        self.overrides = store.list_dedupe_overrides()?;
        self.apply_search(store)
    }

    fn current_play_filter(&self, offset: usize) -> ListenQueryFilter {
        let search = Some(self.filter_text.trim())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        ListenQueryFilter {
            artist: None,
            track: None,
            search,
            source: self.source_filter,
            from_utc: None,
            to_utc: None,
            limit: PLAYS_PAGE_SIZE,
            offset,
        }
    }

    pub fn apply_search(&mut self, store: &SqliteStore) -> Result<(), CliError> {
        let filter = self.current_play_filter(0);
        self.total_matching_plays = store.count_listens(&filter)?;
        self.listens = store.query_listens(&filter)?;
        self.selected_play = 0;
        self.refresh_play_details(store);

        let search_ref = filter.search.as_deref();
        self.total_matching_merged = store.count_merged_listens(search_ref)?;
        self.merged = store.query_merged_listens_filtered(search_ref, MERGED_PAGE_SIZE, 0)?;
        self.selected_merged = 0;

        self.status_line = match (&filter.search, self.source_filter) {
            (Some(q), Some(src)) => format!(
                "Search \"{q}\" in {src}: {} matching plays",
                fmt_count(self.total_matching_plays)
            ),
            (Some(q), None) => format!(
                "Search \"{q}\": {} matching plays, {} merged",
                fmt_count(self.total_matching_plays),
                fmt_count(self.total_matching_merged)
            ),
            (None, Some(src)) => format!(
                "Source filter {src}: {} plays",
                fmt_count(self.total_matching_plays)
            ),
            (None, None) => format!(
                "Showing {} of {} plays",
                fmt_count(self.listens.len() as u64),
                fmt_count(self.total_matching_plays)
            ),
        };
        Ok(())
    }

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

    pub fn set_tab(&mut self, tab: ActiveTab) {
        self.active_tab = tab;
    }

    pub fn next_tab(&mut self) {
        self.active_tab = match self.active_tab {
            ActiveTab::Plays => ActiveTab::Merged,
            ActiveTab::Merged => ActiveTab::Overview,
            ActiveTab::Overview => ActiveTab::Plays,
        };
    }

    pub fn prev_tab(&mut self) {
        self.active_tab = match self.active_tab {
            ActiveTab::Plays => ActiveTab::Overview,
            ActiveTab::Merged => ActiveTab::Plays,
            ActiveTab::Overview => ActiveTab::Merged,
        };
    }

    pub fn move_selection(&mut self, delta: isize, store: &SqliteStore) -> Result<(), CliError> {
        match self.active_tab {
            ActiveTab::Plays if !self.listens.is_empty() => {
                self.selected_play = clamp_shift(self.selected_play, delta, self.listens.len() - 1);
                if self.selected_play + 25 >= self.listens.len()
                    && (self.listens.len() as u64) < self.total_matching_plays
                {
                    let next =
                        store.query_listens(&self.current_play_filter(self.listens.len()))?;
                    self.listens.extend(next);
                }
                self.refresh_play_details(store);
            }
            ActiveTab::Merged if !self.merged.is_empty() => {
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

    pub fn jump_top(&mut self, store: &SqliteStore) {
        match self.active_tab {
            ActiveTab::Plays => {
                self.selected_play = 0;
                self.refresh_play_details(store);
            }
            ActiveTab::Merged => self.selected_merged = 0,
            ActiveTab::Overview => {}
        }
    }

    pub fn jump_bottom(&mut self, store: &SqliteStore) -> Result<(), CliError> {
        self.move_selection(isize::MAX / 2, store)
    }

    pub fn refresh_play_details(&mut self, store: &SqliteStore) {
        self.selected_details = self
            .listens
            .get(self.selected_play)
            .and_then(|l| store.query_listen_provenance(l.id).ok().flatten());
    }
}

fn clamp_shift(current: usize, delta: isize, max: usize) -> usize {
    (current as isize)
        .saturating_add(delta)
        .clamp(0, max as isize) as usize
}
