# vauban

[![CI](https://github.com/simonspoon/vauban/actions/workflows/ci.yml/badge.svg)](https://github.com/simonspoon/vauban/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/simonspoon/vauban?display_name=tag&sort=semver)](https://github.com/simonspoon/vauban/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

Create, edit, transform, and visualize [mermaid](https://mermaid.js.org/)
diagrams from the CLI with a live dark-mode web viewer.

Agents write diagrams through the `vauban` CLI; humans watch them
render live in a browser served by `vauban-server` over Server-Sent
Events. Backed by the filesystem — diagrams are plain `.mmd` files
with YAML frontmatter, so they diff and commit cleanly.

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

Storage root: `.vauban/diagrams/` (override via `--dir` or
`VAUBAN_DIR`). Each diagram is stored as `<id>.mmd` with a YAML
frontmatter header so it survives git history cleanly.

### Server — `vauban-server`

```bash
vauban-server --port 8080          # default host 127.0.0.1
open http://127.0.0.1:8080/        # dark-mode viewer (mermaid.js)
curl http://127.0.0.1:8080/api/diagrams
curl -N http://127.0.0.1:8080/events   # SSE feed of DiagramEvent
```

The server watches `VAUBAN_DIR` via a filesystem watcher and pushes
live updates over SSE when the CLI writes. Cross-process delivery
requires a working platform watcher; falls back to in-process-only
if attach fails.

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
core      — handlers, ports, filesystem adapters
cli       — `vauban` binary (clap skin over core)
server    — `vauban-server` binary (axum skin + SSE + static viewer)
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
