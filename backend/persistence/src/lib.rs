//! Durable storage for engine-owned checkpoints and backend session metadata.

use std::{
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
};

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use society_identity::{CitizenId, PlayerId, PlayerIdentity, SessionToken};
use thiserror::Error;

const SCHEMA_VERSION: i64 = 1;
const SAVE_CHECKPOINT: &str = "INSERT INTO checkpoint (id, envelope) VALUES (1, ?1)
    ON CONFLICT(id) DO UPDATE SET envelope = excluded.envelope";

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("world database is owned by another server")]
    WorldInUse,
    #[error("player or citizen is already bound")]
    AlreadyBound,
    #[error("player is not registered")]
    NotRegistered,
    #[error("player already has an active session")]
    AlreadyOnline,
    #[error("invalid session credential")]
    InvalidSession,
    #[error("unsupported world database schema version {0}")]
    UnsupportedSchema(i64),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Database(#[from] rusqlite::Error),
}

#[derive(Debug, Eq, PartialEq)]
pub enum Presence {
    Online,
    Offline { disconnected_at: i64 },
}

#[derive(Debug, Eq, PartialEq)]
pub struct PlayerPresence {
    pub identity: PlayerIdentity,
    pub presence: Presence,
}

#[derive(Debug)]
pub struct PlayerSession {
    pub identity: PlayerIdentity,
    pub token: SessionToken,
}

pub struct WorldStore {
    connection: Connection,
    _owner: File,
}

impl WorldStore {
    /// Open the world as its only authoritative server. Timestamps are server Unix seconds.
    /// Open sessions from the previous server are marked offline at `recovered_at`.
    pub fn open(path: impl AsRef<Path>, recovered_at: i64) -> Result<Self, StoreError> {
        let path = database_path(path.as_ref())?;
        let mut lock_path = path.as_os_str().to_owned();
        lock_path.push(".owner.lock");
        let owner = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)?;
        if let Err(error) = fs2::FileExt::try_lock_exclusive(&owner) {
            return if error.kind() == fs2::lock_contended_error().kind() {
                Err(StoreError::WorldInUse)
            } else {
                Err(error.into())
            };
        }

        let mut connection = Connection::open(path)?;
        connection.pragma_update(None, "synchronous", "FULL")?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version = transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
        match version {
            0 => {
                transaction.execute_batch(include_str!("schema.sql"))?;
                transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            SCHEMA_VERSION => {}
            version => return Err(StoreError::UnsupportedSchema(version)),
        }
        transaction.execute(
            "UPDATE players SET online = 0, disconnected_at = ?1 WHERE online = 1",
            [recovered_at],
        )?;
        transaction.commit()?;
        Ok(Self {
            connection,
            _owner: owner,
        })
    }

