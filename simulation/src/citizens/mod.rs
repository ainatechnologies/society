//! Citizen state. Human-controlled and AI citizens share this one representation;
//! only the [`Controller`] differs.

pub mod population;
mod routine;
pub use routine::RoutinePhase;

use crate::ids::{BusinessId, CitizenId, EventId, HouseholdId};
use crate::narratives::memory::Memory;
use crate::time::{Tick, DAYS_PER_YEAR};
use crate::Money;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Sex {
    Female,
    Male,
}

/// Big Five traits in 0..1.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Personality {
    pub openness: f64,
    pub conscientiousness: f64,
    pub extraversion: f64,
    pub agreeableness: f64,
    pub neuroticism: f64,
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub enum Ambition {
    Wealth,
    Family,
    Service,
    Expertise,
    Creativity,
    Comfort,
}

impl Ambition {
    pub const ALL: [Ambition; 6] = [
        Ambition::Wealth,
        Ambition::Family,
        Ambition::Service,
        Ambition::Expertise,
        Ambition::Creativity,
        Ambition::Comfort,
    ];
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub enum Skill {
    Farming,
    Commerce,
    Cooking,
    Craft,
    Teaching,
    Administration,
}

impl Skill {
    pub const ALL: [Skill; 6] = [
        Skill::Farming,
        Skill::Commerce,
        Skill::Cooking,
        Skill::Craft,
        Skill::Teaching,
        Skill::Administration,
    ];
    pub fn idx(self) -> usize {
        self as usize
    }
}

/// Career-specific skill levels 0..100 (no universal experience level).
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Skills(pub [f64; 6]);

impl Skills {
    pub fn get(&self, s: Skill) -> f64 {
        self.0[s.idx()]
    }
    pub fn add(&mut self, s: Skill, delta: f64) {
        let v = &mut self.0[s.idx()];
        *v = (*v + delta).clamp(0.0, 100.0);
    }
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub enum Education {
    None,
    Primary,
    Secondary,
    University,
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub enum Activity {
    Sleeping,
    Working,
    Eating,
    Socializing,
    Shopping,
    JobSeeking,
    Studying,
    Leisure,
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
pub enum Location {
    Home(HouseholdId),
    Business(BusinessId),
    /// The settlement's public square / street.
    Square,
}

/// Needs in 0 (satisfied) .. 1 (desperate).
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Needs {
    pub hunger: f64,
    pub energy: f64,
    pub social: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Role {
    Owner,
    Staff,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Employment {
    pub business: BusinessId,
    pub role: Role,
    pub since: Tick,
    pub hours_this_week: u32,
}

/// What a human player has authorised their character to do while they are offline
/// (directive section 17). Irreversible actions are never delegable and have no flag.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OfflineDelegation {
    pub attend_work: bool,
    pub buy_essentials: bool,
}

impl Default for OfflineDelegation {
    fn default() -> Self {
        OfflineDelegation {
            attend_work: true,
            buy_essentials: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Controller {
    Ai,
    Human {
        player_id: String,
        online: bool,
        delegation: OfflineDelegation,
    },
}

/// Simulation fidelity tier (directive section 9.2).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
pub enum Fidelity {
    Ambient,
    Persistent,
    Important,
    Human,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum PartnerStatus {
    Dating { since: Tick },
    Married { since: Tick },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Partner {
    pub citizen: CitizenId,
    pub status: PartnerStatus,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct CitizenStats {
    pub meals_eaten: u64,
    pub hungry_hours: u64,
    pub wages_earned: Money,
    pub jobs_held: u32,
    pub cafe_visits: u64,
    pub last_hungry_event_day: Option<u64>,
    #[serde(default)]
    pub life: DailyLife,
    #[serde(default)]
    pub last_worked: Option<(Tick, BusinessId)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct DailyLife {
    pub routine: RoutinePhase,
    pub training_hours: u32,
    pub community_visits: u32,
    pub last_community_visit: Option<Tick>,
    pub opinions: Vec<EventOpinion>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Opinion {
    Supportive,
    Concerned,
    Undecided,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EventOpinion {
    pub event: EventId,
    pub stance: Opinion,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Citizen {
    pub id: CitizenId,
    pub given_name: String,
    pub family_name: String,
    pub sex: Sex,
    /// Day index of birth (negative = before the simulation started).
    pub birth_day: i64,
    pub household: HouseholdId,
    pub personality: Personality,
    pub ambition: Ambition,
    pub skills: Skills,
    pub education: Education,
    pub education_hours: u32,
    pub needs: Needs,
    /// -1 (miserable) .. 1 (content).
    pub mood: f64,
    pub activity: Activity,
    pub location: Location,
    pub employment: Option<Employment>,
    pub unemployed_since: Option<Tick>,
    /// Whether the citizen is in the labour market (caregivers and retirees may not be).
    pub seeks_work: bool,
    pub controller: Controller,
    pub fidelity: Fidelity,
    pub memories: Vec<Memory>,
    pub partner: Option<Partner>,
    pub applications_today: u32,
    pub stats: CitizenStats,
    #[serde(default, skip_serializing_if = "population::LifeHistory::is_empty")]
    pub population: population::LifeHistory,
}

pub enum AutonomyMode {
    /// AI citizen: the engine decides everything.
    Full,
    /// Offline human: only the delegated routine actions run.
    Delegated(OfflineDelegation),
    /// Online human: the player decides; the engine only advances needs.
    None,
}

impl Citizen {
    pub fn full_name(&self) -> String {
        format!("{} {}", self.given_name, self.family_name)
    }
    pub fn age_years(&self, t: Tick) -> u32 {
        if let Some(age) = self.population.frozen_age {
            return age;
        }
        let t = self.population.exit.map_or(t, |exit| t.min(exit.at));
        ((t.day_index() as i64 - self.birth_day) / DAYS_PER_YEAR as i64).max(0) as u32
    }
    pub fn is_adult(&self, t: Tick) -> bool {
        self.age_years(t) >= 18
    }
    pub fn is_working_age(&self, t: Tick) -> bool {
        (18..65).contains(&self.age_years(t))
    }
    pub fn is_ai(&self) -> bool {
        matches!(self.controller, Controller::Ai)
    }
    pub fn is_resident(&self) -> bool {
        self.population.exit.is_none()
    }
    pub fn autonomy(&self) -> AutonomyMode {
        if !self.is_resident() {
            return AutonomyMode::None;
        }
        match &self.controller {
            Controller::Ai => AutonomyMode::Full,
            Controller::Human { online: true, .. } => AutonomyMode::None,
            Controller::Human {
                online: false,
                delegation,
                ..
            } => AutonomyMode::Delegated(delegation.clone()),
        }
    }
    pub fn memory_capacity(&self) -> usize {
        match self.fidelity {
            Fidelity::Ambient => 4,
            Fidelity::Persistent => 24,
            Fidelity::Important => 64,
            Fidelity::Human => 128,
        }
    }
    pub fn knows_event(&self, e: crate::ids::EventId) -> bool {
        self.memories.iter().any(|m| m.event == e)
    }
    pub fn employer(&self) -> Option<BusinessId> {
        self.employment.as_ref().map(|e| e.business)
    }
}
