//! Core crate. Orokin handlers live here.
//!
//! Public surface:
//!   - [`Kernel`] — owns port bundle. Call [`Kernel::execute`] for
//!     Command / Result shape, [`Kernel::subscribe`] for `WatchCanvas`.
//!   - [`execute`] — convenience for Ping-only callers / legacy path.
//!     Skins should construct a [`Kernel`] instead.
//!
//! Every Command routes through a handler. Side effects go through ports
//! defined in [`ports`]. Default adapters live in [`adapters`].
//!
//! Provisional contract pin (vauban-contract): SHA
//! `6c069cad4c75882ee75d2cfa4c64edfedfff89e8`. Workspace path dep on
//! the same branch keeps the source coherent; SHA pin is recorded here
//! for FREEZE.

pub mod adapters;
pub mod handlers;
pub mod kernel;
pub mod ports;

pub use kernel::Kernel;

use vauban_contract::canvas::{AnnotationCreated, ApplyOk, CanvasState, EmitOutcome, ServeStarted};
use vauban_contract::result::PingResult;
use vauban_contract::{Command, Error, Principal};

/// Tagged payload union of every Result type. Grows with Commands.
///
/// `WatchCanvas` has no `Payload` variant — it is a subscribe shape and
/// flows through [`Kernel::subscribe`], not [`Kernel::execute`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Payload {
    Ping(PingResult),
    CanvasState(CanvasState),
    EmitOutcome(EmitOutcome),
    AnnotationCreated(AnnotationCreated),
    ServeStarted(ServeStarted),
    ApplyOk(ApplyOk),
}

/// Legacy dispatch. Only `Ping` is handled here — every other Command
/// requires a [`Kernel`] with wired ports. Kept so the Ping placeholder
/// still works without forcing every caller to build a Kernel.
pub fn execute(cmd: Command, principal: Principal) -> Result<Payload, Error> {
    match cmd {
        Command::Ping => handlers::ping::handle(principal).map(Payload::Ping),
        Command::GetCanvas { .. }
        | Command::EmitCanvas { .. }
        | Command::Annotate { .. }
        | Command::ServeCanvas { .. }
        | Command::WatchCanvas { .. }
        | Command::ApplyUserEdit { .. }
        | Command::PinItem { .. } => Err(Error::Internal(
            "canvas commands require Kernel::execute / Kernel::subscribe".into(),
        )),
    }
}
