use std::{
    path::Path,
    sync::{
        atomic::{AtomicI64, Ordering},
        Arc,
    },
};

use society_identity::{GuestCredential, PlayerId, SessionToken};
use society_persistence::{
    engine::{CharacterProfile, JoinCredential, LifecycleError, PersistentWorld},
    SessionPolicy, StoreError,
};
use society_sim::{
    citizens::{Ambition, Controller, OfflineDelegation, Sex},
    commands::{self, Command, CommandError, Issuer, Outcome},
    generator,
    ids::CitizenId,
    persistence, SimConfig,
};
use tempfile::tempdir;
use uuid::Uuid;

fn config() -> SimConfig {
    SimConfig::new(42, 100)
}

fn profile() -> CharacterProfile {
    CharacterProfile {
        given_name: "Farzaneh".into(),
        family_name: "Daryani".into(),
        sex: Sex::Female,
        age_years: 25,
        ambition: Ambition::Service,
    }
}

fn open_with_clock(path: &Path, clock: &Arc<AtomicI64>) -> PersistentWorld {
    let clock = Arc::clone(clock);
    PersistentWorld::open_with_session_policy(
        path,
        config(),
        clock.load(Ordering::Relaxed),
        SessionPolicy {
            confirmed_seconds: 100,
            pending_seconds: 10,
        },
        move || clock.load(Ordering::Relaxed),
    )
    .unwrap()
}

fn assert_expired<T>(result: Result<T, LifecycleError>) {
    assert!(matches!(
        result,
        Err(LifecycleError::Store(StoreError::SessionExpired))
    ));
}

#[test]
fn expired_token_cannot_read_act_replay_or_join_but_verified_login_keeps_citizen() {
    let dir = tempdir().unwrap();
    let clock = Arc::new(AtomicI64::new(10));
    let mut world = open_with_clock(&dir.path().join("world.sqlite"), &clock);
    let player = PlayerId::issue();
    let session = world.create_verified_player(player, profile()).unwrap();
    let command = Command::SetDelegation {
        citizen: CitizenId(session.identity.citizen_id.0),
        delegation: OfflineDelegation::default(),
    };
    let request = Uuid::from_u128(1);
    let receipt = world
        .execute_once(&session.token, request, command.clone())
        .unwrap();
    clock.store(109, Ordering::Relaxed);
    world.household_view(&session.token).unwrap();
    clock.store(110, Ordering::Relaxed);
    let snapshot = world.save_envelope().unwrap().state_hash;
    assert_expired(world.execute(&session.token, command.clone()));
    assert_expired(world.execute_once(&session.token, request, command.clone()));
    assert_expired(world.citizen_view(&session.token));
    assert_expired(world.household_view(&session.token));
    assert_expired(world.session_snapshot(&session.token));
    assert_expired(world.join(Some(JoinCredential::Resume(&session.token)), 110));
    assert_eq!(world.save_envelope().unwrap().state_hash, snapshot);

    let renewed = world.login_verified_player(player).unwrap();
    assert_eq!(renewed.identity, session.identity);
    assert_eq!(
        world
            .execute_once(&renewed.token, request, command)
            .unwrap(),
        receipt
    );
    world.disconnect(&renewed.token, 210).unwrap();
}

#[test]
fn guest_retry_window_survives_restart_and_is_not_extended_by_retries() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("world.sqlite");
    let clock = Arc::new(AtomicI64::new(310));
    let mut world = open_with_clock(&path, &clock);
    let guest = world.issue_guest_credential(11).unwrap();
    let join = || {
        Some(JoinCredential::Guest {
            credential: &guest,
            profile: profile(),
        })
    };
    let initial = world.join(join(), 310).unwrap();
    world.session_snapshot(&initial.token).unwrap();
    drop(world);

    clock.store(319, Ordering::Relaxed);
    let mut world = open_with_clock(&path, &clock);
    let retry = world.join(join(), 319).unwrap();
    assert_eq!(retry.identity, initial.identity);
    assert_invalid(world.join(Some(JoinCredential::Resume(&initial.token)), 319));
    clock.store(320, Ordering::Relaxed);
    assert_expired(world.join(join(), 320));
    world.citizen_view(&retry.token).unwrap();
    clock.store(419, Ordering::Relaxed);
    world.household_view(&retry.token).unwrap();
    clock.store(420, Ordering::Relaxed);
    assert_expired(world.session_snapshot(&retry.token));
    world.disconnect(&retry.token, 420).unwrap();
}

