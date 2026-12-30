//! Top-level TUI layout and dark color palette.

use listenlog_core::exporters::format_utc_iso;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::commands::fmt_count;
use crate::tui::app::{ActiveTab, AppState};
use crate::tui::{ui_log, ui_ranked, ui_views};

pub const BG_CHASSIS: Color = Color::Rgb(12, 14, 17);
pub const BG_PANEL: Color = Color::Rgb(18, 21, 26);
pub const BORDER: Color = Color::Rgb(35, 40, 50);
pub const CYAN: Color = Color::Rgb(34, 211, 238);
pub const AMBER: Color = Color::Rgb(245, 158, 11);
pub const GREEN: Color = Color::Rgb(16, 185, 129);
pub const MUTED: Color = Color::Rgb(148, 163, 184);
pub const FG: Color = Color::Rgb(226, 232, 240);

pub fn render(frame: &mut Frame<'_>, app: &AppState) {
    let area = frame.area();
    frame.render_widget(
        Block::default().style(Style::default().bg(BG_CHASSIS)),
        area,
    );

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(3),
        ])
        .split(area);

    render_header(frame, chunks[0], app);

    match app.active_tab {
        ActiveTab::Plays => ui_log::render_plays_tab(frame, chunks[1], app),
        ActiveTab::Tracks => ui_ranked::render_tracks_tab(frame, chunks[1], app),
        ActiveTab::Artists => ui_ranked::render_artists_tab(frame, chunks[1], app),
        ActiveTab::Overview => ui_views::render_overview_tab(frame, chunks[1], app),
        ActiveTab::Dedupe => ui_views::render_dedupe_tab(frame, chunks[1], app),
    }

    render_footer(frame, chunks[2], app);
}

fn render_header(frame: &mut Frame<'_>, area: Rect, app: &AppState) {
    let tabs = [
        ActiveTab::Plays,
        ActiveTab::Tracks,
        ActiveTab::Artists,
        ActiveTab::Overview,
    ];
    let mut spans = vec![
        Span::styled(
            " LISTENLOG ",
            Style::default()
                .fg(BG_CHASSIS)
                .bg(CYAN)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("  ", Style::default()),
    ];

    for (idx, tab) in tabs.iter().enumerate() {
        let active = *tab == app.active_tab;
        let style = if active {
            Style::default().fg(CYAN).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(MUTED)
        };
        spans.push(Span::styled(
            format!("[{}] {}  ", idx + 1, tab.title()),
            style,
        ));
    }

    if app.active_tab == ActiveTab::Dedupe {
        spans.push(Span::styled(
            " [DEDUPE MANAGER]  ",
            Style::default()
                .fg(BG_CHASSIS)
                .bg(AMBER)
                .add_modifier(Modifier::BOLD),
        ));
    }

    spans.push(Span::styled("│ ", Style::default().fg(BORDER)));
    spans.push(Span::styled("Plays ", Style::default().fg(MUTED)));
    spans.push(Span::styled(
        fmt_count(app.stats.canonical_listens),
        Style::default().fg(GREEN).add_modifier(Modifier::BOLD),
    ));
    spans.push(Span::styled("  Raw ", Style::default().fg(MUTED)));
    spans.push(Span::styled(
        fmt_count(app.stats.raw_events),
        Style::default().fg(FG),
    ));

    let header = Paragraph::new(Line::from(spans)).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(BORDER))
            .style(Style::default().bg(BG_PANEL).fg(FG)),
    );
    frame.render_widget(header, area);
}

fn render_footer(frame: &mut Frame<'_>, area: Rect, app: &AppState) {
    let keys = match app.active_tab {
        ActiveTab::Plays => {
            "[↑/↓] Move  [/] Search  [f] Source  [c] Clear  [Enter] Details  [d] Dedupe  [q] Quit"
        }
        ActiveTab::Tracks | ActiveTab::Artists => {
            "[↑/↓] Move  [/] Search  [f] Source  [Enter] View Plays  [d] Dedupe  [q] Quit"
        }
        ActiveTab::Overview => "[1-4/Tab] Switch Tab  [d] Dedupe  [r] Reload  [q] Quit",
        ActiveTab::Dedupe => {
            "[↑/↓] Move  [/] Search  [s] Split  [m] Keep Merged  [d] Back  [q] Quit"
        }
    };

    let line = Line::from(vec![
        Span::styled(" ", Style::default()),
        Span::styled(&app.status_line, Style::default().fg(CYAN)),
        Span::styled("   │   ", Style::default().fg(BORDER)),
        Span::styled(keys, Style::default().fg(MUTED)),
    ]);

    let footer = Paragraph::new(line).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(BORDER))
            .style(Style::default().bg(BG_PANEL).fg(FG)),
    );
    frame.render_widget(footer, area);
}

pub fn panel_block(title: &str) -> Block<'_> {
    Block::default()
        .title(Span::styled(
            format!(" {title} "),
            Style::default().fg(MUTED).add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(BORDER))
        .style(Style::default().bg(BG_PANEL).fg(FG))
}

pub fn format_utc_short(ts: i64) -> String {
    let iso = format_utc_iso(ts);
    iso.get(..16)
        .map(|prefix| prefix.replace('T', " "))
        .unwrap_or(iso)
}

pub fn format_ms(ms: Option<i64>) -> String {
    match ms {
        Some(v) if v >= 0 => {
            let secs = v / 1000;
            format!("{}:{:02}", secs / 60, secs % 60)
        }
        _ => "—".to_string(),
    }
}
