//! Rendering: a pure function from [`App`] state to widgets.

mod containers;

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Tabs, Wrap};

use crate::app::App;
use crate::engine::Connection;
use crate::page::Page;

/// Draw the whole interface into `frame`.
pub fn render(app: &App, frame: &mut Frame<'_>) {
    let [tabs_area, body_area, status_area, help_area] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(0),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    let titles = Page::ALL.iter().map(|page| Line::from(page.title()));
    let tabs = Tabs::new(titles)
        .select(app.page().index())
        .block(Block::bordered().title(" skie "))
        .highlight_style(
            Style::new()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        );
    frame.render_widget(tabs, tabs_area);

    render_body(app, frame, body_area);
    frame.render_widget(status_line(app), status_area);
    frame.render_widget(
        Paragraph::new(help(app)).style(Style::new().add_modifier(Modifier::DIM)),
        help_area,
    );
}

fn render_body(app: &App, frame: &mut Frame<'_>, area: Rect) {
    if *app.connection() != Connection::Running {
        let message = Paragraph::new(app.connection().describe())
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true })
            .block(Block::new().borders(Borders::LEFT | Borders::RIGHT | Borders::BOTTOM));
        frame.render_widget(message, area);
        return;
    }
    match app.page() {
        Page::Containers => containers::render(app, frame, area),
        other => {
            let message = Paragraph::new(format!("{} is not implemented yet.", other.title()))
                .alignment(Alignment::Center)
                .block(Block::new().borders(Borders::LEFT | Borders::RIGHT | Borders::BOTTOM));
            frame.render_widget(message, area);
        }
    }
}

/// The notice if there is one, else the connection state.
fn status_line(app: &App) -> Paragraph<'static> {
    if let Some(notice) = app.notice() {
        let color = if notice.is_error {
            Color::Red
        } else {
            Color::Green
        };
        return Paragraph::new(Span::styled(
            format!(" {}", notice.text),
            Style::new().fg(color),
        ));
    }
    let info = &app.snapshot().info;
    let text = if *app.connection() == Connection::Running {
        format!(
            " ● Podman {} on {}",
            info.version.version, info.host.hostname
        )
    } else {
        format!(" ○ {}", app.connection().describe())
    };
    Paragraph::new(text)
}

fn help(app: &App) -> &'static str {
    use crate::containers::Mode;
    if app.page() != Page::Containers {
        return " Tab/Shift-Tab or h/l: switch page   1-6: jump   q/Esc: quit ";
    }
    match app.containers().mode() {
        Mode::Filtering => " type to filter   Enter: keep   Esc: clear ",
        Mode::ConfirmRemove { .. } => " y: remove   any other key: cancel ",
        Mode::Browsing => {
            " j/k: move   s: start   x: stop   r: restart   d: remove   /: filter   R: refresh   Tab: page   q: quit "
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use skie_podman::models::{Container, PortMapping};

    use super::render;
    use crate::app::App;
    use crate::engine::{Connection, Msg, Snapshot};
    use crate::page::Page;

    fn screen(app: &App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test backend");
        terminal.draw(|frame| render(app, frame)).expect("draw");
        let buffer = terminal.backend().buffer();
        buffer
            .content()
            .chunks(usize::from(width.max(1)))
            .map(|row| {
                row.iter()
                    .map(ratatui::buffer::Cell::symbol)
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn app() -> App {
        let (commands, _inbox) = mpsc::channel();
        App::new(commands)
    }

    fn connected(containers: Vec<Container>) -> App {
        let mut app = app();
        app.handle_msg(Msg::State {
            connection: Connection::Running,
            snapshot: Some(Box::new(Snapshot {
                containers,
                ..Snapshot::default()
            })),
        });
        app
    }

    fn container(name: &str, state: &str) -> Container {
        Container {
            id: format!("id-{name}"),
            names: vec![name.to_owned()],
            image: "docker.io/library/nginx:latest".to_owned(),
            state: state.to_owned(),
            status: "Up 3 minutes".to_owned(),
            ports: vec![PortMapping {
                host_port: 8080,
                container_port: 80,
                range: 1,
                protocol: "tcp".to_owned(),
                ..PortMapping::default()
            }],
            ..Container::default()
        }
    }

    #[test]
    fn every_page_title_is_in_the_tab_bar() {
        let text = screen(&app(), 100, 10);
        for page in Page::ALL {
            assert!(
                text.contains(page.title()),
                "{} missing from {text}",
                page.title()
            );
        }
    }

    #[test]
    fn a_missing_engine_explains_itself_instead_of_showing_a_list() {
        let mut app = app();
        app.handle_msg(Msg::State {
            connection: Connection::NoPodman,
            snapshot: None,
        });
        let text = screen(&app, 100, 10);
        assert!(text.contains("Podman is not installed"), "{text}");
    }

    #[test]
    fn connected_containers_are_listed_with_their_details() {
        let app = connected(vec![container("web", "running"), container("db", "exited")]);
        let text = screen(&app, 120, 12);
        for expected in [
            "web",
            "db",
            "nginx:latest",
            "running",
            "exited",
            "8080->80/tcp",
            "Up 3 minutes",
        ] {
            assert!(text.contains(expected), "{expected} missing from {text}");
        }
    }

    #[test]
    fn an_empty_engine_says_there_are_no_containers() {
        let text = screen(&connected(Vec::new()), 100, 10);
        assert!(text.contains("No containers"), "{text}");
    }

    #[test]
    fn the_filter_is_shown_and_applied() {
        let mut app = connected(vec![container("web", "running"), container("db", "exited")]);
        for code in ['/', 'w', 'e'] {
            app.handle_key(KeyEvent::new(KeyCode::Char(code), KeyModifiers::NONE));
        }
        let text = screen(&app, 120, 12);
        assert!(text.contains("/we"), "filter text missing from {text}");
        assert!(text.contains("web"), "match missing from {text}");
        assert!(!text.contains("exited"), "non-match still shown in {text}");
    }

    #[test]
    fn the_remove_prompt_names_the_container() {
        let mut app = connected(vec![container("web", "running")]);
        app.handle_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));
        let text = screen(&app, 120, 14);
        assert!(text.contains("Remove web?"), "{text}");
    }

    #[test]
    fn other_pages_are_placeholders() {
        let mut app = connected(Vec::new());
        app.handle_key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE));
        let text = screen(&app, 100, 10);
        assert!(text.contains("Pods is not implemented yet."), "{text}");
    }

    #[test]
    fn tiny_terminals_do_not_panic() {
        let app = connected(vec![container("web", "running")]);
        for (width, height) in [(0, 0), (1, 1), (5, 2), (20, 3), (30, 6)] {
            let _ = screen(&app, width, height);
        }
    }
}
