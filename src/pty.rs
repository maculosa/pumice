//! The pseudo-terminal a terminal tab runs.
//!
//! NSH's `Terminal` element is only the view: it starts nothing. A tab owns
//! this session, which starts the shell on a pseudo-terminal, reads what it
//! writes, and carries the keyboard's bytes and the window's size back. The
//! emulator (Ghostty's core) sees only the bytes; this module is the other
//! half of the plumbing.

use std::{
    cell::RefCell,
    io::{Read, Write},
    rc::Rc,
    thread,
};

use nsh_base::TerminalSize;
use portable_pty::{Child, MasterPty, PtySize, native_pty_system};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::config::Config;

/// What a session reports to the app: the program's output, or that it went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// Bytes the program wrote.
    Output(Vec<u8>),
    /// The program exited (its end of the terminal closed).
    Exited,
}

/// A running shell on a pseudo-terminal. Cheap to clone: the clones are one
/// session. Dropping the last one hangs the shell up.
#[derive(Clone)]
pub struct PtySession {
    inner: Rc<RefCell<Inner>>,
}

struct Inner {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
    exited: bool,
    /// The last write error, logged once rather than for every keystroke.
    write_failed: bool,
}

impl PtySession {
    /// Starts `config`'s shell on a new pseudo-terminal of `size` cells,
    /// returning the session and the channel its output arrives on.
    pub fn spawn(
        config: &Config,
        size: TerminalSize,
    ) -> Result<(Self, UnboundedReceiver<Message>), String> {
        let pty = native_pty_system()
            .openpty(pty_size(size))
            .map_err(|e| format!("openpty: {e}"))?;

        let (program, args) = config.command();
        let mut command = portable_pty::CommandBuilder::new(&program);
        command.args(args);
        if let Some(home) = std::env::var_os("HOME") {
            command.cwd(home);
        }
        // A terminal, as programs discover it.
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env("TERM_PROGRAM", "Pumice");
        command.env("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION"));
        // `pumice`, the app's built-in command, first in this shell's PATH.
        if let Some(dir) = crate::builtin::install() {
            let path = crate::builtin::path_with(&dir, std::env::var_os("PATH").as_deref());
            command.env("PATH", path);
        }

        let child = pty
            .slave
            .spawn_command(command)
            .map_err(|e| format!("start {program}: {e}"))?;
        // The child holds the terminal's other end; the parent keeps only
        // the master, so the reader sees the end of the session when the
        // child exits.
        drop(pty.slave);

        let reader = pty
            .master
            .try_clone_reader()
            .map_err(|e| format!("read the terminal: {e}"))?;
        let writer = pty
            .master
            .take_writer()
            .map_err(|e| format!("write the terminal: {e}"))?;

        let (tx, rx) = unbounded_channel();
        spawn_reader(reader, tx);

        let session = Self {
            inner: Rc::new(RefCell::new(Inner {
                master: pty.master,
                writer,
                child,
                exited: false,
                write_failed: false,
            })),
        };
        Ok((session, rx))
    }

    /// Sends what the user typed (or the emulator's answer) to the program.
    pub fn write(&self, bytes: &[u8]) {
        let mut inner = self.inner.borrow_mut();
        if inner.exited {
            return;
        }
        let result = inner
            .writer
            .write_all(bytes)
            .and_then(|()| inner.writer.flush());
        if let Err(error) = result
            && !inner.write_failed
        {
            inner.write_failed = true;
            log::warn!("pty: write failed: {error}");
        }
    }

    /// Tells the program its terminal is now `size` cells (a `SIGWINCH`:
    /// full-screen programs redraw).
    pub fn resize(&self, size: TerminalSize) {
        let inner = self.inner.borrow();
        let result = inner.master.resize(pty_size(size));
        if let Err(error) = result {
            log::warn!("pty: resize to {}x{} failed: {error}", size.cols, size.rows);
        }
    }

    /// Whether the program has exited.
    pub fn is_exited(&self) -> bool {
        self.inner.borrow().exited
    }

    /// Hangs the shell up: the reader reaches the end and the tab closes.
    pub fn kill(&self) {
        let mut inner = self.inner.borrow_mut();
        if inner.exited {
            return;
        }
        inner.exited = true;
        let _ = inner.child.kill();
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        if !self.exited {
            let _ = self.child.kill();
        }
    }
}

fn pty_size(size: TerminalSize) -> PtySize {
    PtySize {
        rows: size.rows.max(1),
        cols: size.cols.max(1),
        pixel_width: 0,
        pixel_height: 0,
    }
}

fn spawn_reader(mut reader: Box<dyn Read + Send>, tx: UnboundedSender<Message>) {
    thread::Builder::new()
        .name("pumice-pty-read".into())
        .spawn(move || {
            let mut buffer = [0_u8; 16 * 1024];
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(n) => {
                        if tx.send(Message::Output(buffer[..n].to_vec())).is_err() {
                            return;
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
            let _ = tx.send(Message::Exited);
        })
        .expect("start the terminal reader thread");
}
