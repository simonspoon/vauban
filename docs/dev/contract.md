# Contract

The `contract` crate is the shared type surface. It has no logic, no
I/O, and no dependencies on `core` or the skins. Everything on the wire
between skins, core, and external callers is defined here.

## Commands

`Command` is the top-level request enum. Serialization uses
`#[serde(tag = "kind", rename_all = "snake_case")]`, so `CreateDiagram`
appears on the wire as `{"kind":"create_diagram", ...}`.

| Variant          | Shape              | Purpose                                              |
|------------------|--------------------|------------------------------------------------------|
| `Ping`           | request/response   | Health-check placeholder. Returns `PingResult`.      |
| `CreateDiagram`  | request/response   | New diagram from mermaid source. Returns `DiagramCreated`. |
| `UpdateDiagram`  | request/response   | Overwrite; bumps `version`. Returns `DiagramUpdated`. |
| `ListDiagrams`   | request/response   | Enumerate summaries. Returns `Vec<DiagramSummary>`.  |
| `WatchDiagram`   | subscribe          | Stream of `DiagramEvent`. Must route via `Kernel::subscribe`. |

## Principal

Every command carries a `Principal { id, kind }`. `kind` is one of
`Human`, `Agent`, `System`. The cli skin derives `id` from `$USER` or
`$USERNAME`; the server skin hard-codes `"anonymous"` for v1 since the
spec marks auth as a non-goal.

## Diagram types

| Type              | Shape                                                      |
|-------------------|------------------------------------------------------------|
| `DiagramId`       | `#[serde(transparent)]` newtype over `String`              |
| `Timestamp`       | `#[serde(transparent)]` newtype over `i64` (epoch millis)  |
| `DiagramSummary`  | `{ id, title, version, updated_at }`                       |
| `DiagramCreated`  | `{ id, created_at }` — initial version is always 1         |
| `DiagramUpdated`  | `{ id, version, updated_at }`                              |
| `DiagramEvent`    | `#[serde(tag = "event")]` enum — `Created` or `Updated`    |

`DiagramEvent::Created` and `DiagramEvent::Updated` carry full source
text and the current `version`, so a fresh subscriber can render the
diagram from the first event it receives without calling back to
fetch source. `Deleted` is reserved but not emitted — v1 has no delete
command.

## Errors

`Error` is the top-level error returned by `Kernel::execute`. Feature
errors (currently only `DiagramError`) convert via `#[from]`, so
handlers return their specific error type and use `?` to widen.

| `Error` variant | When                                              |
|-----------------|---------------------------------------------------|
| `NotFound`      | Generic absent resource                           |
| `InvalidInput`  | Bad shape or wrong command on wrong entry point   |
| `Storage`       | Generic storage failure                           |
| `Internal`      | Invariant violation or unreachable branch         |
| `Diagram`       | Wraps `DiagramError` from diagram handlers        |

`DiagramError` uses `#[serde(tag = "kind")]` and has three variants:
`NotFound(DiagramId)`, `InvalidSyntax(String)`, and
`StoreError(String)`.

## Versioning

The contract is pinned per skin via a `FROZEN_CONTRACT_REF` comment at
the top of each skin's `lib.rs` / `main.rs`. When the contract changes,
each skin is re-pinned after it adapts — the pin tells future readers
which revision that skin was wired against.
