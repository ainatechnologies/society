//! Authoritative simulation lifecycle and verified join boundary for the transport.

use std::{path::Path, str};

use serde::{Deserialize, Serialize};
use society_identity::{CitizenId, GuestCredential, PlayerId, PlayerIdentity, SessionToken};
use society_sim::{
    citizens::{Ambition, Controller, OfflineDelegation, Sex},
    commands::{self, Command, CommandError, Issuer, Outcome},
    economy::ledger::TxReason,
    generator, ids,
    persistence::{self, SaveEnvelope},
    views, SimConfig, World,
};
use thiserror::Error;
use uuid::Uuid;

use crate::{
    joins::JoinProof, unix_seconds, PlayerSession, Presence, SessionPolicy, StoreError, WorldStore,
};

const GUEST_TTL_SECONDS: i64 = 300;

#[derive(Debug, Error)]
pub enum LifecycleError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Save(#[from] persistence::PersistenceError),
    #[error(transparent)]
    Utf8(#[from] str::Utf8Error),
    #[error("engine rejected command: {0}")]
    Command(CommandError),
    #[error("request ID already used for a different command")]
    RequestConflict,
    #[error("command receipt encoding: {0}")]
    ReceiptEncoding(#[from] serde_json::Error),
    #[error("world and identity store disagree about citizen ownership")]
    InvalidBinding,
}

pub struct CharacterProfile {
    pub given_name: String,
    pub family_name: String,
    pub sex: Sex,
    pub age_years: u32,
    pub ambition: Ambition,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct ExecutedCommand {
    pub outcome: Outcome,
    pub gift_transaction: Option<ids::TxId>,
}

pub enum JoinCredential<'a> {
    Guest {
        credential: &'a GuestCredential,
        profile: CharacterProfile,
    },
    Resume(&'a SessionToken),
}

pub struct PersistentWorld {
    store: WorldStore,
    world: World,
}

impl PersistentWorld {
    pub fn open(
        path: impl AsRef<Path>,
        config: SimConfig,
        now: i64,
    ) -> Result<Self, LifecycleError> {
        Self::open_with_session_policy(path, config, now, SessionPolicy::default(), unix_seconds)
    }

    /// Use the supplied wall clock (Unix seconds) for session token deadlines.
    pub fn open_with_session_policy(
        path: impl AsRef<Path>,
        config: SimConfig,
        now: i64,
        policy: SessionPolicy,
        clock: impl Fn() -> i64 + Send + 'static,
    ) -> Result<Self, LifecycleError> {
        let mut store = WorldStore::open_with_session_policy(path, now, policy, clock)?;
        let saved = store.load_checkpoint()?;
        let mut world = match saved.as_deref() {
            Some(bytes) => persistence::load_str(str::from_utf8(bytes)?)?,
            None => generator::generate(config),
        };
        let presence = store.player_presence()?;
        let human_count = world
            .citizens
            .iter()
            .filter(|citizen| !citizen.is_ai())
            .count();
        if presence.len() != human_count {
            return Err(LifecycleError::InvalidBinding);
        }
        let mut reconciled = false;
        for entry in presence {
            let online = entry.presence == Presence::Online;
            if binding_online(&world, entry.identity)? != online {
                set_presence(&mut world, entry.identity, online)?;
                reconciled = true;
            }
        }
        if saved.is_none() || reconciled {
            store.save_checkpoint(&checkpoint(&world)?)?;
        }
        Ok(Self { store, world })
    }

    /// Call only from an explicit guest enrollment flow, not as a fallback for missing join credentials.
    pub fn issue_guest_credential(&mut self, now: i64) -> Result<GuestCredential, LifecycleError> {
        Ok(self
            .store
            .issue_guest(now, now.saturating_add(GUEST_TTL_SECONDS))?)
    }

    /// Network join boundary: an issued, unused guest credential or a valid resume token is required.
    pub fn join(
        &mut self,
        credential: Option<JoinCredential<'_>>,
        now: i64,
    ) -> Result<PlayerSession, LifecycleError> {
        match credential.ok_or(StoreError::InvalidSession)? {
            JoinCredential::Guest {
                credential,
                profile,
            } => match self.retry_join(JoinProof::Guest(credential))? {
                Some(session) => Ok(session),
                None => self.create_player(PlayerId::issue(), profile, Some((credential, now))),
            },
            JoinCredential::Resume(token) => self
                .retry_join(JoinProof::Resume(token))?
                .ok_or(StoreError::InvalidSession.into()),
        }
    }

    fn retry_join(
        &mut self,
        proof: JoinProof<'_>,
    ) -> Result<Option<PlayerSession>, LifecycleError> {
        let now = (self.store.clock)();
        let Some(binding) = self.store.retry_binding(&proof, now)? else {
            return Ok(None);
        };
        let online = binding_online(&self.world, binding.identity)?;
        if online && !binding.fallback {
            if let JoinProof::Resume(token) = proof {
                self.store.confirm_join_at(token, now)?;
            }
            return Err(StoreError::AlreadyOnline.into());
        }
        let mut next = self.world.clone();
        set_presence(&mut next, binding.identity, true)?;
        let session = self
            .store
            .retry_join(binding, proof, &checkpoint(&next)?, now)?;
        self.world = next;
        Ok(Some(session))
    }

    /// Only call after a trusted account provider verifies this player ID. Never dispatch from client input.
    pub fn create_verified_player(
        &mut self,
        player_id: PlayerId,
        profile: CharacterProfile,
    ) -> Result<PlayerSession, LifecycleError> {
        self.create_player(player_id, profile, None)
    }

    /// Only call after a trusted account provider verifies this player ID. Never dispatch from client input.
    pub fn login_verified_player(
        &mut self,
        player_id: PlayerId,
    ) -> Result<PlayerSession, LifecycleError> {
        let entry = self
            .store
            .player_presence()?
            .into_iter()
            .find(|entry| entry.identity.player_id == player_id)
            .ok_or(StoreError::NotRegistered)?;
        self.activate(entry.identity)
    }

    fn create_player(
        &mut self,
        player_id: PlayerId,
        profile: CharacterProfile,
        guest: Option<(&GuestCredential, i64)>,
    ) -> Result<PlayerSession, LifecycleError> {
        let mut next = None;
        let session = self.store.enroll::<LifecycleError>(guest, player_id, || {
            let mut world = self.world.clone();
            let outcome = commands::apply(
                &mut world,
                &Issuer::System,
                Command::CreateCharacter {
                    player_id: player_id.to_string(),
                    given_name: profile.given_name,
                    family_name: profile.family_name,
                    sex: profile.sex,
                    age_years: profile.age_years,
                    ambition: profile.ambition,
                },
            )
            .map_err(LifecycleError::Command)?;
            let Outcome::CharacterCreated { citizen, .. } = outcome else {
                return Err(LifecycleError::InvalidBinding);
            };
            let envelope = checkpoint(&world)?;
            next = Some(world);
            Ok((CitizenId(citizen.0), envelope))
        })?;
        self.world = next.expect("enrollment committed prepared world");
        Ok(session)
    }

    fn activate(&mut self, identity: PlayerIdentity) -> Result<PlayerSession, LifecycleError> {
        let mut next = self.world.clone();
        set_presence(&mut next, identity, true)?;
        let envelope = checkpoint(&next)?;
        let session = self.store.activate(
            "SELECT player_id, citizen_id, online, token_expires_at FROM players WHERE player_id = ?1",
            &identity.player_id.to_string(),
            StoreError::NotRegistered,
            Some(&envelope),
        )?;
        self.world = next;
        Ok(session)
    }

    /// Trusted transport cleanup for the current lease, including after its token expires.
    pub fn disconnect(&mut self, token: &SessionToken, now: i64) -> Result<(), LifecycleError> {
        let identity = self.store.disconnect_identity(token)?;
        let mut next = self.world.clone();
        set_presence(&mut next, identity, false)?;
        self.store.disconnect(token, &checkpoint(&next)?, now)?;
        self.world = next;
        Ok(())
    }

    pub fn set_delegation(
        &mut self,
        token: &SessionToken,
        delegation: OfflineDelegation,
    ) -> Result<(), LifecycleError> {
        let identity = self.store.confirm_join(token)?;
        self.execute_player(
            identity,
            Command::SetDelegation {
                citizen: ids::CitizenId(identity.citizen_id.0),
                delegation,
            },
        )?;
        Ok(())
    }

    /// Apply a command as the bound player and save before returning its outcome.
    /// Character creation and presence changes must use the session lifecycle APIs.
    pub fn execute(
        &mut self,
        token: &SessionToken,
        command: Command,
    ) -> Result<ExecutedCommand, LifecycleError> {
        let identity = self.store.confirm_join(token)?;
        self.execute_player(identity, command)
    }

    /// Commit an accepted command and its receipt and audit record together.
    /// Retry with the same UUID and command to recover the receipt, even after reconnect.
    pub fn execute_once(
        &mut self,
        token: &SessionToken,
        request_id: Uuid,
        command: Command,
    ) -> Result<ExecutedCommand, LifecycleError> {
        let identity = self.store.confirm_join(token)?;
        let canonical_command = serde_json::to_vec(&command)?;
        if let Some(stored) = self.store.command_receipt(identity.player_id, request_id)? {
            if stored.command != canonical_command {
                return Err(LifecycleError::RequestConflict);
            }
            return Ok(serde_json::from_slice(&stored.receipt)?);
        }
        let (next, receipt) = self.prepare_command(identity, command)?;
        self.store.commit_command(
            identity.player_id,
            request_id,
            &canonical_command,
            &serde_json::to_vec(&receipt)?,
            &checkpoint(&next)?,
        )?;
        self.world = next;
        Ok(receipt)
    }

    fn execute_player(
        &mut self,
        identity: PlayerIdentity,
        command: Command,
    ) -> Result<ExecutedCommand, LifecycleError> {
        let (next, receipt) = self.prepare_command(identity, command)?;
        self.store.save_checkpoint(&checkpoint(&next)?)?;
        self.world = next;
        Ok(receipt)
    }

    fn prepare_command(
        &self,
        identity: PlayerIdentity,
        command: Command,
    ) -> Result<(World, ExecutedCommand), LifecycleError> {
        if matches!(
            command,
            Command::CreateCharacter { .. } | Command::SetPresence { .. }
        ) {
            return Err(LifecycleError::Command(CommandError::NotAuthorized));
        }
        if !binding_online(&self.world, identity)? {
            return Err(LifecycleError::InvalidBinding);
        }
        let mut next = self.world.clone();
        let gift_transaction =
            matches!(command, Command::GiveMoney { .. }).then_some(ids::TxId(next.ledger.next_tx));
        let outcome = apply_player(&mut next, identity, command)?;
        let gift_transaction = next.ledger.recent.back().and_then(|tx| {
            (Some(tx.id) == gift_transaction && tx.reason == TxReason::Gift).then_some(tx.id)
        });
        Ok((
            next,
            ExecutedCommand {
                outcome,
                gift_transaction,
            },
        ))
    }

    pub fn citizen_view(&self, token: &SessionToken) -> Result<views::CitizenView, LifecycleError> {
        let identity = self.store.confirm_join(token)?;
        self.citizen_view_for(identity)
    }

    /// Build a server-originated welcome or snapshot without treating it as proof of delivery.
    pub fn session_snapshot(
        &self,
        token: &SessionToken,
    ) -> Result<(views::CitizenView, views::HouseholdView), LifecycleError> {
        let identity = self.store.authenticate(token)?;
        Ok((
            self.citizen_view_for(identity)?,
            self.household_view_for(identity)?,
        ))
    }

    fn citizen_view_for(
        &self,
        identity: PlayerIdentity,
    ) -> Result<views::CitizenView, LifecycleError> {
        views::citizen(&self.world, ids::CitizenId(identity.citizen_id.0), true)
            .ok_or(LifecycleError::InvalidBinding)
    }

    /// Resolve the household from the authenticated citizen, never a client-supplied ID.
    pub fn household_view(
        &self,
        token: &SessionToken,
    ) -> Result<views::HouseholdView, LifecycleError> {
        let identity = self.store.confirm_join(token)?;
        self.household_view_for(identity)
    }

    fn household_view_for(
        &self,
        identity: PlayerIdentity,
    ) -> Result<views::HouseholdView, LifecycleError> {
        let citizen = self
            .world
            .citizens
            .get(ids::CitizenId(identity.citizen_id.0).idx())
            .ok_or(LifecycleError::InvalidBinding)?;
        views::household(&self.world, citizen.household).ok_or(LifecycleError::InvalidBinding)
    }

    pub fn save_envelope(&self) -> Result<SaveEnvelope, LifecycleError> {
        Ok(persistence::to_envelope(&self.world)?)
    }

    pub fn save(&mut self) -> Result<(), LifecycleError> {
        self.store.save_checkpoint(&checkpoint(&self.world)?)?;
        Ok(())
    }

    pub fn run_hours(&mut self, hours: u64) {
        self.world.run_hours(hours);
    }
}

fn checkpoint(world: &World) -> Result<Vec<u8>, LifecycleError> {
    let envelope = persistence::to_envelope(world)?;
    serde_json::to_vec(&envelope).map_err(|err| persistence::PersistenceError::from(err).into())
}

fn binding_online(world: &World, identity: PlayerIdentity) -> Result<bool, LifecycleError> {
    match world
        .citizens
        .get(ids::CitizenId(identity.citizen_id.0).idx())
        .map(|citizen| &citizen.controller)
    {
        Some(Controller::Human {
            player_id, online, ..
        }) if player_id == &identity.player_id.to_string() => Ok(*online),
        _ => Err(LifecycleError::InvalidBinding),
    }
}

fn set_presence(
    world: &mut World,
    identity: PlayerIdentity,
    online: bool,
) -> Result<(), LifecycleError> {
    apply_player(
        world,
        identity,
        Command::SetPresence {
            citizen: ids::CitizenId(identity.citizen_id.0),
            online,
        },
    )?;
    Ok(())
}

fn apply_player(
    world: &mut World,
    identity: PlayerIdentity,
    command: Command,
) -> Result<Outcome, LifecycleError> {
    commands::apply(
        world,
        &Issuer::Player {
            player_id: identity.player_id.to_string(),
        },
        command,
    )
    .map_err(LifecycleError::Command)
}
