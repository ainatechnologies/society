use crate::{
    Ambition, CharacterRequest, Childhood, CreationError, Education, Experience,
    FamilyCircumstances, FamilyRole, Interest, PlaceKind, WorldSnapshot, ADULT_AGES,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NarrativeCue {
    Age,
    RuralChildhood,
    VillageBirthplace,
    VillageHome,
    FamilyWorkshop,
    WorkshopExperience,
    Education,
    TechnologyInterest,
    StartBusiness,
    MoveToCity,
}

/// Suggestions are unvalidated player drafts. Unmatched claims are not
/// carried forward and the input prose is not retained.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OriginSuggestion {
    pub draft: CharacterRequest,
    pub recognized_cues: Vec<NarrativeCue>,
}

pub fn suggest_origin(
    description: &str,
    mut draft: CharacterRequest,
    world: &WorldSnapshot,
) -> Result<OriginSuggestion, CreationError> {
    if description.trim().is_empty() || description.len() > 4096 {
        return Err(CreationError::InvalidDescription);
    }
    let lowercase = description.to_ascii_lowercase();
    let words: Vec<_> = lowercase
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let (mut cues, origin) = (Vec::new(), &mut draft.origin);
    let has = |phrase: &[&str]| words.windows(phrase.len()).any(|window| window == phrase);
    let mut ages = words.windows(3).filter_map(|window| {
        (window[1..] == ["years", "old"] && window[0].bytes().all(|b| b.is_ascii_digit()))
            .then_some(window[0])
    });
    if let (Some(age), None) = (ages.next(), ages.next()) {
        draft.identity.age = age
            .parse::<u8>()
            .ok()
            .filter(|age| ADULT_AGES.contains(age))
            .ok_or(CreationError::AgeOutOfRange)?;
        cues.push(NarrativeCue::Age);
    }

    if has(&["grew", "up", "in", "a", "village"])
        || has(&["grew", "up", "in", "a", "small", "village"])
    {
        origin.childhood = Childhood::Rural;
        cues.push(NarrativeCue::RuralChildhood);
        let mut villages = world
            .places
            .iter()
            .filter(|place| place.kind == PlaceKind::Village);
        if let (Some(village), None) = (villages.next(), villages.next()) {
            origin.birthplace_id.clone_from(&village.id);
            cues.push(NarrativeCue::VillageBirthplace);
            let mut homes = world
                .homes
                .iter()
                .filter(|home| home.place_id == village.id && home.available);
            if let (Some(home), None) = (homes.next(), homes.next()) {
                origin.home_id.clone_from(&home.id);
                cues.push(NarrativeCue::VillageHome);
            }
        }
    }

    let father_workshop = has(&["my", "father", "owns", "a", "workshop"])
        || has(&["my", "father", "owns", "a", "small", "workshop"]);
    let family_workshop = has(&["my", "family", "runs", "a", "workshop"]);
    if father_workshop {
        append_choice(&mut origin.family, FamilyRole::Father, 6);
    } else if family_workshop
        && !origin
            .family
            .iter()
            .any(|role| *role != FamilyRole::Sibling)
    {
        append_choice(&mut origin.family, FamilyRole::Parent, 6);
    }
    if (father_workshop && origin.family.contains(&FamilyRole::Father))
        || (family_workshop
            && origin
                .family
                .iter()
                .any(|role| *role != FamilyRole::Sibling))
    {
        origin.family_circumstances = FamilyCircumstances::WorkshopFamily;
        cues.push(NarrativeCue::FamilyWorkshop);
    }
    if has(&["helped", "at", "the", "workshop"])
        && append_choice(&mut origin.experiences, Experience::HelpedAtWorkshop, 3)
    {
        cues.push(NarrativeCue::WorkshopExperience);
    }
    if has(&["finished", "university"]) || has(&["graduated", "from", "university"]) {
        origin.education = Education::University;
        cues.push(NarrativeCue::Education);
    }
    if has(&["technology", "company"])
        && append_choice(&mut origin.interests, Interest::Technology, 3)
    {
        cues.push(NarrativeCue::TechnologyInterest);
    }
    let wants_business = ["start", "found", "establish"].iter().any(|verb| {
        has(&["want", "to", verb, "a", "company"])
            || has(&["want", "to", verb, "a", "technology", "company"])
            || has(&["want", "to", verb, "a", "business"])
    });
    if wants_business && append_choice(&mut origin.ambitions, Ambition::StartBusiness, 3) {
        cues.push(NarrativeCue::StartBusiness);
    }
    if has(&["want", "to", "move", "to", "the", "city"])
        && append_choice(&mut origin.ambitions, Ambition::MoveToCity, 3)
    {
        cues.push(NarrativeCue::MoveToCity);
    }
    Ok(OriginSuggestion {
        draft,
        recognized_cues: cues,
    })
}

fn append_choice<T: PartialEq>(choices: &mut Vec<T>, choice: T, max: usize) -> bool {
    if choices.len() >= max || choices.contains(&choice) {
        return false;
    }
    choices.push(choice);
    true
}
