# Architecture

Vauban is built on the Orokin layered architecture. Four crates sit in a
single Cargo workspace:

| Crate      | Role                                       | Depends on                  |
|------------|--------------------------------------------|-----------------------------|
| `contract` | Pure types. No logic, no I/O.              | `serde`, `thiserror` only   |
| `core`     | Handlers, kernel, ports, default adapters  | `contract`                  |
| `cli`      | `vauban` binary (transport only)            | `contract`, `core`          |
| `server`   | `vauban-server` binary (transport only)     | `contract`, `core`, `axum`  |

The rule is strict: skins (`cli`, `server`) never import each other, and
`contract` has no runtime dependencies on `core` or on skins.

## Layer responsibilities

**Contract** defines the request/response/error surface. The top-level
`Command` enum is the one entry point; one variant per feature. Result
payloads, canvas types, and error variants also live here. Serialization
uses `#[serde(tag = "kind", rename_all = "snake_case")]` so wire shapes
are stable across skins.

**Core** owns behavior. A `Kernel` bundles four ports (`CanvasStore`,
`EventBus`, `IdGen`, `Server`) and dispatches every `Command` to a
handler. Handlers contain all business logic — snapshot validation,
ownership reconciliation, conflict detection, schema-version checks.
Side effects must go through a port — never directly. Default adapters
(fs-backed canvas store, in-memory event bus, base36 id generator,
self-bound server) ship in `core::adapters` and `server::server_adapter`.

**Skins** are transport only. They parse input (argv or HTTP), build a
`Command`, call `Kernel::execute` or `Kernel::subscribe`, and render
the result. No business logic is allowed in a skin handler.

## Data flow

```
  argv / HTTP  ──▶  skin  ──▶  Command  ──▶  Kernel  ──▶  handler
                                                             │
                                                             ▼
                                                           port
                                                             │
                                                             ▼
                                                         adapter
                                                             │
                                                             ▼
                                                     filesystem / bus / …
```

Reads return a `Payload` (a tagged union of every result type) back up
through the kernel to the skin, which serializes it to stdout (cli) or
JSON / SSE (server).

## Port / adapter map

| Port          | Default adapter                            | Purpose                                                        |
|---------------|--------------------------------------------|----------------------------------------------------------------|
| `CanvasStore` | `FsCanvasStore` / `InMemoryCanvasStore`    | Read + atomic-write `<name>.canvas.json` and its layout sidecar |
| `EventBus`    | `InMemoryEventBus`                         | Publish + subscribe `WatchEvent` per canvas path                |
| `IdGen`       | `Base36IdGen` (prod) / `SeqIdGen` (tests)  | Fresh `ItemId`s for `Annotate`                                  |
| `Server`      | `SelfBoundServer` (server skin) / `NoopServer` (cli) | Bind a viewer URL for `ServeCanvas`                  |

`FsCanvasStore` writes both files (`<name>.canvas.json` and
`<name>.canvas.layout.json`) atomically: temp file + rename. Scratch
mode (`path = None`) is unsupported by the fs adapter — wire
`InMemoryCanvasStore` for scratch state.

The CLI skin wires `NoopServer` because `ServeCanvas` belongs to the
server skin — the kernel still requires the port, so a no-op satisfies
construction. `SelfBoundServer` reports the server's own bound URL so
`ServeCanvas` can return it.

## Subscribe vs execute

Most commands are request/response and route through `Kernel::execute`.
`Command::WatchCanvas` is a subscribe shape — it returns a receiver
over `WatchEvent` and must be routed through `Kernel::subscribe`.
The kernel rejects `WatchCanvas` on the execute path explicitly with
`Error::InvalidInput`.

The first event delivered on every subscription is always
`WatchEvent::Snapshot { state }` so a fresh subscriber can render
immediately without a separate `GetCanvas` round-trip. Subsequent
events are `WatchEvent::Patch { ops }` deltas.

## Schema versioning

Canvas files carry a `schema_version: u32` field. The current
constant is `CANVAS_SCHEMA_VERSION = 1`. A read with mismatched
version raises `CanvasError::SchemaMismatch { expected, found }`.
Writes always use `CANVAS_SCHEMA_VERSION`.