    /// Bind the citizen returned by the engine's CreateCharacter command and commit the
    /// resulting engine save envelope in the same transaction.
    pub fn register(
        &mut self,
        identity: PlayerIdentity,
        envelope: &[u8],
        now: i64,
    ) -> Result<(), StoreError> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let changed = transaction.execute(
            "INSERT INTO players (player_id, citizen_id, disconnected_at)
             VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
            params![identity.player_id.to_string(), identity.citizen_id.0, now],
        )?;
        if changed == 0 {
            return Err(StoreError::AlreadyBound);
        }
        transaction.execute(SAVE_CHECKPOINT, [envelope])?;
        transaction.commit()?;
        Ok(())
    }

    /// Store the complete, engine-generated v1 save envelope unchanged.
    pub fn save_checkpoint(&mut self, envelope: &[u8]) -> Result<(), StoreError> {
        self.connection.execute(SAVE_CHECKPOINT, [envelope])?;
        Ok(())
    }

    /// The caller must restore through the engine's save loader, not use this data directly.
    pub fn load_checkpoint(&self) -> Result<Option<Vec<u8>>, StoreError> {
        Ok(self
            .connection
            .query_row("SELECT envelope FROM checkpoint WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()?)
    }

    /// Backend presence for reconciling the restored world's human controllers on startup.
    pub fn player_presence(&self) -> Result<Vec<PlayerPresence>, StoreError> {
        let mut query = self.connection.prepare(
            "SELECT player_id, citizen_id, disconnected_at FROM players ORDER BY citizen_id",
        )?;
        let rows = query.query_map([], |row| {
            let player: String = row.get(0)?;
            let offline_since = row.get::<_, Option<i64>>(2)?;
            Ok(PlayerPresence {
                identity: PlayerIdentity {
                    player_id: parse_player_id(&player)?,
                    citizen_id: CitizenId(row.get(1)?),
                },
                presence: match offline_since {
                    Some(disconnected_at) => Presence::Offline { disconnected_at },
                    None => Presence::Online,
                },
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Start a fresh session after external authentication; invalidate any old resume token.
    pub fn login(&mut self, player_id: PlayerId) -> Result<PlayerSession, StoreError> {
        self.activate(
            "SELECT player_id, citizen_id, online FROM players WHERE player_id = ?1",
            &player_id.to_string(),
            StoreError::NotRegistered,
        )
    }

    /// Resume the same offline citizen with a rotated bearer token.
    pub fn reconnect(&mut self, previous: &SessionToken) -> Result<PlayerSession, StoreError> {
        self.activate(
            "SELECT player_id, citizen_id, online FROM players WHERE token_hash = ?1",
            &previous.fingerprint().as_slice(),
            StoreError::InvalidSession,
        )
    }

    /// Resolve the engine issuer for an active connection. Never trust one supplied by a client.
    pub fn authenticate(&self, token: &SessionToken) -> Result<PlayerIdentity, StoreError> {
        self.connection
            .query_row(
                "SELECT player_id, citizen_id FROM players WHERE token_hash = ?1 AND online = 1",
                [token.fingerprint().as_slice()],
                |row| {
                    let player: String = row.get(0)?;
                    Ok(PlayerIdentity {
                        player_id: parse_player_id(&player)?,
                        citizen_id: CitizenId(row.get(1)?),
                    })
                },
            )
            .optional()?
            .ok_or(StoreError::InvalidSession)
    }

    fn activate(
        &mut self,
        query: &str,
        credential: &dyn rusqlite::ToSql,
        missing: StoreError,
    ) -> Result<PlayerSession, StoreError> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (player, citizen, online) = transaction
            .query_row(query, [credential], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, u32>(1)?,
                    row.get::<_, bool>(2)?,
                ))
            })
            .optional()?
            .ok_or(missing)?;
        if online {
            return Err(StoreError::AlreadyOnline);
        }
        let player_id = parse_player_id(&player)?;
        let token = SessionToken::issue();
        transaction.execute(
            "UPDATE players SET online = 1, disconnected_at = NULL, token_hash = ?1
             WHERE player_id = ?2",
            params![token.fingerprint().as_slice(), player],
        )?;
        transaction.commit()?;
        Ok(PlayerSession {
            identity: PlayerIdentity {
                player_id,
                citizen_id: CitizenId(citizen),
            },
            token,
        })
    }

    /// Commit the engine checkpoint after the server applies SetPresence(false).
    pub fn disconnect(
        &mut self,
        token: &SessionToken,
        envelope: &[u8],
        now: i64,
    ) -> Result<(), StoreError> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let changed = transaction.execute(
            "UPDATE players SET online = 0, disconnected_at = ?2
             WHERE token_hash = ?1 AND online = 1",
            params![token.fingerprint().as_slice(), now],
        )?;
        if changed == 0 {
            return Err(StoreError::InvalidSession);
        }
        transaction.execute(SAVE_CHECKPOINT, [envelope])?;
        transaction.commit()?;
        Ok(())
    }
}

fn parse_player_id(value: &str) -> rusqlite::Result<PlayerId> {
    value.parse().map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
    })
}

fn database_path(path: &Path) -> io::Result<PathBuf> {
    match fs::canonicalize(path) {
        Ok(path) => Ok(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let file = path.file_name().ok_or(error)?;
            let parent = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            Ok(parent.canonicalize()?.join(file))
        }
        Err(error) => Err(error),
    }
}
