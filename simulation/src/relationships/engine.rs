use std::collections::{BTreeMap, BTreeSet};

use crate::ids::{CitizenId, EventId};
use crate::time::{Tick, DAYS_PER_WEEK, HOURS_PER_DAY};
use serde::{Deserialize, Serialize};

use super::consent::CitizenSocialProfile;
use super::graph::Graph;
use super::memory::MemoryStore;
use super::*;

const WEEK_HOURS: u64 = DAYS_PER_WEEK * HOURS_PER_DAY;

/// The engine resolves membership at the time of the event. The module never infers witnesses.
#[derive(Clone, Debug)]
pub enum ResolvedVisibility {
    Participants(BTreeSet<CitizenId>),
    Household(BTreeSet<CitizenId>),
    Workplace(BTreeSet<CitizenId>),
    Public {
        witnesses: BTreeSet<CitizenId>,
        broadcast_to: BTreeSet<CitizenId>,
    },
}

#[derive(Clone, Debug)]
pub enum SocialEvent {
    RegisterCitizen {
        citizen: CitizenId,
        kind: CitizenKind,
    },
    SetPrivacy {
        citizen: CitizenId,
        settings: PrivacySettings,
    },
    Block {
        citizen: CitizenId,
        target: CitizenId,
    },
    Unblock {
        citizen: CitizenId,
        target: CitizenId,
    },
    RequestConsent {
        from: CitizenId,
        to: CitizenId,
        kind: RelationshipKind,
    },
    AcceptConsent {
        actor: CitizenId,
        id: ConsentId,
    },
    DeclineConsent {
        actor: CitizenId,
        id: ConsentId,
    },
    WithdrawConsent {
        actor: CitizenId,
        id: ConsentId,
    },
    SetTie {
        from: CitizenId,
        to: CitizenId,
        kind: RelationshipKind,
        status: TieStatus,
    },
    AdjustRelationship {
        from: CitizenId,
        to: CitizenId,
        delta: Dimensions,
    },
    Disagree {
        from: CitizenId,
        to: CitizenId,
        decision: EventId,
        intensity: f32,
    },
    ObserveWorldEvent {
        id: EventId,
        visibility: ResolvedVisibility,
        topic: String,
        detail: String,
        significance: f32,
    },
    RecordExperience {
        citizen: CitizenId,
        event: EventId,
        topic: String,
        detail: String,
        scope: KnowledgeScope,
        significance: f32,
    },
    HearRumour {
        from: CitizenId,
        to: CitizenId,
        event: EventId,
        topic: String,
        detail: String,
    },
    CommunicateMemory {
        from: CitizenId,
        to: CitizenId,
        memory: MemoryId,
    },
    RecallMemory {
        citizen: CitizenId,
        memory: MemoryId,
    },
    LinkSharedExperience {
        from: CitizenId,
        to: CitizenId,
        memory: MemoryId,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum SocialConsequence {
    RelationshipChanged {
        from: CitizenId,
        to: CitizenId,
    },
    ConsentChanged {
        id: ConsentId,
        status: ConsentStatus,
    },
    MemoryRecorded {
        citizen: CitizenId,
        id: MemoryId,
    },
    MemorySummarized {
        citizen: CitizenId,
        id: MemoryId,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SocialError {
    UnknownCitizen(CitizenId),
    AlreadyRegistered(CitizenId),
    SameCitizen,
    Blocked,
    PrivacyDenied,
    ConsentRequired,
    ConsentAlreadyRequested,
    UnknownConsent,
    InvalidConsentTransition,
    NotConsentParticipant,
    UnknownTie,
    UnknownMemory,
    UnknownDecision,
    NotSharedExperience,
    ScopeDenied,
    InvalidScore,
    DuplicateWorldEvent,
    TickInPast,
    IdExhausted,
}

pub trait SocialSimulationContract {
    fn apply_event(
        &mut self,
        tick: Tick,
        event: SocialEvent,
    ) -> Result<Vec<SocialConsequence>, SocialError>;

    fn tick_daily(&mut self, tick: Tick) -> Vec<SocialConsequence>;
    fn tick_weekly(&mut self, tick: Tick) -> Vec<SocialConsequence>;
}

/// Authoritative internal state; serialize with the world, never as a player view.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RelationshipSimulation {
    citizens: BTreeMap<CitizenId, CitizenSocialProfile>,
    relationships: Graph,
    memories: MemoryStore,
    consent: BTreeMap<ConsentId, ConsentRequest>,
    observed_events: BTreeSet<EventId>,
    next_memory: u64,
    next_consent: u64,
    latest_tick: Tick,
    last_day: u64,
    last_week: u64,
}

impl Default for RelationshipSimulation {
    fn default() -> Self {
        Self {
            citizens: BTreeMap::new(),
            relationships: BTreeMap::new(),
            memories: BTreeMap::new(),
            consent: BTreeMap::new(),
            observed_events: BTreeSet::new(),
            next_memory: 0,
            next_consent: 0,
            latest_tick: Tick(0),
            last_day: 0,
            last_week: 0,
        }
    }
}

impl RelationshipSimulation {
    pub(crate) fn registered_citizens(&self) -> usize {
        self.citizens.len()
    }

    /// Engine-internal directed edge. Validate the viewer before projecting it to a client.
    pub fn relationship(&self, from: CitizenId, to: CitizenId) -> Option<&Relationship> {
        self.relationships.get(&from)?.get(&to)
    }

    pub fn behavioural_stance(
        &self,
        from: CitizenId,
        to: CitizenId,
        decision: Option<EventId>,
    ) -> Option<BehaviouralStance> {
        self.check_dialogue(from, to).ok()?;
        Some(
            self.relationship(from, to)
                .unwrap_or(&Relationship::default())
                .project(decision),
        )
    }

    /// Citizen-scoped query. The engine must bind `citizen` to the authenticated viewer.
    pub fn memory_view(&self, citizen: CitizenId, id: MemoryId) -> Option<&MemoryRecord> {
        self.memories.get(&citizen)?.get(&id)
    }

    /// Memories of one event, scoped to the authenticated citizen.
    pub fn memories_about(
        &self,
        citizen: CitizenId,
        event: EventId,
    ) -> impl Iterator<Item = &MemoryRecord> {
        self.memories
            .get(&citizen)
            .into_iter()
            .flat_map(BTreeMap::values)
            .filter(move |record| record.recollection().event == event)
    }

    pub fn consent_view(&self, citizen: CitizenId, id: ConsentId) -> Option<&ConsentRequest> {
        let request = self.consent.get(&id)?;
        (request.from == citizen || request.to == citizen).then_some(request)
    }

    pub fn dialogue_knowledge_view(
        &self,
        speaker: CitizenId,
        listener: CitizenId,
        topic: EventId,
    ) -> Vec<DialogueKnowledge> {
        if self.check_sharing(speaker, listener).is_err() {
            return Vec::new();
        }
        let listener_knowledge_is_confirmed = self
            .check_sharing(listener, speaker)
            .ok()
            .and_then(|()| self.memories.get(&listener))
            .and_then(|records| {
                records
                    .values()
                    .map(MemoryRecord::recollection)
                    .filter(|record| record.event == topic && record.scope.permits(speaker))
                    .map(|record| record.kind != MemoryKind::UnverifiedRumour)
                    .max()
            });
        self.memories
            .get(&speaker)
            .into_iter()
            .flat_map(BTreeMap::values)
            .filter(|record| {
                let recollection = record.recollection();
                recollection.event == topic && recollection.scope.permits(listener)
            })
            .map(|record| DialogueKnowledge {
                speaker_memory: record.clone(),
                listener_already_knows: listener_knowledge_is_confirmed.is_some_and(|confirmed| {
                    confirmed || record.recollection().kind == MemoryKind::UnverifiedRumour
                }),
            })
            .collect()
    }

    pub fn block_citizen(
        &mut self,
        citizen: CitizenId,
        target: CitizenId,
        tick: Tick,
    ) -> Result<(), SocialError> {
        self.apply_event(tick, SocialEvent::Block { citizen, target })?;
        Ok(())
    }

    pub fn unblock_citizen(
        &mut self,
        citizen: CitizenId,
        target: CitizenId,
        tick: Tick,
    ) -> Result<(), SocialError> {
        self.apply_event(tick, SocialEvent::Unblock { citizen, target })?;
        Ok(())
    }

    pub fn communicate_memory(
        &mut self,
        from: CitizenId,
        to: CitizenId,
        memory: MemoryId,
        tick: Tick,
    ) -> Result<Vec<SocialConsequence>, SocialError> {
        self.apply_event(tick, SocialEvent::CommunicateMemory { from, to, memory })
    }

    fn knows(&self, citizen: CitizenId, event: EventId) -> bool {
        self.memories.get(&citizen).is_some_and(|records| {
            records
                .values()
                .any(|record| record.recollection().event == event)
        })
    }

    fn profile(&self, citizen: CitizenId) -> Result<&CitizenSocialProfile, SocialError> {
        self.citizens
            .get(&citizen)
            .ok_or(SocialError::UnknownCitizen(citizen))
    }

    fn pair(
        &self,
        a: CitizenId,
        b: CitizenId,
    ) -> Result<(&CitizenSocialProfile, &CitizenSocialProfile), SocialError> {
        if a == b {
            return Err(SocialError::SameCitizen);
        }
        Ok((self.profile(a)?, self.profile(b)?))
    }

    fn unblocked(
        &self,
        a: CitizenId,
        b: CitizenId,
    ) -> Result<(&CitizenSocialProfile, &CitizenSocialProfile), SocialError> {
        let (left, right) = self.pair(a, b)?;
        if left.blocked.contains(&b) || right.blocked.contains(&a) {
            return Err(SocialError::Blocked);
        }
        Ok((left, right))
    }

    fn check_dialogue(&self, a: CitizenId, b: CitizenId) -> Result<(), SocialError> {
        let (left, right) = self.unblocked(a, b)?;
        if !left.privacy.allow_dialogue || !right.privacy.allow_dialogue {
            return Err(SocialError::PrivacyDenied);
        }
        Ok(())
    }

    fn check_sharing(&self, from: CitizenId, to: CitizenId) -> Result<(), SocialError> {
        self.check_dialogue(from, to)?;
        if !self.profile(from)?.privacy.allow_memory_sharing
            || !self.profile(to)?.privacy.allow_receiving_memories
        {
            return Err(SocialError::PrivacyDenied);
        }
        Ok(())
    }

    fn check_formation(
        &self,
        a: CitizenId,
        b: CitizenId,
        requesting: bool,
    ) -> Result<bool, SocialError> {
        let (left, right) = self.unblocked(a, b)?;
        if [left, right].into_iter().any(|profile| {
            !profile.privacy.allow_relationships
                || (requesting && !profile.privacy.allow_consent_requests)
        }) {
            return Err(SocialError::PrivacyDenied);
        }
        Ok(left.kind == CitizenKind::HumanPlayer || right.kind == CitizenKind::HumanPlayer)
    }

    fn edge(&mut self, from: CitizenId, to: CitizenId) -> &mut Relationship {
        self.relationships
            .entry(from)
            .or_default()
            .entry(to)
            .or_default()
    }

    fn change_consent(
        &mut self,
        tick: Tick,
        actor: CitizenId,
        id: ConsentId,
        status: ConsentStatus,
    ) -> Result<Vec<SocialConsequence>, SocialError> {
        use ConsentStatus::{Accepted, Declined, Pending, Withdrawn};
        let request = self.consent.get(&id).ok_or(SocialError::UnknownConsent)?;
        let ConsentRequest { from, to, kind, .. } = *request;
        if actor != from && actor != to {
            return Err(SocialError::NotConsentParticipant);
        }
        match (request.status, status) {
            (Pending, Accepted | Declined) if actor == to => {
                if status == Accepted {
                    self.check_formation(from, to, true)?;
                }
            }
            (Pending, Withdrawn) if actor == from => {}
            (Accepted, Withdrawn) => {}
            _ => return Err(SocialError::InvalidConsentTransition),
        }

        let was_accepted = request.status == Accepted;
        let request = self.consent.get_mut(&id).expect("request already exists");
        request.status = status;
        request.changed_at = tick;
        let mut changes = vec![SocialConsequence::ConsentChanged { id, status }];
        if was_accepted && status == Withdrawn {
            for (from, to) in [(from, to), (to, from)] {
                if self
                    .relationship(from, to)
                    .and_then(|edge| edge.current_tie(kind))
                    .is_some()
                {
                    self.edge(from, to).set_tie(kind, TieStatus::Former, tick);
                    changes.push(SocialConsequence::RelationshipChanged { from, to });
                }
            }
        }
        Ok(changes)
    }

    fn new_memory(&mut self, citizen: CitizenId, mut record: MemoryRecord) -> SocialConsequence {
        let id = MemoryId(self.next_memory);
        self.next_memory += 1;
        match &mut record {
            MemoryRecord::Live(memory) => memory.recollection.id = id,
            MemoryRecord::Summary(summary) => summary.recollection.id = id,
        }
        self.memories.entry(citizen).or_default().insert(id, record);
        SocialConsequence::MemoryRecorded { citizen, id }
    }

    fn known_memory_mut(
        &mut self,
        citizen: CitizenId,
        id: MemoryId,
    ) -> Result<&mut MemoryRecord, SocialError> {
        self.memories
            .get_mut(&citizen)
            .and_then(|records| records.get_mut(&id))
            .ok_or(SocialError::UnknownMemory)
    }

    fn capacity_for(&self, count: usize) -> Result<(), SocialError> {
        self.next_memory
            .checked_add(count as u64)
            .ok_or(SocialError::IdExhausted)?;
        Ok(())
    }

    fn apply(
        &mut self,
        tick: Tick,
        event: SocialEvent,
    ) -> Result<Vec<SocialConsequence>, SocialError> {
        use SocialConsequence as Change;
        use SocialEvent::*;
        let change = match event {
            RegisterCitizen { citizen, kind } => {
                if self.citizens.contains_key(&citizen) {
                    return Err(SocialError::AlreadyRegistered(citizen));
                }
                self.citizens.insert(
                    citizen,
                    CitizenSocialProfile {
                        kind,
                        privacy: PrivacySettings::default(),
                        blocked: BTreeSet::new(),
                    },
                );
                None
            }
            SetPrivacy { citizen, settings } => {
                self.profile(citizen)?;
                self.citizens
                    .get_mut(&citizen)
                    .expect("citizen already exists")
                    .privacy = settings;
                None
            }
            Block { citizen, target } | Unblock { citizen, target } => {
                self.pair(citizen, target)?;
                let profile = self
                    .citizens
                    .get_mut(&citizen)
                    .expect("citizen already exists");
                if matches!(event, Block { .. }) {
                    profile.blocked.insert(target);
                } else {
                    profile.blocked.remove(&target);
                }
                None
            }
            RequestConsent { from, to, kind } => {
                self.check_formation(from, to, true)?;
                if self.consent.values().any(|request| {
                    request.matches(from, to, kind)
                        && matches!(
                            request.status,
                            ConsentStatus::Pending | ConsentStatus::Accepted
                        )
                }) {
                    return Err(SocialError::ConsentAlreadyRequested);
                }
                let id = ConsentId(self.next_consent);
                self.next_consent = self
                    .next_consent
                    .checked_add(1)
                    .ok_or(SocialError::IdExhausted)?;
                let status = ConsentStatus::Pending;
                self.consent.insert(
                    id,
                    ConsentRequest {
                        id,
                        from,
                        to,
                        kind,
                        status,
                        requested_at: tick,
                        changed_at: tick,
                    },
                );
                Some(Change::ConsentChanged { id, status })
            }
            AcceptConsent { actor, id } => {
                return self.change_consent(tick, actor, id, ConsentStatus::Accepted);
            }
            DeclineConsent { actor, id } => {
                return self.change_consent(tick, actor, id, ConsentStatus::Declined);
            }
            WithdrawConsent { actor, id } => {
                return self.change_consent(tick, actor, id, ConsentStatus::Withdrawn);
            }
            SetTie {
                from,
                to,
                kind,
                status,
            } => {
                self.pair(from, to)?;
                let current = self
                    .relationship(from, to)
                    .and_then(|edge| edge.current_tie(kind));
                if status == TieStatus::Former {
                    if current.is_none() {
                        return Err(SocialError::UnknownTie);
                    }
                } else {
                    let requires_consent = self.check_formation(from, to, false)?;
                    if requires_consent
                        && !self.consent.values().any(|request| {
                            request.matches(from, to, kind)
                                && request.status == ConsentStatus::Accepted
                        })
                    {
                        return Err(SocialError::ConsentRequired);
                    }
                }
                if current.is_some_and(|tie| tie.status == status) {
                    return Ok(Vec::new());
                }
                self.edge(from, to).set_tie(kind, status, tick);
                Some(Change::RelationshipChanged { from, to })
            }
            AdjustRelationship { from, to, delta } => {
                self.pair(from, to)?;
                if !delta.is_finite() {
                    return Err(SocialError::InvalidScore);
                }
                self.edge(from, to).dimensions.adjust(delta);
                Some(Change::RelationshipChanged { from, to })
            }
            Disagree {
                from,
                to,
                decision,
                intensity,
            } => {
                self.pair(from, to)?;
                check_score(intensity)?;
                if !self.knows(from, decision) {
                    return Err(SocialError::UnknownDecision);
                }
                self.edge(from, to)
                    .decision_disagreements
                    .push(DecisionDisagreement {
                        decision,
                        intensity,
                        recorded_at: tick,
                    });
                Some(Change::RelationshipChanged { from, to })
            }
            ObserveWorldEvent {
                id,
                visibility,
                topic,
                detail,
                significance,
            } => {
                check_score(significance)?;
                if self.observed_events.contains(&id) {
                    return Err(SocialError::DuplicateWorldEvent);
                }
                let (scope, witnesses, mut broadcast) = match visibility {
                    ResolvedVisibility::Participants(ids)
                    | ResolvedVisibility::Household(ids)
                    | ResolvedVisibility::Workplace(ids) => (
                        KnowledgeScope::Restricted(ids.clone()),
                        ids,
                        BTreeSet::new(),
                    ),
                    ResolvedVisibility::Public {
                        witnesses,
                        broadcast_to,
                    } => (KnowledgeScope::Public, witnesses, broadcast_to),
                };
                broadcast.retain(|citizen| !witnesses.contains(citizen));
                for &citizen in witnesses.iter().chain(&broadcast) {
                    self.profile(citizen)?;
                }
                self.capacity_for(witnesses.len() + broadcast.len())?;
                self.observed_events.insert(id);
                let changes = witnesses
                    .into_iter()
                    .map(|citizen| (citizen, Provenance::DirectObservation))
                    .chain(
                        broadcast
                            .into_iter()
                            .map(|citizen| (citizen, Provenance::PublicBroadcast)),
                    )
                    .map(|(citizen, provenance)| {
                        self.new_memory(
                            citizen,
                            live(
                                Recollection {
                                    id: MemoryId(0),
                                    event: id,
                                    topic: topic.clone(),
                                    kind: MemoryKind::ObjectiveWorldEvent,
                                    scope: scope.clone(),
                                    provenance,
                                    source_memory: None,
                                    confidence: 1.0,
                                    significance,
                                    created_tick: tick,
                                    last_recalled_tick: None,
                                },
                                detail.clone(),
                            ),
                        )
                    })
                    .collect();
                return Ok(changes);
            }
            RecordExperience {
                citizen,
                event,
                topic,
                detail,
                scope,
                significance,
            } => {
                self.profile(citizen)?;
                check_score(significance)?;
                if let KnowledgeScope::Restricted(audience) = &scope {
                    for &recipient in audience {
                        self.profile(recipient)?;
                    }
                }
                self.capacity_for(1)?;
                Some(self.new_memory(
                    citizen,
                    live(
                        Recollection {
                            id: MemoryId(0),
                            event,
                            topic,
                            kind: MemoryKind::PersonalExperience,
                            scope,
                            provenance: Provenance::DirectObservation,
                            source_memory: None,
                            confidence: 1.0,
                            significance,
                            created_tick: tick,
                            last_recalled_tick: None,
                        },
                        detail,
                    ),
                ))
            }
            HearRumour {
                from,
                to,
                event,
                topic,
                detail,
            } => {
                self.check_sharing(from, to)?;
                self.capacity_for(1)?;
                Some(self.new_memory(
                    to,
                    live(
                        Recollection {
                            id: MemoryId(0),
                            event,
                            topic,
                            kind: MemoryKind::UnverifiedRumour,
                            scope: KnowledgeScope::Public,
                            provenance: Provenance::Rumour(from),
                            source_memory: None,
                            confidence: 0.35,
                            significance: 0.3,
                            created_tick: tick,
                            last_recalled_tick: None,
                        },
                        detail,
                    ),
                ))
            }
            CommunicateMemory { from, to, memory } => {
                Some(self.deliver_memory(from, to, memory, tick)?)
            }
            RecallMemory { citizen, memory } => {
                self.known_memory_mut(citizen, memory)?.recall(tick);
                None
            }
            LinkSharedExperience { from, to, memory } => {
                self.pair(from, to)?;
                let recollection = self
                    .memory_view(from, memory)
                    .ok_or(SocialError::UnknownMemory)?
                    .recollection();
                let shared = recollection.scope.permits(to)
                    && recollection.provenance == Provenance::DirectObservation
                    && self.memories.get(&to).is_some_and(|records| {
                        records
                            .values()
                            .map(MemoryRecord::recollection)
                            .any(|other| {
                                other.event == recollection.event
                                    && other.provenance == Provenance::DirectObservation
                                    && other.scope.permits(from)
                            })
                    });
                if !shared {
                    return Err(SocialError::NotSharedExperience);
                }
                let experiences = &mut self.edge(from, to).shared_experiences;
                if experiences.contains(&memory) {
                    return Ok(Vec::new());
                }
                experiences.push(memory);
                Some(Change::RelationshipChanged { from, to })
            }
        };
        Ok(change.into_iter().collect())
    }

    fn deliver_memory(
        &mut self,
        from: CitizenId,
        to: CitizenId,
        id: MemoryId,
        tick: Tick,
    ) -> Result<SocialConsequence, SocialError> {
        self.check_sharing(from, to)?;
        self.capacity_for(1)?;
        let mut copy = self
            .memory_view(from, id)
            .ok_or(SocialError::UnknownMemory)?
            .clone();
        let recollection = match &mut copy {
            MemoryRecord::Live(memory) => {
                memory.salience = 1.0;
                &mut memory.recollection
            }
            MemoryRecord::Summary(summary) => &mut summary.recollection,
        };
        if !recollection.scope.permits(to) {
            return Err(SocialError::ScopeDenied);
        }
        if recollection.kind == MemoryKind::UnverifiedRumour {
            recollection.provenance = Provenance::Rumour(from);
        } else {
            recollection.kind = MemoryKind::CommunicatedInfo;
            recollection.provenance = Provenance::ToldBy(from);
        }
        recollection.source_memory = Some(id);
        recollection.confidence *= 0.8;
        recollection.created_tick = tick;
        recollection.last_recalled_tick = None;
        if let MemoryRecord::Summary(summary) = &mut copy {
            summary.summarized_tick = tick;
        }
        Ok(self.new_memory(to, copy))
    }
}

impl SocialSimulationContract for RelationshipSimulation {
    fn apply_event(
        &mut self,
        tick: Tick,
        event: SocialEvent,
    ) -> Result<Vec<SocialConsequence>, SocialError> {
        if tick.0 < self.latest_tick.0 {
            return Err(SocialError::TickInPast);
        }
        let changes = self.apply(tick, event)?;
        self.latest_tick = tick;
        Ok(changes)
    }

    fn tick_daily(&mut self, tick: Tick) -> Vec<SocialConsequence> {
        let day = tick.day_index();
        if tick.0 < self.latest_tick.0 || day <= self.last_day {
            return Vec::new();
        }
        self.latest_tick = tick;
        self.last_day = day;
        let mut changes = Vec::new();
        for (&citizen, records) in &mut self.memories {
            for (&id, record) in records {
                if record.decay(tick) {
                    changes.push(SocialConsequence::MemorySummarized { citizen, id });
                }
            }
        }
        changes
    }

    fn tick_weekly(&mut self, tick: Tick) -> Vec<SocialConsequence> {
        let week = tick.0 / WEEK_HOURS;
        if tick.0 < self.latest_tick.0 || week <= self.last_week {
            return Vec::new();
        }
        self.latest_tick = tick;
        let weeks = week - self.last_week;
        self.last_week = week;
        let mut changes = Vec::new();
        for (&from, edges) in &mut self.relationships {
            for (&to, edge) in edges {
                let old = edge.dimensions;
                edge.drift(weeks);
                if edge.dimensions != old {
                    changes.push(SocialConsequence::RelationshipChanged { from, to });
                }
            }
        }
        changes
    }
}

fn check_score(score: f32) -> Result<(), SocialError> {
    if (0.0..=1.0).contains(&score) {
        Ok(())
    } else {
        Err(SocialError::InvalidScore)
    }
}

fn live(recollection: Recollection, detail: String) -> MemoryRecord {
    MemoryRecord::Live(Memory {
        recollection,
        detail,
        salience: 1.0,
    })
}
