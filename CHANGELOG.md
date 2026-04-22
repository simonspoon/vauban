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
