//! `Merged` and `Overview` tab views for the interactive terminal UI.

use listenlog_core::MatchReason;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, Paragraph, Row, Table, TableState, Wrap};

use crate::commands::fmt_count;
use crate::tui::app::AppState;
use crate::tui::ui::{
    AMBER, BG_CHASSIS, CYAN, FG, GREEN, MUTED, format_ms, format_utc_short, panel_block,
};

pub fn render_merged_tab(frame: &mut Frame<'_>, area: Rect, app: &AppState) {
    let body = if app.editing_filter || !app.filter_text.is_empty() {
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(3), Constraint::Min(5)])
            .split(area);
        let cursor = if app.editing_filter { "▌" } else { "" };
        let filter_p = Paragraph::new(Line::from(vec![
            Span::styled(
                " / ",
                Style::default().fg(CYAN).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{}{}", app.filter_text, cursor),
                Style::default().fg(FG),
            ),
        ]))
        .block(panel_block("SEARCH MERGED PLAYS"));
        frame.render_widget(filter_p, rows[0]);
        rows[1]
    } else {
        area
    };

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(body);

    let rows: Vec<Row<'_>> = app
        .merged
        .iter()
        .map(|p| {
            let reason = p
                .sources
                .iter()
                .find(|s| s.match_reason != MatchReason::Primary)
                .map(|s| s.match_reason)
                .unwrap_or(MatchReason::Primary);
            Row::new(vec![
                Cell::from(format_utc_short(p.listen.started_at_utc))
                    .style(Style::default().fg(MUTED)),
                Cell::from(p.listen.artist.as_str()).style(Style::default().fg(FG)),
                Cell::from(p.listen.track.as_str()).style(Style::default().fg(FG)),
                Cell::from(reason.as_str()).style(reason_color(reason)),
                Cell::from(format!("×{}", p.sources.len())).style(Style::default().fg(CYAN)),
            ])
        })
        .collect();

    let header = Row::new(["DATE (UTC)", "ARTIST", "TRACK", "MATCH", "N"])
        .style(Style::default().fg(CYAN).add_modifier(Modifier::BOLD));
    let title = format!(
        "MERGED PLAYS ({} of {})",
        fmt_count(app.merged.len() as u64),
        fmt_count(app.total_matching_merged)
    );
    let table = Table::new(
        rows,
        [
            Constraint::Length(16),
            Constraint::Percentage(26),
            Constraint::Percentage(32),
            Constraint::Length(16),
            Constraint::Length(4),
        ],
    )
    .header(header)
    .row_highlight_style(
        Style::default()
            .bg(CYAN)
            .fg(BG_CHASSIS)
            .add_modifier(Modifier::BOLD),
    )
    .block(panel_block(&title));

    let mut state = TableState::default();
    if !app.merged.is_empty() {
        state.select(Some(app.selected_merged));
    }
    frame.render_stateful_widget(table, cols[0], &mut state);

    let detail_lines = match app.merged.get(app.selected_merged) {
        Some(item) => {
            let mut out = vec![
                Line::from(vec![
                    Span::styled("Saved manual rules: ", Style::default().fg(MUTED)),
                    Span::styled(
                        app.overrides.len().to_string(),
                        Style::default().fg(AMBER).add_modifier(Modifier::BOLD),
                    ),
                ]),
                Line::from(""),
            ];
            for src in &item.sources {
                out.push(Line::from(vec![
                    Span::styled(
                        format!("Record #{}  ", src.id),
                        Style::default().fg(CYAN).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(src.source.as_str(), Style::default().fg(FG)),
                    Span::styled(
                        format!("  {} (Δ{}s)", src.match_reason.as_str(), src.delta_secs),
                        reason_color(src.match_reason),
                    ),
                ]));
                out.push(Line::from(Span::styled(
                    format!("  {} — {}", src.artist_raw, src.track_raw),
                    Style::default().fg(FG),
                )));
                out.push(Line::from(Span::styled(
                    format!(
                        "  {}  duration {}",
                        format_utc_short(src.started_at_utc),
                        format_ms(src.ms_played)
                    ),
                    Style::default().fg(MUTED),
                )));
                out.push(Line::from(""));
            }
            out
        }
        None => vec![Line::from(Span::styled(
            "No merged plays match the current search.",
            Style::default().fg(MUTED),
        ))],
    };

    let detail = Paragraph::new(detail_lines)
        .wrap(Wrap { trim: true })
        .block(panel_block("SOURCE RECORDS ([s] Split  [m] Keep Merged)"));
    frame.render_widget(detail, cols[1]);
}

