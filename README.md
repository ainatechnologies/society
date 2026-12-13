# SOCIETY

*One world. Countless lives. Your story.*

SOCIETY is a persistent open-world multiplayer life simulation set in the Republic of Daryastan, a fictional
South Asian-inspired country whose capital is Nahrabad. Players create a character, enter society, form
relationships, pursue ambitions and live with the consequences alongside other humans and autonomous AI citizens.
The world does not revolve around the player.

## Layout

| Path | What lives there | Owner |
| --- | --- | --- |
| `simulation/` | Headless, authoritative society engine (Rust). No rendering. | Core engine |
| `game/` | Unreal Engine 5 client project. Reads engine views, sends engine commands. | Unreal |
| `prototypes/web/` | Browser prototype of the core loop against the engine. | Web prototype |
| `backend/` | Identity, persistence service, multiplayer, communication/safety. | Backend workstreams |
| `assets/` | Source art (Blender, references, exports, metadata). Binaries via Git LFS. | Art |
| `tools/` | Blender, asset pipeline, world generation, simulation testing tools. | Per tool |
| `tests/` | Cross-component integration, multiplayer, simulation and performance tests. | Per suite |
| `docs/` | Vision, design, art and world bibles, architecture, contracts, ADRs, milestones, testing. | Per doc |
| `contracts/` | Machine-readable engine contracts (JSON Schema) generated from the engine. | Core engine |
| `infrastructure/` | Deployment and CI infrastructure. | Backend |

Start with [AGENTS.md](AGENTS.md) (who owns what, how to work in parallel), then
[docs/contracts/engine-contracts.md](docs/contracts/engine-contracts.md) (the interface every workstream builds on),
[DEVELOPMENT.md](DEVELOPMENT.md) and [ROADMAP.md](ROADMAP.md).
