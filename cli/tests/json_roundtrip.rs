//! Golden round-trip test for `--json`.
//!
//! Purpose: catch CLI-vs-contract schema drift.
//!
//! The CLI emits the inner contract Result type per subcommand (never a
//! wrapper). This test parses stdout back into the exact contract type
//! and re-serializes, then asserts structural equality with the
//! original stdout JSON. If the CLI ever wraps the payload, renames
//! fields, or re-serializes with a different shape, round-trip breaks.

use assert_cmd::Command;
use tempfile::tempdir;

use vauban_contract::diagram::{DiagramCreated, DiagramSummary, DiagramUpdated};

fn vauban(dir: &std::path::Path) -> Command {
    let mut c = Command::cargo_bin("vauban").unwrap();
    c.arg("--dir").arg(dir);
    c
}

fn run_json(cmd: &mut Command) -> serde_json::Value {
    let out = cmd.assert().success().get_output().stdout.clone();
    let text = String::from_utf8(out).expect("utf8 stdout");
    serde_json::from_str(text.trim()).expect("stdout parses as json")
}

#[test]
fn create_json_roundtrips_through_contract_type() {
    let dir = tempdir().unwrap();
    let emitted: serde_json::Value = run_json(vauban(dir.path()).args([
        "--json",
        "create",
        "--source",
        "graph TD; A-->B",
        "--title",
        "flow",
    ]));
    let typed: DiagramCreated = serde_json::from_value(emitted.clone())
        .expect("DiagramCreated deserializes from stdout JSON");
    assert_eq!(typed.id.as_str().len(), 8);
    let reemitted = serde_json::to_value(&typed).unwrap();
    assert_eq!(
        reemitted, emitted,
        "round-trip mismatch — CLI drifted from contract"
    );
}

#[test]
fn update_json_roundtrips_through_contract_type() {
    let dir = tempdir().unwrap();
    let created: serde_json::Value =
        run_json(vauban(dir.path()).args(["--json", "create", "--source", "graph TD; A-->B"]));
    let id = created
        .get("id")
        .and_then(|v| v.as_str())
        .expect("created payload has id")
        .to_string();

    let emitted: serde_json::Value = run_json(vauban(dir.path()).args([
        "--json",
        "update",
        &id,
        "--source",
        "graph TD; A-->C",
    ]));
    let typed: DiagramUpdated =
        serde_json::from_value(emitted.clone()).expect("DiagramUpdated deserializes");
    assert_eq!(typed.version, 2);
    let reemitted = serde_json::to_value(&typed).unwrap();
    assert_eq!(reemitted, emitted, "update json drifted from contract");
}

#[test]
fn list_json_roundtrips_through_contract_type() {
    let dir = tempdir().unwrap();
    vauban(dir.path())
        .args(["create", "--source", "graph TD; A-->B", "--title", "flow"])
        .assert()
        .success();
    vauban(dir.path())
        .args(["create", "--source", "graph TD; X-->Y"])
        .assert()
        .success();

    let emitted: serde_json::Value =
        run_json(vauban(dir.path()).args(["--json", "list"]));
    let typed: Vec<DiagramSummary> =
        serde_json::from_value(emitted.clone()).expect("Vec<DiagramSummary> deserializes");
    assert_eq!(typed.len(), 2);
    let reemitted = serde_json::to_value(&typed).unwrap();
    assert_eq!(reemitted, emitted, "list json drifted from contract");
}
