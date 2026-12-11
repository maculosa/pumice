//! Pumice: a terminal built with NSH on Ghostty's terminal core.
//!
//! The layers, bottom to top:
//!
//! - `ghostty`: `libghostty-vt` — the VT parser and terminal state (the
//!   screen, scrollback, styles, cursor, modes, titles, query answers) — as
//!   the [`TerminalEmulator`](nsh_base::TerminalEmulator) NSH's `Terminal`
//!   element shows.
//! - `pty`: the shell on a pseudo-terminal, in a reader thread.
//! - `app`: the window — tabs, their shells, and the shortcuts.
//! - `ui`: the app's styled components over `nsh/base`'s behavior.
//! - `config`: `~/.config/pumice/config.toml`.
//! - `builtin`: the `pumice` command every tab can run (a small `sh` script
//!   on the shell's `PATH`, installed at startup).
//!
//! NSH owns everything above the bytes: the view, the text layout and fonts,
//! the keyboard and the input method. See `docs/ARCHITECTURE.md` for why the
//! split is where it is.

pub mod app;
pub mod builtin;
pub mod config;
pub mod ghostty;
pub mod pty;
pub mod ui;
pub mod utf8;

use nsh_core::prelude::*;

pub use app::App;

/// The app's UI set (`nsh.json` `"rust"`): what a TSX entry may import from
/// `pumice/native`.
#[native_module("pumice/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}