#[test]
fn resume_retry_never_extends_the_prior_tokens_expiry() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("world.sqlite");
    let clock = Arc::new(AtomicI64::new(10));
    let mut world = open_with_clock(&path, &clock);
    let original = world
        .create_verified_player(PlayerId::issue(), profile())
        .unwrap();
    let resume = || Some(JoinCredential::Resume(&original.token));
    clock.store(106, Ordering::Relaxed);
    world.disconnect(&original.token, 106).unwrap();
    let lost = world.join(resume(), 106).unwrap();
    drop(world);

    clock.store(109, Ordering::Relaxed);
    let mut world = open_with_clock(&path, &clock);
    let retry = world.join(resume(), 109).unwrap();
    assert_eq!(retry.identity, lost.identity);
    clock.store(110, Ordering::Relaxed);
    assert_expired(world.join(resume(), 110));
    clock.store(118, Ordering::Relaxed);
    world.session_snapshot(&retry.token).unwrap();
    clock.store(119, Ordering::Relaxed);
    assert_expired(world.join(Some(JoinCredential::Resume(&retry.token)), 119));
    assert_expired(world.session_snapshot(&retry.token));
}

#[test]
fn v4_migration_grants_existing_tokens_a_deadline_once() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("world.sqlite");
    let clock = Arc::new(AtomicI64::new(10));
    let mut world = open_with_clock(&path, &clock);
    let confirmed = world
        .create_verified_player(PlayerId::issue(), profile())
        .unwrap();
    let guest = world.issue_guest_credential(10).unwrap();
    let guest_join = || {
        Some(JoinCredential::Guest {
            credential: &guest,
            profile: profile(),
        })
    };
    let pending = world.join(guest_join(), 10).unwrap();
    drop(world);
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(
        "ALTER TABLE players DROP COLUMN token_expires_at;
         ALTER TABLE pending_joins DROP COLUMN expires_at;
         PRAGMA user_version = 4;",
    )
    .unwrap();
    drop(db);

    clock.store(500, Ordering::Relaxed);
    let mut world = open_with_clock(&path, &clock);
    let db = rusqlite::Connection::open(&path).unwrap();
    let expiry = |player: PlayerId| {
        db.query_row(
            "SELECT token_expires_at FROM players WHERE player_id = ?1",
            [player.to_string()],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
    };
    assert_eq!(expiry(confirmed.identity.player_id), 600);
    assert_eq!(expiry(pending.identity.player_id), 510);
    clock.store(510, Ordering::Relaxed);
    assert_expired(world.join(guest_join(), 510));
    assert_expired(world.join(Some(JoinCredential::Resume(&pending.token)), 510));
    drop(world);
    clock.store(600, Ordering::Relaxed);
    let mut world = open_with_clock(&path, &clock);
    assert_expired(world.join(Some(JoinCredential::Resume(&confirmed.token)), 600));
}

