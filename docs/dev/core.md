# Core

The `core` crate owns behavior. Every side effect flows through a port;
default adapters live in `core::adapters` (with a server-only
`SelfBoundServer` adapter in the server skin).

## Kernel

`Kernel` bundles four ports behind `Arc`s so it is cheap to clone:

```rust
pub struct Kernel {
    pub store:  Arc<dyn CanvasStore>,
    pub bus:    Arc<dyn EventBus>,
    pub id_gen: Arc<dyn IdGen>,
    pub server: Arc<dyn Server>,
}
```

Construct one with the builder — all four ports are required or
`build()` returns a static error string:

```rust
let kernel = Kernel::builder()
    .store(Arc::new(FsCanvasStore::new()))
    .bus(Arc::new(InMemoryEventBus::new()))
    .id_gen(Arc::new(Base36IdGen::new()))
    .server(Arc::new(NoopServer::new("http://127.0.0.1:0")))
    .build()?;
```

Dispatch:

- `Kernel::execute(cmd, principal) -> Result<Payload, Error>` — all
  request/response commands.
- `Kernel::subscribe(path, principal) -> Result<mpsc::Receiver<WatchEvent>, Error>` —
  the subscribe shape. Calling `execute` with `Command::WatchCanvas`
  returns `InvalidInput` with a pointer to `subscribe`.

## Payload

`Payload` is a tagged union of every result type a `Command` can
return. Skins match on it to pull out the concrete value. `WatchCanvas`
has no `Payload` variant because it does not flow through `execute`.

```rust
enum Payload {
    Ping(PingResult),
    CanvasState(CanvasState),
    EmitOutcome(EmitOutcome),
    AnnotationCreated(AnnotationCreated),
    ServeStarted(ServeStarted),
    ApplyOk(ApplyOk),
}
```

## Handlers

Handlers live in `core::handlers`:

- `ping::handle` returns `PingResult { pong: "pong" }`.
- `canvas::get` reads the canvas file + layout sidecar through
  `CanvasStore` and returns `CanvasState { items, owner_map, touched }`.
- `canvas::emit` reconciles agent-owned items with the supplied
  snapshot. Rules:
    - validate snapshot first (ids unique, refs resolve, no group
      self-cycles); fail before any side effect.
    - id collision against a user-owned item → `ValidationFailed`.
    - agent-owned items missing from the snapshot → deleted.
    - user-owned items → never touched.
    - fields the user has touched on agent-owned items → sticky;
      the agent's intended value reported in `EmitOutcome.conflicts`.
    - on success, write canvas + layout atomically and publish the
      delta as `WatchEvent::Patch { ops }`.
- `canvas::annotate` mints an id via `IdGen`, appends a new
  `Annotation` item with the given target + text, writes, publishes.
- `canvas::serve` delegates to the `Server` port and returns the
  bound URL.
- `canvas::apply` applies one `UserEdit { item_id, field, value }`
  to the store, marks the field user-touched in the layout sidecar,
  publishes the change.
- `canvas::pin` updates `LayoutSidecar.pins[id]` and publishes a
  `PatchOp::Pin`.
- `canvas::watch` registers a subscriber on the bus, sends an initial
  `WatchEvent::Snapshot`, and forwards subsequent published events.

## Ports

| Port          | Required methods                                                         |
|---------------|--------------------------------------------------------------------------|
| `CanvasStore` | `read`, `read_layout`, `write`, `exists`                                  |
| `EventBus`    | `publish(path, event)`, `subscribe(path) -> Receiver<WatchEvent>`         |
| `IdGen`       | `next_id() -> ItemId`                                                     |
| `Server`      | `bind(canvas_path, port) -> Result<String, CanvasError>`                  |

`CanvasStore::write` is required to be atomic — write to a temp file,
rename. Both files (semantic + sidecar) are written on every `write`
call; if the sidecar fails after the canvas write, the canvas write is
left intact (the sidecar can be rebuilt by the viewer).

`CanvasStore::exists` returns `false` for unknown paths rather than
`NotFound`, so callers can cheaply test existence without an error
path.

## Adapters

| Adapter                  | Port           | Notes                                                          |
|--------------------------|----------------|----------------------------------------------------------------|
| `FsCanvasStore`          | `CanvasStore`  | One `<name>.canvas.json` + sidecar per canvas; atomic writes   |
| `InMemoryCanvasStore`    | `CanvasStore`  | Tests + scratch mode (in-memory `None` slot)                   |
| `InMemoryEventBus`       | `EventBus`     | Per-path fan-out; safe for prod when no cross-process delivery |
| `Base36IdGen`            | `IdGen`        | 8-char base36, epoch-millis seed + atomic counter              |
| `SeqIdGen`               | `IdGen`        | Test-only, deterministic `ann-NNNN`                            |
| `NoopServer`             | `Server`       | Returns a fixed url; cli wiring + tests                        |
| `SelfBoundServer`        | `Server`       | Server skin: returns its own bound URL                         |

### File format

`FsCanvasStore` writes `<name>.canvas.json` and
`<name>.canvas.layout.json` side by side. Both are pretty-printed
JSON. The `<name>.canvas.json` shape:

```json
{
  "schema_version": 1,
  "owner_map": {
    "n1": { "owner": "agent" }
  },
  "items": [
    { "kind": "node", "id": "n1", "label": "design" }
  ]
}
```

Sidecar (`<name>.canvas.layout.json`):

```json
{
  "schema_version": 1,
  "pins": { "n1": { "x": 120, "y": 80 } },
  "view": { "camera": { "x": 0, "y": 0, "zoom": 1 }, "fit": false },
  "touch_flags": { "n1": ["label"] }
}
```

A read with `schema_version != CANVAS_SCHEMA_VERSION` raises
`CanvasError::SchemaMismatch { expected, found }`. Malformed JSON
(missing fields, type errors) raises `CanvasError::ValidationFailed`.

### Cross-process events

`InMemoryEventBus` is fan-out within a single process: a viewer that
shares a kernel with the writer sees every change. The `vauban-server`
process accepts user edits from the browser and re-publishes through
the same bus, so all SSE subscribers on that server see them
immediately. Cross-process delivery between an agent CLI and a server
process is not wired in v1 — agents write through the server's HTTP
API (or share the canvas file and trigger a re-`get`).
