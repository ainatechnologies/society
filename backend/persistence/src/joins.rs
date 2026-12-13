use rusqlite::{params, OptionalExtension, TransactionBehavior};
use society_identity::{CitizenId, GuestCredential, PlayerIdentity, SessionToken};

use crate::{parse_player_id, PlayerSession, StoreError, WorldStore, SAVE_CHECKPOINT};

pub(super) enum JoinProof<'a> {
    Guest(&'a GuestCredential),
    Resume(&'a SessionToken),
}

impl JoinProof<'_> {
    fn key(&self) -> (&'static str, [u8; 32]) {
        match self {
            Self::Guest(token) => ("guest", token.fingerprint()),
            Self::Resume(token) => ("resume", token.fingerprint()),
        }
    }
}

pub(super) struct RetryBinding {
    pub identity: PlayerIdentity,
    pub fallback: bool,
    expires_at: i64,
}

impl WorldStore {
    pub(super) fn retry_binding(
        &self,
        proof: &JoinProof<'_>,
        now: i64,
    ) -> Result<Option<RetryBinding>, StoreError> {
        let (kind, hash) = proof.key();
        let binding = self
            .connection
            .query_row(
                "SELECT p.player_id, p.citizen_id, ?1 != 'resume' OR p.token_hash IS NOT ?2,
                    CASE WHEN ?1 = 'resume' AND p.token_hash = ?2
                         THEN p.token_expires_at ELSE j.expires_at END
             FROM players p LEFT JOIN pending_joins j USING (player_id)
             WHERE (j.kind = ?1 AND j.credential_hash = ?2)
                OR (?1 = 'resume' AND p.token_hash = ?2)",
                params![kind, hash.as_slice()],
                |row| {
                    let player: String = row.get(0)?;
                    Ok(RetryBinding {
                        identity: PlayerIdentity {
                            player_id: parse_player_id(&player)?,
                            citizen_id: CitizenId(row.get(1)?),
                        },
                        fallback: row.get(2)?,
                        expires_at: row.get(3)?,
                    })
                },
            )
            .optional()?;
        if binding
            .as_ref()
            .is_some_and(|binding| now >= binding.expires_at)
        {
            return Err(StoreError::SessionExpired);
        }
        Ok(binding)
    }

    pub(super) fn retry_join(
        &mut self,
        binding: RetryBinding,
        proof: JoinProof<'_>,
        envelope: &[u8],
        now: i64,
    ) -> Result<PlayerSession, StoreError> {
        let player = binding.identity.player_id.to_string();
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let pending_until = now.saturating_add(self.policy.pending_seconds);
        if !binding.fallback {
            let (_, hash) = proof.key();
            transaction.execute(
                "INSERT INTO pending_joins (player_id, credential_hash, kind, expires_at)
                 VALUES (?1, ?2, 'resume', ?3)
                 ON CONFLICT(player_id) DO UPDATE SET
                    credential_hash = excluded.credential_hash, kind = excluded.kind, expires_at = excluded.expires_at",
                params![player, hash.as_slice(), pending_until.min(binding.expires_at)],
            )?;
        }
        let token = SessionToken::issue();
        transaction.execute(
            "UPDATE players SET online = 1, disconnected_at = NULL, token_hash = ?1,
                token_expires_at = ?3 WHERE player_id = ?2",
            params![token.fingerprint().as_slice(), player, pending_until],
        )?;
        transaction.execute(SAVE_CHECKPOINT, [envelope])?;
        transaction.commit()?;
        Ok(PlayerSession {
            identity: binding.identity,
            token,
        })
    }

    pub(super) fn confirm_join(&self, token: &SessionToken) -> Result<PlayerIdentity, StoreError> {
        self.confirm_join_at(token, (self.clock)())
    }

    pub(super) fn confirm_join_at(
        &self,
        token: &SessionToken,
        now: i64,
    ) -> Result<PlayerIdentity, StoreError> {
        let identity = self.authenticate_at(token, now)?;
        let player = identity.player_id.to_string();
        let pending = self.connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM pending_joins WHERE player_id = ?1)",
            [&player],
            |row| row.get::<_, bool>(0),
        )?;
        if !pending {
            return Ok(identity);
        }
        let transaction = self.connection.unchecked_transaction()?;
        transaction.execute("DELETE FROM pending_joins WHERE player_id = ?1", [&player])?;
        transaction.execute(
            "UPDATE players SET token_expires_at = ?2 WHERE player_id = ?1",
            params![player, now.saturating_add(self.policy.confirmed_seconds)],
        )?;
        transaction.commit()?;
        Ok(identity)
    }
}
