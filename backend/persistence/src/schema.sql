CREATE TABLE players (
    player_id TEXT PRIMARY KEY NOT NULL,
    citizen_id INTEGER UNIQUE NOT NULL CHECK (citizen_id BETWEEN 0 AND 4294967295),
    online INTEGER NOT NULL DEFAULT 0 CHECK (online IN (0, 1)),
    disconnected_at INTEGER,
    token_hash BLOB UNIQUE CHECK (token_hash IS NULL OR length(token_hash) = 32),
    CHECK (
        (online = 1 AND token_hash IS NOT NULL AND disconnected_at IS NULL)
        OR (online = 0 AND disconnected_at IS NOT NULL)
    )
) STRICT;

CREATE TABLE checkpoint (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    envelope BLOB NOT NULL
) STRICT;
