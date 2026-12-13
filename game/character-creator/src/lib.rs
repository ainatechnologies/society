mod engine;
mod model;
mod narrative;

pub use engine::{
    create_live_character, CreatedCharacter, EngineAmbition, LiveCharacterRequest, Sex,
};
pub use model::*;
pub use narrative::{suggest_origin, NarrativeCue, OriginSuggestion};

use std::collections::BTreeSet;

pub const ADULT_AGES: std::ops::RangeInclusive<u8> = 18..=120;
pub const HEIGHTS_CM: std::ops::RangeInclusive<u16> = 140..=210;
pub const MAX_SKILL_RANK: u8 = 3;

/// Validate a player draft and compute its deterministic starting allocation.
/// This does not change the world. Engine contract v1 only accepts the fields
/// in its own `CreateCharacter` command.
pub fn create_character(
    character: CharacterRequest,
    world: &WorldSnapshot,
) -> Result<CharacterPlan, CreationError> {
    validate_identity(&character.identity)?;
    let origin = &character.origin;
    let workshop = origin.family_circumstances == FamilyCircumstances::WorkshopFamily;
    let workshop_parent = origin
        .family
        .iter()
        .position(|role| *role == FamilyRole::Father)
        .or_else(|| {
            origin
                .family
                .iter()
                .position(|role| *role != FamilyRole::Sibling)
        });
    if workshop && workshop_parent.is_none() {
        return Err(CreationError::WorkshopNeedsParent);
    }
    if origin.family.len() > 6 {
        return Err(invalid_choices("family"));
    }
    validate_choices(&origin.interests, 3, "interests")?;
    validate_choices(&origin.ambitions, 3, "ambitions")?;
    validate_choices(&origin.experiences, 3, "experiences")?;
    validate_choices(&origin.relationships, 3, "relationships")?;
    validate_choices(&origin.starter_assets, 2, "starter_assets")?;
    let finances = allocate_finances(origin)?;

    let known_place = |id: &str| world.places.iter().any(|place| place.id == id);
    if !known_place(&origin.birthplace_id) {
        return Err(CreationError::UnknownBirthplace);
    }
    let home = world
        .homes
        .iter()
        .find(|home| home.id == origin.home_id && home.available && known_place(&home.place_id))
        .ok_or(CreationError::HomeUnavailable)?
        .clone();
    let eligible_jobs = || {
        world.jobs.iter().filter(|job| {
            job.available
                && known_place(&job.place_id)
                && job.required_skill.as_ref().map_or(true, |requirement| {
                    origin.skills.get(&requirement.skill).copied().unwrap_or(0) >= requirement.rank
                })
        })
    };
    let employment = match &origin.employment_id {
        Some(id) => Some(
            eligible_jobs()
                .find(|job| job.id == *id)
                .ok_or(CreationError::EmploymentUnavailable)?
                .clone(),
        ),
        None => None,
    };
    let mut employment_opportunity_ids: Vec<_> = eligible_jobs()
        .filter(|job| Some(&job.id) != origin.employment_id.as_ref())
        .map(|job| job.id.clone())
        .collect();
    employment_opportunity_ids.sort();
    employment_opportunity_ids.dedup();

    let new_connections = origin
        .family
        .iter()
        .enumerate()
        .map(|(index, &role)| NewConnection::Family {
            role,
            workshop_trade: workshop && workshop_parent == Some(index),
        })
        .chain(
            origin
                .relationships
                .iter()
                .map(|&role| NewConnection::Social { role }),
        )
        .collect();
    let mut obligations = vec![match home.tenure {
        HomeTenure::Shared => Obligation::SharedHousehold,
        HomeTenure::Rental => Obligation::Rent,
    }];
    let mut conflicts = Vec::new();
    let mut story_hooks = Vec::new();
    let mut memories = vec![
        Memory::Childhood {
            environment: origin.childhood,
        },
        Memory::Qualification {
            education: origin.education,
        },
    ];
    if workshop {
        obligations.push(Obligation::HelpFamilyWorkshop);
        story_hooks.push(StoryHook::FamilyWorkshop);
        memories.push(Memory::FamilyWorkshop);
        if origin
            .ambitions
            .iter()
            .any(|ambition| matches!(ambition, Ambition::MoveToCity | Ambition::StartBusiness))
        {
            conflicts.push(Conflict::WorkshopDutyVersusAmbition);
        }
    }
    if finances.starter_loan_paisa > 0 {
        obligations.push(Obligation::RepayStarterLoan);
        story_hooks.push(StoryHook::RepayLoan);
    }
    if employment.is_none() && !employment_opportunity_ids.is_empty() {
        story_hooks.push(StoryHook::FindWork);
    }
    story_hooks.extend(origin.ambitions.iter().map(|ambition| match ambition {
        Ambition::MoveToCity => StoryHook::MoveToCity,
        Ambition::StartBusiness => StoryHook::StartBusiness,
        Ambition::MasterCraft => StoryHook::MasterCraft,
        Ambition::PublicService => StoryHook::PublicService,
        Ambition::SupportFamily => StoryHook::SupportFamily,
    }));
    memories.extend(
        origin
            .experiences
            .iter()
            .map(|&experience| Memory::Experience { experience }),
    );

    Ok(CharacterPlan {
        world_revision: world.revision.clone(),
        qualification: origin.education,
        character,
        home,
        finances,
        new_connections,
        employment,
        employment_opportunity_ids,
        obligations,
        conflicts,
        story_hooks,
        memories,
    })
}

