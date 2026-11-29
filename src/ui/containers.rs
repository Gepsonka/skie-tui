//! The Containers page.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Style};
use ratatui::widgets::Cell;
use skie_podman::models::{Container, ContainerState};

use super::table::{self, Data, Spec};
use crate::app::App;
use crate::containers::format_ports;

pub(super) fn render(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let view = app.containers();
    let all = &app.snapshot().containers;
    let rows = view.visible(all);
    let spec = Spec {
        title: "Containers",
        empty: "No containers yet.",
        header: &["NAME", "IMAGE", "STATE", "STATUS", "PORTS"],
        widths: &[
            Constraint::Percentage(20),
            Constraint::Percentage(28),
            Constraint::Length(9),
            Constraint::Percentage(18),
            Constraint::Fill(1),
        ],
        cells: &|container: &Container| {
            vec![
                Cell::from(container.name().to_owned()),
                Cell::from(container.image.clone()),
                Cell::from(container.state.clone()).style(state_style(container)),
                Cell::from(container.status.clone()),
                Cell::from(format_ports(&container.ports)),
            ]
        },
        confirm: &|name| format!("Remove {name}? (y/N)"),
        prune: "",
        prompt: "",
    };
    let data = Data {
        mode: view.mode(),
        filter: view.filter(),
        selected: view.selected_index(&rows),
        rows: &rows,
        total: all.len(),
    };
    table::render(frame, area, &spec, &data);
}

fn state_style(container: &Container) -> Style {
    match container.container_state() {
        ContainerState::Running => Style::new().fg(Color::Green),
        ContainerState::Paused => Style::new().fg(Color::Yellow),
        ContainerState::Created | ContainerState::Exited => Style::new().fg(Color::DarkGray),
        ContainerState::Other => Style::new(),
    }
}
