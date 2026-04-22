//! Port adapters. In-memory for tests + ergonomic wiring. Fs-backed
//! for production (cross-process delivery via fs-watcher).

pub mod fs_bus;
pub mod fs_store;
pub mod memory;
pub mod system;
