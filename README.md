# vauban

Creates, edits, transforms, visualizes, etc. diagrams using mermaid.

Built on the Orokin architecture. See `.orokin/config.toml` for skin + port choices.

## Build

```bash
cargo build --workspace
cargo test --workspace
```

## Add a feature

Use the Orokin pipeline:

1. `/orokin-pdm "<idea>"` — interview + SPEC
2. Follow the pipeline to contract → core → skins → integrate
