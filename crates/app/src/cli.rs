use std::path::PathBuf;

use clap::{Parser, Subcommand};
use global_hotkey::hotkey::HotKey;

const DEFAULT_HOTKEY: &str = "cmdorctrl+shift+2";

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

        /// Where Save writes. Each save gets its own timestamped folder inside.
        #[arg(long, default_value = ".scattershot")]
        out: PathBuf,
    },

    /// Freeze the displays and select a screenshot.
    Capture {
        /// Where Save writes. Each save gets its own timestamped folder inside.
        #[arg(long, default_value = ".scattershot")]
        out: PathBuf,
    },

    /// Listen for a global shortcut that starts a screenshot capture.
    Daemon {
        /// Global shortcut for starting a capture.
        #[arg(long, default_value = DEFAULT_HOTKEY)]
        hotkey: HotKey,

        /// Where Save writes. Each save gets its own timestamped folder inside.
        #[arg(long, default_value = ".scattershot")]
        out: PathBuf,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use global_hotkey::hotkey::{CMD_OR_CTRL, Code, Modifiers};

    #[test]
    fn daemon_defaults_to_platform_shortcut() {
        let cli = Cli::try_parse_from(["scattershot", "daemon"]).unwrap();
        let Command::Daemon { hotkey, .. } = cli.command else {
            panic!("expected the daemon command");
        };
        assert!(hotkey.matches(CMD_OR_CTRL | Modifiers::SHIFT, Code::Digit2));
    }

    #[test]
    fn daemon_rejects_an_invalid_shortcut_before_starting() {
        let result = Cli::try_parse_from(["scattershot", "daemon", "--hotkey", "cmd+not-a-key"]);
        assert!(
            matches!(result, Err(error) if error.kind() == clap::error::ErrorKind::ValueValidation)
        );
    }
}
