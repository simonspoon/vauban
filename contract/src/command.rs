//! Command enum. One variant per feature.
//!
//! Shape rules:
//!   Command    — sync request/response (default)
//!   Stream     — long-lived, emits events
//!   Subscribe  — reactive event feed
//!
//! Escape hatches declared in separate enums when needed.

use serde::{Deserialize, Serialize};

/// Top-level Command enum. Every feature adds a variant.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Command {
    /// Placeholder. Replace with real commands as features land.
    Ping,
}
