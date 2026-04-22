//! Filesystem-backed [`DiagramStore`].
//!
//! Layout:
//!   `<root>/<id>.mmd` — one file per diagram.
//!
//! Format:
//!
//! ```text
//! ---
//! id: abc12345
//! title: optional flowchart
//! version: 1
//! created_at: 1700000000000
//! updated_at: 1700000000000
//! ---
//! graph TD
//!   A --> B
//! ```
//!
//! Frontmatter is a minimal hand-rolled `key: value` dialect, not a
//! full YAML parser. Values are trimmed. Title may be any single-line
//! UTF-8 string; embedded newlines are rejected at write time.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use vauban_contract::diagram::{DiagramError, DiagramId, DiagramSummary, Timestamp};

use crate::ports::{DiagramRecord, DiagramStore};

pub struct FsDiagramStore {
    root: PathBuf,
}

impl FsDiagramStore {
    /// Build a store rooted at `root`. The directory is created on
    /// first use (per SPEC `proposed_defaults`).
    pub fn new<P: AsRef<Path>>(root: P) -> Self {
        Self {
            root: root.as_ref().to_path_buf(),
        }
    }

    fn ensure_root(&self) -> Result<(), DiagramError> {
        fs::create_dir_all(&self.root).map_err(io_store)?;
        Ok(())
    }

    fn path_for(&self, id: &DiagramId) -> PathBuf {
        self.root.join(format!("{}.mmd", id.as_str()))
    }
}

impl DiagramStore for FsDiagramStore {
    fn create(&self, rec: &DiagramRecord) -> Result<(), DiagramError> {
        self.ensure_root()?;
        reject_bad_title(rec.title.as_deref())?;
        let path = self.path_for(&rec.id);
        if path.exists() {
            return Err(DiagramError::StoreError(format!(
                "diagram already exists: {}",
                rec.id
            )));
        }
        let body = encode(rec);
        atomic_write(&path, &body)
    }

    fn update(&self, rec: &DiagramRecord) -> Result<(), DiagramError> {
        self.ensure_root()?;
        reject_bad_title(rec.title.as_deref())?;
        let path = self.path_for(&rec.id);
        if !path.exists() {
            return Err(DiagramError::NotFound(rec.id.clone()));
        }
        let body = encode(rec);
        atomic_write(&path, &body)
    }

    fn get(&self, id: &DiagramId) -> Result<DiagramRecord, DiagramError> {
        let path = self.path_for(id);
        if !path.exists() {
            return Err(DiagramError::NotFound(id.clone()));
        }
        let raw = fs::read_to_string(&path).map_err(io_store)?;
        decode(&raw, id)
    }

    fn exists(&self, id: &DiagramId) -> Result<bool, DiagramError> {
        Ok(self.path_for(id).exists())
    }

    fn list(&self) -> Result<Vec<DiagramSummary>, DiagramError> {
        if !self.root.exists() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for entry in fs::read_dir(&self.root).map_err(io_store)? {
            let entry = entry.map_err(io_store)?;
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("mmd") {
                continue;
            }
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            if stem.is_empty() {
                continue;
            }
            let id = DiagramId(stem);
            let raw = fs::read_to_string(&path).map_err(io_store)?;
            let rec = decode(&raw, &id)?;
            out.push(rec.summary());
        }
        Ok(out)
    }
}

fn io_store(e: std::io::Error) -> DiagramError {
    DiagramError::StoreError(e.to_string())
}

fn reject_bad_title(title: Option<&str>) -> Result<(), DiagramError> {
    if let Some(t) = title {
        if t.contains('\n') || t.contains('\r') {
            return Err(DiagramError::StoreError(
                "title contains newline".into(),
            ));
        }
    }
    Ok(())
}

fn atomic_write(path: &Path, body: &str) -> Result<(), DiagramError> {
    let parent = path
        .parent()
        .ok_or_else(|| DiagramError::StoreError("bad path".into()))?;
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| DiagramError::StoreError("bad path".into()))?;
    let tmp = parent.join(format!(".{file_name}.tmp"));
    {
        let mut f = fs::File::create(&tmp).map_err(io_store)?;
        f.write_all(body.as_bytes()).map_err(io_store)?;
        f.sync_all().map_err(io_store)?;
    }
    fs::rename(&tmp, path).map_err(io_store)?;
    Ok(())
}

fn encode(rec: &DiagramRecord) -> String {
    let mut s = String::new();
    s.push_str("---\n");
    s.push_str(&format!("id: {}\n", rec.id.as_str()));
    if let Some(t) = &rec.title {
        s.push_str(&format!("title: {t}\n"));
    }
    s.push_str(&format!("version: {}\n", rec.version));
    s.push_str(&format!("created_at: {}\n", rec.created_at.as_millis()));
    s.push_str(&format!("updated_at: {}\n", rec.updated_at.as_millis()));
    s.push_str("---\n");
    s.push_str(&rec.source);
    s
}

