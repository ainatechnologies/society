# ADR 0001: Rust headless society engine, separate from Unreal

Status: accepted (Phase 0)

The society simulation must run without rendering, be testable over simulated years, be deterministic and be
reusable by the Unreal client, a server host and tooling. We build it as a Rust library (`society-sim`) with a CLI.
Unreal links or talks to it through commands and views (FFI or a local service; decided in Phase 2). Rust gives
predictable performance, no GC pauses on the server, and strong typing for ids and money.

Consequences: gameplay rules live in Rust, not Blueprints; Unreal workstreams consume views and send commands.
