//! Core crate. Orokin handlers live here.
//!
//! Public surface: execute(Command, Principal) -> Result<Payload, Error>.
//! Every Command routes through execute. Side effects go through ports.

pub mod handlers;
pub mod ports;
pub mod store;

use vauban_contract::{Command, Error, Principal};

/// Main dispatch. Skins call this. Everything flows through here.
pub fn execute(cmd: Command, principal: Principal) -> Result<Payload, Error> {
    match cmd {
        Command::Ping => handlers::ping::handle(principal).map(Payload::Ping),
    }
}

/// Tagged payload union of every Result type. Grows with Commands.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Payload {
    Ping(vauban_contract::result::PingResult),
}
