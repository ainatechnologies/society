use std::collections::BTreeSet;

use crate::ids::CitizenId;
use crate::time::Tick;
use serde::{Deserialize, Serialize};

use super::RelationshipKind;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum CitizenKind {
    HumanPlayer,
    AiCitizen,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PrivacySettings {
    pub allow_relationships: bool,
    pub allow_consent_requests: bool,
    pub allow_dialogue: bool,
    pub allow_memory_sharing: bool,
    pub allow_receiving_memories: bool,
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self {
            allow_relationships: true,
            allow_consent_requests: true,
            allow_dialogue: true,
            allow_memory_sharing: true,
            allow_receiving_memories: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct CitizenSocialProfile {
    pub kind: CitizenKind,
    pub privacy: PrivacySettings,
    pub blocked: BTreeSet<CitizenId>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct ConsentId(pub u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ConsentStatus {
    Pending,
    Accepted,
    Declined,
    Withdrawn,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ConsentRequest {
    pub id: ConsentId,
    pub from: CitizenId,
    pub to: CitizenId,
    pub kind: RelationshipKind,
    pub status: ConsentStatus,
    pub requested_at: Tick,
    pub changed_at: Tick,
}

impl ConsentRequest {
    pub(super) fn matches(&self, a: CitizenId, b: CitizenId, kind: RelationshipKind) -> bool {
        self.kind == kind && ((self.from == a && self.to == b) || (self.from == b && self.to == a))
    }
}
