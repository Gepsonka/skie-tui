//! State of the Containers page: which row is selected, the filter, and the remove prompt.
//!
//! Everything here is pure: it maps key presses and a container list to [`Command`]s, so it is
//! tested without a terminal or an engine.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use skie_podman::models::{Container, ContainerState, PortMapping};

use crate::detail::Tab;
use crate::engine::{Command, ContainerAction};

/// What the page is currently asking of the keyboard.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Mode {
    /// Moving around and triggering actions.
    #[default]
    Browsing,
    /// Typing a filter.
    Filtering,
    /// Waiting for `y` before removing a container.
    ConfirmRemove {
        /// The container's full id.
        id: String,
        /// The container's display name.
        name: String,
    },
}

/// How the page dealt with a key press.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyResult {
    /// Not for this page; the caller may treat it as a global key.
    Ignored,
    /// Consumed, nothing else to do.
    Handled,
    /// Consumed, and the engine should do something.
    Command(Command),
    /// Consumed; show a container's detail view on `tab`.
    Open {
        /// The container's full id.
        id: String,
        /// The container's display name.
        name: String,
        /// Which view to start on.
        tab: Tab,
    },
}

/// Selection, filter and prompt state for the container list.
#[derive(Debug, Default)]
pub struct ContainersView {
    /// The selected container; survives refreshes that reorder or add rows.
    selected_id: Option<String>,
    /// Row to land on when `selected_id` is gone (it was removed, or filtered out).
    fallback: usize,
    filter: String,
    mode: Mode,
}

impl ContainersView {
    /// The current prompt state.
    pub const fn mode(&self) -> &Mode {
        &self.mode
    }

    /// The filter text, empty when none is set.
    pub fn filter(&self) -> &str {
        &self.filter
    }

