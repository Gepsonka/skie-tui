//! Binary entry point: sets up error reporting and the terminal, then runs the app.

use skie_tui::app::App;

fn main() -> color_eyre::Result<()> {
    // Installed before `ratatui::run`, whose panic hook restores the terminal and then chains
    // to this one, so a panic prints a readable report on a sane screen.
    color_eyre::install()?;
    ratatui::run(|terminal| App::new().run(terminal))?;
    Ok(())
}
