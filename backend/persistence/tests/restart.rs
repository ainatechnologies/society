use society_identity::{CitizenId, PlayerId, PlayerIdentity, SessionToken};
use society_persistence::{PlayerPresence, Presence, StoreError, WorldStore};
use tempfile::tempdir;

// Stand-ins for engine-produced envelopes; semantic save validation is the engine loader's job.
const INITIAL: &[u8] = br#"{"format":"society-save","format_version":1,"engine_version":"0.1.0","tick":0,"state_hash":"fixture","world":{"citizens":[{"id":42,"online":false}]}}"#;
const OFFLINE: &[u8] = br#"{"format":"society-save","format_version":1,"engine_version":"0.1.0","tick":24,"state_hash":"fixture","world":{"citizens":[{"id":42,"online":false}]}}"#;

fn identity() -> PlayerIdentity {
    PlayerIdentity {
        player_id: PlayerId::issue(),
        citizen_id: CitizenId(42),
    }
}

#[test]
fn disconnect_restart_and_reconnect_restores_the_same_citizen() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("world.sqlite");
    let player = identity();
    let resume = {
        let mut world = WorldStore::open(&path, 10).unwrap();
        world.register(player, INITIAL, 10).unwrap();
        let session = world.login(player.player_id).unwrap();
        assert_eq!(world.authenticate(&session.token).unwrap(), player);
        world.disconnect(&session.token, OFFLINE, 12).unwrap();
        assert!(matches!(
            world.authenticate(&session.token),
            Err(StoreError::InvalidSession)
        ));
        session.token.expose()
    };

    let old_token = resume.parse().unwrap();
    let mut world = WorldStore::open(&path, 20).unwrap();
    assert_eq!(world.load_checkpoint().unwrap().as_deref(), Some(OFFLINE));
    assert_eq!(
        world.player_presence().unwrap(),
        vec![PlayerPresence {
            identity: player,
            presence: Presence::Offline {
                disconnected_at: 12
            },
        }]
    );
    assert!(matches!(
        world.reconnect(&SessionToken::issue()),
        Err(StoreError::InvalidSession)
    ));
    let resumed = world.reconnect(&old_token).unwrap();
    assert_eq!(resumed.identity, player);
    assert_eq!(world.authenticate(&resumed.token).unwrap(), player);
    assert_eq!(
        world.player_presence().unwrap()[0].presence,
        Presence::Online
    );
    assert!(matches!(
        world.reconnect(&old_token),
        Err(StoreError::InvalidSession)
    ));
    assert!(matches!(
        world.reconnect(&resumed.token),
        Err(StoreError::AlreadyOnline)
    ));
    assert!(matches!(
        world.login(player.player_id),
        Err(StoreError::AlreadyOnline)
    ));
    assert!(matches!(
        world.disconnect(&old_token, INITIAL, 21),
        Err(StoreError::InvalidSession)
    ));
    assert_eq!(world.load_checkpoint().unwrap().as_deref(), Some(OFFLINE));
}

#[test]
fn reopening_recovers_connections_left_online_and_preserves_last_committed_save() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("world.sqlite");
    let player = identity();
    let token = {
        let mut world = WorldStore::open(&path, 10).unwrap();
        assert!(world.load_checkpoint().unwrap().is_none());
        world.register(player, INITIAL, 10).unwrap();
        let session = world.login(player.player_id).unwrap();
        world.save_checkpoint(OFFLINE).unwrap();
        assert!(matches!(
            WorldStore::open(&path, 12),
            Err(StoreError::WorldInUse)
        ));
        session.token
    };

    let mut world = WorldStore::open(&path, 20).unwrap();
    assert_eq!(world.load_checkpoint().unwrap().as_deref(), Some(OFFLINE));
    assert_eq!(
        world.player_presence().unwrap()[0].presence,
        Presence::Offline {
            disconnected_at: 20
        },
    );
    assert_eq!(world.reconnect(&token).unwrap().identity, player);
}

#[test]
#[cfg(unix)]
fn dangling_symlink_and_direct_path_share_one_owner_lock() {
    use std::os::unix::fs::symlink;

    let directory = tempdir().unwrap();
    let path = directory.path().join("world.sqlite");
    let first_link = directory.path().join("first.sqlite");
    let second_link = directory.path().join("second.sqlite");
    symlink("second.sqlite", &first_link).unwrap();
    symlink("world.sqlite", &second_link).unwrap();

    let world = WorldStore::open(&first_link, 10).unwrap();
    assert!(matches!(
        WorldStore::open(&path, 12),
        Err(StoreError::WorldInUse)
    ));
    drop(world);
    WorldStore::open(&path, 12).unwrap();
}

#[test]
fn bindings_are_unique_and_fresh_login_invalidates_old_resume_token() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("world.sqlite");
    let player = identity();
    let mut world = WorldStore::open(&path, 10).unwrap();
    world.register(player, INITIAL, 10).unwrap();
    for duplicate in [
        PlayerIdentity {
            player_id: PlayerId::issue(),
            ..player
        },
        PlayerIdentity {
            citizen_id: CitizenId(7),
            ..player
        },
    ] {
        assert!(matches!(
            world.register(duplicate, OFFLINE, 10),
            Err(StoreError::AlreadyBound)
        ));
    }
    assert_eq!(world.load_checkpoint().unwrap().as_deref(), Some(INITIAL));
    let first = world.login(player.player_id).unwrap();
    world.disconnect(&first.token, INITIAL, 11).unwrap();
    let second = world.login(player.player_id).unwrap();
    assert!(matches!(
        world.authenticate(&first.token),
        Err(StoreError::InvalidSession)
    ));
    world.disconnect(&second.token, OFFLINE, 12).unwrap();
    assert!(matches!(
        world.reconnect(&first.token),
        Err(StoreError::InvalidSession)
    ));
}

#[test]
fn an_unrecognized_schema_is_not_modified() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("world.sqlite");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.pragma_update(None, "user_version", 99).unwrap();
    assert!(matches!(
        WorldStore::open(&path, 10),
        Err(StoreError::UnsupportedSchema(99))
    ));
    let version: i64 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 99);
}
