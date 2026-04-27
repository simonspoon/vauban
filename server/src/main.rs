//! `vauban-server` binary. Parses args, builds Kernel, binds TCP, serves
//! the Orokin server skin router.
//!
//! Transport only. No business logic in this file.

use std::net::{IpAddr, SocketAddr};
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use vauban_core::adapters::fs::FsCanvasStore;
use vauban_core::adapters::memory::InMemoryEventBus;
use vauban_core::adapters::system::Base36IdGen;
use vauban_core::Kernel;

use vauban_server::server_adapter::SelfBoundServer;
use vauban_server::{build_router, AppState};

/// vauban-server — bidirectional thinking canvas (http + SSE).
#[derive(Parser, Debug)]
#[command(name = "vauban-server", version, about)]
struct Args {
    /// TCP port to bind. SPEC: viewer binds 127.0.0.1 only.
    #[arg(long, default_value_t = 8080)]
    port: u16,

    /// Bind address. Default localhost-only per SPEC.
    #[arg(long, default_value = "127.0.0.1")]
    host: IpAddr,
}

#[tokio::main]
async fn main() -> ExitCode {
    let args = Args::parse();
    match run(args).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(1)
        }
    }
}

async fn run(args: Args) -> anyhow::Result<()> {
    let addr = SocketAddr::new(args.host, args.port);

    // Bind first so ServeCanvas can report the real URL via the
    // SelfBoundServer adapter.
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            anyhow::bail!("port {} in use", args.port);
        }
        Err(e) => return Err(e.into()),
    };
    let bound = listener.local_addr().unwrap_or(addr);
    let url = format!("http://{}", bound);

    let kernel = build_kernel(&url)?;
    let router = build_router(AppState::new(kernel));

    eprintln!("serving {}", url);
    axum::serve(listener, router).await?;
    Ok(())
}

fn build_kernel(self_url: &str) -> anyhow::Result<Kernel> {
    Kernel::builder()
        .store(Arc::new(FsCanvasStore::new()))
        .bus(Arc::new(InMemoryEventBus::new()))
        .id_gen(Arc::new(Base36IdGen::new()))
        .server(Arc::new(SelfBoundServer::new(self_url)))
        .build()
        .map_err(|e| anyhow::anyhow!("kernel build: {e}"))
}
