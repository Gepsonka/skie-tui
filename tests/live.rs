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

    /// Reads (never changes) the first container the engine lists: its `inspect` JSON and a log
    /// stream, which must open, deliver output or end, and then close promptly when cancelled.
    /// Contents are asserted on structurally and never printed.
    #[test]
    #[ignore = "needs a running Podman engine with at least one container"]
    fn inspects_and_streams_logs_of_an_existing_container() {
        let (reports, inbox) = mpsc::channel();
        let engine = Engine::spawn(None, reports, |msg| msg);

        let Msg::State { snapshot, .. } = inbox.recv_timeout(WAIT).expect("a first state") else {
            panic!("expected a state first");
        };
        let snapshot = snapshot.expect("the engine is reachable");
        let Some(container) = snapshot.containers.first() else {
            return;
        };
        let id = container.id.clone();

        let commands = engine.commands();
        commands
            .send(Command::Inspect { id: id.clone() })
            .expect("the worker is alive");
        commands
            .send(Command::FollowLogs {
                session: 41,
                id: id.clone(),
            })
            .expect("the worker is alive");

        let mut inspected = false;
        let mut got_logs_or_end = false;
        while !(inspected && got_logs_or_end) {
            match inbox
                .recv_timeout(WAIT)
                .expect("the engine keeps answering")
            {
                Msg::Inspect {
                    id: answered,
                    result,
                } => {
                    assert_eq!(answered, id, "answer is for the requested container");
                    let json = result.expect("inspect succeeds");
                    assert!(
                        json.contains(&id),
                        "inspect output mentions the container id"
                    );
                    inspected = true;
                }
                Msg::LogChunk { session, text } => {
                    assert_eq!(session, 41, "chunks carry the requested session");
                    assert!(!text.is_empty(), "empty chunks are never sent");
                    got_logs_or_end = true;
                }
                Msg::LogEnded { session, error } => {
                    assert_eq!(session, 41, "the end carries the requested session");
                    assert_eq!(error, None, "the stream ended cleanly");
                    got_logs_or_end = true;
                }
                Msg::State { .. } | Msg::Done(_) => {}
            }
        }

        // Closing the stream must unblock the reading thread, which then reports the end.
        commands
            .send(Command::StopLogs)
            .expect("the worker is alive");
        while !matches!(
            inbox
                .recv_timeout(WAIT)
                .expect("the stream closes after StopLogs"),
            Msg::LogEnded { session: 41, .. }
        ) {}
    }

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
        assert!(
            snapshot.images.iter().all(|image| !image.id.is_empty()),
            "every listed image has an id"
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