pub fn render_overview_tab(frame: &mut Frame<'_>, area: Rect, app: &AppState) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(44), Constraint::Percentage(56)])
        .split(area);

    let total_raw = app.stats.raw_events.max(1) as f64;
    let src_rows: Vec<Row<'_>> = app
        .stats
        .sources
        .iter()
        .map(|s| {
            let pct = (s.raw_events as f64 / total_raw) * 100.0;
            Row::new(vec![
                Cell::from(s.source.as_str()).style(Style::default().fg(CYAN)),
                Cell::from(fmt_count(s.raw_events)).style(Style::default().fg(FG)),
                Cell::from(fmt_count(s.primary_listens)).style(Style::default().fg(GREEN)),
                Cell::from(format!("{pct:.1}%")).style(Style::default().fg(AMBER)),
            ])
        })
        .collect();

    let span_label = match (app.stats.earliest_utc, app.stats.latest_utc) {
        (Some(e), Some(l)) => format!(
            "SOURCES ({} → {})",
            format_utc_short(e),
            format_utc_short(l)
        ),
        _ => "SOURCES".to_string(),
    };

    let src_table = Table::new(
        src_rows,
        [
            Constraint::Length(20),
            Constraint::Length(14),
            Constraint::Length(16),
            Constraint::Length(10),
        ],
    )
    .header(
        Row::new(["SOURCE", "RAW RECORDS", "PRIMARY PLAYS", "SHARE"])
            .style(Style::default().fg(CYAN).add_modifier(Modifier::BOLD)),
    )
    .block(panel_block(&span_label));
    frame.render_widget(src_table, rows[0]);

    let bottom = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(rows[1]);

    let artist_rows: Vec<Row<'_>> = app
        .stats
        .top_artists
        .iter()
        .map(|a| {
            Row::new(vec![
                Cell::from(a.label.as_str()).style(Style::default().fg(FG)),
                Cell::from(fmt_count(a.play_count)).style(Style::default().fg(GREEN)),
            ])
        })
        .collect();
    let artists_table = Table::new(artist_rows, [Constraint::Min(10), Constraint::Length(10)])
        .header(
            Row::new(["ARTIST", "PLAYS"])
                .style(Style::default().fg(CYAN).add_modifier(Modifier::BOLD)),
        )
        .block(panel_block("TOP ARTISTS"));
    frame.render_widget(artists_table, bottom[0]);

    let track_rows: Vec<Row<'_>> = app
        .stats
        .top_tracks
        .iter()
        .map(|t| {
            let label = match &t.secondary {
                Some(artist) => format!("{artist} — {}", t.label),
                None => t.label.clone(),
            };
            Row::new(vec![
                Cell::from(label).style(Style::default().fg(FG)),
                Cell::from(fmt_count(t.play_count)).style(Style::default().fg(GREEN)),
            ])
        })
        .collect();
    let tracks_table = Table::new(track_rows, [Constraint::Min(10), Constraint::Length(10)])
        .header(
            Row::new(["TRACK", "PLAYS"])
                .style(Style::default().fg(CYAN).add_modifier(Modifier::BOLD)),
        )
        .block(panel_block("TOP TRACKS"));
    frame.render_widget(tracks_table, bottom[1]);
}

pub fn reason_color(reason: MatchReason) -> Style {
    match reason {
        MatchReason::FuzzyWindow => Style::default().fg(AMBER),
        MatchReason::Manual => Style::default().fg(CYAN),
        MatchReason::ExactWindow | MatchReason::IntervalWindow | MatchReason::Primary => {
            Style::default().fg(GREEN)
        }
    }
}
