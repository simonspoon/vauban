//! Hand-rolled openapi-equivalent schema doc, derived from contract
//! types via serde. The doc is constructed at runtime — not hand-typed
//! field names — so contract drift changes the output automatically.
//!
//! The committed `server/api-schema.json` must equal the output of
//! `build_schema()`. The `schema_matches_contract` test enforces this.

use serde_json::{json, Value};

use vauban_contract::diagram::{
    DiagramEvent, DiagramId, DiagramSummary, Timestamp,
};

/// Build the full schema JSON value.
pub fn build_schema() -> Value {
    json!({
        "openapi_equivalent": "0.1",
        "title": "vauban-server",
        "contract_ref": {
            "sha": "bb9919d0dee8f0b9ebd161d930e9cec60f52f2b1",
            "version": "0.1.0"
        },
        "routes": [
            {
                "method": "GET",
                "path": "/",
                "response_content_type": "text/html",
                "description": "Viewer shell (dark mode, sidebar, mermaid.js)."
            },
            {
                "method": "GET",
                "path": "/api/diagrams",
                "command": "ListDiagrams",
                "response_content_type": "application/json",
                "response_shape_sample": sample_list(),
                "description": "Maps to Command::ListDiagrams. Returns Vec<DiagramSummary>."
            },
            {
                "method": "GET",
                "path": "/events",
                "command": "WatchDiagram { id: None }",
                "response_content_type": "text/event-stream",
                "event_shape_sample_created": sample_event_created(),
                "event_shape_sample_updated": sample_event_updated(),
                "description": "SSE stream of DiagramEvent. One event per message."
            }
        ],
        "error_status_map": {
            "NotFound": 404,
            "InvalidInput": 400,
            "Storage": 500,
            "Internal": 500,
            "Diagram.NotFound": 404,
            "Diagram.InvalidSyntax": 400,
            "Diagram.StoreError": 500
        }
    })
}

fn sample_list() -> Value {
    let rows = vec![DiagramSummary {
        id: DiagramId("abc12345".into()),
        title: Some("flowchart".into()),
        version: 1,
        updated_at: Timestamp(1_700_000_000_000),
    }];
    serde_json::to_value(rows).expect("DiagramSummary list serializes")
}

fn sample_event_created() -> Value {
    let ev = DiagramEvent::Created {
        id: DiagramId("abc12345".into()),
        source: "graph TD; A-->B".into(),
        title: None,
        version: 1,
        at: Timestamp(1_700_000_000_000),
    };
    serde_json::to_value(ev).expect("DiagramEvent::Created serializes")
}

fn sample_event_updated() -> Value {
    let ev = DiagramEvent::Updated {
        id: DiagramId("abc12345".into()),
        source: "graph TD; A-->C".into(),
        title: None,
        version: 2,
        at: Timestamp(1_700_000_001_000),
    };
    serde_json::to_value(ev).expect("DiagramEvent::Updated serializes")
}
