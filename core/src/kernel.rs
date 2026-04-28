//! Kernel — bundle of ports. Skins build one and call it.
//!
//! Construction: use [`Kernel::builder`]. All four ports are required.
//!
//! ```
//! use std::sync::Arc;
//! use vauban_core::adapters::memory::{
//!     InMemoryCanvasStore, InMemoryEventBus, NoopServer, SeqIdGen,
//! };
//! use vauban_core::Kernel;
//!
//! let kernel = Kernel::builder()
//!     .store(Arc::new(InMemoryCanvasStore::new()))
//!     .bus(Arc::new(InMemoryEventBus::new()))
//!     .id_gen(Arc::new(SeqIdGen::new()))
//!     .server(Arc::new(NoopServer::new("http://127.0.0.1:0")))
//!     .build()
//!     .expect("all ports supplied");
//! let _ = kernel;
//! ```

use std::sync::mpsc;
use std::sync::Arc;

use vauban_contract::canvas::WatchEvent;
use vauban_contract::{Command, Error, Principal};

use crate::handlers;
use crate::ports::{CanvasStore, EventBus, IdGen, Server};
use crate::Payload;

/// Ports in one place. Clone is cheap (Arc bumps).
#[derive(Clone)]
pub struct Kernel {
    pub store: Arc<dyn CanvasStore>,
    pub bus: Arc<dyn EventBus>,
    pub id_gen: Arc<dyn IdGen>,
    pub server: Arc<dyn Server>,
}

impl Kernel {
    pub fn builder() -> KernelBuilder {
        KernelBuilder::default()
    }

    /// Dispatch a Command that fits the request/response shape.
    /// `Command::WatchCanvas` is rejected here — route via
    /// [`Kernel::subscribe`] instead.
    pub fn execute(&self, cmd: Command, principal: Principal) -> Result<Payload, Error> {
        match cmd {
            Command::Ping => handlers::ping::handle(principal).map(Payload::Ping),
            Command::GetCanvas { canvas_path } => {
                handlers::canvas::get(self, principal, canvas_path).map(Payload::CanvasState)
            }
            Command::EmitCanvas {
                canvas_path,
                snapshot,
            } => handlers::canvas::emit(self, principal, canvas_path, snapshot)
                .map(Payload::EmitOutcome),
            Command::Annotate {
                canvas_path,
                target_id,
                text,
                anchor,
            } => handlers::canvas::annotate(self, principal, canvas_path, target_id, text, anchor)
                .map(Payload::AnnotationCreated),
            Command::ServeCanvas { canvas_path, port } => {
                handlers::canvas::serve(self, principal, canvas_path, port)
                    .map(Payload::ServeStarted)
            }
            Command::ApplyUserEdit { canvas_path, edit } => {
                handlers::canvas::apply(self, principal, canvas_path, edit).map(Payload::ApplyOk)
            }
            Command::PinItem {
                canvas_path,
                item_id,
                x,
                y,
            } => handlers::canvas::pin(self, principal, canvas_path, item_id, x, y)
                .map(Payload::ApplyOk),
            Command::WatchCanvas { .. } => Err(Error::InvalidInput(
                "WatchCanvas is a subscribe shape; use Kernel::subscribe".into(),
            )),
        }
    }

    /// Subscribe to canvas events for `path`. First event delivered is
    /// `WatchEvent::Snapshot`; subsequent events come from the bus.
    pub fn subscribe(
        &self,
        path: String,
        principal: Principal,
    ) -> Result<mpsc::Receiver<WatchEvent>, Error> {
        handlers::canvas::watch(self, principal, path)
    }
}

/// Builder for [`Kernel`]. Fails if any port is missing.
#[derive(Default)]
pub struct KernelBuilder {
    store: Option<Arc<dyn CanvasStore>>,
    bus: Option<Arc<dyn EventBus>>,
    id_gen: Option<Arc<dyn IdGen>>,
    server: Option<Arc<dyn Server>>,
}

impl KernelBuilder {
    pub fn store(mut self, s: Arc<dyn CanvasStore>) -> Self {
        self.store = Some(s);
        self
    }
    pub fn bus(mut self, b: Arc<dyn EventBus>) -> Self {
        self.bus = Some(b);
        self
    }
    pub fn id_gen(mut self, g: Arc<dyn IdGen>) -> Self {
        self.id_gen = Some(g);
        self
    }
    pub fn server(mut self, srv: Arc<dyn Server>) -> Self {
        self.server = Some(srv);
        self
    }
    pub fn build(self) -> Result<Kernel, &'static str> {
        Ok(Kernel {
            store: self.store.ok_or("store port missing")?,
            bus: self.bus.ok_or("bus port missing")?,
            id_gen: self.id_gen.ok_or("id_gen port missing")?,
            server: self.server.ok_or("server port missing")?,
        })
    }
}
