CREATE TABLE command_receipts (
    player_id TEXT NOT NULL REFERENCES players(player_id),
    request_id TEXT NOT NULL,
    command BLOB NOT NULL,
    receipt BLOB NOT NULL,
    PRIMARY KEY (player_id, request_id)
) STRICT;

CREATE TABLE command_audit (
    sequence INTEGER PRIMARY KEY,
    player_id TEXT NOT NULL,
    request_id TEXT NOT NULL,
    UNIQUE (player_id, request_id),
    FOREIGN KEY (player_id, request_id) REFERENCES command_receipts(player_id, request_id)
) STRICT;
