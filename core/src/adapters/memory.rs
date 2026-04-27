//! In-memory adapters. Safe for tests and also usable in production
//! when no cross-process delivery is required.
//!
//! Provides the four canvas-pivot ports:
//!   * [`InMemoryCanvasStore`] — keyed by canvas path; `None` is the
//!     scratch slot.
//!   * [`InMemoryEventBus`]    — fan-out per canvas path.
//!   * [`SeqIdGen`]            — deterministic `ann-NNNN` ids.
//!   * [`NoopServer`]          — returns a fixed url.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Mutex};

use vauban_contract::canvas::{
    CanvasError, CanvasFile, ItemId, LayoutSidecar, OwnerMap, Touched, WatchEvent,
    CANVAS_SCHEMA_VERSION,
};

use crate::ports::{CanvasStore, EventBus, IdGen, Server};

// ---------- store ----------

const SCRATCH_KEY: &str = "\0scratch";

/// In-memory [`CanvasStore`] implementation.
pub struct InMemoryCanvasStore {
    files: Mutex<HashMap<String, CanvasFile>>,
    layouts: Mutex<HashMap<String, LayoutSidecar>>,
    inject_error: Mutex<Option<CanvasError>>,
}

impl InMemoryCanvasStore {
    pub fn new() -> Self {
        Self {
            files: Mutex::new(HashMap::new()),
            layouts: Mutex::new(HashMap::new()),
            inject_error: Mutex::new(None),
        }
    }

    /// Test helper — every call returns this error until cleared.
    pub fn inject_error(&self, err: CanvasError) {
        *self.inject_error.lock().expect("lock") = Some(err);
    }

    /// Test helper — clear any previously injected error.
    pub fn clear_error(&self) {
        *self.inject_error.lock().expect("lock") = None;
    }

    /// Test helper — preload the store with a canvas file.
    pub fn preload(&self, path: Option<&str>, file: CanvasFile, layout: LayoutSidecar) {
        let key = key_of(path);
        self.files.lock().expect("lock").insert(key.clone(), file);
        self.layouts.lock().expect("lock").insert(key, layout);
    }

    fn injected(&self) -> Option<CanvasError> {
        self.inject_error.lock().expect("lock").clone()
    }
}

fn key_of(path: Option<&str>) -> String {
    match path {
        Some(p) => p.to_string(),
        None => SCRATCH_KEY.to_string(),
    }
}

impl Default for InMemoryCanvasStore {
    fn default() -> Self {
        Self::new()
    }
}

impl CanvasStore for InMemoryCanvasStore {
    fn read(&self, path: Option<&str>) -> Result<CanvasFile, CanvasError> {
        if let Some(e) = self.injected() {
            return Err(e);
        }
        let g = self.files.lock().map_err(poisoned)?;
        let key = key_of(path);
        g.get(&key)
            .cloned()
            .ok_or_else(|| CanvasError::NotFound(human_path(path)))
    }

    fn read_layout(&self, path: Option<&str>) -> Result<LayoutSidecar, CanvasError> {
        if let Some(e) = self.injected() {
            return Err(e);
        }
        let g = self.layouts.lock().map_err(poisoned)?;
        let key = key_of(path);
        match g.get(&key).cloned() {
            Some(l) => Ok(l),
            None => Err(CanvasError::NotFound(human_path(path))),
        }
    }

    fn write(
        &self,
        path: Option<&str>,
        file: &CanvasFile,
        layout: &LayoutSidecar,
    ) -> Result<(), CanvasError> {
        if let Some(e) = self.injected() {
            return Err(e);
        }
        let key = key_of(path);
        self.files
            .lock()
            .map_err(poisoned)?
            .insert(key.clone(), file.clone());
        self.layouts
            .lock()
            .map_err(poisoned)?
            .insert(key, layout.clone());
        Ok(())
    }

    fn exists(&self, path: Option<&str>) -> bool {
        let key = key_of(path);
        self.files
            .lock()
            .map(|g| g.contains_key(&key))
            .unwrap_or(false)
    }
}

fn human_path(path: Option<&str>) -> String {
    match path {
        Some(p) => p.to_string(),
        None => "<scratch>".to_string(),
    }
}

fn poisoned<T>(_e: T) -> CanvasError {
    CanvasError::Io("poisoned lock".into())
}

// ---------- bus ----------

struct Subscriber {
    path: String,
    sender: mpsc::Sender<WatchEvent>,
}

/// In-memory [`EventBus`]. Fan-out per path. Dropped subscribers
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

impl EventBus for InMemoryEventBus {
    fn publish(&self, path: &str, event: WatchEvent) {
        let mut g = match self.subs.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        g.retain(|s| {
            if s.path != path {
                return true;
            }
            s.sender.send(event.clone()).is_ok()
        });
    }

    fn subscribe(&self, path: String) -> mpsc::Receiver<WatchEvent> {
        let (tx, rx) = mpsc::channel();
        if let Ok(mut g) = self.subs.lock() {
            g.push(Subscriber { path, sender: tx });
        }
        rx
    }
}

// ---------- id gen ----------

/// Sequential [`IdGen`] — yields `ann-00000001`, `ann-00000002`, …
/// Deterministic for tests.
pub struct SeqIdGen {
    counter: AtomicU64,
    prefix: &'static str,
}

impl SeqIdGen {
    pub fn new() -> Self {
        Self {
            counter: AtomicU64::new(0),
            prefix: "ann-",
        }
    }
}

impl Default for SeqIdGen {
    fn default() -> Self {
        Self::new()
    }
}

impl IdGen for SeqIdGen {
    fn next_id(&self) -> ItemId {
        let n = self.counter.fetch_add(1, Ordering::SeqCst) + 1;
        format!("{}{:08}", self.prefix, n)
    }
}

// ---------- server ----------

/// No-op [`Server`]. Records the most recent bind and returns a fixed
/// url. Useful in tests; production replaces this with the server skin.
pub struct NoopServer {
    url: String,
    last: Mutex<Option<(Option<String>, Option<u16>)>>,
    inject_error: Mutex<Option<CanvasError>>,
}

impl NoopServer {
    pub fn new<S: Into<String>>(url: S) -> Self {
        Self {
            url: url.into(),
            last: Mutex::new(None),
            inject_error: Mutex::new(None),
        }
    }

    pub fn last(&self) -> Option<(Option<String>, Option<u16>)> {
        self.last.lock().expect("lock").clone()
    }

    pub fn inject_error(&self, err: CanvasError) {
        *self.inject_error.lock().expect("lock") = Some(err);
    }
}

impl Server for NoopServer {
    fn bind(&self, canvas_path: Option<&str>, port: Option<u16>) -> Result<String, CanvasError> {
        if let Some(e) = self.inject_error.lock().expect("lock").clone() {
            return Err(e);
        }
        *self.last.lock().expect("lock") = Some((canvas_path.map(str::to_string), port));
        Ok(self.url.clone())
    }
}

// ---------- helpers for callers ----------

/// Convenience — empty default canvas + empty default layout. Used by
/// tests to seed a known-empty state.
pub fn empty_state() -> (CanvasFile, LayoutSidecar) {
    (
        CanvasFile {
            schema_version: CANVAS_SCHEMA_VERSION,
            owner_map: OwnerMap::new(),
            items: Vec::new(),
        },
        LayoutSidecar {
            schema_version: CANVAS_SCHEMA_VERSION,
            pins: HashMap::new(),
            view: Default::default(),
            touch_flags: Touched::new(),
        },
    )
}
