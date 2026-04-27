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

use vauban_contract::canvas::{AnnotationCreated, CanvasState, EmitOutcome};
use vauban_contract::result::PingResult;

fn vauban() -> Command {
    Command::cargo_bin("vauban").unwrap()
}

fn canvas_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    dir.join(format!("{name}.canvas.json"))
}

fn run_json(cmd: &mut Command) -> serde_json::Value {
    let out = cmd.assert().success().get_output().stdout.clone();
    let text = String::from_utf8(out).expect("utf8 stdout");
    serde_json::from_str(text.trim()).expect("stdout parses as json")
}

#[test]
fn ping_json_roundtrips_through_contract_type() {
    let emitted: serde_json::Value = run_json(vauban().args(["--json", "ping"]));
    let typed: PingResult =
        serde_json::from_value(emitted.clone()).expect("PingResult deserializes");
    assert!(!typed.pong.is_empty());
    let reemitted = serde_json::to_value(&typed).unwrap();
    assert_eq!(reemitted, emitted, "ping json drifted from contract");
}

#[test]
fn emit_json_roundtrips_through_contract_type() {
    let dir = tempdir().unwrap();
    let p = canvas_path(dir.path(), "doc");
    let snap = r#"{"items":[{"kind":"node","id":"n1","label":"x"}]}"#;

    let emitted: serde_json::Value = run_json(
        vauban()
            .args(["--json", "emit"])
            .arg(&p)
            .args(["--snapshot", snap]),
    );
    let typed: EmitOutcome =
        serde_json::from_value(emitted.clone()).expect("EmitOutcome deserializes from stdout JSON");
    assert_eq!(typed.applied, vec!["n1".to_string()]);
    let reemitted = serde_json::to_value(&typed).unwrap();
    assert_eq!(
        reemitted, emitted,
        "emit round-trip mismatch — CLI drifted from contract"
    );
}

#[test]
fn get_json_roundtrips_through_contract_type() {
    let dir = tempdir().unwrap();
    let p = canvas_path(dir.path(), "doc");
    // Seed the canvas via emit.
    vauban()
        .arg("emit")
        .arg(&p)
        .args([
            "--snapshot",
            r#"{"items":[{"kind":"node","id":"n1","label":"x"}]}"#,
        ])
        .assert()
        .success();

    let emitted: serde_json::Value = run_json(vauban().args(["--json", "get"]).arg(&p));
    let typed: CanvasState =
        serde_json::from_value(emitted.clone()).expect("CanvasState deserializes");
    assert_eq!(typed.items.len(), 1);
    let reemitted = serde_json::to_value(&typed).unwrap();
    assert_eq!(reemitted, emitted, "get json drifted from contract");
}

#[test]
fn annotate_json_roundtrips_through_contract_type() {
    let dir = tempdir().unwrap();
    let p = canvas_path(dir.path(), "doc");
    vauban()
        .arg("emit")
        .arg(&p)
        .args([
            "--snapshot",
            r#"{"items":[{"kind":"node","id":"n1","label":"x"}]}"#,
        ])
        .assert()
        .success();

    let emitted: serde_json::Value = run_json(
        vauban()
            .args(["--json", "annotate"])
            .arg(&p)
            .args(["--target", "n1", "--text", "review"]),
    );
    let typed: AnnotationCreated =
        serde_json::from_value(emitted.clone()).expect("AnnotationCreated deserializes");
    assert!(!typed.id.is_empty());
    let reemitted = serde_json::to_value(&typed).unwrap();
    assert_eq!(reemitted, emitted, "annotate json drifted from contract");
}
