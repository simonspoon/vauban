//! Canvas types for the bidirectional agent↔user co-deliberation feature.
//!
//! Pivots vauban from a static mermaid renderer to a live thinking canvas.
//! Agents emit typed shapes ([`CanvasItem`]) via core RPC. Users edit live
//! in the browser. The canvas file on disk is the source of truth.
//!
//! Two files per canvas:
//!
//!   * `<name>.canvas.json`         — semantic state (committed)
//!   * `<name>.canvas.layout.json`  — render state (gitignore-able)
//!
//! Pure types. No logic. No io.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Current canvas schema version. Monotonic. Bumped on breaking change.
///
/// Reads tolerate forward-minor mismatch; major mismatch raises
/// [`CanvasError::SchemaMismatch`]. Writes always use this constant.
///
/// ```
/// use vauban_contract::canvas::CANVAS_SCHEMA_VERSION;
/// assert_eq!(CANVAS_SCHEMA_VERSION, 1);
/// ```
pub const CANVAS_SCHEMA_VERSION: u32 = 1;

/// Stable id for a canvas item. Plain `String` for transport simplicity —
/// id generation policy is a core concern (see core's `IdGen` port).
///
/// ```
/// use vauban_contract::canvas::ItemId;
/// let id: ItemId = "node-1".into();
/// assert_eq!(id, "node-1");
/// ```
pub type ItemId = String;

/// One shape on the canvas. Tagged enum — the `kind` field discriminates.
///
/// Agent emits carry no coords and no owner. Layout (coords) lives in
/// [`LayoutSidecar`]. Owner is core-set, never agent-set, and lives in
/// [`OwnerMap`].
///
/// ```
/// use vauban_contract::canvas::{CanvasItem, NodeStyle};
/// let n = CanvasItem::Node {
///     id: "n1".into(),
///     label: "design".into(),
///     style: Some(NodeStyle::Rect),
/// };
/// let json = serde_json::to_string(&n).unwrap();
/// assert!(json.contains("\"kind\":\"node\""));
/// assert!(json.contains("\"label\":\"design\""));
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CanvasItem {
    /// Box on the canvas. Optional [`NodeStyle`] selects shape.
    Node {
        id: ItemId,
        label: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<NodeStyle>,
    },
    /// Directed line between two endpoints. Endpoints are node or group
    /// ids. Edge-to-edge is deferred (v2).
    Edge {
        id: ItemId,
        from: ItemId,
        to: ItemId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<EdgeStyle>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        head: Option<EdgeHead>,
    },
    /// Logical container of other items. `children` is an ordered id list.
    Group {
        id: ItemId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        children: Vec<ItemId>,
    },
    /// Free text attached to another item. `target` is the anchor's id.
    Label {
        id: ItemId,
        target: ItemId,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        offset: Option<Offset>,
    },
    /// Sticky-note-style commentary on another item.
    Annotation {
        id: ItemId,
        target: ItemId,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        anchor: Option<AnnotationAnchor>,
    },
}

impl CanvasItem {
    /// Borrow the item id. Same field on every variant.
    ///
    /// ```
    /// use vauban_contract::canvas::CanvasItem;
    /// let n = CanvasItem::Node { id: "n1".into(), label: "x".into(), style: None };
    /// assert_eq!(n.id(), "n1");
    /// ```
    pub fn id(&self) -> &ItemId {
        match self {
            CanvasItem::Node { id, .. }
            | CanvasItem::Edge { id, .. }
            | CanvasItem::Group { id, .. }
            | CanvasItem::Label { id, .. }
            | CanvasItem::Annotation { id, .. } => id,
        }
    }
}

/// Visual style for a [`CanvasItem::Node`]. Default chosen by core when
/// omitted by the agent — contract does not pick.
///
/// ```
/// use vauban_contract::canvas::NodeStyle;
/// let s = NodeStyle::Pill;
/// assert_eq!(serde_json::to_string(&s).unwrap(), "\"pill\"");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeStyle {
    Rect,
    Pill,
    Sticky,
    Diamond,
    Cloud,
    Ellipse,
}

