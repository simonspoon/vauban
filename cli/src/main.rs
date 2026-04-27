//! CLI skin. argv → Command → Kernel::execute → render.
//!
//! Orokin rule: no business logic here. Parse + dispatch + render only.
//!
//! Contract pinned at FROZEN_CONTRACT_REF
//! (sha=6c069cad4c75882ee75d2cfa4c64edfedfff89e8 version=0.1.0).

use std::io::{self, IsTerminal, Read};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};

use vauban_contract::canvas::{AnnotationAnchor, CanvasSnapshot, ItemId};
use vauban_contract::result::PrincipalKind;
use vauban_contract::{Command, Principal};
use vauban_core::adapters::fs::FsCanvasStore;
use vauban_core::adapters::memory::{InMemoryEventBus, NoopServer};
use vauban_core::adapters::system::Base36IdGen;
use vauban_core::{Kernel, Payload};

/// Vauban — bidirectional thinking canvas (agent ↔ user).
#[derive(Parser)]
#[command(
    name = "vauban",
    version,
    about = "Bidirectional thinking canvas — agent skin (CLI)"
)]
struct Cli {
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

    /// Read full canvas state (items + ownership + user-touched flags).
    ///
    /// Omit PATH for scratch mode (in-memory only; not supported by the
    /// fs-backed store — pass an explicit PATH for persistent canvases).
    Get {
        /// Canvas file path. Omit for scratch slot.
        path: Option<PathBuf>,
    },

    /// Reconcile agent-owned items with the supplied snapshot.
    ///
    /// Snapshot selection order: --snapshot > --file > stdin.
    /// Snapshot is a `CanvasSnapshot` JSON value, e.g.
    /// `{"items":[{"kind":"node","id":"n1","label":"x"}]}`.
    Emit {
        /// Canvas file path. Omit for scratch slot.
        path: Option<PathBuf>,
        /// Snapshot JSON (inline).
        #[arg(long)]
        snapshot: Option<String>,
        /// Path to a file containing snapshot JSON.
        #[arg(long)]
        file: Option<PathBuf>,
    },

    /// Append a single annotation to the canvas.
    Annotate {
        /// Canvas file path. Omit for scratch slot.
        path: Option<PathBuf>,
        /// Id of the existing item the annotation attaches to.
        #[arg(long)]
        target: String,
        /// Annotation body text.
        #[arg(long)]
        text: String,
        /// Optional `AnnotationAnchor` JSON (e.g. `{"position":"top_right"}`).
        #[arg(long)]
        anchor: Option<String>,
    },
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
        kind: PrincipalKind::Agent,
    };

    let cmd = match cli.cmd {
        Cmd::Ping => Command::Ping,
        Cmd::Get { path } => Command::GetCanvas {
            canvas_path: path.map(path_string),
        },
        Cmd::Emit {
            path,
            snapshot,
            file,
        } => {
            let snap = resolve_snapshot(snapshot, file)?;
            Command::EmitCanvas {
                canvas_path: path.map(path_string),
                snapshot: snap,
            }
        }
        Cmd::Annotate {
            path,
            target,
            text,
            anchor,
        } => Command::Annotate {
            canvas_path: path.map(path_string),
            target_id: ItemId::from(target),
            text,
            anchor: parse_anchor(anchor)?,
        },
    };

    let kernel = build_kernel();

    match kernel.execute(cmd, principal) {
        Ok(payload) => {
            render_ok(&payload, cli.json)?;
            Ok(())
        }
        Err(err) => bail!(err),
    }
}

/// Resolve snapshot JSON from --snapshot, --file, or stdin, in that priority.
fn resolve_snapshot(snapshot: Option<String>, file: Option<PathBuf>) -> Result<CanvasSnapshot> {
    let raw = if let Some(s) = snapshot {
        s
    } else if let Some(p) = file {
        std::fs::read_to_string(&p).with_context(|| format!("read --file {}", p.display()))?
    } else {
        let stdin = io::stdin();
        if stdin.is_terminal() {
            bail!("no snapshot: pass --snapshot <JSON>, --file <PATH>, or pipe on stdin");
        }
        let mut buf = String::new();
        stdin
            .lock()
            .read_to_string(&mut buf)
            .context("read stdin snapshot")?;
        buf
    };
    serde_json::from_str(&raw).context("snapshot is not valid CanvasSnapshot JSON")
}