#[test]
fn execute_once_recovers_receipt_after_restart_without_reposting_gift() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("world.sqlite");
    let request = Uuid::from_u128(1);
    let (sender, gift, receipt, cash) = {
        let mut world = PersistentWorld::open(&path, config(), 10).unwrap();
        let sender = world
            .create_verified_player(PlayerId::issue(), profile())
            .unwrap();
        let recipient = world
            .create_verified_player(PlayerId::issue(), profile())
            .unwrap();
        let from = CitizenId(sender.identity.citizen_id.0);
        let to = CitizenId(recipient.identity.citizen_id.0);
        let gift = Command::GiveMoney {
            from,
            to,
            amount: 100,
        };
        let cash = world.household_view(&sender.token).unwrap().cash;
        let receipt = world
            .execute_once(&sender.token, request, gift.clone())
            .unwrap();
        assert!(receipt.gift_transaction.is_some());
        assert_eq!(
            world
                .execute_once(&sender.token, request, gift.clone())
                .unwrap(),
            receipt
        );
        assert_eq!(
            world.household_view(&sender.token).unwrap().cash,
            cash - 100
        );
        assert!(matches!(
            world.execute_once(
                &sender.token,
                request,
                Command::GiveMoney {
                    from,
                    to,
                    amount: 101
                }
            ),
            Err(LifecycleError::RequestConflict)
        ));
        assert!(matches!(
            world.execute_once(&SessionToken::issue(), request, gift.clone()),
            Err(LifecycleError::Store(StoreError::InvalidSession))
        ));
        let reverse = world
            .execute_once(
                &recipient.token,
                request,
                Command::GiveMoney {
                    from: to,
                    to: from,
                    amount: 25,
                },
            )
            .unwrap();
        assert_ne!(reverse.gift_transaction, receipt.gift_transaction);
        (sender, gift, receipt, cash - 75)
    };

    let mut world = PersistentWorld::open(&path, config(), 20).unwrap();
    let resumed = world
        .join(Some(JoinCredential::Resume(&sender.token)), 20)
        .unwrap();
    assert_eq!(
        world
            .execute_once(&resumed.token, request, gift.clone())
            .unwrap(),
        receipt
    );
    assert!(matches!(
        world.execute_once(&sender.token, request, gift.clone()),
        Err(LifecycleError::Store(StoreError::InvalidSession))
    ));
    assert_eq!(
        world.execute_once(&resumed.token, request, gift).unwrap(),
        receipt
    );
    assert_eq!(world.household_view(&resumed.token).unwrap().cash, cash);
    let db = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(command_rows(&db), (2, 2));
    let audit: Vec<u8> = db
        .query_row(
            "SELECT receipt FROM command_audit JOIN command_receipts USING(player_id, request_id)
         WHERE command_audit.player_id = ?1 AND command_audit.request_id = ?2",
            [sender.identity.player_id.to_string(), request.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<society_persistence::engine::ExecutedCommand>(&audit).unwrap(),
        receipt
    );
}

#[test]
fn audit_failure_rolls_back_world_and_receipt_in_a_migrated_database() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("world.sqlite");
    let (sender, recipient) = {
        let mut world = PersistentWorld::open(&path, config(), 10).unwrap();
        let sender = world
            .create_verified_player(PlayerId::issue(), profile())
            .unwrap();
        let recipient = world
            .create_verified_player(PlayerId::issue(), profile())
            .unwrap();
        world.disconnect(&sender.token, 11).unwrap();
        (sender, recipient)
    };
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(
        "ALTER TABLE players DROP COLUMN token_expires_at;
         DROP TABLE pending_joins; DROP TABLE command_audit; DROP TABLE command_receipts;
         PRAGMA user_version = 2;",
    )
    .unwrap();
    let mut world = PersistentWorld::open(&path, config(), 20).unwrap();
    let resumed = world
        .join(Some(JoinCredential::Resume(&sender.token)), 20)
        .unwrap();
    db.execute_batch(
        "CREATE TRIGGER fail_audit BEFORE INSERT ON command_audit BEGIN
             SELECT RAISE(ABORT, 'audit failure');
         END;",
    )
    .unwrap();
    let before = world.save_envelope().unwrap().state_hash;
    let disk_checkpoint = || {
        db.query_row("SELECT envelope FROM checkpoint", [], |row| {
            row.get::<_, Vec<u8>>(0)
        })
        .unwrap()
    };
    let disk_before = disk_checkpoint();
    let gift = Command::GiveMoney {
        from: CitizenId(sender.identity.citizen_id.0),
        to: CitizenId(recipient.identity.citizen_id.0),
        amount: 10,
    };
    let request = Uuid::from_u128(1);
    assert!(matches!(
        world.execute_once(&resumed.token, request, gift.clone()),
        Err(LifecycleError::Store(StoreError::Database(_)))
    ));
    assert_eq!(world.save_envelope().unwrap().state_hash, before);
    assert_eq!(disk_checkpoint(), disk_before);
    assert_eq!(command_rows(&db), (0, 0));
    db.execute_batch("DROP TRIGGER fail_audit").unwrap();
    world.execute_once(&resumed.token, request, gift).unwrap();
    assert_eq!(command_rows(&db), (1, 1));
}

