//! Contract crate. Pure types. No logic. No io.
//!
//! This is the Orokin contract. Command, Result, Error variants live here.
//! Core implements handlers. Skins consume these types.

pub mod command;
pub mod result;
pub mod error;

pub use command::Command;
pub use result::{CommandResult, Principal};
pub use error::Error;
