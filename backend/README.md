# backend/

| Dir | Workstream |
| --- | --- |
| `identity/` | Identity & persistence: accounts, player <-> citizen binding |
| `persistence/` | Identity & persistence: save storage, backups, migrations of the engine save envelope |
| `multiplayer/` | Multiplayer: authoritative server hosting the engine, sessions, presence, command routing |
| `communication/` | Chat & safety: chat, moderation, reporting |

Services call the engine through commands and views only.
