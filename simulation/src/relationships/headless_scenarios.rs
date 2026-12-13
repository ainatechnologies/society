use crate::ids::{CitizenId, EventId};
use crate::time::Tick;
use std::collections::BTreeSet;

use super::SocialConsequence::*;
use super::SocialEvent::*;
use super::*;

const AMAL: CitizenId = CitizenId(0);
const NAVID: CitizenId = CitizenId(1);
const LEYLA: CitizenId = CitizenId(2);
const DARYA: CitizenId = CitizenId(3);
const MARKET: EventId = EventId(1);
const TAX: EventId = EventId(2);

fn apply(
    sim: &mut RelationshipSimulation,
    hour: u64,
    event: SocialEvent,
) -> Vec<SocialConsequence> {
    sim.apply_event(Tick(hour), event).unwrap()
}

fn city() -> RelationshipSimulation {
    let mut sim = RelationshipSimulation::default();
    for citizen in [AMAL, NAVID, LEYLA, DARYA] {
        apply(
            &mut sim,
            0,
            RegisterCitizen {
                citizen,
                kind: if citizen == LEYLA {
                    CitizenKind::HumanPlayer
                } else {
                    CitizenKind::AiCitizen
                },
            },
        );
    }
    sim
}

fn observed(id: EventId, visibility: ResolvedVisibility, significance: f32) -> SocialEvent {
    ObserveWorldEvent {
        id,
        visibility,
        topic: "Nahrabad market district".into(),
        detail: "The vendors on the river bank met to plan for the next market day.".into(),
        significance,
    }
}

fn memory_for(changes: &[SocialConsequence], owner: CitizenId) -> MemoryId {
    changes
        .iter()
        .find_map(|change| match change {
            MemoryRecorded { citizen, id } if *citizen == owner => Some(*id),
            _ => None,
        })
        .unwrap()
}

fn friendship(from: CitizenId, to: CitizenId) -> SocialEvent {
    SetTie {
        from,
        to,
        kind: RelationshipKind::Friendship,
        status: TieStatus::Active,
    }
}

#[test]
fn nahrabad_relationships_age_without_erasing_a_former_friendship() {
    use RelationshipKind::*;
    use TieStatus::*;
    let mut sim = city();
    let changes = apply(
        &mut sim,
        0,
        observed(
            MARKET,
            ResolvedVisibility::Participants(BTreeSet::from([AMAL, NAVID])),
            0.3,
        ),
    );
    let shared = memory_for(&changes, AMAL);
    apply(&mut sim, 1, friendship(AMAL, NAVID));
    apply(
        &mut sim,
        1,
        LinkSharedExperience {
            from: AMAL,
            to: NAVID,
            memory: shared,
        },
    );
    apply(
        &mut sim,
        1,
        SetTie {
            from: AMAL,
            to: NAVID,
            kind: Professional,
            status: Active,
        },
    );
    apply(
        &mut sim,
        2,
        AdjustRelationship {
            from: AMAL,
            to: NAVID,
            delta: Dimensions {
                affection: -1.5,
                professional_respect: 1.7,
                resentment: 0.4,
                familiarity: 1.2,
                ..Dimensions::default()
            },
        },
    );
    let stance = sim.behavioural_stance(AMAL, NAVID, None).unwrap();
    assert_eq!(stance.dialogue, DialogueDisposition::Formal);
    assert!(stance.nuance.respects_professionally_dislikes_personally);
    assert!(stance.willing_to_cooperate_professionally);
    assert!(sim.relationship(NAVID, AMAL).is_none());
    let dimensions = sim.relationship(AMAL, NAVID).unwrap().dimensions;
    assert_eq!(
        (
            dimensions.affection,
            dimensions.professional_respect,
            dimensions.familiarity
        ),
        (-1.0, 1.0, 1.0)
    );
    apply(
        &mut sim,
        25,
        SetTie {
            from: AMAL,
            to: NAVID,
            kind: Friendship,
            status: Former,
        },
    );
    apply(
        &mut sim,
        26,
        SetTie {
            from: AMAL,
            to: NAVID,
            kind: Rivalry,
            status: Active,
        },
    );
    let stance = sim.behavioural_stance(AMAL, NAVID, None).unwrap();
    assert!(stance.nuance.former_friend_and_rival);
    assert!(!stance.willing_to_cooperate_professionally);
    apply(
        &mut sim,
        27,
        SetTie {
            from: AMAL,
            to: NAVID,
            kind: PoliticalAlly,
            status: Active,
        },
    );
    apply(
        &mut sim,
        28,
        observed(
            TAX,
            ResolvedVisibility::Public {
                witnesses: BTreeSet::from([AMAL]),
                broadcast_to: BTreeSet::from([NAVID, DARYA]),
            },
            0.7,
        ),
    );
    apply(
        &mut sim,
        28,
        AdjustRelationship {
            from: AMAL,
            to: NAVID,
            delta: Dimensions {
                loyalty: 0.65,
                ..Dimensions::default()
            },
        },
    );
    apply(
        &mut sim,
        28,
        Disagree {
            from: AMAL,
            to: NAVID,
            decision: TAX,
            intensity: 0.8,
        },
    );
    let stance = sim.behavioural_stance(AMAL, NAVID, Some(TAX)).unwrap();
    assert!(stance.nuance.ally_disagrees_on_decision);
    assert!(!stance.willing_to_support_decision);
    assert!(
        sim.behavioural_stance(AMAL, NAVID, Some(MARKET))
            .unwrap()
            .willing_to_support_decision
    );

    let mut restored: RelationshipSimulation =
        serde_json::from_slice(&serde_json::to_vec(&sim).unwrap()).unwrap();
    for hour in (48..=24 * 22).step_by(24) {
        assert_eq!(sim.tick_daily(Tick(hour)), restored.tick_daily(Tick(hour)));
        assert_eq!(
            sim.tick_weekly(Tick(hour)),
            restored.tick_weekly(Tick(hour))
        );
    }
    assert_eq!(
        serde_json::to_vec(&sim).unwrap(),
        serde_json::to_vec(&restored).unwrap()
    );
    let edge = restored.relationship(AMAL, NAVID).unwrap();
    assert_eq!(edge.shared_experiences, vec![shared]);
    assert_eq!(edge.decision_disagreements[0].decision, TAX);
    assert_eq!(edge.ties.len(), 4);
    assert_eq!(edge.ties[0].status, Former);
    assert_eq!(edge.ties[1].status, Active);
    assert!(edge.dimensions.resentment < 0.4);
    assert!(matches!(
        restored.memory_view(AMAL, shared),
        Some(MemoryRecord::Summary(_))
    ));
    assert_eq!(restored.dialogue_knowledge_view(AMAL, DARYA, TAX).len(), 1);
    assert!(restored
        .dialogue_knowledge_view(AMAL, DARYA, MARKET)
        .is_empty());
}

