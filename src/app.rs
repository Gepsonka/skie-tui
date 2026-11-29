//! Application state and key handling.

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::page::Page;
use crate::ui;

/// The whole state of the running application.
#[derive(Debug, Default)]
pub struct App {
    page: Page,
    should_quit: bool,
}

impl App {
    /// A fresh application on the first page.
    pub fn new() -> Self {
        Self::default()
    }

    /// The page currently shown.
    pub const fn page(&self) -> Page {
        self.page
    }

    /// Whether the main loop should stop.
    pub const fn should_quit(&self) -> bool {
        self.should_quit
    }

    /// Draw and handle events until the user quits.
    pub fn run(&mut self, terminal: &mut DefaultTerminal) -> std::io::Result<()> {
        while !self.should_quit {
            terminal.draw(|frame| ui::render(self, frame))?;
            // A resize needs no handling of its own: the next loop iteration redraws.
            if let Event::Key(key) = event::read()? {
                self.handle_key(key);
            }
        }
        Ok(())
    }

    /// React to one key event.
    pub fn handle_key(&mut self, key: KeyEvent) {
        // Windows also reports key releases (and repeats); acting on them would double every key.
        if key.kind != KeyEventKind::Press {
            return;
        }
        match (key.code, key.modifiers) {
            (KeyCode::Char('c'), KeyModifiers::CONTROL)
            | (KeyCode::Char('q') | KeyCode::Esc, _) => {
                self.should_quit = true;
            }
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
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};

    use super::App;
    use crate::page::Page;

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn starts_on_the_first_page_and_running() {
        let app = App::new();
        assert_eq!(app.page(), Page::Containers, "first page");
        assert!(!app.should_quit(), "must not start quit");
    }

    #[test]
    fn tab_and_arrows_cycle_pages() {
        let mut app = App::new();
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
        let mut app = App::new();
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
            let mut app = App::new();
            app.handle_key(key);
            assert!(app.should_quit(), "{key:?} must quit");
        }
    }

    #[test]
    fn key_releases_are_ignored() {
        let mut app = App::new();
        let release = KeyEvent::new_with_kind_and_state(
            KeyCode::Tab,
            KeyModifiers::NONE,
            KeyEventKind::Release,
            KeyEventState::NONE,
        );
        app.handle_key(release);
        assert_eq!(app.page(), Page::Containers, "a release must not navigate");
    }
}
