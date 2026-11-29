//! Rendering: a pure function from [`App`] state to widgets.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, Paragraph, Tabs};

use crate::app::App;
use crate::page::Page;

const HELP: &str = " Tab/Shift-Tab or h/l: switch page   1-6: jump   q/Esc: quit ";

/// Draw the whole interface into `frame`.
pub fn render(app: &App, frame: &mut Frame<'_>) {
    let [tabs_area, body_area, help_area] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(0),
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

    let body = Paragraph::new(format!("{} is not implemented yet.", app.page().title()))
        .alignment(Alignment::Center)
        .block(Block::new().borders(Borders::LEFT | Borders::RIGHT | Borders::BOTTOM));
    frame.render_widget(body, body_area);

    let help = Paragraph::new(HELP).style(Style::new().add_modifier(Modifier::DIM));
    frame.render_widget(help, help_area);
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::render;
    use crate::app::App;
    use crate::page::Page;

    fn screen(app: &App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test backend");
        terminal.draw(|frame| render(app, frame)).expect("draw");
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect()
    }

    #[test]
    fn every_page_title_is_in_the_tab_bar() {
        let text = screen(&App::new(), 100, 10);
        for page in Page::ALL {
            assert!(
                text.contains(page.title()),
                "{} missing from {text}",
                page.title()
            );
        }
    }

    #[test]
    fn body_names_the_current_page() {
        let text = screen(&App::new(), 100, 10);
        assert!(
            text.contains("Containers is not implemented yet."),
            "{text}"
        );
    }

    #[test]
    fn tiny_terminals_do_not_panic() {
        for (width, height) in [(0, 0), (1, 1), (5, 2), (20, 3)] {
            let _ = screen(&App::new(), width, height);
        }
    }
}
