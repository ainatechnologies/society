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
    let words: Vec<_> = tokens(&lowercase).collect();
    let (mut cues, origin) = (Vec::new(), &mut draft.origin);
    let has = |phrase: &[&str]| words.windows(phrase.len()).any(|window| window == phrase);
    let sentences =
        || paragraphs(&lowercase).flat_map(|paragraph| paragraph.split(['.', '!', '?', ';']));
    let clauses = || sentences().flat_map(|sentence| sentence.split(','));
    let mut ages = sentences().flat_map(|sentence| {
        let subjectless = !tokens(sentence).any(third_person_reference);
        sentence
            .split(',')
            .enumerate()
            .flat_map(move |(index, clause)| character_ages(clause, subjectless && index == 0))
    });
    if let Some(age) = ages
        .next()
        .filter(|first| ages.all(|age| age == *first))
        .and_then(|age| age.parse::<u8>().ok())
        .filter(|age| ADULT_AGES.contains(age))
    {
        draft.identity.age = age;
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
    let goal_clauses: Vec<Vec<_>> = clauses().map(|clause| tokens(clause).collect()).collect();
    let wants = |goal: &[&str]| {
        goal_clauses.iter().any(|words| {
            words
                .split(|word| matches!(*word, "and" | "but" | "however" | "yet"))
                .any(|clause| affirmative_goal(clause, goal))
        })
    };
    let wants_business = ["start", "found", "establish"].iter().any(|verb| {
        wants(&[verb, "a", "company"])
            || wants(&[verb, "a", "technology", "company"])
            || wants(&[verb, "a", "business"])
    });
    if wants_business && append_choice(&mut origin.ambitions, Ambition::StartBusiness, 3) {
        cues.push(NarrativeCue::StartBusiness);
    }
    if wants(&["move", "to", "the", "city"])
        && append_choice(&mut origin.ambitions, Ambition::MoveToCity, 3)
    {
        cues.push(NarrativeCue::MoveToCity);
    }
    Ok(OriginSuggestion {
        draft,
        recognized_cues: cues,
    })
}

fn tokens(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

fn paragraphs(mut text: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        if text.is_empty() {
            return None;
        }
        let mut offset = 0;
        for line in text.split_inclusive('\n') {
            let start = offset;
            offset += line.len();
            if line.ends_with('\n') && line.trim().is_empty() {
                let paragraph = &text[..start];
                text = &text[offset..];
                return Some(paragraph);
            }
        }
        Some(std::mem::take(&mut text))
    })
}

fn third_person_reference(word: &str) -> bool {
    matches!(
        word,
        "he" | "she"
            | "they"
            | "his"
            | "her"
            | "their"
            | "brother"
            | "sister"
            | "sibling"
            | "mother"
            | "father"
            | "parent"
            | "daughter"
            | "son"
            | "aunt"
            | "uncle"
            | "cousin"
            | "husband"
            | "wife"
            | "grandmother"
            | "grandfather"
    )
}

fn character_ages(clause: &str, subjectless: bool) -> impl Iterator<Item = &str> {
    let words: Vec<_> = tokens(clause).collect();
    (0..words.len()).filter_map(move |index| {
        let word = words[index];
        if !word.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let mut subject = words[..index]
            .iter()
            .rev()
            .copied()
            .skip_while(|word| matches!(*word, "currently" | "now" | "already"));
        let first_person = matches!(
            (subject.next(), subject.next()),
            (Some("am" | "m"), Some("i"))
        );
        let suffix = &words[index + 1..];
        let explicit_age =
            suffix.starts_with(&["years", "old"]) && (first_person || (subjectless && index == 0));
        let ends_age_clause =
            suffix.is_empty() || matches!(suffix, ["and" | "but" | "yet" | "so" | "or", _, ..]);
        (explicit_age || (first_person && ends_age_clause)).then_some(word)
    })
}

fn affirmative_goal(clause: &[&str], goal: &[&str]) -> bool {
    clause
        .windows(goal.len() + 2)
        .enumerate()
        .any(|(index, window)| {
            window.starts_with(&["want", "to"])
                && &window[2..] == goal
                && !clause[..index]
                    .iter()
                    .any(|word| matches!(*word, "not" | "never"))
                && !clause[..index]
                    .windows(2)
                    .any(|window| matches!(window, ["don" | "doesn" | "didn" | "wouldn", "t"]))
        })
}

fn append_choice<T: PartialEq>(choices: &mut Vec<T>, choice: T, max: usize) -> bool {
    if choices.len() >= max || choices.contains(&choice) {
        return false;
    }
    choices.push(choice);
    true
}
