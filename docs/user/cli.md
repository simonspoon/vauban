# `vauban` CLI

Create, update, and list mermaid diagrams on disk. Paired with
`vauban-server` for live browser viewing, but usable standalone.

## Install

From the workspace root:

```bash
cargo build --release
./target/release/vauban --help
```

## Storage

Diagrams live in `.vauban/diagrams/` by default. Each diagram is one
file named `<id>.mmd` with a YAML frontmatter header (id, title,
version, timestamps) followed by the mermaid source.

Override the storage root with `--dir <path>` or the `VAUBAN_DIR`
environment variable.

## Commands

### `create`

Create a new diagram. Source may come from `--source`, `--file`, or
stdin — in that priority order.

```bash
vauban create --source "flowchart LR; A-->B" --title "arch"
vauban create --file diagram.mmd --title "arch"
cat diagram.mmd | vauban create --title "arch"
```

Prints the new diagram id on stdout. With `--json`, prints a
`DiagramCreated { id, created_at }` payload.

### `update`

Overwrite an existing diagram. Bumps `version` by one.

```bash
vauban update abc12345 --file diagram.mmd
echo "flowchart TD; X-->Y" | vauban update abc12345
```

Prints `<id> v<n>` on stdout. With `--json`, prints a
`DiagramUpdated { id, version, updated_at }` payload.

Returns an error if the id does not exist.

### `list`

Enumerate every diagram as a row (id, title, version, updated_at).

```bash
vauban list
vauban --json list   # JSON array of DiagramSummary
```

### `ping`

Health-check placeholder. Prints `pong`.

## Global flags

| Flag                   | Effect                                                   |
|------------------------|----------------------------------------------------------|
| `--dir <PATH>`         | Storage root. Default `.vauban/diagrams`.                |
| `--json`               | Emit contract-shaped JSON to stdout; errors still go to stderr as text. |
| `-h, --help`           | Print help.                                              |
| `-V, --version`        | Print version.                                           |

`VAUBAN_DIR` has the same effect as `--dir`.

## Exit codes

| Code | Meaning                            |
|------|------------------------------------|
| `0`  | Success                            |
| `1`  | Any error (message on stderr)      |

## JSON output

With `--json`, the CLI writes the **inner** contract payload, not the
`Payload` wrapper. This keeps stdout on stable contract shapes that
downstream tools can parse directly. Errors are never JSON — they are
written to stderr as human-readable text, so piping stdout into `jq`
is safe.

Examples:

```bash
vauban --json create --source "flowchart TD; A-->B" | jq .id
vauban --json list | jq '.[] | select(.version > 1)'
```
