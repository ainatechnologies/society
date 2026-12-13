//! Engine-side setup and validated interactions for the authored First Day scenario.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use society_narratives::{Cast, Content, DialogueContext, Narrative, NarrativeEvent, Relationship};

use crate::citizens::{Activity, Controller, Location};
use crate::commands::{authorize, CommandError, Issuer};
use crate::economy::BusinessKind;
use crate::ids::{BusinessId, CitizenId};
use crate::narratives::events::{EventKind, Visibility};
use crate::narratives::memory::KnowledgeSource;
use crate::World;

pub use society_narratives::{Choice, Stage};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct FirstDayCast {
    pub family: CitizenId,
    pub neighbour: CitizenId,
    pub cafe_owner: CitizenId,
    pub printer: CitizenId,
    pub cafe: BusinessId,
    pub print_shop: BusinessId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conversation {
    pub line: Option<SpokenLine>,
    pub choices: Vec<Choice>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpokenLine {
    pub id: String,
    pub text: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct HeardNews {
    pub text: String,
    pub source: KnowledgeSource,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct FirstDay {
    cast: FirstDayCast,
    story: Narrative,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    heard_news: Option<HeardNews>,
}

impl FirstDay {
    pub(crate) fn valid_for(&self, world: &World, player: CitizenId) -> bool {
        self.cast.valid_for(world, player)
            && self.story.tick().0 == world.tick.0
            && self.story.player() == id(player)
            && self.story.cast() == self.cast.authored()
    }
}

impl FirstDayCast {
    fn authored(self) -> Cast {
        Cast {
            family: id(self.family),
            neighbour: id(self.neighbour),
            cafe_owner: id(self.cafe_owner),
            printer: id(self.printer),
        }
    }

    fn valid_for(self, world: &World, player: CitizenId) -> bool {
        let cast = [self.family, self.neighbour, self.cafe_owner, self.printer];
        cast.into_iter().collect::<BTreeSet<_>>().len() == cast.len()
            && !cast.contains(&player)
            && cast.into_iter().all(|c| {
                world
                    .citizens
                    .get(c.idx())
                    .is_some_and(|citizen| citizen.controller == Controller::Ai)
            })
            && world
                .citizens
                .get(player.idx())
                .is_some_and(|citizen| matches!(citizen.controller, Controller::Human { .. }))
            && world
                .businesses
                .get(self.cafe.idx())
                .is_some_and(|business| business.kind == BusinessKind::Cafe)
            && world
                .businesses
                .get(self.print_shop.idx())
                .is_some_and(|business| business.kind == BusinessKind::Workshop)
    }

    fn context(
        self,
        world: &World,
        player: CitizenId,
        target: CitizenId,
    ) -> Option<DialogueContext<'static>> {
        let listener = &world.citizens[player.idx()];
        let speaker = world.citizens.get(target.idx())?;
        if !speaker.is_resident()
            || listener.location != speaker.location
            || speaker.activity == Activity::Sleeping
        {
            return None;
        }
        let location = if target == self.family
            && speaker.location == Location::Home(listener.household)
        {
            "home"
        } else if target == self.neighbour && speaker.location == Location::Square {
            "residential_lane"
        } else if target == self.cafe_owner && at_open_business(world, speaker.location, self.cafe)
        {
            "sun_cafe"
        } else if target == self.printer
            && at_open_business(world, speaker.location, self.print_shop)
        {
            "commercial_print_shop"
        } else {
            return None;
        };
        Some(DialogueContext {
            speaker: id(target),
            listener: id(player),
            location,
        })
    }
}

fn at_open_business(world: &World, location: Location, business: BusinessId) -> bool {
    location == Location::Business(business) && world.businesses[business.idx()].is_operating()
}

fn id(citizen: CitizenId) -> society_narratives::CitizenId {
    society_narratives::CitizenId(citizen.0)
}

fn tick(world: &World) -> society_narratives::Tick {
    society_narratives::Tick(world.tick.0)
}

fn unavailable() -> CommandError {
    CommandError::Unavailable("First Day interaction is unavailable here".into())
}

fn interaction(
    world: &World,
    issuer: &Issuer,
    player: CitizenId,
    target: CitizenId,
) -> Result<DialogueContext<'static>, CommandError> {
    authorize(world, issuer, player)?;
    if !matches!(
        world.citizens[player.idx()].controller,
        Controller::Human { online: true, .. }
    ) {
        return Err(unavailable());
    }
    world
        .first_days
        .get(&player)
        .and_then(|day| day.cast.context(world, player, target))
        .ok_or_else(unavailable)
}

fn social_context(world: &World, speaker: CitizenId, listener: CitizenId) -> Relationship {
    world
        .social
        .get(speaker, listener)
        .map_or_else(Relationship::default, |bond| Relationship {
            warmth: (bond.affection * 10.0).round() as i16,
            trust: (bond.trust * 10.0).round() as i16,
            professional_respect: (bond.respect * 10.0).round() as i16,
        })
}

fn settlement_news(
    world: &World,
    speaker: CitizenId,
    listener: CitizenId,
) -> Option<(&'static str, KnowledgeSource)> {
    // Use a live citizen memory, not the omniscient chronicle, and never
    // confirm a non-public event to an uninformed listener.
    let subject = &world.citizens[speaker.idx()];
    let player = &world.citizens[listener.idx()];
    subject.memories.iter().rev().find_map(|memory| {
        let event = world.events.get(memory.event)?;
        if !matches!(event.kind, EventKind::BusinessClosed { .. })
            || !(event.visibility == Visibility::Public || player.memories.iter().any(|known| {
                known.event == memory.event && known.source != KnowledgeSource::Rumour
            }))
        {
            return None;
        }
        let text = match memory.source {
            KnowledgeSource::Witnessed => "I was there when one of the local businesses closed. It’ll be strange walking past it now.",
            KnowledgeSource::ToldBy(_) => "Someone who was there told me one of the local businesses closed.",
            KnowledgeSource::Rumour => "I heard one of the local businesses might have closed, but I haven’t checked.",
        };
        let source = match memory.source {
            KnowledgeSource::Witnessed => KnowledgeSource::ToldBy(speaker),
            KnowledgeSource::ToldBy(_) | KnowledgeSource::Rumour => KnowledgeSource::Rumour,
        };
        Some((text, source))
    })
}

impl World {
    /// Trusted scenario setup: bind this player's fictional cast and venues to
    /// existing world entities. Never take these bindings from a player request.
    pub fn start_first_day(
        &mut self,
        player: CitizenId,
        cast: FirstDayCast,
    ) -> Result<(), CommandError> {
        if self.first_days.contains_key(&player)
            || !cast.valid_for(self, player)
            || [cast.family, cast.neighbour, cast.cafe_owner, cast.printer]
                .into_iter()
                .any(|id| !self.citizen(id).is_resident())
            || self.businesses[cast.cafe.idx()].owner != Some(cast.cafe_owner)
            || self.businesses[cast.print_shop.idx()].owner != Some(cast.printer)
        {
            return Err(CommandError::InvalidArgument(
                "invalid or already bound First Day cast".into(),
            ));
        }
        let story = Narrative::first_day(id(player), cast.authored(), tick(self));
        self.first_days.insert(
            player,
            FirstDay {
                cast,
                story,
                heard_news: None,
            },
        );
        Ok(())
    }

    /// Server-side scenario state; not a client view.
    pub fn first_day_stage(&self, player: CitizenId) -> Option<Stage> {
        self.first_days.get(&player).map(|day| day.story.stage())
    }

    /// The last closure report heard in First Day. It carries no world event ID:
    /// normal citizen memories grant knowledge of an entire event.
    pub fn first_day_heard_news(
        &self,
        issuer: &Issuer,
        player: CitizenId,
    ) -> Result<Option<&HeardNews>, CommandError> {
        authorize(self, issuer, player)?;
        Ok(self
            .first_days
            .get(&player)
            .and_then(|day| day.heard_news.as_ref()))
    }

    /// Typed, in-process dialogue command. Returns only the player's conversation.
    pub fn talk_first_day(
        &mut self,
        issuer: &Issuer,
        player: CitizenId,
        target: CitizenId,
    ) -> Result<Conversation, CommandError> {
        static CONTENT: OnceLock<Content> = OnceLock::new();
        let context = interaction(self, issuer, player, target)?;
        let relationship = social_context(self, target, player);
        let news = (context.location == "residential_lane")
            .then(|| settlement_news(self, target, player))
            .flatten();
        let day = self
            .first_days
            .get_mut(&player)
            .expect("interaction validated");
        day.story.apply(NarrativeEvent::SetRelationship {
            speaker: context.speaker,
            listener: context.listener,
            relationship,
        });
        let line = news
            .map(|(text, source)| {
                day.heard_news = Some(HeardNews {
                    text: text.into(),
                    source,
                });
                ("lane_business_closed", text)
            })
            .or_else(|| {
                day.story
                    .dialogue(
                        CONTENT.get_or_init(|| {
                            Content::first_day().expect("bundled First Day content")
                        }),
                        context,
                        &mut self.rng,
                    )
                    .map(|line| (line.id(), line.text()))
            });
        Ok(Conversation {
            line: line.map(|(id, text)| SpokenLine {
                id: id.into(),
                text: text.into(),
            }),
            choices: day.story.choices(context).to_vec(),
        })
    }

    /// Typed, in-process story choice with the same issuer and proximity checks.
    pub fn choose_first_day(
        &mut self,
        issuer: &Issuer,
        player: CitizenId,
        target: CitizenId,
        choice: Choice,
    ) -> Result<(), CommandError> {
        let context = interaction(self, issuer, player, target)?;
        let day = self
            .first_days
            .get_mut(&player)
            .expect("interaction validated");
        let before = day.story.stage();
        if !day.story.choose(context, choice) {
            return Err(unavailable());
        }
        if let Some((trust, respect)) = consequence(before, day.story.stage()) {
            self.social
                .bond_mut(day.cast.cafe_owner, player, self.tick)
                .nudge(0.0, trust, respect);
        }
        Ok(())
    }
}

fn consequence(before: Stage, after: Stage) -> Option<(f64, f64)> {
    if before == after {
        return None;
    }
    match after {
        Stage::Delivered => Some((0.2, 0.1)),
        Stage::Declined => Some((0.1, 0.0)),
        Stage::Missed => Some((-0.2, -0.1)),
        _ => None,
    }
}

pub(crate) fn advance(world: &mut World) {
    let now = tick(world);
    for (&player, day) in &mut world.first_days {
        let before = day.story.stage();
        day.story.apply(NarrativeEvent::AdvanceTo(now));
        if let Some((trust, respect)) = consequence(before, day.story.stage()) {
            world
                .social
                .bond_mut(day.cast.cafe_owner, player, world.tick)
                .nudge(0.0, trust, respect);
        }
    }
}
