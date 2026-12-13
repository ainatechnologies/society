use rusqlite::{params, OptionalExtension, TransactionBehavior};
use society_identity::PlayerId;
use uuid::Uuid;

use crate::{StoreError, WorldStore, SAVE_CHECKPOINT};

pub(super) struct StoredReceipt {
    pub command: Vec<u8>,
    pub receipt: Vec<u8>,
}

impl WorldStore {
    pub(super) fn command_receipt(
        &self,
        player_id: PlayerId,
        request_id: Uuid,
    ) -> Result<Option<StoredReceipt>, StoreError> {
        Ok(self.connection.query_row(
            "SELECT command, receipt FROM command_receipts WHERE player_id = ?1 AND request_id = ?2",
            params![player_id.to_string(), request_id.to_string()],
            |row| Ok(StoredReceipt { command: row.get(0)?, receipt: row.get(1)? }),
        ).optional()?)
    }

    pub(super) fn commit_command(
        &mut self,
        player_id: PlayerId,
        request_id: Uuid,
        command: &[u8],
        receipt: &[u8],
        envelope: &[u8],
    ) -> Result<(), StoreError> {
        let player_id = player_id.to_string();
        let request_id = request_id.to_string();
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute(SAVE_CHECKPOINT, [envelope])?;
        transaction.execute(
            "INSERT INTO command_receipts (player_id, request_id, command, receipt)
             VALUES (?1, ?2, ?3, ?4)",
            params![player_id, request_id, command, receipt],
        )?;
        transaction.execute(
            "INSERT INTO command_audit (player_id, request_id) VALUES (?1, ?2)",
            params![player_id, request_id],
        )?;
        transaction.commit()?;
        Ok(())
    }
}
