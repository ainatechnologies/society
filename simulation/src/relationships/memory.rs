use std::collections::{BTreeMap, BTreeSet};

use crate::ids::{CitizenId, EventId};
use crate::time::{Tick, HOURS_PER_DAY};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct MemoryId(pub u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum MemoryKind {
    ObjectiveWorldEvent,
    PersonalExperience,
    CommunicatedInfo,
    UnverifiedRumour,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum KnowledgeScope {
    Private,
    Public,
    Restricted(BTreeSet<CitizenId>),
}

impl KnowledgeScope {
    pub(super) fn permits(&self, citizen: CitizenId) -> bool {
        match self {
            Self::Private => false,
            Self::Public => true,
            Self::Restricted(audience) => audience.contains(&citizen),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Provenance {
    DirectObservation,
    ToldBy(CitizenId),
    PublicBroadcast,
    Rumour(CitizenId),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recollection {
    pub id: MemoryId,
    pub event: EventId,
    pub topic: String,
    pub kind: MemoryKind,
    pub scope: KnowledgeScope,
    pub provenance: Provenance,
    pub source_memory: Option<MemoryId>,
    pub confidence: f32,
    pub significance: f32,
    pub created_tick: Tick,
    pub last_recalled_tick: Option<Tick>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    pub recollection: Recollection,
    pub detail: String,
    pub salience: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MemorySummary {
    pub recollection: Recollection,
    pub summarized_tick: Tick,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum MemoryRecord {
    Live(Memory),
    Summary(MemorySummary),
}

impl MemoryRecord {
    pub fn recollection(&self) -> &Recollection {
        match self {
            Self::Live(memory) => &memory.recollection,
            Self::Summary(summary) => &summary.recollection,
        }
    }

    pub(super) fn recall(&mut self, tick: Tick) {
        match self {
            Self::Live(memory) => {
                memory.recollection.last_recalled_tick = Some(tick);
                memory.salience = 1.0;
            }
            Self::Summary(summary) => summary.recollection.last_recalled_tick = Some(tick),
        }
    }

    pub(super) fn decay(&mut self, tick: Tick) -> bool {
        let Self::Live(memory) = self else {
            return false;
        };
        let recollection = &memory.recollection;
        if recollection.significance >= 0.7 {
            return false;
        }
        let since = recollection
            .last_recalled_tick
            .unwrap_or(recollection.created_tick);
        let days = tick.0.saturating_sub(since.0) / HOURS_PER_DAY;
        if days >= 8 {
            *self = Self::Summary(MemorySummary {
                recollection: recollection.clone(),
                summarized_tick: Tick(since.0.saturating_add(8 * HOURS_PER_DAY)),
            });
            return true;
        }
        memory.salience = 1.0 - days as f32 * 0.1;
        false
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DialogueKnowledge {
    pub speaker_memory: MemoryRecord,
    pub listener_already_knows: bool,
}

pub(super) type MemoryStore = BTreeMap<CitizenId, BTreeMap<MemoryId, MemoryRecord>>;
