//! Durable storage for engine-owned checkpoints and backend session metadata.

use std::{
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use society_identity::{CitizenId, GuestCredential, PlayerId, PlayerIdentity, SessionToken};
use thiserror::Error;

pub mod engine;
mod joins;
mod requests;

const SCHEMA_VERSION: i64 = 5;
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
    #[error("session credential expired")]
    SessionExpired,
    #[error("session lifetimes must be positive")]
    InvalidSessionPolicy,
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

/// Absolute lifetimes in seconds. A pending token becomes confirmed on first authenticated use.
#[derive(Clone, Copy, Debug)]
pub struct SessionPolicy {
    pub confirmed_seconds: i64,
    pub pending_seconds: i64,
}

impl Default for SessionPolicy {
    fn default() -> Self {
        Self {
            confirmed_seconds: 30 * 24 * 60 * 60,
            pending_seconds: 24 * 60 * 60,
        }
    }
}

pub(crate) fn unix_seconds() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => i64::try_from(duration.as_secs()).unwrap_or(i64::MAX),
        Err(error) => -i64::try_from(error.duration().as_secs()).unwrap_or(i64::MAX),
    }
}

pub struct WorldStore {
    connection: Connection,
    _owner: File,
    policy: SessionPolicy,
    clock: Box<dyn Fn() -> i64 + Send>,
}

impl WorldStore {
    /// Open the world as its only authoritative server. Timestamps are server Unix seconds.
    /// Open sessions from the previous server are marked offline at `recovered_at`.
    pub fn open(path: impl AsRef<Path>, recovered_at: i64) -> Result<Self, StoreError> {
        Self::open_with_session_policy(path, recovered_at, SessionPolicy::default(), unix_seconds)
    }

