use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(version, about = "Annotate screenshots for coding agents")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Open a PNG in the editor. Every export prints its agent prompt to stdout.
    Edit {
        /// The screenshot to annotate.
        image: PathBuf,

        /// Where exports go. Each export gets its own timestamped folder inside.
        #[arg(long, default_value = ".scattershot")]
        out: PathBuf,
    },
}
