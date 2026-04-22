//! Text-output snapshot tests.
//!
//! Not a formal snapshot crate — just asserts structural shape of
//! stdout for each subcommand. Catches accidental format drift without
//! taking on a dependency.

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::tempdir;

fn vauban(dir: &std::path::Path) -> Command {
    let mut c = Command::cargo_bin("vauban").unwrap();
    c.arg("--dir").arg(dir);
    c
}

#[test]
fn help_lists_new_subcommands() {
    let mut c = Command::cargo_bin("vauban").unwrap();
    c.arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("create"))
        .stdout(predicate::str::contains("update"))
        .stdout(predicate::str::contains("list"));
}

#[test]
fn create_subcmd_help_shows_source_flags() {
    let mut c = Command::cargo_bin("vauban").unwrap();
    c.args(["create", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--source"))
        .stdout(predicate::str::contains("--file"))
        .stdout(predicate::str::contains("--title"));
}

#[test]
fn create_prints_id_on_success() {
    let dir = tempdir().unwrap();
    let out = vauban(dir.path())
        .args(["create", "--source", "graph TD; A-->B"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let id = String::from_utf8(out).unwrap();
    let id = id.trim();
    assert_eq!(id.len(), 8, "expected 8-char base36 slug, got {id:?}");
    assert!(id.chars().all(|c| c.is_ascii_alphanumeric()));
}

#[test]
fn create_requires_source() {
    let dir = tempdir().unwrap();
    // No --source, no --file, no piped stdin → usage error, exit 1.
    let mut c = vauban(dir.path());
    c.arg("create")
        .write_stdin("") // empty pipe still counts as not-a-tty? defensive: see below.
        .assert()
        .failure();
}

#[test]
fn create_from_file_works() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("source.mmd");
    std::fs::write(&src, b"graph TD; A-->C").unwrap();
    vauban(dir.path())
        .args(["create", "--file"])
        .arg(&src)
        .assert()
        .success();
}

#[test]
fn create_from_stdin_works() {
    let dir = tempdir().unwrap();
    vauban(dir.path())
        .arg("create")
        .write_stdin("graph TD; A-->D")
        .assert()
        .success();
}

#[test]
fn update_bumps_version() {
    let dir = tempdir().unwrap();
    let out = vauban(dir.path())
        .args(["create", "--source", "graph TD; A-->B"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let id = String::from_utf8(out).unwrap().trim().to_string();

    vauban(dir.path())
        .args(["update", &id, "--source", "graph TD; A-->C"])
        .assert()
        .success()
        .stdout(predicate::str::contains(&id))
        .stdout(predicate::str::contains("v2"));
}

#[test]
fn update_unknown_id_errors() {
    let dir = tempdir().unwrap();
    vauban(dir.path())
        .args(["update", "nosuch00", "--source", "graph TD;"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("not found").or(predicate::str::contains("diagram")));
}

#[test]
fn list_empty_prints_hint() {
    let dir = tempdir().unwrap();
    vauban(dir.path())
        .arg("list")
        .assert()
        .success()
        .stdout(predicate::str::contains("(no diagrams)"));
}

#[test]
fn list_shows_header_and_rows() {
    let dir = tempdir().unwrap();
    vauban(dir.path())
        .args(["create", "--source", "graph TD; A-->B", "--title", "flow"])
        .assert()
        .success();
    vauban(dir.path())
        .arg("list")
        .assert()
        .success()
        .stdout(predicate::str::contains("ID"))
        .stdout(predicate::str::contains("TITLE"))
        .stdout(predicate::str::contains("VERSION"))
        .stdout(predicate::str::contains("flow"));
}
