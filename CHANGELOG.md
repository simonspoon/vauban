# Changelog

## [Unreleased]

### Added
- Initial Orokin scaffolding.
- feat: diagram-live-view. Agent creates/updates mermaid diagrams via
  `vauban` cli; human watches them render live in a dark-mode web
  viewer served by `vauban-server` (SSE push, mermaid.js client-side
  render). New Commands: `CreateDiagram`, `UpdateDiagram`,
  `ListDiagrams`, `WatchDiagram` (subscribe). New ports:
  `DiagramStore`, `EventBus`, `IdGen`, extended `Clock`. Fs-backed
  adapters (`.vauban/diagrams/<id>.mmd` with YAML frontmatter) +
  fs-watcher bus for cross-process live delivery. Cli subcommands
  `create` / `update` / `list` with `--source` / `--file` / stdin
  input, `--json` output, `--dir` / `VAUBAN_DIR` override. Server
  routes `GET /api/diagrams`, `GET /events` (SSE), `GET /` (viewer),
  port-in-use surface on bind failure.
- contract: vauban canvas pivot **\[provisional]**. Replaces the
  diagram (mermaid) commands with a typed canvas for bidirectional
  agent↔user co-deliberation. New `canvas` module: `CanvasItem`
  tagged enum (`Node`, `Edge`, `Group`, `Label`, `Annotation`) with
  closed style enums (`NodeStyle`, `EdgeStyle`, `EdgeHead`,
  `AnnotationAnchorPos`); `CanvasSnapshot` (agent emit); `CanvasFile`
  (on-disk semantic state, `<name>.canvas.json`); `LayoutSidecar`
  (on-disk render state, `<name>.canvas.layout.json`) with `Pin`,
  `View`, `Camera`, `EdgeAnchor`; `Owner` / `OwnerKind` / `OwnerMap`
  + `Touched` index; `CanvasState` (Get result), `EmitOutcome` +
  `Conflict` (Emit result), `AnnotationCreated`, `ServeStarted`,
  `ApplyOk`, `UserEdit`; `WatchEvent` (`Snapshot` | `Patch`) with
  typed `PatchOp` (`Upsert` / `Delete` / `Pin` / `Touch`);
  `CANVAS_SCHEMA_VERSION = 1`; `CanvasError` variants `NotFound`,
  `TargetNotFound`, `SchemaMismatch { expected, found }`,
  `ValidationFailed`, `Io`.
  New Commands: `GetCanvas`, `EmitCanvas`, `Annotate`,
  `ServeCanvas`, `WatchCanvas` (subscribe → `Stream<WatchEvent>`),
  `ApplyUserEdit`. Top-level `Error` swaps `Diagram(...)` for
  `Canvas(...)`.

### Removed (breaking)
- contract: mermaid diagram path retired. Removed `diagram` module
  (`DiagramId`, `Timestamp`, `DiagramCreated`, `DiagramUpdated`,
  `DiagramSummary`, `DiagramEvent`, `DiagramError`) and the
  `CreateDiagram`, `UpdateDiagram`, `ListDiagrams`, `WatchDiagram`
  command variants. Replaced by the canvas pivot above.