    /// The clock supplies server Unix seconds for session issuance and validation.
    pub fn open_with_session_policy(
        path: impl AsRef<Path>,
        recovered_at: i64,
        policy: SessionPolicy,
        clock: impl Fn() -> i64 + Send + 'static,
    ) -> Result<Self, StoreError> {
        if policy.confirmed_seconds <= 0 || policy.pending_seconds <= 0 {
            return Err(StoreError::InvalidSessionPolicy);
        }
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
        connection.pragma_update(None, "foreign_keys", true)?;
        connection.pragma_update(None, "synchronous", "FULL")?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version = transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if !(0..=SCHEMA_VERSION).contains(&version) {
            return Err(StoreError::UnsupportedSchema(version));
        }
        if version == 0 {
            transaction.execute_batch(include_str!("schema.sql"))?;
        }
        if version < 2 {
            transaction.execute_batch(
                "CREATE TABLE guest_credentials (
                    fingerprint BLOB PRIMARY KEY NOT NULL CHECK (length(fingerprint) = 32),
                    expires_at INTEGER NOT NULL
                ) STRICT;",
            )?;
        }
        if version < 3 {
            transaction.execute_batch(include_str!("requests.sql"))?;
        }
        if version < 4 {
            transaction.execute_batch(
                "CREATE TABLE pending_joins (
                    player_id TEXT PRIMARY KEY NOT NULL REFERENCES players(player_id),
                    credential_hash BLOB NOT NULL CHECK (length(credential_hash) = 32),
                    kind TEXT NOT NULL CHECK (kind IN ('guest', 'resume')),
                    UNIQUE (kind, credential_hash)
                ) STRICT;",
            )?;
        }
        if version < 5 {
            transaction.execute_batch(
                "ALTER TABLE players ADD COLUMN token_expires_at INTEGER;
                 ALTER TABLE pending_joins ADD COLUMN expires_at INTEGER NOT NULL DEFAULT 0;",
            )?;
            let now = clock();
            let pending = now.saturating_add(policy.pending_seconds);
            transaction.execute("UPDATE pending_joins SET expires_at = ?1", [pending])?;
            transaction.execute(
                "UPDATE players SET token_expires_at = CASE
                    WHEN EXISTS (SELECT 1 FROM pending_joins j WHERE j.player_id = players.player_id)
                    THEN ?1 ELSE ?2 END WHERE token_hash IS NOT NULL",
                params![pending, now.saturating_add(policy.confirmed_seconds)],
            )?;
            transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        }
        transaction.execute(
            "UPDATE players SET online = 0, disconnected_at = ?1 WHERE online = 1",
            [recovered_at],
        )?;
        transaction.commit()?;
        Ok(Self {
            connection,
            _owner: owner,
            policy,
            clock: Box::new(clock),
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
            "SELECT player_id, citizen_id, online, token_expires_at FROM players WHERE player_id = ?1",
            &player_id.to_string(),
            StoreError::NotRegistered,
            None,
        )
    }

    /// Resume the same offline citizen with a rotated bearer token.
    pub fn reconnect(&mut self, previous: &SessionToken) -> Result<PlayerSession, StoreError> {
        self.activate(
            "SELECT player_id, citizen_id, online, token_expires_at FROM players WHERE token_hash = ?1",
            &previous.fingerprint().as_slice(),
            StoreError::InvalidSession,
            None,
        )
    }

    fn issue_guest(&mut self, now: i64, expires_at: i64) -> Result<GuestCredential, StoreError> {
        let credential = GuestCredential::issue();
        let transaction = self.connection.transaction()?;
        transaction.execute(
            "DELETE FROM guest_credentials WHERE expires_at <= ?1",
            [now],
        )?;
        transaction.execute(
            "INSERT INTO guest_credentials (fingerprint, expires_at) VALUES (?1, ?2)",
            params![credential.fingerprint().as_slice(), expires_at],
        )?;
        transaction.commit()?;
        Ok(credential)
    }

    fn enroll<E: From<StoreError>>(
        &mut self,
        guest: Option<(&GuestCredential, i64)>,
        player: PlayerId,
        prepare: impl FnOnce() -> Result<(CitizenId, Vec<u8>), E>,
    ) -> Result<PlayerSession, E> {
        let transaction = self.connection.transaction().map_err(StoreError::from)?;
        if let Some((credential, now)) = guest {
            let consumed = transaction
                .execute(
                    "DELETE FROM guest_credentials WHERE fingerprint = ?1 AND expires_at > ?2",
                    params![credential.fingerprint().as_slice(), now],
                )
                .map_err(StoreError::from)?;
            if consumed == 0 {
                return Err(StoreError::InvalidSession.into());
            }
        }
        let (citizen, envelope) = prepare()?;
        let token = SessionToken::issue();
        let lifetime = if guest.is_some() {
            self.policy.pending_seconds
        } else {
            self.policy.confirmed_seconds
        };
        let expires_at = (self.clock)().saturating_add(lifetime);
        let changed = transaction
            .execute(
                "INSERT INTO players (player_id, citizen_id, online, token_hash, token_expires_at)
             VALUES (?1, ?2, 1, ?3, ?4) ON CONFLICT DO NOTHING",
                params![
                    player.to_string(),
                    citizen.0,
                    token.fingerprint().as_slice(),
                    expires_at
                ],
            )
            .map_err(StoreError::from)?;
        if changed == 0 {
            return Err(StoreError::AlreadyBound.into());
        }
        if let Some((credential, _)) = guest {
            transaction
                .execute(
                    "INSERT INTO pending_joins (player_id, credential_hash, kind, expires_at)
                     VALUES (?1, ?2, 'guest', ?3)",
                    params![
                        player.to_string(),
                        credential.fingerprint().as_slice(),
                        expires_at
                    ],
                )
                .map_err(StoreError::from)?;
        }
        transaction
            .execute(SAVE_CHECKPOINT, [&envelope])
            .map_err(StoreError::from)?;
        transaction.commit().map_err(StoreError::from)?;
        Ok(PlayerSession {
            identity: PlayerIdentity {
                player_id: player,
                citizen_id: citizen,
            },
            token,
        })
    }

    /// Resolve the engine issuer for an active connection. Never trust one supplied by a client.
    pub fn authenticate(&self, token: &SessionToken) -> Result<PlayerIdentity, StoreError> {
        self.authenticate_at(token, (self.clock)())
    }

    fn authenticate_at(
        &self,
        token: &SessionToken,
        now: i64,
    ) -> Result<PlayerIdentity, StoreError> {
        let (identity, online, expires_at) = self.session_binding(token)?;
        if now >= expires_at {
            return Err(StoreError::SessionExpired);
        }
        if !online {
            return Err(StoreError::InvalidSession);
        }
        Ok(identity)
    }

    fn session_binding(
        &self,
        token: &SessionToken,
    ) -> Result<(PlayerIdentity, bool, i64), StoreError> {
        self.connection
            .query_row(
                "SELECT player_id, citizen_id, online, token_expires_at FROM players WHERE token_hash = ?1",
                [token.fingerprint().as_slice()],
                |row| {
                    let player: String = row.get(0)?;
                    Ok((PlayerIdentity {
                        player_id: parse_player_id(&player)?,
                        citizen_id: CitizenId(row.get(1)?),
                    }, row.get(2)?, row.get(3)?))
                },
            )
            .optional()?
            .ok_or(StoreError::InvalidSession)
    }

    fn disconnect_identity(&self, token: &SessionToken) -> Result<PlayerIdentity, StoreError> {
        let (identity, online, _) = self.session_binding(token)?;
        if !online {
            return Err(StoreError::InvalidSession);
        }
        Ok(identity)
    }

    fn activate(
        &mut self,
        query: &str,
        credential: &dyn rusqlite::ToSql,
        missing: StoreError,
        envelope: Option<&[u8]>,
    ) -> Result<PlayerSession, StoreError> {
        let resuming = matches!(missing, StoreError::InvalidSession);
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (player, citizen, online, expires_at) = transaction
            .query_row(query, [credential], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, u32>(1)?,
                    row.get::<_, bool>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                ))
            })
            .optional()?
            .ok_or(missing)?;
        let now = (self.clock)();
        let expired = expires_at.is_some_and(|expiry| expiry <= now);
        if resuming && expired {
            return Err(StoreError::SessionExpired);
        }
        if online && !expired {
            return Err(StoreError::AlreadyOnline);
        }
        let player_id = parse_player_id(&player)?;
        let token = SessionToken::issue();
        transaction.execute(
            "UPDATE players SET online = 1, disconnected_at = NULL, token_hash = ?1, token_expires_at = ?3
             WHERE player_id = ?2",
            params![token.fingerprint().as_slice(), player, now.saturating_add(self.policy.confirmed_seconds)],
        )?;
        transaction.execute("DELETE FROM pending_joins WHERE player_id = ?1", [&player])?;
        if let Some(envelope) = envelope {
            transaction.execute(SAVE_CHECKPOINT, [envelope])?;
        }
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
            OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .open(path)?;
            fs::canonicalize(path)
        }
        Err(error) => Err(error),
    }
}
