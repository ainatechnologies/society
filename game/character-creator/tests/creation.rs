use serde_json::{json, Value};
use society_character_creation::*;
use std::{
    io::Write,
    process::{Command, Stdio},
};

const INPUT: &str = include_str!("fixtures/preview.json");
const ORIGIN: &str = "I grew up in a small village outside the capital. My father owns a small \
    workshop. I am 21 years old, have recently finished university and want to establish a \
    technology company. My family expects me to take over the workshop, but I want to move to the city.";

fn fixture() -> (CharacterRequest, WorldSnapshot) {
    let value: Value = serde_json::from_str(INPUT).unwrap();
    (
        serde_json::from_value(value["draft"].clone()).unwrap(),
        serde_json::from_value(value["world"].clone()).unwrap(),
    )
}

#[test]
fn structured_birthplace_housing_and_employment_use_the_world() {
    let (mut draft, mut world) = fixture();
    draft.origin.employment_id = Some("help-desk".into());
    let plan = create_character(draft.clone(), &world).unwrap();
    assert_eq!(plan.world_revision, "demo-1");
    assert_eq!(plan.character, draft);
    assert_eq!(plan.home.id, "city-room");
    assert_eq!(plan.employment.unwrap().id, "help-desk");
    assert_eq!(plan.employment_opportunity_ids, ["repair-assistant"]);
    assert_eq!(plan.obligations, [Obligation::Rent]);
    assert_eq!(
        plan.new_connections,
        [NewConnection::Social {
            role: SocialRole::Friend
        }]
    );

    world.jobs[1].available = false;
    assert_eq!(
        create_character(draft.clone(), &world),
        Err(CreationError::EmploymentUnavailable)
    );
    world.jobs[1].available = true;
    world.jobs[1].required_skill.as_mut().unwrap().rank = 2;
    assert_eq!(
        create_character(draft.clone(), &world),
        Err(CreationError::EmploymentUnavailable)
    );
    world.homes[0].available = false;
    assert_eq!(
        create_character(draft.clone(), &world),
        Err(CreationError::HomeUnavailable)
    );
    draft.origin.birthplace_id = "missing".into();
    assert_eq!(
        create_character(draft, &world),
        Err(CreationError::UnknownBirthplace)
    );
}

#[test]
fn identity_has_fictional_name_adult_age_height_and_cosmetic_limits() {
    let (mut draft, world) = fixture();
    draft.identity.given_name = "  ".into();
    assert_eq!(
        create_character(draft.clone(), &world),
        Err(CreationError::InvalidName)
    );
    draft.identity.given_name = "Samin".into();
    draft.identity.age = 17;
    assert_eq!(
        create_character(draft.clone(), &world),
        Err(CreationError::AgeOutOfRange)
    );
    draft.identity.age = 18;
    draft.identity.height_cm = 211;
    assert_eq!(
        create_character(draft.clone(), &world),
        Err(CreationError::HeightOutOfRange)
    );
    draft.identity.height_cm = 210;
    draft.identity.hair = "../external".into();
    assert_eq!(
        create_character(draft, &world),
        Err(CreationError::InvalidCosmetic {
            field: "hair".into()
        })
    );
}

#[test]
fn allocations_trade_cash_and_debt_against_education_skills_and_items() {
    let (mut draft, world) = fixture();
    draft.origin.education = Education::University;
    draft.origin.skills.insert(Skill::Technology, 3);
    let working = create_character(draft.clone(), &world).unwrap();
    assert_eq!(
        working.finances,
        StartingFinances {
            cash_paisa: 24_000,
            starter_loan_paisa: 0,
            new_starter_assets: vec![StarterAsset::Bicycle],
        }
    );
    draft.origin.economic_background = EconomicBackground::MiddleIncome;
    assert_eq!(
        create_character(draft.clone(), &world),
        Err(CreationError::BudgetExceeded {
            spent: 50,
            budget: 40,
        })
    );
    draft.origin.skills.insert(Skill::Technology, 4);
    assert_eq!(
        create_character(draft.clone(), &world),
        Err(CreationError::InvalidSkillRank {
            skill: Skill::Technology,
        })
    );
    draft.origin.economic_background = EconomicBackground::BorrowedStart;
    draft.origin.skills.insert(Skill::Technology, 2);
    let borrowed = create_character(draft.clone(), &world).unwrap();
    assert_eq!(borrowed.finances.cash_paisa, 60_000);
    assert_eq!(borrowed.finances.starter_loan_paisa, 30_000);
    assert!(borrowed.obligations.contains(&Obligation::RepayStarterLoan));
    draft.origin.starter_assets.push(StarterAsset::Bicycle);
    assert_eq!(
        create_character(draft, &world),
        Err(CreationError::InvalidChoices {
            field: "starter_assets".into(),
        })
    );
}

