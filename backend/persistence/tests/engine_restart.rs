use society_identity::{GuestCredential, PlayerId, SessionToken};
use society_persistence::{
    engine::{CharacterProfile, JoinCredential, LifecycleError, PersistentWorld},
    StoreError,
};
use society_sim::{
    citizens::{Ambition, Controller, OfflineDelegation, Sex},
    commands::{self, Command, CommandError, Issuer, Outcome},
    generator,
    ids::CitizenId,
    persistence, SimConfig,
};
use tempfile::tempdir;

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
    assert_invalid(world.join(Some(JoinCredential::Resume(&resume)), 401));
    assert!(matches!(
        world.join(Some(JoinCredential::Resume(&resumed.token)), 402),
        Err(LifecycleError::Store(StoreError::AlreadyOnline))
    ));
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
