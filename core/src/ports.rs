//! Port traits. Side effects live behind these.
//!
//! Rules:
//!   - Add a port when core needs a side effect without one.
//!   - Never add side effects outside a port.
//!   - Default adapters live in [`crate::adapters`].
//!
//! Ports for the diagram-live-view feature:
//!   - [`Clock`]        — timestamps
//!   - [`IdGen`]        — new diagram ids
//!   - [`DiagramStore`] — persist diagram documents
//!   - [`EventBus`]     — publish + subscribe to diagram events

use std::sync::mpsc;
use std::time::SystemTime;

use vauban_contract::diagram::{
    DiagramError, DiagramEvent, DiagramId, DiagramSummary, Timestamp,
};

/// Clock port. Returns current wall time. Default impl in
/// [`crate::adapters::system::SystemClock`].
pub trait Clock: Send + Sync {
    /// Current wall-clock time.
    fn now(&self) -> SystemTime;

    /// Convenience — current time as a contract [`Timestamp`] (epoch ms).
    /// Default implementation derives from [`Clock::now`].
    fn timestamp(&self) -> Timestamp {
        let ms = self
            .now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        Timestamp(ms)
    }
}

/// Id generator port. Produces opaque, collision-avoiding ids.
///
/// Default impl [`crate::adapters::system::Base36IdGen`] yields an
/// 8-character base36 slug seeded from clock + atomic counter.
pub trait IdGen: Send + Sync {
    fn next_id(&self) -> DiagramId;
}

/// One stored diagram record. Contract types reassembled inside core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagramRecord {
    pub id: DiagramId,
    pub title: Option<String>,
    pub source: String,
    pub version: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl DiagramRecord {
    pub fn summary(&self) -> DiagramSummary {
        DiagramSummary {
            id: self.id.clone(),
            title: self.title.clone(),
            version: self.version,
            updated_at: self.updated_at,
        }
    }
}

/// Diagram persistence port. Backed by fs in production
/// ([`crate::adapters::fs_store::FsDiagramStore`]) or memory in tests
/// ([`crate::adapters::memory::InMemoryDiagramStore`]).
pub trait DiagramStore: Send + Sync {
    /// Persist a new record. Id must not already exist.
    fn create(&self, rec: &DiagramRecord) -> Result<(), DiagramError>;

    /// Overwrite an existing record. Id must exist.
    fn update(&self, rec: &DiagramRecord) -> Result<(), DiagramError>;

    /// Read one record. `DiagramError::NotFound` if unknown id.
    fn get(&self, id: &DiagramId) -> Result<DiagramRecord, DiagramError>;

    /// Cheap existence check. `Ok(false)` when absent (not `NotFound`).
    fn exists(&self, id: &DiagramId) -> Result<bool, DiagramError>;

    /// Every record as a summary. Order is unspecified.
    fn list(&self) -> Result<Vec<DiagramSummary>, DiagramError>;
}

/// Event-distribution port. In-process `publish` + `subscribe`.
///
/// Cross-process delivery relies on the store's fs-watcher adapter —
/// the watcher observes store writes and emits reconstructed events to
/// its local subscribers. In-memory adapters publish directly.
pub trait EventBus: Send + Sync {
    /// Notify all current subscribers. Non-blocking.
    fn publish(&self, event: DiagramEvent);

    /// Subscribe to events. `filter = Some(id)` only forwards events
    /// whose diagram id matches. `None` streams all events.
    fn subscribe(&self, filter: Option<DiagramId>) -> mpsc::Receiver<DiagramEvent>;
}
