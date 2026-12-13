# simulation/ — headless society engine

Rust crate `society-sim` (library) plus the `society-sim` CLI (`simulation/cli`). Renderer-independent: runs a
settlement of Purana Pul, Nahrabad hour by hour with citizens, households, jobs, money, businesses,
relationships, events and memory.

- Interface: `docs/contracts/engine-contracts.md`, JSON Schemas in `contracts/`.
- Module map and tick order: `docs/architecture/simulation.md`.
- Commands: `cargo run --release -p society-sim-cli -- --help` (`new`, `run`, `inspect`, `verify`, `chronicle`,
  `soak`, `schema`).
- Tests and soak results: `docs/testing/README.md`.

Workstream modules live under `src/` (see AGENTS.md). `src/relationships/` and `src/narratives/` currently hold
their workstreams' standalone engines; wiring them into `World` is the next step for those workstreams. The engine's
runtime social graph is `world::social`.
