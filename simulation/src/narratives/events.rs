//! Append-only world event history. Events are objective facts; who *knows* about an
//! event is tracked separately in each citizen's memory (see [`super::memory`]).

use crate::economy::BusinessKind;
use crate::ids::{BusinessId, CitizenId, EventId, HouseholdId, PropertyId};
use crate::time::Tick;
use crate::Money;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Who learns about an event first-hand when it happens. Everyone else can only learn
/// it second-hand (gossip, later: media).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Visibility {
    /// Only the participants.
    Participants,
    /// Participants plus the household's members.
    Household(HouseholdId),
    /// Participants plus the business's employees.
    Workplace(BusinessId),
    /// A matter of public record (anyone *can* learn it), but still not known
    /// automatically: it spreads through conversation.
    Public,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type")]
pub enum EventKind {
    Hired {
        citizen: CitizenId,
        business: BusinessId,
    },
    LaidOff {
        citizen: CitizenId,
        business: BusinessId,
        by: Option<CitizenId>,
    },
    Quit {
        citizen: CitizenId,
        business: BusinessId,
    },
    BusinessFounded {
        business: BusinessId,
        owner: CitizenId,
        kind: BusinessKind,
    },
    BusinessClosed {
        business: BusinessId,
        owner: Option<CitizenId>,
        reason: String,
    },
    PayrollMissed {
        business: BusinessId,
        owner: Option<CitizenId>,
    },
    BecameFriends {
        a: CitizenId,
        b: CitizenId,
    },
    Argument {
        a: CitizenId,
        b: CitizenId,
    },
    StartedDating {
        a: CitizenId,
        b: CitizenId,
    },
    BrokeUp {
        a: CitizenId,
        b: CitizenId,
    },
    Married {
        a: CitizenId,
        b: CitizenId,
    },
    MovedIn {
        citizen: CitizenId,
        household: HouseholdId,
    },
    RentArrears {
        household: HouseholdId,
        months: u32,
    },
    Evicted {
        household: HouseholdId,
        from: PropertyId,
        to: PropertyId,
    },
    WentHungry {
        citizen: CitizenId,
    },
    ComingOfAge {
        citizen: CitizenId,
    },
    TaxRateChanged {
        old_percent: u32,
        new_percent: u32,
    },
    Gift {
        from: CitizenId,
        to: CitizenId,
        amount: Money,
    },
}

impl EventKind {
    pub fn name(&self) -> &'static str {
        match self {
            EventKind::Hired { .. } => "Hired",
            EventKind::LaidOff { .. } => "LaidOff",
            EventKind::Quit { .. } => "Quit",
            EventKind::BusinessFounded { .. } => "BusinessFounded",
            EventKind::BusinessClosed { .. } => "BusinessClosed",
            EventKind::PayrollMissed { .. } => "PayrollMissed",
            EventKind::BecameFriends { .. } => "BecameFriends",
            EventKind::Argument { .. } => "Argument",
            EventKind::StartedDating { .. } => "StartedDating",
            EventKind::BrokeUp { .. } => "BrokeUp",
            EventKind::Married { .. } => "Married",
            EventKind::MovedIn { .. } => "MovedIn",
            EventKind::RentArrears { .. } => "RentArrears",
            EventKind::Evicted { .. } => "Evicted",
            EventKind::WentHungry { .. } => "WentHungry",
            EventKind::ComingOfAge { .. } => "ComingOfAge",
            EventKind::TaxRateChanged { .. } => "TaxRateChanged",
            EventKind::Gift { .. } => "Gift",
        }
    }

    /// Citizens directly involved.
    pub fn participants(&self) -> Vec<CitizenId> {
        match *self {
            EventKind::Hired { citizen, .. } | EventKind::Quit { citizen, .. } => vec![citizen],
            EventKind::LaidOff { citizen, by, .. } => std::iter::once(citizen).chain(by).collect(),
            EventKind::BusinessFounded { owner, .. } => vec![owner],
            EventKind::BusinessClosed { owner, .. } | EventKind::PayrollMissed { owner, .. } => {
                owner.into_iter().collect()
            }
            EventKind::BecameFriends { a, b }
            | EventKind::Argument { a, b }
            | EventKind::StartedDating { a, b }
            | EventKind::BrokeUp { a, b }
            | EventKind::Married { a, b } => vec![a, b],
            EventKind::MovedIn { citizen, .. }
            | EventKind::WentHungry { citizen }
            | EventKind::ComingOfAge { citizen } => vec![citizen],
            EventKind::Gift { from, to, .. } => vec![from, to],
            EventKind::RentArrears { .. }
            | EventKind::Evicted { .. }
            | EventKind::TaxRateChanged { .. } => vec![],
        }
    }

    /// How the event feels to `who` (-1..1) when they experience or hear of it.
    pub fn valence_for(&self, who: CitizenId) -> f64 {
        let involved = self.participants().contains(&who);
        match *self {
            EventKind::Hired { citizen, .. } if citizen == who => 0.6,
            EventKind::LaidOff { citizen, .. } if citizen == who => -0.8,
            EventKind::LaidOff { by: Some(b), .. } if b == who => -0.2,
            EventKind::Quit { citizen, .. } if citizen == who => 0.1,
            EventKind::BusinessFounded { owner, .. } if owner == who => 0.8,
            EventKind::BusinessClosed { .. } => -0.7,
            EventKind::PayrollMissed { .. } => -0.5,
            EventKind::BecameFriends { .. } if involved => 0.5,
            EventKind::Argument { .. } if involved => -0.4,
            EventKind::StartedDating { .. } if involved => 0.7,
            EventKind::BrokeUp { .. } if involved => -0.6,
            EventKind::Married { .. } if involved => 0.9,
            EventKind::Married { .. } => 0.3,
            EventKind::MovedIn { .. } => 0.2,
            EventKind::RentArrears { .. } => -0.5,
            EventKind::Evicted { .. } => -0.9,
            EventKind::WentHungry { .. } => -0.6,
            EventKind::ComingOfAge { .. } => 0.3,
            EventKind::Gift { to, .. } if to == who => 0.4,
            _ => 0.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct WorldEvent {
    pub id: EventId,
    pub tick: Tick,
    pub kind: EventKind,
    pub visibility: Visibility,
    /// 0..1, drives memory salience and the chronicle.
    pub importance: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EventLog {
    pub events: Vec<WorldEvent>,
    pub counts: BTreeMap<String, u64>,
}

impl EventLog {
    pub fn get(&self, id: EventId) -> Option<&WorldEvent> {
        self.events.get(id.idx())
    }
    pub fn since(&self, id: EventId) -> &[WorldEvent] {
        let start = (id.0 as usize).min(self.events.len());
        &self.events[start..]
    }
    pub fn len(&self) -> usize {
        self.events.len()
    }
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
}
