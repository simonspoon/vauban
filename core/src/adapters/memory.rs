//! In-memory adapters. Safe for tests and also usable in production
//! when no cross-process delivery is required.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use vauban_contract::diagram::{
    DiagramError, DiagramEvent, DiagramId, DiagramSummary,
};

use crate::ports::{Clock, DiagramRecord, DiagramStore, EventBus, IdGen};

// ---------- store ----------

/// In-memory [`DiagramStore`] implementation.
pub struct InMemoryDiagramStore {
    inner: Mutex<HashMap<String, DiagramRecord>>,
    inject_error: Mutex<Option<DiagramError>>,
}

impl InMemoryDiagramStore {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
            inject_error: Mutex::new(None),
        }
    }

    /// Test helper — every call returns this error until cleared.
    pub fn inject_error(&self, err: DiagramError) {
        *self.inject_error.lock().expect("lock") = Some(err);
    }

    fn injected(&self) -> Option<DiagramError> {
        self.inject_error.lock().expect("lock").clone()
    }
}

impl Default for InMemoryDiagramStore {
    fn default() -> Self {
        Self::new()
    }
}

impl DiagramStore for InMemoryDiagramStore {
    fn create(&self, rec: &DiagramRecord) -> Result<(), DiagramError> {
        if let Some(e) = self.injected() {
            return Err(e);
        }
        let mut g = self
            .inner
            .lock()
            .map_err(|_| DiagramError::StoreError("poisoned lock".into()))?;
        if g.contains_key(rec.id.as_str()) {
            return Err(DiagramError::StoreError(format!(
                "duplicate id: {}",
                rec.id
            )));
        }
        g.insert(rec.id.as_str().to_string(), rec.clone());
        Ok(())
    }

    fn update(&self, rec: &DiagramRecord) -> Result<(), DiagramError> {
        if let Some(e) = self.injected() {
            return Err(e);
        }
        let mut g = self
            .inner
            .lock()
            .map_err(|_| DiagramError::StoreError("poisoned lock".into()))?;
        if !g.contains_key(rec.id.as_str()) {
            return Err(DiagramError::NotFound(rec.id.clone()));
        }
        g.insert(rec.id.as_str().to_string(), rec.clone());
        Ok(())
    }

    fn get(&self, id: &DiagramId) -> Result<DiagramRecord, DiagramError> {
        if let Some(e) = self.injected() {
            return Err(e);
        }
        let g = self
            .inner
            .lock()
            .map_err(|_| DiagramError::StoreError("poisoned lock".into()))?;
        g.get(id.as_str())
            .cloned()
            .ok_or_else(|| DiagramError::NotFound(id.clone()))
    }

    fn exists(&self, id: &DiagramId) -> Result<bool, DiagramError> {
        if let Some(e) = self.injected() {
            return Err(e);
        }
        let g = self
            .inner
            .lock()
            .map_err(|_| DiagramError::StoreError("poisoned lock".into()))?;
        Ok(g.contains_key(id.as_str()))
    }

    fn list(&self) -> Result<Vec<DiagramSummary>, DiagramError> {
        if let Some(e) = self.injected() {
            return Err(e);
        }
        let g = self
            .inner
            .lock()
            .map_err(|_| DiagramError::StoreError("poisoned lock".into()))?;
        Ok(g.values().map(DiagramRecord::summary).collect())
    }
}

// ---------- bus ----------

struct Subscriber {
    filter: Option<DiagramId>,
    sender: mpsc::Sender<DiagramEvent>,
}

/// In-memory [`EventBus`]. Fan-out to all subscribers. Dropped senders
/// are purged lazily on next publish.
pub struct InMemoryEventBus {
    subs: Mutex<Vec<Subscriber>>,
}

impl InMemoryEventBus {
    pub fn new() -> Self {
        Self {
            subs: Mutex::new(Vec::new()),
        }
    }
}

impl Default for InMemoryEventBus {
    fn default() -> Self {
        Self::new()
    }
}

fn event_id(ev: &DiagramEvent) -> &DiagramId {
    match ev {
        DiagramEvent::Created { id, .. } | DiagramEvent::Updated { id, .. } => id,
    }
}

impl EventBus for InMemoryEventBus {
    fn publish(&self, event: DiagramEvent) {
        let mut g = match self.subs.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let target = event_id(&event).clone();
        g.retain(|s| {
            let matches = match &s.filter {
                None => true,
                Some(want) => want == &target,
            };
            if !matches {
                return true;
            }
            s.sender.send(event.clone()).is_ok()
        });
    }

    fn subscribe(&self, filter: Option<DiagramId>) -> mpsc::Receiver<DiagramEvent> {
        let (tx, rx) = mpsc::channel();
        if let Ok(mut g) = self.subs.lock() {
            g.push(Subscriber { filter, sender: tx });
        }
        rx
    }
}

// ---------- clock ----------

/// Fixed-time [`Clock`]. Returns the same instant until `advance`.
pub struct FixedClock {
    now: Mutex<SystemTime>,
}

impl FixedClock {
    pub fn new(at: SystemTime) -> Self {
        Self {
            now: Mutex::new(at),
        }
    }
    pub fn epoch() -> Self {
        Self::new(UNIX_EPOCH)
    }
    pub fn from_millis(ms: u64) -> Self {
        Self::new(UNIX_EPOCH + Duration::from_millis(ms))
    }
    pub fn advance(&self, by: Duration) {
        if let Ok(mut g) = self.now.lock() {
            *g += by;
        }
    }
}

impl Clock for FixedClock {
    fn now(&self) -> SystemTime {
        *self.now.lock().expect("lock")
    }
}

// ---------- id gen ----------

/// Sequential [`IdGen`] — produces "diag00000001", "diag00000002", ...
/// Deterministic for tests.
pub struct SeqIdGen {
    counter: AtomicU64,
    prefix: &'static str,
}

impl SeqIdGen {
    pub fn new() -> Self {
        Self {
            counter: AtomicU64::new(0),
            prefix: "diag",
        }
    }
}

impl Default for SeqIdGen {
    fn default() -> Self {
        Self::new()
    }
}

impl IdGen for SeqIdGen {
    fn next_id(&self) -> DiagramId {
        let n = self.counter.fetch_add(1, Ordering::SeqCst) + 1;
        DiagramId(format!("{}{:08}", self.prefix, n))
    }
}