#[test]
fn creation_does_not_accept_wealth_ownership_office_or_existing_relationship_claims() {
    for claim in [
        json!({"cash_paisa": 9_999_999_999_u64}),
        json!({"starter_loan_paisa": -100}),
        json!({"asset_ids": ["estate"]}),
        json!({"office": "president"}),
        json!({"relationships": [{"citizen_id": 2, "role": "friend"}]}),
    ] {
        let mut request: Value = serde_json::from_str(INPUT).unwrap();
        request["draft"]["origin"]
            .as_object_mut()
            .unwrap()
            .extend(claim.as_object().unwrap().clone());
        assert!(serde_json::from_value::<CharacterRequest>(request["draft"].clone()).is_err());
    }
    let (draft, world) = fixture();
    let claims = suggest_origin(
        "I own the capital's bank, have a billion sikka, and am president.",
        draft.clone(),
        &world,
    )
    .unwrap();
    assert_eq!(claims.draft, draft);
    assert!(claims.recognized_cues.is_empty());
}

#[test]
fn narrative_example_produces_a_reviewable_deterministic_origin() {
    let (draft, world) = fixture();
    let suggestion = suggest_origin(ORIGIN, draft, &world).unwrap();
    assert_eq!(suggestion.draft.identity.age, 21);
    assert_eq!(suggestion.draft.origin.birthplace_id, "ruvash");
    assert_eq!(suggestion.draft.origin.interests, [Interest::Technology]);
    assert!(suggestion
        .recognized_cues
        .contains(&NarrativeCue::FamilyWorkshop));
    let plan = create_character(suggestion.draft, &world).unwrap();
    assert_eq!(plan.home.id, "village-room");
    assert_eq!(plan.qualification, Education::University);
    assert_eq!(
        plan.new_connections,
        [
            NewConnection::Family {
                role: FamilyRole::Father,
                workshop_trade: true
            },
            NewConnection::Social {
                role: SocialRole::Friend
            },
        ]
    );
    assert_eq!(plan.conflicts, [Conflict::WorkshopDutyVersusAmbition]);
    assert_eq!(
        plan.obligations,
        [Obligation::SharedHousehold, Obligation::HelpFamilyWorkshop]
    );
    assert!(plan.memories.contains(&Memory::FamilyWorkshop));
    assert!(plan.story_hooks.contains(&StoryHook::StartBusiness));
    assert!(plan.story_hooks.contains(&StoryHook::MoveToCity));
    assert_eq!(
        plan.employment_opportunity_ids,
        ["help-desk", "repair-assistant"]
    );
    assert_eq!(
        serde_json::from_value::<CharacterPlan>(serde_json::to_value(&plan).unwrap()).unwrap(),
        plan
    );
    assert_eq!(create_character(plan.character.clone(), &world), Ok(plan));
}

#[test]
fn narrative_ambiguity_and_invalid_drafts_do_not_override_world_or_allocation() {
    let (mut draft, mut world) = fixture();
    world.places.push(Place {
        id: "laruv".into(),
        name: "Laruv".into(),
        kind: PlaceKind::Village,
    });
    draft.origin.economic_background = EconomicBackground::MiddleIncome;
    draft.origin.starter_assets = vec![StarterAsset::Laptop];
    let suggestion = suggest_origin(ORIGIN, draft.clone(), &world).unwrap();
    assert_eq!(
        suggestion.draft.origin.birthplace_id,
        draft.origin.birthplace_id
    );
    assert_eq!(suggestion.draft.origin.home_id, draft.origin.home_id);
    assert_eq!(
        create_character(suggestion.draft, &world),
        Err(CreationError::BudgetExceeded {
            spent: 50,
            budget: 40,
        })
    );
    let underage = suggest_origin("I am 16 years old", draft.clone(), &world).unwrap();
    assert_eq!(underage.draft.identity.age, draft.identity.age);
    assert!(!underage.recognized_cues.contains(&NarrativeCue::Age));
    draft.origin.family_circumstances = FamilyCircumstances::WorkshopFamily;
    assert_eq!(
        create_character(draft, &world),
        Err(CreationError::WorkshopNeedsParent)
    );
}

#[test]
fn narrative_ages_only_describe_the_player_character() {
    let (draft, world) = fixture();
    for description in ["My mother is 52 years old.", "My sibling is 14 years old."] {
        let suggestion = suggest_origin(description, draft.clone(), &world).unwrap();
        assert_eq!(suggestion.draft.identity.age, draft.identity.age);
        assert!(!suggestion.recognized_cues.contains(&NarrativeCue::Age));
    }
    for (description, age) in [
        ("My mother is 52 years old, and I am 21 years old.", 21),
        ("I am 25, and my mother is 52 years old.", 25),
        ("I’m 26.", 26),
        ("27 years old. My mother is 52 years old.", 27),
    ] {
        let suggestion = suggest_origin(description, draft.clone(), &world).unwrap();
        assert_eq!(suggestion.draft.identity.age, age);
        assert!(suggestion.recognized_cues.contains(&NarrativeCue::Age));
    }
}

#[test]
fn narrative_does_not_assign_another_subjects_bare_age() {
    let (draft, world) = fixture();
    for description in [
        "My sister, 28 years old, runs a workshop.",
        "28 years old, she runs a workshop.",
    ] {
        let suggestion = suggest_origin(description, draft.clone(), &world).unwrap();
        assert_eq!(
            suggestion.draft.identity.age, draft.identity.age,
            "{description}"
        );
        assert!(!suggestion.recognized_cues.contains(&NarrativeCue::Age));
    }
}

