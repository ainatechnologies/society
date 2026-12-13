# Technical architecture overview

```
            players                         AI orchestration (bounded, replaceable)
               │                                     │ proposes commands
   ┌───────────▼───────────┐                         │
   │ Unreal client (game/) │◄── views ──┐            │
   │ web prototype         │── commands ┤            │
   └───────────────────────┘            │            │
                            ┌───────────▼────────────▼──────────┐
                            │ backend/multiplayer (authoritative │
                            │ host, routing, presence)           │
                            └───────────┬────────────────────────┘
                                        │ commands / views / events
                            ┌───────────▼────────────────────────┐
                            │ simulation/ — society engine (Rust)│
                            │ world · citizens · relationships · │
                            │ economy · institutions · narratives│
                            │ commands · views · persistence     │
                            └───────────┬────────────────────────┘
                                        │ save envelope
                            ┌───────────▼────────────────────────┐
                            │ backend/persistence · identity     │
                            └────────────────────────────────────┘
```

- **Modular monolith first.** One engine crate with clear module boundaries; no microservices until load demands it.
- **Rendering is separate.** The engine runs headless at thousands of in-world hours per second; Unreal shows a
  window onto it.
- **Event-driven, tiered simulation.** Hourly ticks with daily/weekly/monthly cadences now; regional activation,
  fidelity tiers (`Ambient`, `Persistent`, `Important`, `Human`) and aggregation as the world grows.
- **Integrity.** Integer money in a double-entry ledger, atomic validated transfers, invariant checks after load
  and in tests, deterministic seeded randomness, hashed save envelopes.

See `docs/contracts/engine-contracts.md` and `docs/decisions/`.
