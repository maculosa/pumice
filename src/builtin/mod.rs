//! Pumice's built-in `pumice` command.
//!
//! A terminal can make a command available without installing it system-wide:
//! write it somewhere private and put that directory first on the `PATH` the
//! shell inherits. That is what [`install`] does once per process, and what
//! `pty` calls when it starts a tab's shell, so `pumice` answers in every tab
//! of a Pumice window and nowhere else.
//!
//! The command itself is [`SCRIPT`], a POSIX `sh` script, with the app's
//! version filled in. It keeps the install commands of the mainstream AI CLIs
//! and editors in one table and runs the one that matches the machine; see
//! the script's header for the table's shape.
//!
//! Windows shells are not covered yet: the command is an `sh` script, so
//! [`install`] does nothing there rather than put an unrunnable file on
//! `PATH`.

use std::{
    ffi::{OsStr, OsString},
    fs, io,
    path::{Path, PathBuf},
    sync::OnceLock,
};

/// The command's source. `@PUMICE_VERSION@` becomes the app's version.
const SCRIPT: &str = include_str!("pumice.sh");

/// The command's text, with the app's version filled in.
pub fn script() -> String {
    SCRIPT.replace("@PUMICE_VERSION@", env!("CARGO_PKG_VERSION"))
}

/// The directory the command is installed in: `$PUMICE_BIN_DIR`, else
/// `$XDG_DATA_HOME/pumice/bin`, else `~/.local/share/pumice/bin`.
pub fn bin_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("PUMICE_BIN_DIR")
        && !dir.is_empty()
    {
        return Some(PathBuf::from(dir));
    }
    let base = match std::env::var_os("XDG_DATA_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(std::env::var_os("HOME")?)
            .join(".local")
            .join("share"),
    };
    Some(base.join("pumice").join("bin"))
}

/// Installs the command and returns the directory to put first on `PATH`.
/// Once per process; a failure is logged and leaves the shell without the
/// command, which is not worth stopping the terminal for.
pub fn install() -> Option<PathBuf> {
    static INSTALLED: OnceLock<Option<PathBuf>> = OnceLock::new();
    INSTALLED.get_or_init(install_once).clone()
}

#[cfg(unix)]
fn install_once() -> Option<PathBuf> {
    let dir = bin_dir()?;
    match install_in(&dir, &script()) {
        Ok(_) => Some(dir),
        Err(error) => {
            log::warn!("pumice: 无法写入内置命令 {}：{error}", dir.display());
            None
        }
    }
}

#[cfg(not(unix))]
fn install_once() -> Option<PathBuf> {
    log::info!("pumice: 内置命令目前只支持 macOS 与 Linux（POSIX shell）");
    None
}

/// Writes `script` to `dir/pumice` (mode 0755) and returns the path. Written
/// to a staging name and renamed, so a tab never runs a half-written file,
/// and skipped when the content is already there.
pub fn install_in(dir: &Path, script: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let path = dir.join("pumice");
    if fs::read_to_string(&path).is_ok_and(|current| current == script) {
        set_executable(&path)?;
        return Ok(path);
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    let staging = dir.join(format!(".pumice.{}.{nanos}.tmp", std::process::id()));
    let result = fs::write(&staging, script)
        .and_then(|()| set_executable(&staging))
        .and_then(|()| fs::rename(&staging, &path));
    if result.is_err() {
        let _ = fs::remove_file(&staging);
    }
    result.map(|()| path)
}

#[cfg(unix)]
fn set_executable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) -> io::Result<()> {
    Ok(())
}

/// `current` with `dir` in front: the shell's `PATH` once the command is
/// installed.
pub fn path_with(dir: &Path, current: Option<&OsStr>) -> OsString {
    let mut dirs = vec![dir.to_path_buf()];
    if let Some(current) = current {
        dirs.extend(std::env::split_paths(current));
    }
    std::env::join_paths(dirs).unwrap_or_else(|_| dir.as_os_str().to_os_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of its own under the system temp dir, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("a clock")
                .as_nanos();
            let path =
                std::env::temp_dir().join(format!("pumice-{tag}-{}-{nanos}", std::process::id()));
            fs::create_dir_all(&path).expect("create the test directory");
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_script_carries_the_app_version() {
        let script = script();
        assert!(!script.contains("@PUMICE_VERSION@"));
        assert!(script.contains(env!("CARGO_PKG_VERSION")));
        assert!(script.starts_with("#!/bin/sh"));
    }

    #[test]
    fn installing_writes_an_executable_file() {
        let dir = TempDir::new("install");
        let path = install_in(&dir.0, "#!/bin/sh\necho hi\n").expect("install");
        assert_eq!(path, dir.0.join("pumice"));
        assert_eq!(
            fs::read_to_string(&path).expect("read back"),
            "#!/bin/sh\necho hi\n"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).expect("stat").permissions().mode();
            assert_eq!(mode & 0o111, 0o111, "the command must be executable");
        }
    }

    #[test]
    fn installing_again_updates_only_when_the_text_changed() {
        let dir = TempDir::new("idempotent");
        let path = install_in(&dir.0, "old\n").expect("first install");
        // Same text: the file is left alone.
        let before = fs::metadata(&path)
            .expect("stat")
            .modified()
            .expect("mtime");
        install_in(&dir.0, "old\n").expect("second install");
        let after = fs::metadata(&path)
            .expect("stat")
            .modified()
            .expect("mtime");
        assert_eq!(before, after);
        // New text: replaced, and no staging file is left behind.
        install_in(&dir.0, "new\n").expect("update");
        assert_eq!(fs::read_to_string(&path).expect("read"), "new\n");
        let names: Vec<_> = fs::read_dir(&dir.0)
            .expect("list")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        assert_eq!(names, [OsString::from("pumice")]);
    }

    #[test]
    fn the_path_puts_the_command_directory_first() {
        let dir = Path::new("/opt/pumice/bin");
        let path = path_with(dir, Some(OsStr::new("/usr/bin:/bin")));
        let dirs: Vec<_> = std::env::split_paths(&path).collect();
        assert_eq!(dirs, [dir, Path::new("/usr/bin"), Path::new("/bin")]);
        // No PATH at all: just the directory.
        assert_eq!(path_with(dir, None), OsString::from("/opt/pumice/bin"));
    }
}
