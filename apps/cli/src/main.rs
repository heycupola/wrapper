mod paths;

use anyhow::Result;
use clap::{Parser, Subcommand};
use paths::Paths;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List local terminal sessions.
    Status,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let paths = Paths::resolve()?;
    match cli.command {
        Command::Status => {
            for session in wrapper_state::list_sessions(&paths.state)? {
                let scope = if session.shared { "shared" } else { "local" };
                println!("{}  {scope}  {}", session.id, session.cwd.escape_debug());
            }
        }
    }
    Ok(())
}
