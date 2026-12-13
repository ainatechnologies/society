mod common;
use society_sim::persistence::{self, load_str, save_string, state_hash};

#[test]
fn same_seed_same_world() {
    let mut a = common::world(7, 300);
    let mut b = common::world(7, 300);
    a.run_days(30);
    b.run_days(30);
    assert_eq!(state_hash(&a), state_hash(&b));
    let mut c = common::world(8, 300);
    c.run_days(30);
    assert_ne!(state_hash(&a), state_hash(&c));
}

#[test]
fn restore_continues_identically() {
    let mut continuous = common::world(11, 300);
    continuous.run_days(40);

    let mut first = common::world(11, 300);
    first.run_days(20);
    let saved = save_string(&first).unwrap();
    let mut restored = load_str(&saved).unwrap();
    assert_eq!(state_hash(&first), state_hash(&restored));
    restored.run_days(20);
    assert_eq!(state_hash(&continuous), state_hash(&restored));
}

#[test]
fn new_saves_use_v3_and_preserve_daily_life() {
    let mut w = common::world(3, 100);
    w.citizens[0].stats.life.training_hours = 7;
    let serialized = save_string(&w).unwrap();
    let envelope: persistence::SaveEnvelope = serde_json::from_str(&serialized).unwrap();
    assert_eq!(envelope.format_version, 3);
    assert_eq!(
        load_str(&serialized).unwrap().citizens[0]
            .stats
            .life
            .training_hours,
        7
    );
}

#[test]
fn v1_saves_without_daily_life_load_and_upgrade_on_write() {
    let w = common::world(3, 100);
    let serialized = save_string(&w).unwrap();
    let mut envelope: persistence::SaveEnvelope = serde_json::from_str(&serialized).unwrap();
    envelope.format_version = 1;
    for citizen in envelope.world["citizens"].as_array_mut().unwrap() {
        citizen["stats"].as_object_mut().unwrap().remove("life");
    }
    envelope.state_hash = format!(
        "{:016x}",
        persistence::fnv1a64(&serde_json::to_vec(&envelope.world).unwrap())
    );
    let restored = load_str(&serde_json::to_string(&envelope).unwrap()).unwrap();
    assert_eq!(state_hash(&restored), state_hash(&w));
    let upgraded: persistence::SaveEnvelope =
        serde_json::from_str(&save_string(&restored).unwrap()).unwrap();
    assert_eq!(upgraded.format_version, 3);
}

#[test]
fn v2_saves_load_with_population_dynamics_disabled() {
    let mut w = common::world(3, 100);
    w.citizens[0].stats.life.training_hours = 7;
    let mut envelope = persistence::to_envelope(&w).unwrap();
    assert!(envelope.world["config"]
        .get("population_dynamics")
        .is_none());
    assert!(envelope.world["citizens"][0].get("population").is_none());
    envelope.format_version = 2;
    let restored = load_str(&serde_json::to_string(&envelope).unwrap()).unwrap();
    assert!(!restored.config.population_dynamics);
    assert_eq!(state_hash(&restored), state_hash(&w));
}

#[test]
fn save_file_roundtrip_is_atomic_and_verified() {
    let mut w = common::world(3, 200);
    w.run_days(5);
    let dir = std::env::temp_dir().join(format!("society-test-{}", std::process::id()));
    let path = dir.join("world.json");
    persistence::save(&w, &path).unwrap();
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        1,
        "no staging file left behind"
    );
    let back = persistence::load(&path).unwrap();
    assert_eq!(state_hash(&w), state_hash(&back));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn tampered_or_foreign_saves_are_rejected() {
    let w = common::world(5, 100);
    let saved = save_string(&w).unwrap();
    let mut env: serde_json::Value = serde_json::from_str(&saved).unwrap();
    env["world"]["tick"] = serde_json::json!(999);
    assert!(matches!(
        load_str(&env.to_string()),
        Err(persistence::PersistenceError::HashMismatch { .. })
    ));
    let mut env: serde_json::Value = serde_json::from_str(&saved).unwrap();
    env["format"] = serde_json::json!("something-else");
    assert!(matches!(
        load_str(&env.to_string()),
        Err(persistence::PersistenceError::WrongFormat(_))
    ));
    let mut env: serde_json::Value = serde_json::from_str(&saved).unwrap();
    env["format_version"] = serde_json::json!(99);
    assert!(matches!(
        load_str(&env.to_string()),
        Err(persistence::PersistenceError::UnsupportedVersion(99))
    ));
}
