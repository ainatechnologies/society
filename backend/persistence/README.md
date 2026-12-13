# SOCIETY identity and persistence

These in-process libraries implement the backend side of
[engine contracts v1](../../docs/contracts/engine-contracts.md). They store the opaque
`player_id` issued by `society-identity`, its binding to the engine's numeric
`CitizenId`, connection metadata, and the latest complete engine save envelope.
They do not mutate or interpret simulation state.

## Authoritative server integration

Use one `engine::PersistentWorld` per world and serialize lifecycle operations
on the world's authoritative worker. On open, it validates the stored
`SaveEnvelope` through the real engine loader and reconciles presence through
`SetPresence` before running the simulation.

- **Network joins:** call `join` with `JoinCredential::Resume` or
  `JoinCredential::Guest`. Missing, unknown, expired unused, and retired credentials
  are rejected; never fall back to creating a player on a rejected join.
  Issue a guest credential only at an explicit guest enrollment boundary, not
  from the join handler. It must be redeemed within five minutes. Redemption
  atomically binds its fingerprint to the citizen and checkpoint. Guest sessions
  persist like any other session; a guest is not a verified account, and guest
  upgrades and production account verification are not implemented.
- **Lost welcome:** build welcome and server-pushed views with
  `session_snapshot`, not `citizen_view` or `household_view`. Only call the
  confirming APIs with a token presented by the client. The previous resume or
  bound guest credential stays usable for join until its retry deadline or
  until the client authenticates with the current token or presents it on a
  subsequent join, whichever comes first.
  Retrying with the previous credential replaces the unconfirmed session token
  for the same citizen, even across restart. Replace that citizen's connection
  lease and discard messages and disconnects from superseded leases. Server-side
  disconnect before confirmation does not retire the retry credential.
- **Verified accounts:** the trusted account provider supplies the stable
  server-owned `PlayerId` to `create_verified_player` or `login_verified_player`.
  Do not expose these methods as wire operations or pass a client-supplied ID.
- **Lifecycle:** use `disconnect`, `set_delegation`, and `citizen_view` with
  the active token. The adapter applies the real engine commands, and commits
  presence and checkpoint together. The offline citizen remains in the same
  world and follows the engine's delegation policy. Use `save` periodically;
  unsaved in-memory progress is not recoverable.
- **Gameplay:** deserialize the wire payload into `society_sim::commands::Command`
  and call `execute_once` with the active session token and the wire request UUID.
  It derives the engine issuer
  from the session, rejects network attempts to create characters or change
  presence, and checkpoints an accepted command before returning. Map
  `LifecycleError::Command` to gameplay rejections and
  `LifecycleError::Store(StoreError::InvalidSession | StoreError::SessionExpired)`
  to a session rejection,
  and `LifecycleError::RequestConflict` to a request-ID conflict;
  other storage and save errors are server failures. Serialize
  `ExecutedCommand::outcome` and use `gift_transaction` for the multiplayer
  gift receipt's `tx` field. The authenticated `citizen_view` and
  `household_view` return the caller's engine views; `run_hours(1)` advances
  one engine tick on the same world.

For an accepted command, `execute_once` commits the checkpoint, typed command
bytes, receipt, and audit row in one SQLite transaction. A retry using the same
player and UUID returns the original receipt (including gift transaction ID),
even with a rotated session token after restart. Reusing the UUID with a
different command is rejected. Failed commands do not reserve a UUID.
`execute` is not retry-safe and should not be used for network requests.

The append-only audit can be read from a read-only SQLite connection by joining
`command_audit` with `command_receipts` on `(player_id, request_id)` and ordering
by `command_audit.sequence`. Commands and receipts are JSON byte blobs. The
tables are retained with the world; do not prune receipts while clients may retry.

`WorldStore` is a lower-level storage API for trusted callers only. The
multiplayer standalone server still has its own development join path; its owner
must replace that path with this adapter to enforce the credential requirement
on the wire. Guest issuance must have a server-side admission/rate-limit policy.

Use a single configured database path in a private directory on a local
filesystem. Do not alias the database with hard links or remove its owner lock
file while the server is running. SQLite commits atomically and the database
schema version is independent of the engine save format. Back up the closed
database as a unit to retain save and identity together.

Deliver tokens only over authenticated encrypted transport. The store persists
token fingerprints, rotates tokens on reconnect, and rejects duplicate active
sessions. A fresh verified login can supersede an expired session and resumes
the same citizen, even if the old connection has not yet been cleaned up.

Session deadlines are absolute Unix timestamps, not engine time. Verified
logins and confirmed tokens last **30 days** from issuance or first confirmation,
respectively; normal use does not extend the deadline. An unconfirmed join
token lasts **24 hours** from issuance, including after a retry. The previous
credential's retry deadline is set once per rotation: **24 hours**, capped at
the previous token's original expiry for resume credentials. Retrying doesn't
move that deadline. Near the end of a resume token's life, recovery from a
lost welcome therefore only works for the remaining time on that token. The
five-minute enrollment deadline applies only to an unused guest credential;
once redeemed, it follows the 24-hour retry policy. Expiry does not delete
the citizen, but guests without a valid token or retry credential have no
account-based recovery path.

`PersistentWorld::open_with_session_policy` accepts custom positive lifetimes
and an injected wall clock; `open` uses system time. Deadlines survive restart.
On upgrade from schema v4, existing credentials receive their applicable
lifetime starting at migration. Handle expiry from reads or actions by closing
the transport lease and calling `disconnect` with its token; this server-side
cleanup works after expiry and does not confirm the expired token. External
revocation is not implemented.

The integration suite includes both SQLite-only tests and restart tests against
the real engine, including a deterministic continuation comparison.

```sh
cargo test --locked -p society-persistence
```
