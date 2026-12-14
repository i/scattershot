use std::path::PathBuf;

use clap::{Parser, Subcommand};
use global_hotkey::hotkey::HotKey;

#[derive(Parser)]
#[command(version, about = "Move, retype and mark up what is in a screenshot")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Open a PNG in the editor. Copy and Save print the list of changes to stdout.
    Edit {
        /// The screenshot to annotate.
        image: PathBuf,

        /// Override the configured save directory.
        #[arg(long)]
        out: Option<PathBuf>,
    },

    /// Freeze the displays and select a screenshot.
    Capture {
        /// Override the configured save directory.
        #[arg(long)]
        out: Option<PathBuf>,
    },

    /// Listen for configured capture shortcuts. Use `scattershot config` to edit them.
    Daemon {
        /// Override the configured capture shortcut(s).
        #[arg(long)]
        hotkey: Option<HotKey>,

        /// Override the configured save directory.
        #[arg(long)]
        out: Option<PathBuf>,
    },

    /// Edit Scattershot's config file in your preferred text editor.
    Config {
        /// Print the active config path without opening it.
        #[arg(long, conflicts_with_all = ["check", "template"])]
        path: bool,

        /// Validate the config file without opening it.
        #[arg(long)]
        check: bool,

        /// Print a config template with all defaults commented out.
        #[arg(long, conflicts_with = "check")]
        template: bool,
    },

    /// Recognize text in a PNG on stdin and print the lines as JSON. The editor
    /// runs this in a child process so Vision's memory goes away with it.
    #[cfg(target_os = "macos")]
    #[command(name = crate::ocr::COMMAND, hide = true)]
    RecognizeText,

    /// Serve a clipboard selection until another application replaces it.
    #[cfg(target_os = "linux")]
    #[command(name = crate::clipboard::COMMAND, hide = true)]
    ServeClipboard,
}

#[cfg(test)]
mod tests {
    use super::*;
    use global_hotkey::hotkey::{Code, Modifiers};

    #[test]
    fn only_an_explicit_daemon_hotkey_overrides_configuration() {
        let Command::Daemon { hotkey, .. } = Cli::try_parse_from(["scattershot", "daemon"])
            .unwrap()
            .command
        else {
            panic!("expected the daemon command");
        };
        assert!(hotkey.is_none());

        let Command::Daemon { hotkey, .. } =
            Cli::try_parse_from(["scattershot", "daemon", "--hotkey", "cmd+shift+4"])
                .unwrap()
                .command
        else {
            panic!("expected the daemon command");
        };
        assert!(
            hotkey
                .unwrap()
                .matches(Modifiers::META | Modifiers::SHIFT, Code::Digit4)
        );
    }

    #[test]
    fn daemon_rejects_an_invalid_shortcut_before_starting() {
        let result = Cli::try_parse_from(["scattershot", "daemon", "--hotkey", "cmd+not-a-key"]);
        assert!(
            matches!(result, Err(error) if error.kind() == clap::error::ErrorKind::ValueValidation)
        );
    }
}
