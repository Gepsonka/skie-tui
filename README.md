# skie-tui

Terminal UI for [Skie](https://github.com/Gepsonka/skie), a Podman and Kubernetes manager.
Built with [ratatui](https://ratatui.rs).

## Run

```sh
cargo run
```

Keys: `Tab`/`Shift-Tab` or `h`/`l` switch page, `1`-`6` jump to a page, `q`/`Esc`/`Ctrl-C` quit.

## Layout

| Module     | Role                                                        |
| ---------- | ----------------------------------------------------------- |
| `app`      | State and key handling; the only place state changes.       |
| `ui`       | Pure rendering from state to widgets, tested on `TestBackend`. |
| `page`     | The top-level pages shown in the tab bar.                   |
| `main.rs`  | Error reporting and terminal setup only.                    |

Everything but `main.rs` is testable without a TTY.

## Lints and checks

The toolchain is pinned in `rust-toolchain.toml`. Before pushing:

```sh
cargo fmt --all --check
cargo lint        # clippy, all targets, -D warnings (alias in .cargo/config.toml)
cargo test
cargo deny check  # advisories, licenses, bans, sources (needs cargo-deny)
```

The lint policy lives in `[lints]` in `Cargo.toml` and `clippy.toml`:

- `unsafe_code` is forbidden.
- Clippy `all` is denied; `pedantic`, `nursery` and `cargo` are on, plus a curated set of
  restriction lints. Panicking constructs (`unwrap`, `expect`, `panic!`, indexing, unchecked
  arithmetic) and stray prints (which would corrupt the screen) are flagged outside tests.
- Every lint that is switched off says why in `Cargo.toml`.
- CI runs the same gate on Linux, macOS and Windows with warnings as errors.
