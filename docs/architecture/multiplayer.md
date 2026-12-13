# Multiplayer authority and world instances

The standalone Rust server in `backend/multiplayer` implements the network layer for SOCIETY
§15.1–15.2. Each configured world has its own worker, engine instance, connection state, and
storage directory. A socket selects one world at handshake; it cannot address another world's
population, ledger, or history. The default development world is Nahrabad.

## What owns what

- The network layer owns framed sessions, resume credentials, the active connection lease,
  renderer positions, and interest sets. Movement is limited to one cardinal tile per 50 ms
  network step and bounded by ±1,000 tiles. Only positions of connected characters within
  24 tiles are replicated, through an initial snapshot and subsequent upserts/removals.
- The engine is the sole authority for society state. The server derives an opaque
  `Issuer::Player { player_id }` from the session, never from a client payload. The engine validates
  commands as that issuer. Character provisioning and online transitions are server-originated
  `CreateCharacter` and `SetPresence` commands. The adapter returns a citizen-filtered engine
  view, including only events known to that citizen, and a caller-safe outcome. No other
  character's household, memories, account identity or resume token is sent to a peer.
- The worker serializes all commands for its world. A development engine hour advances after
  1,200 network steps (approximately 60 wall-clock seconds on an unloaded process); missed
  network deadlines do not trigger catch-up steps. A slow socket cannot queue unlimited
  replication: it receives the latest view through a coalescing watch channel and has a write
  deadline. Frame size, connection count, request queue depth and per-connection request rate
  are bounded.

## Contract adapter

`Engine` and `EngineFactory` in `backend/multiplayer/src/engine.rs` define the seam. Build
the core adapter there or beside it and supply it to `Server::bind_with_engine`. It should map
tagged commands and issuers to `commands::apply`, produce only authorized views and outcomes,
map the tick to world advancement, and read and write the v1 save envelope. The JSON boundary
keeps additional engine commands from requiring transport changes. The executable currently
uses the in-crate, development-only reference engine because `society-simulation` was not yet
on main. It isn't a replacement for the core engine and its world payload is not promised
to migrate to that engine. Its reference ledger uses integer paisa, with External (account
0) debiting starter savings, Municipality (account 1), and a zero-sum double-entry journal.
Jobs, inventory, business, and other society features depend on the corresponding engine
commands and are not duplicated in the transport.

## Recovery and integrity

Each world has a single writer. Its `checkpoint.json` carries the contract v1 engine envelope
(`society-save`, canonical engine JSON with an FNV-1a-64 state hash) and transport metadata
(hashed bearer tokens, positions, successful command receipts). The server appends successful
engine commands and outcomes to `audit.jsonl` in a SHA-256 chain before committing the
checkpoint. The checkpoint's SHA-256 checksum covers its contents and audit head; it is
written with a synced temporary file and atomic rename before acknowledgement, with a directory
sync on Unix.
On restart the worker verifies the committed audit prefix, discards any uncommitted tail,
then loads the verified engine save and clears stale online flags. Accepted receipts survive
restart, so retrying a successful gift uses its original outcome instead of posting it again.
The hashes detect corruption and uncoordinated edits, not a disk writer who can recompute
them; these files belong on a trusted host.

This is a small development server: each world supports at most 128 characters and retains
at most 1,024 successful command IDs per character without eviction. These limits are
resource bounds, not measured capacity. Full checkpoints are written synchronously on each
world's dedicated worker. Regional simulation, partitioning, production identity, TLS and
load testing remain future work. The core workspace owner can add this crate as a workspace
member later by removing its private `[workspace]` marker.
