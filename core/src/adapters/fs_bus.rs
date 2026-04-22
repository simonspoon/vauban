//! Filesystem-watcher-backed [`EventBus`].
//!
//! Cross-process delivery: when any process writes to the diagram
//! store, the `notify` watcher on this process fires, we re-read the
//! changed file via an associated [`FsDiagramStore`], and emit a
//! `DiagramEvent` to each subscriber whose filter matches.
//!
//! In-process `publish` calls are also forwarded — handlers in the
//! same process do not need to wait for the fs event round-trip.
//!
//! Constructing the watcher is fallible (notify may fail to attach).
//! On failure, publish is still local-only; skin layer decides whether
//! that is acceptable or should be surfaced.

use std::path::Path;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use vauban_contract::diagram::{DiagramEvent, DiagramId};

use crate::adapters::fs_store::FsDiagramStore;
use crate::ports::{DiagramStore, EventBus};

struct Subscriber {
    filter: Option<DiagramId>,
    sender: mpsc::Sender<DiagramEvent>,
}

/// Shared subscriber table. Cloneable across threads via Arc.
#[derive(Default)]
struct SubTable {
    subs: Mutex<Vec<Subscriber>>,
}

impl SubTable {
    fn push(&self, s: Subscriber) {
        if let Ok(mut g) = self.subs.lock() {
            g.push(s);
        }
    }

    fn fanout(&self, event: DiagramEvent) {
        let mut g = match self.subs.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let target = match &event {
            DiagramEvent::Created { id, .. } | DiagramEvent::Updated { id, .. } => id.clone(),
        };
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
}

pub struct FsWatcherBus {
    subs: Arc<SubTable>,
    // Watcher kept alive for the lifetime of the bus.
    _watcher: Option<RecommendedWatcher>,
}

impl FsWatcherBus {
    /// Watch `root` for diagram changes. Re-reads changed files via
    /// [`FsDiagramStore`] rooted at the same path to emit
    /// `DiagramEvent::Created` or `DiagramEvent::Updated`.
    ///
    /// Returns `Err` if the platform watcher could not be set up.
    pub fn new<P: AsRef<Path>>(root: P) -> Result<Self, String> {
        let root = root.as_ref().to_path_buf();
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;

        let subs = Arc::new(SubTable::default());
        let (tx, rx) = mpsc::channel::<notify::Result<Event>>();

        let mut watcher = RecommendedWatcher::new(tx, Config::default())
            .map_err(|e| e.to_string())?;
        watcher
            .watch(&root, RecursiveMode::NonRecursive)
            .map_err(|e| e.to_string())?;

        let subs_bg = Arc::clone(&subs);
        let root_bg = root.clone();
        thread::spawn(move || {
            let store = FsDiagramStore::new(&root_bg);
            while let Ok(res) = rx.recv() {
                let Ok(event) = res else { continue };
                if !is_write_like(&event.kind) {
                    continue;
                }
                for p in event.paths {
                    if let Some(id) = diagram_id_from_path(&p) {
                        if let Ok(rec) = store.get(&id) {
                            let diag = if rec.version == 1 {
                                DiagramEvent::Created {
                                    id: rec.id.clone(),
                                    source: rec.source.clone(),
                                    title: rec.title.clone(),
                                    version: rec.version,
                                    at: rec.updated_at,
                                }
                            } else {
                                DiagramEvent::Updated {
                                    id: rec.id.clone(),
                                    source: rec.source.clone(),
                                    title: rec.title.clone(),
                                    version: rec.version,
                                    at: rec.updated_at,
                                }
                            };
                            subs_bg.fanout(diag);
                        }
                    }
                }
            }
        });

        Ok(Self {
            subs,
            _watcher: Some(watcher),
        })
    }

    /// Build a bus without an active watcher. `publish` still works
    /// (in-process only). Useful when fs watching is unavailable.
    pub fn in_process_only() -> Self {
        Self {
            subs: Arc::new(SubTable::default()),
            _watcher: None,
        }
    }
}

impl EventBus for FsWatcherBus {
    fn publish(&self, event: DiagramEvent) {
        self.subs.fanout(event);
    }

    fn subscribe(&self, filter: Option<DiagramId>) -> mpsc::Receiver<DiagramEvent> {
        let (tx, rx) = mpsc::channel();
        self.subs.push(Subscriber { filter, sender: tx });
        rx
    }
}

fn is_write_like(k: &EventKind) -> bool {
    matches!(
        k,
        EventKind::Create(_) | EventKind::Modify(_) | EventKind::Any
    )
}

fn diagram_id_from_path(p: &Path) -> Option<DiagramId> {
    if p.extension().and_then(|s| s.to_str()) != Some("mmd") {
        return None;
    }
    let stem = p.file_stem().and_then(|s| s.to_str())?.to_string();
    if stem.is_empty() || stem.starts_with('.') {
        return None;
    }
    Some(DiagramId(stem))
}

// Kept for potential future tuning — currently unused.
#[allow(dead_code)]
fn drain_briefly(rx: &mpsc::Receiver<DiagramEvent>, span: Duration) -> Vec<DiagramEvent> {
    let mut out = Vec::new();
    let deadline = std::time::Instant::now() + span;
    while let Some(remaining) = deadline.checked_duration_since(std::time::Instant::now()) {
        match rx.recv_timeout(remaining) {
            Ok(ev) => out.push(ev),
            Err(_) => break,
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_process_publish_reaches_subscriber() {
        let bus = FsWatcherBus::in_process_only();
        let rx = bus.subscribe(None);
        bus.publish(DiagramEvent::Created {
            id: DiagramId("abc12345".into()),
            source: "graph TD\nA-->B".into(),
            title: None,
            version: 1,
            at: vauban_contract::diagram::Timestamp(0),
        });
        let ev = rx.recv_timeout(Duration::from_millis(500)).unwrap();
        match ev {
            DiagramEvent::Created { id, .. } => assert_eq!(id.as_str(), "abc12345"),
            _ => panic!("wrong event"),
        }
    }

    #[test]
    fn filter_scopes_delivery() {
        let bus = FsWatcherBus::in_process_only();
        let rx = bus.subscribe(Some(DiagramId("wanted00".into())));
        bus.publish(DiagramEvent::Created {
            id: DiagramId("other000".into()),
            source: "graph TD".into(),
            title: None,
            version: 1,
            at: vauban_contract::diagram::Timestamp(0),
        });
        bus.publish(DiagramEvent::Created {
            id: DiagramId("wanted00".into()),
            source: "graph TD".into(),
            title: None,
            version: 1,
            at: vauban_contract::diagram::Timestamp(0),
        });
        let ev = rx.recv_timeout(Duration::from_millis(500)).unwrap();
        let id = match ev {
            DiagramEvent::Created { id, .. } | DiagramEvent::Updated { id, .. } => id,
        };
        assert_eq!(id.as_str(), "wanted00");
        assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
    }
}
