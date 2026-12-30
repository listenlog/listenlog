//! `Plays` tab view: full-library searchable history table and Source Details side-pane.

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
use crate::tui::ui_views::reason_color;

pub fn render_plays_tab(frame: &mut Frame<'_>, area: Rect, app: &AppState) {
    let body = if app.editing_filter || !app.filter_text.is_empty() || app.source_filter.is_some() {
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
        let filter_p = Paragraph::new(Line::from(spans)).block(panel_block("SEARCH LIBRARY"));
        frame.render_widget(filter_p, rows[0]);
        rows[1]
    } else {
        area
    };

    let cols = if app.show_details {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(64), Constraint::Percentage(36)])
            .split(body)
    } else {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(100)])
            .split(body)
    };

    let rows: Vec<Row<'_>> = app
        .listens
        .iter()
        .map(|l| {
            let src_style = if l.source_count > 1 {
                Style::default().fg(GREEN)
            } else {
                Style::default().fg(MUTED)
            };
            Row::new(vec![
                Cell::from(format_utc_short(l.started_at_utc)).style(Style::default().fg(MUTED)),
                Cell::from(l.artist.as_str()).style(Style::default().fg(FG)),
                Cell::from(l.track.as_str()).style(Style::default().fg(FG)),
                Cell::from(format_ms(l.ms_played)).style(Style::default().fg(MUTED)),
                Cell::from(l.primary_source.as_str()).style(src_style),
                Cell::from(format!("×{}", l.source_count)).style(src_style),
            ])
        })
        .collect();

    let header = Row::new(["DATE (UTC)", "ARTIST", "TRACK", "TIME", "SOURCE", "N"])
        .style(Style::default().fg(CYAN).add_modifier(Modifier::BOLD));

    let title = format!(
        "PLAY HISTORY ({} of {})",
        fmt_count(app.listens.len() as u64),
        fmt_count(app.total_matching_plays)
    );

    let table = Table::new(
        rows,
        [
            Constraint::Length(16),
            Constraint::Percentage(26),
            Constraint::Percentage(34),
            Constraint::Length(6),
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
    if !app.listens.is_empty() {
        state.select(Some(app.selected_play));
    }
    frame.render_stateful_widget(table, cols[0], &mut state);

    if app.show_details && cols.len() > 1 {
        render_details_pane(frame, cols[1], app);
    }
}

fn render_details_pane(frame: &mut Frame<'_>, area: Rect, app: &AppState) {
    let lines = match &app.selected_details {
        Some(item) => {
            let mut out = vec![
                Line::from(vec![
                    Span::styled("Play #", Style::default().fg(MUTED)),
                    Span::styled(
                        item.listen.id.to_string(),
                        Style::default().fg(CYAN).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!("  ({} source record(s))", item.sources.len()),
                        Style::default().fg(GREEN),
                    ),
                ]),
                Line::from(Span::styled(
                    format!("{} — {}", item.listen.artist, item.listen.track),
                    Style::default().fg(FG).add_modifier(Modifier::BOLD),
                )),
                Line::from(Span::styled(
                    format!("Album: {}", item.listen.album.as_deref().unwrap_or("—")),
                    Style::default().fg(MUTED),
                )),
                Line::from(""),
            ];
            for src in &item.sources {
                out.push(Line::from(vec![
                    Span::styled(format!("#{} ", src.id), Style::default().fg(CYAN)),
                    Span::styled(src.source.as_str(), Style::default().fg(FG)),
                    Span::styled(
                        format!("  [{} Δ{}s]", src.match_reason.as_str(), src.delta_secs),
                        reason_color(src.match_reason),
                    ),
                ]));
                out.push(Line::from(Span::styled(
                    format!(
                        "   {}  duration {}",
                        format_utc_short(src.started_at_utc),
                        format_ms(src.ms_played)
                    ),
                    Style::default().fg(MUTED),
                )));
            }
            out
        }
        None => vec![Line::from(Span::styled(
            "Select a play to inspect its source records",
            Style::default().fg(MUTED),
        ))],
    };

    let pane = Paragraph::new(lines)
        .wrap(Wrap { trim: true })
        .block(panel_block("SOURCE DETAILS"));
    frame.render_widget(pane, area);
}