/// Visual style for a [`CanvasItem::Edge`].
///
/// ```
/// use vauban_contract::canvas::EdgeStyle;
/// assert_eq!(serde_json::to_string(&EdgeStyle::Dashed).unwrap(), "\"dashed\"");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeStyle {
    Solid,
    Dashed,
    Dotted,
}

/// Edge arrowhead style.
///
/// ```
/// use vauban_contract::canvas::EdgeHead;
/// assert_eq!(serde_json::to_string(&EdgeHead::Both).unwrap(), "\"both\"");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeHead {
    Arrow,
    None,
    Both,
}

/// Two-axis offset in canvas units.
///
/// ```
/// use vauban_contract::canvas::Offset;
/// let o = Offset { dx: 12.0, dy: -4.0 };
/// assert_eq!(o.dx, 12.0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Offset {
    pub dx: f64,
    pub dy: f64,
}

/// Anchor for [`CanvasItem::Annotation`]. Closed position enum plus
/// optional offset.
///
/// ```
/// use vauban_contract::canvas::{AnnotationAnchor, AnnotationAnchorPos, Offset};
/// let a = AnnotationAnchor {
///     position: AnnotationAnchorPos::TopRight,
///     offset: Some(Offset { dx: 4.0, dy: 0.0 }),
/// };
/// assert!(matches!(a.position, AnnotationAnchorPos::TopRight));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AnnotationAnchor {
    pub position: AnnotationAnchorPos,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<Offset>,
}

/// Closed enum of annotation anchor positions.
///
/// ```
/// use vauban_contract::canvas::AnnotationAnchorPos;
/// assert_eq!(
///     serde_json::to_string(&AnnotationAnchorPos::BottomLeft).unwrap(),
///     "\"bottom_left\""
/// );
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationAnchorPos {
    Top,
    Right,
    Bottom,
    Left,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Who owns an item. Items created by `EmitCanvas` are owned by the agent;
/// items created by `ApplyUserEdit` (or directly in the browser) are owned
/// by the user.
///
/// ```
/// use vauban_contract::canvas::OwnerKind;
/// assert_eq!(serde_json::to_string(&OwnerKind::User).unwrap(), "\"user\"");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnerKind {
    Agent,
    User,
}

/// Per-item ownership record. `ns` namespaces multiple agents (or future
/// multi-user scenarios) under the same owner kind.
///
/// ```
/// use vauban_contract::canvas::{Owner, OwnerKind};
/// let o = Owner { owner: OwnerKind::Agent, ns: Some("planner".into()) };
/// assert!(matches!(o.owner, OwnerKind::Agent));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owner {
    pub owner: OwnerKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ns: Option<String>,
}

/// Map of item id → ownership record. Lives in the canvas file alongside
/// items.
pub type OwnerMap = HashMap<ItemId, Owner>;

/// Per-item set of user-touched field names. A field appears here once
/// the user has edited it; subsequent agent emits that try to overwrite
/// it surface as conflicts (see [`Conflict`]).
///
/// Per-(id, field) granularity per resolved SPEC default.
pub type Touched = HashMap<ItemId, Vec<String>>;

/// Snapshot emitted by an agent. Items only — no coords, no owner.
///
/// ```
/// use vauban_contract::canvas::{CanvasItem, CanvasSnapshot};
/// let s = CanvasSnapshot {
///     items: vec![CanvasItem::Node {
///         id: "n1".into(),
///         label: "x".into(),
///         style: None,
///     }],
/// };
/// assert_eq!(s.items.len(), 1);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasSnapshot {
    pub items: Vec<CanvasItem>,
}

/// On-disk shape of `<name>.canvas.json` — the committed semantic state.
///
/// ```
/// use std::collections::HashMap;
/// use vauban_contract::canvas::{CanvasFile, CANVAS_SCHEMA_VERSION};
/// let f = CanvasFile {
///     schema_version: CANVAS_SCHEMA_VERSION,
///     owner_map: HashMap::new(),
///     items: vec![],
/// };
/// assert_eq!(f.schema_version, 1);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasFile {
    pub schema_version: u32,
    pub owner_map: OwnerMap,
    pub items: Vec<CanvasItem>,
}

