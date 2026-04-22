//! Contract crate. Pure types. No logic. No io.
//!
//! This is the Orokin contract. Command, Result, Error variants live here.
//! Core implements handlers. Skins consume these types.

pub mod command;
pub mod diagram;
pub mod error;
pub mod result;

pub use command::Command;
pub use error::Error;
pub use result::{CommandResult, Principal};
