//! Port traits. Side effects live behind these.
//!
//! Rules:
//!   - Add a port when core needs a side effect without one.
//!   - Never add side effects outside a port.
//!   - Default adapters live in [`crate::adapters`].
//!
//! Ports for the canvas-pivot feature:
//!   - [`CanvasStore`] — read / write canvas + layout sidecar
//!   - [`EventBus`]    — publish + subscribe to canvas watch events
//!   - [`IdGen`]       — fresh `ItemId`s for `Annotate`
//!   - [`Server`]      — bind a viewer to a canvas (`ServeCanvas`)

use std::sync::mpsc;

use vauban_contract::canvas::{CanvasError, CanvasFile, ItemId, LayoutSidecar, WatchEvent};

/// Canvas persistence port. Backed by fs in production
/// ([`crate::adapters::fs::FsCanvasStore`]) or memory in tests
/// ([`crate::adapters::memory::InMemoryCanvasStore`]).
///
/// `path = None` selects the scratch slot — in-memory state with no
/// on-disk backing. SPEC: "Scratch mode (no file path) works end-to-end
/// and offers save-as." Save-as is a skin concern; core just keeps the
/// scratch slot live.
pub trait CanvasStore: Send + Sync {
    /// Read the semantic canvas file. Returns
    /// [`CanvasError::NotFound`] if the path was never written.
    fn read(&self, path: Option<&str>) -> Result<CanvasFile, CanvasError>;

    /// Read the layout sidecar. Missing sidecar is non-fatal — adapters
    /// return a default-empty [`LayoutSidecar`] in that case.
    fn read_layout(&self, path: Option<&str>) -> Result<LayoutSidecar, CanvasError>;

    /// Atomic write of canvas + sidecar together. Adapters must write
    /// to a temp file and rename so a partial write never lands on disk.
    fn write(
        &self,
        path: Option<&str>,
        file: &CanvasFile,
        layout: &LayoutSidecar,
    ) -> Result<(), CanvasError>;

    /// Cheap existence check. `false` for unknown path; `true` once the
    /// canvas file has been written. Scratch slot existence is reported
    /// only when called with `None`.
    fn exists(&self, path: Option<&str>) -> bool;
}

/// Reactive event distribution. `WatchCanvas` subscribers receive every
/// `publish` whose path matches the subscription path.
pub trait EventBus: Send + Sync {
    /// Notify subscribers on `path`. Non-blocking. Dropped subscribers
    /// are purged lazily.
    fn publish(&self, path: &str, event: WatchEvent);

    /// Subscribe to events for one canvas path. Returns the receive
    /// half of an mpsc channel; sender is held inside the bus.
    fn subscribe(&self, path: String) -> mpsc::Receiver<WatchEvent>;
}

/// Id generator port. `Annotate` needs a fresh, collision-avoiding
/// [`ItemId`] for the new annotation it creates.
pub trait IdGen: Send + Sync {
    fn next_id(&self) -> ItemId;
}

/// Viewer-bind port. `ServeCanvas` delegates to this; the actual axum
/// server lives in the server skin and supplies its own adapter at
/// wiring time. In-memory adapters used in tests just record the call
/// and return a fixed url.
pub trait Server: Send + Sync {
    fn bind(&self, canvas_path: Option<&str>, port: Option<u16>) -> Result<String, CanvasError>;
}
