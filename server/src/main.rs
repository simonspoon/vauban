//! `vauban-server` binary. Parses args, builds Kernel, binds TCP, serves
//! the Orokin server skin router.
//!
//! Transport only. No business logic in this file.

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use vauban_core::adapters::fs_bus::FsWatcherBus;
use vauban_core::adapters::fs_store::FsDiagramStore;
use vauban_core::adapters::system::{Base36IdGen, SystemClock};
use vauban_core::ports::EventBus;
use vauban_core::Kernel;

use vauban_server::{build_router, AppState};

/// vauban-server — live mermaid diagram viewer (http + SSE).
#[derive(Parser, Debug)]
#[command(name = "vauban-server", version, about)]
struct Args {
    /// Storage root for diagrams. Created on first use.
    #[arg(long, env = "VAUBAN_DIR", default_value = ".vauban/diagrams")]
    dir: PathBuf,

    /// TCP port to bind.
    #[arg(long, default_value_t = 8080)]
    port: u16,

    /// Bind address. Default localhost-only.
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
    let kernel = build_kernel(&args.dir)?;
    let router = build_router(AppState::new(kernel));

    let addr = SocketAddr::new(args.host, args.port);
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            anyhow::bail!("port {} in use", args.port);
        }
        Err(e) => return Err(e.into()),
    };

    eprintln!("serving http://{}", addr);
    axum::serve(listener, router).await?;
    Ok(())
}

fn build_kernel(dir: &std::path::Path) -> anyhow::Result<Kernel> {
    let store = Arc::new(FsDiagramStore::new(dir));
    let bus: Arc<dyn EventBus> = match FsWatcherBus::new(dir) {
        Ok(b) => Arc::new(b),
        Err(_) => Arc::new(FsWatcherBus::in_process_only()),
    };
    Kernel::builder()
        .store(store)
        .bus(bus)
        .clock(Arc::new(SystemClock::new()))
        .id_gen(Arc::new(Base36IdGen::new()))
        .build()
        .map_err(|e| anyhow::anyhow!("kernel build: {e}"))
}

