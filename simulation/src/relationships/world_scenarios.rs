use crate::config::scenario;
use crate::generator::generate;
use crate::ids::CitizenId;
use crate::narratives::events::{EventKind, Visibility};
use crate::persistence::{fnv1a64, load_str, save_string, state_hash, to_envelope};
use crate::World;

use super::{MemoryKind, MemoryRecord, Provenance, RelationshipKind, TieStatus};

fn world() -> World {
    generate(scenario("baseline", 1, 40).unwrap())
}

#[test]
fn world_events_use_event_time_witnesses_and_do_not_broadcast_public_events() {
    let mut world = world();
    let household = world
        .households
        .iter()
        .find(|h| h.members.len() >= 2)
        .unwrap();
    let household_id = household.id;
    let owner = household.members[0];
    let witness = household.members[1];
    let outsider = world
        .citizens
        .iter()
        .find(|c| c.household != household_id)
        .unwrap()
        .id;

    let private_event = world.record_event(
        EventKind::RentArrears {
            household: household_id,
            months: 1,
        },
        Visibility::Household(household_id),
        0.4,
    );
    let public_event = world.record_event(
        EventKind::ComingOfAge { citizen: owner },
        Visibility::Public,
        0.7,
    );
    let relationships = world.social.relationships();
    for citizen in [owner, witness] {
        let record = relationships
            .memories_about(citizen, private_event)
            .next()
            .unwrap();
        assert_eq!(record.recollection().kind, MemoryKind::ObjectiveWorldEvent);
        assert_eq!(
            record.recollection().provenance,
            Provenance::DirectObservation
        );
    }
    assert_eq!(
        relationships
            .memories_about(outsider, private_event)
            .count(),
        0
    );
    assert!(relationships
        .dialogue_knowledge_view(owner, outsider, private_event)
        .is_empty());
    assert_eq!(
        relationships.memories_about(outsider, public_event).count(),
        0
    );
    let shareable = relationships.dialogue_knowledge_view(owner, outsider, public_event);
    assert_eq!(shareable.len(), 1);
    assert!(!shareable[0].listener_already_knows);
}

#[test]
fn world_ticks_compact_ordinary_memories_but_keep_relationship_history_after_restore() {
    let mut world = world();
    let (a, b) = (CitizenId(0), CitizenId(1));
    let friendship = world.record_event(
        EventKind::BecameFriends { a, b },
        Visibility::Participants,
        0.4,
    );
    let significant = world.record_event(
        EventKind::ComingOfAge { citizen: a },
        Visibility::Public,
        0.7,
    );
    let mut restored = load_str(&save_string(&world).unwrap()).unwrap();
    world.run_days(10);
    restored.run_days(10);
    assert_eq!(state_hash(&world), state_hash(&restored));
    let relationships = restored.social.relationships();
    let Some(MemoryRecord::Summary(memory)) = relationships.memories_about(a, friendship).next()
    else {
        panic!("the daily World tick should compact the ordinary memory");
    };
    assert!(matches!(
        relationships.memories_about(a, significant).next(),
        Some(MemoryRecord::Live(_))
    ));
    let relationship = relationships.relationship(a, b).unwrap();
    assert!(relationship
        .ties
        .iter()
        .any(|tie| tie.kind == RelationshipKind::Friendship && tie.status == TieStatus::Active));
    assert!(relationship
        .shared_experiences
        .contains(&memory.recollection.id));
}

#[test]
fn foundation_saves_without_section_10_state_resume_without_inventing_witnesses() {
    let mut world = world();
    let citizen = CitizenId(0);
    let earlier = world.record_event(EventKind::ComingOfAge { citizen }, Visibility::Public, 0.7);
    let mut envelope = to_envelope(&world).unwrap();
    envelope.world["social"]
        .as_object_mut()
        .unwrap()
        .remove("relationships")
        .unwrap();
    envelope.state_hash = format!(
        "{:016x}",
        fnv1a64(&serde_json::to_vec(&envelope.world).unwrap())
    );
    let mut loaded = load_str(&serde_json::to_string(&envelope).unwrap()).unwrap();
    assert!(loaded.events.get(earlier).is_some());
    assert_eq!(
        loaded
            .social
            .relationships()
            .memories_about(citizen, earlier)
            .count(),
        0
    );
    let later = loaded.record_event(EventKind::ComingOfAge { citizen }, Visibility::Public, 0.7);
    assert_eq!(
        loaded
            .social
            .relationships()
            .memories_about(citizen, later)
            .count(),
        1
    );
}
