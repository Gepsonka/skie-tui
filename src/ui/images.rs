//! The Images page: a filterable table with pull and remove prompts.

use std::time::{SystemTime, UNIX_EPOCH};

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Cell, Paragraph, Row, Table, TableState};

use super::popup;
use crate::app::App;
use crate::fmt::{format_age, format_size};
use crate::list::Mode;

pub(super) fn render(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let view = app.images();
    let all = &app.snapshot().images;
    let rows = view.visible(all);

    let filter = match view.mode() {
        Mode::Filtering => format!("/{}█ ", view.filter()),
        _ if view.filter().is_empty() => String::new(),
        _ => format!("/{} ", view.filter()),
    };
    let block = Block::bordered().title(format!(" Images ({}/{}) {filter}", rows.len(), all.len()));

    if rows.is_empty() {
        let text = if all.is_empty() {
            "No images yet. Press p to pull one."
        } else {
            "No images match the filter."
        };
        frame.render_widget(
            Paragraph::new(text)
                .alignment(Alignment::Center)
                .block(block),
            area,
        );
    } else {
        let now = now_unix();
        let header = Row::new([
            "REPOSITORY",
            "TAG",
            "IMAGE ID",
            "CREATED",
            "SIZE",
            "USED BY",
        ])
        .style(Style::new().add_modifier(Modifier::BOLD | Modifier::DIM));
        let body = rows.iter().map(|image| {
            let (repository, tag) = image.primary_tag();
            let used = if image.containers > 0 {
                image.containers.to_string()
            } else {
                String::new()
            };
            Row::new([
                Cell::from(repository),
                Cell::from(tag),
                Cell::from(image.short_id().to_owned()),
                Cell::from(format_age(image.created, now)),
                Cell::from(format_size(image.size)),
                Cell::from(used),
            ])
        });
        let table = Table::new(
            body,
            [
                Constraint::Fill(3),
                Constraint::Fill(1),
                Constraint::Length(13),
                Constraint::Length(14),
                Constraint::Length(10),
                Constraint::Length(8),
            ],
        )
        .header(header)
        .block(block)
        .highlight_symbol("▶ ")
        .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED));
        let mut state = TableState::default().with_selected(view.selected_index(&rows));
        frame.render_stateful_widget(table, area, &mut state);
    }

    match view.mode() {
        Mode::ConfirmRemove { name, .. } => {
            popup(frame, area, format!("Remove {name}? (y/N)"), Color::Red);
        }
        Mode::Prompting(text) => popup(frame, area, format!("Pull image: {text}█"), Color::Cyan),
        Mode::Browsing | Mode::Filtering => {}
    }
}

/// Seconds since the epoch; the clock is read here, at the edge, so age formatting stays pure.
fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_secs()).ok())
        .unwrap_or(0)
}
