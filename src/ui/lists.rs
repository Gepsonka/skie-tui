//! The Pods, Volumes and Networks pages: plain tables over the shared list state.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Style};
use ratatui::widgets::Cell;
use skie_podman::models::{Network, Pod, Volume, parse_rfc3339};

use super::images::now_unix;
use super::table::{self, Spec};
use crate::app::App;
use crate::fmt::format_age;
use crate::networks::{format_flags, format_subnets};
use crate::pods::is_running;

/// How long ago a Podman RFC 3339 timestamp was, or empty when it cannot be read.
fn age(created: &str, now: i64) -> String {
    parse_rfc3339(created).map_or_else(String::new, |at| format_age(at, now))
}

pub(super) fn pods(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let now = now_unix();
    let spec = Spec {
        title: "Pods",
        noun: "pods",
        empty: "No pods yet.",
        header: &["NAME", "ID", "STATUS", "CONTAINERS", "CREATED"],
        widths: &[
            Constraint::Fill(2),
            Constraint::Length(13),
            Constraint::Length(10),
            Constraint::Length(12),
            Constraint::Fill(1),
        ],
        cells: &|pod: &Pod| {
            let status = if is_running(pod) {
                Style::new().fg(Color::Green)
            } else if pod.status.eq_ignore_ascii_case("degraded") {
                Style::new().fg(Color::Yellow)
            } else {
                Style::new().fg(Color::DarkGray)
            };
            vec![
                Cell::from(pod.name.clone()),
                Cell::from(pod.short_id().to_owned()),
                Cell::from(pod.status.clone()).style(status),
                Cell::from(pod.containers.len().to_string()),
                Cell::from(age(&pod.created, now)),
            ]
        },
        confirm: &|name| format!("Remove pod {name} and its containers? (y/N)"),
        prune: "",
        prompt: "",
    };
    table::render_list(frame, area, &spec, app.pods(), &app.snapshot().pods);
}

pub(super) fn volumes(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let now = now_unix();
    let spec = Spec {
        title: "Volumes",
        noun: "volumes",
        empty: "No volumes yet.",
        header: &["NAME", "DRIVER", "MOUNTPOINT", "CREATED"],
        widths: &[
            Constraint::Fill(2),
            Constraint::Length(9),
            Constraint::Fill(3),
            Constraint::Length(14),
        ],
        cells: &|volume: &Volume| {
            vec![
                Cell::from(volume.name.clone()),
                Cell::from(volume.driver.clone()),
                Cell::from(volume.mountpoint.clone()),
                Cell::from(age(&volume.created_at, now)),
            ]
        },
        confirm: &|name| format!("Remove volume {name}? (y/N)"),
        prune: "Delete ALL unused volumes and their data? (y/N)",
        prompt: "",
    };
    table::render_list(frame, area, &spec, app.volumes(), &app.snapshot().volumes);
}

pub(super) fn networks(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let now = now_unix();
    let spec = Spec {
        title: "Networks",
        noun: "networks",
        empty: "No networks yet.",
        header: &["NAME", "DRIVER", "SUBNETS", "OPTIONS", "CREATED"],
        widths: &[
            Constraint::Fill(2),
            Constraint::Length(9),
            Constraint::Fill(2),
            Constraint::Fill(1),
            Constraint::Length(14),
        ],
        cells: &|network: &Network| {
            vec![
                Cell::from(network.name.clone()),
                Cell::from(network.driver.clone()),
                Cell::from(format_subnets(network)),
                Cell::from(format_flags(network)),
                Cell::from(age(&network.created, now)),
            ]
        },
        confirm: &|name| format!("Remove network {name}? (y/N)"),
        prune: "Remove all unused networks? (y/N)",
        prompt: "",
    };
    table::render_list(frame, area, &spec, app.networks(), &app.snapshot().networks);
}
