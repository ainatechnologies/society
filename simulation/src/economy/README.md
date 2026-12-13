# Society economy

Standalone Rust crate for Nahrabad’s deterministic living economy. The host simulation owns
citizen identity and command dispatch; this crate provides the economic slice, including
seeded residents and firms for headless tests. See [economy design](../../../docs/game-design/economy.md)
for scheduling, accounting and integration details.

```sh
cargo test --manifest-path simulation/src/economy/Cargo.toml -- --nocapture
cargo clippy --manifest-path simulation/src/economy/Cargo.toml --all-targets -- -D warnings
```
