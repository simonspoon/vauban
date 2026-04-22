# Architecture

Vauban is built on the Orokin layered architecture. Four crates sit in a
single Cargo workspace:

| Crate      | Role                                    | Depends on                  |
|------------|-----------------------------------------|-----------------------------|
| `contract` | Pure types. No logic, no I/O.           | `serde`, `thiserror` only   |
| `core`     | Handlers, kernel, ports, default adapters | `contract`                |
| `cli`      | `vauban` binary (transport only)         | `contract`, `core`          |
| `server`   | `vauban-server` binary (transport only)  | `contract`, `core`, `axum`  |

The rule is strict: skins (`cli`, `server`) never import each other, and
`contract` has no runtime dependencies on `core` or on skins.

## Layer responsibilities

**Contract** defines the request/response/error surface. The top-level
`Command` enum is the one entry point; one variant per feature. Result
payloads and error variants also live here. Serialization uses
`#[serde(tag = "kind", rename_all = "snake_case")]` so wire shapes are
stable across skins.

**Core** owns behavior. A `Kernel` bundles four ports (`Clock`, `IdGen`,
`DiagramStore`, `EventBus`) and dispatches every `Command` to a handler.
Handlers contain all business logic. Side effects must go through a
port — never directly. Default adapters (fs-backed store, fs-watcher
bus, system clock, base36 id generator) ship in `core::adapters`.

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
                                                     filesystem / clock / …
```

Reads return a `Payload` (a tagged union of every result type) back up
through the kernel to the skin, which serializes it to stdout (cli) or
JSON/SSE (server).

## Port / adapter map

| Port          | Default adapter                     | Purpose                                     |
|---------------|-------------------------------------|---------------------------------------------|
| `Clock`       | `SystemClock`                       | Wall-clock + epoch-ms timestamps            |
| `IdGen`       | `Base36IdGen`                       | 8-char base36 diagram ids                   |
| `DiagramStore`| `FsDiagramStore`                    | One `<id>.mmd` file per diagram             |
| `EventBus`    | `FsWatcherBus` / `InMemoryEventBus` | Publish + subscribe to `DiagramEvent`       |

The fs-watcher bus observes filesystem writes and reconstructs events
for local subscribers, which is how the server sees changes written by
a separate cli process. When the platform watcher cannot attach, the
cli falls back to `InMemoryEventBus` (single-process only) and the
server falls back to `FsWatcherBus::in_process_only`.

## Subscribe vs execute

Most commands are request/response and route through `Kernel::execute`.
`Command::WatchDiagram` is a subscribe shape — it returns a receiver
over `DiagramEvent` and must be routed through `Kernel::subscribe`.
The kernel rejects `WatchDiagram` on the execute path explicitly.
