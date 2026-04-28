# vauban

[![CI](https://github.com/simonspoon/vauban/actions/workflows/ci.yml/badge.svg)](https://github.com/simonspoon/vauban/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/simonspoon/vauban?display_name=tag&sort=semver)](https://github.com/simonspoon/vauban/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

Vauban is a bidirectional thinking canvas for agent ↔ user
co-deliberation. An agent emits typed shapes (nodes, edges, groups,
labels, annotations) through the `vauban` CLI; a human watches them
appear, drags them around, edits labels, and the server pushes those
edits back over Server-Sent Events. The canvas file on disk is the
source of truth.

Each canvas is two files in your repo:

- `<name>.canvas.json` — semantic state (commit it)
- `<name>.canvas.layout.json` — render state (gitignore-able)

## Install

### Homebrew (macOS + Linux)

```bash
brew install simonspoon/tap/vauban
```

Ships both the `vauban` CLI and the `vauban-server` binary.

### From source

```bash
cargo install --git https://github.com/simonspoon/vauban vauban vauban-server
```

### Build locally

```bash
git clone https://github.com/simonspoon/vauban
cd vauban
cargo build --release --workspace
# binaries in target/release/{vauban, vauban-server}
```

## Usage

### CLI — `vauban`

```bash
# read full canvas state (items + ownership + user-touched flags)
vauban get path/to/doc.canvas.json

# emit (reconcile) agent-owned items from a CanvasSnapshot
vauban emit path/to/doc.canvas.json --snapshot \
    '{"items":[{"kind":"node","id":"n1","label":"design"}]}'

# read snapshot from file or stdin
vauban emit path/to/doc.canvas.json --file snapshot.json
cat snapshot.json | vauban emit path/to/doc.canvas.json

# attach an annotation to an existing item
vauban annotate path/to/doc.canvas.json --target n1 --text "open question"
```

`--json` (global flag) emits the contract-shape result on stdout for
piping into `jq`. Errors always go to stderr as text.

### Server — `vauban-server`

```bash
vauban-server --port 8080          # default host 127.0.0.1
open "http://127.0.0.1:8080/?path=path/to/doc.canvas.json"
```

The viewer is a tldraw canvas wired to the server. It connects to
`/api/canvas/watch` over SSE for live updates and posts user edits
back to `/api/canvas/apply_user_edit` and `/api/canvas/pin`.

## Documentation

Deeper reading lives under `docs/`:

- `docs/user/` — running the binaries (`cli.md`, `server.md`)
- `docs/dev/` — codebase internals (`architecture.md`, `contract.md`,
  `core.md`, `testing.md`)
- `docs/INDEX.md` — topic → file map

## Architecture

Four crates in one Cargo workspace:

```
contract  — shared command/event/error types (no runtime deps)
core      — handlers, ports, in-memory + filesystem adapters
cli       — `vauban` binary (clap skin over core)
server    — `vauban-server` binary (axum skin + SSE + tldraw viewer)
```

See `docs/dev/architecture.md` for the full port/adapter layout.

## Contributing

Issues and PRs welcome. Before opening a PR:

```bash
cargo fmt
cargo clippy --workspace -- -D warnings
cargo test --workspace
```

## License

MIT — see [LICENSE](LICENSE).

### Third-party engines

The viewer skin embeds [tldraw](https://tldraw.dev) as the canvas
engine (per SPEC §Design). tldraw ships under a SaaS license that
requires a "Made with tldraw" attribution when used outside paid
plans. vauban v1 declines a paid plan; the attribution is carried
in the viewer's About panel and in this README. If you fork or
redistribute the viewer, keep the attribution visible.
