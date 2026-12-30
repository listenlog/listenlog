//! Feature-gated `ratatui` interactive terminal UI (`listenlog tui`).

mod actions;
mod app;
#[cfg(test)]
mod tests;
mod ui;
mod ui_log;
mod ui_ranked;
mod ui_views;

use std::io::{self, Stdout};
use std::sync::atomic::Ordering;
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use listenlog_store_sqlite::SqliteStore;
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use crate::commands::{CliError, RunContext};
use crate::tui::app::{ActiveTab, AppState};

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> Result<Self, CliError> {
        enable_raw_mode()
            .map_err(|err| CliError::Runtime(format!("failed to enable raw mode: {err}")))?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen)
            .map_err(|err| CliError::Runtime(format!("failed to enter alternate screen: {err}")))?;
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
    }
}

pub fn run_tui(ctx: &RunContext) -> Result<(), CliError> {
    if ctx.json {
        return Err(CliError::Validation(
            "`listenlog tui` is interactive and cannot be combined with --json".to_string(),
        ));
    }

    let mut store = SqliteStore::open(&ctx.db_path)?;
    let mut app = AppState::load(&store)?;

    let _guard = TerminalGuard::enter()?;
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)
        .map_err(|err| CliError::Runtime(format!("failed to initialize terminal: {err}")))?;

    run_event_loop(&mut terminal, &mut app, &mut store, ctx)
}

fn run_event_loop(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    app: &mut AppState,
    store: &mut SqliteStore,
    ctx: &RunContext,
) -> Result<(), CliError> {
    loop {
        if ctx.interrupted.load(Ordering::SeqCst) {
            return Ok(());
        }

        terminal
            .draw(|frame| ui::render(frame, app))
            .map_err(|err| CliError::Runtime(format!("failed to draw TUI frame: {err}")))?;

        if !event::poll(Duration::from_millis(120))
            .map_err(|err| CliError::Runtime(format!("terminal event poll failed: {err}")))?
        {
            continue;
        }

        if let Event::Key(key) = event::read()
            .map_err(|err| CliError::Runtime(format!("terminal event read failed: {err}")))?
            && key.kind == KeyEventKind::Press
            && handle_key(key, app, store)?
        {
            return Ok(());
        }
    }
}

fn handle_key(
    key: KeyEvent,
    app: &mut AppState,
    store: &mut SqliteStore,
) -> Result<bool, CliError> {
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        return Ok(true);
    }

    if app.editing_filter {
        match key.code {
            KeyCode::Esc => {
                app.editing_filter = false;
                app.status_line = "Search cancelled".to_string();
            }
            KeyCode::Enter => {
                app.editing_filter = false;
                app.apply_search(store)?;
            }
            KeyCode::Backspace => {
                app.filter_text.pop();
            }
            KeyCode::Char(ch) => {
                app.filter_text.push(ch);
            }
            _ => {}
        }
        return Ok(false);
    }

    match key.code {
        KeyCode::Char('q') | KeyCode::Esc => return Ok(true),
        KeyCode::Char('1') => app.set_tab(ActiveTab::Plays),
        KeyCode::Char('2') => app.set_tab(ActiveTab::Tracks),
        KeyCode::Char('3') => app.set_tab(ActiveTab::Artists),
        KeyCode::Char('4') => app.set_tab(ActiveTab::Overview),
        KeyCode::Char('d') => app.toggle_dedupe_manager(),
        KeyCode::Tab => app.next_tab(),
        KeyCode::BackTab => app.prev_tab(),
        KeyCode::Down | KeyCode::Char('j') => app.move_selection(1, store)?,
        KeyCode::Up | KeyCode::Char('k') => app.move_selection(-1, store)?,
        KeyCode::PageDown => app.move_selection(20, store)?,
        KeyCode::PageUp => app.move_selection(-20, store)?,
        KeyCode::Home | KeyCode::Char('g') => app.jump_top(store),
        KeyCode::End | KeyCode::Char('G') => app.jump_bottom(store)?,
        KeyCode::Enter => match app.active_tab {
            ActiveTab::Plays => {
                app.show_details = !app.show_details;
                app.refresh_play_details(store);
            }
            ActiveTab::Tracks | ActiveTab::Artists => app.drill_down_to_plays(store)?,
            _ => {}
        },
        KeyCode::Char('/') if app.active_tab != ActiveTab::Overview => {
            app.editing_filter = true;
            app.status_line =
                "Search entire library by artist, track, or album (Enter to apply, Esc to cancel)"
                    .into();
        }
        KeyCode::Char('f')
            if matches!(
                app.active_tab,
                ActiveTab::Plays | ActiveTab::Tracks | ActiveTab::Artists
            ) =>
        {
            app.cycle_source_filter(store)?;
        }
        KeyCode::Char('c')
            if app.active_tab != ActiveTab::Overview
                && (!app.filter_text.is_empty() || app.source_filter.is_some()) =>
        {
            app.filter_text.clear();
            app.source_filter = None;
            app.apply_search(store)?;
        }
        KeyCode::Char('s') if app.active_tab == ActiveTab::Dedupe => {
            app.force_split_selected(store)?;
        }
        KeyCode::Char('m')
            if app.active_tab == ActiveTab::Dedupe || app.active_tab == ActiveTab::Plays =>
        {
            app.force_merge_selected(store)?;
        }
        KeyCode::Char('r') => {
            app.reload(store)?;
            app.status_line = "Reloaded library from database".to_string();
        }
        _ => {}
    }

    Ok(false)
}
