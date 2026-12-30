//! `Tracks` and `Artists` ranked tab views for the interactive terminal UI.

use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, Paragraph, Row, Table, TableState};

use crate::commands::fmt_count;
use crate::commands::query_doctor::format_total_ms;
use crate::tui::app::AppState;
use crate::tui::ui::{AMBER, BG_CHASSIS, CYAN, FG, GREEN, MUTED, format_utc_short, panel_block};

pub fn render_tracks_tab(frame: &mut Frame<'_>, area: Rect, app: &AppState) {
    let body = render_search_strip(frame, area, app, "SEARCH TRACKS");
    let rows: Vec<Row<'_>> = app
        .tracks
        .iter()
        .map(|t| {
            Row::new(vec![
                Cell::from(fmt_count(t.play_count)).style(Style::default().fg(GREEN)),
                Cell::from(t.artist.as_str()).style(Style::default().fg(FG)),
                Cell::from(t.track.as_str()).style(Style::default().fg(FG)),
                Cell::from(format_total_ms(t.total_ms)).style(Style::default().fg(MUTED)),
                Cell::from(format_utc_short(t.last_played_utc)).style(Style::default().fg(MUTED)),
            ])
        })
        .collect();

    let title = format!("TOP TRACKS ({} shown)", fmt_count(app.tracks.len() as u64));
    let table = Table::new(
        rows,
        [
            Constraint::Length(9),
            Constraint::Percentage(30),
            Constraint::Percentage(38),
            Constraint::Length(10),
            Constraint::Length(16),
        ],
    )
    .header(
        Row::new(["PLAYS", "ARTIST", "TRACK", "TIME", "LAST PLAYED"])
            .style(Style::default().fg(CYAN).add_modifier(Modifier::BOLD)),
    )
    .row_highlight_style(
        Style::default()
            .bg(CYAN)
            .fg(BG_CHASSIS)
            .add_modifier(Modifier::BOLD),
    )
    .block(panel_block(&title));

    let mut state = TableState::default();
    if !app.tracks.is_empty() {
        state.select(Some(app.selected_track));
    }
    frame.render_stateful_widget(table, body, &mut state);
}

pub fn render_artists_tab(frame: &mut Frame<'_>, area: Rect, app: &AppState) {
    let body = render_search_strip(frame, area, app, "SEARCH ARTISTS");
    let rows: Vec<Row<'_>> = app
        .artists
        .iter()
        .map(|a| {
            Row::new(vec![
                Cell::from(fmt_count(a.play_count)).style(Style::default().fg(GREEN)),
                Cell::from(a.artist.as_str()).style(Style::default().fg(FG)),
                Cell::from(fmt_count(a.unique_tracks)).style(Style::default().fg(CYAN)),
                Cell::from(format_total_ms(a.total_ms)).style(Style::default().fg(MUTED)),
                Cell::from(format_utc_short(a.last_played_utc)).style(Style::default().fg(MUTED)),
            ])
        })
        .collect();

    let title = format!(
        "TOP ARTISTS ({} shown)",
        fmt_count(app.artists.len() as u64)
    );
    let table = Table::new(
        rows,
        [
            Constraint::Length(9),
            Constraint::Percentage(46),
            Constraint::Length(10),
            Constraint::Length(12),
            Constraint::Length(16),
        ],
    )
    .header(
        Row::new(["PLAYS", "ARTIST", "TRACKS", "TIME", "LAST PLAYED"])
            .style(Style::default().fg(CYAN).add_modifier(Modifier::BOLD)),
    )
    .row_highlight_style(
        Style::default()
            .bg(CYAN)
            .fg(BG_CHASSIS)
            .add_modifier(Modifier::BOLD),
    )
    .block(panel_block(&title));

    let mut state = TableState::default();
    if !app.artists.is_empty() {
        state.select(Some(app.selected_artist));
    }
    frame.render_stateful_widget(table, body, &mut state);
}

pub(crate) fn render_search_strip(
    frame: &mut Frame<'_>,
    area: Rect,
    app: &AppState,
    title: &str,
) -> Rect {
    if !app.editing_filter && app.filter_text.is_empty() && app.source_filter.is_none() {
        return area;
    }
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(5)])
        .split(area);
    let cursor = if app.editing_filter { "▌" } else { "" };
    let mut spans = vec![
        Span::styled(
            " / ",
            Style::default().fg(CYAN).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("{}{}", app.filter_text, cursor),
            Style::default().fg(FG),
        ),
    ];
    if let Some(src) = app.source_filter {
        spans.push(Span::styled(
            format!("   [source: {src}]"),
            Style::default().fg(AMBER),
        ));
    }
    frame.render_widget(
        Paragraph::new(Line::from(spans)).block(panel_block(title)),
        rows[0],
    );
    rows[1]
}
