use serde::{Deserialize, Serialize};
pub use society_sim::citizens::{Ambition as EngineAmbition, Sex};
use society_sim::commands::{self, Command, CommandError, Issuer, Outcome};
use society_sim::views::{self, CitizenView, HouseholdView};
use society_sim::World;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LiveCharacterRequest {
    pub given_name: String,
    pub family_name: String,
    pub sex: Sex,
    pub age_years: u32,
    pub ambition: EngineAmbition,
}

#[derive(Serialize, Deserialize)]
pub struct CreatedCharacter {
    pub citizen: CitizenView,
    pub household: HouseholdView,
}

/// Apply engine contract v1 on a world owned by the caller. The host must supply
/// the authenticated player ID and enforce registration/binding before publishing
/// the updated world. The request never controls the issuer or starter allocation.
pub fn create_live_character(
    world: &mut World,
    authenticated_player_id: &str,
    request: LiveCharacterRequest,
) -> Result<CreatedCharacter, CommandError> {
    let issuer = Issuer::Player {
        player_id: authenticated_player_id.into(),
    };
    let command = Command::CreateCharacter {
        player_id: authenticated_player_id.into(),
        given_name: request.given_name,
        family_name: request.family_name,
        sex: request.sex,
        age_years: request.age_years,
        ambition: request.ambition,
    };
    let Outcome::CharacterCreated { citizen, household } =
        commands::apply(world, &issuer, command)?
    else {
        unreachable!("CreateCharacter returns CharacterCreated on success");
    };
    Ok(CreatedCharacter {
        citizen: views::citizen(world, citizen, false).expect("created citizen has a view"),
        household: views::household(world, household).expect("created household has a view"),
    })
}
