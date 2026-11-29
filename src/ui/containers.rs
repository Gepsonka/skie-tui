//! The Containers page: a filterable table with a remove prompt.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Flex, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Cell, Clear, Paragraph, Row, Table, TableState};
use skie_podman::models::{Container, ContainerState};

use crate::app::App;
use crate::containers::{Mode, format_ports};

pub(super) fn render(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let view = app.containers();
    let all = &app.snapshot().containers;
    let rows = view.visible(all);

    let filter = match view.mode() {
        Mode::Filtering => format!("/{}█ ", view.filter()),
        _ if view.filter().is_empty() => String::new(),
        _ => format!("/{} ", view.filter()),
    };
    let block = Block::bordered().title(format!(
        " Containers ({}/{}) {filter}",
        rows.len(),
        all.len()
    ));

    if rows.is_empty() {
        let text = if all.is_empty() {
            "No containers yet."
        } else {
            "No containers match the filter."
        };
        frame.render_widget(
            Paragraph::new(text)
                .alignment(Alignment::Center)
                .block(block),
            area,
        );
        return;
    }

    let header = Row::new(["NAME", "IMAGE", "STATE", "STATUS", "PORTS"])
        .style(Style::new().add_modifier(Modifier::BOLD | Modifier::DIM));
    let body = rows.iter().map(|container| {
        Row::new([
            Cell::from(container.name().to_owned()),
            Cell::from(container.image.clone()),
            Cell::from(container.state.clone()).style(state_style(container)),
            Cell::from(container.status.clone()),
            Cell::from(format_ports(&container.ports)),
        ])
    });
    let table = Table::new(
        body,
        [
            Constraint::Percentage(20),
            Constraint::Percentage(28),
            Constraint::Length(9),
            Constraint::Percentage(18),
            Constraint::Fill(1),
        ],
    )
    .header(header)
    .block(block)
    .highlight_symbol("▶ ")
    .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    let mut state = TableState::default().with_selected(view.selected_index(&rows));
    frame.render_stateful_widget(table, area, &mut state);

    if let Mode::ConfirmRemove { name, .. } = view.mode() {
        render_confirm(frame, area, name);
    }
}

fn state_style(container: &Container) -> Style {
    match container.container_state() {
        ContainerState::Running => Style::new().fg(Color::Green),
        ContainerState::Paused => Style::new().fg(Color::Yellow),
        ContainerState::Created | ContainerState::Exited => Style::new().fg(Color::DarkGray),
        ContainerState::Other => Style::new(),
    }
}

/// A small centered box over the table asking for confirmation.
fn render_confirm(frame: &mut Frame<'_>, area: Rect, name: &str) {
    let [row] = Layout::vertical([Constraint::Length(3)])
        .flex(Flex::Center)
        .areas(area);
    let [popup] = Layout::horizontal([Constraint::Length(44)])
        .flex(Flex::Center)
        .areas(row);
    frame.render_widget(Clear, popup);
    frame.render_widget(
        Paragraph::new(format!("Remove {name}? (y/N)"))
            .alignment(Alignment::Center)
            .block(Block::bordered().border_style(Style::new().fg(Color::Red))),
        popup,
    );
}
