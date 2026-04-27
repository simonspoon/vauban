//! Text-output snapshot tests.
//!
//! Not a formal snapshot crate — just asserts structural shape of
//! stdout for each subcommand. Catches accidental format drift without
//! taking on a dependency.

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::tempdir;

fn vauban() -> Command {
    Command::cargo_bin("vauban").unwrap()
}

fn canvas_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    dir.join(format!("{name}.canvas.json"))
}

#[test]
fn help_lists_canvas_subcommands() {
    vauban()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("ping"))
        .stdout(predicate::str::contains("get"))
        .stdout(predicate::str::contains("emit"))
        .stdout(predicate::str::contains("annotate"));
}

#[test]
fn emit_subcmd_help_shows_input_flags() {
    vauban()
        .args(["emit", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--snapshot"))
        .stdout(predicate::str::contains("--file"));
}

#[test]
fn annotate_subcmd_help_shows_target_and_text() {
    vauban()
        .args(["annotate", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--target"))
        .stdout(predicate::str::contains("--text"));
}

#[test]
fn ping_prints_pong() {
    vauban()
        .arg("ping")
        .assert()
        .success()
        .stdout(predicate::str::contains("pong"));
}

#[test]
fn emit_creates_canvas_and_prints_summary() {
    let dir = tempdir().unwrap();
    let p = canvas_path(dir.path(), "doc");
    let snap = r#"{"items":[{"kind":"node","id":"n1","label":"x"}]}"#;
    vauban()
        .arg("emit")
        .arg(&p)
        .args(["--snapshot", snap])
        .assert()
        .success()
        .stdout(predicate::str::contains("applied: 1"))
        .stdout(predicate::str::contains("n1"));
    assert!(p.exists(), "canvas file should be written");
}

#[test]
fn emit_reads_snapshot_from_file() {
    let dir = tempdir().unwrap();
    let p = canvas_path(dir.path(), "doc");
    let src = dir.path().join("snap.json");
    std::fs::write(
        &src,
        br#"{"items":[{"kind":"node","id":"n1","label":"y"}]}"#,
    )
    .unwrap();
    vauban()
        .arg("emit")
        .arg(&p)
        .arg("--file")
        .arg(&src)
        .assert()
        .success()
        .stdout(predicate::str::contains("applied: 1"));
}

#[test]
fn emit_reads_snapshot_from_stdin() {
    let dir = tempdir().unwrap();
    let p = canvas_path(dir.path(), "doc");
    vauban()
        .arg("emit")
        .arg(&p)
        .write_stdin(r#"{"items":[{"kind":"node","id":"n1","label":"z"}]}"#)
        .assert()
        .success()
        .stdout(predicate::str::contains("applied: 1"));
}

#[test]
fn emit_requires_snapshot_input() {
    let dir = tempdir().unwrap();
    let p = canvas_path(dir.path(), "doc");
    vauban()
        .arg("emit")
        .arg(&p)
        .write_stdin("") // empty pipe: stdin still treated as not-a-tty
        .assert()
        .failure();
}

#[test]
fn get_prints_state_summary() {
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

    vauban()
        .arg("get")
        .arg(&p)
        .assert()
        .success()
        .stdout(predicate::str::contains("1 items"))
        .stdout(predicate::str::contains("node"))
        .stdout(predicate::str::contains("n1"));
}

#[test]
fn get_unknown_path_errors() {
    let dir = tempdir().unwrap();
    let p = canvas_path(dir.path(), "ghost");
    vauban()
        .arg("get")
        .arg(&p)
        .assert()
        .failure()
        .stderr(predicate::str::contains("not found"));
}

#[test]
fn annotate_attaches_to_existing_target() {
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

    let out = vauban()
        .arg("annotate")
        .arg(&p)
        .args(["--target", "n1", "--text", "needs review"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let id = String::from_utf8(out).unwrap().trim().to_string();
    assert!(!id.is_empty(), "annotate should print the new id");
}

#[test]
fn annotate_missing_target_errors() {
    let dir = tempdir().unwrap();
    let p = canvas_path(dir.path(), "doc");
    // Empty canvas, then annotate a missing target.
    vauban()
        .arg("emit")
        .arg(&p)
        .args(["--snapshot", r#"{"items":[]}"#])
        .assert()
        .success();

    vauban()
        .arg("annotate")
        .arg(&p)
        .args(["--target", "nope", "--text", "x"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("target not found"));
}
