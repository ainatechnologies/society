# Development

## Prerequisites

- Rust stable (1.75+): `curl https://sh.rustup.rs -sSf | sh`
- Git LFS for binary assets: `git lfs install`
- Unreal Engine 5 (Windows/macOS) for `game/` only — not needed for engine work.

## Engine

```bash
cargo test --workspace                      # unit + integration tests
cargo run --release -p society-sim-cli -- new --seed 42 --citizens 500 --out out/world.json
cargo run --release -p society-sim-cli -- run --world out/world.json --days 30 --out out/world.json
cargo run --release -p society-sim-cli -- inspect --world out/world.json
cargo run --release -p society-sim-cli -- verify --world out/world.json
cargo run --release -p society-sim-cli -- soak --seed 1 --citizens 1000 --days 3600   # 10-year stability run
cargo run --release -p society-sim-cli -- schema --out contracts/
```

## Conventions

- `cargo fmt` and `cargo clippy --workspace -- -D warnings` before pushing.
- Every PR states which tests and simulations were run and their results.
- Contracts change only with an ADR (`docs/decisions/`) and regenerated `contracts/`.