#[test]
fn narrative_ignores_numbers_with_non_age_units() {
    let (draft, world) = fixture();
    for description in [
        "I am 5 feet tall and want to start a business.",
        "I am 21 centimetres taller and want to start a business.",
    ] {
        let suggestion = suggest_origin(description, draft.clone(), &world).unwrap();
        assert_eq!(suggestion.draft.identity.age, draft.identity.age);
        assert!(!suggestion.recognized_cues.contains(&NarrativeCue::Age));
        assert_eq!(suggestion.draft.origin.ambitions, [Ambition::StartBusiness]);
    }
}

#[test]
fn narrative_accepts_temporal_modifiers_in_an_age_statement() {
    let (draft, world) = fixture();
    for (description, age) in [
        ("I am currently 21 years old.", 21),
        ("I'm now 26 years old.", 26),
        ("My sibling is currently 16 years old, and I am now 30.", 30),
    ] {
        let suggestion = suggest_origin(description, draft.clone(), &world).unwrap();
        assert_eq!(suggestion.draft.identity.age, age);
        assert!(suggestion.recognized_cues.contains(&NarrativeCue::Age));
    }
}

#[test]
fn narrative_reads_first_person_age_before_a_trailing_clause() {
    let (draft, world) = fixture();
    for (description, age) in [
        ("I'm 25 and want to start a business.", 25),
        ("I am 26 but my sister is 22 years old.", 26),
    ] {
        let suggestion = suggest_origin(description, draft.clone(), &world).unwrap();
        assert_eq!(suggestion.draft.identity.age, age, "{description}");
        assert!(suggestion.recognized_cues.contains(&NarrativeCue::Age));
    }
}

#[test]
fn narrative_only_adds_affirmative_ambitions() {
    let (draft, world) = fixture();
    for description in [
        "I don't want to move to the city.",
        "I don’t want to establish a technology company.",
        "I do not actually want to start a business.",
        "I never want to found a company.",
    ] {
        let suggestion = suggest_origin(description, draft.clone(), &world).unwrap();
        assert!(
            suggestion.draft.origin.ambitions.is_empty(),
            "{description}"
        );
        assert!(!suggestion
            .recognized_cues
            .contains(&NarrativeCue::StartBusiness));
        assert!(!suggestion
            .recognized_cues
            .contains(&NarrativeCue::MoveToCity));
    }
    let suggestion = suggest_origin(
        "I don't want to establish a company but I want to move to the city.",
        draft,
        &world,
    )
    .unwrap();
    assert_eq!(suggestion.draft.origin.ambitions, [Ambition::MoveToCity]);
}

#[test]
fn narrative_limits_negation_to_its_own_predicate() {
    let (draft, world) = fixture();
    for description in [
        "I have no work experience and want to start a business.",
        "I do not have work experience and I want to start a business.",
        "I don't want to move to the city and want to start a business.",
        "With no work experience I want to start a business.",
    ] {
        let suggestion = suggest_origin(description, draft.clone(), &world).unwrap();
        assert_eq!(
            suggestion.draft.origin.ambitions,
            [Ambition::StartBusiness],
            "{description}"
        );
    }
}

#[test]
fn narrative_ambitions_can_wrap_across_lines() {
    let (draft, world) = fixture();
    let description = "I want to\r\nstart a business, but I don't\nwant to move to the city.";
    let suggestion = suggest_origin(description, draft, &world).unwrap();
    assert_eq!(suggestion.draft.origin.ambitions, [Ambition::StartBusiness]);
}

#[test]
fn narrative_paragraph_breaks_end_negation_scope() {
    let (draft, world) = fixture();
    for description in [
        "I have never worked\n\nI want to start a business.",
        "I have never worked\r\n  \r\nI want to start a business.",
    ] {
        let suggestion = suggest_origin(description, draft.clone(), &world).unwrap();
        assert_eq!(suggestion.draft.origin.ambitions, [Ambition::StartBusiness]);
    }
}

#[test]
fn cli_exchanges_json_without_an_engine_or_renderer() {
    let run = |payload: &Value| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_society-character-creation"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(payload.to_string().as_bytes())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(result.status.success());
        serde_json::from_slice::<Value>(&result.stdout).unwrap()
    };
    let mut request: Value = serde_json::from_str(INPUT).unwrap();
    let preview = run(&request);
    assert_eq!(preview["status"], "plan");
    assert_eq!(preview["data"]["world_revision"], "demo-1");
    request["operation"] = json!("suggest");
    request["description"] = json!(ORIGIN);
    let suggestion = run(&request);
    assert_eq!(suggestion["status"], "suggestion");
    assert_eq!(suggestion["data"]["draft"]["identity"]["age"], 21);
    request["description"] = json!(" ");
    assert_eq!(
        run(&request),
        json!({"status":"rejected","data":{"code":"invalid_description"}})
    );
}
