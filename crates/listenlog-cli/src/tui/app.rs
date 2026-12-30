//! Pure TUI state machine and SQLite store bridge (unit-testable without a TTY).

use listenlog_core::SourceKind;
use listenlog_core::dto::{
    ArtistAggregate, CanonicalListen, DedupeOverrideEntry, LibraryStats, ListenProvenance,
    TrackAggregate,
};
use listenlog_store_sqlite::{ListenQueryFilter, SqliteStore};

use crate::commands::{CliError, fmt_count};

pub const PLAYS_PAGE_SIZE: usize = 500;
const RANKED_LIMIT: usize = 500;
pub const MERGED_PAGE_SIZE: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Plays,
    Tracks,
    Artists,
    Overview,
    /// Secondary/advanced dedupe management view opened with `d`.
    Dedupe,
}

impl ActiveTab {
    pub const fn title(self) -> &'static str {
        match self {
            Self::Plays => "Plays",
            Self::Tracks => "Tracks",
            Self::Artists => "Artists",
            Self::Overview => "Overview",
            Self::Dedupe => "Dedupe Manager",
        }
    }
}

pub struct AppState {
    pub active_tab: ActiveTab,
    pub previous_tab: ActiveTab,
    pub listens: Vec<CanonicalListen>,
    pub total_matching_plays: u64,
    pub selected_play: usize,
    pub selected_details: Option<ListenProvenance>,
    pub show_details: bool,
    pub tracks: Vec<TrackAggregate>,
    pub selected_track: usize,
    pub artists: Vec<ArtistAggregate>,
    pub selected_artist: usize,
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
            previous_tab: ActiveTab::Plays,
            listens: Vec::new(),
            total_matching_plays: 0,
            selected_play: 0,
            selected_details: None,
            show_details: true,
            tracks: Vec::new(),
            selected_track: 0,
            artists: Vec::new(),
            selected_artist: 0,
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

    pub(crate) fn current_filter(&self, limit: usize, offset: usize) -> ListenQueryFilter {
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
            limit,
            offset,
        }
    }

    pub fn apply_search(&mut self, store: &SqliteStore) -> Result<(), CliError> {
        let play_filter = self.current_filter(PLAYS_PAGE_SIZE, 0);
        self.total_matching_plays = store.count_listens(&play_filter)?;
        self.listens = store.query_listens(&play_filter)?;
        self.selected_play = 0;
        self.refresh_play_details(store);

        let ranked_filter = self.current_filter(RANKED_LIMIT, 0);
        self.tracks = store.query_tracks(&ranked_filter)?;
        self.selected_track = 0;
        self.artists = store.query_artists(&ranked_filter)?;
        self.selected_artist = 0;

        let search_ref = play_filter.search.as_deref();
        self.total_matching_merged = store.count_merged_listens(search_ref)?;
        self.merged = store.query_merged_listens_filtered(search_ref, MERGED_PAGE_SIZE, 0)?;
        self.selected_merged = 0;

        self.status_line = match (&play_filter.search, self.source_filter) {
            (Some(q), Some(src)) => format!(
                "Search \"{q}\" in {src}: {} plays, {} tracks, {} artists",
                fmt_count(self.total_matching_plays),
                fmt_count(self.tracks.len() as u64),
                fmt_count(self.artists.len() as u64)
            ),
            (Some(q), None) => format!(
                "Search \"{q}\": {} plays, {} tracks, {} artists",
                fmt_count(self.total_matching_plays),
                fmt_count(self.tracks.len() as u64),
                fmt_count(self.artists.len() as u64)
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

    pub fn set_tab(&mut self, tab: ActiveTab) {
        if tab != ActiveTab::Dedupe {
            self.previous_tab = tab;
        }
        self.active_tab = tab;
    }

    pub fn toggle_dedupe_manager(&mut self) {
        if self.active_tab == ActiveTab::Dedupe {
            self.active_tab = self.previous_tab;
        } else {
            self.previous_tab = self.active_tab;
            self.active_tab = ActiveTab::Dedupe;
        }
    }

    pub fn next_tab(&mut self) {
        let next = match self.active_tab {
            ActiveTab::Plays => ActiveTab::Tracks,
            ActiveTab::Tracks => ActiveTab::Artists,
            ActiveTab::Artists => ActiveTab::Overview,
            ActiveTab::Overview | ActiveTab::Dedupe => ActiveTab::Plays,
        };
        self.set_tab(next);
    }

    pub fn prev_tab(&mut self) {
        let prev = match self.active_tab {
            ActiveTab::Plays => ActiveTab::Overview,
            ActiveTab::Tracks => ActiveTab::Plays,
            ActiveTab::Artists => ActiveTab::Tracks,
            ActiveTab::Overview | ActiveTab::Dedupe => ActiveTab::Artists,
        };
        self.set_tab(prev);
    }

    pub fn jump_top(&mut self, store: &SqliteStore) {
        let _ = self.move_selection(isize::MIN / 2, store);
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
