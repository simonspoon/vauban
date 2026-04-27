//! Filesystem-backed [`CanvasStore`].
//!
//! Layout:
//!   `<canvas_path>`            — `<name>.canvas.json`
//!   `<canvas_path>.layout.json` — derived sidecar path (insert
//!                                 `.layout` before the trailing `.json`)
//!
//! Atomic writes: write to `<file>.tmp` + rename. Both files are
//! written in the same call; if the layout write fails after the canvas
//! write, the canvas write is left intact (sidecar is non-fatal — the
//! viewer can rebuild it).
//!
//! Scratch mode (`path = None`) is unsupported by this adapter — use
//! [`crate::adapters::memory::InMemoryCanvasStore`] for scratch state,
//! or compose the two via a wrapper at wiring time.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use vauban_contract::canvas::{CanvasError, CanvasFile, LayoutSidecar};

use crate::ports::CanvasStore;

/// Filesystem-backed canvas store. Each canvas is one JSON file plus
/// one sidecar JSON file alongside it.
pub struct FsCanvasStore;

impl FsCanvasStore {
    pub fn new() -> Self {
        Self
    }
}

impl Default for FsCanvasStore {
    fn default() -> Self {
        Self::new()
    }
}

impl CanvasStore for FsCanvasStore {
    fn read(&self, path: Option<&str>) -> Result<CanvasFile, CanvasError> {
        let p = require_path(path)?;
        if !p.exists() {
            return Err(CanvasError::NotFound(p.display().to_string()));
        }
        let raw = fs::read_to_string(&p).map_err(io_err)?;
        serde_json::from_str(&raw).map_err(|e| CanvasError::ValidationFailed(e.to_string()))
    }

    fn read_layout(&self, path: Option<&str>) -> Result<LayoutSidecar, CanvasError> {
        let p = require_path(path)?;
        let layout_path = sidecar_path(&p);
        if !layout_path.exists() {
            return Err(CanvasError::NotFound(layout_path.display().to_string()));
        }
        let raw = fs::read_to_string(&layout_path).map_err(io_err)?;
        serde_json::from_str(&raw).map_err(|e| CanvasError::ValidationFailed(e.to_string()))
    }

    fn write(
        &self,
        path: Option<&str>,
        file: &CanvasFile,
        layout: &LayoutSidecar,
    ) -> Result<(), CanvasError> {
        let p = require_path(path)?;
        if let Some(parent) = p.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(io_err)?;
            }
        }
        let body = serde_json::to_string_pretty(file)
            .map_err(|e| CanvasError::ValidationFailed(e.to_string()))?;
        atomic_write(&p, &body)?;

        let layout_path = sidecar_path(&p);
        let layout_body = serde_json::to_string_pretty(layout)
            .map_err(|e| CanvasError::ValidationFailed(e.to_string()))?;
        atomic_write(&layout_path, &layout_body)?;
        Ok(())
    }

    fn exists(&self, path: Option<&str>) -> bool {
        match require_path(path) {
            Ok(p) => p.exists(),
            Err(_) => false,
        }
    }
}

fn require_path(path: Option<&str>) -> Result<PathBuf, CanvasError> {
    match path {
        Some(p) => Ok(PathBuf::from(p)),
        None => Err(CanvasError::Io(
            "scratch mode unsupported by FsCanvasStore — wire InMemoryCanvasStore for scratch"
                .into(),
        )),
    }
}

fn sidecar_path(canvas: &Path) -> PathBuf {
    let s = canvas.as_os_str().to_string_lossy();
    if let Some(stripped) = s.strip_suffix(".json") {
        PathBuf::from(format!("{stripped}.layout.json"))
    } else {
        PathBuf::from(format!("{s}.layout.json"))
    }
}

fn io_err(e: std::io::Error) -> CanvasError {
    CanvasError::Io(e.to_string())
}

fn atomic_write(path: &Path, body: &str) -> Result<(), CanvasError> {
    let parent = path
        .parent()
        .ok_or_else(|| CanvasError::Io("bad path".into()))?;
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| CanvasError::Io("bad path".into()))?;
    let tmp = parent.join(format!(".{file_name}.tmp"));
    {
        let mut f = fs::File::create(&tmp).map_err(io_err)?;
        f.write_all(body.as_bytes()).map_err(io_err)?;
        f.sync_all().map_err(io_err)?;
    }
    fs::rename(&tmp, path).map_err(io_err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use tempfile::tempdir;
    use vauban_contract::canvas::{CanvasItem, OwnerMap, Touched, View, CANVAS_SCHEMA_VERSION};

    fn empty_layout() -> LayoutSidecar {
        LayoutSidecar {
            schema_version: CANVAS_SCHEMA_VERSION,
            pins: HashMap::new(),
            view: View::default(),
            touch_flags: Touched::new(),
        }
    }

    fn sample_file() -> CanvasFile {
        CanvasFile {
            schema_version: CANVAS_SCHEMA_VERSION,
            owner_map: OwnerMap::new(),
            items: vec![CanvasItem::Node {
                id: "n1".into(),
                label: "x".into(),
                style: None,
            }],
        }
    }

    #[test]
    fn write_then_read_roundtrip() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("doc.canvas.json");
        let s = FsCanvasStore::new();
        s.write(Some(p.to_str().unwrap()), &sample_file(), &empty_layout())
            .unwrap();
        let got = s.read(Some(p.to_str().unwrap())).unwrap();
        assert_eq!(got.items.len(), 1);
    }

    #[test]
    fn missing_canvas_is_not_found() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("ghost.canvas.json");
        let s = FsCanvasStore::new();
        let err = s.read(Some(p.to_str().unwrap())).unwrap_err();
        assert!(matches!(err, CanvasError::NotFound(_)));
    }

    #[test]
    fn missing_sidecar_is_not_found() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("doc.canvas.json");
        // Write canvas but delete sidecar to provoke layout-not-found.
        let s = FsCanvasStore::new();
        s.write(Some(p.to_str().unwrap()), &sample_file(), &empty_layout())
            .unwrap();
        let layout = sidecar_path(&p);
        std::fs::remove_file(&layout).unwrap();
        let err = s.read_layout(Some(p.to_str().unwrap())).unwrap_err();
        assert!(matches!(err, CanvasError::NotFound(_)));
    }

    #[test]
    fn scratch_path_rejected() {
        let s = FsCanvasStore::new();
        let err = s.read(None).unwrap_err();
        assert!(matches!(err, CanvasError::Io(_)));
    }

    #[test]
    fn sidecar_path_inserts_layout_segment() {
        let p = Path::new("/tmp/foo.canvas.json");
        assert_eq!(
            sidecar_path(p).display().to_string(),
            "/tmp/foo.canvas.layout.json"
        );
    }
}
