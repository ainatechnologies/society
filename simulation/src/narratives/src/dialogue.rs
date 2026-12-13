use std::collections::BTreeMap;

use rand_chacha::ChaCha8Rng;
use rand_core::RngCore;
use serde::Deserialize;

use crate::{memory::SourceKind, Cast, CitizenId, Narrative, Relationship, Stage, Tick};

#[derive(Clone, Copy, Debug)]
pub struct DialogueContext<'a> {
    pub speaker: CitizenId,
    pub listener: CitizenId,
    pub location: &'a str,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Character {
    name: String,
    role: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Content {
    cast: BTreeMap<String, Character>,
    lines: Vec<DialogueLine>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DialogueLine {
    id: String,
    text: String,
    speaker: Option<String>,
    role: Option<String>,
    location: String,
    period: Option<Period>,
    stage: Option<Stage>,
    collected_menus: Option<bool>,
    relationship: Option<RelationshipGate>,
    knowledge: Option<KnowledgeGate>,
    #[serde(default)]
    priority: i16,
}

impl DialogueLine {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub(crate) fn disclosure(&self) -> Option<&str> {
        let gate = self.knowledge.as_ref()?;
        (self.stage.is_some() && gate.tell_player && gate.source != SourceKind::Rumour)
            .then_some(gate.fact.as_str())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Period {
    Morning,
    Afternoon,
    Evening,
}

impl Period {
    fn at(tick: Tick) -> Self {
        match tick.0 % 24 {
            0..12 => Self::Morning,
            12..18 => Self::Afternoon,
            _ => Self::Evening,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RelationshipGate {
    min_warmth: Option<i16>,
    min_trust: Option<i16>,
    min_professional_respect: Option<i16>,
}

impl RelationshipGate {
    fn matches(&self, tie: Relationship) -> bool {
        self.min_warmth.map_or(true, |value| tie.warmth >= value)
            && self.min_trust.map_or(true, |value| tie.trust >= value)
            && self
                .min_professional_respect
                .map_or(true, |value| tie.professional_respect >= value)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct KnowledgeGate {
    fact: String,
    source: SourceKind,
    #[serde(default)]
    tell_player: bool,
}

impl Content {
    pub fn first_day() -> Result<Self, serde_json::Error> {
        Self::from_json(include_str!("../data/first_day.json"))
    }

    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    pub fn speaker_name(&self, cast: Cast, speaker: CitizenId) -> Option<&str> {
        self.cast
            .get(cast.key(speaker)?)
            .map(|character| character.name.as_str())
    }

    pub(crate) fn candidates(
        &self,
        state: &Narrative,
        context: DialogueContext<'_>,
    ) -> Vec<&DialogueLine> {
        let Some(speaker) = state.cast.key(context.speaker) else {
            return Vec::new();
        };
        let Some(character) = self.cast.get(speaker) else {
            return Vec::new();
        };
        let tie = state.relationship(context.speaker, context.listener);
        let period = Period::at(state.tick);
        let mut lines: Vec<_> = self
            .lines
            .iter()
            .filter(|line| {
                (line.speaker.is_some() || line.role.is_some())
                    && line.speaker.as_ref().map_or(true, |key| key == speaker)
                    && line
                        .role
                        .as_ref()
                        .map_or(true, |role| *role == character.role)
                    && line.location == context.location
                    && line.period.map_or(true, |required| required == period)
                    && line.stage.map_or(true, |stage| {
                        context.listener == state.player && stage == state.stage
                    })
                    && line.collected_menus.map_or(true, |collected| {
                        context.listener == state.player && collected == state.collected_menus
                    })
                    && line
                        .relationship
                        .as_ref()
                        .map_or(true, |gate| gate.matches(tie))
                    && line.knowledge.as_ref().map_or(true, |gate| {
                        state.memory.can_reference(
                            context.speaker,
                            context.listener,
                            &gate.fact,
                            gate.source,
                            line.disclosure().is_some(),
                        )
                    })
            })
            .collect();
        if let Some(priority) = lines.iter().map(|line| line.priority).max() {
            lines.retain(|line| line.priority == priority);
        }
        lines
    }
}

pub trait DialogueSelector {
    fn select(&self, rng: &mut ChaCha8Rng, eligible: &[&DialogueLine]) -> Option<usize>;
}

pub struct SeededSelector;

impl DialogueSelector for SeededSelector {
    fn select(&self, rng: &mut ChaCha8Rng, eligible: &[&DialogueLine]) -> Option<usize> {
        match eligible.len() {
            0 => None,
            1 => Some(0),
            len => Some((rng.next_u64() % len as u64) as usize),
        }
    }
}
