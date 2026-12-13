mod dialogue;
mod memory;

use std::collections::BTreeMap;

use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

pub use dialogue::{Content, DialogueContext, DialogueLine, DialogueSelector, SeededSelector};
pub use memory::{Source, Visibility};

const PICKUP_DEADLINE: u64 = 14;
const CAFE_OWNER: &str = "leila";
const CAFE: &str = "sun_cafe";
const PRINTER: &str = "navid";
const PRINT_SHOP: &str = "commercial_print_shop";

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub struct Relationship {
    pub warmth: i16,
    pub trust: i16,
    pub professional_respect: i16,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Offered,
    Promised,
    Delivered,
    Declined,
    Reassigned,
    Missed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    PromisePickup,
    CollectMenus,
    DeliverMenus,
    DeclinePickup,
}

#[derive(Clone, Copy, Debug, Deserialize, Ord, PartialOrd, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct CitizenId(pub u32);

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Tick(pub u64);

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Cast {
    pub family: CitizenId,
    pub neighbour: CitizenId,
    pub cafe_owner: CitizenId,
    pub printer: CitizenId,
}

impl Cast {
    fn key(self, citizen: CitizenId) -> Option<&'static str> {
        [
            (self.family, "mina"),
            (self.neighbour, "farid"),
            (self.cafe_owner, CAFE_OWNER),
            (self.printer, PRINTER),
        ]
        .into_iter()
        .find_map(|(id, key)| (id == citizen).then_some(key))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NarrativeEvent {
    AdvanceTo(Tick),
    SetRelationship {
        speaker: CitizenId,
        listener: CitizenId,
        relationship: Relationship,
    },
    RecordFact {
        fact: String,
        visibility: Visibility,
    },
    LearnFact {
        citizen: CitizenId,
        fact: String,
        source: Source,
    },
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Narrative {
    player: CitizenId,
    cast: Cast,
    tick: Tick,
    pickup_deadline: u64,
    stage: Stage,
    collected_menus: bool,
    relationships: BTreeMap<CitizenId, BTreeMap<CitizenId, Relationship>>,
    memory: memory::Memory,
}

impl Narrative {
    pub fn first_day(player: CitizenId, cast: Cast, tick: Tick) -> Self {
        let mut state = Self {
            player,
            cast,
            tick,
            pickup_deadline: (tick.0 - tick.0 % 24).saturating_add(PICKUP_DEADLINE),
            stage: Stage::Offered,
            collected_menus: false,
            relationships: BTreeMap::new(),
            memory: memory::Memory::default(),
        };
        state.apply(NarrativeEvent::AdvanceTo(tick));
        state
    }

    pub fn tick(&self) -> Tick {
        self.tick
    }

    pub fn player(&self) -> CitizenId {
        self.player
    }

    pub fn cast(&self) -> Cast {
        self.cast
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }

    pub fn relationship(&self, speaker: CitizenId, listener: CitizenId) -> Relationship {
        self.relationships
            .get(&speaker)
            .and_then(|ties| ties.get(&listener))
            .copied()
            .unwrap_or_default()
    }

    pub fn knowledge(&self, citizen: CitizenId, fact: &str) -> Option<&Source> {
        self.memory.source(citizen, fact)
    }

    pub fn apply(&mut self, event: NarrativeEvent) -> bool {
        match event {
            NarrativeEvent::AdvanceTo(tick) if tick.0 >= self.tick.0 => {
                self.tick = tick;
                if tick.0 >= self.pickup_deadline {
                    match self.stage {
                        Stage::Offered => {
                            self.resolve(Stage::Reassigned, "first_day.menus_reassigned", 0, 0)
                        }
                        Stage::Promised => {
                            self.resolve(Stage::Missed, "first_day.menus_missed", -2, -1)
                        }
                        _ => {}
                    }
                }
                true
            }
            NarrativeEvent::AdvanceTo(_) => false,
            NarrativeEvent::SetRelationship {
                speaker,
                listener,
                relationship,
            } => {
                self.relationships
                    .entry(speaker)
                    .or_default()
                    .insert(listener, relationship);
                true
            }
            NarrativeEvent::RecordFact { fact, visibility } => {
                !fact.starts_with("first_day.") && self.memory.record(fact, visibility)
            }
            NarrativeEvent::LearnFact {
                citizen,
                fact,
                source,
            } => self.memory.learn(citizen, &fact, source),
        }
    }

    pub fn choices(&self, context: DialogueContext<'_>) -> &'static [Choice] {
        if context.listener != self.player {
            return &[];
        }
        match (self.stage, self.cast.key(context.speaker), context.location) {
            (Stage::Offered, Some(CAFE_OWNER), CAFE) => {
                &[Choice::PromisePickup, Choice::DeclinePickup]
            }
            (Stage::Promised, Some(PRINTER), PRINT_SHOP) if !self.collected_menus => {
                &[Choice::CollectMenus]
            }
            (Stage::Promised, Some(CAFE_OWNER), CAFE) if self.collected_menus => {
                &[Choice::DeliverMenus]
            }
            _ => &[],
        }
    }

    pub fn choose(&mut self, context: DialogueContext<'_>, choice: Choice) -> bool {
        if !self.choices(context).contains(&choice) {
            return false;
        }
        match choice {
            Choice::PromisePickup => self.stage = Stage::Promised,
            Choice::CollectMenus => self.collected_menus = true,
            Choice::DeliverMenus => {
                self.resolve(Stage::Delivered, "first_day.menus_delivered", 2, 1)
            }
            Choice::DeclinePickup => {
                self.resolve(Stage::Declined, "first_day.menus_declined", 1, 0)
            }
        }
        true
    }

    fn resolve(&mut self, stage: Stage, fact: &str, trust: i16, professional_respect: i16) {
        self.stage = stage;
        let tie = self
            .relationships
            .entry(self.cast.cafe_owner)
            .or_default()
            .entry(self.player)
            .or_default();
        tie.trust = tie.trust.saturating_add(trust);
        tie.professional_respect = tie
            .professional_respect
            .saturating_add(professional_respect);
        self.memory.record(fact.into(), Visibility::Participants);
        self.memory
            .learn(self.cast.cafe_owner, fact, Source::Experienced);
        // The player personally knows whether they delivered or declined. Offline outcomes
        // remain Leila's knowledge until she tells the player.
        if matches!(stage, Stage::Delivered | Stage::Declined) {
            self.memory.learn(self.player, fact, Source::Experienced);
        }
    }

    pub fn dialogue<'a>(
        &mut self,
        content: &'a Content,
        context: DialogueContext<'_>,
        rng: &mut ChaCha8Rng,
    ) -> Option<&'a DialogueLine> {
        self.dialogue_with(content, context, &SeededSelector, rng)
    }

    pub fn dialogue_with<'a>(
        &mut self,
        content: &'a Content,
        context: DialogueContext<'_>,
        selector: &dyn DialogueSelector,
        rng: &mut ChaCha8Rng,
    ) -> Option<&'a DialogueLine> {
        let candidates = content.candidates(self, context);
        let line = selector
            .select(rng, &candidates)
            .and_then(|index| candidates.get(index).copied())?;
        if let Some(fact) = line.disclosure() {
            self.memory
                .learn(context.listener, fact, Source::ToldBy(context.speaker));
        }
        Some(line)
    }
}
