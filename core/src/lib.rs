//! Core crate. Orokin handlers live here.
//!
//! Public surface:
//!   - [`Kernel`] — owns port bundle. Call [`Kernel::execute`] for
//!     Command / Result shape, [`Kernel::subscribe`] for Subscribe shape.
//!   - [`execute`] — convenience for Ping-only callers / legacy path.
//!     Skins should construct a [`Kernel`] instead.
//!
//! Every Command routes through a handler. Side effects go through ports
//! defined in [`ports`]. Default adapters live in [`adapters`].

pub mod adapters;
pub mod handlers;
pub mod kernel;
pub mod ports;

pub use kernel::Kernel;

use vauban_contract::diagram::{DiagramCreated, DiagramSummary, DiagramUpdated};
use vauban_contract::result::PingResult;
use vauban_contract::{Command, Error, Principal};

/// Tagged payload union of every Result type. Grows with Commands.
///
/// `WatchDiagram` has no `Payload` variant — it is a subscribe shape and
/// flows through [`Kernel::subscribe`], not [`Kernel::execute`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Payload {
    Ping(PingResult),
    DiagramCreated(DiagramCreated),
    DiagramUpdated(DiagramUpdated),
    DiagramList(Vec<DiagramSummary>),
}

/// Legacy dispatch. Only `Ping` is handled here — everything else
/// requires a [`Kernel`] with wired ports. Kept so the Ping placeholder
/// still works without forcing every caller to build a Kernel.
pub fn execute(cmd: Command, principal: Principal) -> Result<Payload, Error> {
    match cmd {
        Command::Ping => handlers::ping::handle(principal).map(Payload::Ping),
        Command::CreateDiagram { .. }
        | Command::UpdateDiagram { .. }
        | Command::ListDiagrams
        | Command::WatchDiagram { .. } => Err(Error::Internal(
            "diagram commands require Kernel::execute / Kernel::subscribe".into(),
        )),
    }
}
