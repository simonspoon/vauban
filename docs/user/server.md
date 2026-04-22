# `vauban-server`

Live mermaid diagram viewer. Renders whatever is in the storage root,
pushes updates over Server-Sent Events as soon as the cli writes.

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

## Flags

| Flag           | Default             | Effect                                       |
|----------------|---------------------|----------------------------------------------|
| `--dir <PATH>` | `.vauban/diagrams`  | Storage root. Must match the cli's `--dir`.  |
| `--port <N>`   | `8080`              | TCP port to bind.                            |
| `--host <IP>`  | `127.0.0.1`         | Bind address.                                |

`VAUBAN_DIR` has the same effect as `--dir` — set it once and both
binaries agree automatically.

## Routes

| Route           | Purpose                                                           |
|-----------------|-------------------------------------------------------------------|
| `GET /`         | Dark-mode viewer. mermaid.js renders diagrams in the browser.     |
| `GET /api/diagrams` | JSON array of `DiagramSummary` — `{ id, title, version, updated_at }`. |
| `GET /events`   | Server-Sent Events stream of `DiagramEvent`.                      |

### SSE contract

Each SSE `message` event carries a JSON `DiagramEvent` as its data
field. Two event variants exist (`Created`, `Updated`), and both
include the full mermaid `source` plus the current `version`, so a
client connecting mid-session can render immediately without a
separate fetch:

```
event: message
data: {"event":"updated","id":"abc12345","source":"flowchart TD; A-->B","title":"arch","version":2,"at":1700000000000}
```

A keep-alive ping is sent every 15s so reverse proxies do not drop
the connection.

## Usage pattern

1. Start the server: `vauban-server`.
2. Open `http://127.0.0.1:8080/` in a browser.
3. In another terminal, drive the cli:

   ```bash
   vauban create --source "flowchart LR; A-->B" --title "demo"
   # copy the id from stdout
   vauban update <id> --source "flowchart LR; A-->B-->C"
   ```

The browser re-renders on each create/update without a reload.

## Troubleshooting

- **Viewer stays blank after an update.** The server's fs-watcher may
  have failed to attach (common on network filesystems or very
  restricted sandboxes). The server logs fall back to in-process
  events in that case, so a cli write in a separate process will not
  be seen. Run the cli in the same process environment or use a local
  filesystem.
- **`port in use` on start.** Another `vauban-server` is already
  running, or another process is on the port. Pick a different
  `--port`.
