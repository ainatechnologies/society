# SOCIETY identity and persistence

These in-process libraries implement the backend side of
[engine contracts v1](../../docs/contracts/engine-contracts.md). They store the opaque
`player_id` issued by `society-identity`, its binding to the engine's numeric
`CitizenId`, connection metadata, and the latest complete engine save envelope.
They do not mutate or interpret simulation state.

## Authoritative server integration

1. Open one `WorldStore` per world. Pass `load_checkpoint` bytes to the engine's
   save loader for integrity verification, migrations, and invariant checks before
   running the world. Reconcile `player_presence` through `SetPresence` before
   resuming simulation; a server exit leaves all prior sessions offline.
2. After account authentication, issue a stable `PlayerId` for new players and
   pass it to `CreateCharacter`. Pass the returned citizen ID and resulting engine
   save envelope to `register` to commit both atomically. Existing accounts use
   the same ID for `login`. The authentication provider is outside this library.
3. On login or token-based `reconnect`, use the returned identity for
   `SetPresence { citizen, online: true }` before admitting play. Use
   `authenticate` to obtain the player issuer for commands. Serialize connection
   lifecycle with engine commands; do not admit play if either side fails.
4. On disconnect, apply `SetPresence { citizen, online: false }` and call
   `disconnect` with the resulting engine save envelope. The citizen remains
   in the world and the engine uses its existing delegation. Offline permissions,
   action limits and summaries belong to the engine; route player configuration
   through `SetDelegation` rather than using a second backend policy.
5. Checkpoint periodically with `save_checkpoint`, including while players are
   offline. Unsaved in-memory progress is not recoverable.

Use a single configured database path in a private directory on a local
filesystem. Do not alias the database with hard links or remove its owner lock
file while the server is running. SQLite commits atomically and the database
schema version is independent of the engine save format. Back up the closed
database as a unit to retain save and identity together.

Deliver tokens only over authenticated encrypted transport. The store persists
token fingerprints, rotates tokens on reconnect, and rejects duplicate active
sessions. A fresh authenticated login supersedes the previous resume token.
Token expiry and external revocation are not implemented.

The engine is not linked into these crates. The restart tests exercise the
backend using fixtures shaped like the v1 envelope; they do not run the engine or
verify the simulation's save hash.

```sh
cargo test --locked --manifest-path backend/persistence/Cargo.toml
```
