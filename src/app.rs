//! Application state and event handling.

use std::sync::mpsc::{Receiver, Sender};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::containers::{ContainersView, KeyResult};
use crate::engine::{Command, Connection, Msg, Snapshot};
use crate::event::AppEvent;
use crate::page::Page;
use crate::ui;

/// A one-line message about something that just happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// What to show.
    pub text: String,
    /// Whether it reports a failure.
    pub is_error: bool,
}

/// The whole state of the running application.
#[derive(Debug)]
pub struct App {
    page: Page,
    should_quit: bool,
    connection: Connection,
    snapshot: Snapshot,
    containers: ContainersView,
    notice: Option<Notice>,
    commands: Sender<Command>,
}

impl App {
    /// A fresh application on the first page, sending engine requests to `commands`.
    pub fn new(commands: Sender<Command>) -> Self {
        Self {
            page: Page::default(),
            should_quit: false,
            connection: Connection::default(),
            snapshot: Snapshot::default(),
            containers: ContainersView::default(),
            notice: None,
            commands,
        }
    }

    /// The page currently shown.
    pub const fn page(&self) -> Page {
        self.page
    }

    /// Whether the main loop should stop.
    pub const fn should_quit(&self) -> bool {
        self.should_quit
    }

    /// Where the engine connection stands.
    pub const fn connection(&self) -> &Connection {
        &self.connection
    }

    /// The latest engine snapshot (empty while disconnected).
    pub const fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    /// The Containers page state.
    pub const fn containers(&self) -> &ContainersView {
        &self.containers
    }

    /// The latest notice, until the next key press.
    pub const fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    /// Draw and handle events until the user quits.
    pub fn run(
        &mut self,
        terminal: &mut DefaultTerminal,
        events: &Receiver<AppEvent>,
    ) -> std::io::Result<()> {
        while !self.should_quit {
            terminal.draw(|frame| ui::render(self, frame))?;
            // A resize needs no handling of its own: the next loop iteration redraws.
            match events.recv() {
                Ok(AppEvent::Terminal(Ok(Event::Key(key)))) => self.handle_key(key),
                Ok(AppEvent::Terminal(Ok(_))) => {}
                Ok(AppEvent::Terminal(Err(error))) => return Err(error),
                Ok(AppEvent::Engine(msg)) => self.handle_msg(msg),
                // Every sender is gone: nothing can ever arrive again.
                Err(_) => break,
            }
        }
        Ok(())
    }

    /// Fold a report from the engine into the state.
    pub fn handle_msg(&mut self, msg: Msg) {
        match msg {
            Msg::State {
                connection,
                snapshot,
            } => {
                self.connection = connection;
                self.snapshot = snapshot.map(|boxed| *boxed).unwrap_or_default();
            }
            Msg::Done(Ok(text)) => {
                self.notice = Some(Notice {
                    text,
                    is_error: false,
                });
            }
            Msg::Done(Err(text)) => {
                self.notice = Some(Notice {
                    text,
                    is_error: true,
                });
            }
        }
    }

    /// React to one key event.
    pub fn handle_key(&mut self, key: KeyEvent) {
        // Windows also reports key releases (and repeats); acting on them would double every key.
        if key.kind != KeyEventKind::Press {
            return;
        }
        self.notice = None;
        if key.code == KeyCode::Char('c') && key.modifiers == KeyModifiers::CONTROL {
            self.should_quit = true;
            return;
        }
        if self.page == Page::Containers {
            match self.containers.handle_key(key, &self.snapshot.containers) {
                KeyResult::Handled => return,
                KeyResult::Command(command) => {
                    self.send(command);
                    return;
                }
                KeyResult::Ignored => {}
            }
        }
        self.handle_global_key(key);
    }

    fn handle_global_key(&mut self, key: KeyEvent) {
        match (key.code, key.modifiers) {
            (KeyCode::Char('q') | KeyCode::Esc, _) => self.should_quit = true,
            (KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h'), _) => {
                self.page = self.page.previous();
            }
            (KeyCode::Tab | KeyCode::Right | KeyCode::Char('l'), _) => {
                self.page = self.page.next();
            }
            (KeyCode::Char(digit), KeyModifiers::NONE) => {
                if let Some(page) = digit.to_digit(10).and_then(Page::from_number) {
                    self.page = page;
                }
            }
            _ => {}
        }
    }

