# SOCIETY multiplayer development server

With Rust 1.89 or newer, run from the repository root. Before starting the server, issue a
single-use credential for each guest from a trusted operator terminal:

```sh
cargo run -p society-multiplayer -- issue-guest backend/multiplayer/worlds Nahrabad
cargo run -p society-multiplayer -- 127.0.0.1:7440 backend/multiplayer/worlds
cargo test -p society-multiplayer
```

The arguments are bind address, data directory, then optional additional world names (for example,
`Sarvan`). The executable defaults to loopback on port 7440 and a `worlds` directory relative to
where it runs. The default persistent world is Nahrabad, capital of the Republic of Daryastan.

The issuer prints a private credential valid for five minutes in that world only. Stop the server
before issuing credentials: the persistence store enforces a single owner. Deliver credentials
privately. The TCP server does not issue credentials.

## Protocol v3

Each TCP frame is a four-byte unsigned big-endian payload length followed by UTF-8 JSON.
The first frame is a v3 `hello` with exactly one of `guest` or `resume_token`. Omit `world`
to select Nahrabad. Example enrollment (substitute the issued credential):

```json
{"type":"hello","version":3,"guest":{"credential":"11111111-1111-4111-8111-111111111111","given_name":"Farzaneh","family_name":"Daryani","sex":"Female","age_years":25,"ambition":"Service"}}
```

`welcome` returns a public `citizen` ID and the private bearer `resume_token`. To reconnect,
send a v3 `hello` with the latest token instead of `guest`. Identity rejects a second active
session using the current token and rotates the token on successful resume. Replace your stored
token with the one in each `welcome`. If you did not receive `welcome`, retry with your original
credential. Server snapshots do not confirm delivery; using the new token for an engine command
through its connection does. Send `{"type":"ping"}` during inactivity.
When the server detects an expired session during join, command handling, or replication, it
sends a `rejected` message with code `session_expired` and closes that connection.

Example player messages (replace the request and citizen IDs with your own):

```json
{"type":"act","request_id":"11111111-1111-4111-8111-111111111111","intent":{"kind":"move","dx":1,"dy":0}}
{"type":"act","request_id":"22222222-2222-4222-8222-222222222222","intent":{"kind":"command","command":{"type":"GiveMoney","from":0,"to":1,"amount":20}}}
{"type":"act","request_id":"33333333-3333-4333-8333-333333333333","intent":{"kind":"command","command":{"type":"Move","citizen":0,"location":"Square"}}}
{"type":"act","request_id":"44444444-4444-4444-8444-444444444444","intent":{"kind":"command","command":{"type":"WorkShift","citizen":0}}}
```

The engine `Move` command changes the citizen's in-world location. It is distinct from the
`move` transport intent, which changes the position used for nearby-player replication.

`accepted`, `rejected` and `command_rejected` correlate with `request_id` when one was parsed.
An accepted engine command can be retried with the same ID and command; changing the command
under that ID is rejected. Rejected commands and movement are not recorded as idempotent.
Successful gifts include the engine's ledger transaction ID as `receipt.outcome.tx`.
Treat a receipt as separate from replication. Apply `delta.upsert` and `delta.remove` to the
last nearby set, and replace the private view when `delta.you` is non-null. Tick numbers are
network steps for that server run and may skip; a snapshot is the baseline on every connection.

The server uses `PersistentWorld` to authenticate sessions and `society-sim` to validate
player commands. Only the identity lifecycle can issue `CreateCharacter` and `SetPresence`.
Fresh characters need vacant
public housing; `world_full` can indicate no housing even if existing players can still reconnect.
The private view uses the engine's household `cash` in paisa (formerly `savings_paisa`) and
citizen-known event memories.
Previous multiplayer checkpoints and resume tokens are incompatible. Archive the old world
directory and start with a fresh one. Guest enrollment is not an account system.
This is a local development transport without TLS; do not expose its bearer tokens over an
untrusted network. See [architecture](../../docs/architecture/multiplayer.md) for the engine
boundary, persistence guarantees, and development limits.