#[test]
fn direct_broadcast_told_and_rumoured_knowledge_are_not_interchangeable() {
    let mut sim = city();
    let changes = apply(
        &mut sim,
        0,
        observed(
            MARKET,
            ResolvedVisibility::Public {
                witnesses: BTreeSet::from([AMAL]),
                broadcast_to: BTreeSet::from([AMAL, NAVID]),
            },
            0.7,
        ),
    );
    assert_eq!(changes.len(), 2);
    let observed = memory_for(&changes, AMAL);
    let broadcast = memory_for(&changes, NAVID);
    assert_eq!(
        sim.memory_view(AMAL, observed)
            .unwrap()
            .recollection()
            .provenance,
        Provenance::DirectObservation
    );
    assert_eq!(
        sim.memory_view(NAVID, broadcast)
            .unwrap()
            .recollection()
            .provenance,
        Provenance::PublicBroadcast
    );
    assert!(sim.dialogue_knowledge_view(LEYLA, AMAL, MARKET).is_empty());
    assert!(!sim.dialogue_knowledge_view(AMAL, LEYLA, MARKET)[0].listener_already_knows);
    let received = memory_for(
        &sim.communicate_memory(AMAL, LEYLA, observed, Tick(1))
            .unwrap(),
        LEYLA,
    );
    let communicated = sim.memory_view(LEYLA, received).unwrap().recollection();
    assert_eq!(communicated.kind, MemoryKind::CommunicatedInfo);
    assert_eq!(communicated.provenance, Provenance::ToldBy(AMAL));
    assert_eq!(communicated.source_memory, Some(observed));
    assert_eq!(communicated.confidence, 0.8);
    assert!(sim.dialogue_knowledge_view(AMAL, LEYLA, MARKET)[0].listener_already_knows);

    let rumour = memory_for(
        &apply(
            &mut sim,
            2,
            HearRumour {
                from: DARYA,
                to: NAVID,
                event: TAX,
                topic: "Municipal tax".into(),
                detail: "May rise".into(),
            },
        ),
        NAVID,
    );
    let repeated = memory_for(
        &sim.communicate_memory(NAVID, AMAL, rumour, Tick(3))
            .unwrap(),
        AMAL,
    );
    let memory = sim.memory_view(AMAL, repeated).unwrap().recollection();
    assert_eq!(memory.kind, MemoryKind::UnverifiedRumour);
    assert_eq!(memory.provenance, Provenance::Rumour(NAVID));
    assert!(memory.confidence < 0.35);
    assert_eq!(
        sim.communicate_memory(LEYLA, AMAL, rumour, Tick(4)),
        Err(SocialError::UnknownMemory)
    );
    assert!(sim.memory_view(LEYLA, observed).is_none());
}

