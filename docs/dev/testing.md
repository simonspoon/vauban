# Testing

Tests are split by crate and kind. Run the full suite with:

```bash
cargo test --workspace
```

## Unit tests

Inline `#[cfg(test)] mod tests` blocks live next to the code they
cover:

- `contract/` — doc-tests on the types. Each struct and enum has an
  example in its rustdoc that `cargo test --doc -p vauban-contract`
  compiles and runs.
- `core/` — adapter tests (in-memory + fs round-trips, sidecar
  layout, atomic-write semantics), kernel builder tests, handler
  validation logic.
- `cli/` — snapshot-resolution tests (`--snapshot` vs `--file` vs
  stdin), anchor-JSON parsing.

## Integration tests

| Path                            | Covers                                                             |
|---------------------------------|--------------------------------------------------------------------|
| `core/tests/canvas_handlers.rs` | End-to-end handler flows through a kernel with in-memory ports     |
| `cli/tests/snapshot.rs`         | Stdout shape for each subcommand (via `assert_cmd`)                |
| `cli/tests/json_roundtrip.rs`   | `--json` output parses back to the contract types                  |
| `server/tests/http_tests.rs`    | Axum router contract — routes, status codes, request/response bodies |
| `server/tests/gui_tests.rs`     | Static viewer asset shape + SSE wire framing                       |

### CLI tests

`cli/tests/` uses `assert_cmd` to spawn the compiled `vauban` binary
against a `tempdir`-rooted canvas path. Snapshot tests assert
structural substrings rather than exact byte-for-byte output, so
minor format tweaks do not churn the test file.

### Server tests

`server/tests/http_tests.rs` builds the real router with in-memory
adapters and calls it via `tower::ServiceExt::oneshot`, which avoids
binding a TCP port. `gui_tests.rs` covers the static viewer assets
and SSE event framing.

## Schema generation

`server/api-schema.json` is emitted by the `gen-schema` binary in
`server/src/bin/gen_schema.rs`. Regenerate after a contract change:

```bash
cargo run -p vauban-server --bin gen-schema > server/api-schema.json
```

The file is committed so the `schema_matches_contract` test (in
`server/src/schema.rs`) flags unintended contract changes.