/// On-disk shape of `<name>.canvas.layout.json` — render state. Gitignore
/// recommended; loss is non-fatal (browser can re-pin).
///
/// ```
/// use std::collections::HashMap;
/// use vauban_contract::canvas::{LayoutSidecar, View, CANVAS_SCHEMA_VERSION};
/// let s = LayoutSidecar {
///     schema_version: CANVAS_SCHEMA_VERSION,
///     pins: HashMap::new(),
///     view: View { camera: None, fit: None },
///     touch_flags: HashMap::new(),
/// };
/// assert_eq!(s.schema_version, 1);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutSidecar {
    pub schema_version: u32,
    #[serde(default)]
    pub pins: HashMap<ItemId, Pin>,
    #[serde(default)]
    pub view: View,
    #[serde(default)]
    pub touch_flags: Touched,
}

/// User-pinned coordinates for one item. `edge_anchors` only meaningful
/// for [`CanvasItem::Edge`] pins (custom routing).
///
/// ```
/// use vauban_contract::canvas::Pin;
/// let p = Pin { x: 100.0, y: 50.0, edge_anchors: None };
/// assert_eq!(p.x, 100.0);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pin {
    pub x: f64,
    pub y: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_anchors: Option<Vec<EdgeAnchor>>,
}

/// One waypoint segment for a custom-routed edge. From/to in canvas units.
///
/// ```
/// use vauban_contract::canvas::{EdgeAnchor, Offset};
/// let _ = EdgeAnchor { from: Offset { dx: 0.0, dy: 0.0 }, to: Offset { dx: 1.0, dy: 1.0 } };
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EdgeAnchor {
    pub from: Offset,
    pub to: Offset,
}

/// Viewer view state. Both fields optional; absence means "viewer picks".
///
/// ```
/// use vauban_contract::canvas::{View, Camera};
/// let v = View { camera: Some(Camera { x: 0.0, y: 0.0, zoom: 1.0 }), fit: Some(false) };
/// assert_eq!(v.camera.unwrap().zoom, 1.0);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct View {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<Camera>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<bool>,
}

/// Pan + zoom. Plain f64 throughout — no integer overflow surprises.
///
/// ```
/// use vauban_contract::canvas::Camera;
/// let c = Camera { x: -120.0, y: 80.0, zoom: 0.75 };
/// assert!(c.zoom > 0.0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

/// Result payload for `Command::GetCanvas`. Mirrors the canvas file plus
/// the user-touched field index.
///
/// ```
/// use std::collections::HashMap;
/// use vauban_contract::canvas::CanvasState;
/// let s = CanvasState {
///     items: vec![],
///     owner_map: HashMap::new(),
///     touched: HashMap::new(),
/// };
/// assert!(s.items.is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasState {
    pub items: Vec<CanvasItem>,
    pub owner_map: OwnerMap,
    pub touched: Touched,
}

/// Result payload for `Command::EmitCanvas`. Reports what changed and what
/// was rejected.
///
/// `applied` — items newly created or overwritten. `deleted` — agent-owned
/// items absent from the snapshot. `conflicts` — fields the user has
/// touched and which the agent tried to overwrite.
///
/// ```
/// use vauban_contract::canvas::EmitOutcome;
/// let o = EmitOutcome { applied: vec![], conflicts: vec![], deleted: vec![] };
/// assert!(o.applied.is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmitOutcome {
    pub applied: Vec<ItemId>,
    pub conflicts: Vec<Conflict>,
    pub deleted: Vec<ItemId>,
}

/// One field conflict surfaced by `EmitCanvas`.
///
/// ```
/// use serde_json::json;
/// use vauban_contract::canvas::Conflict;
/// let c = Conflict {
///     id: "n1".into(),
///     field: "label".into(),
///     agent_value: json!("from agent"),
///     user_value: json!("from user"),
/// };
/// assert_eq!(c.field, "label");
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Conflict {
    pub id: ItemId,
    pub field: String,
    pub agent_value: serde_json::Value,
    pub user_value: serde_json::Value,
}

