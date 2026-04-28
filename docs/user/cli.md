# `vauban` CLI

Drive a vauban canvas from the command line. The CLI is the **agent
skin** per SPEC: agents read state, emit reconciling snapshots, and
attach annotations. `vauban-server` runs the viewer that the human
sits in front of.

## Install

From the workspace root:

```bash
cargo build --release
./target/release/vauban --help
```

## Storage

A vauban canvas is two JSON files alongside each other:

```
path/to/doc.canvas.json         # semantic state (commit)
path/to/doc.canvas.layout.json  # render state (gitignore-able)
```

The CLI takes the canvas path as a positional argument on every
non-`ping` subcommand. There is no global `--dir` and no `VAUBAN_DIR`
— each canvas stands on its own.

A canvas path of *omitted* selects **scratch mode** (in-memory only).
The fs-backed store does not support scratch — pass an explicit
`<name>.canvas.json` for any persistent canvas.

## Subcommands

### `ping`

Health-check placeholder. Prints `pong` (or `{"pong":"pong"}` with
`--json`).

```bash
vauban ping
```

### `get`

Read full canvas state — items, ownership, user-touched fields.

```bash
vauban get path/to/doc.canvas.json
vauban --json get path/to/doc.canvas.json | jq '.items | length'
```

Plain output prints a one-line summary plus an item-kind / item-id
table. `--json` emits the inner `CanvasState` payload.

### `emit`

Reconcile agent-owned items with a `CanvasSnapshot`. Source resolution
order: `--snapshot <JSON>` > `--file <PATH>` > stdin.

```bash
vauban emit path/to/doc.canvas.json \
    --snapshot '{"items":[{"kind":"node","id":"n1","label":"design"}]}'

vauban emit path/to/doc.canvas.json --file snapshot.json
cat snapshot.json | vauban emit path/to/doc.canvas.json
```

Reconciliation rules (handler-side):

- agent-owned items missing from the snapshot → deleted
- user-owned items → never touched
- fields the user has touched on agent-owned items → sticky; the
  agent's intended value is reported as a `Conflict`

Plain output prints `applied / conflicts / deleted` counts plus a
per-item listing. `--json` emits the inner `EmitOutcome` payload.

### `annotate`

Attach a single annotation to an existing item. Sugar over `emit` for
a one-line agent comment that should not perturb the rest of the
canvas.

```bash
vauban annotate path/to/doc.canvas.json --target n1 --text "open question"

# optional anchor JSON
vauban annotate path/to/doc.canvas.json --target n1 --text "see ADR-12" \
    --anchor '{"position":"top_right"}'
```

Plain output prints the new annotation id. `--json` emits
`AnnotationCreated { id }`.

The `--target` id must already exist on the canvas, otherwise the
command fails with `CanvasError::TargetNotFound`.

## Global flags

| Flag           | Effect                                                         |
|----------------|----------------------------------------------------------------|
| `--json`       | Emit contract-shape JSON on stdout; errors stay on stderr.     |
| `-h, --help`   | Print help.                                                    |
| `-V, --version`| Print version.                                                 |

## Exit codes

| Code | Meaning                            |
|------|------------------------------------|
| `0`  | Success                            |
| `1`  | Any error (message on stderr)      |

## JSON output

With `--json`, the CLI writes the **inner** contract payload, not the
`Payload` wrapper. This keeps stdout on stable contract shapes that
downstream tools can parse directly. Errors are never JSON — they go
to stderr as human-readable text, so piping stdout into `jq` is safe.

```bash
vauban --json get doc.canvas.json | jq '.owner_map | keys'
vauban --json emit doc.canvas.json --file snap.json | jq .conflicts
```
