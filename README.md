# vauban

Creates, edits, transforms, visualizes, etc. diagrams using mermaid.

Built on the Orokin architecture (contract · core · cli · server). See
`.orokin/config.toml` for skin + port choices.

## Build

```bash
cargo build --workspace
cargo test --workspace
```

## Usage

Two binaries ship from this workspace:

- `vauban` — cli skin. Create, update, list mermaid diagrams.
- `vauban-server` — http skin. Dark-mode viewer + SSE live-reload.

### CLI

```bash
# create a diagram (source can come from --source, --file, or stdin)
vauban create --title "arch" --source "flowchart LR; A-->B"
cat diagram.mmd | vauban create --title "arch"

# update an existing diagram (bumps version)
vauban update <id> --file diagram.mmd

# list all diagrams
vauban list

# contract-shape json output
vauban --json list
```

Storage root: `.vauban/diagrams/` (override via `--dir` or `VAUBAN_DIR`).
Each diagram is stored as `<id>.mmd` with a YAML frontmatter header.

### Server

```bash
vauban-server --port 8080          # default host 127.0.0.1
open http://127.0.0.1:8080/        # dark-mode viewer (mermaid.js)
curl http://127.0.0.1:8080/api/diagrams
curl -N http://127.0.0.1:8080/events   # SSE feed of DiagramEvent
```

The server watches `VAUBAN_DIR` via fs-watcher and pushes live updates
over SSE when the cli writes. Cross-process delivery requires a working
platform watcher; falls back to in-process-only if attach fails.

## Docs

More detail lives under `docs/` — progressive disclosure:

- `docs/user/` — how to run the binaries (`cli.md`, `server.md`).
- `docs/dev/` — how the codebase is put together
  (`architecture.md`, `contract.md`, `core.md`, `testing.md`).
- `docs/INDEX.md` — topic → file map.

## Add a feature

Use the Orokin pipeline:

1. `/orokin-pdm "<idea>"` — interview + SPEC
2. Follow the pipeline to contract → core → skins → integrate
