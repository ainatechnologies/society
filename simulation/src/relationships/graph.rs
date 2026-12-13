use std::collections::BTreeMap;

use crate::ids::{CitizenId, EventId};
use crate::time::Tick;
use serde::{Deserialize, Serialize};

use super::MemoryId;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum RelationshipKind {
    Family,
    Friendship,
    Professional,
    Mentorship,
    Romantic,
    Marriage,
    BusinessPartnership,
    Rivalry,
    PoliticalAlly,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum TieStatus {
    Active,
    Former,
    Strained,
    Suspended,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tie {
    pub kind: RelationshipKind,
    pub status: TieStatus,
    pub started_at: Tick,
    pub changed_at: Tick,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Dimensions {
    pub trust: f32,
    pub loyalty: f32,
    pub affection: f32,
    pub professional_respect: f32,
    pub resentment: f32,
    pub ambition_conflict: f32,
    pub familiarity: f32,
}

impl Dimensions {
    pub(super) fn is_finite(self) -> bool {
        [
            self.trust,
            self.loyalty,
            self.affection,
            self.professional_respect,
            self.resentment,
            self.ambition_conflict,
            self.familiarity,
        ]
        .into_iter()
        .all(f32::is_finite)
    }

    pub(super) fn adjust(&mut self, delta: Self) {
        self.trust = (self.trust + delta.trust).clamp(-1.0, 1.0);
        self.loyalty = (self.loyalty + delta.loyalty).clamp(-1.0, 1.0);
        self.affection = (self.affection + delta.affection).clamp(-1.0, 1.0);
        self.professional_respect =
            (self.professional_respect + delta.professional_respect).clamp(-1.0, 1.0);
        self.resentment = (self.resentment + delta.resentment).clamp(0.0, 1.0);
        self.ambition_conflict = (self.ambition_conflict + delta.ambition_conflict).clamp(0.0, 1.0);
        self.familiarity = (self.familiarity + delta.familiarity).clamp(0.0, 1.0);
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DecisionDisagreement {
    pub decision: EventId,
    pub intensity: f32,
    pub recorded_at: Tick,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Relationship {
    pub ties: Vec<Tie>,
    pub dimensions: Dimensions,
    pub shared_experiences: Vec<MemoryId>,
    pub decision_disagreements: Vec<DecisionDisagreement>,
}

impl Relationship {
    pub(super) fn current_tie(&self, kind: RelationshipKind) -> Option<&Tie> {
        self.ties
            .iter()
            .rev()
            .find(|tie| tie.kind == kind && tie.status != TieStatus::Former)
    }

    pub(super) fn set_tie(&mut self, kind: RelationshipKind, status: TieStatus, tick: Tick) {
        if let Some(tie) = self
            .ties
            .iter_mut()
            .rev()
            .find(|tie| tie.kind == kind && tie.status != TieStatus::Former)
        {
            if tie.status != status {
                tie.status = status;
                tie.changed_at = tick;
            }
        } else {
            self.ties.push(Tie {
                kind,
                status,
                started_at: tick,
                changed_at: tick,
            });
        }
    }

    pub(super) fn drift(&mut self, weeks: u64) {
        let easing = weeks as f32 * -0.01;
        self.dimensions.adjust(Dimensions {
            resentment: easing,
            ambition_conflict: easing,
            ..Dimensions::default()
        });
    }

    pub(super) fn project(&self, decision: Option<EventId>) -> BehaviouralStance {
        use RelationshipKind::{Friendship, PoliticalAlly, Rivalry};
        let d = self.dimensions;
        let respect_without_affection = d.professional_respect >= 0.4 && d.affection <= -0.3;
        let former_friend_and_rival = self.current_tie(Friendship).is_none()
            && self
                .current_tie(Rivalry)
                .is_some_and(|tie| matches!(tie.status, TieStatus::Active | TieStatus::Strained))
            && self
                .ties
                .iter()
                .any(|tie| tie.kind == Friendship && tie.status == TieStatus::Former);
        let disagrees_on_decision = decision.is_some_and(|id| {
            self.decision_disagreements
                .iter()
                .any(|entry| entry.decision == id)
        });
        let ally_disagrees_on_decision = disagrees_on_decision
            && self
                .current_tie(PoliticalAlly)
                .is_some_and(|tie| matches!(tie.status, TieStatus::Active | TieStatus::Strained));
        let dialogue = if respect_without_affection {
            DialogueDisposition::Formal
        } else if former_friend_and_rival || d.resentment >= 0.5 || d.trust <= -0.4 {
            DialogueDisposition::Guarded
        } else if ally_disagrees_on_decision {
            DialogueDisposition::Candid
        } else if d.affection >= 0.4 {
            DialogueDisposition::Warm
        } else {
            DialogueDisposition::Neutral
        };
        BehaviouralStance {
            dialogue,
            willing_to_cooperate_professionally: d.professional_respect >= 0.4
                && d.trust > -0.5
                && d.ambition_conflict < 0.7
                && !former_friend_and_rival,
            willing_to_support_decision: !disagrees_on_decision && d.loyalty >= 0.2,
            nuance: RelationshipNuance {
                respects_professionally_dislikes_personally: respect_without_affection,
                former_friend_and_rival,
                ally_disagrees_on_decision,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum DialogueDisposition {
    Neutral,
    Warm,
    Formal,
    Guarded,
    Candid,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct RelationshipNuance {
    pub respects_professionally_dislikes_personally: bool,
    pub former_friend_and_rival: bool,
    pub ally_disagrees_on_decision: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BehaviouralStance {
    pub dialogue: DialogueDisposition,
    pub willing_to_cooperate_professionally: bool,
    pub willing_to_support_decision: bool,
    pub nuance: RelationshipNuance,
}

pub(super) type Graph = BTreeMap<CitizenId, BTreeMap<CitizenId, Relationship>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_renewed_tie_starts_a_new_episode() {
        use RelationshipKind::{Friendship, Rivalry};
        use TieStatus::{Active, Former, Strained, Suspended};

        let mut edge = Relationship::default();
        assert!(edge.current_tie(Friendship).is_none());
        edge.set_tie(Friendship, Active, Tick(1));
        edge.set_tie(Friendship, Strained, Tick(2));
        edge.set_tie(Friendship, Suspended, Tick(3));
        edge.set_tie(Friendship, Former, Tick(4));
        assert!(edge.current_tie(Friendship).is_none());
        edge.set_tie(Rivalry, Active, Tick(4));
        assert!(edge.project(None).nuance.former_friend_and_rival);
        edge.set_tie(Friendship, Active, Tick(5));
        assert!(!edge.project(None).nuance.former_friend_and_rival);
        assert_eq!(edge.ties.len(), 3);
        assert_eq!(edge.ties[0].started_at, Tick(1));
        assert_eq!(edge.ties[0].changed_at, Tick(4));
        assert_eq!(edge.current_tie(Friendship).unwrap().started_at, Tick(5));
    }

    #[test]
    fn disagreement_prevents_support_even_without_an_alliance() {
        let decision = EventId(1);
        let mut edge = Relationship {
            dimensions: Dimensions {
                loyalty: 0.8,
                ..Dimensions::default()
            },
            decision_disagreements: vec![DecisionDisagreement {
                decision,
                intensity: 0.7,
                recorded_at: Tick(0),
            }],
            ..Relationship::default()
        };
        assert!(!edge.project(Some(decision)).willing_to_support_decision);
        edge.set_tie(RelationshipKind::PoliticalAlly, TieStatus::Active, Tick(1));
        let stance = edge.project(Some(decision));
        assert!(!stance.willing_to_support_decision);
        assert!(stance.nuance.ally_disagrees_on_decision);

        edge.set_tie(RelationshipKind::PoliticalAlly, TieStatus::Former, Tick(2));
        let stance = edge.project(Some(decision));
        assert!(!stance.willing_to_support_decision);
        assert!(!stance.nuance.ally_disagrees_on_decision);
        assert!(edge.project(Some(EventId(2))).willing_to_support_decision);
    }
}
