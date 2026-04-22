//! Kernel — bundle of ports. Skins build one and call it.
//!
//! Construction: use [`Kernel::builder`]. All four ports are required.
//!
//! ```
//! use std::sync::Arc;
//! use vauban_core::adapters::memory::{
//!     FixedClock, InMemoryDiagramStore, InMemoryEventBus, SeqIdGen,
//! };
//! use vauban_core::Kernel;
//!
//! let kernel = Kernel::builder()
//!     .store(Arc::new(InMemoryDiagramStore::new()))
//!     .bus(Arc::new(InMemoryEventBus::new()))
//!     .clock(Arc::new(FixedClock::epoch()))
//!     .id_gen(Arc::new(SeqIdGen::new()))
//!     .build()
//!     .expect("all ports supplied");
//! let _ = kernel;
//! ```

use std::sync::mpsc;
use std::sync::Arc;

use vauban_contract::diagram::{DiagramEvent, DiagramId};
use vauban_contract::{Command, Error, Principal};

use crate::handlers;
use crate::ports::{Clock, DiagramStore, EventBus, IdGen};
use crate::Payload;

/// Ports in one place. Clone is cheap (Arc bumps).
#[derive(Clone)]
pub struct Kernel {
    pub store: Arc<dyn DiagramStore>,
    pub bus: Arc<dyn EventBus>,
    pub clock: Arc<dyn Clock>,
    pub id_gen: Arc<dyn IdGen>,
}

impl Kernel {
    pub fn builder() -> KernelBuilder {
        KernelBuilder::default()
    }

    /// Dispatch a Command that fits the request/response shape.
    /// `Command::WatchDiagram` is rejected here — route via
    /// [`Kernel::subscribe`] instead.
    pub fn execute(&self, cmd: Command, principal: Principal) -> Result<Payload, Error> {
        match cmd {
            Command::Ping => handlers::ping::handle(principal).map(Payload::Ping),
            Command::CreateDiagram { source, title } => {
                handlers::diagram::create(self, principal, source, title)
                    .map(Payload::DiagramCreated)
            }
            Command::UpdateDiagram { id, source, title } => {
                handlers::diagram::update(self, principal, id, source, title)
                    .map(Payload::DiagramUpdated)
            }
            Command::ListDiagrams => {
                handlers::diagram::list(self, principal).map(Payload::DiagramList)
            }
            Command::WatchDiagram { .. } => Err(Error::InvalidInput(
                "WatchDiagram is a subscribe shape; use Kernel::subscribe".into(),
            )),
        }
    }

    /// Subscribe to diagram events. `filter = Some(id)` only delivers
    /// events for that diagram. `filter = None` delivers all events.
    pub fn subscribe(
        &self,
        filter: Option<DiagramId>,
        principal: Principal,
    ) -> Result<mpsc::Receiver<DiagramEvent>, Error> {
        handlers::diagram::watch(self, principal, filter)
    }
}

/// Builder for [`Kernel`]. Fails if any port is missing.
#[derive(Default)]
pub struct KernelBuilder {
    store: Option<Arc<dyn DiagramStore>>,
    bus: Option<Arc<dyn EventBus>>,
    clock: Option<Arc<dyn Clock>>,
    id_gen: Option<Arc<dyn IdGen>>,
}

impl KernelBuilder {
    pub fn store(mut self, s: Arc<dyn DiagramStore>) -> Self {
        self.store = Some(s);
        self
    }
    pub fn bus(mut self, b: Arc<dyn EventBus>) -> Self {
        self.bus = Some(b);
        self
    }
    pub fn clock(mut self, c: Arc<dyn Clock>) -> Self {
        self.clock = Some(c);
        self
    }
    pub fn id_gen(mut self, g: Arc<dyn IdGen>) -> Self {
        self.id_gen = Some(g);
        self
    }
    pub fn build(self) -> Result<Kernel, &'static str> {
        Ok(Kernel {
            store: self.store.ok_or("store port missing")?,
            bus: self.bus.ok_or("bus port missing")?,
            clock: self.clock.ok_or("clock port missing")?,
            id_gen: self.id_gen.ok_or("id_gen port missing")?,
        })
    }
}
