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
}

impl WorldStore {
    pub(super) fn retry_binding(
        &self,
        proof: &JoinProof<'_>,
    ) -> Result<Option<RetryBinding>, StoreError> {
        let (kind, hash) = proof.key();
        Ok(self
            .connection
            .query_row(
                "SELECT p.player_id, p.citizen_id, p.token_hash IS NOT ?2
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
                    })
                },
            )
            .optional()?)
    }

    pub(super) fn retry_join(
        &mut self,
        binding: RetryBinding,
        proof: JoinProof<'_>,
        envelope: &[u8],
    ) -> Result<PlayerSession, StoreError> {
        let player = binding.identity.player_id.to_string();
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !binding.fallback {
            let (_, hash) = proof.key();
            transaction.execute(
                "INSERT INTO pending_joins (player_id, credential_hash, kind) VALUES (?1, ?2, 'resume')
                 ON CONFLICT(player_id) DO UPDATE SET credential_hash = excluded.credential_hash, kind = excluded.kind",
                params![player, hash.as_slice()],
            )?;
        }
        let token = SessionToken::issue();
        transaction.execute(
            "UPDATE players SET online = 1, disconnected_at = NULL, token_hash = ?1 WHERE player_id = ?2",
            params![token.fingerprint().as_slice(), player],
        )?;
        transaction.execute(SAVE_CHECKPOINT, [envelope])?;
        transaction.commit()?;
        Ok(PlayerSession {
            identity: binding.identity,
            token,
        })
    }

    pub(super) fn confirm_join(&self, token: &SessionToken) -> Result<PlayerIdentity, StoreError> {
        let identity = self.authenticate(token)?;
        self.connection.execute(
            "DELETE FROM pending_joins WHERE player_id = ?1",
            [identity.player_id.to_string()],
        )?;
        Ok(identity)
    }
}
