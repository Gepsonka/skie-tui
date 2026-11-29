//! Exercises the engine threads against a real Podman.
//!
//! Ignored by default, because it needs a running engine (and, on macOS/Windows, a started
//! machine): `cargo test --test live -- --ignored`.

#[cfg(test)]
mod engine {
    use std::sync::mpsc;
    use std::time::Duration;

    use skie_tui::engine::{Command, Connection, Engine, Msg};

    const WAIT: Duration = Duration::from_secs(60);

    #[test]
    #[ignore = "needs a running Podman engine"]
    fn connects_lists_and_refreshes() {
        let (reports, inbox) = mpsc::channel();
        let engine = Engine::spawn(None, reports, |msg| msg);

        let first = inbox
            .recv_timeout(WAIT)
            .expect("the worker reports a state");
        let Msg::State {
            connection,
            snapshot,
        } = first
        else {
            panic!("expected a state first, got {first:?}");
        };
        assert_eq!(connection, Connection::Running, "engine must be reachable");
        let snapshot = snapshot.expect("a running connection carries a snapshot");
        assert!(
            !snapshot.info.version.version.is_empty(),
            "the engine reports its version"
        );
        assert!(
            snapshot
                .containers
                .iter()
                .all(|container| !container.is_infra),
            "infra containers are hidden"
        );

        engine
            .commands()
            .send(Command::Refresh)
            .expect("the worker is alive");
        // The events thread also asks for a refresh when it connects, so any number of states
        // may arrive; what matters is that they keep coming and stay healthy.
        let again = inbox.recv_timeout(WAIT).expect("a refresh is answered");
        assert!(
            matches!(
                again,
                Msg::State {
                    connection: Connection::Running,
                    ..
                }
            ),
            "still connected after a refresh: {again:?}"
        );
    }
}