    fn send(&mut self, command: Command) {
        if self.commands.send(command).is_err() {
            self.notice = Some(Notice {
                text: "The engine thread has stopped".to_owned(),
                is_error: true,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{self, Receiver};

    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};
    use skie_podman::models::Container;

    use super::App;
    use crate::engine::{Command, Connection, ContainerAction, Msg, Snapshot};
    use crate::page::Page;

    fn app() -> (App, Receiver<Command>) {
        let (commands, inbox) = mpsc::channel();
        (App::new(commands), inbox)
    }

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn running_with(containers: Vec<Container>) -> Msg {
        Msg::State {
            connection: Connection::Running,
            snapshot: Some(Box::new(Snapshot {
                containers,
                ..Snapshot::default()
            })),
        }
    }

    fn web() -> Container {
        Container {
            id: "abc".to_owned(),
            names: vec!["web".to_owned()],
            state: "running".to_owned(),
            ..Container::default()
        }
    }

    #[test]
    fn starts_on_the_first_page_connecting() {
        let (app, _inbox) = app();
        assert_eq!(app.page(), Page::Containers, "first page");
        assert!(!app.should_quit(), "must not start quit");
        assert_eq!(
            *app.connection(),
            Connection::Connecting,
            "not connected yet"
        );
    }

    #[test]
    fn tab_and_arrows_cycle_pages() {
        let (mut app, _inbox) = app();
        app.handle_key(press(KeyCode::Tab));
        assert_eq!(app.page(), Page::Pods, "tab goes right");
        app.handle_key(press(KeyCode::Char('l')));
        assert_eq!(app.page(), Page::Images, "l goes right");
        app.handle_key(press(KeyCode::Left));
        assert_eq!(app.page(), Page::Pods, "left goes left");
        app.handle_key(press(KeyCode::BackTab));
        assert_eq!(app.page(), Page::Containers, "backtab goes left");
        app.handle_key(press(KeyCode::Char('h')));
        assert_eq!(app.page(), Page::Kubernetes, "h wraps to the last page");
    }

    #[test]
    fn digits_jump_to_a_page_and_unknown_digits_are_ignored() {
        let (mut app, _inbox) = app();
        app.handle_key(press(KeyCode::Char('4')));
        assert_eq!(app.page(), Page::Volumes, "4 is the fourth tab");
        app.handle_key(press(KeyCode::Char('9')));
        assert_eq!(app.page(), Page::Volumes, "9 has no page");
        app.handle_key(press(KeyCode::Char('0')));
        assert_eq!(app.page(), Page::Volumes, "0 has no page");
    }

    #[test]
    fn quit_keys_stop_the_loop() {
        for key in [
            press(KeyCode::Char('q')),
            press(KeyCode::Esc),
            KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
        ] {
            let (mut app, _inbox) = app();
            app.handle_key(key);
            assert!(app.should_quit(), "{key:?} must quit");
        }
    }

    #[test]
    fn ctrl_c_quits_even_while_typing_a_filter() {
        let (mut app, _inbox) = app();
        app.handle_key(press(KeyCode::Char('/')));
        app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(app.should_quit(), "ctrl-c must always quit");
    }

    #[test]
    fn typing_a_filter_does_not_navigate_or_quit() {
        let (mut app, _inbox) = app();
        app.handle_key(press(KeyCode::Char('/')));
        for typed in ['q', 'l', '2'] {
            app.handle_key(press(KeyCode::Char(typed)));
        }
        assert!(!app.should_quit(), "q is text while filtering");
        assert_eq!(
            app.page(),
            Page::Containers,
            "l and 2 are text while filtering"
        );
        assert_eq!(
            app.containers().filter(),
            "ql2",
            "everything typed lands in the filter"
        );
    }

    #[test]
    fn key_releases_are_ignored() {
        let (mut app, _inbox) = app();
        let release = KeyEvent::new_with_kind_and_state(
            KeyCode::Tab,
            KeyModifiers::NONE,
            KeyEventKind::Release,
            KeyEventState::NONE,
        );
        app.handle_key(release);
        assert_eq!(app.page(), Page::Containers, "a release must not navigate");
    }

    #[test]
    fn engine_state_replaces_the_snapshot_and_disconnect_clears_it() {
        let (mut app, _inbox) = app();
        app.handle_msg(running_with(vec![web()]));
        assert_eq!(*app.connection(), Connection::Running, "connected");
        assert_eq!(app.snapshot().containers.len(), 1, "one container");

        app.handle_msg(Msg::State {
            connection: Connection::Unreachable("gone".to_owned()),
            snapshot: None,
        });
        assert!(
            app.snapshot().containers.is_empty(),
            "stale rows must not linger"
        );
    }

    #[test]
    fn container_keys_send_commands_to_the_engine() {
        let (mut app, inbox) = app();
        app.handle_msg(running_with(vec![web()]));
        app.handle_key(press(KeyCode::Char('x')));
        assert_eq!(
            inbox.try_recv(),
            Ok(Command::Container {
                action: ContainerAction::Stop,
                id: "abc".to_owned(),
                name: "web".to_owned(),
            }),
            "x stops the selected container"
        );
        app.handle_key(press(KeyCode::Char('R')));
        assert_eq!(inbox.try_recv(), Ok(Command::Refresh), "R refreshes");
    }

    #[test]
    fn results_become_notices_that_the_next_key_dismisses() {
        let (mut app, _inbox) = app();
        app.handle_msg(Msg::Done(Err("boom".to_owned())));
        let notice = app.notice().expect("a notice");
        assert!(notice.is_error, "failures are errors");
        assert_eq!(notice.text, "boom", "text kept");
        app.handle_key(press(KeyCode::Char('j')));
        assert!(app.notice().is_none(), "any key dismisses it");
    }

    #[test]
    fn a_stopped_engine_is_reported_instead_of_panicking() {
        let (mut app, inbox) = app();
        app.handle_msg(running_with(vec![web()]));
        drop(inbox);
        app.handle_key(press(KeyCode::Char('x')));
        assert!(
            app.notice().is_some_and(|note| note.is_error),
            "the failure is surfaced"
        );
    }
}
