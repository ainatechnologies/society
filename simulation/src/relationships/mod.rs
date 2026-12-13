mod consent;
mod engine;
mod graph;
mod memory;

pub use consent::{CitizenKind, ConsentId, ConsentRequest, ConsentStatus, PrivacySettings};
pub use engine::{
    RelationshipSimulation, ResolvedVisibility, SocialConsequence, SocialError, SocialEvent,
    SocialSimulationContract,
};
pub use graph::{
    BehaviouralStance, DecisionDisagreement, DialogueDisposition, Dimensions, Relationship,
    RelationshipKind, RelationshipNuance, Tie, TieStatus,
};
pub use memory::{
    DialogueKnowledge, KnowledgeScope, Memory, MemoryId, MemoryKind, MemoryRecord, MemorySummary,
    Provenance, Recollection,
};

#[cfg(test)]
mod headless_scenarios;
#[cfg(test)]
mod world_scenarios;
