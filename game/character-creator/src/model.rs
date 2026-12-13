use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CharacterRequest {
    pub identity: PhysicalIdentity,
    pub origin: OriginSelection,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhysicalIdentity {
    pub given_name: String,
    pub family_name: String,
    pub age: u8,
    pub height_cm: u16,
    pub appearance: String,
    pub face: String,
    pub hair: String,
    pub body_type: String,
    pub voice: String,
    pub clothing: Vec<String>,
    pub personal_style: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OriginSelection {
    pub birthplace_id: String,
    pub childhood: Childhood,
    pub family_circumstances: FamilyCircumstances,
    pub family: Vec<FamilyRole>,
    pub economic_background: EconomicBackground,
    pub education: Education,
    pub employment_id: Option<String>,
    pub skills: BTreeMap<Skill, u8>,
    pub personality: Personality,
    pub interests: Vec<Interest>,
    pub ambitions: Vec<Ambition>,
    pub experiences: Vec<Experience>,
    pub relationships: Vec<SocialRole>,
    pub home_id: String,
    pub starter_assets: Vec<StarterAsset>,
}

macro_rules! choices {
    ($name:ident { $($variant:ident),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($variant),+ }
    };
}

choices!(Childhood {
    Rural,
    Urban,
    Mobile
});
choices!(FamilyCircumstances {
    Independent,
    CloseKnit,
    WorkshopFamily
});
choices!(FamilyRole {
    Father,
    Mother,
    Parent,
    Sibling
});
choices!(EconomicBackground {
    WorkingClass,
    MiddleIncome,
    BorrowedStart
});
choices!(Education {
    Secondary,
    Vocational,
    University
});
choices!(Skill {
    Craft,
    Commerce,
    Technology,
    Communication
});
choices!(Personality {
    Reserved,
    Outgoing,
    Practical,
    Curious
});
choices!(Interest {
    Arts,
    Sport,
    Technology,
    Craft,
    Community
});
choices!(Ambition {
    StartBusiness,
    MoveToCity,
    MasterCraft,
    PublicService,
    SupportFamily
});
choices!(Experience {
    HelpedAtWorkshop,
    Volunteered,
    Relocated,
    Internship
});
choices!(SocialRole {
    Friend,
    Mentor,
    FormerClassmate
});
choices!(StarterAsset {
    Bicycle,
    Tools,
    Laptop
});
choices!(PlaceKind {
    Village,
    Town,
    City
});
choices!(HomeTenure { Shared, Rental });

/// Scenario data for editable origin previews, not authoritative availability.
/// Live creation uses the engine's own world and views instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldSnapshot {
    pub revision: String,
    pub places: Vec<Place>,
    pub homes: Vec<HomeSlot>,
    pub jobs: Vec<JobOpening>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub id: String,
    pub name: String,
    pub kind: PlaceKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HomeSlot {
    pub id: String,
    pub place_id: String,
    pub tenure: HomeTenure,
    pub available: bool,
}

/// Starter employment slots only. Public offices, ownership, and promotions
/// are managed by the institutions and economy systems, not creation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobOpening {
    pub id: String,
    pub place_id: String,
    pub available: bool,
    pub required_skill: Option<SkillRequirement>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillRequirement {
    pub skill: Skill,
    pub rank: u8,
}

/// A preview of a proposed origin, not an engine command or persisted state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterPlan {
    pub world_revision: String,
    pub character: CharacterRequest,
    pub new_connections: Vec<NewConnection>,
    pub home: HomeSlot,
    pub qualification: Education,
    pub finances: StartingFinances,
    pub employment: Option<JobOpening>,
    pub employment_opportunity_ids: Vec<String>,
    pub obligations: Vec<Obligation>,
    pub conflicts: Vec<Conflict>,
    pub story_hooks: Vec<StoryHook>,
    pub memories: Vec<Memory>,
}

/// Each entry describes a different fictional NPC to create, not an existing
/// citizen to link. The host assigns the NPC's world ID when committing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NewConnection {
    Family {
        role: FamilyRole,
        workshop_trade: bool,
    },
    Social {
        role: SocialRole,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartingFinances {
    pub cash_paisa: i64,
    pub starter_loan_paisa: i64,
    pub new_starter_assets: Vec<StarterAsset>,
}

choices!(Obligation {
    SharedHousehold,
    Rent,
    RepayStarterLoan,
    HelpFamilyWorkshop
});
choices!(Conflict {
    WorkshopDutyVersusAmbition
});
choices!(StoryHook {
    FamilyWorkshop,
    MoveToCity,
    StartBusiness,
    MasterCraft,
    PublicService,
    SupportFamily,
    FindWork,
    RepayLoan,
});

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Memory {
    Childhood { environment: Childhood },
    Qualification { education: Education },
    FamilyWorkshop,
    Experience { experience: Experience },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum CreationError {
    InvalidName,
    AgeOutOfRange,
    HeightOutOfRange,
    InvalidCosmetic { field: String },
    InvalidChoices { field: String },
    WorkshopNeedsParent,
    UnknownBirthplace,
    HomeUnavailable,
    EmploymentUnavailable,
    InvalidSkillRank { skill: Skill },
    BudgetExceeded { spent: u16, budget: u16 },
    InvalidDescription,
}
