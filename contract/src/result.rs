//! Result types. One per Command variant, typically.

use serde::{Deserialize, Serialize};

/// Unified result envelope. Contains Principal + typed payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandResult<T> {
    pub principal: Principal,
    pub payload: T,
}

/// Who is calling. Every Command carries one.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Principal {
    pub id: String,
    pub kind: PrincipalKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrincipalKind {
    Human,
    Agent,
    System,
}

/// Ping result — hello-world placeholder.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PingResult {
    pub pong: String,
}
