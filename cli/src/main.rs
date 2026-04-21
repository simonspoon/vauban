//! CLI skin. argv → Command → core::execute → render.
//!
//! Orokin rule: no business logic here. Parse + dispatch + render only.

use vauban_contract::{Command, Principal};
use vauban_contract::result::PrincipalKind;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(author, version, about)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,

    /// Output raw Result as JSON.
    #[arg(long, global = true)]
    json: bool,
}

#[derive(Subcommand)]
enum Cmd {
    /// Placeholder. Swap with real subcommands as features land.
    Ping,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let principal = Principal {
        id: whoami::username(),
        kind: PrincipalKind::Human,
    };

    let cmd = match cli.cmd {
        Cmd::Ping => Command::Ping,
    };

    let result = vauban_core::execute(cmd, principal)?;

    if cli.json {
        println!("{}", serde_json::to_string(&result)?);
    } else {
        println!("{:?}", result);
    }
    Ok(())
}

fn whoami_username_fallback() -> String {
    std::env::var("USER").unwrap_or_else(|_| "unknown".into())
}

mod whoami {
    pub fn username() -> String { super::whoami_username_fallback() }
}