#[test]
fn a_listener_who_only_heard_a_rumour_does_not_know_the_confirmed_account() {
    let mut sim = city();
    let changes = apply(
        &mut sim,
        0,
        observed(
            MARKET,
            ResolvedVisibility::Public {
                witnesses: BTreeSet::from([AMAL]),
                broadcast_to: BTreeSet::new(),
            },
            0.7,
        ),
    );
    for to in [AMAL, LEYLA] {
        apply(
            &mut sim,
            1,
            HearRumour {
                from: NAVID,
                to,
                event: MARKET,
                topic: "Nahrabad market district".into(),
                detail: "The vendors may have met.".into(),
            },
        );
    }
    let view = sim.dialogue_knowledge_view(AMAL, LEYLA, MARKET);
    assert_eq!(view.len(), 2);
    assert_eq!(
        view[0].speaker_memory.recollection().kind,
        MemoryKind::ObjectiveWorldEvent
    );
    assert!(!view[0].listener_already_knows);
    assert_eq!(
        view[1].speaker_memory.recollection().kind,
        MemoryKind::UnverifiedRumour
    );
    assert!(view[1].listener_already_knows);

    sim.communicate_memory(AMAL, LEYLA, memory_for(&changes, AMAL), Tick(2))
        .unwrap();
    assert!(sim.dialogue_knowledge_view(AMAL, LEYLA, MARKET)[0].listener_already_knows);
}

#[test]
fn membership_and_private_experiences_remain_scoped() {
    let mut sim = city();
    for (event, visibility) in [
        (
            MARKET,
            ResolvedVisibility::Household(BTreeSet::from([AMAL, NAVID])),
        ),
        (
            TAX,
            ResolvedVisibility::Workplace(BTreeSet::from([AMAL, DARYA])),
        ),
    ] {
        let id = memory_for(&apply(&mut sim, 0, observed(event, visibility, 0.4)), AMAL);
        assert!(sim.dialogue_knowledge_view(AMAL, LEYLA, event).is_empty());
        assert_eq!(
            sim.communicate_memory(AMAL, LEYLA, id, Tick(0)),
            Err(SocialError::ScopeDenied)
        );
    }
    let public = EventId(3);
    apply(
        &mut sim,
        0,
        observed(
            public,
            ResolvedVisibility::Public {
                witnesses: BTreeSet::from([AMAL]),
                broadcast_to: BTreeSet::new(),
            },
            0.4,
        ),
    );
    let private = memory_for(
        &apply(
            &mut sim,
            0,
            RecordExperience {
                citizen: LEYLA,
                event: public,
                topic: "Private impression".into(),
                detail: "Never disclose".into(),
                scope: KnowledgeScope::Private,
                significance: 0.4,
            },
        ),
        LEYLA,
    );
    assert!(sim.dialogue_knowledge_view(LEYLA, AMAL, public).is_empty());
    assert!(!sim.dialogue_knowledge_view(AMAL, LEYLA, public)[0].listener_already_knows);
    assert_eq!(
        sim.communicate_memory(LEYLA, AMAL, private, Tick(0)),
        Err(SocialError::ScopeDenied)
    );
    assert!(sim.memory_view(AMAL, private).is_none());
    assert_eq!(
        sim.memory_view(LEYLA, private).unwrap().recollection().kind,
        MemoryKind::PersonalExperience
    );
}