/// Parse optional anchor JSON.
fn parse_anchor(raw: Option<String>) -> Result<Option<AnnotationAnchor>> {
    match raw {
        None => Ok(None),
        Some(s) => serde_json::from_str(&s)
            .map(Some)
            .context("anchor is not valid AnnotationAnchor JSON"),
    }
}

fn path_string(p: PathBuf) -> String {
    p.to_string_lossy().into_owned()
}

/// Build a Kernel with production adapters for the agent CLI skin.
///
/// CLI is the agent skin per SPEC. `ServeCanvas` belongs to the server
/// skin — but the Kernel requires the port, so we wire `NoopServer`. The
/// CLI never invokes ServeCanvas.
fn build_kernel() -> Kernel {
    Kernel::builder()
        .store(Arc::new(FsCanvasStore::new()))
        .bus(Arc::new(InMemoryEventBus::new()))
        .id_gen(Arc::new(Base36IdGen::new()))
        .server(Arc::new(NoopServer::new("http://127.0.0.1:0")))
        .build()
        .expect("all ports supplied")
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
            Payload::CanvasState(s) => println!("{}", serde_json::to_string(s)?),
            Payload::EmitOutcome(o) => println!("{}", serde_json::to_string(o)?),
            Payload::AnnotationCreated(a) => println!("{}", serde_json::to_string(a)?),
            Payload::ServeStarted(s) => println!("{}", serde_json::to_string(s)?),
            Payload::ApplyOk(a) => println!("{}", serde_json::to_string(a)?),
        }
        return Ok(());
    }
    match payload {
        Payload::Ping(p) => println!("{}", p.pong),
        Payload::CanvasState(s) => print_canvas_state(s),
        Payload::EmitOutcome(o) => print_emit_outcome(o),
        Payload::AnnotationCreated(a) => println!("{}", a.id),
        Payload::ServeStarted(s) => println!("{}", s.url),
        Payload::ApplyOk(a) => println!("{}", if a.ok { "ok" } else { "not-ok" }),
    }
    Ok(())
}

fn print_canvas_state(s: &vauban_contract::canvas::CanvasState) {
    let touched_fields: usize = s.touched.values().map(Vec::len).sum();
    println!(
        "{} items  {} owned  {} touched",
        s.items.len(),
        s.owner_map.len(),
        touched_fields
    );
    for item in &s.items {
        println!("  {}  {}", item_kind(item), item.id());
    }
}

fn item_kind(item: &vauban_contract::canvas::CanvasItem) -> &'static str {
    use vauban_contract::canvas::CanvasItem::*;
    match item {
        Node { .. } => "node      ",
        Edge { .. } => "edge      ",
        Group { .. } => "group     ",
        Label { .. } => "label     ",
        Annotation { .. } => "annotation",
    }
}

fn print_emit_outcome(o: &vauban_contract::canvas::EmitOutcome) {
    println!(
        "applied: {}  conflicts: {}  deleted: {}",
        o.applied.len(),
        o.conflicts.len(),
        o.deleted.len()
    );
    for id in &o.applied {
        println!("  +  {id}");
    }
    for id in &o.deleted {
        println!("  -  {id}");
    }
    for c in &o.conflicts {
        println!("  !  {} {}", c.id, c.field);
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

    #[test]
    fn resolve_snapshot_prefers_inline() {
        let s = r#"{"items":[]}"#.to_string();
        let got = resolve_snapshot(Some(s), None).unwrap();
        assert!(got.items.is_empty());
    }

    #[test]
    fn parse_anchor_none() {
        assert!(parse_anchor(None).unwrap().is_none());
    }

    #[test]
    fn parse_anchor_some() {
        let raw = r#"{"position":"top_right"}"#.to_string();
        let got = parse_anchor(Some(raw)).unwrap();
        assert!(got.is_some());
    }
}
