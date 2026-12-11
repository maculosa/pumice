//! The window, headless on the real engine: it opens one shell with one
//! tab, and the shortcuts open, switch and close tabs.

use std::path::Path;

use nsh_app_pumice::{App, config::Config};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;

fn start() -> Headless {
    Headless::start(EngineConfig::new(Root::of::<App>())).expect("start the app")
}

/// The name of the shell the app starts: its first tab's title.
fn shell_name() -> String {
    let shell = Config::default().command().0;
    Path::new(&shell)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or(shell)
}

#[test]
fn opens_one_terminal_with_one_tab() -> Result<(), String> {
    let mut app = start();
    app.wait_for("label:Terminal")?;
    app.wait_for(&format!("text:{}", shell_name()))?;
    assert_eq!(app.screen().count("role:tab")?, 1);
    Ok(())
}

#[test]
fn shortcuts_open_switch_and_close_tabs() -> Result<(), String> {
    let mut app = start();
    app.wait_for("label:Terminal")?;

    app.press_key("cmd+t")?;
    assert_eq!(app.screen().count("role:tab")?, 2);

    // The second tab is the current one; Cmd+1 goes back to the first and
    // Cmd+2 forward again, through the tabs' own press behavior.
    app.press_key("cmd+1")?;
    app.wait_for("label:Terminal")?;
    app.press_key("cmd+2")?;
    app.wait_for("label:Terminal")?;

    app.press_key("cmd+w")?;
    assert_eq!(app.screen().count("role:tab")?, 1);

    // Closing the last tab leaves a window, not an empty strip.
    app.press_key("cmd+w")?;
    assert_eq!(app.screen().count("role:tab")?, 1);
    Ok(())
}
