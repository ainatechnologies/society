# AGENTS.md — working in this repository

Many agents (Devin sessions) and humans work here in parallel. These rules keep that safe.

## Golden rules

1. **The engine is the authority.** All persistent society state (people, money, jobs, property, relationships,
   events) lives in `simulation/`. Clients and services read it through *views* and change it only through
   validated *commands*. Nothing else mutates money, ownership, employment or persistent state.
2. **Stay in your lane.** Only edit paths your workstream owns (table below). Need a change elsewhere? Open a PR
   that touches only that path and tag its owner, or ask the core engine owner to extend a contract.
3. **Contracts first.** Cross-workstream interfaces are documented in `docs/contracts/` and generated as JSON
   Schema in `contracts/`. Change a contract with an ADR in `docs/decisions/` and a version bump.
4. **Small PRs, branch per change.** Branch `devin/<timestamp>-<slug>`, PR into `main`. Keep CI green.
5. **Prove it.** PR descriptions state what was actually run (tests, sims, builds, renders). Never claim a build,
   launch, playtest or performance number you did not observe. Untested is written as untested.
6. **No secrets in the repo.** Keys go in Devin Secrets / CI secrets.
7. **Fictional world.** Names, institutions and places are original to Daryastan. Do not copy real brands,
   products or other games' assets.

## Ownership map

| Workstream | Owns | Builds on |
| --- | --- | --- |
| Core engine | `Cargo.toml`, `simulation/src/{lib,ids,time,config,world/*,commands,views,persistence,invariants,metrics,generator,names}.rs`, `simulation/cli/`, `contracts/`, `docs/contracts/`, `tools/simulation-testing/`, `tests/simulation/` | — |
| Economy | `simulation/src/economy/` (ledger rules stay atomic and validated), `simulation/src/institutions/`, `docs/game-design/economy.md` | engine contracts |
| Relationships | `simulation/src/relationships/`, `docs/game-design/relationships.md` | citizens, events |
| Citizens | `simulation/src/citizens/`, `simulation/src/autonomy/`, `docs/game-design/citizens.md` | engine contracts |
| Narrative | `simulation/src/narratives/`, `docs/game-design/narrative.md` | events, memory |
| Identity & persistence | `backend/identity/`, `backend/persistence/`, `docs/architecture/persistence.md` | save format, commands |
| Multiplayer | `backend/multiplayer/`, `tests/multiplayer/`, `docs/architecture/multiplayer.md` | commands, views |
| Chat & safety | `backend/communication/`, `docs/architecture/communication-safety.md` | identity |
| Character creation | `game/` character-creator UI, `docs/game-design/character-creation.md` | `CreateCharacter` command |
| Unreal | `game/` (except character creator UI), `docs/architecture/unreal.md` | views, commands |
| Character model | `assets/characters/`, `assets/animations/`, `tools/blender/`, `docs/art-bible/characters.md` | art bible |
| World & art bible | `docs/world-bible/`, `docs/art-bible/`, `assets/references/` | — |
| Web prototype | `prototypes/web/` | CLI / views JSON |

Cross-cutting files (`README.md`, `AGENTS.md`, `DEVELOPMENT.md`, `ROADMAP.md`, `.github/`) are owned by the core
engine workstream; propose edits by PR.

## Working against the engine

- Build and test: `cargo test --workspace` (see DEVELOPMENT.md).
- Headless runner: `cargo run --release -p society-sim-cli -- --help`.
- Stable ids are typed (`CitizenId`, `HouseholdId`, `BusinessId`, `PropertyId`, `AccountId`, `EventId`, `TxId`),
  dense, never reused. Display prefixes: `cit-`, `hh-`, `biz-`, `prop-`, `acct-`, `evt-`, `tx-`.
- Money is integer paisa (`i64`); 100 paisa = 1 sikka (SKA). Never use floats for money.
- One tick = one in-world hour; 30-day months, 360-day years, Sunday is the rest day.
- Domain modules (economy, relationships, citizens, narrative) are owned by their workstreams but compiled into
  one crate: keep the public functions the engine calls stable, and run the full test suite and a 1-year
  `soak` before merging.
- Determinism: all randomness comes from `World::rng` (seeded ChaCha8). No `thread_rng`, no wall-clock time, no
  `HashMap` iteration order in simulation logic. Same seed + same commands = same world.

## Coordination

Status and handoffs go through the Devin board and the PR. Tag only the owner who must act.
