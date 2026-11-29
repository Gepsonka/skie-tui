//! The bridge to Podman: a worker thread that owns the connection, and the messages it exchanges
//! with the UI thread.
//!
//! `skie-podman` is blocking, so every call happens off the UI thread. The UI sends [`Command`]s
//! and receives [`Msg`]s; it never touches a socket itself. Three threads cooperate:
//!
//! - the **worker** discovers the engine, takes snapshots and runs actions;
//! - the **events** thread follows `/libpod/events` and asks the worker to refresh;
//! - the worker also refreshes on a slow timer as a safety net.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use skie_podman::events::{self, Update};
use skie_podman::models::{Container, Info};
use skie_podman::{Client, machine};

/// How often to refresh when no event arrived (events normally trigger refreshes sooner).
const FALLBACK_POLL: Duration = Duration::from_secs(30);
/// A burst of events (one container start emits several) triggers a single refresh.
const EVENT_DEBOUNCE: Duration = Duration::from_millis(150);

/// Where the app stands with respect to the engine.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Connection {
    /// Looking for the engine.
    #[default]
    Connecting,
    /// The `podman` binary is not installed.
    NoPodman,
    /// Podman is installed, but this platform needs a VM and none exists yet.
    NoMachine,
    /// A Podman machine exists but is not running.
    MachineStopped(String),
    /// A Podman machine is booting.
    MachineStarting(String),
    /// The engine did not answer; carries the reason.
    Unreachable(String),
    /// Connected and listing.
    Running,
}

impl Connection {
    /// A one-line, human-readable description for the status bar.
    pub fn describe(&self) -> String {
        match self {
            Self::Connecting => "Connecting to Podman…".to_owned(),
            Self::NoPodman => "Podman is not installed (or not on PATH).".to_owned(),
            Self::NoMachine => "No Podman machine yet: run `podman machine init`.".to_owned(),
            Self::MachineStopped(name) => {
                format!("Podman machine {name} is stopped: run `podman machine start`.")
            }
            Self::MachineStarting(name) => format!("Podman machine {name} is starting…"),
            Self::Unreachable(reason) => format!("Podman is unreachable: {reason}"),
            Self::Running => "Connected".to_owned(),
        }
    }
}

/// Everything the lists show, fetched together so they are consistent with each other.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    /// Engine and host information.
    pub info: Info,
    /// Containers, without pods' infrastructure containers.
    pub containers: Vec<Container>,
}

/// What can be done to a container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerAction {
    /// Start a stopped container.
    Start,
    /// Stop a running container.
    Stop,
    /// Stop and start again.
    Restart,
    /// Force-remove the container.
    Remove,
}

impl ContainerAction {
    /// Past-tense verb for notices ("Stopped web").
    pub const fn past_tense(self) -> &'static str {
        match self {
            Self::Start => "Started",
            Self::Stop => "Stopped",
            Self::Restart => "Restarted",
            Self::Remove => "Removed",
        }
    }

    /// Imperative verb for failures ("Could not stop web").
    pub const fn verb(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
            Self::Remove => "remove",
        }
    }
}

/// A request from the UI to the worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Re-fetch the snapshot now.
    Refresh,
    /// Run `action` on the container `id`, then refresh. `name` is only for the notice.
    Container {
        /// What to do.
        action: ContainerAction,
        /// The container's full id.
        id: String,
        /// The container's display name.
        name: String,
    },
    /// Stop the worker.
    Shutdown,
}

/// A report from the engine threads to the UI.
#[derive(Debug, Clone)]
pub enum Msg {
    /// The connection state, with a fresh snapshot when connected.
    State {
        /// Where the connection stands.
        connection: Connection,
        /// Present exactly when `connection` is [`Connection::Running`].
        snapshot: Option<Box<Snapshot>>,
    },
    /// The result of an action: `Ok` is a notice, `Err` the failure message.
    Done(Result<String, String>),
}

/// Handles to the engine threads. Dropping it stops them.
#[derive(Debug)]
pub struct Engine {
    commands: Sender<Command>,
    stop: Arc<AtomicBool>,
}

impl Engine {
    /// Spawn the worker and events threads. `socket_override` skips discovery.
    ///
    /// Every report is passed through `wrap` before being sent to `reports`, so the UI can fold
    /// engine messages into its own event type.
    pub fn spawn<T>(
        socket_override: Option<PathBuf>,
        reports: Sender<T>,
        wrap: fn(Msg) -> T,
    ) -> Self
    where
        T: Send + 'static,
    {
        let (commands, inbox) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(None::<Client>));

        let worker = Worker {
            socket_override,
            client: Arc::clone(&shared),
            send: Box::new(move |msg| reports.send(wrap(msg)).is_ok()),
        };
        thread::spawn(move || worker.run(&inbox));

        let watch_commands = commands.clone();
        let watch_stop = Arc::clone(&stop);
        thread::spawn(move || {
            events::watch(
                || {
                    shared
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .clone()
                },
                &watch_stop,
                |update| match update {
                    Update::Connected => drop(watch_commands.send(Command::Refresh)),
                    Update::Event(event) if event.affects_lists() => {
                        drop(watch_commands.send(Command::Refresh));
                    }
                    Update::Event(_) | Update::Disconnected(_) => {}
                },
            );
        });

        Self { commands, stop }
    }

    /// The channel the UI sends [`Command`]s on.
    pub fn commands(&self) -> Sender<Command> {
        self.commands.clone()
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        drop(self.commands.send(Command::Shutdown));
    }
}

/// The state the worker thread owns.
struct Worker {
    socket_override: Option<PathBuf>,
    /// Shared with the events thread, which needs the current client to open its stream.
    client: Arc<Mutex<Option<Client>>>,
    /// Returns `false` once the UI is gone.
    send: Box<dyn Fn(Msg) -> bool + Send>,
}

