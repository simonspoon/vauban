# Contract

The `contract` crate is the shared type surface. It has no logic, no
I/O, and no dependencies on `core` or the skins. Everything on the wire
between skins, core, and external callers is defined here.

## Commands

`Command` is the top-level request enum. Serialization uses
`#[serde(tag = "kind", rename_all = "snake_case")]`, so `EmitCanvas`
appears on the wire as `{"kind":"emit_canvas", ...}`.

Two command groups, one consumer each:

- agent / cli skin — `GetCanvas`, `EmitCanvas`, `Annotate`
- viewer / server  — `ServeCanvas`, `WatchCanvas`, `ApplyUserEdit`,
  `PinItem`

| Variant          | Shape              | Returns / Errors                                              |
|------------------|--------------------|---------------------------------------------------------------|
| `Ping`           | request/response   | `PingResult`. Health-check placeholder.                       |
| `GetCanvas`      | request/response   | `CanvasState`. `NotFound`, `SchemaMismatch`, `Io`.            |
| `EmitCanvas`     | request/response   | `EmitOutcome`. `SchemaMismatch`, `ValidationFailed`, `Io`.    |
| `Annotate`       | request/response   | `AnnotationCreated`. `TargetNotFound`, `Io`.                  |
| `ServeCanvas`    | request/response   | `ServeStarted`. `Io`.                                         |
| `WatchCanvas`    | subscribe          | `Stream<WatchEvent>` via `Kernel::subscribe`. First event = `Snapshot`. |
| `ApplyUserEdit`  | request/response   | `ApplyOk`. `NotFound`, `ValidationFailed`, `Io`.              |
| `PinItem`        | request/response   | `ApplyOk`. `NotFound`, `Io`.                                  |

`canvas_path = None` on `GetCanvas` / `EmitCanvas` / `Annotate` /
`ServeCanvas` selects scratch mode (in-memory; not supported by
`FsCanvasStore`).

## Principal

Every command carries a `Principal { id, kind }`. `kind` is one of
`Human`, `Agent`, `System`. The cli skin sets `kind = Agent` and
derives `id` from `$USER` or `$USERNAME`; the server skin uses
`anonymous` for v1 since the spec marks auth as a non-goal.

## Canvas types

The `canvas` module owns the feature-shaped types. Highlights:

| Type                | Shape                                                        |
|---------------------|--------------------------------------------------------------|
| `ItemId`            | `String` alias. Stable id across reads, writes, watch events. |
| `CanvasItem`        | `#[serde(tag = "kind")]` enum: `Node`, `Edge`, `Group`, `Label`, `Annotation`. |
| `NodeStyle`         | Closed enum: `Rect`, `Pill`, `Sticky`, `Diamond`, `Cloud`, `Ellipse`. |
| `EdgeStyle`         | Closed enum: `Solid`, `Dashed`, `Dotted`.                    |
| `EdgeHead`          | Closed enum: `Arrow`, `None`, `Both`.                        |
| `AnnotationAnchor`  | `{ position: AnnotationAnchorPos, offset?: Offset }`.        |
| `Owner`             | `{ owner: OwnerKind (Agent \| User), ns?: String }`.         |
| `OwnerMap`          | `HashMap<ItemId, Owner>`. Lives in the canvas file.          |
| `Touched`           | `HashMap<ItemId, Vec<String>>`. Per-(id, field) user-touched flags. |
| `CanvasSnapshot`    | `{ items: Vec<CanvasItem> }`. Agent-emit shape.              |
| `CanvasFile`        | `{ schema_version, owner_map, items }`. On-disk semantic state. |
| `LayoutSidecar`     | `{ schema_version, pins, view, touch_flags }`. On-disk render state. |
| `Pin`               | `{ x, y, edge_anchors? }`.                                   |
| `View` / `Camera`   | Optional viewer pan/zoom + fit hint.                         |
| `CanvasState`       | `GetCanvas` result: `{ items, owner_map, touched }`.         |
| `EmitOutcome`       | `{ applied, conflicts, deleted }`.                           |
| `Conflict`          | `{ id, field, agent_value, user_value }`.                    |
| `UserEdit`          | `{ item_id, field, value, owner }`. Carried in `ApplyUserEdit`. |
| `WatchEvent`        | `Snapshot { state }` \| `Patch { ops }`.                     |
| `PatchOp`           | `Upsert { item, owner }` \| `Delete { id }` \| `Pin { id, x, y }` \| `Touch { id, field }`. |

`CanvasItem` carries no coords and no owner. Coords live in
`LayoutSidecar.pins`; ownership lives in `CanvasFile.owner_map`.

The schema version constant is `CANVAS_SCHEMA_VERSION = 1`.

## Errors

`Error` is the top-level error returned by `Kernel::execute`. Feature
errors convert via `#[from]`, so handlers return their specific error
type and use `?` to widen.

| `Error` variant | When                                              |
|-----------------|---------------------------------------------------|
| `NotFound`      | Generic absent resource                           |
| `InvalidInput`  | Bad shape or wrong command on wrong entry point   |
| `Storage`       | Generic storage failure                           |
| `Internal`      | Invariant violation or unreachable branch         |
| `Canvas`        | Wraps `CanvasError` from canvas handlers          |

`CanvasError` uses `#[serde(tag = "kind")]` and has five variants:

- `NotFound(String)` — canvas file at the requested path missing.
- `TargetNotFound(ItemId)` — `Annotate` target id absent.
- `SchemaMismatch { expected, found }` — incompatible on-disk version.
- `ValidationFailed(String)` — dangling edge endpoint, group cycle,
  label without target, duplicate id within a snapshot.
- `Io(String)` — fs / network failure. Detail is human-readable;
  no error chain crosses the wire.

## Versioning

The contract is pinned per skin via a `FROZEN_CONTRACT_REF` comment at
the top of each skin's `lib.rs` / `main.rs`. When the contract changes,
each skin is re-pinned after it adapts — the pin tells future readers
which revision that skin was wired against.
