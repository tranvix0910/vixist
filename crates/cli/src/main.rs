//! `vx`: the Vixist command line interface.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "vx",
    version,
    about = "See what packages and build artifacts use your disk"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Scan folders for project artifacts (node_modules, target, .venv, ...).
    Scan {
        /// Folders to scan. Default: current directory.
        paths: Vec<PathBuf>,
        /// Print JSON instead of a table.
        #[arg(long)]
        json: bool,
        /// Only show artifacts from these provider ids (e.g. npm, cargo).
        #[arg(long = "provider")]
        providers: Vec<String>,
    },
    /// List global packages and package manager caches.
    List {
        #[arg(long)]
        json: bool,
        #[arg(long = "provider")]
        providers: Vec<String>,
    },
    /// Clean artifacts (moves to Trash unless --permanent).
    Clean {
        /// Artifact paths to remove. Must be paths Vixist detected.
        paths: Vec<PathBuf>,
        /// Show what would be removed without removing anything.
        #[arg(long)]
        dry_run: bool,
        /// Delete permanently instead of moving to Trash.
        #[arg(long)]
        permanent: bool,
    },
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let providers = vixist_providers::all();
    match cli.command {
        Command::Scan { .. } => {
            eprintln!(
                "vx scan: not implemented yet ({} providers)",
                providers.len()
            )
        }
        Command::List { .. } => eprintln!("vx list: not implemented yet"),
        Command::Clean { .. } => eprintln!("vx clean: not implemented yet"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn cli_definition_is_valid() {
        use clap::CommandFactory;
        super::Cli::command().debug_assert();
    }
}