    /// The containers matching the filter, sorted by name.
    pub fn visible<'a>(&self, all: &'a [Container]) -> Vec<&'a Container> {
        let needle = self.filter.to_lowercase();
        let mut rows: Vec<&Container> = all
            .iter()
            .filter(|container| {
                needle.is_empty()
                    || [
                        container.name(),
                        &container.image,
                        &container.state,
                        container.short_id(),
                    ]
                    .iter()
                    .any(|field| field.to_lowercase().contains(&needle))
            })
            .collect();
        rows.sort_by_cached_key(|container| container.name().to_lowercase());
        rows
    }

    /// The row to highlight in `rows`, if there are any.
    pub fn selected_index(&self, rows: &[&Container]) -> Option<usize> {
        let last = rows.len().checked_sub(1)?;
        let by_id = self
            .selected_id
            .as_ref()
            .and_then(|id| rows.iter().position(|container| &container.id == id));
        Some(by_id.unwrap_or_else(|| self.fallback.min(last)))
    }

    /// The container under the cursor.
    pub fn selected<'a>(&self, all: &'a [Container]) -> Option<&'a Container> {
        let rows = self.visible(all);
        let index = self.selected_index(&rows)?;
        rows.get(index).copied()
    }

    fn select(&mut self, rows: &[&Container], index: usize) {
        let Some(last) = rows.len().checked_sub(1) else {
            return;
        };
        let index = index.min(last);
        self.fallback = index;
        self.selected_id = rows.get(index).map(|container| container.id.clone());
    }

    fn move_by(&mut self, all: &[Container], down: bool) {
        let rows = self.visible(all);
        let current = self.selected_index(&rows).unwrap_or(0);
        let next = if down {
            current.saturating_add(1)
        } else {
            current.saturating_sub(1)
        };
        self.select(&rows, next);
    }

    /// Handle one key press against the current container list.
    pub fn handle_key(&mut self, key: KeyEvent, all: &[Container]) -> KeyResult {
        match &self.mode {
            Mode::Filtering => self.filtering_key(key),
            Mode::ConfirmRemove { .. } => self.confirm_key(key),
            Mode::Browsing => self.browsing_key(key, all),
        }
    }

    fn filtering_key(&mut self, key: KeyEvent) -> KeyResult {
        match key.code {
            KeyCode::Enter => self.mode = Mode::Browsing,
            KeyCode::Esc => {
                self.filter.clear();
                self.mode = Mode::Browsing;
            }
            KeyCode::Backspace => {
                self.filter.pop();
            }
            KeyCode::Char(typed) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.filter.push(typed);
            }
            _ => {}
        }
        KeyResult::Handled
    }

    fn confirm_key(&mut self, key: KeyEvent) -> KeyResult {
        let Mode::ConfirmRemove { id, name } = std::mem::take(&mut self.mode) else {
            return KeyResult::Handled;
        };
        if matches!(key.code, KeyCode::Char('y' | 'Y')) {
            KeyResult::Command(Command::Container {
                action: ContainerAction::Remove,
                id,
                name,
            })
        } else {
            KeyResult::Handled
        }
    }

    fn browsing_key(&mut self, key: KeyEvent, all: &[Container]) -> KeyResult {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            return KeyResult::Ignored;
        }
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => self.move_by(all, true),
            KeyCode::Up | KeyCode::Char('k') => self.move_by(all, false),
            KeyCode::Home | KeyCode::Char('g') => {
                let rows = self.visible(all);
                self.select(&rows, 0);
            }
            KeyCode::End | KeyCode::Char('G') => {
                let rows = self.visible(all);
                self.select(&rows, rows.len().saturating_sub(1));
            }
            KeyCode::Char('/') => self.mode = Mode::Filtering,
            KeyCode::Enter | KeyCode::Char('o') => return self.open(all, Tab::Logs),
            KeyCode::Char('i') => return self.open(all, Tab::Inspect),
            KeyCode::Char('R') | KeyCode::F(5) => return KeyResult::Command(Command::Refresh),
            KeyCode::Esc if !self.filter.is_empty() => self.filter.clear(),
            KeyCode::Char('s') => return self.act(all, ContainerAction::Start),
            KeyCode::Char('x') => return self.act(all, ContainerAction::Stop),
            KeyCode::Char('r') => return self.act(all, ContainerAction::Restart),
            KeyCode::Char('d') => {
                if let Some(container) = self.selected(all) {
                    self.mode = Mode::ConfirmRemove {
                        id: container.id.clone(),
                        name: container.name().to_owned(),
                    };
                }
            }
            _ => return KeyResult::Ignored,
        }
        KeyResult::Handled
    }

    /// Open the selected container's detail view on `tab`.
    fn open(&self, all: &[Container], tab: Tab) -> KeyResult {
        self.selected(all)
            .map_or(KeyResult::Handled, |container| KeyResult::Open {
                id: container.id.clone(),
                name: container.name().to_owned(),
                tab,
            })
    }

    /// Turn `action` into a command for the selected container, if it makes sense for its state.
    fn act(&self, all: &[Container], action: ContainerAction) -> KeyResult {
        let Some(container) = self.selected(all) else {
            return KeyResult::Handled;
        };
        let state = container.container_state();
        let applicable = match action {
            ContainerAction::Start => state != ContainerState::Running,
            ContainerAction::Stop => {
                matches!(state, ContainerState::Running | ContainerState::Paused)
            }
            ContainerAction::Restart | ContainerAction::Remove => true,
        };
        if applicable {
            KeyResult::Command(Command::Container {
                action,
                id: container.id.clone(),
                name: container.name().to_owned(),
            })
        } else {
            KeyResult::Handled
        }
    }
}

