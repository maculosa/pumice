//! Pumice's configuration: `~/.config/pumice/config.toml` (or
//! `$XDG_CONFIG_HOME/pumice/config.toml`).
//!
//! Every field is optional. A missing file is the defaults; a file that does
//! not parse is reported and the defaults are used, so a typo never stops a
//! terminal from opening. `pumice --print-config` prints what was read.

use std::path::{Path, PathBuf};

use serde::Deserialize;

/// What Pumice opens with.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default, rename_all = "kebab-case")]
pub struct Config {
    /// The program a terminal runs. `None`: the login shell of the user
    /// (`$SHELL`, else `/bin/zsh` on macOS and `/bin/sh` elsewhere).
    pub shell: Option<String>,
    /// Arguments for [`shell`](Self::shell); `None`: `["-l"]`, a login
    /// shell, when the shell is the default one.
    pub shell_args: Option<Vec<String>>,
    /// Lines of history kept above the screen.
    pub scrollback: u32,
    /// The monospaced font, the way the app reads it.
    pub font: FontConfig,
    /// The window Pumice opens.
    pub window: WindowConfig,
}

/// The terminal's font.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default, rename_all = "kebab-case")]
pub struct FontConfig {
    /// The family; `None`: the theme's `font-mono`.
    pub family: Option<String>,
    /// The size in points.
    pub size: f32,
    /// The height of a row in points.
    pub line_height: f32,
}

impl Default for FontConfig {
    fn default() -> Self {
        Self {
            family: None,
            size: 13.0,
            line_height: 18.0,
        }
    }
}

/// The window Pumice opens.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default, rename_all = "kebab-case")]
pub struct WindowConfig {
    /// Width in points.
    pub width: i32,
    /// Height in points.
    pub height: i32,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            width: 1024,
            height: 704,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            shell: None,
            shell_args: None,
            scrollback: 10_000,
            font: FontConfig::default(),
            window: WindowConfig::default(),
        }
    }
}

impl Config {
    /// The configuration at `path`, and the file it came from.
    pub fn load(path: Option<&Path>) -> (Self, Option<PathBuf>) {
        let Some(path) = path.map(|p| p.to_path_buf()).or_else(default_path) else {
            return (Self::default(), None);
        };
        if !path.exists() {
            return (Self::default(), None);
        }
        match std::fs::read_to_string(&path) {
            Ok(text) => match toml::from_str::<Self>(&text) {
                Ok(config) => (config, Some(path)),
                Err(error) => {
                    log::warn!("config: {}: {error}; using the defaults", path.display());
                    (Self::default(), None)
                }
            },
            Err(error) => {
                log::warn!("config: {}: {error}; using the defaults", path.display());
                (Self::default(), None)
            }
        }
    }

    /// The configuration in the default location.
    pub fn read() -> Self {
        Self::load(None).0
    }

    /// The shell and its arguments: the configured one, else the user's
    /// login shell.
    pub fn command(&self) -> (String, Vec<String>) {
        match &self.shell {
            Some(shell) => (
                shell.clone(),
                self.shell_args.clone().unwrap_or_default(),
            ),
            None => {
                let shell = std::env::var("SHELL")
                    .ok()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| {
                        if cfg!(target_os = "macos") {
                            "/bin/zsh".to_owned()
                        } else {
                            "/bin/sh".to_owned()
                        }
                    });
                let args = self
                    .shell_args
                    .clone()
                    .unwrap_or_else(|| vec!["-l".to_owned()]);
                (shell, args)
            }
        }
    }
}

/// `$PUMICE_CONFIG`, else `$XDG_CONFIG_HOME/pumice/config.toml`, else
/// `~/.config/pumice/config.toml`.
pub fn default_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("PUMICE_CONFIG") {
        return Some(PathBuf::from(path));
    }
    let base = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
    };
    Some(base.join("pumice").join("config.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_a_usable_terminal() {
        let config = Config::default();
        assert_eq!(config.scrollback, 10_000);
        assert_eq!(config.font.size, 13.0);
        assert_eq!(config.window.width, 1024);
        let (shell, args) = config.command();
        assert!(!shell.is_empty());
        assert_eq!(args, ["-l"]);
    }

    #[test]
    fn a_file_overrides_what_it_names_and_keeps_the_rest() {
        let config: Config = toml::from_str(
            r#"
            shell = "/bin/bash"
            shell-args = ["-l", "-i"]
            scrollback = 2000

            [font]
            family = "JetBrains Mono"
            size = 15.0
            line-height = 21.0
            "#,
        )
        .expect("a valid config");
        assert_eq!(config.scrollback, 2000);
        assert_eq!(config.font.family.as_deref(), Some("JetBrains Mono"));
        // Unnamed fields keep their defaults.
        assert_eq!(config.font.line_height, 21.0);
        assert_eq!(config.window.height, 704);
        assert_eq!(
            config.command(),
            ("/bin/bash".to_owned(), vec!["-l".into(), "-i".into()])
        );
    }

    #[test]
    fn an_unknown_field_is_an_error_the_app_survives() {
        let error = toml::from_str::<Config>("scrollbak = 10").expect_err("a typo");
        assert!(error.to_string().contains("unknown field") || error.to_string().contains("scrollbak"));
    }
}
