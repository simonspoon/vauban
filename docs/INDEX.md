# docs/INDEX

Progressive-disclosure docs. Read only the file that matches your
current task.

## User docs — how to run the binaries

| Topic                                  | File              | When to read                                        |
|----------------------------------------|-------------------|-----------------------------------------------------|
| `vauban` cli: commands, flags, examples | `user/cli.md`    | Driving the cli from a shell or a script.           |
| `vauban-server`: routes, SSE, flags     | `user/server.md` | Running the viewer or consuming its HTTP/SSE API.   |

## Developer docs — working on the codebase

| Topic                                        | File                 | When to read                                          |
|----------------------------------------------|----------------------|-------------------------------------------------------|
| Orokin layers, crate graph, port/adapter map | `dev/architecture.md` | Orienting before any non-trivial change.             |
| `Command` enum, diagram types, serde shape   | `dev/contract.md`    | Adding a command, changing a payload, or wiring a new skin. |
| `Kernel`, handlers, ports, adapters, file format | `dev/core.md`    | Touching business logic or a side effect.             |
| Test layout and how to run                   | `dev/testing.md`     | Adding or debugging tests.                            |

## Related top-level files

- `README.md` — quickstart and the Orokin contribution pipeline.
- `CHANGELOG.md` — feature log, grouped by release.