fn decode(raw: &str, fallback_id: &DiagramId) -> Result<DiagramRecord, DiagramError> {
    let mut lines = raw.split_inclusive('\n');
    let first = lines.next().unwrap_or("").trim_end();
    if first.trim() != "---" {
        return Err(DiagramError::StoreError(
            "missing frontmatter delimiter".into(),
        ));
    }

    let mut id: Option<DiagramId> = None;
    let mut title: Option<String> = None;
    let mut version: Option<u64> = None;
    let mut created_at: Option<Timestamp> = None;
    let mut updated_at: Option<Timestamp> = None;
    let mut body_start = None;

    // Consume frontmatter until the closing "---".
    let mut consumed = first.len() + 1;
    for line in lines.by_ref() {
        consumed += line.len();
        let trimmed = line.trim_end_matches('\n').trim_end_matches('\r');
        if trimmed.trim() == "---" {
            body_start = Some(consumed);
            break;
        }
        let Some((key, val)) = trimmed.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        match key {
            "id" => id = Some(DiagramId(val.to_string())),
            "title" => {
                if !val.is_empty() {
                    title = Some(val.to_string());
                }
            }
            "version" => {
                version = val.parse().ok();
            }
            "created_at" => {
                created_at = val.parse().ok().map(Timestamp);
            }
            "updated_at" => {
                updated_at = val.parse().ok().map(Timestamp);
            }
            _ => {}
        }
    }

    let body_start = body_start.ok_or_else(|| {
        DiagramError::StoreError("unterminated frontmatter".into())
    })?;
    let source = raw.get(body_start..).unwrap_or("").to_string();

    let id = id.unwrap_or_else(|| fallback_id.clone());
    let version = version.ok_or_else(|| {
        DiagramError::StoreError("missing version in frontmatter".into())
    })?;
    let created_at = created_at.ok_or_else(|| {
        DiagramError::StoreError("missing created_at in frontmatter".into())
    })?;
    let updated_at = updated_at.unwrap_or(created_at);

    Ok(DiagramRecord {
        id,
        title,
        source,
        version,
        created_at,
        updated_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use vauban_contract::diagram::{DiagramId, Timestamp};

    fn sample(id: &str) -> DiagramRecord {
        DiagramRecord {
            id: DiagramId(id.into()),
            title: Some("flow".into()),
            source: "graph TD\n  A --> B\n".into(),
            version: 1,
            created_at: Timestamp(1_700_000_000_000),
            updated_at: Timestamp(1_700_000_000_000),
        }
    }

    #[test]
    fn create_then_get_roundtrip() {
        let dir = tempdir().unwrap();
        let s = FsDiagramStore::new(dir.path());
        let r = sample("abc12345");
        s.create(&r).unwrap();
        let got = s.get(&r.id).unwrap();
        assert_eq!(got, r);
    }

    #[test]
    fn update_bumps_on_disk() {
        let dir = tempdir().unwrap();
        let s = FsDiagramStore::new(dir.path());
        let mut r = sample("abc12345");
        s.create(&r).unwrap();
        r.version = 2;
        r.source = "graph TD\n  A --> C\n".into();
        r.updated_at = Timestamp(1_700_000_002_000);
        s.update(&r).unwrap();
        let got = s.get(&r.id).unwrap();
        assert_eq!(got.version, 2);
        assert!(got.source.contains("A --> C"));
    }

    #[test]
    fn list_returns_summaries() {
        let dir = tempdir().unwrap();
        let s = FsDiagramStore::new(dir.path());
        s.create(&sample("abc12345")).unwrap();
        s.create(&sample("def67890")).unwrap();
        let mut summaries = s.list().unwrap();
        summaries.sort_by(|a, b| a.id.as_str().cmp(b.id.as_str()));
        assert_eq!(summaries.len(), 2);
        assert_eq!(summaries[0].id.as_str(), "abc12345");
        assert_eq!(summaries[1].id.as_str(), "def67890");
    }

    #[test]
    fn update_missing_is_not_found() {
        let dir = tempdir().unwrap();
        let s = FsDiagramStore::new(dir.path());
        let r = sample("missing0");
        let err = s.update(&r).unwrap_err();
        assert!(matches!(err, DiagramError::NotFound(_)));
    }

    #[test]
    fn duplicate_create_is_store_error() {
        let dir = tempdir().unwrap();
        let s = FsDiagramStore::new(dir.path());
        let r = sample("dup00000");
        s.create(&r).unwrap();
        let err = s.create(&r).unwrap_err();
        assert!(matches!(err, DiagramError::StoreError(_)));
    }

    #[test]
    fn title_with_newline_rejected() {
        let dir = tempdir().unwrap();
        let s = FsDiagramStore::new(dir.path());
        let mut r = sample("badtitle");
        r.title = Some("line1\nline2".into());
        let err = s.create(&r).unwrap_err();
        assert!(matches!(err, DiagramError::StoreError(_)));
    }

    #[test]
    fn list_empty_dir_ok() {
        let dir = tempdir().unwrap();
        let s = FsDiagramStore::new(dir.path());
        assert!(s.list().unwrap().is_empty());
    }

    #[test]
    fn no_title_omits_field() {
        let dir = tempdir().unwrap();
        let s = FsDiagramStore::new(dir.path());
        let mut r = sample("notitle0");
        r.title = None;
        s.create(&r).unwrap();
        let path = dir.path().join("notitle0.mmd");
        let body = std::fs::read_to_string(path).unwrap();
        assert!(!body.contains("title:"));
        let got = s.get(&r.id).unwrap();
        assert_eq!(got.title, None);
    }
}