fn command_rows(db: &rusqlite::Connection) -> (i64, i64) {
    db.query_row(
        "SELECT (SELECT count(*) FROM command_receipts), (SELECT count(*) FROM command_audit)",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .unwrap()
}

#[test]
fn authenticated_command_and_household_views_survive_restart() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("world.sqlite");
    let (first, second, sender, recipient, sender_cash, recipient_cash) = {
        let mut world = PersistentWorld::open(&path, config(), 10).unwrap();
        let first = world
            .create_verified_player(PlayerId::issue(), profile())
            .unwrap();
        let second = world
            .create_verified_player(PlayerId::issue(), profile())
            .unwrap();
        let sender = CitizenId(first.identity.citizen_id.0);
        let recipient = CitizenId(second.identity.citizen_id.0);
        let sender_cash = world.household_view(&first.token).unwrap().cash;
        let recipient_cash = world.household_view(&second.token).unwrap().cash;
        let gift = Command::GiveMoney {
            from: sender,
            to: recipient,
            amount: 100,
        };
        let before = world.save_envelope().unwrap().state_hash;

        assert!(matches!(
            world.execute(&second.token, gift.clone()),
            Err(LifecycleError::Command(CommandError::NotAuthorized))
        ));
        let invalid = SessionToken::issue();
        assert!(matches!(
            world.execute(&invalid, gift.clone()),
            Err(LifecycleError::Store(StoreError::InvalidSession))
        ));
        assert!(matches!(
            world.household_view(&invalid),
            Err(LifecycleError::Store(StoreError::InvalidSession))
        ));
        let guest = world.issue_guest_credential(10).unwrap();
        let enrollment_token: SessionToken = guest.expose().parse().unwrap();
        assert!(matches!(
            world.execute(&enrollment_token, gift.clone()),
            Err(LifecycleError::Store(StoreError::InvalidSession))
        ));
        let character = profile();
        for lifecycle in [
            Command::SetPresence {
                citizen: sender,
                online: false,
            },
            Command::CreateCharacter {
                player_id: first.identity.player_id.to_string(),
                given_name: character.given_name,
                family_name: character.family_name,
                sex: character.sex,
                age_years: character.age_years,
                ambition: character.ambition,
            },
        ] {
            assert!(matches!(
                world.execute(&first.token, lifecycle),
                Err(LifecycleError::Command(CommandError::NotAuthorized))
            ));
        }
        assert_eq!(world.save_envelope().unwrap().state_hash, before);
        let result = world.execute(&first.token, gift).unwrap();
        assert_eq!(result.outcome, Outcome::Done);
        let envelope = world.save_envelope().unwrap();
        let engine = persistence::load_str(&serde_json::to_string(&envelope).unwrap()).unwrap();
        assert_eq!(
            result.gift_transaction,
            engine.ledger.recent.back().map(|tx| tx.id)
        );
        assert!(result.gift_transaction.is_some());
        // Do not disconnect or explicitly save: execute itself must persist the gift.
        (
            first,
            second,
            sender,
            recipient,
            sender_cash,
            recipient_cash,
        )
    };

    let mut world = PersistentWorld::open(&path, config(), 20).unwrap();
    let sender_session = world
        .join(Some(JoinCredential::Resume(&first.token)), 20)
        .unwrap();
    let recipient_session = world
        .join(Some(JoinCredential::Resume(&second.token)), 20)
        .unwrap();
    let household = world.household_view(&sender_session.token).unwrap();
    assert_eq!(
        household.id,
        world.citizen_view(&sender_session.token).unwrap().household
    );
    assert_eq!(household.members, vec![sender]);
    assert_eq!(household.cash, sender_cash - 100);
    let household = world.household_view(&recipient_session.token).unwrap();
    assert_eq!(household.members, vec![recipient]);
    assert_eq!(household.cash, recipient_cash + 100);
    assert!(matches!(
        world.execute(
            &first.token,
            Command::GiveMoney {
                from: sender,
                to: recipient,
                amount: 100
            }
        ),
        Err(LifecycleError::Store(StoreError::InvalidSession))
    ));
    assert!(matches!(
        world.household_view(&first.token),
        Err(LifecycleError::Store(StoreError::InvalidSession))
    ));
}

