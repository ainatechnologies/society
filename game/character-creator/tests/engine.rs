use serde_json::{json, Value};
use society_character_creation::{create_live_character, CreatedCharacter, LiveCharacterRequest};
use society_sim::{
    commands::CommandError, generator, invariants, persistence, sikka, views, SimConfig,
};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const REQUEST: &str = include_str!("fixtures/live.json");

#[test]
fn live_creation_uses_engine_generated_housing_savings_and_public_views() {
    let mut world = generator::generate(SimConfig::new(42, 200));
    let before = views::summary(&world);
    let request = serde_json::from_str(REQUEST).unwrap();
    let created = create_live_character(&mut world, "player-1", request).unwrap();

    assert_eq!(created.citizen.name, "Samin Navari");
    assert_eq!(created.citizen.age, 24);
    assert!(created.citizen.is_human);
    assert!(created.citizen.known_events.is_none());
    assert_eq!(created.citizen.household, created.household.id);
    assert_eq!(created.household.members, [created.citizen.id]);
    assert!(!created.household.address.is_empty());
    assert_eq!(created.citizen.household_cash, sikka(5000));
    assert_eq!(created.household.cash, sikka(5000));
    assert!(created.citizen.employer.is_none());
    let after = views::summary(&world);
    assert_eq!(after.population, before.population + 1);
    assert_eq!(after.households, before.households + 1);
    assert!(invariants::check(&world).is_empty());
}

#[test]
fn rejected_live_creation_leaves_the_engine_unchanged() {
    let mut world = generator::empty_world(SimConfig::new(42, 200));
    let before = persistence::state_hash(&world);
    let mut request: LiveCharacterRequest = serde_json::from_str(REQUEST).unwrap();
    assert!(matches!(
        create_live_character(&mut world, "", request.clone()),
        Err(CommandError::InvalidArgument(_))
    ));
    request.age_years = 71;
    assert!(matches!(
        create_live_character(&mut world, "player-1", request.clone()),
        Err(CommandError::InvalidArgument(_))
    ));
    request.age_years = 24;
    assert!(matches!(
        create_live_character(&mut world, "player-1", request),
        Err(CommandError::NoHousing)
    ));
    assert_eq!(persistence::state_hash(&world), before);
}

#[test]
fn live_requests_cannot_supply_a_player_id_or_an_origin_allocation() {
    for (field, value) in [
        ("player_id", json!("someone-else")),
        ("world", json!({})),
        ("cash_paisa", json!(999_999_999)),
        ("origin", json!({"employment_id": "president"})),
    ] {
        let mut payload: Value = serde_json::from_str(REQUEST).unwrap();
        payload[field] = value;
        assert!(serde_json::from_value::<LiveCharacterRequest>(payload).is_err());
    }
}

#[test]
fn live_cli_saves_an_engine_world_only_when_the_command_succeeds() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("society-creator-{}-{stamp}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("input.json");
    let output = dir.join("output.json");
    let world = generator::generate(SimConfig::new(42, 200));
    persistence::save(&world, &input).unwrap();
    let run = |payload: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_society-character-creation"))
            .arg("create")
            .arg(&input)
            .arg(&output)
            .arg("player-1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(payload.as_bytes())
            .unwrap();
        let done = child.wait_with_output().unwrap();
        assert!(done.status.success());
        serde_json::from_slice::<Value>(&done.stdout).unwrap()
    };
    let result = run(&REQUEST.replace("\"age_years\": 24", "\"age_years\": 71"));
    assert_eq!(result["status"], "engine_rejected");
    assert!(!output.exists());

    let result = run(REQUEST);
    assert_eq!(result["status"], "created");
    let created: CreatedCharacter = serde_json::from_value(result["data"].clone()).unwrap();
    let restored = persistence::load(&output).unwrap();
    assert_eq!(
        views::household(&restored, created.household.id)
            .unwrap()
            .cash,
        created.household.cash
    );
    assert_eq!(
        persistence::state_hash(&persistence::load(&input).unwrap()),
        persistence::state_hash(&world)
    );
    fs::remove_dir_all(dir).unwrap();
}
