# `vauban-server`

Live tldraw-based canvas viewer for vauban. Renders a `<name>.canvas.json`
file in a browser, pushes changes over Server-Sent Events, and accepts
user edits (drag, label change) back over POST.

## Install

From the workspace root:

```bash
cargo build --release
./target/release/vauban-server --help
```

## Running

```bash
vauban-server --port 8080
# serving http://127.0.0.1:8080
```

The server binds localhost-only by default. Override with `--host
0.0.0.0` to expose it on the LAN. There is no authentication — v1
assumes a trusted local environment.

If the port is already in use, the server prints
`error: port <n> in use` to stderr and exits with code 1.

Open the viewer with the canvas path as a query string:

```
http://127.0.0.1:8080/?path=path/to/doc.canvas.json
```

## Flags

| Flag           | Default       | Effect                                       |
|----------------|---------------|----------------------------------------------|
| `--port <N>`   | `8080`        | TCP port to bind.                            |
| `--host <IP>`  | `127.0.0.1`   | Bind address.                                |

There is no `--dir` or `VAUBAN_DIR` — each request names the canvas
path explicitly.

## Routes

| Route                              | Method | Purpose                                                              |
|------------------------------------|--------|----------------------------------------------------------------------|
| `/`                                | GET    | Static dark-mode tldraw viewer.                                      |
| `/api/canvas?path=<P>`             | GET    | `Command::GetCanvas` → `CanvasState`.                                |
| `/api/canvas/emit`                 | POST   | `Command::EmitCanvas` → `EmitOutcome`. Body: `{canvas_path?, snapshot}`. |
| `/api/canvas/annotate`             | POST   | `Command::Annotate` → `AnnotationCreated`. Body: `{canvas_path?, target_id, text, anchor?}`. |
| `/api/canvas/serve`                | POST   | `Command::ServeCanvas` → `ServeStarted`. Body: `{canvas_path?, port?}`. |
| `/api/canvas/watch?path=<P>`       | GET    | `Command::WatchCanvas` → SSE stream of `WatchEvent`.                 |
| `/api/canvas/apply_user_edit`      | POST   | `Command::ApplyUserEdit` → `ApplyOk`. Body: `{canvas_path, edit}`.   |
| `/api/canvas/pin`                  | POST   | `Command::PinItem` → `ApplyOk`. Body: `{canvas_path, item_id, x, y}`. |

The committed `server/api-schema.json` is the canonical wire shape;
regenerate it with the `gen-schema` binary after a contract change
(see `docs/dev/testing.md`).

### SSE contract

`GET /api/canvas/watch?path=<P>` returns a stream of JSON `WatchEvent`
values. The first event is always `WatchEvent::Snapshot` carrying the
full `CanvasState`; subsequent events are `WatchEvent::Patch` deltas.

```
event: message
data: {"kind":"snapshot","state":{"items":[…],"owner_map":{…},"touched":{…}}}

event: message
data: {"kind":"patch","ops":[{"op":"pin","id":"n1","x":120,"y":80}]}
```

`PatchOp` variants: `upsert` (item added or changed), `delete`,
`pin` (layout move), `touch` (field flagged user-touched). A keep-alive
ping is sent on the SSE channel so reverse proxies do not drop the
connection.

## Usage pattern

1. Start the server: `vauban-server`.
2. In another terminal, prepare or seed a canvas:

   ```bash
   vauban emit doc.canvas.json --snapshot \
       '{"items":[{"kind":"node","id":"n1","label":"design"},
                   {"kind":"node","id":"n2","label":"ship"},
                   {"kind":"edge","id":"e1","from":"n1","to":"n2"}]}'
   ```

3. Open `http://127.0.0.1:8080/?path=doc.canvas.json` in a browser.
4. Drag nodes, edit labels — the viewer round-trips through
   `apply_user_edit` and `pin`. Every connected viewer sees the
   change via SSE.
5. From the agent side, run another `vauban emit` to update items;
   the viewer re-renders without a reload.

## Troubleshooting

- **Viewer stays blank.** Confirm `?path=` matches the canvas file the
  agent is writing. Also check the file actually exists — the server
  reports `CanvasError::NotFound` as a 404.
- **`port in use` on start.** Another `vauban-server` is already
  running, or another process is on the port. Pick a different
  `--port`.
- **Edits do not persist after reload.** Layout-only state (drag
  positions) lives in `<name>.canvas.layout.json`. If that sidecar is
  missing or unwritable the viewer can still render but pins drop on
  reload.