#[test]
fn engine_restart_restores_checkpoint_and_continues_deterministically() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("world.sqlite");
    let player = PlayerId::issue();
    let delegation = OfflineDelegation {
        attend_work: false,
        buy_essentials: true,
    };
    let (identity, token, before_restart) = {
        let mut world = PersistentWorld::open(&path, config(), 10).unwrap();
        let first = world.create_verified_player(player, profile()).unwrap();
        world
            .set_delegation(&first.token, delegation.clone())
            .unwrap();
        world.disconnect(&first.token, 11).unwrap();
        let second = world.login_verified_player(player).unwrap();
        assert_eq!(first.identity, second.identity);
        world.disconnect(&second.token, 12).unwrap();
        world.run_hours(36);
        world.save().unwrap();
        (
            second.identity,
            second.token.expose(),
            world.save_envelope().unwrap(),
        )
    };
    let citizen = CitizenId(identity.citizen_id.0);
    let mut world = PersistentWorld::open(&path, config(), 20).unwrap();
    let restored = world.save_envelope().unwrap();
    assert_eq!(restored.state_hash, before_restart.state_hash);
    assert_eq!(restored.world, before_restart.world);
    let mut reference = generator::generate(config());
    let character = profile();
    commands::apply(
        &mut reference,
        &Issuer::System,
        Command::CreateCharacter {
            player_id: player.to_string(),
            given_name: character.given_name,
            family_name: character.family_name,
            sex: character.sex,
            age_years: character.age_years,
            ambition: character.ambition,
        },
    )
    .unwrap();
    let issuer = Issuer::Player {
        player_id: player.to_string(),
    };
    commands::apply(
        &mut reference,
        &issuer,
        Command::SetDelegation {
            citizen,
            delegation: delegation.clone(),
        },
    )
    .unwrap();
    commands::apply(
        &mut reference,
        &issuer,
        Command::SetPresence {
            citizen,
            online: false,
        },
    )
    .unwrap();
    reference.run_hours(36);
    assert_eq!(
        restored.state_hash,
        persistence::to_envelope(&reference).unwrap().state_hash
    );
    assert_eq!(
        reference.citizen(citizen).controller,
        Controller::Human {
            player_id: player.to_string(),
            online: false,
            delegation: delegation.clone(),
        }
    );
    world.run_hours(48);
    reference.run_hours(48);
    assert_eq!(
        world.save_envelope().unwrap().state_hash,
        persistence::to_envelope(&reference).unwrap().state_hash
    );

    let token: SessionToken = token.parse().unwrap();
    let resumed = world
        .join(Some(JoinCredential::Resume(&token)), 21)
        .unwrap();
    assert_eq!(resumed.identity, identity);
    assert_eq!(world.citizen_view(&resumed.token).unwrap().id, citizen);
    commands::apply(
        &mut reference,
        &issuer,
        Command::SetPresence {
            citizen,
            online: true,
        },
    )
    .unwrap();
    world.run_hours(48);
    reference.run_hours(48);
    assert_eq!(
        world.save_envelope().unwrap().state_hash,
        persistence::to_envelope(&reference).unwrap().state_hash
    );
}

#[test]
fn anonymous_join_requires_an_issued_guest_credential_and_resumes_after_restart() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("world.sqlite");
    let (identity, resume) = {
        let mut world = PersistentWorld::open(&path, config(), 10).unwrap();
        let initial = world.save_envelope().unwrap().state_hash;
        assert_invalid(world.join(None, 10));
        let forged = GuestCredential::issue();
        assert_invalid(world.join(
            Some(JoinCredential::Guest {
                credential: &forged,
                profile: profile(),
            }),
            10,
        ));
        assert_invalid(world.join(Some(JoinCredential::Resume(&SessionToken::issue())), 10));
        let expired = world.issue_guest_credential(10).unwrap();
        assert_invalid(world.join(
            Some(JoinCredential::Guest {
                credential: &expired,
                profile: profile(),
            }),
            310,
        ));
        assert_eq!(world.save_envelope().unwrap().state_hash, initial);
        let issued = world.issue_guest_credential(310).unwrap();
        let credential: GuestCredential = issued.expose().parse().unwrap();
        let session = world
            .join(
                Some(JoinCredential::Guest {
                    credential: &credential,
                    profile: profile(),
                }),
                311,
            )
            .unwrap();
        world.household_view(&session.token).unwrap();
        assert_invalid(world.join(
            Some(JoinCredential::Guest {
                credential: &credential,
                profile: profile(),
            }),
            312,
        ));
        world.disconnect(&session.token, 312).unwrap();
        (session.identity, session.token)
    };
    let mut world = PersistentWorld::open(&path, config(), 400).unwrap();
    let resumed = world
        .join(Some(JoinCredential::Resume(&resume)), 401)
        .unwrap();
    assert_eq!(resumed.identity, identity);
    assert!(matches!(
        world.join(Some(JoinCredential::Resume(&resumed.token)), 402),
        Err(LifecycleError::Store(StoreError::AlreadyOnline))
    ));
    assert_invalid(world.join(Some(JoinCredential::Resume(&resume)), 403));
}

