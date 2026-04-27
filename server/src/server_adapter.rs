//! `Server` port adapter for the running viewer process.
//!
//! Production wiring: the binary binds its TCP listener once at startup,
//! then constructs [`SelfBoundServer`] with the resulting URL. Each call
//! to [`Server::bind`] returns that URL — the running listener is never
//! rebound from inside a request handler.
//!
//! Records the most-recent `(canvas_path, port)` pair so tests / future
//! observability can read it back. `port` from the request is honoured
//! by the port trait but ignored by the listener (already bound).

use std::sync::Mutex;

use vauban_contract::canvas::CanvasError;
use vauban_core::ports::Server;

/// Reports the URL of the already-bound viewer process.
pub struct SelfBoundServer {
    url: String,
    last: Mutex<Option<(Option<String>, Option<u16>)>>,
}

impl SelfBoundServer {
    pub fn new<S: Into<String>>(url: S) -> Self {
        Self {
            url: url.into(),
            last: Mutex::new(None),
        }
    }

    /// Most-recent `(canvas_path, port)` recorded by [`bind`]. Test hook.
    pub fn last(&self) -> Option<(Option<String>, Option<u16>)> {
        self.last.lock().expect("lock").clone()
    }
}

impl Server for SelfBoundServer {
    fn bind(&self, canvas_path: Option<&str>, port: Option<u16>) -> Result<String, CanvasError> {
        *self.last.lock().expect("lock") = Some((canvas_path.map(str::to_string), port));
        Ok(self.url.clone())
    }
}
