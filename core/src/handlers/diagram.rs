//! Diagram command handlers. One function per Command variant.
//!
//! All side effects flow through ports held by [`Kernel`]. Handlers
//! validate inputs, orchestrate store + bus + clock + id-gen, and
//! return contract types. No fs, no time calls, no logging here.

use std::sync::mpsc;

use vauban_contract::diagram::{
    DiagramCreated, DiagramError, DiagramEvent, DiagramId, DiagramSummary, DiagramUpdated,
};
use vauban_contract::{Error, Principal};

use crate::kernel::Kernel;
use crate::ports::DiagramRecord;

/// Handle `Command::CreateDiagram`.
pub fn create(
    k: &Kernel,
    _principal: Principal,
    source: String,
    title: Option<String>,
) -> Result<DiagramCreated, Error> {
    validate_syntax(&source)?;

    let id = k.id_gen.next_id();
    let now = k.clock.timestamp();

    let rec = DiagramRecord {
        id: id.clone(),
        title: title.clone(),
        source: source.clone(),
        version: 1,
        created_at: now,
        updated_at: now,
    };

    k.store.create(&rec).map_err(Error::from)?;

    k.bus.publish(DiagramEvent::Created {
        id: id.clone(),
        source,
        title,
        version: 1,
        at: now,
    });

    Ok(DiagramCreated {
        id,
        created_at: now,
    })
}

/// Handle `Command::UpdateDiagram`.
pub fn update(
    k: &Kernel,
    _principal: Principal,
    id: DiagramId,
    source: String,
    title: Option<String>,
) -> Result<DiagramUpdated, Error> {
    validate_syntax(&source)?;

    let existing = k.store.get(&id).map_err(Error::from)?;
    let now = k.clock.timestamp();
    let version = existing.version.saturating_add(1);

    let rec = DiagramRecord {
        id: id.clone(),
        title: title.clone(),
        source: source.clone(),
        version,
        created_at: existing.created_at,
        updated_at: now,
    };

    k.store.update(&rec).map_err(Error::from)?;

    k.bus.publish(DiagramEvent::Updated {
        id: id.clone(),
        source,
        title,
        version,
        at: now,
    });

    Ok(DiagramUpdated {
        id,
        version,
        updated_at: now,
    })
}

/// Handle `Command::ListDiagrams`.
pub fn list(k: &Kernel, _principal: Principal) -> Result<Vec<DiagramSummary>, Error> {
    k.store.list().map_err(Error::from)
}

/// Handle `Command::WatchDiagram`. Subscribe shape — returns a receiver.
pub fn watch(
    k: &Kernel,
    _principal: Principal,
    filter: Option<DiagramId>,
) -> Result<mpsc::Receiver<DiagramEvent>, Error> {
    if let Some(target) = filter.as_ref() {
        let present = k.store.exists(target).map_err(Error::from)?;
        if !present {
            return Err(Error::from(DiagramError::NotFound(target.clone())));
        }
    }
    Ok(k.bus.subscribe(filter))
}

/// Minimal mermaid syntax guard. Core does not render — it only rejects
/// obviously-non-mermaid payloads so downstream viewers do not silently
/// display garbage. Heuristic: first non-empty trimmed line must begin
/// with a known mermaid directive keyword.
fn validate_syntax(source: &str) -> Result<(), Error> {
    const DIRECTIVES: &[&str] = &[
        "graph",
        "flowchart",
        "sequenceDiagram",
        "classDiagram",
        "stateDiagram",
        "stateDiagram-v2",
        "erDiagram",
        "journey",
        "gantt",
        "pie",
        "mindmap",
        "timeline",
        "gitGraph",
        "quadrantChart",
        "requirementDiagram",
        "C4Context",
        "C4Container",
        "C4Component",
        "sankey",
        "sankey-beta",
        "xychart",
        "xychart-beta",
        "block-beta",
    ];

    let first = source
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("%%"));

    let Some(line) = first else {
        return Err(Error::from(DiagramError::InvalidSyntax(
            "empty source".into(),
        )));
    };

    // Directive keyword is the first whitespace-delimited token.
    let keyword = line.split_whitespace().next().unwrap_or(line);
    if DIRECTIVES.iter().any(|d| keyword.starts_with(d)) {
        Ok(())
    } else {
        Err(Error::from(DiagramError::InvalidSyntax(format!(
            "unknown directive: {keyword}"
        ))))
    }
}
