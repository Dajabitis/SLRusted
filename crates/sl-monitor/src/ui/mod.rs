//! Root layout: title, tab bar, body, notice and footer.

mod cpu;
mod gameplay;
mod help;
mod logs;
mod memory;
mod network;
mod overview;
mod physics;
mod profiler;
pub mod widgets;

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Tabs};

use crate::app::App;
use crate::model::{Tab, fmt_uptime};
use widgets::{BG, CYAN, DIM, GREEN, RED, TEXT, YELLOW};

pub fn render(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    frame.render_widget(Block::default().style(Style::default().bg(BG)), area);
    if area.width < 60 || area.height < 14 {
        let text = vec![
            Line::from(Span::styled(
                "SL-MONITOR",
                Style::default().fg(CYAN).add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from(Span::styled(
                format!(
                    "Terminal too small: {}x{}. Minimum 60x14; recommended 120x32.",
                    area.width, area.height
                ),
                Style::default().fg(YELLOW),
            )),
            Line::from(Span::styled(
                "q / F10 exits the monitor.",
                Style::default().fg(DIM),
            )),
        ];
        frame.render_widget(
            Paragraph::new(text)
                .alignment(Alignment::Center)
                .style(Style::default().bg(BG)),
            area,
        );
        return;
    }
    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(8),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .split(area);
    render_title(frame, rows[0], app);
    render_tabs(frame, rows[1], app);
    match app.tab {
        Tab::Overview => overview::render(frame, rows[2], app),
        Tab::CpuWorkers => cpu::render(frame, rows[2], app),
        Tab::Gameplay => gameplay::render(frame, rows[2], app),
        Tab::Physics => physics::render(frame, rows[2], app),
        Tab::Network => network::render(frame, rows[2], app),
        Tab::Memory => memory::render(frame, rows[2], app),
        Tab::Profiler => profiler::render(frame, rows[2], app),
        Tab::Logs => logs::render(frame, rows[2], app),
    }
    render_notice(frame, rows[3], app);
    render_footer(frame, rows[4], app);
    if app.help {
        help::render(frame, area, app);
    }
}

fn render_title(frame: &mut Frame, area: Rect, app: &App) {
    let (status, color) = match &app.connection {
        crate::model::Connection::Connecting => ("CONNECTING", YELLOW),
        crate::model::Connection::Live { .. } => ("LIVE", GREEN),
        crate::model::Connection::Degraded { .. } => ("STALE", YELLOW),
        crate::model::Connection::Disconnected { .. } => ("DISCONNECTED", RED),
    };
    let snapshot = app.snapshot();
    let name = snapshot
        .server
        .name
        .clone()
        .unwrap_or_else(|| "SLRusted".into());
    let version = snapshot
        .server
        .version
        .as_deref()
        .map_or_else(String::new, |version| format!(" {version}"));
    let age = app
        .telemetry
        .received_at
        .map(|at| format!("{:.1}s ago", at.elapsed().as_secs_f64()))
        .unwrap_or_else(|| "never".into());
    let mut spans = vec![
        Span::styled(
            " SLRUSTED MONITOR ",
            Style::default()
                .fg(BG)
                .bg(CYAN)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("  ", Style::default()),
        Span::styled(
            status.to_string(),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("  {name}{version}  "),
            Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("source: {}", app.source_label()),
            Style::default().fg(DIM),
        ),
        Span::styled(
            format!(
                "  up {}  {} cores  {}{}",
                fmt_uptime(snapshot.server.uptime_secs),
                app.local.cores.len(),
                if app.paused { "PAUSED  " } else { "" },
                age
            ),
            Style::default().fg(DIM),
        ),
    ];
    if let Some(fetch) = app.telemetry.fetch_ms {
        spans.push(Span::styled(
            format!("  fetch {fetch}ms"),
            Style::default().fg(DIM),
        ));
    }
    frame.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().bg(BG)),
        area,
    );
}

fn render_tabs(frame: &mut Frame, area: Rect, app: &App) {
    let titles: Vec<Line> = Tab::ALL
        .iter()
        .map(|tab| {
            Line::from(vec![
                Span::styled(format!(" {} ", tab.number() + 1), Style::default().fg(DIM)),
                Span::styled(tab.title(), Style::default().fg(TEXT)),
                Span::raw(" "),
            ])
        })
        .collect();
    let tabs = Tabs::new(titles)
        .select(app.tab.number())
        .highlight_style(
            Style::default()
                .fg(BG)
                .bg(CYAN)
                .add_modifier(Modifier::BOLD),
        )
        .divider(Span::styled("·", Style::default().fg(DIM)))
        .style(Style::default().bg(BG));
    frame.render_widget(tabs, area);
}

fn render_notice(frame: &mut Frame, area: Rect, app: &App) {
    let (text, color) = if let Some((notice, _)) = &app.notice {
        (notice.clone(), YELLOW)
    } else if let Some((error, failures)) = app.connection.detail() {
        (format!("{error} (failure {failures})"), RED)
    } else if app.failures > 0 {
        (format!("{} consecutive failures", app.failures), YELLOW)
    } else {
        (String::new(), DIM)
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(text, Style::default().fg(color))))
            .style(Style::default().bg(BG)),
        area,
    );
}

fn render_footer(frame: &mut Frame, area: Rect, app: &App) {
    let text = format!(
        " F1 help · 1-8/Tab tabs · s/S sort · p {} · e export · r refresh · q/F10 quit   {}",
        if app.paused { "resume" } else { "pause" },
        app.sources_label()
    );
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(text, Style::default().fg(DIM))))
            .style(Style::default().bg(BG)),
        area,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Parsed, parse};
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn all_tabs_and_help_render_at_supported_and_small_sizes() {
        let Parsed::Run(options) = parse(["--telemetry", "http://127.0.0.1:9700/v1/snapshot"])
        else {
            panic!("options")
        };
        let mut app = App::new(*options);
        for (width, height) in [(40, 10), (60, 14), (80, 24), (120, 32), (200, 60)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("terminal");
            for tab in Tab::ALL {
                app.tab = tab;
                app.help = false;
                terminal
                    .draw(|frame| render(frame, &mut app))
                    .expect("tab render");
                app.help = true;
                terminal
                    .draw(|frame| render(frame, &mut app))
                    .expect("help render");
            }
        }
    }
}