/// Publishes in the compact form people expect: `8080->80/tcp`, `127.0.0.1:53->53/udp`.
pub fn format_ports(ports: &[PortMapping]) -> String {
    ports
        .iter()
        .map(|port| {
            let host = if port.host_ip.is_empty() || port.host_ip == "0.0.0.0" {
                String::new()
            } else {
                format!("{}:", port.host_ip)
            };
            let span = |start: u16| {
                if port.range > 1 {
                    format!(
                        "{start}-{}",
                        start.saturating_add(port.range.saturating_sub(1))
                    )
                } else {
                    start.to_string()
                }
            };
            format!(
                "{host}{}->{}/{}",
                span(port.host_port),
                span(port.container_port),
                port.protocol
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use skie_podman::models::{Container, PortMapping};

    use super::{ContainersView, KeyResult, Mode, format_ports};
    use crate::detail::Tab;
    use crate::engine::{Command, ContainerAction};

    fn container(id: &str, name: &str, state: &str) -> Container {
        Container {
            id: id.to_owned(),
            names: vec![name.to_owned()],
            image: format!("registry/{name}:latest"),
            state: state.to_owned(),
            ..Container::default()
        }
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn sample() -> Vec<Container> {
        vec![
            container("c3", "zeta", "exited"),
            container("c1", "alpha", "running"),
            container("c2", "Mid", "created"),
        ]
    }

    fn names(view: &ContainersView, all: &[Container]) -> Vec<String> {
        view.visible(all)
            .iter()
            .map(|row| row.name().to_owned())
            .collect()
    }

    #[test]
    fn rows_are_sorted_by_name_ignoring_case() {
        let view = ContainersView::default();
        assert_eq!(
            names(&view, &sample()),
            ["alpha", "Mid", "zeta"],
            "sorted order"
        );
    }

    #[test]
    fn selection_moves_and_clamps_at_both_ends() {
        let all = sample();
        let mut view = ContainersView::default();
        assert_eq!(
            view.selected(&all).map(Container::name),
            Some("alpha"),
            "starts on top"
        );
        view.handle_key(key(KeyCode::Char('j')), &all);
        assert_eq!(
            view.selected(&all).map(Container::name),
            Some("Mid"),
            "j moves down"
        );
        view.handle_key(key(KeyCode::Down), &all);
        view.handle_key(key(KeyCode::Down), &all);
        assert_eq!(
            view.selected(&all).map(Container::name),
            Some("zeta"),
            "clamps at the end"
        );
        view.handle_key(key(KeyCode::Char('g')), &all);
        assert_eq!(
            view.selected(&all).map(Container::name),
            Some("alpha"),
            "g jumps to top"
        );
        view.handle_key(key(KeyCode::Char('k')), &all);
        assert_eq!(
            view.selected(&all).map(Container::name),
            Some("alpha"),
            "clamps at the top"
        );
        view.handle_key(key(KeyCode::Char('G')), &all);
        assert_eq!(
            view.selected(&all).map(Container::name),
            Some("zeta"),
            "G jumps to bottom"
        );
    }

    #[test]
    fn selection_follows_the_container_when_rows_reorder() {
        let mut all = sample();
        let mut view = ContainersView::default();
        view.handle_key(key(KeyCode::Char('j')), &all);
        assert_eq!(
            view.selected(&all).map(Container::name),
            Some("Mid"),
            "precondition"
        );
        all.push(container("c0", "aaa", "running"));
        assert_eq!(
            view.selected(&all).map(Container::name),
            Some("Mid"),
            "still on Mid"
        );
    }

    #[test]
    fn selection_lands_nearby_when_the_container_disappears() {
        let mut all = sample();
        let mut view = ContainersView::default();
        view.handle_key(key(KeyCode::End), &all);
        all.retain(|row| row.id != "c3");
        assert_eq!(
            view.selected(&all).map(Container::name),
            Some("Mid"),
            "clamped to the last row"
        );
        all.clear();
        assert!(view.selected(&all).is_none(), "nothing to select");
    }

    #[test]
    fn filter_narrows_rows_and_esc_clears_it() {
        let all = sample();
        let mut view = ContainersView::default();
        view.handle_key(key(KeyCode::Char('/')), &all);
        assert_eq!(*view.mode(), Mode::Filtering, "slash starts filtering");
        for typed in "ZE".chars() {
            view.handle_key(key(KeyCode::Char(typed)), &all);
        }
        assert_eq!(names(&view, &all), ["zeta"], "case-insensitive match");
        view.handle_key(key(KeyCode::Backspace), &all);
        assert_eq!(names(&view, &all), ["zeta"], "z still matches only zeta");
        view.handle_key(key(KeyCode::Enter), &all);
        assert_eq!(*view.mode(), Mode::Browsing, "enter keeps the filter");
        assert_eq!(view.filter(), "Z", "filter kept");
        assert_eq!(
            view.handle_key(key(KeyCode::Esc), &all),
            KeyResult::Handled,
            "esc clears"
        );
        assert_eq!(view.filter(), "", "filter cleared");
        assert_eq!(
            view.handle_key(key(KeyCode::Esc), &all),
            KeyResult::Ignored,
            "esc with no filter is left to the caller"
        );
    }

    #[test]
    fn typing_in_the_filter_never_triggers_actions() {
        let all = sample();
        let mut view = ContainersView::default();
        view.handle_key(key(KeyCode::Char('/')), &all);
        let result = view.handle_key(key(KeyCode::Char('d')), &all);
        assert_eq!(result, KeyResult::Handled, "d is text here");
        assert_eq!(view.filter(), "d", "d was typed");
        assert_eq!(*view.mode(), Mode::Filtering, "no prompt opened");
    }

    #[test]
    fn actions_only_apply_to_sensible_states() {
        let all = sample();
        let mut view = ContainersView::default();
        // "alpha" is running: start makes no sense, stop does.
        assert_eq!(
            view.handle_key(key(KeyCode::Char('s')), &all),
            KeyResult::Handled,
            "no start"
        );
        assert_eq!(
            view.handle_key(key(KeyCode::Char('x')), &all),
            KeyResult::Command(Command::Container {
                action: ContainerAction::Stop,
                id: "c1".to_owned(),
                name: "alpha".to_owned(),
            }),
            "stop a running container"
        );
        // "zeta" is exited: stop makes no sense, start does.
        view.handle_key(key(KeyCode::End), &all);
        assert_eq!(
            view.handle_key(key(KeyCode::Char('x')), &all),
            KeyResult::Handled,
            "no stop"
        );
        assert!(
            matches!(
                view.handle_key(key(KeyCode::Char('s')), &all),
                KeyResult::Command(Command::Container {
                    action: ContainerAction::Start,
                    ..
                })
            ),
            "start an exited container"
        );
    }

    #[test]
    fn removing_needs_a_confirming_y() {
        let all = sample();
        let mut view = ContainersView::default();
        assert_eq!(
            view.handle_key(key(KeyCode::Char('d')), &all),
            KeyResult::Handled,
            "prompt"
        );
        assert!(
            matches!(view.mode(), Mode::ConfirmRemove { id, .. } if id == "c1"),
            "asks first"
        );
        assert_eq!(
            view.handle_key(key(KeyCode::Char('n')), &all),
            KeyResult::Handled,
            "cancel"
        );
        assert_eq!(*view.mode(), Mode::Browsing, "n cancels");

        view.handle_key(key(KeyCode::Char('d')), &all);
        let result = view.handle_key(key(KeyCode::Char('y')), &all);
        assert_eq!(
            result,
            KeyResult::Command(Command::Container {
                action: ContainerAction::Remove,
                id: "c1".to_owned(),
                name: "alpha".to_owned(),
            }),
            "y confirms"
        );
        assert_eq!(*view.mode(), Mode::Browsing, "prompt closed");
    }

    #[test]
    fn enter_and_i_open_the_selected_container() {
        let all = sample();
        let mut view = ContainersView::default();
        view.handle_key(key(KeyCode::Char('j')), &all);
        let open = |tab| KeyResult::Open {
            id: "c2".to_owned(),
            name: "Mid".to_owned(),
            tab,
        };
        assert_eq!(
            view.handle_key(key(KeyCode::Enter), &all),
            open(Tab::Logs),
            "enter: logs"
        );
        assert_eq!(
            view.handle_key(key(KeyCode::Char('o')), &all),
            open(Tab::Logs),
            "o: logs"
        );
        assert_eq!(
            view.handle_key(key(KeyCode::Char('i')), &all),
            open(Tab::Inspect),
            "i: inspect"
        );
        assert_eq!(
            view.handle_key(key(KeyCode::Enter), &[]),
            KeyResult::Handled,
            "nothing to open in an empty list"
        );
    }

    #[test]
    fn actions_on_an_empty_list_do_nothing() {
        let mut view = ContainersView::default();
        for code in ['s', 'x', 'r', 'd'] {
            assert_eq!(
                view.handle_key(key(KeyCode::Char(code)), &[]),
                KeyResult::Handled,
                "{code}"
            );
        }
        assert_eq!(
            *view.mode(),
            Mode::Browsing,
            "no prompt without a container"
        );
    }

    #[test]
    fn control_keys_and_unknown_keys_fall_through() {
        let all = sample();
        let mut view = ContainersView::default();
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(
            view.handle_key(ctrl_c, &all),
            KeyResult::Ignored,
            "ctrl-c is global"
        );
        assert_eq!(
            view.handle_key(key(KeyCode::Tab), &all),
            KeyResult::Ignored,
            "tab is global"
        );
        assert_eq!(
            view.handle_key(key(KeyCode::Char('R')), &all),
            KeyResult::Command(Command::Refresh),
            "R refreshes"
        );
    }

    #[test]
    fn ports_are_formatted_compactly() {
        let port = |host_ip: &str, host_port, container_port, range, protocol: &str| PortMapping {
            host_ip: host_ip.to_owned(),
            host_port,
            container_port,
            range,
            protocol: protocol.to_owned(),
        };
        assert_eq!(format_ports(&[]), "", "no ports");
        assert_eq!(
            format_ports(&[port("", 8080, 80, 1, "tcp")]),
            "8080->80/tcp",
            "plain"
        );
        assert_eq!(
            format_ports(&[
                port("0.0.0.0", 8080, 80, 0, "tcp"),
                port("127.0.0.1", 53, 53, 1, "udp")
            ]),
            "8080->80/tcp, 127.0.0.1:53->53/udp",
            "any-address hidden, specific address shown"
        );
        assert_eq!(
            format_ports(&[port("", 9000, 80, 3, "tcp")]),
            "9000-9002->80-82/tcp",
            "ranges"
        );
    }
}
