//! The single stream of things the UI loop reacts to.

use std::io;
use std::sync::mpsc::Sender;
use std::thread;

use ratatui::crossterm::event::{self, Event};

use crate::engine::Msg;

/// Something the main loop must react to.
#[derive(Debug)]
pub enum AppEvent {
    /// Keyboard, mouse or resize input, or the failure to read it.
    Terminal(io::Result<Event>),
    /// A report from the engine threads.
    Engine(Msg),
}

/// Forward terminal input to `events` on a background thread, so the main loop can block on one
/// channel that also carries engine reports.
///
/// The thread ends when the receiver is gone or reading fails (after reporting the failure).
pub fn spawn_terminal_reader(events: Sender<AppEvent>) {
    thread::spawn(move || {
        loop {
            let read = event::read();
            let failed = read.is_err();
            if events.send(AppEvent::Terminal(read)).is_err() || failed {
                return;
            }
        }
    });
}