impl Worker {
    fn run(&self, inbox: &Receiver<Command>) {
        if !self.refresh() {
            return;
        }
        loop {
            let command = match inbox.recv_timeout(FALLBACK_POLL) {
                Ok(command) => command,
                Err(RecvTimeoutError::Timeout) => Command::Refresh,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            let alive = match command {
                Command::Shutdown => return,
                Command::Refresh => {
                    // Coalesce the burst: wait briefly, then drop the refreshes queued meanwhile.
                    thread::sleep(EVENT_DEBOUNCE);
                    let mut shutdown = false;
                    while let Ok(queued) = inbox.try_recv() {
                        shutdown |= queued == Command::Shutdown;
                    }
                    !shutdown && self.refresh()
                }
                Command::Container { action, id, name } => {
                    self.act(action, &id, &name) && self.refresh()
                }
            };
            if !alive {
                return;
            }
        }
    }

    fn current_client(&self) -> Option<Client> {
        self.client
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set_client(&self, client: Option<Client>) {
        *self.client.lock().unwrap_or_else(PoisonError::into_inner) = client;
    }

    /// Run a container action and report its outcome. `false` means the UI is gone.
    fn act(&self, action: ContainerAction, id: &str, name: &str) -> bool {
        let result = match self.current_client() {
            None => Err("Podman is not connected".to_owned()),
            Some(client) => match action {
                ContainerAction::Start => client.start_container(id),
                ContainerAction::Stop => client.stop_container(id),
                ContainerAction::Restart => client.restart_container(id),
                ContainerAction::Remove => client.remove_container(id, true),
            }
            .map_err(|error| error.to_string()),
        };
        let report = match result {
            Ok(()) => Ok(format!("{} {name}", action.past_tense())),
            Err(error) => Err(format!("Could not {} {name}: {error}", action.verb())),
        };
        (self.send)(Msg::Done(report))
    }

    /// Re-discover if needed, fetch a snapshot, and report. `false` means the UI is gone.
    fn refresh(&self) -> bool {
        let (connection, snapshot, client) =
            discover(self.current_client(), self.socket_override.as_deref());
        self.set_client(client);
        (self.send)(Msg::State {
            connection,
            snapshot: snapshot.map(Box::new),
        })
    }
}

/// Reuse the previous connection if it still answers, else look for the engine again.
fn discover(
    previous: Option<Client>,
    socket_override: Option<&Path>,
) -> (Connection, Option<Snapshot>, Option<Client>) {
    if let Some(client) = previous
        && client.ping().is_ok()
        && let Ok(snapshot) = fetch(&client)
    {
        return (Connection::Running, Some(snapshot), Some(client));
    }

    // An explicit socket does not need the `podman` binary (e.g. a remote engine).
    if socket_override.is_none() && machine::find_podman().is_none() {
        return (Connection::NoPodman, None, None);
    }

    // Fails on hosts without `podman machine` (native Linux); that is fine.
    let machines = machine::list_machines().unwrap_or_default();
    let candidates = socket_override.map_or_else(
        || machine::socket_candidates(&machines),
        |path| vec![path.to_path_buf()],
    );
    let Some(client) = candidates
        .into_iter()
        .map(Client::new)
        .find(|client| client.ping().is_ok())
    else {
        let default = machines
            .iter()
            .find(|candidate| candidate.default)
            .or_else(|| machines.first());
        let connection = match default {
            None if machine::machines_supported() => Connection::NoMachine,
            Some(found) if found.starting => Connection::MachineStarting(found.name.clone()),
            Some(found) if !found.running => Connection::MachineStopped(found.name.clone()),
            _ => Connection::Unreachable("the API socket could not be reached".to_owned()),
        };
        return (connection, None, None);
    };

    match fetch(&client) {
        Ok(snapshot) => (Connection::Running, Some(snapshot), Some(client)),
        Err(error) => (Connection::Unreachable(error.to_string()), None, None),
    }
}

fn fetch(client: &Client) -> skie_podman::Result<Snapshot> {
    Ok(Snapshot {
        info: client.info()?,
        // Pod infrastructure containers are an implementation detail; Podman Desktop hides them
        // too.
        containers: client
            .containers()?
            .into_iter()
            .filter(|container| !container.is_infra)
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::{Connection, ContainerAction};

    #[test]
    fn every_non_running_state_explains_itself() {
        let states = [
            Connection::Connecting,
            Connection::NoPodman,
            Connection::NoMachine,
            Connection::MachineStopped("dev".to_owned()),
            Connection::MachineStarting("dev".to_owned()),
            Connection::Unreachable("boom".to_owned()),
        ];
        for state in states {
            assert!(!state.describe().is_empty(), "{state:?} has no description");
        }
        assert!(
            Connection::MachineStopped("dev".to_owned())
                .describe()
                .contains("dev"),
            "the machine name must appear"
        );
        assert!(
            Connection::Unreachable("boom".to_owned())
                .describe()
                .contains("boom"),
            "the reason must appear"
        );
    }

    #[test]
    fn actions_have_distinct_words() {
        let all = [
            ContainerAction::Start,
            ContainerAction::Stop,
            ContainerAction::Restart,
            ContainerAction::Remove,
        ];
        for (index, action) in all.iter().enumerate() {
            for other in all.iter().skip(index.saturating_add(1)) {
                assert_ne!(action.verb(), other.verb(), "verbs must differ");
                assert_ne!(
                    action.past_tense(),
                    other.past_tense(),
                    "past tenses must differ"
                );
            }
        }
    }
}
