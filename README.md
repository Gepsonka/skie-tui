# skie-tui

Terminal UI for [Skie](https://github.com/Gepsonka/skie), a Podman and Kubernetes manager.
Built with [ratatui](https://ratatui.rs).

## Setup

The engine client, [`skie-podman`](https://github.com/Gepsonka/skie/tree/main/crates/skie-podman),
is shared with the GUI and is a path dependency on a **sibling checkout**:

```sh
git clone https://github.com/Gepsonka/skie
git clone https://github.com/Gepsonka/skie-tui
cd skie-tui
cargo run
```

Podman must be installed and, on macOS and Windows, a machine must be running. The engine is
found the same way as in the GUI (`CONTAINER_HOST`, then the default machine's socket, then the
native Linux sockets).

## Using it

| Key                              | Action                                  |
| -------------------------------- | --------------------------------------- |
| `Tab`/`Shift-Tab`, `h`/`l`       | Switch page                             |
| `1`-`6`                          | Jump to a page                          |
| `j`/`k`, arrows, `g`/`G`         | Move in a list                          |
| `s` / `x` / `r`                  | Start / stop / restart the container    |
| `d`, then `y`                    | Remove the container (asks first)       |
| `Enter`/`o`, `i`                 | Open the container's logs / inspect     |
| `/`                              | Filter (`Enter` keeps it, `Esc` clears) |
| `R`, `F5`                        | Refresh now                             |
| `q`, `Esc`, `Ctrl-C`             | Quit                                    |

In a container's detail view: `Tab` (or `l`/`i`) switches between logs and inspect, `j`/`k`,
`PgUp`/`PgDn`, `g`/`G` scroll, `f` toggles following the log, `q`/`Esc` goes back. Logs stream live
(last 1000 lines first, 5000 kept) and have terminal escape codes stripped.

Only the Containers page is implemented so far; the others are placeholders. The list updates
live from Podman's event stream, with a 30 s fallback refresh.

## Layout

| Module       | Role                                                                       |
| ------------ | -------------------------------------------------------------------------- |
| `engine`     | Background threads that talk to Podman; the UI only sees messages.         |
| `app`        | State and event handling; the only place state changes.                    |
| `containers` | Containers page selection, filter and prompts (pure, no terminal needed).  |
| `ui`         | Pure rendering from state to widgets, tested on `TestBackend`.             |
| `event`      | Merges terminal input and engine reports into one stream.                  |
| `page`       | The top-level pages shown in the tab bar.                                  |
| `main.rs`    | Error reporting, thread and terminal setup only.                           |

Everything but `main.rs` is testable without a TTY or an engine.

## Lints and checks

The toolchain is pinned in `rust-toolchain.toml`. Before pushing:

```sh
cargo fmt --all --check
cargo lint        # clippy, all targets, -D warnings (alias in .cargo/config.toml)
cargo test
cargo deny check  # advisories, licenses, bans, sources (needs cargo-deny)
```

A test against a real Podman is opt-in: `cargo test --test live -- --ignored`.

The lint policy lives in `[lints]` in `Cargo.toml` and `clippy.toml`:

- `unsafe_code` is forbidden.
- Clippy `all` is denied; `pedantic`, `nursery` and `cargo` are on, plus a curated set of
  restriction lints. Panicking constructs (`unwrap`, `expect`, `panic!`, indexing, unchecked
  arithmetic) and stray prints (which would corrupt the screen) are flagged outside tests.
- Every lint that is switched off says why in `Cargo.toml`.
- CI runs the same gate with warnings as errors on Linux and macOS. Windows builds locally and
  joins CI once skie's `main` has the named-pipe transport.
