# Core

The `core` crate owns behavior. Every side effect flows through a port;
default adapters live in `core::adapters`.

## Kernel

`Kernel` bundles four ports behind `Arc`s so it is cheap to clone:

```rust
pub struct Kernel {
    pub store:  Arc<dyn DiagramStore>,
    pub bus:    Arc<dyn EventBus>,
    pub clock:  Arc<dyn Clock>,
    pub id_gen: Arc<dyn IdGen>,
}
```

Construct one with the builder — all four ports are required or
`build()` returns a static error string:

```rust
let kernel = Kernel::builder()
    .store(Arc::new(FsDiagramStore::new(dir)))
    .bus(Arc::new(FsWatcherBus::new(dir)?))
    .clock(Arc::new(SystemClock::new()))
    .id_gen(Arc::new(Base36IdGen::new()))
    .build()?;
```

Dispatch:

- `Kernel::execute(cmd, principal) -> Result<Payload, Error>` — all
  request/response commands.
- `Kernel::subscribe(filter, principal) -> Result<mpsc::Receiver<DiagramEvent>, Error>` —
  the subscribe shape. Calling `execute` with `Command::WatchDiagram`
  returns `InvalidInput` with a pointer to `subscribe`.

## Payload

`Payload` is a tagged union of every result type a `Command` can
return. Skins match on it to pull out the concrete value. `WatchDiagram`
has no `Payload` variant because it does not flow through `execute`.

## Handlers

Handlers live in `core::handlers`:

- `ping::handle` returns `PingResult { pong: "pong" }`.
- `diagram::create` mints an id via `IdGen`, stamps timestamps via
  `Clock`, writes the record via `DiagramStore::create`, and publishes
  `DiagramEvent::Created` on the bus.
- `diagram::update` reads the existing record, validates it exists,
  bumps `version`, writes via `DiagramStore::update`, and publishes
  `DiagramEvent::Updated`.
- `diagram::list` reads all summaries via `DiagramStore::list`.
- `diagram::watch` calls `EventBus::subscribe(filter)` and returns the
  receiver.

## Ports

| Port          | Required methods                                  |
|---------------|---------------------------------------------------|
| `Clock`       | `now() -> SystemTime`, default `timestamp()` in epoch ms |
| `IdGen`       | `next_id() -> DiagramId`                          |
| `DiagramStore`| `create`, `update`, `get`, `exists`, `list`       |
| `EventBus`    | `publish(event)`, `subscribe(filter) -> Receiver` |

`DiagramStore::exists` returns `Ok(false)` for absent ids rather than
`NotFound`, so callers can cheaply test existence without an error
path.

## Adapters

| Adapter                   | Port           | Notes                                           |
|---------------------------|----------------|-------------------------------------------------|
| `SystemClock`             | `Clock`        | Wraps `SystemTime::now()`                       |
| `Base36IdGen`             | `IdGen`        | 8-char base36, clock + atomic counter seeded    |
| `FsDiagramStore`          | `DiagramStore` | One `<id>.mmd` file per diagram                 |
| `FsWatcherBus`            | `EventBus`     | Notify-based watcher on the storage dir         |
| `InMemoryDiagramStore`    | `DiagramStore` | Tests                                           |
| `InMemoryEventBus`        | `EventBus`     | Tests and cli fallback when watcher fails       |
| `FixedClock`, `SeqIdGen`  | test-only      | Deterministic substitutes for snapshots         |

### File format

`FsDiagramStore` writes files of the shape:

```
---
id: abc12345
title: optional human title
version: 1
created_at: 1700000000000
updated_at: 1700000000000
---
flowchart TD
  A --> B
```

The YAML frontmatter is delimited by `---` lines. Missing delimiters,
unknown fields, or a missing `version` / `created_at` raise
`DiagramError::StoreError`.

### Cross-process events

The fs-watcher bus exists so a server in one process sees writes made
by a cli in another. The watcher fires on filesystem writes, reads the
file back, and emits a reconstructed `DiagramEvent` to local
subscribers. If the platform watcher fails to attach, the cli falls
back to `InMemoryEventBus` (single-process only); the server falls
back to `FsWatcherBus::in_process_only`.
