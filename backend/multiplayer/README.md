# SOCIETY multiplayer development server

With Rust 1.89 or newer, run from the repository root:

```sh
cargo run -p society-multiplayer -- 127.0.0.1:7440 backend/multiplayer/worlds
cargo test -p society-multiplayer
```

The arguments are bind address, data directory, then optional additional world names (for example,
`Sarvan`). The executable defaults to loopback on port 7440 and a `worlds` directory relative to
where it runs. The default persistent world is Nahrabad, capital of the Republic of Daryastan.

## Protocol v2

Each TCP frame is a four-byte unsigned big-endian payload length followed by UTF-8 JSON.
The first frame is `{"type":"hello","version":2}`. Version 1 clients are rejected. Optionally send `world` and, to recover
an existing character in that world, its `resume_token`. `welcome` returns a public `citizen` ID
and the private bearer token. Keep the token private. A successful resume replaces the earlier
connection and returns a fresh `snapshot`. Send `{"type":"ping"}` during inactivity.

Example player messages (replace the request and citizen IDs with your own):

```json
{"type":"act","request_id":"11111111-1111-4111-8111-111111111111","intent":{"kind":"move","dx":1,"dy":0}}
{"type":"act","request_id":"22222222-2222-4222-8222-222222222222","intent":{"kind":"command","command":{"type":"GiveMoney","from":0,"to":1,"amount":20}}}
```

`accepted`, `rejected` and `command_rejected` correlate with `request_id` when one was parsed.
An accepted engine command can be retried with the same ID and command; changing the command
under that ID is rejected. Rejected commands and movement are not recorded as idempotent.
Successful gifts include the engine's ledger transaction ID as `receipt.outcome.tx`.
Treat a receipt as separate from replication. Apply `delta.upsert` and `delta.remove` to the
last nearby set, and replace the private view when `delta.you` is non-null. Tick numbers are
network steps for that server run and may skip; a snapshot is the baseline on every connection.

The server uses `society-sim` to validate player commands. Only the server issues
`CreateCharacter` and `SetPresence` over this protocol. Fresh characters need vacant
public housing; `world_full` can indicate no housing even if existing players can still reconnect.
The private view uses the engine's household `cash` in paisa (formerly `savings_paisa`) and
citizen-known event memories.
Saves from the former stand-in engine are incompatible; use a fresh data directory or archive them
before starting this version. The default identity is an anonymous development stub, not an account system.
This is a local development transport without TLS; do not expose its bearer tokens over an
untrusted network. See [architecture](../../docs/architecture/multiplayer.md) for the engine
boundary, persistence guarantees, and development limits.
