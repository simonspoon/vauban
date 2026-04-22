//! CLI skin. argv → Command → Kernel::execute → render.
//!
//! Orokin rule: no business logic here. Parse + dispatch + render only.
//!
//! Contract pinned at FROZEN_CONTRACT_REF
//! (sha=bb9919d0dee8f0b9ebd161d930e9cec60f52f2b1 version=0.1.0).

use std::io::{self, IsTerminal, Read};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};

use vauban_contract::diagram::{DiagramId, DiagramSummary};
use vauban_contract::result::PrincipalKind;
use vauban_contract::{Command, Principal};
use vauban_core::adapters::fs_bus::FsWatcherBus;
use vauban_core::adapters::fs_store::FsDiagramStore;
use vauban_core::adapters::memory::InMemoryEventBus;
use vauban_core::adapters::system::{Base36IdGen, SystemClock};
use vauban_core::ports::EventBus;
use vauban_core::{Kernel, Payload};

/// Vauban — mermaid diagram live viewer.
#[derive(Parser)]
#[command(name = "vauban", version, about = "Mermaid diagram live viewer CLI")]
struct Cli {
    /// Storage root for diagrams. Created on first use.
    #[arg(
        long,
        global = true,
        env = "VAUBAN_DIR",
        default_value = ".vauban/diagrams"
    )]
    dir: PathBuf,

    /// Emit result as JSON (contract shape; errors go to stderr as text).
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Health-check placeholder.
    Ping,

    /// Create a new diagram from mermaid source.
    ///
    /// Source selection order: --source > --file > stdin.
    Create {
        /// Mermaid source text (inline).
        #[arg(long)]
        source: Option<String>,
        /// Path to a file containing mermaid source.
        #[arg(long)]
        file: Option<PathBuf>,
        /// Optional human title.
        #[arg(long)]
        title: Option<String>,
    },

    /// Update an existing diagram. Bumps version.
    ///
    /// Source selection order: --source > --file > stdin.
    Update {
        /// Diagram id.
        id: String,
        #[arg(long)]
        source: Option<String>,
        #[arg(long)]
        file: Option<PathBuf>,
        #[arg(long)]
        title: Option<String>,
    },

    /// List all diagrams as a table (id, title, version, updated_at).
    List,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(1)
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    let principal = Principal {
        id: username(),
        kind: PrincipalKind::Human,
    };

    let cmd = match cli.cmd {
        Cmd::Ping => Command::Ping,
        Cmd::Create {
            source,
            file,
            title,
        } => Command::CreateDiagram {
            source: resolve_source(source, file)?,
            title,
        },
        Cmd::Update {
            id,
            source,
            file,
            title,
        } => Command::UpdateDiagram {
            id: DiagramId(id),
            source: resolve_source(source, file)?,
            title,
        },
        Cmd::List => Command::ListDiagrams,
    };

    let kernel = build_kernel(&cli.dir)?;

    match kernel.execute(cmd, principal) {
        Ok(payload) => {
            render_ok(&payload, cli.json)?;
            Ok(())
        }
        Err(err) => bail!(err),
    }
}

/// Resolve source from --source, --file, or stdin, in that priority.
fn resolve_source(source: Option<String>, file: Option<PathBuf>) -> Result<String> {
    if let Some(s) = source {
        return Ok(s);
    }
    if let Some(p) = file {
        return std::fs::read_to_string(&p)
            .with_context(|| format!("read --file {}", p.display()));
    }
    let stdin = io::stdin();
    if stdin.is_terminal() {
        bail!("no source: pass --source <TEXT>, --file <PATH>, or pipe on stdin");
    }
    let mut buf = String::new();
    stdin
        .lock()
        .read_to_string(&mut buf)
        .context("read stdin source")?;
    Ok(buf)
}

/// Build a Kernel with production adapters.
///
/// EventBus: try fs-watcher (cross-process). Fall back to in-memory
/// if the platform watcher can't attach — single-process work still
/// succeeds; the server skin attaches its own watcher anyway.
fn build_kernel(dir: &std::path::Path) -> Result<Kernel> {
    let store = Arc::new(FsDiagramStore::new(dir));
    let bus: Arc<dyn EventBus> = match FsWatcherBus::new(dir) {
        Ok(b) => Arc::new(b),
        Err(_) => Arc::new(InMemoryEventBus::new()),
    };
    Kernel::builder()
        .store(store)
        .bus(bus)
        .clock(Arc::new(SystemClock::new()))
        .id_gen(Arc::new(Base36IdGen::new()))
        .build()
        .map_err(|e| anyhow::anyhow!("kernel build: {e}"))
}

/// Render successful payload.
///
/// `--json` emits the **inner contract type** (never the `Payload`
/// wrapper). Keeps stdout on pure contract shapes — satisfies the
/// cli-wire rule "contract types ship as-is on --json" and sidesteps
/// the `Payload` tagged-enum-over-sequence limitation.
fn render_ok(payload: &Payload, as_json: bool) -> Result<()> {
    if as_json {
        match payload {
            Payload::Ping(p) => println!("{}", serde_json::to_string(p)?),
            Payload::DiagramCreated(c) => println!("{}", serde_json::to_string(c)?),
            Payload::DiagramUpdated(u) => println!("{}", serde_json::to_string(u)?),
            Payload::DiagramList(rows) => println!("{}", serde_json::to_string(rows)?),
        }
        return Ok(());
    }
    match payload {
        Payload::Ping(p) => println!("{}", p.pong),
        Payload::DiagramCreated(c) => println!("{}", c.id),
        Payload::DiagramUpdated(u) => println!("{} v{}", u.id, u.version),
        Payload::DiagramList(rows) => print_list(rows),
    }
    Ok(())
}

fn print_list(rows: &[DiagramSummary]) {
    if rows.is_empty() {
        println!("(no diagrams)");
        return;
    }
    let id_w = rows
        .iter()
        .map(|r| r.id.as_str().len())
        .max()
        .unwrap_or(8)
        .max(2);
    let title_w = rows
        .iter()
        .map(|r| r.title.as_deref().unwrap_or("-").len())
        .max()
        .unwrap_or(5)
        .max(5);
    println!(
        "{:<id_w$}  {:<title_w$}  {:>7}  {:>13}",
        "ID",
        "TITLE",
        "VERSION",
        "UPDATED_AT",
        id_w = id_w,
        title_w = title_w,
    );
    for r in rows {
        println!(
            "{:<id_w$}  {:<title_w$}  {:>7}  {:>13}",
            r.id.as_str(),
            r.title.as_deref().unwrap_or("-"),
            r.version,
            r.updated_at.as_millis(),
            id_w = id_w,
            title_w = title_w,
        );
    }
}

fn username() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "unknown".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;

    #[test]
    fn resolve_source_prefers_inline() {
        let got = resolve_source(Some("inline".into()), None).unwrap();
        assert_eq!(got, "inline");
    }

    #[test]
    fn resolve_source_reads_file_when_no_inline() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("src.mmd");
        let mut f = std::fs::File::create(&p).unwrap();
        f.write_all(b"graph TD; A-->B").unwrap();
        let got = resolve_source(None, Some(p)).unwrap();
        assert_eq!(got, "graph TD; A-->B");
    }

    #[test]
    fn resolve_source_file_missing_is_error() {
        let p = std::path::PathBuf::from("/no/such/path.mmd");
        assert!(resolve_source(None, Some(p)).is_err());
    }
}