#[test]
fn lost_guest_welcome_can_be_retried_after_restart_without_creating_another_citizen() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("world.sqlite");
    let (credential, lost, population) = {
        let mut world = PersistentWorld::open(&path, config(), 10).unwrap();
        let credential = world.issue_guest_credential(10).unwrap();
        let session = world
            .join(
                Some(JoinCredential::Guest {
                    credential: &credential,
                    profile: profile(),
                }),
                11,
            )
            .unwrap();
        world.session_snapshot(&session.token).unwrap();
        let population = world.save_envelope().unwrap().world["citizens"]
            .as_array()
            .unwrap()
            .len();
        world.disconnect(&session.token, 12).unwrap();
        (credential, session, population)
    };
    let mut world = PersistentWorld::open(&path, config(), 400).unwrap();
    let guest = || {
        Some(JoinCredential::Guest {
            credential: &credential,
            profile: profile(),
        })
    };
    let replacement = world.join(guest(), 401).unwrap();
    assert_eq!(replacement.identity, lost.identity);
    assert_invalid(world.join(Some(JoinCredential::Resume(&lost.token)), 402));
    assert_eq!(
        world.save_envelope().unwrap().world["citizens"]
            .as_array()
            .unwrap()
            .len(),
        population
    );
    world.household_view(&replacement.token).unwrap();
    drop(world);
    let mut world = PersistentWorld::open(&path, config(), 500).unwrap();
    assert_invalid(world.join(guest(), 501));
}

#[test]
fn lost_resume_welcome_can_be_retried_after_restart_and_replaces_the_pending_token() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("world.sqlite");
    let (original, lost) = {
        let mut world = PersistentWorld::open(&path, config(), 10).unwrap();
        let original = world
            .create_verified_player(PlayerId::issue(), profile())
            .unwrap();
        world.disconnect(&original.token, 11).unwrap();
        let lost = world
            .join(Some(JoinCredential::Resume(&original.token)), 12)
            .unwrap();
        world.session_snapshot(&lost.token).unwrap();
        (original, lost)
    };
    let mut world = PersistentWorld::open(&path, config(), 20).unwrap();
    let replacement = world
        .join(Some(JoinCredential::Resume(&original.token)), 21)
        .unwrap();
    let newest = world
        .join(Some(JoinCredential::Resume(&original.token)), 22)
        .unwrap();
    assert_eq!(newest.identity, original.identity);
    assert_invalid(world.join(Some(JoinCredential::Resume(&replacement.token)), 23));
    assert_invalid(world.join(Some(JoinCredential::Resume(&lost.token)), 23));
    world
        .execute(
            &newest.token,
            Command::SetDelegation {
                citizen: CitizenId(newest.identity.citizen_id.0),
                delegation: OfflineDelegation::default(),
            },
        )
        .unwrap();
    assert_invalid(world.join(Some(JoinCredential::Resume(&original.token)), 24));
}

#[test]
fn startup_reconciles_a_checkpoint_left_online() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("world.sqlite");
    let session = {
        let mut world = PersistentWorld::open(&path, config(), 10).unwrap();
        world
            .create_verified_player(PlayerId::issue(), profile())
            .unwrap()
    };
    let mut world = PersistentWorld::open(&path, config(), 20).unwrap();
    assert!(world.citizen_view(&session.token).is_err());
    let envelope = world.save_envelope().unwrap();
    let restored = persistence::load_str(&serde_json::to_string(&envelope).unwrap()).unwrap();
    assert!(matches!(
        restored
            .citizen(CitizenId(session.identity.citizen_id.0))
            .controller,
        Controller::Human { online: false, .. }
    ));
    assert_eq!(
        world
            .join(Some(JoinCredential::Resume(&session.token)), 21)
            .unwrap()
            .identity,
        session.identity
    );
}

fn assert_invalid(result: Result<society_persistence::PlayerSession, LifecycleError>) {
    assert!(matches!(
        result,
        Err(LifecycleError::Store(StoreError::InvalidSession))
    ));
}