fn validate_identity(identity: &PhysicalIdentity) -> Result<(), CreationError> {
    let valid_name = |name: &str| {
        !name.is_empty()
            && name.trim() == name
            && name.chars().count() <= 64
            && !name.chars().any(char::is_control)
    };
    if !valid_name(&identity.given_name) || !valid_name(&identity.family_name) {
        return Err(CreationError::InvalidName);
    }
    if !ADULT_AGES.contains(&identity.age) {
        return Err(CreationError::AgeOutOfRange);
    }
    if !HEIGHTS_CM.contains(&identity.height_cm) {
        return Err(CreationError::HeightOutOfRange);
    }
    if identity.clothing.is_empty() {
        return Err(invalid_choices("clothing"));
    }
    validate_choices(&identity.clothing, 6, "clothing")?;
    for (field, value) in [
        ("appearance", &identity.appearance),
        ("face", &identity.face),
        ("hair", &identity.hair),
        ("body_type", &identity.body_type),
        ("voice", &identity.voice),
        ("personal_style", &identity.personal_style),
    ]
    .into_iter()
    .chain(identity.clothing.iter().map(|value| ("clothing", value)))
    {
        if !valid_cosmetic(value) {
            return Err(CreationError::InvalidCosmetic {
                field: field.into(),
            });
        }
    }
    Ok(())
}

fn valid_cosmetic(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 48
        && value.as_bytes()[0].is_ascii_lowercase()
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
        })
}

fn allocate_finances(origin: &OriginSelection) -> Result<StartingFinances, CreationError> {
    let (cash_paisa, starter_loan_paisa, budget) = match origin.economic_background {
        EconomicBackground::WorkingClass => (24_000, 0, 50),
        EconomicBackground::MiddleIncome => (36_000, 0, 40),
        EconomicBackground::BorrowedStart => (60_000, 30_000, 45),
    };
    let mut spent = match origin.education {
        Education::Secondary => 0,
        Education::Vocational => 10,
        Education::University => 25,
    };
    for (&skill, &rank) in &origin.skills {
        if !(1..=MAX_SKILL_RANK).contains(&rank) {
            return Err(CreationError::InvalidSkillRank { skill });
        }
        spent += 5 * u16::from(rank);
    }
    for asset in &origin.starter_assets {
        spent += match asset {
            StarterAsset::Bicycle => 10,
            StarterAsset::Tools => 15,
            StarterAsset::Laptop => 20,
        };
    }
    if spent > budget {
        return Err(CreationError::BudgetExceeded { spent, budget });
    }
    Ok(StartingFinances {
        cash_paisa,
        starter_loan_paisa,
        new_starter_assets: origin.starter_assets.clone(),
    })
}

fn validate_choices<T: Ord>(values: &[T], limit: usize, field: &str) -> Result<(), CreationError> {
    if values.len() > limit || values.iter().collect::<BTreeSet<_>>().len() != values.len() {
        return Err(invalid_choices(field));
    }
    Ok(())
}

fn invalid_choices(field: &str) -> CreationError {
    CreationError::InvalidChoices {
        field: field.into(),
    }
}
