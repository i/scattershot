use std::path::PathBuf;

use clap::{Parser, Subcommand};
use global_hotkey::hotkey::HotKey;

#[derive(Parser)]
#[command(version, about = "Annotate screenshots for coding agents")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Open a PNG in the editor. Copy and Save print the agent prompt to stdout.
    Edit {
        /// The screenshot to annotate.
        image: PathBuf,

        /// Override the save directory from ~/.scattershot/config.toml.
        #[arg(long)]
        out: Option<PathBuf>,
    },

    /// Freeze the displays and select a screenshot.
    Capture {
        /// Override the save directory from ~/.scattershot/config.toml.
        #[arg(long)]
        out: Option<PathBuf>,
    },

    /// Listen for capture shortcuts from ~/.scattershot/config.toml.
    Daemon {
        /// Override the configured capture shortcut(s).
        #[arg(long)]
        hotkey: Option<HotKey>,

        /// Override the save directory from ~/.scattershot/config.toml.
        #[arg(long)]
        out: Option<PathBuf>,
    },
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