/// Result payload for `Command::Annotate`. Returns the assigned id.
///
/// ```
/// use vauban_contract::canvas::AnnotationCreated;
/// let a = AnnotationCreated { id: "ann-1".into() };
/// assert_eq!(a.id, "ann-1");
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnnotationCreated {
    pub id: ItemId,
}

/// Result payload for `Command::ServeCanvas`. Reports the bound URL.
///
/// ```
/// use vauban_contract::canvas::ServeStarted;
/// let s = ServeStarted { url: "http://127.0.0.1:8080".into() };
/// assert!(s.url.starts_with("http"));
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServeStarted {
    pub url: String,
}

/// Result payload for `Command::ApplyUserEdit`. Plain ack.
///
/// ```
/// use vauban_contract::canvas::ApplyOk;
/// let a = ApplyOk { ok: true };
/// assert!(a.ok);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyOk {
    pub ok: bool,
}

/// One user edit applied via `Command::ApplyUserEdit`. `value` is a free
/// JSON value because fields differ across [`CanvasItem`] variants;
/// validation is a core concern.
///
/// SPEC fixes `owner = user` for this command, but the field is carried
/// explicitly so transports can round-trip without dropping it.
///
/// ```
/// use serde_json::json;
/// use vauban_contract::canvas::{OwnerKind, UserEdit};
/// let e = UserEdit {
///     item_id: "n1".into(),
///     field: "label".into(),
///     value: json!("new label"),
///     owner: OwnerKind::User,
/// };
/// assert_eq!(e.field, "label");
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserEdit {
    pub item_id: ItemId,
    pub field: String,
    pub value: serde_json::Value,
    pub owner: OwnerKind,
}

/// Event delivered on a `Command::WatchCanvas` subscription. Either the
/// full state (issued on subscribe + on schema reset) or a typed patch
/// (issued per fs-event).
///
/// ```
/// use vauban_contract::canvas::{WatchEvent, PatchOp};
/// let e = WatchEvent::Patch { ops: vec![PatchOp::Delete { id: "n1".into() }] };
/// let json = serde_json::to_string(&e).unwrap();
/// assert!(json.contains("\"kind\":\"patch\""));
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WatchEvent {
    Snapshot { state: CanvasState },
    Patch { ops: Vec<PatchOp> },
}

/// One change in a [`WatchEvent::Patch`].
///
/// `Upsert` — item changed or added (`owner` reflects current owner).
/// `Delete` — item removed.
/// `Pin` — layout coords moved.
/// `Touch` — field flagged user-touched.
///
/// ```
/// use vauban_contract::canvas::PatchOp;
/// let op = PatchOp::Pin { id: "n1".into(), x: 10.0, y: 20.0 };
/// let json = serde_json::to_string(&op).unwrap();
/// assert!(json.contains("\"op\":\"pin\""));
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PatchOp {
    Upsert { item: CanvasItem, owner: Owner },
    Delete { id: ItemId },
    Pin { id: ItemId, x: f64, y: f64 },
    Touch { id: ItemId, field: String },
}

/// Feature-specific error variants for canvas commands.
///
/// Mapped to top-level [`crate::Error`] via `#[from]`.
///
/// ```
/// use vauban_contract::canvas::CanvasError;
/// let e = CanvasError::SchemaMismatch { expected: 1, found: 2 };
/// assert_eq!(format!("{e}"), "schema mismatch: expected 1, found 2");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CanvasError {
    /// Canvas file at the requested path does not exist.
    #[error("canvas not found: {0}")]
    NotFound(String),

    /// `Annotate` target id does not exist in the canvas.
    #[error("target not found: {0}")]
    TargetNotFound(ItemId),

    /// On-disk `schema_version` is incompatible with this build.
    #[error("schema mismatch: expected {expected}, found {found}")]
    SchemaMismatch { expected: u32, found: u32 },

    /// Snapshot or edit failed structural validation (dangling edge
    /// endpoint, group cycle, label without target, etc).
    #[error("validation failed: {0}")]
    ValidationFailed(String),

    /// Underlying filesystem / network failure. Detail is human-readable;
    /// no error chain is preserved across the wire.
    #[error("io: {0}")]
    Io(String),
}
