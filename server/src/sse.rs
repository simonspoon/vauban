//! Bridge the kernel's blocking `std::sync::mpsc::Receiver<WatchEvent>`
//! to an async stream for axum SSE.
//!
//! Strategy: subscribe via `Kernel::subscribe`, spawn a blocking task that
//! reads from the std mpsc receiver and forwards into a `tokio::sync::mpsc`
//! channel. Wrap the tokio receiver as a `Stream` via `ReceiverStream`.
//!
//! `WatchCanvas` requires a path. Snapshot lands first; bus events follow.

use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

use vauban_contract::canvas::WatchEvent;
use vauban_contract::Error;
use vauban_core::Kernel;

use crate::principal;

/// Open a subscription on `path` and return a stream of canvas events.
///
/// On client disconnect the tokio receiver drops; the forwarder detects
/// `send` failure and exits. The std mpsc receiver then drops with it.
pub fn sse_stream(kernel: Kernel, path: String) -> Result<ReceiverStream<WatchEvent>, Error> {
    let rx = kernel.subscribe(path, principal::anonymous())?;

    let (tx, tok_rx) = mpsc::channel::<WatchEvent>(64);

    tokio::task::spawn_blocking(move || {
        while let Ok(event) = rx.recv() {
            // blocking_send from a spawn_blocking thread is safe and
            // applies backpressure. If the client disconnected, send
            // fails and we exit the loop.
            if tx.blocking_send(event).is_err() {
                break;
            }
        }
    });

    Ok(ReceiverStream::new(tok_rx))
}
