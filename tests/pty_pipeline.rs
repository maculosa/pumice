//! The whole pipe, end to end: a program on a pseudo-terminal, its bytes
//! through the Ghostty terminal core, into the terminal element's text.
//!
//! Its own test binary: it sets `PUMICE_CONFIG`, which the process's other
//! tests would see too.

use nsh_app_pumice::App;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;

#[test]
fn a_program_runs_on_a_pty_and_its_output_reaches_the_terminal() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("pumice-pty-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let config = dir.join("config.toml");
    std::fs::write(
        &config,
        r#"
shell = "/bin/sh"
shell-args = ["-c", "printf 'pumice-ready\n'; IFS= read -r line; printf 'pumice-got:%s\n' \"$line\"; exec sleep 30"]
"#,
    )
    .map_err(|e| e.to_string())?;
    // SAFETY: this test binary is a process of its own.
    unsafe { std::env::set_var("PUMICE_CONFIG", &config) };

    let mut app = Headless::start(EngineConfig::new(Root::of::<App>()))
        .map_err(|e| format!("{e:?}"))?;
    app.wait_for("pumice-ready")?;
    // Typed text goes through the element's input, `on_data`, the PTY and
    // the program's own read, and its answer comes back to the screen.
    // No click first: the terminal must have the keyboard when the window
    // opens, as a terminal does.
    app.press_key("h")?;
    app.press_key("i")?;
    app.press_key("return")?;
    app.wait_for("text:pumice-got:hi")?;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