#[test]
fn daily_decay_respects_recall_and_compacts_without_losing_provenance() {
    let mut sim = city();
    let public = |witness| ResolvedVisibility::Public {
        witnesses: BTreeSet::from([witness]),
        broadcast_to: BTreeSet::new(),
    };
    let ordinary = memory_for(
        &apply(&mut sim, 0, observed(MARKET, public(AMAL), 0.69)),
        AMAL,
    );
    let significant = memory_for(&apply(&mut sim, 0, observed(TAX, public(AMAL), 0.7)), AMAL);
    assert!(sim.tick_daily(Tick(24)).is_empty());
    let MemoryRecord::Live(ordinary_record) = sim.memory_view(AMAL, ordinary).unwrap() else {
        panic!()
    };
    assert_eq!(ordinary_record.salience, 0.9);
    apply(
        &mut sim,
        24,
        RecallMemory {
            citizen: AMAL,
            memory: ordinary,
        },
    );
    assert!(sim.tick_daily(Tick(192)).is_empty());
    assert_eq!(
        sim.tick_daily(Tick(216)),
        vec![MemorySummarized {
            citizen: AMAL,
            id: ordinary
        }]
    );
    assert!(sim.tick_daily(Tick(216)).is_empty());
    let MemoryRecord::Summary(summary) = sim.memory_view(AMAL, ordinary).unwrap() else {
        panic!()
    };
    assert_eq!(summary.recollection.last_recalled_tick, Some(Tick(24)));
    assert_eq!(
        summary.recollection.provenance,
        Provenance::DirectObservation
    );
    assert_eq!(summary.summarized_tick, Tick(216));
    assert!(
        matches!(sim.memory_view(AMAL, significant), Some(MemoryRecord::Live(memory)) if memory.salience == 1.0)
    );
    let retold = memory_for(
        &sim.communicate_memory(AMAL, NAVID, ordinary, Tick(217))
            .unwrap(),
        NAVID,
    );
    let MemoryRecord::Summary(summary) = sim.memory_view(NAVID, retold).unwrap() else {
        panic!()
    };
    assert_eq!(summary.recollection.provenance, Provenance::ToldBy(AMAL));
    assert_eq!(summary.recollection.source_memory, Some(ordinary));
    assert_eq!(summary.summarized_tick, Tick(217));
}

#[test]
fn consent_decline_accept_and_withdraw_are_controlled_by_participants() {
    let mut sim = city();
    let request = RequestConsent {
        from: NAVID,
        to: LEYLA,
        kind: RelationshipKind::Friendship,
    };
    assert_eq!(
        sim.apply_event(Tick(0), friendship(NAVID, LEYLA)),
        Err(SocialError::ConsentRequired)
    );
    assert_eq!(
        apply(&mut sim, 0, request.clone()),
        vec![ConsentChanged {
            id: ConsentId(0),
            status: ConsentStatus::Pending
        }]
    );
    assert!(sim.consent_view(AMAL, ConsentId(0)).is_none());
    assert_eq!(
        sim.apply_event(
            Tick(1),
            AcceptConsent {
                actor: NAVID,
                id: ConsentId(0)
            }
        ),
        Err(SocialError::InvalidConsentTransition)
    );
    assert_eq!(
        sim.apply_event(
            Tick(1),
            AcceptConsent {
                actor: AMAL,
                id: ConsentId(0)
            }
        ),
        Err(SocialError::NotConsentParticipant)
    );
    apply(
        &mut sim,
        1,
        DeclineConsent {
            actor: LEYLA,
            id: ConsentId(0),
        },
    );
    assert_eq!(
        sim.consent_view(NAVID, ConsentId(0)).unwrap().status,
        ConsentStatus::Declined
    );
    apply(&mut sim, 2, request.clone());
    assert_eq!(
        sim.apply_event(Tick(2), request),
        Err(SocialError::ConsentAlreadyRequested)
    );
    apply(
        &mut sim,
        2,
        AcceptConsent {
            actor: LEYLA,
            id: ConsentId(1),
        },
    );
    apply(&mut sim, 2, friendship(LEYLA, NAVID));
    apply(&mut sim, 2, friendship(NAVID, LEYLA));
    assert_eq!(
        apply(
            &mut sim,
            3,
            WithdrawConsent {
                actor: LEYLA,
                id: ConsentId(1)
            }
        )
        .len(),
        3
    );
    assert_eq!(
        sim.consent_view(NAVID, ConsentId(1)).unwrap().status,
        ConsentStatus::Withdrawn
    );
    for (from, to) in [(LEYLA, NAVID), (NAVID, LEYLA)] {
        assert_eq!(
            sim.relationship(from, to).unwrap().ties[0].status,
            TieStatus::Former
        );
        assert_eq!(
            sim.apply_event(Tick(4), friendship(from, to)),
            Err(SocialError::ConsentRequired)
        );
    }
}

