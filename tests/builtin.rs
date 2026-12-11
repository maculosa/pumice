//! The built-in `pumice` command, run the way a tab's shell runs it: through
//! `sh`, with the command's directory first on `PATH`.
//!
//! The install commands themselves are never run for real here: `curl` is a
//! stub that records its arguments, so a test can tell "the preset ran" from
//! "the preset was only printed".

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use nsh_app_pumice::builtin;

/// A private directory holding the installed command and its stubs.
struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("a clock")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "pumice-command-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create the sandbox");
        let sandbox = Self { root };
        builtin::install_in(&sandbox.bin_dir(), &builtin::script()).expect("install the command");
        sandbox
    }

    /// `pumice` itself.
    fn bin_dir(&self) -> PathBuf {
        self.root.join("bin")
    }

    fn command(&self) -> PathBuf {
        self.bin_dir().join("pumice")
    }

    /// A stub `curl` that appends its arguments to `$PUMICE_TEST_MARKER`.
    fn stub_curl(&self) -> PathBuf {
        let dir = self.root.join("stubs");
        fs::create_dir_all(&dir).expect("create the stubs");
        let curl = dir.join("curl");
        fs::write(
            &curl,
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$PUMICE_TEST_MARKER\"\nexit 0\n",
        )
        .expect("write the stub");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).expect("chmod");
        }
        dir
    }

    /// The marker the stub `curl` writes; `None` when it never ran.
    fn marker(&self) -> Option<String> {
        fs::read_to_string(self.root.join("marker")).ok()
    }

    /// Runs the command with no terminal on stdin, `PATH` starting at
    /// `first` (and the marker variable set).
    fn run(&self, first: &Path, args: &[&str]) -> Output {
        let path = builtin::path_with(first, std::env::var_os("PATH").as_deref());
        Command::new("sh")
            .arg(self.command())
            .args(args)
            .env("PATH", path)
            .env("PUMICE_TEST_MARKER", self.root.join("marker"))
            .env("NO_COLOR", "1")
            .stdin(Stdio::null())
            .output()
            .expect("run pumice")
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn errors(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

const PRESETS: [&str; 9] = [
    "claude-code",
    "codex",
    "deepseek-harness",
    "mimo-code",
    "zed",
    "vscode",
    "nvim",
    "vim",
    "emacs",
];

#[test]
fn the_help_lists_every_preset() {
    let sandbox = Sandbox::new("help");
    let output = sandbox.run(&sandbox.bin_dir(), &[]);
    assert!(output.status.success(), "{}", errors(&output));
    let stdout = text(&output);
    for preset in PRESETS {
        assert!(
            stdout.contains(preset),
            "help is missing {preset}:\n{stdout}"
        );
    }
    assert!(stdout.contains("pumice install <preset>..."));
}

#[test]
fn list_filters_by_category() {
    let sandbox = Sandbox::new("list");
    let ai = sandbox.run(&sandbox.bin_dir(), &["list", "ai"]);
    assert!(ai.status.success(), "{}", errors(&ai));
    let ai = text(&ai);
    assert!(ai.contains("claude-code") && ai.contains("deepseek-harness"));
    assert!(!ai.contains("zed"), "AI list has an editor:\n{ai}");

    let editors = sandbox.run(&sandbox.bin_dir(), &["list", "editors"]);
    assert!(editors.status.success(), "{}", errors(&editors));
    let editors = text(&editors);
    assert!(editors.contains("zed") && editors.contains("emacs"));
    assert!(
        !editors.contains("claude-code"),
        "editor list has an AI CLI:\n{editors}"
    );
}

#[test]
fn info_shows_the_commands_of_both_platforms() {
    let sandbox = Sandbox::new("info");
    let output = sandbox.run(&sandbox.bin_dir(), &["info", "zed"]);
    assert!(output.status.success(), "{}", errors(&output));
    let stdout = text(&output);
    assert!(stdout.contains("brew install --cask zed"), "{stdout}");
    assert!(stdout.contains("https://zed.dev/install.sh"), "{stdout}");
}

#[test]
fn a_preset_can_be_named_by_its_alias() {
    let sandbox = Sandbox::new("alias");
    let output = sandbox.run(&sandbox.bin_dir(), &["install", "claude", "--dry-run"]);
    assert!(output.status.success(), "{}", errors(&output));
    assert!(text(&output).contains("https://claude.ai/install.sh"));
}

#[test]
fn dry_run_prints_the_command_and_runs_nothing() {
    let sandbox = Sandbox::new("dry-run");
    let stubs = sandbox.stub_curl();
    let output = sandbox.run(&stubs, &["install", "claude-code", "--dry-run"]);
    assert!(output.status.success(), "{}", errors(&output));
    assert!(text(&output).contains("https://claude.ai/install.sh"));
    assert_eq!(sandbox.marker(), None, "dry run executed the command");
}

#[test]
fn install_runs_the_preset_command() {
    let sandbox = Sandbox::new("install");
    let stubs = sandbox.stub_curl();
    // `-f`: the machine running the tests may already have `claude`.
    let output = sandbox.run(&stubs, &["install", "claude-code", "-y", "-f"]);
    assert!(output.status.success(), "{}", errors(&output));
    let marker = sandbox.marker().expect("the preset command ran");
    assert!(marker.contains("https://claude.ai/install.sh"), "{marker}");
    assert!(text(&output).contains("完成：Claude Code"));
}

#[test]
fn install_uses_the_current_platform() {
    let sandbox = Sandbox::new("platform");
    let output = sandbox.run(&sandbox.bin_dir(), &["install", "nvim", "--dry-run"]);
    assert!(output.status.success(), "{}", errors(&output));
    let stdout = text(&output);
    assert!(stdout.contains("neovim"), "{stdout}");
    if cfg!(target_os = "macos") {
        assert_eq!(stdout.trim(), "brew install neovim");
    } else if cfg!(target_os = "linux") {
        assert!(stdout.trim().ends_with("neovim"));
        assert!(!stdout.contains("{pm}"), "a placeholder was left: {stdout}");
    }
}

#[test]
fn an_unknown_preset_is_an_error_and_runs_nothing() {
    let sandbox = Sandbox::new("unknown");
    let stubs = sandbox.stub_curl();
    let output = sandbox.run(&stubs, &["install", "claude-cod", "-y"]);
    assert!(!output.status.success());
    assert!(errors(&output).contains("未知预设"), "{}", errors(&output));
    assert_eq!(sandbox.marker(), None, "an unknown preset ran something");
}

#[test]
fn without_a_terminal_or_yes_it_refuses() {
    let sandbox = Sandbox::new("refuse");
    let stubs = sandbox.stub_curl();
    let output = sandbox.run(&stubs, &["install", "claude-code", "-f"]);
    assert!(!output.status.success());
    assert!(errors(&output).contains("-y"), "{}", errors(&output));
    assert_eq!(sandbox.marker(), None, "it ran without confirmation");
}

#[test]
fn version_names_the_app() {
    let sandbox = Sandbox::new("version");
    let output = sandbox.run(&sandbox.bin_dir(), &["version"]);
    assert!(output.status.success(), "{}", errors(&output));
    assert_eq!(
        text(&output).trim(),
        format!("pumice {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn each_preset_has_a_command_for_this_platform() {
    let sandbox = Sandbox::new("presents");
    for preset in PRESETS {
        let output = sandbox.run(&sandbox.bin_dir(), &["install", preset, "--dry-run"]);
        assert!(output.status.success(), "{preset}: {}", errors(&output));
        let stdout = text(&output);
        assert!(!stdout.trim().is_empty(), "{preset} printed nothing");
        assert!(
            !stdout.contains("{pm}"),
            "{preset} left a placeholder: {stdout}"
        );
    }
}

#[test]
fn an_unknown_command_is_an_error() {
    let sandbox = Sandbox::new("bad-command");
    let output = sandbox.run(&sandbox.bin_dir(), &["what"]);
    assert!(!output.status.success());
    assert!(errors(&output).contains("未知命令"), "{}", errors(&output));
}