#[test]
fn blocking_and_privacy_apply_to_both_formation_and_knowledge() {
    let mut sim = city();
    let source = memory_for(
        &apply(
            &mut sim,
            0,
            observed(
                MARKET,
                ResolvedVisibility::Public {
                    witnesses: BTreeSet::from([AMAL]),
                    broadcast_to: BTreeSet::new(),
                },
                0.4,
            ),
        ),
        AMAL,
    );
    let request = RequestConsent {
        from: AMAL,
        to: LEYLA,
        kind: RelationshipKind::Friendship,
    };
    apply(&mut sim, 0, request.clone());
    sim.block_citizen(LEYLA, AMAL, Tick(1)).unwrap();
    assert_eq!(
        sim.apply_event(Tick(1), request.clone()),
        Err(SocialError::Blocked)
    );
    assert_eq!(
        sim.apply_event(
            Tick(1),
            AcceptConsent {
                actor: LEYLA,
                id: ConsentId(0)
            }
        ),
        Err(SocialError::Blocked)
    );
    assert_eq!(
        sim.apply_event(Tick(1), friendship(LEYLA, AMAL)),
        Err(SocialError::Blocked)
    );
    assert_eq!(
        sim.communicate_memory(AMAL, LEYLA, source, Tick(1)),
        Err(SocialError::Blocked)
    );
    assert!(sim.dialogue_knowledge_view(AMAL, LEYLA, MARKET).is_empty());
    assert!(sim.behavioural_stance(LEYLA, AMAL, None).is_none());
    sim.unblock_citizen(LEYLA, AMAL, Tick(2)).unwrap();
    assert_eq!(sim.dialogue_knowledge_view(AMAL, LEYLA, MARKET).len(), 1);
    apply(
        &mut sim,
        2,
        SetPrivacy {
            citizen: LEYLA,
            settings: PrivacySettings {
                allow_consent_requests: false,
                allow_receiving_memories: false,
                ..PrivacySettings::default()
            },
        },
    );
    assert_eq!(
        sim.apply_event(Tick(2), request),
        Err(SocialError::PrivacyDenied)
    );
    assert_eq!(
        sim.communicate_memory(AMAL, LEYLA, source, Tick(2)),
        Err(SocialError::PrivacyDenied)
    );
    assert!(sim.dialogue_knowledge_view(AMAL, LEYLA, MARKET).is_empty());
    apply(
        &mut sim,
        2,
        SetPrivacy {
            citizen: LEYLA,
            settings: PrivacySettings {
                allow_relationships: false,
                allow_dialogue: false,
                ..PrivacySettings::default()
            },
        },
    );
    assert_eq!(
        sim.apply_event(Tick(2), friendship(AMAL, LEYLA)),
        Err(SocialError::PrivacyDenied)
    );
    assert!(sim.behavioural_stance(AMAL, LEYLA, None).is_none());
}

#[test]
fn empty_and_invalid_events_are_atomic() {
    let mut sim = city();
    assert!(sim.tick_daily(Tick(24)).is_empty());
    assert!(sim.tick_weekly(Tick(24)).is_empty());
    assert!(sim.dialogue_knowledge_view(AMAL, NAVID, TAX).is_empty());
    assert_eq!(
        sim.behavioural_stance(AMAL, NAVID, None).unwrap().dialogue,
        DialogueDisposition::Neutral
    );
    let before = serde_json::to_vec(&sim).unwrap();
    let unknown = CitizenId(100);
    assert_eq!(
        sim.apply_event(
            Tick(25),
            observed(
                TAX,
                ResolvedVisibility::Household(BTreeSet::from([AMAL, unknown])),
                0.6
            )
        ),
        Err(SocialError::UnknownCitizen(unknown))
    );
    assert_eq!(
        sim.apply_event(
            Tick(25),
            AdjustRelationship {
                from: AMAL,
                to: NAVID,
                delta: Dimensions {
                    loyalty: f32::NAN,
                    ..Dimensions::default()
                },
            }
        ),
        Err(SocialError::InvalidScore)
    );
    assert_eq!(
        sim.apply_event(Tick(23), friendship(AMAL, NAVID)),
        Err(SocialError::TickInPast)
    );
    assert_eq!(
        sim.apply_event(
            Tick(25),
            Disagree {
                from: AMAL,
                to: NAVID,
                decision: TAX,
                intensity: 1.0
            }
        ),
        Err(SocialError::UnknownDecision)
    );
    assert_eq!(serde_json::to_vec(&sim).unwrap(), before);
    let unseen = observed(TAX, ResolvedVisibility::Participants(BTreeSet::new()), 0.6);
    assert!(apply(&mut sim, 25, unseen.clone()).is_empty());
    assert_eq!(
        sim.apply_event(Tick(25), unseen),
        Err(SocialError::DuplicateWorldEvent)
    );
}
